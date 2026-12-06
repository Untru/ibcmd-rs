//! Typed engine-operation completeness, shared with the empty adapter.
use super::super::empty;
use crate::{portable::PublicationPlan, snapshot::ConfigurationSnapshot};
use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{postgres::Renderer, schema::PhysicalTable};
use ibcmd_restructure_engine::restructure::plan::TablePlan;
use std::collections::BTreeSet;

pub(in crate::postgres_apply) struct Table {
    pub operation: TablePlan,
    pub old: Option<PhysicalTable>,
    pub new: PhysicalTable,
}
pub(in crate::postgres_apply) struct Layout {
    pub tables: Vec<Table>,
    pub created: Vec<String>,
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
        let old = empty::models(&source.published_schema)?;
        let new = empty::models(&plan.output().published_schema)?;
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
        Ok(Some(Self {
            tables,
            created: created.into_iter().collect(),
        }))
    }
}
