//! Recover measured File publications using the same single-writer, atomic
//! generation as apply. A pending table name alone is never permission to
//! remove it; both native declarations and physical definitions must agree.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::{Cell, Mutation, TableDefinition, Timestamp, WriteSession, open_for_write};
use ibcmd_restructure::initial::{InitialTableRows, InitialValue};
use ibcmd_restructure::schema::{DbSchema, physical_tables};
use ibcmd_restructure_engine::restructure::storage;
use serde::Serialize;

use crate::portable::{PublicationPlan, plan_first_with_empty_extension_store};
use crate::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
use crate::snapshot::StoredTimestamp;
use crate::snapshot::repair::pending_seed::{
    is_default_activation, native_generated_identity, require_default_activation,
};
use crate::snapshot::{
    file,
    repair::{Disposition, classify},
};

// The native restructuring state machine names the physical pending generation
// by appending this suffix to each logical table and subtable's physical name.
const NEW_GENERATION_SUFFIX: &str = "NG";

#[derive(Debug, Serialize)]
pub struct FileRepairReport {
    pub operation: &'static str,
    pub backend: &'static str,
    pub nothing_to_repair: bool,
    pub rolled_back_tables: usize,
    pub backup: Option<PathBuf>,
}

fn relation_names(schema: &DbSchema) -> Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for position in 0..schema.len() {
        let owner = schema.view(position)?;
        let name = format!("_{}", owner.name()).to_uppercase();
        ensure!(
            names.insert(name.clone()),
            "duplicate schema relation {name}"
        );
        for sub in owner.subtables()? {
            let name = format!("_{}_{}", owner.name(), sub.name()).to_uppercase();
            ensure!(
                names.insert(name.clone()),
                "duplicate schema relation {name}"
            );
        }
    }
    Ok(names)
}

pub(super) fn require_first_core_schema(old: &DbSchema) -> Result<()> {
    let reference = DbSchema::parse(super::initial::CORE_SCHEMA)?;
    ensure!(
        old.len() == reference.len(),
        "created generation is not a measured first File publication"
    );
    let mut assigned = BTreeSet::new();
    let mut names = BTreeSet::new();
    for position in 0..old.len() {
        let actual = old.view(position)?;
        let expected = reference.named(actual.name())?;
        ensure!(
            names.insert(actual.name())
                && assigned.insert(actual.number()?)
                && actual.same_definition_except_number(&expected),
            "created generation has an unclassified original core relation {}",
            actual.name()
        );
    }
    Ok(())
}

/// The complete clean-room core catalog is already the File create seed.
/// Verify all 70 ordinary tables, including service tables not in DBSchema,
/// without relying on a guessed suffix or a debug description string.
fn require_core_catalog(session: &WriteSession) -> Result<BTreeSet<String>> {
    let mut image = Vec::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("../../../../tests/fixtures/file-infobase/ru-empty.1CD.gz")[..],
    )
    .read_to_end(&mut image)?;
    let expected = ibcmd_filedb::catalog_from_image(image)?;
    let mut names = BTreeSet::new();
    for definition in expected {
        let actual = session
            .table(&definition.name)
            .with_context(|| format!("old File relation {} is missing", definition.name))?;
        ensure!(
            actual.fields == definition.fields && actual.indexes == definition.indexes,
            "old File relation {} differs from the measured core definition",
            definition.name
        );
        ensure!(
            names.insert(definition.name),
            "duplicate core catalog relation"
        );
    }
    Ok(names)
}

pub(super) fn require_settled_core_catalog(session: &WriteSession) -> Result<()> {
    let core = require_core_catalog(session)?;
    ensure!(
        session.tables().count() == core.len(),
        "unclassified File relations remain after first repair"
    );
    Ok(())
}

fn validate_pending_catalog(
    session: &mut WriteSession,
    old: &DbSchema,
    pending: &DbSchema,
    plan: &PublicationPlan,
    native_clock: Timestamp,
) -> Result<BTreeSet<String>> {
    let old_names = require_core_catalog(session)?;
    ensure!(
        relation_names(old)?.is_subset(&old_names),
        "old schema does not match the measured core catalog"
    );
    let live = session
        .tables()
        .map(|table| table.name.clone())
        .collect::<BTreeSet<_>>();
    ensure!(
        old_names.is_subset(&live),
        "an old published File relation is missing"
    );
    let mut created = BTreeSet::new();
    let mut generated_ids = BTreeSet::new();
    let final_schema = DbSchema::parse(&plan.output().published_schema)?;
    let planned: BTreeMap<_, _> = plan
        .created_tables()
        .iter()
        .map(|table| (table.name.clone(), table))
        .collect();
    for position in 0..pending.len() {
        let declaration = pending.view(position)?;
        let intended = final_schema.named(declaration.name()).with_context(|| {
            format!(
                "pending schema relation {} is not in the intended configuration",
                declaration.name()
            )
        })?;
        ensure!(
            declaration.number()? == intended.number()?
                && declaration.same_definition_except_number(&intended),
            "pending schema relation {} differs from the intended configuration",
            declaration.name()
        );
        for physical in physical_tables(&declaration)? {
            ensure!(
                planned.contains_key(&physical.name),
                "pending relation {} is not a planned first creation",
                physical.name
            );
            let definition = super::tables::definition(pending, &physical)?;
            let name = format!("{}{NEW_GENERATION_SUFFIX}", definition.name.to_uppercase());
            ensure!(
                !old_names.contains(&name) && created.insert(name.clone()),
                "ambiguous pending File relation {name}"
            );
            let actual = session
                .table(&name)
                .with_context(|| format!("declared pending File relation {name} is absent"))?;
            // Status 200 can be captured while native fills a relation and
            // builds its remaining indexes. The 8.5 enumeration witness has
            // the full physical field declaration and first index, but the
            // final ByOrder index is not yet present. A missing trailing
            // sequence is not an unknown index; an absent first index,
            // changed/reordered field or extra index still refuses.
            ensure!(
                actual.fields == definition.fields
                    && (definition.indexes.is_empty() || !actual.indexes.is_empty())
                    && definition.indexes.starts_with(&actual.indexes),
                "pending File relation {name} differs from its declared definition"
            );
            validate_pending_records(
                session,
                &name,
                &definition,
                plan.initial_rows_for(&physical.name),
                native_clock,
                &mut generated_ids,
            )?;
        }
    }
    let observed = live
        .difference(&old_names)
        .cloned()
        .collect::<BTreeSet<_>>();
    ensure!(
        created == observed,
        "unclassified pending File catalog (declared {}, observed {})",
        created.len(),
        observed.len()
    );
    Ok(created)
}

fn validate_pending_records(
    session: &mut WriteSession,
    name: &str,
    definition: &TableDefinition,
    group: Option<&InitialTableRows>,
    native_clock: Timestamp,
    generated_ids: &mut BTreeSet<Vec<u8>>,
) -> Result<()> {
    let actual = session.rows(name)?;
    if actual.is_empty() {
        return Ok(());
    }
    let group = group.with_context(|| {
        format!("pending File relation {name} contains unplanned application rows")
    })?;
    let expected = super::tables::initial_records(definition, Some(group))?;
    ensure!(
        actual.len() <= expected.len(),
        "pending File relation {name} has extra initial records"
    );
    for (record, (expected, typed)) in actual.iter().zip(expected.iter().zip(group.rows())) {
        ensure!(
            record.len() == expected.len() && record.len() == typed.len(),
            "pending File record width changed"
        );
        for (index, (actual, (expected, typ))) in
            record.iter().zip(expected.iter().zip(typed)).enumerate()
        {
            let valid = match typ {
                value if native_generated_identity(group, value) => match actual {
                    Cell::Binary(id) => {
                        id.len() == 16
                            && id.iter().any(|byte| *byte != 0)
                            && generated_ids.insert(id.clone())
                    }
                    _ => false,
                },
                // Native's Node update clock equals its pending mobile Files
                // generation's physically retained operation clock.
                InitialValue::DateTime(_) => actual == &Cell::DateTime(native_clock),
                InitialValue::Blob(bytes) if is_default_activation(bytes) => {
                    let Cell::Binary(observed) = actual else {
                        anyhow::bail!("pending activation condition is not binary")
                    };
                    require_default_activation(bytes, observed)?;
                    true
                }
                _ => actual == expected,
            };
            ensure!(
                valid,
                "pending File seed {name}.{} differs from its typed initial row",
                definition.fields[index].name
            );
        }
    }
    Ok(())
}

/// The four native modes have the same measured outcome for the settled and
/// first Status=200 states. Other state-machine branches remain refused until
/// independently implemented; this function never invokes a platform binary.
pub fn repair(path: &Path) -> Result<FileRepairReport> {
    repair_with_profile(path, None)
}

pub fn repair_with_profile(
    path: &Path,
    profile: Option<BootstrapProfile>,
) -> Result<FileRepairReport> {
    let mut session = open_for_write(path)?;
    let source = file::read_raw(&mut session)?;
    let mut report = FileRepairReport {
        operation: "infobase config repair",
        backend: "file-infobase-own-repair",
        nothing_to_repair: true,
        rolled_back_tables: 0,
        backup: None,
    };
    let disposition = classify(&source.configuration)?;
    let Disposition::RollbackCreated(pending) = disposition else {
        source.require_current(&session)?;
        return Ok(report);
    };
    let old = DbSchema::parse(&source.configuration.published_schema)?;
    require_first_core_schema(&old)?;
    super::initial::require_environment(&mut session, &source.configuration)?;
    let mut output = source.configuration.clone();
    output.schema_storage[0].status = storage::STATUS_IDLE;
    output.schema_storage[0].new_generation_created = storage::EMPTY_GENERATION.to_vec();
    let settled = matches!(classify(&output)?, Disposition::Settled);
    ensure!(settled, "recovered File state is not settled");
    let (projected, pending_files) = super::resume::project_from(&source, &output)?;
    let profile = profile
        .map(Ok)
        .unwrap_or_else(|| super::infer_profile(&projected.configuration))?;
    let now = StoredTimestamp::File(ibcmd_filedb::Timestamp::now_local()?.0);
    let plan = plan_first_with_empty_extension_store(
        &projected.configuration,
        &BootstrapOptions {
            profile,
            ..BootstrapOptions::default()
        },
        &now,
        None,
    )?;
    let pending_files = pending_files.context("missing first prepublication service records")?;
    pending_files.require_plan(&plan)?;
    let StoredTimestamp::File(clock) = pending_files.mobile_clock() else {
        anyhow::bail!("File pending mobile clock has a foreign representation")
    };
    ibcmd_restructure::initial::InitialDateTime::from_bcd(*clock)?;
    let created = validate_pending_catalog(&mut session, &old, &pending, &plan, Timestamp(*clock))?;
    let schemas = super::schema_storage(&session, &output)?;
    let mut mutations = created
        .iter()
        .map(|name| Mutation::Drop { table: name })
        .collect::<Vec<_>>();
    mutations.push(Mutation::Rows {
        table: "SCHEMASTORAGE",
        rows: &schemas,
    });
    source.require_current(&session)?;
    let reports =
        session.mutate_at_snapshot_guarded(source.source_identity(), &mutations, |_| {
            crate::cancel::check().map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))
        })?;
    report.nothing_to_repair = false;
    report.rolled_back_tables = created.len();
    report.backup = reports.first().map(|receipt| receipt.backup.clone());
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn created_generation_repair_preserves_all_other_rows_and_refuses_catalog_drift() {
        let profile = BootstrapProfile::Platform85;
        let scratch = super::super::structural::tests::first_catalog_stage(profile);
        let path = scratch.0.join("1Cv8.1CD");
        let mut session = open_for_write(&path).unwrap();
        let original = file::read(&mut session).unwrap();
        let now = StoredTimestamp::File(ibcmd_filedb::Timestamp::now_local().unwrap().0);
        let initial_plan = plan_first_with_empty_extension_store(
            &original.configuration,
            &BootstrapOptions {
                profile,
                ..BootstrapOptions::default()
            },
            &now,
            None,
        )
        .unwrap();
        let staged = session.config_rows("CONFIGSAVE").unwrap();
        let active = staged
            .iter()
            .map(|row| {
                let mut row = row.clone();
                row.file_name.push_str(
                    ibcmd_restructure::service_cache::configuration_rows::PREPUBLICATION_SUFFIX,
                );
                row
            })
            .collect::<Vec<_>>();
        let intended = DbSchema::parse(&initial_plan.output().published_schema).unwrap();
        let entry = intended
            .tables()
            .iter()
            .find(|entry| {
                let table = ibcmd_restructure::schema::TableView::new(entry).unwrap();
                initial_plan
                    .created_tables()
                    .iter()
                    .any(|physical| physical.name == format!("_{}", table.name()))
                    && table.subtables().unwrap().is_empty()
            })
            .unwrap();
        let pending = DbSchema::from_tables(vec![entry.clone()]);
        let physical = physical_tables(&pending.view(0).unwrap())
            .unwrap()
            .remove(0);
        let mut definition = super::super::tables::definition(&pending, &physical).unwrap();
        let rows = super::super::tables::initial_records(
            &definition,
            initial_plan.initial_rows_for(&definition.name),
        )
        .unwrap();
        definition.name = format!("{}{NEW_GENERATION_SUFFIX}", definition.name.to_uppercase());
        assert!(definition.indexes.len() > 1);
        // A genuine status-200 generation may not yet have its trailing
        // secondary index. The schema still declares the full definition.
        definition.indexes.pop();
        // Model the measured native preliminary mobile Files record.
        let mut files = session.config_rows("FILES").unwrap();
        let mut mobile = super::super::physical(&initial_plan.output().files)
            .unwrap()
            .into_iter()
            .find(|row| row.file_name == ibcmd_restructure::service_cache::MOBILE_VERSIONS)
            .unwrap();
        mobile.file_name.push_str("NEW");
        files.push(mobile);
        let mut interrupted = original.configuration.clone();
        interrupted.schema_storage[0].status = storage::STATUS_CREATED;
        interrupted.schema_storage[0].new_generation_created = pending.to_text();
        let schema_rows = super::super::schema_storage(&session, &interrupted).unwrap();
        let mut extra = definition.clone();
        extra.name = "_UNCLASSIFIEDNG".into();
        session
            .mutate(&[
                Mutation::Config {
                    table: "CONFIG",
                    rows: &active,
                },
                Mutation::Config {
                    table: "CONFIGSAVE",
                    rows: &staged,
                },
                Mutation::Config {
                    table: "FILES",
                    rows: &files,
                },
                Mutation::Rows {
                    table: "SCHEMASTORAGE",
                    rows: &schema_rows,
                },
                Mutation::Define {
                    definition: &definition,
                    rows: &rows,
                },
                Mutation::Define {
                    definition: &extra,
                    rows: &[],
                },
            ])
            .unwrap();

        let before = fs::read(&path).unwrap();
        let error = repair_with_profile(&path, Some(profile)).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("unclassified pending File catalog"),
            "{error:#}"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        open_for_write(&path)
            .unwrap()
            .mutate(&[Mutation::Drop { table: &extra.name }])
            .unwrap();
        // A forged declaration with a matching physical NG definition must
        // not let repair discard a relation outside the intended stage.
        let wrong = ibcmd_restructure::initial::enumeration(999, &[[0x44; 16]]).unwrap();
        let wrong_schema = DbSchema::from_tables(vec![wrong.schema_entry]);
        let mut wrong_definition =
            super::super::tables::definition(&wrong_schema, wrong.records.definition()).unwrap();
        wrong_definition.name = format!(
            "{}{NEW_GENERATION_SUFFIX}",
            wrong_definition.name.to_uppercase()
        );
        let mut bad = interrupted.clone();
        bad.schema_storage[0].new_generation_created = DbSchema::from_tables(vec![
            pending.tables()[0].clone(),
            wrong_schema.tables()[0].clone(),
        ])
        .to_text();
        let session = open_for_write(&path).unwrap();
        let bad_schema = super::super::schema_storage(&session, &bad).unwrap();
        session
            .mutate(&[
                Mutation::Rows {
                    table: "SCHEMASTORAGE",
                    rows: &bad_schema,
                },
                Mutation::Define {
                    definition: &wrong_definition,
                    rows: &[],
                },
            ])
            .unwrap();
        let before = fs::read(&path).unwrap();
        let error = repair_with_profile(&path, Some(profile)).unwrap_err();
        assert!(
            format!("{error:#}").contains("not in the intended configuration"),
            "{error:#}"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        open_for_write(&path)
            .unwrap()
            .mutate(&[
                Mutation::Drop {
                    table: &wrong_definition.name,
                },
                Mutation::Rows {
                    table: "SCHEMASTORAGE",
                    rows: &schema_rows,
                },
            ])
            .unwrap();
        let mut session = open_for_write(&path).unwrap();
        let before = file::read_raw(&mut session).unwrap();
        drop(session);
        let report = repair_with_profile(&path, Some(profile)).unwrap();
        assert_eq!(report.rolled_back_tables, 1);
        assert!(!report.nothing_to_repair);
        let mut session = open_for_write(&path).unwrap();
        assert!(session.table(&definition.name).is_none());
        let after = file::read_raw(&mut session).unwrap();
        let mut expected = before.configuration;
        expected.schema_storage[0].status = storage::STATUS_IDLE;
        expected.schema_storage[0].new_generation_created = storage::EMPTY_GENERATION.to_vec();
        assert_eq!(after.configuration, expected);
        drop(session);
        let image = fs::read(&path).unwrap();
        assert!(repair(&path).unwrap().nothing_to_repair);
        assert_eq!(fs::read(&path).unwrap(), image);
        // Continue from the exact repaired native-shaped preparation using
        // only the File writer and the portable plan; no pending aliases survive.
        let applied = super::super::apply(&path, Some(profile)).unwrap();
        assert!(!applied.nothing_to_apply);
        let mut session = open_for_write(&path).unwrap();
        let applied = file::read(&mut session).unwrap();
        assert!(applied.configuration.staged.is_empty());
        assert!(
            applied
                .configuration
                .active
                .iter()
                .all(|row| !row.name.ends_with(".new"))
        );
        assert!(
            applied
                .configuration
                .files
                .iter()
                .all(|row| !row.name.ends_with("NEW"))
        );
    }
}
