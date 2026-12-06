//! Configuration publication semantics shared by backend executors.
//!
//! The planner performs no I/O. An executor must bind its own physical
//! storage snapshot as well, execute every planned schema/data change, and
//! check this output under its publication lock/transaction.

mod check;
pub(crate) mod templates;
pub use check::check_change;
pub(crate) use check::{active_role_body_names, role_body_names, validate_selected_role_bodies};
mod change;
pub(crate) mod display;
pub(crate) mod dynamic_help;
pub(crate) mod eds_files;
mod enum_order;
pub(crate) mod enum_reference;
pub(crate) use enum_order::replan_existing_enum_order;
pub(crate) mod help_props;
pub(crate) mod help_search;
pub(crate) mod owned_forms;
pub(crate) mod owned_templates;
pub(crate) mod registrations;
mod root_registry;
pub(crate) mod scheduled_jobs;
mod structural;
pub use change::{ChangeContext, plan_change, plan_dynamic_help};
pub(crate) use root_registry::{
    FunctionalOptionStoreCensus, NodeRelationCensus, ROOT_RESOURCE_KINDS,
    admit_optional_leaf_lifecycle, admit_registry_membership, admit_retained_leaves,
    default_role_reason, is_node_relation, registrationless_node_scope,
    registry_membership_candidate, retained_functional_option_content_hint,
    retained_leaf_candidate, retained_role_body_hint, retained_root_resource_body_hint,
    retained_root_resource_descriptor_hint, role_lifecycle_hint, storage_neutral_property_reason,
};
pub use root_registry::{RootRegistryStageProjection, project_root_registry_stage};
pub(crate) use structural::{ROLE_SECURITY_RELATIONS, RoleSecurityCensus, StructuralFacts};

use std::collections::BTreeMap;

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::configuration_service::inflate_complete_row;
use ibcmd_restructure::initial::{
    InitialDateTime, InitialTableRows, validate_existing_initial_tables, validate_initial_tables,
};
use ibcmd_restructure::service_cache::{self as protocol, configuration_rows};
use ibcmd_restructure_engine::restructure::{
    bootstrap::{self, BootstrapInput, BootstrapOptions, ServiceRow},
    schema::PhysicalTable,
    storage,
};
use uuid::Uuid;

use crate::snapshot::{ConfigurationSnapshot, StoredRow, StoredTimestamp};

/// Native file-row transport part size (docs/apply/native-apply-trace.md).
/// This partitions values; it is not a bound on their total stored size.
pub const CONFIG_ROW_PART_BYTES: usize = 10_000_000;

/// The dynamic mode denotes measured storage publication under the
/// backend's own exclusive lock, not platform-session coordination.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PublicationMode {
    #[default]
    Exclusive,
    DynamicHelp,
}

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
    preserved_platform_state: Vec<&'static str>,
    generation: Uuid,
    context: Option<String>,
    warnings: Vec<String>,
    structural: Option<crate::restructure::plan::Plan>,
    scheduled_jobs: Vec<scheduled_jobs::Transition>,
    registration: Option<registrations::Transition>,
    enum_order: Vec<bootstrap::EnumOrderTransition>,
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

    /// First-only seeds of existing core relations, never part of DDL.
    pub fn existing_initial_rows(&self) -> &[InitialTableRows] {
        &self.existing_initial_rows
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

    pub fn require_context_binding(&self, source: &str) -> Result<()> {
        ensure!(
            self.context
                .as_deref()
                .is_none_or(|expected| expected == source),
            "publication backend context changed"
        );
        Ok(())
    }

    /// The complete shared structural decision. A backend must consume every
    /// operation or refuse before any publication mutation.
    pub fn structural_plan(&self) -> Option<&crate::restructure::plan::Plan> {
        self.structural.as_ref()
    }

    pub(crate) fn scheduled_job_transitions(&self) -> &[scheduled_jobs::Transition] {
        &self.scheduled_jobs
    }

    pub(crate) fn registration_transition(&self) -> Option<&registrations::Transition> {
        self.registration.as_ref()
    }

    pub(crate) fn enum_order_transitions(&self) -> &[bootstrap::EnumOrderTransition] {
        &self.enum_order
    }

    pub fn require_no_structural_operations(&self) -> Result<()> {
        ensure!(
            self.structural.is_none() && self.enum_order.is_empty(),
            "backend has not consumed the complete structural publication plan"
        );
        Ok(())
    }

    pub fn warnings(&self) -> &[String] {
        &self.warnings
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
    let state = source.validate()?;
    ensure!(
        state.is_first_application(),
        "first publication requires an uninitialized configuration and a complete stage"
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
    let clock = match now {
        StoredTimestamp::File(bytes) => InitialDateTime::from_bcd(*bytes),
        StoredTimestamp::PostgreSql(text) | StoredTimestamp::SqlServer(text) => {
            InitialDateTime::from_sql_clock(text)
        }
    }
    .ok();
    let bootstrap = bootstrap::plan_with_clock(
        &BootstrapInput {
            active_rows: logical_rows(&source.active),
            staged_rows,
            params: logical_rows(&source.params),
            files: logical_rows(&source.files),
            schema: source.published_schema.clone(),
        },
        options,
        clock,
    )?;
    validate_initial_tables(&bootstrap.created_tables, &bootstrap.initial_rows)?;
    validate_existing_initial_tables(&source.published_schema, &bootstrap.existing_initial_rows)?;
    validate_existing_initial_tables(
        &bootstrap.schema.to_text(),
        &bootstrap.existing_initial_rows,
    )?;
    ensure!(
        bootstrap.existing_initial_rows.iter().all(|group| bootstrap
            .created_tables
            .iter()
            .all(|table| !table.name.eq_ignore_ascii_case(group.table()))),
        "existing core seed cannot be created or replaced"
    );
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
    output.published_schema = bootstrap.schema.to_text();
    let main = output
        .schema_storage
        .iter_mut()
        .find(|state| state.id == 0)
        .expect("validated snapshot has a main schema");
    main.status = storage::STATUS_IDLE;
    main.current_schema = output.published_schema.clone();
    main.new_generation_created = storage::EMPTY_GENERATION.to_vec();
    main.new_generation_dropped = storage::EMPTY_GENERATION.to_vec();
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
        preserved_platform_state: bootstrap.preserved_platform_state,
        generation,
        context: None,
        warnings: Vec::new(),
        structural: None,
        scheduled_jobs: Vec::new(),
        registration: None,
        enum_order: Vec::new(),
    })
}

/// The backend has independently established under its publication custody
/// that ConfigCAS, ConfigCASSave and all extension registry/restructure
/// tables are empty, and will recheck that preimage before mutation. Only
/// this entry point can mark that an empty CAS collection has been checked.
pub(crate) fn plan_first_with_empty_extension_store(
    source: &ConfigurationSnapshot,
    options: &BootstrapOptions,
    now: &StoredTimestamp,
    sql_server_logical_clock: Option<InitialDateTime>,
) -> Result<PublicationPlan> {
    let mut plan = plan_first(source, options, now)?;
    // Native's physical publication path performs the empty CAS sweep. A
    // mere name reservation / descriptor-only stage does not trigger it.
    if !plan.created_tables.is_empty() || !plan.existing_initial_rows.is_empty() {
        let services = empty_gc_services(now, sql_server_logical_clock)?;
        merge_services(&mut plan.output.files, &services, now)?;
        plan.output.validate()?;
        plan.output.fingerprint()?;
    }
    plan.preserved_platform_state
        .retain(|entry| *entry != protocol::GC_STATE_UNPROVEN);
    Ok(plan)
}

fn empty_gc_services(
    now: &StoredTimestamp,
    sql_server_logical_clock: Option<InitialDateTime>,
) -> Result<[ServiceRow; 2]> {
    let logical = match now {
        StoredTimestamp::File(bytes) => {
            ensure!(
                sql_server_logical_clock.is_none(),
                "File clock has a SQL Server calendar sample"
            );
            InitialDateTime::from_bcd(*bytes)?
        }
        StoredTimestamp::PostgreSql(text) => {
            ensure!(
                sql_server_logical_clock.is_none(),
                "PostgreSQL clock has a SQL Server calendar sample"
            );
            InitialDateTime::from_sql_clock(text)?
        }
        StoredTimestamp::SqlServer(_) => {
            sql_server_logical_clock.context("SQL Server GC needs the sampled logical calendar")?
        }
    };
    let mut marker = vec![protocol::EXTENSION_GC_CLOCK_TAG];
    marker.extend(logical.native_local_ticks()?.to_le_bytes());
    let logical_text = logical.sql_text().replace(['-', 'T', ':'], "");
    Ok([
        ServiceRow {
            name: protocol::CAS_GC_INFO.into(),
            bytes: format!("\u{feff}{{0,{logical_text}}}").into_bytes(),
        },
        ServiceRow {
            name: protocol::EXTENSION_GC_MARKER.into(),
            bytes: marker,
        },
    ])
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
    fn gc_sql_uses_logical_clock_even_if_shifted_calendar_clamps_a_leap_day() {
        let physical = StoredTimestamp::SqlServer("4025-02-28T11:43:15".into());
        let logical = InitialDateTime::new([2024, 2, 29, 11, 43, 15]).unwrap();
        let services = empty_gc_services(&physical, Some(logical)).unwrap();
        assert_eq!(services[0].bytes, "\u{feff}{0,20240229114315}".as_bytes());
        assert_eq!(
            &services[1].bytes[1..],
            &logical.native_local_ticks().unwrap().to_le_bytes()
        );
        assert!(empty_gc_services(&physical, None).is_err());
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
