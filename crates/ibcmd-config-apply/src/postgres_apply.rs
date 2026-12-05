//! Own PostgreSQL first publication. Configuration semantics come only from
//! `portable`; this adapter owns physical locks, writes and postconditions.

mod catalog;
mod context;
mod empty;
mod enum_order;
mod index_types;
mod physical;
mod populated;
mod recovery;
mod registrations;
mod repair;
mod scheduled_jobs;
#[cfg(test)]
pub(crate) use scheduled_jobs::prove_recovery_roundtrip;
mod shape;

pub use repair::{PostgresRepairReport, repair};

use std::path::PathBuf;

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::postgres::Renderer;
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapOptions;
use ibcmd_restructure_engine::restructure::plan::NameAllocation;
use serde::Serialize;

use crate::portable;
use crate::snapshot::{
    ConfigurationSnapshot, StoredTimestamp,
    postgres::{LockedSnapshot, read},
};
use crate::sql::postgres::{PgClient, PgConnection, query_on};
use context::PhysicalContext;

#[derive(Clone, Debug)]
pub struct Options {
    pub bootstrap: BootstrapOptions,
    /// Parent for a new immutable recovery directory, not a database dump.
    pub recovery_root: PathBuf,
    pub rehearse: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub backend: &'static str,
    pub executed: bool,
    pub rehearsal: bool,
    pub nothing_to_apply: bool,
    pub generation: Option<String>,
    pub active_rows: usize,
    pub params_rows: usize,
    pub files_rows: usize,
    pub created_tables: usize,
    pub rebuilt_tables: usize,
    pub recovery_dir: Option<PathBuf>,
    pub warnings: Vec<String>,
    pub preserved_platform_state: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retained_generation: Option<String>,
}

pub fn apply(client: &PgClient, options: &Options) -> Result<Report> {
    client.with_session(|connection| apply_on(connection, options))
}

pub(crate) fn apply_on(connection: &mut PgConnection, options: &Options) -> Result<Report> {
    apply_on_with_name_allocation(
        connection,
        options,
        NameAllocation::default(),
        portable::PublicationMode::Exclusive,
    )
}

pub fn apply_with_name_allocation(
    client: &PgClient,
    options: &Options,
    name_allocation: NameAllocation,
) -> Result<Report> {
    apply_with_mode(
        client,
        options,
        name_allocation,
        portable::PublicationMode::Exclusive,
    )
}

/// Measured stopped dynamic storage publication under the same transaction
/// and complete physical snapshot as the ordinary executor.
pub fn apply_with_mode(
    client: &PgClient,
    options: &Options,
    name_allocation: NameAllocation,
    mode: portable::PublicationMode,
) -> Result<Report> {
    client.with_session(|connection| {
        apply_on_with_name_allocation(connection, options, name_allocation, mode)
    })
}

fn apply_on_with_name_allocation(
    connection: &mut PgConnection,
    options: &Options,
    name_allocation: NameAllocation,
    mode: portable::PublicationMode,
) -> Result<Report> {
    let mut preview = None;
    loop {
        match attempt(connection, options, preview.take(), name_allocation, mode)? {
            Attempt::Preview(next) => preview = Some(next),
            Attempt::Complete(report) => return Ok(report),
        }
    }
}

struct Preview {
    plan: portable::PublicationPlan,
    raw_source_fingerprint: [u8; 32],
    pending_first: bool,
    physical_binding: String,
    structural_binding: Option<[u8; 32]>,
    populated: bool,
}

enum Attempt {
    Preview(Box<Preview>),
    Complete(Report),
}

fn attempt(
    connection: &mut PgConnection,
    options: &Options,
    preview: Option<Box<Preview>>,
    name_allocation: NameAllocation,
    mode: portable::PublicationMode,
) -> Result<Attempt> {
    let strict = preview.is_some();
    // Discovery precedes BEGIN. The transaction locks every existing
    // public table before its first SELECT and binds its actual inventory.
    let discovered = physical::relations(connection)?;
    let names = discovered.iter().map(String::as_str).collect::<Vec<_>>();
    let strict_catalogs = if preview.as_ref().is_some_and(|p| p.pending_first) {
        repair::catalog_lockset()
    } else if preview.as_ref().is_some_and(|p| p.populated) {
        populated::catalog_lockset()
    } else {
        catalog::PERSISTENT.to_vec()
    };
    let mut transaction = if strict {
        LockedSnapshot::begin_with_catalog_lockset(connection, &names, &strict_catalogs)?
    } else {
        LockedSnapshot::begin_with_full_inventory(connection, &names)?
    };
    catalog::inventory_binding(&mut transaction, &discovered)?;
    let raw_source_fingerprint = transaction.snapshot().fingerprint()?;
    let preparation = repair::project_settled(transaction.snapshot())?;
    if let Some(previous) = &preview {
        ensure!(
            previous.raw_source_fingerprint == raw_source_fingerprint,
            "PostgreSQL raw preparation changed after read-only preview"
        );
        previous.plan.require_source(repair::planning_source(
            transaction.snapshot(),
            &preparation,
        ))?;
    }
    let first = repair::planning_source(transaction.snapshot(), &preparation)
        .validate()?
        .is_first_application();
    let mut report = Report {
        backend: if first {
            "postgres-own-first-apply"
        } else {
            "postgres-own-change-apply"
        },
        executed: false,
        rehearsal: options.rehearse,
        nothing_to_apply: transaction.snapshot().staged.is_empty(),
        generation: None,
        active_rows: transaction.snapshot().active.len(),
        params_rows: transaction.snapshot().params.len(),
        files_rows: transaction.snapshot().files.len(),
        created_tables: 0,
        rebuilt_tables: 0,
        recovery_dir: None,
        warnings: Vec::new(),
        preserved_platform_state: Vec::new(),
        retained_generation: None,
    };
    if report.nothing_to_apply {
        if options.rehearse {
            transaction.rehearse(|_, _| Ok(()))?;
        } else {
            transaction.commit(|_, _| Ok(()))?;
        }
        return Ok(Attempt::Complete(report));
    }
    physical::require_initial_extensions(transaction.connection())?;
    if first {
        physical::require_empty_gc_restructure(transaction.connection())?;
    }
    physical::require_core_layout(transaction.connection())?;
    if preparation.is_some() {
        let core = repair::core_relations()?;
        ensure!(
            discovered == core,
            "PostgreSQL repaired first preparation has unclassified physical relations"
        );
        repair::require_core_catalog(transaction.connection(), &core)?;
    }
    let preserved = physical::preserved(transaction.connection(), &discovered)?;
    let context = PhysicalContext::read(
        transaction.connection(),
        options.bootstrap.profile,
        &discovered,
        &preserved,
    )?;
    let physical_binding = context.binding(transaction.snapshot())?;
    let previous_structural = preview.as_ref().map(|previous| previous.structural_binding);
    let plan = if let Some(previous) = preview {
        ensure!(
            previous.physical_binding == physical_binding,
            "PostgreSQL physical source changed after read-only catalog preview"
        );
        previous.plan
    } else {
        let clock = clock(transaction.connection())?;
        if first {
            ensure!(
                mode == portable::PublicationMode::Exclusive,
                "first configuration publication is not retained dynamic Help"
            );
            portable::plan_first_with_empty_extension_store(
                repair::planning_source(transaction.snapshot(), &preparation),
                &options.bootstrap,
                &clock,
                None,
            )?
        } else {
            let (source, connection) = transaction.snapshot_connection();
            let facts = context
                .change(connection, source)?
                .with_name_allocation(name_allocation);
            match mode {
                portable::PublicationMode::Exclusive => {
                    portable::plan_change(source, &facts, &clock)?
                }
                portable::PublicationMode::DynamicHelp => {
                    portable::plan_dynamic_help(source, &facts, &clock)?
                }
            }
        }
    };
    let source = repair::planning_source(transaction.snapshot(), &preparation);
    plan.require_source(source)?;
    plan.require_context_binding(&context.binding(source)?)?;
    if let Some(structure) = plan.structural_plan() {
        physical::require_vacant_field_columns(transaction.connection(), structure)?;
    }
    if let Some((_, pending)) = &preparation {
        pending.require_plan(&plan)?;
    }
    let bound = physical::identifier_bound(transaction.connection())?;
    let renderer = Renderer::new(bound)?;
    verify_read_only_relations(transaction.connection(), &plan, &renderer)?;
    {
        let (raw, connection) = transaction.snapshot_connection();
        enum_order::prepare(
            connection,
            repair::planning_source(raw, &preparation),
            &plan,
            &context,
            &renderer,
        )?;
    }
    let mut populated = {
        let (raw, connection) = transaction.snapshot_connection();
        let source = repair::planning_source(raw, &preparation);
        populated::Prepared::prepare(
            connection,
            source,
            &plan,
            &context.binding(source)?,
            &discovered,
            &renderer,
        )?
    };
    let mut structural = if populated.is_none() {
        let (raw, connection) = transaction.snapshot_connection();
        let source = repair::planning_source(raw, &preparation);
        empty::Prepared::prepare(
            connection,
            source,
            &plan,
            &context.binding(source)?,
            &discovered,
            &renderer,
        )?
    } else {
        None
    };
    if structural.is_none() && populated.is_none() && plan.enum_order_transitions().is_empty() {
        plan.require_no_structural_operations()?;
    }
    // A data-only reduction can acquire the same retained-generation DDL
    // strategy as a schema rebuild even though DBSchema stays unchanged.
    let needs_ddl = catalog::required(&plan) || populated.is_some();

    if !strict && (needs_ddl || preparation.is_some()) {
        let structural_binding = populated
            .as_ref()
            .map(|p| p.binding())
            .or_else(|| structural.as_ref().map(|p| p.source_binding()));
        // No artifact, DDL or service write has occurred. Roll back this
        // read-only plan; only a new protected snapshot may publish it.
        drop(transaction);
        return Ok(Attempt::Preview(Box::new(Preview {
            plan,
            raw_source_fingerprint,
            pending_first: preparation.is_some(),
            physical_binding,
            structural_binding,
            populated: populated.is_some(),
        })));
    }
    if strict {
        transaction.require_catalog_lockset(&strict_catalogs)?;
        ensure!(
            previous_structural
                == Some(
                    populated
                        .as_ref()
                        .map(|p| p.binding())
                        .or_else(|| structural.as_ref().map(|p| p.source_binding()))
                ),
            "PostgreSQL structural physical source changed after read-only preview"
        );
    }

    if strict && (needs_ddl || preparation.is_some()) {
        catalog::require_ddl_admission(&mut transaction, &strict_catalogs)?;
        populated::require_resolved_generation(transaction.connection())?;
    }

    for table in plan.created_tables() {
        ensure!(
            !discovered.contains(&table.name.to_ascii_lowercase()),
            "planned PostgreSQL table already exists: {}",
            table.name
        );
        renderer.create_table(table, "NG")?;
    }
    if needs_ddl {
        let tables = populated
            .as_ref()
            .map(|p| p.tables.as_slice())
            .or_else(|| {
                structural
                    .as_ref()
                    .map(|prepared| prepared.tables.as_slice())
            })
            .unwrap_or(plan.created_tables());
        let replaced = populated
            .as_ref()
            .map(|p| p.recovery.names())
            .or_else(|| structural.as_ref().map(|prepared| prepared.replaced()))
            .unwrap_or_default();
        catalog::reserve_types(transaction.connection(), tables, &replaced, true)?;
        let job_created = plan
            .scheduled_job_transitions()
            .iter()
            .filter(|transition| transition.table.created())
            .map(|transition| transition.table.definition.clone())
            .collect::<Vec<_>>();
        if !job_created.is_empty() {
            catalog::reserve_types(transaction.connection(), &job_created, &[], true)?;
        }
        physical::require_job_recreation_proofs(&preserved, plan.scheduled_job_transitions())?;
        scheduled_jobs::witness_dropped(
            transaction.connection(),
            plan.scheduled_job_transitions(),
            &renderer,
        )?;
    }
    let current = read(transaction.connection())?;
    ensure!(
        current.fingerprint()? == raw_source_fingerprint,
        "PostgreSQL physical preparation changed under publication locks"
    );
    let current_preparation = repair::project_settled(&current)?;
    plan.require_source(repair::planning_source(&current, &current_preparation))?;
    if let Some((_, pending)) = current_preparation {
        pending.require_plan(&plan)?;
    }
    context.verify(transaction.connection(), &[])?;
    context.verify_seeds(transaction.connection(), plan.existing_initial_rows())?;
    for group in plan.existing_initial_rows() {
        physical::verify_created_definition(
            transaction.connection(),
            group.definition(),
            &renderer,
        )?;
    }
    // This complete artifact is durable before DDL or row publication.
    let recovery = recovery::save(
        &options.recovery_root,
        transaction.snapshot(),
        &plan,
        &preserved,
        &context,
        structural.as_ref(),
        populated.as_ref(),
    )?;
    report.recovery_dir = Some(recovery.clone());
    report.generation = Some(plan.generation().to_string());
    report.retained_generation = populated.as_ref().map(|p| p.namespace_name());
    report.created_tables = populated
        .as_ref()
        .map(|p| p.recovery.created.len())
        .or_else(|| structural.as_ref().map(|plan| plan.created.len()))
        .unwrap_or(
            plan.created_tables().len()
                + scheduled_jobs::created_names(plan.scheduled_job_transitions()).len(),
        );
    report.rebuilt_tables = populated
        .as_ref()
        .map(|p| p.recovery.before.len())
        .or_else(|| structural.as_ref().map(|plan| plan.replaced().len()))
        .unwrap_or(0);
    if let Some(structure) = &mut structural {
        let (source, connection) = transaction.snapshot_connection();
        structure.execute(connection, source, &renderer)?;
    }
    if let Some(structure) = &mut populated {
        structure.execute(transaction.connection(), &renderer)?;
    }
    for table in plan.created_tables() {
        crate::cancel::check()?;
        for statement in renderer.create_table(table, "NG")? {
            transaction
                .connection()
                .query(&statement, &mut |_| Ok(()))?;
        }
        if let Some(group) = plan.initial_rows_for(&table.name) {
            group.validate(table)?;
            physical::insert_initial_records(transaction.connection(), group, &renderer, "NG")?;
        }
        for statement in renderer.publish_generation(table, "NG")? {
            transaction
                .connection()
                .query(&statement, &mut |_| Ok(()))?;
        }
    }
    for group in plan.existing_initial_rows() {
        physical::insert_initial_records(transaction.connection(), group, &renderer, "")?;
    }
    scheduled_jobs::execute(
        transaction.connection(),
        plan.scheduled_job_transitions(),
        &renderer,
    )?;
    enum_order::execute(
        transaction.connection(),
        plan.enum_order_transitions(),
        &renderer,
        false,
    )?;
    {
        let (raw, connection) = transaction.snapshot_connection();
        let source = repair::planning_source(raw, &preparation);
        registrations::execute(
            connection,
            source,
            context.inventory(),
            plan.registration_transition(),
            &renderer,
        )?;
    }
    physical::write(transaction.connection(), plan.output())?;
    verify(
        transaction.connection(),
        &plan,
        &context,
        &renderer,
        structural.as_ref(),
        populated.as_ref(),
    )?;
    let mut touched = populated
        .as_ref()
        .map(|p| p.recovery.touched.clone())
        .or_else(|| structural.as_ref().map(|plan| plan.touched()))
        .unwrap_or_else(|| {
            plan.created_tables()
                .iter()
                .map(|table| table.name.to_ascii_lowercase())
                .collect()
        });
    touched.extend(scheduled_jobs::changed_names(
        plan.scheduled_job_transitions(),
    ));
    touched.extend(registrations::changed_names(plan.registration_transition()));
    touched.extend(enum_order::changed_names(plan.enum_order_transitions()));
    let created = touched
        .iter()
        .map(|name| physical::state(transaction.connection(), name))
        .collect::<Result<Vec<_>>>()?;
    recovery::seal(&recovery, &created)?;
    if let Some(structure) = &structural {
        structure.seal(&recovery)?;
    }
    if let Some(structure) = &populated {
        structure.seal(&recovery)?;
    }
    report.active_rows = plan.output().active.len();
    report.params_rows = plan.output().params.len();
    report.files_rows = plan.output().files.len();
    report.warnings = plan.warnings().to_vec();
    report.preserved_platform_state = plan
        .preserved_platform_state()
        .iter()
        .map(|state| (*state).to_owned())
        .collect();
    let verify_postimage = |connection: &mut PgConnection, _: &ConfigurationSnapshot| {
        verify(
            connection,
            &plan,
            &context,
            &renderer,
            structural.as_ref(),
            populated.as_ref(),
        )
    };
    if options.rehearse {
        transaction.rehearse(verify_postimage)?;
    } else {
        transaction.commit(verify_postimage)?;
        report.executed = true;
    }
    Ok(Attempt::Complete(report))
}

fn clock(connection: &mut PgConnection) -> Result<StoredTimestamp> {
    let mut values = Vec::new();
    query_on(
        connection,
        "SELECT to_char(LOCALTIMESTAMP(0), 'YYYY-MM-DD\"T\"HH24:MI:SS.US AD')",
        &[],
        &mut |mut row| {
            values.push(row.take_text(0)?);
            Ok(())
        },
    )?;
    ensure!(
        values.len() == 1,
        "PostgreSQL publication clock returned no value"
    );
    Ok(StoredTimestamp::PostgreSql(values.remove(0)))
}

fn verify(
    connection: &mut PgConnection,
    plan: &portable::PublicationPlan,
    context: &PhysicalContext,
    renderer: &Renderer,
    structural: Option<&empty::Prepared>,
    populated: Option<&populated::Prepared>,
) -> Result<()> {
    crate::cancel::check()?;
    let actual = read(connection)?;
    actual.validate()?;
    ensure!(
        actual.fingerprint()? == plan.output().fingerprint()?,
        "PostgreSQL publication differs from the complete planned postimage"
    );
    let names = plan
        .created_tables()
        .iter()
        .map(|table| table.name.to_ascii_lowercase())
        .collect::<Vec<_>>();
    let mut names = populated
        .map(|p| p.recovery.created.clone())
        .or_else(|| structural.map(|p| p.created.clone()))
        .unwrap_or(names);
    names.extend(scheduled_jobs::created_names(
        plan.scheduled_job_transitions(),
    ));
    let mut replaced = populated
        .map(|p| p.recovery.names())
        .or_else(|| structural.map(|p| p.replaced()))
        .unwrap_or_default();
    replaced.extend(physical::seed_names(plan.existing_initial_rows()));
    replaced.extend(scheduled_jobs::retained_changed_names(
        plan.scheduled_job_transitions(),
    ));
    replaced.extend(registrations::changed_names(plan.registration_transition()));
    replaced.extend(enum_order::changed_names(plan.enum_order_transitions()));
    context.verify_membership_transition(
        connection,
        &names,
        &replaced,
        &scheduled_jobs::dropped_names(plan.scheduled_job_transitions()),
    )?;
    context.verify_job_definitions(connection, plan.scheduled_job_transitions())?;
    scheduled_jobs::verify(connection, plan.scheduled_job_transitions(), renderer)?;
    registrations::verify(connection, plan.registration_transition(), renderer)?;
    enum_order::verify(
        connection,
        plan.enum_order_transitions(),
        context,
        renderer,
        true,
    )?;
    populated::require_reference_absence(
        connection,
        &plan.output().published_schema,
        plan.enum_order_transitions(),
        renderer,
    )?;
    context.verify_seeds(connection, plan.existing_initial_rows())?;
    for group in plan.existing_initial_rows() {
        physical::verify_created_definition(connection, group.definition(), renderer)?;
        physical::verify_initial_records(connection, group, renderer)?;
    }
    if let Some(structure) = structural {
        structure.verify(connection, renderer)?;
    }
    if let Some(structure) = populated {
        structure.verify(connection, renderer)?;
    }
    verify_read_only_relations(connection, plan, renderer)?;

    for table in plan.created_tables() {
        if let Some(group) = plan.initial_rows_for(&table.name) {
            group.validate(table)?;
            physical::verify_created_definition(connection, table, renderer)?;
            physical::verify_initial_records(connection, group, renderer)?;
        } else {
            physical::verify_created(connection, table, renderer)?;
        }
    }
    Ok(())
}

/// The lock-set covers every existing public table, including relations
/// that the structural plan merely witnesses rather than rebuilds.
fn verify_read_only_relations(
    connection: &mut PgConnection,
    plan: &portable::PublicationPlan,
    renderer: &Renderer,
) -> Result<()> {
    let Some(structure) = plan.structural_plan() else {
        return Ok(());
    };
    if structure.read_only_relations().next().is_none() {
        return Ok(());
    }
    let inventory = physical::relations(connection)?;
    let canonical = empty::models(&plan.output().published_schema)?;
    for relation in structure.read_only_relations() {
        let name = relation.name.to_ascii_lowercase();
        anyhow::ensure!(
            inventory.contains(&name) && !inventory.contains(&format!("{name}ng")),
            "PostgreSQL retained companion is missing or has an unfinished generation"
        );
        let model = canonical
            .get(&name)
            .context("retained companion schema model absent")?;
        physical::verify_created_definition(connection, model, renderer)?;
    }
    Ok(())
}

/// Undo this publication. Current postimages and new-table data
/// are checked under the complete lock set before any recovery write.
pub fn recover(client: &PgClient, artifact: &std::path::Path) -> Result<()> {
    let recovery = recovery::load(artifact)?;
    client.with_session(|connection| recover_on(connection, artifact, &recovery))
}

fn recover_on(
    connection: &mut PgConnection,
    artifact: &std::path::Path,
    recovery: &recovery::Recovery,
) -> Result<()> {
    if recovery.populated.is_some() {
        return resident_on(connection, artifact, recovery, false);
    }
    let names = physical::relations(connection)?;
    let refs = names.iter().map(String::as_str).collect::<Vec<_>>();
    let destructive = !recovery.created.is_empty()
        || scheduled_jobs::has_membership(&recovery.scheduled_jobs)
        || recovery
            .structural
            .as_ref()
            .is_some_and(|state| !state.names().is_empty());
    let mut transaction = if destructive {
        LockedSnapshot::begin_with_catalog_lockset(connection, &refs, catalog::PERSISTENT)?
    } else {
        LockedSnapshot::begin_with_full_inventory(connection, &refs)?
    };
    if destructive {
        catalog::require_ddl_admission(&mut transaction, catalog::PERSISTENT)?;
    }
    ensure!(
        physical::relations(transaction.connection())? == names,
        "PostgreSQL relation inventory changed before recovery"
    );
    physical::canonical_output(transaction.connection())?;
    recovery.require_postimage(transaction.snapshot())?;
    physical::require_core_layout(transaction.connection())?;
    let mut replaced = recovery
        .structural
        .as_ref()
        .map(|plan| plan.names())
        .unwrap_or_default();
    physical::require_recreation_proofs(&recovery.preserved, &replaced)?;
    let job_dropped = scheduled_jobs::dropped_names(&recovery.scheduled_jobs);
    let job_recreation =
        physical::require_job_recreation_proofs(&recovery.preserved, &recovery.scheduled_jobs)?;
    replaced.extend(job_dropped.iter().cloned());
    let seeded = physical::seed_names(&recovery.existing_initial_rows);
    let enum_changes = recovery
        .enum_order
        .as_ref()
        .map(|proof| proof.tables.as_slice())
        .unwrap_or_default();
    let changed = replaced
        .iter()
        .cloned()
        .chain(seeded)
        .chain(scheduled_jobs::changed_names(&recovery.scheduled_jobs))
        .chain(registrations::changed_names(recovery.registration.as_ref()))
        .chain(enum_order::changed_names(enum_changes))
        .collect::<Vec<_>>();
    if let Some(context) = &recovery.physical_context {
        context.verify_membership_transition(
            transaction.connection(),
            &recovery.created,
            &changed,
            &job_dropped,
        )?;
        context.verify_seeds(transaction.connection(), &recovery.existing_initial_rows)?;
        context.verify_job_definitions(transaction.connection(), &recovery.scheduled_jobs)?;
    }
    let retained = recovery
        .preserved
        .iter()
        .filter(|table| !changed.contains(&table.name))
        .cloned()
        .collect::<Vec<_>>();
    physical::verify_untouched(transaction.connection(), &retained)?;
    let renderer = Renderer::new(physical::identifier_bound(transaction.connection())?)?;
    if !job_dropped.is_empty() {
        let definitions = recovery
            .scheduled_jobs
            .iter()
            .filter(|transition| transition.table.dropped())
            .map(|transition| transition.table.definition.clone())
            .collect::<Vec<_>>();
        catalog::reserve_types(transaction.connection(), &definitions, &[], true)?;
    }
    scheduled_jobs::verify(
        transaction.connection(),
        &recovery.scheduled_jobs,
        &renderer,
    )?;
    registrations::verify(
        transaction.connection(),
        recovery.registration.as_ref(),
        &renderer,
    )?;
    if !enum_changes.is_empty() {
        enum_order::verify(
            transaction.connection(),
            enum_changes,
            recovery
                .physical_context
                .as_ref()
                .context("Enum recovery missing physical context")?,
            &renderer,
            true,
        )?;
        populated::require_reference_absence(
            transaction.connection(),
            &recovery.output_schema,
            enum_changes,
            &renderer,
        )?;
    }
    // Reject missing or changed destructive-target proofs before a typed
    // recovery witness can create even its disposable probe relation.
    physical::verify_preserved(transaction.connection(), &recovery.created_states)?;
    physical::verify_metadata(
        transaction.connection(),
        &physical::seed_preimages(&recovery.preserved, &recovery.existing_initial_rows)?,
    )?;
    for group in &recovery.existing_initial_rows {
        physical::verify_created_definition(
            transaction.connection(),
            group.definition(),
            &renderer,
        )?;
        physical::verify_initial_records(transaction.connection(), group, &renderer)?;
    }
    if let Some(structure) = &recovery.structural {
        let touched = recovery
            .created
            .iter()
            .cloned()
            .chain(replaced.iter().cloned())
            .collect();
        empty::require_postimage(
            transaction.connection(),
            artifact,
            &recovery.output_schema,
            &touched,
        )?;
        structure.preflight(transaction.connection(), &recovery.source, &renderer)?;
    }

    let job_created = scheduled_jobs::created_names(&recovery.scheduled_jobs);
    for table in recovery
        .created
        .iter()
        .filter(|table| !job_created.contains(table))
    {
        if let Some(group) = recovery
            .initial_rows
            .iter()
            .find(|group| group.table().eq_ignore_ascii_case(table))
        {
            physical::verify_created_definition(
                transaction.connection(),
                group.definition(),
                &renderer,
            )?;
            physical::verify_initial_records(transaction.connection(), group, &renderer)?;
        } else {
            ensure!(
                physical::row_count(transaction.connection(), table)? == 0,
                "new application data prevents first-apply recovery"
            );
        }
    }
    for table in recovery
        .created
        .iter()
        .filter(|table| !job_created.contains(table))
    {
        transaction.connection().query(
            &format!("DROP TABLE {}", physical::qualified(table)?),
            &mut |_| Ok(()),
        )?;
    }
    for group in &recovery.existing_initial_rows {
        transaction.connection().query(
            &format!(
                "DELETE FROM {}",
                physical::qualified(&group.table().to_ascii_lowercase())?
            ),
            &mut |_| Ok(()),
        )?;
    }
    if let Some(structure) = &recovery.structural {
        structure.restore(transaction.connection(), &recovery.source, &renderer)?;
    }
    scheduled_jobs::restore(
        transaction.connection(),
        &recovery.scheduled_jobs,
        &renderer,
    )?;
    registrations::restore(
        transaction.connection(),
        recovery.registration.as_ref(),
        &renderer,
    )?;
    enum_order::execute(transaction.connection(), enum_changes, &renderer, true)?;
    physical::write(transaction.connection(), &recovery.source)?;
    transaction.commit(|connection, _| {
        let current = read(connection)?;
        ensure!(
            current.fingerprint()? == recovery.source.fingerprint()?,
            "PostgreSQL recovery did not restore exact preimages"
        );
        physical::verify_restored(connection, &recovery.preserved, &replaced, &job_recreation)?;
        if let Some(context) = &recovery.physical_context {
            context.verify_restoration(connection, &replaced, &job_recreation)?;
            enum_order::verify(connection, enum_changes, context, &renderer, false)?;
        }
        Ok(())
    })
}

/// Discard a verified resident original generation after accepting publication.
/// The artifact remains an audit record, but exact recovery then is unavailable.
pub fn finalize(client: &PgClient, artifact: &std::path::Path) -> Result<()> {
    let recovery = recovery::load(artifact)?;
    ensure!(
        recovery.populated.is_some(),
        "publication has no retained PostgreSQL generation to finalize"
    );
    client.with_session(|connection| resident_on(connection, artifact, &recovery, true))
}

fn resident_on(
    connection: &mut PgConnection,
    artifact: &std::path::Path,
    recovery: &recovery::Recovery,
    finalize: bool,
) -> Result<()> {
    let structure = recovery
        .populated
        .as_ref()
        .context("resident recovery strategy missing")?;
    let names = physical::relations(connection)?;
    let refs = names.iter().map(String::as_str).collect::<Vec<_>>();
    let private = structure.private_relations()?;
    let catalogs = populated::catalog_lockset();
    let mut tx =
        LockedSnapshot::begin_with_generation_lockset(connection, &refs, &private, &catalogs)?;
    tx.require_private_lockset(&private)?;
    tx.require_catalog_lockset(&catalogs)?;
    ensure!(
        physical::relations(tx.connection())? == names,
        "PostgreSQL public inventory changed before resident generation operation"
    );
    physical::canonical_output(tx.connection())?;
    catalog::require_ddl_admission(&mut tx, &catalogs)?;
    if !finalize {
        recovery.require_postimage(tx.snapshot())?;
    }
    physical::require_core_layout(tx.connection())?;
    let context = recovery
        .physical_context
        .as_ref()
        .context("resident recovery physical context missing")?;
    let renderer = Renderer::new(physical::identifier_bound(tx.connection())?)?;
    let enum_changes = recovery
        .enum_order
        .as_ref()
        .map(|proof| proof.tables.as_slice())
        .unwrap_or_default();
    let mut replaced = structure.names();
    replaced.extend(enum_order::changed_names(enum_changes));
    enum_order::verify(tx.connection(), enum_changes, context, &renderer, true)?;
    if finalize {
        context.verify_finalization(tx.connection(), &recovery.created, &replaced)?;
        physical::verify_metadata(tx.connection(), &recovery.created_states)?;
        let post = structure.finalization_image(
            tx.connection(),
            artifact,
            &recovery.source,
            &recovery.output_schema,
        )?;
        populated::require_reference_originals(
            tx.connection(),
            &recovery.source.published_schema,
            enum_changes,
            &renderer,
            &private,
        )?;
        let current = populated::FinalizationImage::read(tx.connection())?;
        structure.finalize(tx.connection(), &post, &renderer)?;
        tx.commit(|c, _| {
            context.verify_finalization(c, &recovery.created, &replaced)?;
            current.require_current(c)
        })
    } else {
        context.verify_transition(tx.connection(), &recovery.created, &replaced)?;
        physical::verify_preserved(tx.connection(), &recovery.created_states)?;
        populated::require_reference_absence(
            tx.connection(),
            &recovery.output_schema,
            enum_changes,
            &renderer,
        )?;
        let post = structure.postimage(
            tx.connection(),
            artifact,
            &recovery.source,
            &recovery.output_schema,
        )?;
        populated::require_reference_originals(
            tx.connection(),
            &recovery.source.published_schema,
            enum_changes,
            &renderer,
            &private,
        )?;
        structure.restore(tx.connection(), &post, &recovery.source, &renderer)?;
        enum_order::execute(tx.connection(), enum_changes, &renderer, true)?;
        physical::write(tx.connection(), &recovery.source)?;
        tx.commit(|c, _| {
            ensure!(
                read(c)?.fingerprint()? == recovery.source.fingerprint()?,
                "resident PostgreSQL recovery did not restore complete source"
            );
            context.verify(c, &[])?;
            enum_order::verify(c, enum_changes, context, &renderer, false)?;
            physical::verify_preserved(c, &recovery.preserved)
        })
    }
}

#[cfg(test)]
mod tests;
