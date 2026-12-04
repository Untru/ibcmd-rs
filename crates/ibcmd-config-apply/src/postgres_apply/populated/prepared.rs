//! Retain the exact old generation, copy typed values and seal both sides.
use super::super::{empty, enum_order, physical, shape};
use super::{
    copy::Copy,
    index_types::{self, IndexType, Rename},
    layout::Layout,
    namespace::{self, Lease, Owned},
    rows::{self, State},
};
use crate::{
    portable::PublicationPlan,
    snapshot::{ConfigurationSnapshot, postgres::RelationName},
    sql::postgres::PgConnection,
};
use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{postgres::Renderer, schema::PhysicalTable};
use ibcmd_restructure_engine::restructure::bootstrap::EnumOrderTransition;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{File, OpenOptions},
    io::Write,
    path::Path,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::postgres_apply) struct Image {
    pub model: String,
    pub(super) state: State,
    pub facts: shape::Facts,
    pub(super) index_types: Vec<IndexType>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::postgres_apply) struct Recovery {
    pub(super) lease: Lease,
    pub public_oid: i64,
    pub before: Vec<Image>,
    pub created: Vec<String>,
    pub touched: Vec<String>,
    pub output: [u8; 32],
    pub(super) index_renames: Vec<Rename>,
    binding: [u8; 32],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::postgres_apply) struct Postimage {
    pub(super) namespace: Owned,
    pub retained: Vec<Image>,
    pub public: Vec<Image>,
    pub public_identities: Vec<serde_json::Value>,
}

pub(in crate::postgres_apply) struct Prepared {
    pub tables: Vec<PhysicalTable>,
    pub recovery: Recovery,
    old: BTreeMap<String, PhysicalTable>,
    copy: BTreeMap<String, Copy>,
    expected: BTreeMap<String, (u64, [u8; 32])>,
    pub post: Option<Postimage>,
}

struct Candidate {
    old: Option<PhysicalTable>,
    new: PhysicalTable,
    projection: Option<Copy>,
}

fn reference_projections(
    schema: &[u8],
    changes: &[EnumOrderTransition],
    renderer: &Renderer,
) -> Result<Vec<(PhysicalTable, Copy)>> {
    let references = enum_order::reference_tables(schema, changes)?;
    if references.is_empty() {
        return Ok(Vec::new());
    }
    let models = empty::models(schema)?;
    let enum_names = enum_order::changed_names(changes);
    references
        .into_iter()
        .map(|table| {
            let name = table.definition.name.to_ascii_lowercase();
            ensure!(
                !enum_names.contains(&name),
                "dependent reference aliases generated Enum table"
            );
            let model = models
                .get(&name)
                .context("Enum dependent table absent from canonical schema")?;
            let projection = Copy::reference_reduction(&table, model, renderer)?;
            Ok((model.clone(), projection))
        })
        .collect()
}

/// Recheck the complete candidate census under the publication locks. A
/// data-only reduction may not leave a matching active reference behind.
pub(in crate::postgres_apply) fn require_reference_absence(
    c: &mut PgConnection,
    schema: &[u8],
    changes: &[EnumOrderTransition],
    renderer: &Renderer,
) -> Result<()> {
    for (model, projection) in reference_projections(schema, changes, renderer)? {
        crate::cancel::check()?;
        let relation = RelationName::public(&model.name.to_ascii_lowercase())?;
        physical::verify_structure_at(c, &model, renderer, &relation)?;
        ensure!(
            !projection.has_reference_matches(c, &relation)?,
            "removed Enum reference remains in PostgreSQL relation"
        );
    }
    Ok(())
}

/// A resident reduction artifact must retain exactly schema-bound relations
/// that actually contained an active matching reference. The caller has
/// already verified the complete sealed private postimage and its catalog.
pub(in crate::postgres_apply) fn require_reference_originals(
    c: &mut PgConnection,
    schema: &[u8],
    changes: &[EnumOrderTransition],
    renderer: &Renderer,
    private: &[RelationName],
) -> Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    let mut originals = private
        .iter()
        .map(|relation| (relation.name(), relation))
        .collect::<BTreeMap<_, _>>();
    ensure!(
        originals.len() == private.len(),
        "duplicate retained Enum reference relation"
    );
    for (model, projection) in reference_projections(schema, changes, renderer)? {
        let name = model.name.to_ascii_lowercase();
        if let Some(relation) = originals.remove(name.as_str()) {
            ensure!(
                projection.has_reference_matches(c, relation)?,
                "retained Enum original has no matching active reference"
            );
        }
    }
    ensure!(
        originals.is_empty(),
        "unbound retained Enum original relation"
    );
    Ok(())
}

fn candidates(
    c: &mut PgConnection,
    source: &ConfigurationSnapshot,
    plan: &PublicationPlan,
    inventory: &BTreeSet<String>,
    renderer: &Renderer,
) -> Result<(Vec<Candidate>, Vec<String>)> {
    if let Some(layout) = Layout::prepare(source, plan, inventory, renderer)? {
        let mut has_data = false;
        let mut tables = Vec::new();
        for table in layout.tables {
            let projection = if let Some(old) = &table.old {
                if physical::row_count(c, &old.name.to_ascii_lowercase())? > 0 {
                    has_data = true;
                    Some(Copy::new(&table.operation, old, &table.new, renderer)?)
                } else {
                    None
                }
            } else {
                ensure!(
                    table.operation.insert_columns.is_empty()
                        && table.operation.copy_values.is_empty(),
                    "created table has an unconsumed data mapping"
                );
                None
            };
            tables.push(Candidate {
                old: table.old,
                new: table.new,
                projection,
            });
        }
        return Ok(if has_data {
            (tables, layout.created)
        } else {
            (Vec::new(), Vec::new())
        });
    }
    let mut tables = Vec::new();
    for (model, projection) in reference_projections(
        &source.published_schema,
        plan.enum_order_transitions(),
        renderer,
    )? {
        crate::cancel::check()?;
        let name = model.name.to_ascii_lowercase();
        ensure!(
            inventory.contains(&name),
            "missing PostgreSQL Enum dependent relation"
        );
        let relation = RelationName::public(&name)?;
        physical::verify_structure_at(c, &model, renderer, &relation)?;
        if projection.has_reference_matches(c, &relation)? {
            ensure!(
                !inventory.contains(&format!("{name}ng")),
                "PostgreSQL Enum dependent new generation already exists"
            );
            ensure!(
                model.columns.iter().all(|column| !column.identity),
                "populated identity state requires a measured PostgreSQL Enum reduction policy"
            );
            renderer.create_table(&model, "NG")?;
            tables.push(Candidate {
                old: Some(model.clone()),
                new: model,
                projection: Some(projection),
            });
        }
    }
    Ok((tables, Vec::new()))
}

impl Recovery {
    fn digest(
        context: &str,
        before: &[Image],
        created: &[String],
        touched: &[String],
        output: [u8; 32],
        renames: &[Rename],
    ) -> Result<[u8; 32]> {
        let mut digest = Sha256::new();
        digest.update(context.as_bytes());
        digest.update(serde_json::to_vec(&(
            before, created, touched, output, renames,
        ))?);
        Ok(digest.finalize().into())
    }
    pub(in crate::postgres_apply) fn require_binding(
        &self,
        source: &ConfigurationSnapshot,
        context: &str,
    ) -> Result<()> {
        ensure!(
            self.binding
                == Self::digest(
                    context,
                    &self.before,
                    &self.created,
                    &self.touched,
                    self.output,
                    &self.index_renames,
                )?,
            "retained PostgreSQL source binding differs"
        );
        let generation = source
            .validate()?
            .staged
            .context("retained recovery source has no staged generation")?
            .generation;
        self.lease.require_source(
            generation,
            source.fingerprint()?,
            &format!("{:x}", Sha256::digest(self.binding)),
        )
    }
    pub(in crate::postgres_apply) fn names(&self) -> Vec<String> {
        self.before.iter().map(|i| i.model.clone()).collect()
    }
}

impl Prepared {
    pub(in crate::postgres_apply) fn namespace_name(&self) -> String {
        self.recovery.lease.name()
    }
    pub(in crate::postgres_apply) fn prepare(
        c: &mut PgConnection,
        source: &ConfigurationSnapshot,
        plan: &PublicationPlan,
        binding: &str,
        inventory: &BTreeSet<String>,
        renderer: &Renderer,
    ) -> Result<Option<Self>> {
        let (candidates, created) = candidates(c, source, plan, inventory, renderer)?;
        if candidates.is_empty() {
            return Ok(None);
        }
        let mut before = Vec::new();
        let mut old = BTreeMap::new();
        let mut copy = BTreeMap::new();
        let mut expected = BTreeMap::new();
        let mut tables = Vec::new();
        let mut index_renames = Vec::new();
        for table in candidates {
            let name = table.new.name.to_ascii_lowercase();
            if let Some(original) = table.old {
                let relation = RelationName::public(&name)?;
                physical::verify_structure_at(c, &original, renderer, &relation)?;
                let state = State::read(c, &relation)?;
                let facts = shape::read_at(c, &original, &relation)?;
                let index_types = facts.index_identities().to_vec();
                index_renames.extend(index_types::plan(
                    c,
                    &index_types,
                    &original,
                    plan.generation(),
                    renderer,
                )?);
                if state.rows > 0 {
                    let projection = table.projection.context("missing populated typed copy")?;
                    expected.insert(name.clone(), projection.expected(c, &relation)?);
                    copy.insert(name.clone(), projection);
                } else {
                    ensure!(
                        table.projection.is_none(),
                        "populated source unexpectedly became empty"
                    );
                }
                before.push(Image {
                    model: name.clone(),
                    state,
                    facts,
                    index_types,
                });
                old.insert(name.clone(), original);
            } else {
                ensure!(
                    table.projection.is_none(),
                    "created table has an unconsumed data mapping"
                );
            }
            tables.push(table.new);
        }
        rows::require_unshared_dependents(
            c,
            &before.iter().map(|i| i.state.table_oid).collect::<Vec<_>>(),
        )?;
        let touched = tables
            .iter()
            .map(|t| t.name.to_ascii_lowercase())
            .collect::<Vec<_>>();
        let output = plan.output().fingerprint()?;
        let digest =
            Recovery::digest(binding, &before, &created, &touched, output, &index_renames)?;
        let lease = Lease::new(
            c,
            plan.generation(),
            source.fingerprint()?,
            format!("{:x}", Sha256::digest(digest)),
        )?;
        lease.preflight(c, renderer)?;
        let recovery = Recovery {
            lease,
            public_oid: namespace::oid(c, "public")?,
            before,
            created,
            touched,
            output,
            index_renames,
            binding: digest,
        };
        recovery.require_binding(source, binding)?;
        Ok(Some(Self {
            tables,
            recovery,
            old,
            copy,
            expected,
            post: None,
        }))
    }
    pub(in crate::postgres_apply) fn binding(&self) -> [u8; 32] {
        self.recovery.binding
    }
    pub(in crate::postgres_apply) fn execute(
        &mut self,
        c: &mut PgConnection,
        renderer: &Renderer,
    ) -> Result<()> {
        for image in &self.recovery.before {
            image.state.require_current(c)?;
            let model = self
                .old
                .get(&image.model)
                .context("old typed model missing")?;
            ensure!(
                shape::read_at(c, model, &image.state.relation)? == image.facts,
                "retained source catalog changed before publication"
            );
            shape::witness(c, model, &image.facts, renderer)?;
            ensure!(
                index_types::read(c, &image.state.relation)? == image.index_types,
                "source index type facts changed"
            );
        }
        let owned = self.recovery.lease.create(c, renderer)?;
        owned.require_inventory(c, &[])?;
        for table in &self.tables {
            crate::cancel::check()?;
            for sql in renderer.create_table(table, "NG")? {
                c.query(&sql, &mut |_| Ok(()))?;
            }
            let mut generated = table.clone();
            generated.name.push_str("NG");
            for index in &mut generated.indexes {
                index.name.push_str("NG");
            }
            physical::verify_created(c, &generated, renderer)?;
            let name = table.name.to_ascii_lowercase();
            if let Some(copy) = self.copy.get(&name) {
                copy.execute(
                    c,
                    &RelationName::public(&name)?,
                    &RelationName::public(&generated.name.to_ascii_lowercase())?,
                )?;
                let state = State::read(
                    c,
                    &RelationName::public(&generated.name.to_ascii_lowercase())?,
                )?;
                let (rows, digest) = *self
                    .expected
                    .get(&name)
                    .context("typed expected copy missing")?;
                state.require_values(rows, digest)?;
            }
        }
        let mut retained = Vec::new();
        for image in &self.recovery.before {
            crate::cancel::check()?;
            image.state.require_current(c)?;
            let renames = index_types::for_types(&self.recovery.index_renames, &image.index_types);
            index_types::execute(c, &image.state.relation, &renames, false)?;
            c.query(
                &format!(
                    "ALTER TABLE {} SET SCHEMA {}",
                    image.state.relation.quoted()?,
                    renderer.identifier(owned.name())?
                ),
                &mut |_| Ok(()),
            )?;
            let relation = owned.relation(&image.model)?;
            let state = State::read(c, &relation)?;
            image.state.require_same_records(&state)?;
            let moved_model =
                index_types::renamed_model(self.old.get(&image.model).unwrap(), &renames);
            let facts = shape::read_retained(
                c,
                &moved_model,
                &relation,
                &image.facts,
                &index_types::names(&renames),
                shape::NamespaceMove {
                    source_schema: "public",
                    source_oid: self.recovery.public_oid,
                    destination_schema: owned.name(),
                    destination_oid: owned.oid(),
                },
            )?;
            let moved_types = facts.index_identities().to_vec();
            retained.push(Image {
                model: image.model.clone(),
                state,
                facts,
                index_types: moved_types,
            });
        }
        owned.require_inventory(
            c,
            &retained
                .iter()
                .map(|i| (i.model.clone(), i.state.table_oid))
                .collect::<Vec<_>>(),
        )?;
        let mut public = Vec::new();
        for table in &self.tables {
            for sql in renderer.publish_generation(table, "NG")? {
                crate::cancel::check()?;
                c.query(&sql, &mut |_| Ok(()))?;
            }
            let name = table.name.to_ascii_lowercase();
            let relation = RelationName::public(&name)?;
            physical::verify_structure_at(c, table, renderer, &relation)?;
            let facts = shape::read_at(c, table, &relation)?;
            let index_types = facts.index_identities().to_vec();
            public.push(Image {
                model: name,
                state: State::read(c, &relation)?,
                facts,
                index_types,
            });
        }
        self.post = Some(Postimage {
            namespace: owned,
            retained,
            public,
            public_identities: physical::relation_identities(c)?,
        });
        self.verify_images(c, renderer)?;
        let post = self.post.as_mut().unwrap();
        let digest = post.digest()?;
        post.namespace.seal(c, renderer, digest)?;
        self.verify(c, renderer)
    }
    pub(in crate::postgres_apply) fn verify(
        &self,
        c: &mut PgConnection,
        renderer: &Renderer,
    ) -> Result<()> {
        let post = self.post.as_ref().context("populated postimage missing")?;
        post.namespace.require_seal(post.digest()?)?;
        self.verify_images(c, renderer)
    }
    fn verify_images(&self, c: &mut PgConnection, renderer: &Renderer) -> Result<()> {
        let post = self
            .post
            .as_ref()
            .context("populated PostgreSQL execution has no postimage")?;
        ensure!(
            physical::relation_identities(c)? == post.public_identities,
            "populated publication changed public relation identities"
        );
        ensure!(
            post.public.len() == self.tables.len()
                && post.retained.len() == self.recovery.before.len(),
            "populated structural operations were not consumed"
        );
        post.namespace.require_inventory(
            c,
            &post
                .retained
                .iter()
                .map(|i| (i.model.clone(), i.state.table_oid))
                .collect::<Vec<_>>(),
        )?;
        for image in &post.retained {
            image.state.require_current(c)?;
            let before = self
                .recovery
                .before
                .iter()
                .find(|i| i.model == image.model)
                .context("original retained image missing")?;
            let renames = index_types::for_types(&self.recovery.index_renames, &before.index_types);
            let model = index_types::renamed_model(
                self.old.get(&image.model).context("old model missing")?,
                &renames,
            );
            let facts = shape::read_retained(
                c,
                &model,
                &image.state.relation,
                &before.facts,
                &index_types::names(&renames),
                shape::NamespaceMove {
                    source_schema: "public",
                    source_oid: self.recovery.public_oid,
                    destination_schema: post.namespace.name(),
                    destination_oid: post.namespace.oid(),
                },
            )?;
            ensure!(
                facts == image.facts && facts.index_identities() == image.index_types,
                "retained generation catalog or public index-type postimage changed"
            );
        }
        for (table, image) in self.tables.iter().zip(&post.public) {
            physical::verify_structure_at(c, table, renderer, &image.state.relation)?;
            image.state.require_current(c)?;
            if let Some((rows, digest)) = self.expected.get(&image.model) {
                image.state.require_values(*rows, *digest)?;
            } else {
                ensure!(
                    image.state.rows == 0,
                    "unexpected data in a planned empty PostgreSQL generation"
                );
            }
            ensure!(
                shape::read_at(c, table, &image.state.relation)? == image.facts,
                "populated public catalog postimage changed"
            );
            ensure!(
                index_types::read(c, &image.state.relation)? == image.index_types,
                "new public index type postimage changed"
            );
        }
        Ok(())
    }
    pub(in crate::postgres_apply) fn seal(&self, dir: &Path) -> Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join("populated-postimage.json"))?;
        serde_json::to_writer(
            &mut file,
            self.post.as_ref().context("populated postimage missing")?,
        )?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        Ok(())
    }
}

impl Postimage {
    pub(in crate::postgres_apply) fn digest(&self) -> Result<[u8; 32]> {
        let mut digest = Sha256::new();
        digest.update(self.namespace.binding()?);
        digest.update(serde_json::to_vec(&(&self.retained, &self.public))?);
        digest.update(serde_json::to_vec(&self.public_identities)?);
        Ok(digest.finalize().into())
    }
}

pub(in crate::postgres_apply) fn read_postimage(dir: &Path) -> Result<Postimage> {
    Ok(serde_json::from_reader(File::open(
        dir.join("populated-postimage.json"),
    )?)?)
}
