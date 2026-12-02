//! The complete typed S1 table operations on proven empty application tables.
use super::{
    physical,
    shape::{self, Facts},
};
use crate::{
    portable::PublicationPlan, snapshot::ConfigurationSnapshot, sql::postgres::PgConnection,
};
use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    postgres::Renderer,
    schema::{self, DbSchema, PhysicalTable},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{File, OpenOptions},
    io::Write,
    path::Path,
};

pub(super) fn models(bytes: &[u8]) -> Result<BTreeMap<String, PhysicalTable>> {
    let schema = DbSchema::parse(bytes)?;
    let mut out = BTreeMap::new();
    for position in 0..schema.len() {
        let owner = schema.view(position)?;
        let mut tables = schema::physical_tables(&owner)?;
        let mut indexes = schema::declared_indexes_lossless(&owner, None)?;
        indexes.extend(
            schema::implicit_indexes(&owner, None)?
                .into_iter()
                .filter(|index| !index.name.is_empty()),
        );
        tables
            .first_mut()
            .context("schema owner has no physical table")?
            .indexes = indexes;
        for (table, sub) in tables.iter_mut().skip(1).zip(owner.subtables()?) {
            let mut indexes = schema::implicit_indexes(&sub, Some(&owner))?;
            indexes.extend(schema::declared_indexes_lossless(&sub, Some(&owner))?);
            table.indexes = indexes;
        }
        for table in tables {
            ensure!(
                out.insert(table.name.to_ascii_lowercase(), table).is_none(),
                "duplicate PostgreSQL schema table"
            );
        }
    }
    Ok(out)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Recovery {
    before: Vec<Facts>,
    binding: [u8; 32],
}
impl Recovery {
    pub fn names(&self) -> Vec<String> {
        self.before.iter().map(|facts| facts.name.clone()).collect()
    }
    fn digest(before: &[Facts], binding: &str) -> Result<[u8; 32]> {
        let mut digest = Sha256::new();
        digest.update(binding.as_bytes());
        digest.update(serde_json::to_vec(before)?);
        Ok(digest.finalize().into())
    }
    pub fn require_binding(&self, binding: &str) -> Result<()> {
        ensure!(
            self.binding == Self::digest(&self.before, binding)?,
            "structural recovery source binding differs"
        );
        Ok(())
    }
    pub fn validate(&self, source: &ConfigurationSnapshot, output_schema: &[u8]) -> Result<()> {
        let old = models(&source.published_schema)?;
        let new = models(output_schema)?;
        let mut names = BTreeSet::new();
        for facts in &self.before {
            ensure!(
                names.insert(&facts.name)
                    && old.contains_key(&facts.name)
                    && new.contains_key(&facts.name),
                "invalid structural recovery table set"
            );
        }
        Ok(())
    }
    pub fn preflight(
        &self,
        connection: &mut PgConnection,
        source: &ConfigurationSnapshot,
        renderer: &Renderer,
    ) -> Result<()> {
        let old = models(&source.published_schema)?;
        let tables = self
            .before
            .iter()
            .map(|facts| {
                old.get(&facts.name)
                    .cloned()
                    .context("old recovery type model missing")
            })
            .collect::<Result<Vec<_>>>()?;
        super::catalog::reserve_types(connection, &tables, &self.names(), false)?;
        for facts in &self.before {
            shape::witness(
                connection,
                old.get(&facts.name).context("old table missing")?,
                facts,
                renderer,
            )?;
        }
        Ok(())
    }
    pub fn restore(
        &self,
        connection: &mut PgConnection,
        source: &ConfigurationSnapshot,
        renderer: &Renderer,
    ) -> Result<()> {
        let old = models(&source.published_schema)?;
        // Recheck the ability to recreate originals before any destructive SQL.
        for facts in &self.before {
            crate::cancel::check()?;
            ensure!(
                physical::row_count(connection, &facts.name)? == 0,
                "new application data prevents structural recovery"
            );
            connection.query(
                &format!("DROP TABLE {}", physical::qualified(&facts.name)?),
                &mut |_| Ok(()),
            )?;
        }
        for facts in &self.before {
            let model = old.get(&facts.name).unwrap();
            for sql in renderer.create_table(model, "")? {
                crate::cancel::check()?;
                connection.query(&sql, &mut |_| Ok(()))?;
            }
            shape::restore_names_storage(connection, model, facts)?;
        }
        Ok(())
    }
}

pub(super) struct Prepared {
    pub tables: Vec<PhysicalTable>,
    pub recovery: Recovery,
    pub created: Vec<String>,
    pub after: Vec<Facts>,
}
impl Prepared {
    pub(super) fn source_binding(&self) -> [u8; 32] {
        self.recovery.binding
    }

    pub fn prepare(
        connection: &mut PgConnection,
        source: &ConfigurationSnapshot,
        plan: &PublicationPlan,
        binding: &str,
        inventory: &BTreeSet<String>,
        renderer: &Renderer,
    ) -> Result<Option<Self>> {
        let Some(structure) = plan.structural_plan() else {
            return Ok(None);
        };
        ensure!(
            plan.created_tables().is_empty(),
            "mixed bootstrap and structural physical plans"
        );
        ensure!(
            structure.method == crate::restructure::plan::Method::Rebuild
                && structure
                    .objects
                    .iter()
                    .all(|object| object.alter.is_empty()),
            "unconsumed non-rebuild structural operations"
        );
        let old = models(&source.published_schema)?;
        let new = models(&plan.output().published_schema)?;
        let mut tables = Vec::new();
        let mut before = Vec::new();
        let mut created = BTreeSet::new();
        let mut touched = BTreeSet::new();
        for operation in structure.tables() {
            let name = operation.table.name.to_ascii_lowercase();
            ensure!(
                touched.insert(name.clone()),
                "duplicate structural table operation"
            );
            let table = new
                .get(&name)
                .context("planned table missing from new schema")?;
            ensure!(
                table.columns == operation.table.columns
                    && table.inline_pk == operation.table.inline_pk
                    && table.implicit_prefix == operation.table.implicit_prefix,
                "structural table differs from canonical schema"
            );
            ensure!(
                !inventory.contains(&format!("{name}ng")),
                "PostgreSQL new-generation table already exists"
            );
            renderer.create_table(table, "NG")?;
            if operation.create {
                ensure!(
                    !old.contains_key(&name) && !inventory.contains(&name),
                    "new structural table already exists"
                );
                created.insert(name.clone());
            } else {
                let original = old
                    .get(&name)
                    .context("rebuilt table missing from old schema")?;
                ensure!(
                    inventory.contains(&name),
                    "missing native PostgreSQL application table"
                );
                ensure!(
                    operation.old_columns == original.columns,
                    "structural source column model differs"
                );
                ensure!(
                    physical::row_count(connection, &name)? == 0,
                    "populated PostgreSQL structural migration is not yet measured: {name}"
                );
                physical::verify_created(connection, original, renderer)?;
                before.push(shape::read(connection, original)?);
            }
            tables.push(table.clone());
        }
        ensure!(
            old.keys().all(|name| new.contains_key(name)),
            "unconsumed table removal in structural schema"
        );
        ensure!(
            new.keys()
                .filter(|name| !old.contains_key(*name))
                .cloned()
                .collect::<BTreeSet<_>>()
                == created,
            "unconsumed table creation in structural schema"
        );
        ensure!(
            old.iter()
                .all(|(name, table)| new.get(name) == Some(table) || touched.contains(name)),
            "unconsumed physical schema change"
        );
        let binding = Recovery::digest(&before, binding)?;
        Ok(Some(Self {
            tables,
            recovery: Recovery { before, binding },
            created: created.into_iter().collect(),
            after: Vec::new(),
        }))
    }
    pub fn replaced(&self) -> Vec<String> {
        self.recovery.names()
    }
    pub fn touched(&self) -> Vec<String> {
        self.tables
            .iter()
            .map(|table| table.name.to_ascii_lowercase())
            .collect()
    }
    pub fn execute(
        &mut self,
        connection: &mut PgConnection,
        source: &ConfigurationSnapshot,
        renderer: &Renderer,
    ) -> Result<()> {
        let old = models(&source.published_schema)?;
        for facts in &self.recovery.before {
            shape::witness(connection, old.get(&facts.name).unwrap(), facts, renderer)?;
        }
        let mut generations = Vec::new();
        for table in &self.tables {
            crate::cancel::check()?;
            for sql in renderer.create_table(table, "NG")? {
                connection.query(&sql, &mut |_| Ok(()))?;
            }
            let mut generation = table.clone();
            generation.name.push_str("NG");
            for index in &mut generation.indexes {
                index.name.push_str("NG");
            }
            physical::verify_created(connection, &generation, renderer)?;
            let facts = shape::read(connection, &generation)?;
            shape::witness_created(connection, &generation, &facts, renderer)?;
            generations.push(facts);
        }
        for facts in &self.recovery.before {
            crate::cancel::check()?;
            ensure!(
                physical::row_count(connection, &facts.name)? == 0,
                "application data appeared before structural replacement"
            );
            connection.query(
                &format!("DROP TABLE {}", physical::qualified(&facts.name)?),
                &mut |_| Ok(()),
            )?;
        }
        for (table, mut facts) in self.tables.iter().zip(generations) {
            for sql in renderer.publish_generation(table, "NG")? {
                crate::cancel::check()?;
                connection.query(&sql, &mut |_| Ok(()))?;
            }
            facts.published(connection, table)?;
            self.after.push(facts);
        }
        self.verify(connection, renderer)
    }
    pub fn verify(&self, connection: &mut PgConnection, renderer: &Renderer) -> Result<()> {
        ensure!(
            self.after.len() == self.tables.len(),
            "structural execution left operations unconsumed"
        );
        for (table, expected) in self.tables.iter().zip(&self.after) {
            physical::verify_created(connection, table, renderer)?;
            ensure!(
                shape::read(connection, table)? == *expected,
                "structural PostgreSQL physical postimage differs"
            );
        }
        Ok(())
    }
    pub fn seal(&self, dir: &Path) -> Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join("structural-postimage.json"))?;
        serde_json::to_writer(&mut file, &self.after)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        Ok(())
    }
}
pub(super) fn require_postimage(
    connection: &mut PgConnection,
    dir: &Path,
    output_schema: &[u8],
    expected_names: &BTreeSet<String>,
) -> Result<()> {
    let post: Vec<Facts> =
        serde_json::from_reader(File::open(dir.join("structural-postimage.json"))?)?;
    ensure!(
        post.iter().map(|f| f.name.clone()).collect::<BTreeSet<_>>() == *expected_names
            && post.len() == expected_names.len(),
        "structural postimage inventory differs"
    );
    let tables = models(output_schema)?;
    for facts in post {
        let table = tables
            .get(&facts.name)
            .context("postimage table absent from output schema")?;
        ensure!(
            physical::row_count(connection, &facts.name)? == 0,
            "new application data prevents structural recovery"
        );
        ensure!(
            shape::read(connection, table)? == facts,
            "structural catalog postimage changed"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_projection_keeps_all_declared_keys_and_uniqueness() -> Result<()> {
        let fields = (0..18)
            .map(|n| format!(r#"{{"Fld{n}",0,{{1,{{"S",10,0,"",0}}}},"",0}}"#))
            .collect::<Vec<_>>()
            .join(",");
        let names = (0..18)
            .map(|n| format!("\"Fld{n}\""))
            .collect::<Vec<_>>()
            .join(",");
        let source = format!(
            r#"{{0,{{1,{{"Wide","N",0,"",{{18,{fields}}},{{0}},{{1,{{"wide",1,{{18,{names}}},0,0,0,{{0}},0,0}}}},1,"R",{{0}},{{0}},"",0,0}}}}}}"#
        );
        let schema = DbSchema::parse(source.as_bytes())?;
        let legacy = schema::physical_tables(&schema.view(0)?)?;
        assert_eq!(legacy[0].indexes[0].columns.len(), 16);
        assert!(!legacy[0].indexes[0].unique);
        let models = models(source.as_bytes())?;
        let table = &models["_wide"];
        assert_eq!(table.indexes[0].columns.len(), 18);
        assert!(table.indexes[0].unique);
        assert_eq!(table.indexes[0].columns[17], "_Fld17");
        assert!(Renderer::new(63)?.create_table(table, "")?[1].contains("\"_fld17\""));
        Ok(())
    }
}
