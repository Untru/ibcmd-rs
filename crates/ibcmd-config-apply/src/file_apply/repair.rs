//! Measured first-generation rollback and continuation on a locked File
//! descriptor. Only empty pending relations or exact generated ordinary
//! Enumeration and predefined ScheduledJob records are admitted.

use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::Path,
};

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::{Cell, Mutation, Row, Timestamp, WriteSession, open_for_write};
use ibcmd_restructure::{
    brace::parse_row_strict,
    schema::{DbSchema, TableView, enum_main_entry, external_data_source_layout, physical_tables},
    service_cache::{
        EDS_FILE_OWNER_PREFIX, EDS_FILE_OWNER_VECTOR, MOBILE_VERSIONS, PROSPECTIVE_SERVICE_SUFFIX,
    },
};
use ibcmd_restructure_engine::restructure::{
    bootstrap::{BootstrapOptions, BootstrapProfile},
    storage,
};
use uuid::Uuid;

use crate::{
    config_repair::Report,
    portable::{PublicationPlan, plan_first},
    snapshot::{
        ConfigurationSnapshot, StoredTimestamp,
        file::{self, FileSnapshot},
        repair::{Disposition, classify, has_clones, logical_stored_row, project_idle},
    },
};

#[cfg(test)]
mod tests;

pub(super) fn measured_core_catalog() -> Result<Vec<ibcmd_filedb::TableDefinition>> {
    let mut image = Vec::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("../../../../tests/fixtures/file-infobase/ru-empty.1CD.gz")[..],
    )
    .read_to_end(&mut image)?;
    Ok(ibcmd_filedb::catalog_from_image(image)?)
}

fn core_catalog(session: &WriteSession) -> Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for expected in measured_core_catalog()? {
        crate::cancel::check()?;
        let actual = session
            .table(&expected.name)
            .with_context(|| format!("original File relation {} is missing", expected.name))?;
        ensure!(
            actual.fields == expected.fields && actual.indexes == expected.indexes,
            "original File relation {} differs from the measured core definition",
            expected.name
        );
        ensure!(
            names.insert(expected.name),
            "duplicate original core relation"
        );
    }
    Ok(names)
}

pub(super) fn physical_names(schema: &DbSchema) -> Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for i in 0..schema.len() {
        let owner = schema.view(i)?;
        ensure!(
            names.insert(format!("_{}", owner.name()).to_uppercase()),
            "duplicate declared physical relation"
        );
        for table in owner.subtables()? {
            ensure!(
                names.insert(format!("_{}_{}", owner.name(), table.name()).to_uppercase()),
                "duplicate declared physical relation"
            );
        }
    }
    Ok(names)
}

fn require_core_schema(source: &ConfigurationSnapshot) -> Result<DbSchema> {
    let old = DbSchema::parse_strict(&source.published_schema)?;
    let reference = DbSchema::parse_strict(super::initial::CORE_SCHEMA)?;
    ensure!(
        old.len() == reference.len(),
        "interrupted stage is not a measured first core schema"
    );
    let mut names = BTreeSet::new();
    let mut numbers = BTreeSet::new();
    for position in 0..old.len() {
        let actual = old.view(position)?;
        let expected = reference.named(actual.name())?;
        ensure!(
            names.insert(actual.name())
                && numbers.insert(actual.number()?)
                && actual.same_definition_except_number(&expected),
            "unclassified original File core schema relation {}",
            actual.name()
        );
    }
    Ok(old)
}

fn mobile_identity(bytes: &[u8]) -> Result<Uuid> {
    let parsed = parse_row_strict(bytes)?;
    let [count, generation] = parsed
        .as_list()
        .context("pending mobile generation is not a list")?
    else {
        anyhow::bail!("invalid pending mobile generation shape");
    };
    ensure!(
        count.as_atom() == Some("1"),
        "invalid pending mobile generation count"
    );
    let generation = Uuid::parse_str(
        generation
            .as_atom()
            .context("pending mobile generation has no UUID")?,
    )?;
    ensure!(!generation.is_nil(), "nil pending mobile generation");
    Ok(generation)
}

fn require_mobile_clock(clock: &StoredTimestamp) -> Result<()> {
    let StoredTimestamp::File(bytes) = clock else {
        anyhow::bail!("pending mobile has a foreign clock representation");
    };
    let digits = Timestamp(*bytes).digits();
    let year: u32 = digits[..4]
        .parse()
        .context("invalid pending mobile clock year")?;
    let month: u32 = digits[4..6]
        .parse()
        .context("invalid pending mobile clock month")?;
    let day: u32 = digits[6..8]
        .parse()
        .context("invalid pending mobile clock day")?;
    let hour: u32 = digits[8..10]
        .parse()
        .context("invalid pending mobile clock hour")?;
    let minute: u32 = digits[10..12]
        .parse()
        .context("invalid pending mobile clock minute")?;
    let second: u32 = digits[12..14]
        .parse()
        .context("invalid pending mobile clock second")?;
    let days = match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    ensure!(
        year > 0
            && day <= days
            && Timestamp::new(year, month, day, hour, minute, second) == Some(Timestamp(*bytes)),
        "invalid pending mobile clock"
    );
    Ok(())
}

fn is_external_registry_name(name: &str) -> bool {
    name.eq_ignore_ascii_case(EDS_FILE_OWNER_VECTOR)
        || name
            .get(..EDS_FILE_OWNER_PREFIX.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(EDS_FILE_OWNER_PREFIX))
}

fn final_external_registry_name(name: &str, generation: Uuid) -> Result<String> {
    if name == EDS_FILE_OWNER_VECTOR {
        return Ok(name.to_owned());
    }
    let pending_name = name
        .strip_prefix(EDS_FILE_OWNER_PREFIX)
        .and_then(|rest| rest.strip_suffix(PROSPECTIVE_SERVICE_SUFFIX))
        .context("unrepresented pending Files service name")?;
    let (owner, staged_generation) = pending_name
        .split_once('_')
        .context("incomplete pending external-source owner name")?;
    let id = Uuid::parse_str(owner).context("invalid pending external-source owner")?;
    ensure!(
        !id.is_nil() && id.to_string() == owner && generation.to_string() == staged_generation,
        "pending external-source owner name or staged generation differs"
    );
    Ok(format!("{EDS_FILE_OWNER_PREFIX}{id}_{}", Uuid::nil()))
}

/// Prospective service records removed only from the logical planning view.
/// The original descriptor keeps its full physical preimage and lock.
pub(super) struct PendingFiles {
    mobile: Uuid,
    external: BTreeMap<String, Vec<u8>>,
}

impl PendingFiles {
    pub(super) fn require_plan(&self, plan: &PublicationPlan) -> Result<()> {
        let rows = &plan.output().files;
        let mut planned_by_name = BTreeMap::new();
        for row in rows
            .iter()
            .filter(|row| is_external_registry_name(&row.name))
        {
            ensure!(
                row.part == 0
                    && planned_by_name
                        .insert(row.name.as_str(), row.bytes.as_slice())
                        .is_none(),
                "planned external-source registry is not a complete single-part inventory"
            );
        }
        ensure!(
            planned_by_name
                .keys()
                .copied()
                .eq(self.external.keys().map(String::as_str)),
            "prospective external-source registry differs from the planned owner census"
        );
        // The first planner already emits the measured packed empty value and
        // full owner vector. Byte equality proves both without interpreting
        // any other owner payload or admitting unknown compression choices.
        ensure!(
            self.external.iter().all(|(name, bytes)| {
                planned_by_name.get(name.as_str()).copied() == Some(bytes.as_slice())
            }),
            "prospective external-source registry bytes differ from the planned empty generation"
        );
        let bytes = logical_stored_row("Files", rows, MOBILE_VERSIONS)?
            .context("planned mobile generation is absent")?;
        ensure!(
            mobile_identity(&bytes)? != self.mobile,
            "continuation reuses the pending mobile generation"
        );
        Ok(())
    }
}

fn project_first(
    raw: &FileSnapshot,
    idle: &ConfigurationSnapshot,
) -> Result<(FileSnapshot, PendingFiles)> {
    let settled_first = matches!(classify(idle)?, Disposition::FirstCopies);
    ensure!(settled_first, "not a proved settled prepublication copy");
    require_core_schema(idle)?;
    let mut projected = project_idle(idle)?;
    ensure!(
        !projected.params.iter().any(|row| row
            .name
            .to_ascii_lowercase()
            .ends_with(&PROSPECTIVE_SERVICE_SUFFIX.to_ascii_lowercase())),
        "unrepresented pending Params service"
    );
    let name = format!("{MOBILE_VERSIONS}{PROSPECTIVE_SERVICE_SUFFIX}");
    let mobile: Vec<_> = projected
        .files
        .iter()
        .filter(|row| row.name == name)
        .collect();
    let [mobile] = mobile.as_slice() else {
        anyhow::bail!("first publication has no single pending mobile record");
    };
    ensure!(
        mobile.part == 0 && mobile.attributes == 0 && mobile.creation == mobile.modified,
        "unclassified pending mobile header"
    );
    require_mobile_clock(&mobile.creation)?;
    let pending_mobile = mobile_identity(&mobile.bytes)?;
    let staged_generation = if projected
        .files
        .iter()
        .any(|row| is_external_registry_name(&row.name))
    {
        Some(
            projected
                .validate()?
                .staged
                .filter(|stage| !stage.generation.is_nil())
                .context("pending external-source stage is absent or nil")?
                .generation,
        )
    } else {
        None
    };
    let mut external = BTreeMap::new();
    for row in &projected.files {
        crate::cancel::check()?;
        if row.name == name {
            continue;
        }
        if is_external_registry_name(&row.name) {
            ensure!(
                row.part == 0
                    && row.attributes == 0
                    && row.creation == mobile.creation
                    && row.modified == mobile.modified,
                "unclassified pending external-source Files header"
            );
            let generation =
                staged_generation.context("pending external-source stage is absent")?;
            let final_name = final_external_registry_name(&row.name, generation)?;
            ensure!(
                external.insert(final_name, row.bytes.clone()).is_none(),
                "duplicate pending external-source registry record"
            );
        } else {
            ensure!(
                !row.name.eq_ignore_ascii_case(MOBILE_VERSIONS)
                    && !row
                        .name
                        .to_ascii_lowercase()
                        .ends_with(&PROSPECTIVE_SERVICE_SUFFIX.to_ascii_lowercase()),
                "unrepresented pending Files service {}",
                row.name
            );
        }
    }
    projected
        .files
        .retain(|row| row.name != name && !is_external_registry_name(&row.name));

    Ok((
        raw.project(projected)?,
        PendingFiles {
            mobile: pending_mobile,
            external,
        },
    ))
}

fn require_settled_core(session: &WriteSession, old: &DbSchema) -> Result<()> {
    let core = core_catalog(session)?;
    ensure!(
        physical_names(old)?.is_subset(&core) && session.tables().count() == core.len(),
        "unclassified File relation inventory after first repair"
    );
    Ok(())
}

pub(super) fn resume(
    session: &mut WriteSession,
    raw: FileSnapshot,
) -> Result<(FileSnapshot, Option<PendingFiles>)> {
    if !has_clones(&raw.configuration) {
        raw.configuration.validate_for_portable_apply()?;
        return Ok((raw, None));
    }
    let old = require_core_schema(&raw.configuration)?;
    let (source, files) = project_first(&raw, &raw.configuration)?;
    require_settled_core(session, &old)?;
    super::initial::require_environment(session, &raw.configuration)?;
    Ok((source, Some(files)))
}

/// The independently measured ordinary Enum has exactly a reference and
/// ordinal. It is the only populated File recovery cohort admitted here.
/// Physical traversal order is not the descriptor's semantic value order;
/// compare the complete key/ordinal multiset without dropping duplicates.
fn enum_seed_keys(rows: &[Row]) -> Result<BTreeSet<([u8; 16], u64)>> {
    let mut keys = BTreeSet::new();
    for row in rows {
        crate::cancel::check()?;
        let [Cell::Binary(reference), Cell::Number(ordinal)] = row.as_slice() else {
            anyhow::bail!("unclassified pending File Enumeration record shape");
        };
        let reference: [u8; 16] = reference
            .as_slice()
            .try_into()
            .context("unclassified pending File Enumeration reference")?;
        let order: u64 = ordinal
            .parse()
            .context("invalid pending File Enumeration ordinal")?;
        ensure!(
            reference != [0; 16]
                && order.to_string() == *ordinal
                && keys.insert((reference, order)),
            "duplicate or unclassified pending File Enumeration record"
        );
    }
    Ok(keys)
}

fn validate_pending(
    session: &mut WriteSession,
    old: &DbSchema,
    pending: &DbSchema,
    plan: &PublicationPlan,
) -> Result<BTreeSet<String>> {
    let core = core_catalog(session)?;
    ensure!(
        physical_names(old)?.is_subset(&core),
        "old File schema differs from the measured catalog"
    );
    let final_schema = DbSchema::parse_strict(&plan.output().published_schema)?;
    let planned: BTreeSet<_> = plan
        .created_tables()
        .iter()
        .map(|table| table.name.as_str())
        .collect();
    let mut names = BTreeSet::new();
    for (position, declaration) in pending.tables().iter().enumerate() {
        crate::cancel::check()?;
        let view = pending.view(position)?;
        let intended = final_schema.position(view.name()).with_context(|| {
            format!(
                "pending relation {} is not in the intended first configuration",
                view.name()
            )
        })?;
        ensure!(
            &final_schema.tables()[intended] == declaration,
            "pending schema relation {} differs from the intended generation",
            view.name()
        );
        for table in physical_tables(&view)? {
            ensure!(
                planned.contains(table.name.as_str()),
                "pending relation {} is not a planned first creation",
                table.name
            );
            let definition = super::tables::definition(pending, &table)?;
            let name = format!(
                "{}{}",
                definition.name.to_uppercase(),
                storage::NEW_GENERATION_SUFFIX
            );
            ensure!(
                !core.contains(&name) && names.insert(name.clone()),
                "ambiguous pending File relation {name}"
            );
            let actual = session
                .table(&name)
                .with_context(|| format!("declared pending File relation {name} is absent"))?;
            ensure!(
                actual.fields == definition.fields
                    && (definition.indexes.is_empty() || !actual.indexes.is_empty())
                    && definition.indexes.starts_with(&actual.indexes),
                "pending File relation {name} differs from its declared definition"
            );
            let complete_indexes = actual.indexes == definition.indexes;
            let rows = session.rows(&name)?;
            if view.name() == external_data_source_layout::PARAMETERS_TABLE_KIND {
                ensure!(
                    complete_indexes
                        && rows.is_empty()
                        && session.verify_table_indexes(&name)? == 0,
                    "pending File external parameter relation is not the proved empty initial definition"
                );
            }
            if !rows.is_empty() {
                let unrepresented = || {
                    format!(
                        "pending File relation {name} contains unrepresented initial/application rows"
                    )
                };
                let is_enum = enum_main_entry(view.number()?)
                    .ok()
                    .and_then(|expected| {
                        Some(view.same_definition_except_number(&TableView::new(&expected).ok()?))
                    })
                    .unwrap_or(false);
                let is_scheduled_job = view.same_definition_except_number(&TableView::new(
                    &ibcmd_restructure::scheduled_jobs::table_entry(view.number()?),
                )?);
                ensure!(
                    complete_indexes && (is_enum || is_scheduled_job),
                    "{}",
                    unrepresented()
                );
                let group = plan
                    .initial_rows_for(&definition.name)
                    .with_context(unrepresented)?;
                group.validate(&table)?;
                let expected = super::tables::initial_records(&definition, Some(group))?;
                if is_enum {
                    ensure!(
                        rows.len() == expected.len()
                            && enum_seed_keys(&rows)? == enum_seed_keys(&expected)?,
                        "pending File Enumeration generated records differ: {name}"
                    );
                } else {
                    ensure!(
                        rows.len() == 1 && rows == expected,
                        "pending File ScheduledJob generated records differ: {name}"
                    );
                }
                // A complete index definition does not prove that each
                // live B-tree contains the keys of the held records. The
                // verifier returns the total key count across all indexes.
                let expected_keys = rows
                    .len()
                    .checked_mul(definition.indexes.len())
                    .context("pending File seed index key count overflow")?;
                ensure!(
                    session.verify_table_indexes(&name)? == expected_keys,
                    "pending File seed index key census differs: {name}"
                );
            }
        }
    }
    let live: BTreeSet<_> = session.tables().map(|table| table.name.clone()).collect();
    ensure!(
        core.is_subset(&live) && live.difference(&core).cloned().collect::<BTreeSet<_>>() == names,
        "unclassified pending File catalog"
    );
    Ok(names)
}

pub(super) fn repair(path: &Path, profile: Option<BootstrapProfile>) -> Result<Report> {
    let mut session = open_for_write(path)?;
    let raw = file::read_physical(&mut session)?;
    let disposition = classify(&raw.configuration)?;
    let mut report = Report::noop("file-infobase-own-repair");
    if matches!(disposition, Disposition::Settled) {
        let declared = physical_names(&DbSchema::parse_strict(
            &raw.configuration.published_schema,
        )?)?;
        ensure!(
            !session.tables().any(|table| table
                .name
                .to_uppercase()
                .ends_with(storage::NEW_GENERATION_SUFFIX)
                && !declared.contains(&table.name.to_uppercase())),
            "unclassified pending File relation in settled schema"
        );
        raw.require_current(&session)?;
        crate::cancel::check()?;
        return Ok(report);
    }
    let old = require_core_schema(&raw.configuration)?;
    super::initial::require_environment(&mut session, &raw.configuration)?;
    let profile =
        profile.context("interrupted first File repair requires an explicit target platform")?;
    let mut idle = raw.configuration.clone();
    if matches!(disposition, Disposition::RollbackCreated(_)) {
        idle.schema_storage[0].status = storage::STATUS_IDLE;
        idle.schema_storage[0].new_generation_created = storage::EMPTY_GENERATION.to_vec();
    }
    let (projected, files) = project_first(&raw, &idle)?;
    let plan = plan_first(
        &projected.configuration,
        &BootstrapOptions {
            profile,
            ..Default::default()
        },
        &StoredTimestamp::File(Timestamp::now_local()?.0),
    )?;
    files.require_plan(&plan)?;
    let Disposition::RollbackCreated(pending) = disposition else {
        require_settled_core(&session, &old)?;
        raw.require_current(&session)?;
        return Ok(report);
    };
    ensure!(
        files.external.is_empty()
            || pending
                .position(external_data_source_layout::PARAMETERS_TABLE_KIND)
                .is_some(),
        "pending File external parameter relation is absent from the created generation"
    );
    let created = validate_pending(&mut session, &old, &pending, &plan)?;
    let schemas = super::schema_storage(&session, &idle)?;
    let mut mutations = created
        .iter()
        .map(|name| Mutation::Drop { table: name })
        .collect::<Vec<_>>();
    mutations.push(Mutation::Rows {
        table: "SCHEMASTORAGE",
        rows: &schemas,
    });
    raw.require_current(&session)?;
    let receipts = session.mutate_at_snapshot_guarded(raw.source_identity(), &mutations, |_| {
        crate::cancel::check().map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))
    })?;
    report.nothing_to_repair = false;
    report.rolled_back_tables = created.len();
    report.backup = receipts.first().map(|receipt| receipt.backup.clone());
    Ok(report)
}
