//! Own PostgreSQL configuration publication. Configuration semantics come only from
//! `portable`; this adapter owns physical locks, writes and postconditions.

mod catalog;
mod context;
mod enum_order;
mod index_types;
mod physical;
mod populated;
mod recovery;
mod repair;
mod selected_stage;
mod shape;
pub use selected_stage::stage_selected;

use std::path::PathBuf;

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::postgres::Renderer;
use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
use serde::Serialize;
use uuid::Uuid;

use crate::portable;
use crate::snapshot::{
    StageIdentity, StoredTimestamp,
    postgres::{LockedSnapshot, read},
};
use crate::sql::postgres::{PgClient, PgConnection};
use physical::query_on;

#[derive(Clone, Debug)]
pub struct Options {
    /// None permits a verified empty-stage no-op, never a first publication.
    /// A source XML dialect is not a target platform identity.
    pub bootstrap: Option<BootstrapOptions>,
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
    #[serde(skip_serializing_if = "is_zero")]
    pub rebuilt_tables: usize,
    pub recovery_dir: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retained_generation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resident_recovery_scope: Option<&'static str>,
    pub warnings: Vec<String>,
}

fn is_zero(value: &usize) -> bool {
    *value == 0
}

/// A settled no-op or a bounded first-generation rollback. The transaction
/// owner binds ordinary table identities before payload reads, and confirms
/// the raw preimage and exact completion before reporting success.
pub(crate) fn repair_first(
    client: &PgClient,
    profile: Option<BootstrapProfile>,
) -> Result<crate::config_repair::Report> {
    use crate::snapshot::repair::{Disposition, classify};
    use crate::sql::postgres::TransactionStatus;
    client.with_session(|connection| {
        let admitted = crate::snapshot::postgres::ordinary_public_relation_ids(
            connection,
            crate::sql::postgres::TransactionStatus::Idle,
        )?;
        let has_pending = admitted.keys().any(|name| {
            name.to_ascii_uppercase()
                .ends_with(ibcmd_restructure_engine::restructure::storage::NEW_GENERATION_SUFFIX)
        });
        ensure!(
            !has_pending || profile.is_some(),
            "interrupted PostgreSQL repair requires explicit platform"
        );
        let mut transaction = LockedSnapshot::begin_with_bound_inventory(connection, &admitted)?;
        match classify(transaction.snapshot())? {
            Disposition::Settled => ensure!(
                !has_pending,
                "repair refuses unclassified pending PostgreSQL relation"
            ),
            Disposition::FirstCopies => {
                let options = BootstrapOptions {
                    profile: profile.context(
                        "PostgreSQL first preparation repair requires explicit platform",
                    )?,
                    ..Default::default()
                };
                let raw = transaction.snapshot().clone();
                let at = clock(transaction.connection())?;
                let _ = repair::project_plan(&raw, &options, &at)?;
                let core = repair::core_relations()?;
                ensure!(
                    core == admitted.keys().cloned().collect(),
                    "unclassified PostgreSQL first preparation inventory"
                );
                repair::require_core(transaction.connection(), &core)?;
            }
            Disposition::RollbackCreated(_) => {
                let options = BootstrapOptions {
                    profile: profile
                        .context("interrupted PostgreSQL repair requires explicit platform")?,
                    ..Default::default()
                };
                let preview = transaction.snapshot().clone();
                transaction.rollback()?;
                transaction = LockedSnapshot::begin_with_bound_catalog_lockset(
                    connection,
                    &admitted,
                    &repair::catalog_lockset(),
                )?;
                transaction.require_preimage(&preview)?;
                return repair::rollback_created(transaction, &admitted, &options);
            }
        }
        transaction.commit(|connection, source| {
            ensure!(
                &read(connection)? == source,
                "repair changed the retained PostgreSQL snapshot"
            );
            // The ordinary census was bound before the held snapshot read.
            // Avoid expanding the legacy settled no-op protocol: first-copy
            // states additionally prove their full measured core above.
            if crate::snapshot::repair::has_clones(source) {
                ensure!(
                    crate::snapshot::postgres::ordinary_public_relation_ids(
                        connection,
                        TransactionStatus::InTransaction
                    )? == admitted,
                    "repair changed PostgreSQL core relation identities"
                );
                repair::require_core_catalog(connection, &repair::core_relations()?)?;
            }
            Ok(())
        })?;
        Ok(crate::config_repair::Report::noop(
            "postgres-own-settled-repair",
        ))
    })
}

pub fn apply(client: &PgClient, options: &Options) -> Result<Report> {
    apply_with_expected_stage(client, options, None)
}

pub fn apply_with_expected_stage(
    client: &PgClient,
    options: &Options,
    expected_stage: Option<StageIdentity>,
) -> Result<Report> {
    apply_with_structural_build(client, options, expected_stage, None)
}

/// The exact target build is independent of the coarse storage/XML family.
/// It is used only for measured existing descriptor changes.
pub fn apply_with_structural_build(
    client: &PgClient,
    options: &Options,
    expected_stage: Option<StageIdentity>,
    structural_build: Option<portable::ExistingStructuralBuild>,
) -> Result<Report> {
    apply_with_target(client, options, expected_stage, structural_build, None)
}

/// Retain the exact target for first-application exchange seeds and existing module flags.
pub fn apply_with_target(
    client: &PgClient,
    options: &Options,
    expected_stage: Option<StageIdentity>,
    structural_build: Option<portable::ExistingStructuralBuild>,
    target: Option<ibcmd_platform_spec::platform::PlatformSpec>,
) -> Result<Report> {
    client.with_session(|connection| {
        // Discovery precedes BEGIN. The transaction locks every existing
        // public table before its first SELECT and binds its actual inventory.
        use crate::sql::postgres::TransactionStatus;
        let admitted = crate::snapshot::postgres::ordinary_public_relation_ids(connection, TransactionStatus::Idle)?;
        let discovered = admitted.keys().cloned().collect::<std::collections::BTreeSet<_>>();
        let mut transaction = LockedSnapshot::begin_with_bound_inventory(connection, &admitted)?;
        if let Some(expected) = expected_stage {
            expected.require_first(transaction.snapshot())?;
        }
        let bootstrap = if transaction.snapshot().staged.is_empty() {
            None
        } else {
            Some(options.bootstrap.as_ref().context("PostgreSQL nonempty stage requires an explicit target platform (--platform or an explicit target setting)")?)
        };
        let resume = crate::snapshot::repair::has_clones(transaction.snapshot());
        let existing = if resume { false } else {
            let state = transaction.snapshot().validate_for_publication()?;
            state.staged.is_some() && !state.is_first_application()
        };
        let mut report = Report {
            backend: if existing { "postgres-own-change-apply" } else { "postgres-own-first-apply" },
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
            retained_generation:None,
            resident_recovery_scope:None,
            warnings: Vec::new(),
        };
        if report.nothing_to_apply {
            ensure!(!resume, "first PostgreSQL copies have no staged origin");
            transaction.commit(|_, _| Ok(()))?;
            return Ok(report);
        }
        physical::canonical_output(transaction.connection())?;
        physical::require_initial_extensions(transaction.connection())?;
        let core = physical::require_core_layout(transaction.connection())?;
        let preserved = physical::preserved(transaction.connection(), &discovered)?;
        let clock = clock(transaction.connection())?;
        let bootstrap = bootstrap.context("missing target platform")?;
        let structural = existing && structural_build.is_some() && portable::has_descriptor_changes(transaction.snapshot())?;
        let mobile_generation = structural.then(Uuid::new_v4);
        let context = if existing {
            let context=context::PhysicalContext::read(transaction.connection(), bootstrap.profile, &discovered, &core, &preserved)?;
            Some(if structural {context.with_build(structural_build.context("missing exact PostgreSQL structural build")?)?} else {context})
        } else { None };
        let (resumed_source, plan) = if resume {
            let raw = transaction.snapshot().clone();
            let measured_core = repair::core_relations()?;
            ensure!(discovered == measured_core, "unclassified PostgreSQL relations after first repair");
            repair::require_core(transaction.connection(), &measured_core)?;
            let objects = repair::public_objects(transaction.connection())?;
            let (projected, plan) = repair::project_plan(&raw, bootstrap, &clock)?;
            (Some((raw, projected, objects)), plan)
        } else if let Some(context) = &context {
            let (source, connection) = transaction.source_and_connection()?;
            let mut facts = context.change(connection, source)?.with_postgres_target(target);
            if let Some(mobile_generation) = mobile_generation {
                let renderer=Renderer::new(physical::identifier_bound(connection)?)?;
                facts=facts.with_structural_facts(populated::facts(connection,source,&context.binding(source)?,&discovered,&renderer)?)
                    .with_structural_build(structural_build)
                    .with_postgres_enum_order(mobile_generation);
                if let Some(eds) = portable::EdsPublication::plan_postgres(source, bootstrap.profile, structural_build)? {
                    facts = facts.with_eds_field(eds);
                }
            }
            (None, portable::plan_change(source, &facts, &clock)?)
        } else if structural_build.is_some_and(|build| build.profile() == bootstrap.profile)
            || portable::exchange_profile(target) == Some(bootstrap.profile) {
            let nested = structural_build.is_some_and(|build| build.profile() == bootstrap.profile);
            (None, portable::plan_first_postgres(transaction.snapshot(), bootstrap, &clock, nested)?)
        } else {
            (None, portable::plan_first(transaction.snapshot(), bootstrap, &clock)?)
        };
        let mut prepared=if plan.structural_plan().is_some(){
            ensure!(structural && !resume, "unrepresented PostgreSQL structural publication route");
            let (source,connection)=transaction.source_and_connection()?;
            let renderer=Renderer::new(physical::identifier_bound(connection)?)?;
            Some(populated::Prepared::prepare(connection,source,&plan,&context.as_ref().context("structural context missing")?.binding(source)?,&discovered,&renderer)?.context("existing PostgreSQL structural publication requires a populated retained Catalog")?)
        }else{None};
        plan.require_source(resumed_source.as_ref().map_or(transaction.snapshot(), |(_,projected,_)| projected))?;
        ensure!(
            plan.existing_initial_rows().is_empty() || (!existing && !resume),
            "PostgreSQL service initial records require a fresh first publication"
        );
        // Structural publication must observe the persistent catalogs under
        // locks before its first SELECT. This preliminary transaction has
        // made no changes; bind its complete source again after rollback.
        if resume || !plan.created_tables().is_empty() || !plan.existing_initial_rows().is_empty() || prepared.is_some() {
            transaction.rollback()?;
            let catalogs = if prepared.is_some() {populated::catalog_lockset()} else if resume { repair::catalog_lockset() } else { catalog::PERSISTENT.to_vec() };
            transaction = LockedSnapshot::begin_with_bound_catalog_lockset(
                connection,
                &admitted,
                &catalogs,
            )?;
            transaction.require_catalog_lockset(&catalogs)?;
            if let Some((raw, projected, objects)) = &resumed_source {
                transaction.require_preimage(raw)?;
                plan.require_source(projected)?;
                repair::require_core(transaction.connection(), &discovered)?;
                ensure!(repair::public_objects(transaction.connection())?==*objects,"PostgreSQL resume catalog identities changed");
            } else { plan.require_source(transaction.snapshot())?; }
            physical::canonical_output(transaction.connection())?;
            physical::require_initial_extensions(transaction.connection())?;
            ensure!(
                physical::require_core_layout(transaction.connection())? == core,
                "PostgreSQL service definitions changed before publication"
            );
            physical::verify_preserved(transaction.connection(), &preserved)?;
            if let Some(preview)=prepared.take(){
                catalog::require_ddl_admission(&mut transaction,&catalogs)?;
                catalog::require_no_publications(&mut transaction)?;
                repair::require_core_catalog(transaction.connection(),&repair::core_relations()?)?;
                let (source,connection)=transaction.source_and_connection()?;
                let context=context.as_ref().context("structural context missing")?;
                let renderer=Renderer::new(physical::identifier_bound(connection)?)?;
                let binding=context.binding(source)?;
                let _=populated::facts(connection,source,&binding,&discovered,&renderer)?;
                let strict=populated::Prepared::prepare(connection,source,&plan,&binding,&discovered,&renderer)?.context("retained Catalog population changed after read-only preview")?;
                ensure!(strict.binding()==preview.binding(),"PostgreSQL structural physical preimage changed after read-only preview");
                prepared=Some(strict);
            }
        }
        let bound = physical::identifier_bound(transaction.connection())?;
        let renderer = Renderer::new(bound)?;
        for group in plan.existing_initial_rows() {
            physical::verify_seed_preimage(transaction.connection(), &preserved, group, &renderer)?;
        }
        let permutation = enum_order::Permutation::from_plan(transaction.snapshot(), &plan)?;
        let enum_preimage = if let Some(permutation) = &permutation {
            permutation.verify(transaction.connection(), &renderer, false)?;
            Some(preserved.iter().find(|table| table.name == permutation.name())
                .context("missing PostgreSQL Enum physical preimage")?)
        } else {
            None
        };
        let expected_namespace = if let Some(structure)=&prepared {
            let [table]=structure.tables.as_slice() else {anyhow::bail!("unrepresented PostgreSQL structural table set")};
            Some(catalog::reserve_rebuild(transaction.connection(),table,&renderer)?)
        } else if !plan.created_tables().is_empty() {
            Some(catalog::require(
                transaction.connection(),
                plan.created_tables(),
                &renderer,
            )?)
        } else {
            None
        };
        if let Some(context) = &context {
            // Establish the plan's source and full backend binding once again
            // under the same held locks before any durable artifact or writes.
            let current = read(transaction.connection())?;
            plan.require_source(&current)?;
            context.require_current(transaction.connection())?;
            plan.require_context_binding(&context.binding(&current)?)?;
        }
        if let Some((raw, _, objects)) = &resumed_source {
            transaction.require_preimage(raw)?;
            ensure!(crate::snapshot::postgres::ordinary_public_relation_ids(transaction.connection(), TransactionStatus::InTransaction)? == admitted, "PostgreSQL resume core identities changed");
            ensure!(repair::public_objects(transaction.connection())?==*objects,"PostgreSQL resume catalog identities changed before writing");
        }
        physical::validate_write(transaction.snapshot(), plan.output())?;
        // A resident Catalog binds the complete main metadata postimage.
        // A later body/template publication invalidates that artifact as
        // surely as another rebuild. No-op returned above; staging/reset
        // are separate and may restore this exact settled preimage.
        populated::require_resolved_generation(transaction.connection())?;
        // File-synced preimages precede DDL. The resident artifact is fully
        // sealed before the commit attempt, with checked Unix directory flush.
        let mut recovery = if let Some(structure)=&prepared {
            recovery::save_resident(&options.recovery_root,transaction.snapshot(),&plan,context.as_ref().context("structural context missing")?.record()?,structure)?
        } else if permutation.is_some() {
            recovery::save_enum(
                &options.recovery_root,
                transaction.snapshot(),
                &plan,
                context.as_ref().context("PostgreSQL Enum context missing")?.record()?,
                &admitted,
                &clock,
                mobile_generation.context("PostgreSQL Enum mobile version missing")?,
            )?
        } else { recovery::save(
            &options.recovery_root,
            transaction.snapshot(),
            &plan,
            &preserved,
        )? };
        let first_metadata_only = !existing && !resume
            && plan.created_tables().is_empty() && plan.initial_rows().is_empty()
            && plan.existing_initial_rows().is_empty();
        report.generation = Some(plan.generation().to_string());
        report.created_tables = plan.created_tables().len();
        if let Some(structure)=&mut prepared {
            report.rebuilt_tables=structure.recovery.names().len();
            report.retained_generation=Some(structure.namespace_name());
            report.resident_recovery_scope=Some("process-and-transaction-only");
            structure.execute(transaction.connection(),&renderer)?;
        }
        if let Some(permutation) = &permutation {
            permutation.execute(transaction.connection(), &renderer, false)?;
        }
        for table in plan.created_tables() {
            crate::cancel::check()?;
            for statement in renderer.create_table(table, "NG")? {
                let tag = ddl_tag(&statement)?;
                physical::command(transaction.connection(), &statement, tag)?;
            }
            if let Some(group) = plan.initial_rows_for(&table.name) {
                group.validate(table)?;
                physical::insert_initial_records(transaction.connection(), group, &renderer, "NG")?;
            }
            for statement in renderer.publish_generation(table, "NG")? {
                let tag = ddl_tag(&statement)?;
                physical::command(transaction.connection(), &statement, tag)?;
            }
        }
        for group in plan.existing_initial_rows() {
            physical::insert_initial_records(transaction.connection(), group, &renderer, "")?;
        }
        let (source, connection) = transaction.source_and_connection()?;
        physical::write(connection, source, plan.output())?;
        let verify_and_seal =
            |connection: &mut PgConnection, recovery: &recovery::Artifact| -> Result<()> {
                let preserved_after=if let Some(structure)=&prepared {
                    let touched=structure.recovery.names();
                    preserved.iter().filter(|state|!touched.contains(&state.name)).cloned().collect::<Vec<_>>()
                }else if let Some(permutation)=&permutation {
                    preserved.iter().filter(|state|state.name!=permutation.name()).cloned().collect()
                }else{preserved.clone()};
                verify(connection, &plan, &preserved_after, &core, &discovered, &renderer)?;
                if let Some(structure)=&prepared {
                    structure.verify(connection,&renderer)?;
                    let touched=structure.recovery.names();
                    let post=crate::snapshot::postgres::ordinary_public_relation_ids(connection,TransactionStatus::InTransaction)?;
                    ensure!(admitted.iter().all(|(name,oid)|if touched.contains(name){post.get(name).is_some_and(|actual|actual!=oid)}else{post.get(name)==Some(oid)}),"PostgreSQL structural publication changed unrelated physical identity");
                }
                if let Some(permutation) = &permutation {
                    permutation.verify(connection, &renderer, true)?;
                    context.as_ref().context("PostgreSQL Enum context missing")?
                        .require_database(connection)?;
                    let postimage = physical::state(connection, permutation.name())?;
                    enum_preimage.context("missing PostgreSQL Enum table preimage")?
                        .require_same_layout(&postimage)?;
                    ensure!(
                        crate::snapshot::postgres::ordinary_public_relation_ids(connection, TransactionStatus::InTransaction)? == admitted,
                        "PostgreSQL Enum publication changed physical relation identities"
                    );
                    return recovery.seal_enum(&postimage);
                }
                if let Some(context) = &context {
                    context.require_database(connection)?;
                }
                if let Some(expected) = &expected_namespace {
                    ensure!(
                        catalog::namespace(connection)? == *expected,
                        "PostgreSQL post-publication relation namespace differs"
                    );
                }
                if let Some((_, _, objects)) = &resumed_source {
                    repair::require_core_catalog(connection, &discovered)?;
                    let post = crate::snapshot::postgres::ordinary_public_relation_ids(connection, TransactionStatus::InTransaction)?;
                    ensure!(admitted.iter().all(|(name,oid)|post.get(name)==Some(oid)), "PostgreSQL resumed publication replaced a core identity");
                    let post_objects = repair::public_objects(connection)?;
                    ensure!(objects.iter().all(|(id,name)|post_objects.get(id)==Some(name)),"PostgreSQL resumed publication replaced a retained catalog object");
                }
                if let Some(structure)=&prepared {
                    structure.seal(recovery.path())?;
                    return recovery.sync_resident_directories();
                }
                if first_metadata_only {
                    return recovery::first_metadata::seal(connection, recovery, &admitted, &core);
                }
                if !plan.existing_initial_rows().is_empty() {
                    let post = crate::snapshot::postgres::ordinary_public_relation_ids(connection, TransactionStatus::InTransaction)?;
                    ensure!(admitted.iter().all(|(name,oid)| post.get(name)==Some(oid)), "PostgreSQL service publication replaced a retained relation");
                }
                let created = plan
                    .created_tables()
                    .iter()
                    .map(|table| table.name.as_str())
                    .chain(plan.existing_initial_rows().iter().map(|group| group.table()))
                    .map(|name| physical::state(connection, &name.to_ascii_lowercase()))
                    .collect::<Result<Vec<_>>>()?;
                recovery.seal(&created)
            };
        report.active_rows = plan.output().active.len();
        report.params_rows = plan.output().params.len();
        report.files_rows = plan.output().files.len();
        report.warnings = plan.warnings().to_vec();
        if options.rehearse {
            verify_and_seal(transaction.connection(), &recovery)?;
            transaction.rollback()?;
            report.retained_generation=None;
            report.resident_recovery_scope=None;
        } else {
            // Verify above and inside the owner before attempting COMMIT.
            // From the attempt onwards a lost receipt is ambiguous; retain
            // the immutable preimages even when the command reports error.
            transaction
                .commit(|connection, _| {
                    verify_and_seal(connection, &recovery)?;
                    recovery.retain();
                    Ok(())
                })
                .map_err(|error| {
                    anyhow::anyhow!(
                        "{error:#}; preimage directory (if commit attempted): {}",
                        recovery.path().display()
                    )
                })?;
            report.executed = true;
            report.recovery_dir = Some(recovery.path().to_owned());
        }
        Ok(report)
    })
}

fn ddl_tag(statement: &str) -> Result<&'static str> {
    // These are only statements of the typed renderer, not external SQL.
    for (prefix, tag) in [
        ("CREATE TABLE ", "CREATE TABLE"),
        ("ALTER TABLE ", "ALTER TABLE"),
        ("CREATE INDEX ", "CREATE INDEX"),
        ("CREATE UNIQUE INDEX ", "CREATE INDEX"),
        ("ALTER INDEX ", "ALTER INDEX"),
    ] {
        if statement.starts_with(prefix) {
            return Ok(tag);
        }
    }
    anyhow::bail!("unknown PostgreSQL first-publication DDL")
}

/// Restore an exact staged service preimage and its bound physical image.
pub fn recover(client: &PgClient, artifact: &std::path::Path) -> Result<()> {
    if artifact
        .join(recovery::first_metadata::POSTIMAGE)
        .try_exists()?
    {
        return recovery::first_metadata::recover(client, artifact);
    }
    if artifact.join(recovery::ENUM_POSTIMAGE).try_exists()? {
        return enum_order::recover(client, artifact);
    }
    resident(client, artifact, false)
}

/// Permanently release only the verified retained generation. Ordinary
/// committed public DML is preserved; later metadata stages are refused.
pub fn finalize(client: &PgClient, artifact: &std::path::Path) -> Result<()> {
    resident(client, artifact, true)
}

fn resident(client: &PgClient, artifact: &std::path::Path, finalize: bool) -> Result<()> {
    use crate::sql::postgres::TransactionStatus;
    let resident = recovery::load_resident(artifact)?;
    client.with_session(|connection| {
        resident.context.require_database(connection)?;
        let admitted = crate::snapshot::postgres::ordinary_public_relation_ids(
            connection,
            TransactionStatus::Idle,
        )?;
        ensure!(
            admitted
                .keys()
                .cloned()
                .collect::<std::collections::BTreeSet<_>>()
                == resident.context.inventory,
            "resident public relation inventory changed"
        );
        let private = resident.recovery.private_relations()?;
        let catalogs = populated::catalog_lockset();
        let mut transaction =
            LockedSnapshot::begin_resident(connection, &admitted, &catalogs, &private)?;
        catalog::require_ddl_admission(&mut transaction, &catalogs)?;
        catalog::require_no_publications(&mut transaction)?;
        physical::canonical_output(transaction.connection())?;
        resident
            .context
            .require_database(transaction.connection())?;
        physical::require_initial_extensions(transaction.connection())?;
        ensure!(
            physical::require_core_layout(transaction.connection())? == resident.context.core,
            "resident recovery core physical layout changed"
        );
        repair::require_core_catalog(transaction.connection(), &repair::core_relations()?)?;
        ensure!(
            transaction.snapshot().fingerprint()? == resident.output_fingerprint
                && transaction.snapshot().published_schema == resident.output_schema,
            "resident PostgreSQL metadata postimage changed; refusing later stage or publication"
        );
        transaction.snapshot().validate_for_portable_apply()?;
        let renderer = Renderer::new(physical::identifier_bound(transaction.connection())?)?;
        if finalize {
            let post = resident.recovery.finalization_image(
                transaction.connection(),
                artifact,
                &resident.source,
                &resident.output_schema,
            )?;
            let public = populated::FinalizationImage::read(transaction.connection())?;
            resident
                .recovery
                .finalize(transaction.connection(), &post, &renderer)?;
            transaction.commit(|connection, source| {
                ensure!(
                    &read(connection)? == source,
                    "finalization changed configuration snapshot"
                );
                public.require_current(connection)
            })?;
        } else {
            let post = resident.recovery.postimage(
                transaction.connection(),
                artifact,
                &resident.source,
                &resident.output_schema,
            )?;
            physical::validate_write(transaction.snapshot(), &resident.source)?;
            resident.recovery.restore(
                transaction.connection(),
                &post,
                &resident.source,
                &renderer,
            )?;
            let (current, connection) = transaction.source_and_connection()?;
            physical::write(connection, current, &resident.source)?;
            transaction.commit(|connection, _| {
                ensure!(
                    read(connection)? == resident.source,
                    "resident recovery changed exact source snapshot"
                );
                physical::verify_preserved(connection, &resident.context.preserved)?;
                resident.recovery.require_restored(connection)?;
                ensure!(
                    physical::require_core_layout(connection)? == resident.context.core,
                    "resident recovery changed core physical definition"
                );
                let actual = crate::snapshot::postgres::ordinary_public_relation_ids(
                    connection,
                    TransactionStatus::InTransaction,
                )?;
                let old = private
                    .iter()
                    .map(|(name, oid)| (name.name(), *oid))
                    .collect::<std::collections::BTreeMap<_, _>>();
                ensure!(
                    actual.len() == admitted.len()
                        && admitted.iter().all(|(name, id)| actual.get(name)
                            == Some(old.get(name.as_str()).unwrap_or(id))),
                    "resident recovery changed unrelated relation identity"
                );
                Ok(())
            })?;
        }
        Ok(())
    })
}

fn clock(connection: &mut PgConnection) -> Result<StoredTimestamp> {
    let mut values = Vec::new();
    query_on(
        connection,
        "SELECT pg_catalog.to_char(LOCALTIMESTAMP(0), 'YYYY-MM-DD\"T\"HH24:MI:SS.US AD')",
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
    preserved: &[physical::TableState],
    core: &[physical::Definition],
    discovered: &std::collections::BTreeSet<String>,
    renderer: &Renderer,
) -> Result<()> {
    crate::cancel::check()?;
    let actual = read(connection)?;
    if plan.context_binding().is_some() {
        actual.validate_for_portable_apply()?;
    } else {
        actual.validate()?;
    }
    ensure!(
        actual.fingerprint()? == plan.output().fingerprint()?,
        "PostgreSQL publication differs from the complete planned postimage"
    );
    physical::verify_seeded_publication(
        connection,
        preserved,
        plan.existing_initial_rows(),
        renderer,
    )?;
    ensure!(
        physical::require_core_layout(connection)? == core,
        "PostgreSQL service table definitions changed during publication"
    );
    let mut expected_relations = discovered.clone();
    for table in plan.created_tables() {
        ensure!(
            expected_relations.insert(table.name.to_ascii_lowercase()),
            "duplicate PostgreSQL final relation"
        );
        physical::verify_created(
            connection,
            table,
            renderer,
            plan.initial_rows_for(&table.name),
        )?;
    }
    ensure!(
        physical::relations(connection)? == expected_relations,
        "PostgreSQL post-publication inventory differs"
    );
    Ok(())
}
