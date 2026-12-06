//! Admission of every physical operation before the outer File publication.

use std::collections::BTreeSet;

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::WriteSession;
use sha2::{Digest, Sha256};

use crate::{
    portable::PublicationPlan,
    restructure::{
        plan::Method,
        schema::{DbSchema, TableView, physical_tables},
    },
    snapshot::{file::FileSnapshot, logical_stored_row},
};

fn entries(
    schema: &DbSchema,
) -> Result<std::collections::BTreeMap<String, &ibcmd_restructure::brace::Brace>> {
    let mut entries = std::collections::BTreeMap::new();
    let mut names = BTreeSet::new();
    for entry in schema.tables() {
        let name = TableView::new(entry)?.name().to_owned();
        ensure!(
            names.insert(name.to_ascii_uppercase()),
            "File schema has duplicate or ambiguous table {name}"
        );
        entries.insert(name, entry);
    }
    Ok(entries)
}

pub(super) fn prepare(
    session: &mut WriteSession,
    source: &FileSnapshot,
    publication: &PublicationPlan,
) -> Result<Option<super::migration::OwnedMutations>> {
    let Some(plan) = publication.structural_plan() else {
        return Ok(None);
    };
    ensure!(
        publication.created_tables().is_empty(),
        "File structural and bootstrap table operations overlap"
    );
    ensure!(
        plan.method == Method::Rebuild && plan.objects.iter().all(|o| o.alter.is_empty()),
        "File has not consumed the complete structural method/alter operations"
    );
    ensure!(
        plan.new_schema == publication.output().published_schema,
        "File structural schema differs from the publication postcondition"
    );
    ensure!(
        format!(
            "{:x}",
            Sha256::digest(&source.configuration.published_schema)
        ) == plan.old_schema_sha256,
        "File structural source schema changed"
    );
    let old_names = logical_stored_row(
        "Params",
        &source.configuration.params,
        ibcmd_restructure::service_cache::DB_NAMES,
    )?
    .context("File structural source names are absent")?;
    ensure!(
        old_names.len() == plan.old_names_size
            && format!("{:x}", Sha256::digest(&old_names)) == plan.old_names_sha256,
        "File structural source names changed"
    );
    plan.require_vacant_field_columns(session.tables().flat_map(|table| {
        table
            .fields
            .iter()
            .map(move |field| (table.name.as_str(), field.name.as_str()))
    }))?;
    for (name, bytes) in [
        (
            ibcmd_restructure::service_cache::DB_NAMES,
            &plan.new_names_row,
        ),
        (
            ibcmd_restructure::service_cache::DB_NAMES_VERSION,
            &plan.names_version_row,
        ),
    ]
    .into_iter()
    .chain(
        plan.caches
            .iter()
            .map(|cache| (cache.row_name.as_str(), &cache.row)),
    ) {
        ensure!(
            logical_stored_row("Params", &publication.output().params, name)?.as_ref()
                == Some(bytes),
            "File has not consumed structural service row {name}"
        );
    }
    for state in source
        .configuration
        .schema_storage
        .iter()
        .filter(|state| state.id != 0)
    {
        ensure!(
            publication
                .output()
                .schema_storage
                .iter()
                .find(|out| out.id == state.id)
                == Some(state),
            "File structural publication changes unrelated schema state"
        );
    }
    let before = DbSchema::parse(&source.configuration.published_schema)?;
    let after = DbSchema::parse(&plan.new_schema)?;
    plan.require_read_only_relation_models(&before)?;
    for relation in plan.read_only_relations() {
        let expected = super::tables::definition(&before, relation)?;
        let actual = session
            .table(&relation.name)
            .with_context(|| format!("missing retained File companion {}", relation.name))?;
        ensure!(
            actual.fields == expected.fields && actual.indexes == expected.indexes,
            "retained File companion definition {} differs from the typed model",
            relation.name
        );
        ensure!(
            !session.tables().any(|table| table
                .name
                .eq_ignore_ascii_case(&format!("{}NG", relation.name))),
            "retained File companion has an unfinished generation"
        );
        session.verify_table_indexes(&relation.name)?;
    }
    let old = entries(&before)?;
    let new = entries(&after)?;
    let owners = plan
        .objects
        .iter()
        .map(|o| o.object.as_str())
        .collect::<BTreeSet<_>>();
    ensure!(
        owners.len() == plan.objects.len(),
        "File structural owners are duplicated"
    );
    for object in &plan.objects {
        let view = TableView::new(
            new.get(&object.object)
                .context("File structural target owner is absent")?,
        )?;
        let expected = physical_tables(&view)?
            .into_iter()
            .map(|t| t.name)
            .collect::<BTreeSet<_>>();
        let actual = object
            .tables
            .iter()
            .map(|t| t.table.name.clone())
            .collect::<BTreeSet<_>>();
        ensure!(
            expected == actual && actual.len() == object.tables.len(),
            "File structural owner {} has unconsumed physical table operations",
            object.object
        );
        if let Some(entry) = old.get(&object.object) {
            for table in physical_tables(&TableView::new(entry)?)? {
                ensure!(
                    actual.contains(&table.name),
                    "File has not consumed a dropped table {}",
                    table.name
                );
            }
        }
    }
    for (name, entry) in old
        .iter()
        .chain(new.iter())
        .filter(|(name, _)| !owners.contains(name.as_str()))
    {
        ensure!(
            old.get(name) == Some(entry) && new.get(name) == Some(entry),
            "File has not consumed schema changes outside structural owner {name}"
        );
    }
    let prepared = super::migration::prepare(
        session,
        &source.configuration.published_schema,
        &plan.new_schema,
        &plan.objects,
    )?;
    ensure!(
        prepared.source_identity() == source.source_identity(),
        "File structural preparation source changed"
    );
    Ok(Some(prepared))
}

#[cfg(test)]
pub(super) mod tests;
