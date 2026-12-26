//! Configuration publication semantics shared by backend executors.
//!
//! The planner performs no I/O. An executor must bind its own physical
//! storage snapshot as well, execute every planned schema/data change, and
//! check this output under its publication lock/transaction.

mod change;
mod check;
mod eds_field;
mod help_search;
mod report_main_schema;
mod structural;
mod template_omission;
pub use change::{ChangeContext, ExistingStructuralBuild, plan_change};
pub(crate) use change::{
    ServiceRegistration, node_transition_required, registration_work, service_registration,
};
pub(crate) use check::validate_native_inventory_bindings;
pub(crate) use check::{compare_held_descriptors, has_descriptor_changes, retained_role_rights};
pub(crate) use eds_field::EdsPublication;
pub(crate) use report_main_schema::ReportSchemaPublication;
pub(crate) use structural::StructuralFacts;
pub(crate) use template_omission::{
    RetainedTemplateOmission, candidate_template_body, retained_template_omission,
};

use std::collections::BTreeMap;

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::configuration_service::inflate_complete_row;
use ibcmd_restructure::initial::{
    InitialTableRows, validate_existing_initial_tables, validate_initial_tables,
};
use ibcmd_restructure::service_cache::configuration_rows;
use ibcmd_restructure_engine::restructure::{
    bootstrap::{self, BootstrapInput, BootstrapOptions, BootstrapPlan, ServiceRow},
    schema::PhysicalTable,
    storage,
};
use uuid::Uuid;

use crate::snapshot::{ConfigurationSnapshot, StoredRow, StoredTimestamp};

/// Native file-row transport part size (docs/apply/native-apply-trace.md).
/// This partitions values; it is not a bound on their total stored size.
pub const CONFIG_ROW_PART_BYTES: usize = 10_000_000;

/// A validated output, with immutable access to both its physical source
/// identity and every row/schema postcondition. Backends supply physical
/// table encodings; they do not supply configuration semantics.
#[derive(Clone, Debug)]
pub struct PublicationPlan {
    source: [u8; 32],
    output: ConfigurationSnapshot,
    created_tables: Vec<PhysicalTable>,
    initial_rows: Vec<InitialTableRows>,
    existing_initial_rows: Vec<InitialTableRows>,
    structural: Option<structural::Transition>,
    enum_order: Option<bootstrap::EnumOrderTransition>,
    preserved_platform_state: Vec<&'static str>,
    generation: Uuid,
    context: Option<String>,
    warnings: Vec<String>,
}

impl PublicationPlan {
    pub fn source_fingerprint(&self) -> [u8; 32] {
        self.source
    }
    pub fn output(&self) -> &ConfigurationSnapshot {
        &self.output
    }
    pub fn created_tables(&self) -> &[PhysicalTable] {
        &self.created_tables
    }
    pub fn initial_rows(&self) -> &[InitialTableRows] {
        &self.initial_rows
    }
    /// The existing target must be locked, checked empty and seeded without DDL.
    pub fn existing_initial_rows(&self) -> &[InitialTableRows] {
        &self.existing_initial_rows
    }
    pub fn structural_plan(&self) -> Option<&crate::restructure::plan::Plan> {
        match &self.structural {
            Some(structural::Transition::Addition(plan)) => Some(plan),
            _ => None,
        }
    }
    pub(crate) fn catalog_property(&self) -> Option<(&str, bool)> {
        match &self.structural {
            Some(structural::Transition::Property { table, widen, .. }) => Some((table, *widen)),
            _ => None,
        }
    }
    pub(crate) fn enum_order(&self) -> Option<&bootstrap::EnumOrderTransition> {
        self.enum_order.as_ref()
    }
    /// Exact record group for a created relation; absence means it starts empty.
    pub fn initial_rows_for(&self, table: &str) -> Option<&InitialTableRows> {
        self.initial_rows.iter().find(|rows| rows.table() == table)
    }
    pub fn preserved_platform_state(&self) -> &[&'static str] {
        &self.preserved_platform_state
    }
    pub fn generation(&self) -> Uuid {
        self.generation
    }
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }
    pub(crate) fn context_binding(&self) -> Option<&str> {
        self.context.as_deref()
    }
    pub fn require_context_binding(&self, source: &str) -> Result<()> {
        ensure!(
            self.context_binding()
                .is_none_or(|expected| expected == source),
            "publication backend context changed"
        );
        Ok(())
    }

    pub fn require_source(&self, source: &ConfigurationSnapshot) -> Result<()> {
        ensure!(
            source.fingerprint()? == self.source,
            "configuration publication source changed"
        );
        Ok(())
    }
}

/// First configuration only. Existing-configuration changes need the
/// corresponding schema/cache transition planner, not this bootstrap path.
pub fn plan_first(
    source: &ConfigurationSnapshot,
    options: &BootstrapOptions,
    now: &StoredTimestamp,
) -> Result<PublicationPlan> {
    use bootstrap::RowVersionBackend;
    let backend = match now {
        StoredTimestamp::File(_) => RowVersionBackend::File,
        StoredTimestamp::SqlServer(_) => RowVersionBackend::SqlServer,
        StoredTimestamp::PostgreSql(_) => RowVersionBackend::Postgres,
    };
    plan_first_with(source, options, now, |input, options| {
        bootstrap::plan_for_backend(input, options, backend)
    })
}

/// Some exact targets provide current-node seed semantics independently
/// of the narrower structural name-allocation and nested-source rules.
pub(crate) fn exchange_profile(
    target: Option<ibcmd_platform_spec::platform::PlatformSpec>,
) -> Option<bootstrap::BootstrapProfile> {
    use crate::mssql_platform_profile::MssqlNativePlatformProfile as Build;
    use bootstrap::BootstrapProfile as Profile;
    match target?.native_profile()? {
        Build::Platform8_3_27_2342 => Some(Profile::Platform83),
        Build::Platform8_5_1_1150 => Some(Profile::Platform85),
        _ => None,
    }
}

fn postgres_seed_clock(
    now: &StoredTimestamp,
) -> Result<ibcmd_restructure::initial::InitialDateTime> {
    let StoredTimestamp::PostgreSql(text) = now else {
        anyhow::bail!("PostgreSQL exchange seed requires the PostgreSQL clock");
    };
    let seconds = text
        .strip_suffix(".000000 AD")
        .context("invalid PostgreSQL publication clock")?;
    let mut parts = [0; 6];
    let mut fields = seconds.split(['-', 'T', ':']);
    for part in &mut parts {
        *part = fields
            .next()
            .context("incomplete PostgreSQL clock")?
            .parse()?;
    }
    let clock = ibcmd_restructure::initial::InitialDateTime::new(parts)?;
    ensure!(
        clock.postgres_text() == *text,
        "noncanonical PostgreSQL publication clock"
    );
    Ok(clock)
}

pub(crate) fn plan_first_postgres(
    source: &ConfigurationSnapshot,
    options: &BootstrapOptions,
    now: &StoredTimestamp,
    nested_sources: bool,
) -> Result<PublicationPlan> {
    let seed = bootstrap::ExchangeSeed::Postgres(postgres_seed_clock(now)?);
    plan_first_with(source, options, now, |input, options| {
        bootstrap::plan_with_exchange(input, options, seed, nested_sources)
    })
}

pub(crate) fn plan_first_file(
    source: &ConfigurationSnapshot,
    options: &BootstrapOptions,
    now: &StoredTimestamp,
    build: Option<ExistingStructuralBuild>,
    target: Option<ibcmd_platform_spec::platform::PlatformSpec>,
) -> Result<PublicationPlan> {
    let structural = build.is_some_and(|build| build.profile() == options.profile);
    if !structural && exchange_profile(target) != Some(options.profile) {
        return plan_first(source, options, now);
    }
    let StoredTimestamp::File(bytes) = now else {
        anyhow::bail!("exact File first publication requires the File clock");
    };
    let clock = ibcmd_restructure::initial::InitialDateTime::from_bcd(*bytes)?;
    plan_first_with(source, options, now, |input, options| {
        bootstrap::plan_with_exchange(
            input,
            options,
            bootstrap::ExchangeSeed::File(clock),
            structural,
        )
    })
}

pub(crate) fn plan_first_mssql_exchange(
    source: &ConfigurationSnapshot,
    options: &BootstrapOptions,
    now: &StoredTimestamp,
    clock: ibcmd_restructure::initial::InitialDateTime,
    nested_sources: bool,
) -> Result<PublicationPlan> {
    plan_first_with(source, options, now, |input, options| {
        bootstrap::plan_with_exchange(
            input,
            options,
            bootstrap::ExchangeSeed::SqlServer(clock),
            nested_sources,
        )
    })
}

pub(crate) fn plan_first_postgres_recovery(
    source: &ConfigurationSnapshot,
    options: &BootstrapOptions,
    now: &StoredTimestamp,
) -> Result<PublicationPlan> {
    plan_first_with(source, options, now, bootstrap::plan_postgres_recovery)
}

fn plan_first_with(
    source: &ConfigurationSnapshot,
    options: &BootstrapOptions,
    now: &StoredTimestamp,
    bootstrap: impl FnOnce(&BootstrapInput, &BootstrapOptions) -> Result<BootstrapPlan>,
) -> Result<PublicationPlan> {
    let state = source.validate()?;
    ensure!(
        state.is_first_application(),
        "first publication requires an uninitialized configuration and a complete stage"
    );
    ensure!(
        source.schema_storage.iter().all(|row| row.id == 0),
        "first publication has unresolved non-main schema state"
    );
    let generation = state
        .staged
        .expect("first application has a staged generation")
        .generation;
    for row in source
        .active
        .iter()
        .chain(&source.staged)
        .chain(&source.params)
        .chain(&source.files)
    {
        ensure!(
            same_backend(&row.creation, now) && same_backend(&row.modified, now),
            "publication clock belongs to a different storage backend"
        );
    }
    let source_fingerprint = source.fingerprint()?;
    let mut staged_rows = logical_rows(&source.staged);
    if let Some(deleted) = staged_rows.remove(configuration_rows::DELETED) {
        let plain = inflate_complete_row(&deleted)?;
        let text = std::str::from_utf8(&plain)?;
        ensure!(
            text.trim_start_matches('\u{feff}').trim() == "0",
            "first publication cannot remove objects from an uninitialized configuration"
        );
    }
    // The engine consumes logical rows. Drop that temporary materialization
    // before cloning the physical output, so staged bodies aren't held in
    // three simultaneous copies while the plan is assembled.
    let bootstrap = bootstrap(
        &BootstrapInput {
            active_rows: logical_rows(&source.active),
            staged_rows,
            params: logical_rows(&source.params),
            files: logical_rows(&source.files),
            schema: source.published_schema.clone(),
        },
        options,
    )?;
    validate_initial_tables(&bootstrap.created_tables, &bootstrap.initial_rows)?;
    validate_existing_initial_tables(&source.published_schema, &bootstrap.existing_initial_rows)?;
    if !bootstrap.existing_initial_rows.is_empty() {
        validate_existing_initial_tables(
            &bootstrap.schema.to_text(),
            &bootstrap.existing_initial_rows,
        )?;
    }
    let mut output = source.clone();
    output.active = std::mem::take(&mut output.staged);
    output
        .active
        .retain(|row| !row.name.eq_ignore_ascii_case(configuration_rows::DELETED));
    for row in &mut output.active {
        row.creation = now.clone();
        row.modified = now.clone();
    }
    merge_services(&mut output.params, &bootstrap.params, now)?;
    merge_services(&mut output.files, &bootstrap.files, now)?;
    // Preserve the exact original schema bytes when there is no schema change.
    // Parsed semantics alone must not normalize unrelated physical preimages.
    if !bootstrap.created_tables.is_empty() || bootstrap.schema.generation().is_some() {
        output.published_schema = bootstrap.schema.to_text();
    }
    let main = output
        .schema_storage
        .iter_mut()
        .find(|state| state.id == 0)
        .expect("validated snapshot has a main schema");
    main.status = storage::STATUS_IDLE;
    main.current_schema = output.published_schema.clone();
    // The source is already verified idle. Preserve both native empty
    // markers, whose framing differs between schema generations.
    let state = output.validate()?;
    ensure!(
        state.staged.is_none(),
        "publication did not consume its stage"
    );
    output.fingerprint()?;
    Ok(PublicationPlan {
        source: source_fingerprint,
        output,
        created_tables: bootstrap.created_tables,
        initial_rows: bootstrap.initial_rows,
        existing_initial_rows: bootstrap.existing_initial_rows,
        structural: None,
        enum_order: None,
        preserved_platform_state: bootstrap.preserved_platform_state,
        generation,
        context: None,
        warnings: bootstrap.warnings,
    })
}

fn same_backend(left: &StoredTimestamp, right: &StoredTimestamp) -> bool {
    std::mem::discriminant(left) == std::mem::discriminant(right)
}

fn logical_rows(rows: &[StoredRow]) -> BTreeMap<String, Vec<u8>> {
    let mut grouped: BTreeMap<String, Vec<&StoredRow>> = BTreeMap::new();
    for row in rows {
        grouped
            .entry(row.name.to_lowercase())
            .or_default()
            .push(row);
    }
    grouped
        .into_iter()
        .map(|(name, mut parts)| {
            parts.sort_by_key(|row| row.part);
            (
                name,
                parts
                    .into_iter()
                    .flat_map(|row| row.bytes.iter().copied())
                    .collect(),
            )
        })
        .collect()
}

fn merge_services(
    rows: &mut Vec<StoredRow>,
    services: &[ServiceRow],
    now: &StoredTimestamp,
) -> Result<()> {
    let mut names = std::collections::BTreeSet::new();
    for service in services {
        ensure!(
            names.insert(service.name.to_lowercase()),
            "duplicate planned service row {}",
            service.name
        );
        rows.retain(|row| !row.name.eq_ignore_ascii_case(&service.name));
        let total = u64::try_from(service.bytes.len())?;
        let chunks: Vec<&[u8]> = if service.bytes.is_empty() {
            vec![&[]]
        } else {
            service.bytes.chunks(CONFIG_ROW_PART_BYTES).collect()
        };
        for (part, bytes) in chunks.into_iter().enumerate() {
            rows.push(StoredRow {
                name: service.name.clone(),
                part: u32::try_from(part)?,
                creation: now.clone(),
                modified: now.clone(),
                attributes: 0,
                data_size: total,
                bytes: bytes.to_vec(),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exchange_seed_targets_and_postgres_clock_are_exact() {
        use bootstrap::BootstrapProfile::{Platform83, Platform85};
        use ibcmd_platform_spec::platform::parse;
        for (target, expected) in [
            ("8.3.27.2342", Some(Platform83)),
            ("8.5.1.1150", Some(Platform85)),
            ("8.3.27", None),
            ("8.5.1", None),
            ("8.3.27.1989", None),
        ] {
            assert_eq!(exchange_profile(Some(parse(target).unwrap())), expected);
        }
        assert_eq!(exchange_profile(None), None);
        let clock = |s: &str| postgres_seed_clock(&StoredTimestamp::PostgreSql(s.into()));
        let text = "2026-12-03T14:30:45.000000 AD";
        assert_eq!(clock(text).unwrap().postgres_text(), text);
        for invalid in [
            "2026-12-03T14:30:45.001000 AD",
            "2026-02-30T01:02:03.000000 AD",
            "2026-12-03T14:30:45.000000 BC",
        ] {
            assert!(clock(invalid).is_err(), "{invalid}");
        }
        assert!(postgres_seed_clock(&StoredTimestamp::File([0; 7])).is_err());
    }

    #[test]
    fn service_parts_carry_total_size_and_preserve_unrelated_rows() {
        let now = StoredTimestamp::File([0; 7]);
        let keep = StoredRow {
            name: "keep".into(),
            part: 0,
            creation: now.clone(),
            modified: now.clone(),
            attributes: 77,
            data_size: 1,
            bytes: vec![9],
        };
        let mut rows = vec![keep.clone()];
        let bytes = vec![3; CONFIG_ROW_PART_BYTES + 1];
        merge_services(
            &mut rows,
            &[
                ServiceRow {
                    name: "big".into(),
                    bytes: bytes.clone(),
                },
                ServiceRow {
                    name: "empty".into(),
                    bytes: vec![],
                },
            ],
            &now,
        )
        .unwrap();
        assert_eq!(rows[0], keep);
        let big: Vec<_> = rows.iter().filter(|r| r.name == "big").collect();
        assert_eq!(big.len(), 2);
        assert_eq!((big[0].part, big[1].part), (0, 1));
        assert!(big.iter().all(|r| r.data_size == bytes.len() as u64));
        assert_eq!(
            big.iter()
                .flat_map(|r| r.bytes.iter().copied())
                .collect::<Vec<_>>(),
            bytes
        );
        let empty = rows.iter().find(|r| r.name == "empty").unwrap();
        assert_eq!((empty.part, empty.data_size, empty.bytes.len()), (0, 0, 0));
    }
}
