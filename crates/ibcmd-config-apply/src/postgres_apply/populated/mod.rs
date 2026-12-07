//! Populated typed S1 transition with a retained original MVCC generation.
mod copy;
mod finalization;
mod index_types;
pub(super) mod layout;
mod namespace;
mod prepared;
mod restore;
mod rows;

pub(super) use finalization::FinalizationImage;
pub(super) use prepared::{Postimage, Prepared, Recovery, read_postimage};
pub(super) fn catalog_lockset() -> Vec<&'static str> {
    namespace::catalogs()
}

pub(super) use namespace::require_resolved_generation;

use super::{physical, repair};
use crate::{
    portable::StructuralFacts, restructure::plan::PREDEFINED_STATE_TABLE_KIND,
    snapshot::ConfigurationSnapshot, sql::postgres::PgConnection,
};
use anyhow::{Result, ensure};
use ibcmd_restructure::postgres::Renderer;
use std::collections::BTreeSet;

pub(super) fn facts(
    connection: &mut PgConnection,
    source: &ConfigurationSnapshot,
    binding: &str,
    inventory: &BTreeSet<String>,
    renderer: &Renderer,
) -> Result<StructuralFacts> {
    let declared = layout::models(&source.published_schema)?;
    let core = repair::core_relations()?;
    let expected = core
        .iter()
        .cloned()
        .chain(declared.keys().cloned())
        .collect::<BTreeSet<_>>();
    ensure!(
        &expected == inventory,
        "unclassified PostgreSQL relation inventory (missing {:?}, unexpected {:?})",
        expected.difference(inventory).collect::<Vec<_>>(),
        inventory.difference(&expected).collect::<Vec<_>>()
    );
    let prefix = PREDEFINED_STATE_TABLE_KIND.to_ascii_lowercase();
    let mut predefined = BTreeSet::new();
    for (name, model) in declared.iter().filter(|(name, _)| !core.contains(*name)) {
        physical::require_column_inventory(connection, model)?;
        let state_owner = name.strip_prefix('_').unwrap_or(name);
        if state_owner.strip_prefix(&prefix).is_some_and(|number| {
            !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
        }) {
            physical::verify_structure_at(
                connection,
                model,
                renderer,
                &crate::snapshot::postgres::RelationName::public(name)?,
            )?;
            if physical::row_count(connection, name)? != 0 {
                predefined.insert(
                    model
                        .name
                        .strip_prefix('_')
                        .unwrap_or(&model.name)
                        .to_owned(),
                );
            }
        }
    }
    StructuralFacts::verified(source, binding.to_owned(), predefined)
}
