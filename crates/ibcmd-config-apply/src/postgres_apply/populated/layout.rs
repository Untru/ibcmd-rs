//! Typed single-Catalog engine-operation completeness.
use crate::{portable::PublicationPlan, snapshot::ConfigurationSnapshot};
use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    postgres::Renderer,
    schema::{self, DbSchema, PhysicalTable, SqlType, physical_tables},
};
use ibcmd_restructure_engine::restructure::plan::TablePlan;
use std::collections::{BTreeMap, BTreeSet};

pub(in crate::postgres_apply) fn models(bytes: &[u8]) -> Result<BTreeMap<String, PhysicalTable>> {
    let schema = DbSchema::parse_strict(bytes)?;
    let mut models = BTreeMap::new();
    for position in 0..schema.len() {
        let owner = schema.view(position)?;
        let mut tables = physical_tables(&owner)?;
        let mut indexes = schema::declared_indexes_lossless(&owner, None)?;
        indexes.extend(
            schema::implicit_indexes(&owner, None)?
                .into_iter()
                .filter(|index| !index.name.is_empty()),
        );
        tables
            .first_mut()
            .context("missing physical owner table")?
            .indexes = indexes;
        for (table, sub) in tables.iter_mut().skip(1).zip(owner.subtables()?) {
            let mut indexes = schema::implicit_indexes(&sub, Some(&owner))?;
            indexes.extend(schema::declared_indexes_lossless(&sub, Some(&owner))?);
            table.indexes = indexes;
        }
        for table in tables {
            ensure!(
                models
                    .insert(table.name.to_ascii_lowercase(), table)
                    .is_none(),
                "duplicate declared PostgreSQL table model"
            );
        }
    }
    Ok(models)
}

pub(in crate::postgres_apply) struct Table {
    pub operation: TablePlan,
    pub old: Option<PhysicalTable>,
    pub new: PhysicalTable,
}
pub(in crate::postgres_apply) struct Layout {
    pub tables: Vec<Table>,
    pub created: Vec<String>,
}

pub(super) fn require_additive(prior: &PhysicalTable, next: &PhysicalTable) -> Result<()> {
    let added = next
        .columns
        .iter()
        .filter(|column| !prior.columns.iter().any(|old| old.name == column.name))
        .collect::<Vec<_>>();
    let same_relation = prior.name == next.name;
    let retained_columns_match = prior.columns.iter().eq(next
        .columns
        .iter()
        .filter(|column| prior.columns.iter().any(|old| old.name == column.name)));
    let [addition] = added.as_slice() else {
        anyhow::bail!("existing PostgreSQL Catalog requires exactly one new column")
    };
    let measured_string = matches!(addition.sql_type,SqlType::NVarChar(n) if n>0);
    ensure!(
        same_relation
            && prior.inline_pk.is_some()
            && prior.inline_pk == next.inline_pk
            && prior.indexes == next.indexes
            && prior.implicit_prefix == next.implicit_prefix
            && retained_columns_match
            && prior
                .columns
                .iter()
                .filter(|c| c.sql_type == SqlType::Timestamp)
                .count()
                == 1
            && measured_string
            && !addition.nullable
            && !addition.identity,
        "existing PostgreSQL Catalog has unmeasured column or index transition"
    );
    Ok(())
}
impl Layout {
    pub(in crate::postgres_apply) fn prepare(
        source: &ConfigurationSnapshot,
        plan: &PublicationPlan,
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
                    && table.indexes == operation.table.indexes
                    && table.implicit_prefix == operation.table.implicit_prefix,
                "structural table differs from canonical schema"
            );
            ensure!(
                !inventory.contains(&format!("{name}ng")),
                "PostgreSQL new-generation table already exists"
            );
            renderer.create_table(table, "NG")?;
            let original = if operation.create {
                ensure!(
                    !old.contains_key(&name) && !inventory.contains(&name),
                    "new structural table already exists"
                );
                created.insert(name.clone());
                None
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
                Some(original.clone())
            };
            tables.push(Table {
                operation: operation.clone(),
                old: original,
                new: table.clone(),
            });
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
        ensure!(
            tables.len() == 1 && created.is_empty(),
            "existing PostgreSQL Catalog requires one retained relation rebuild"
        );
        let table = &tables[0];
        let prior = table
            .old
            .as_ref()
            .context("missing original Catalog model")?;
        require_additive(prior, &table.new)?;
        Ok(Some(Self {
            tables,
            created: created.into_iter().collect(),
        }))
    }
}
