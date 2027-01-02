//! Configuration publication in a closed File base, without platform executables.

mod enum_order;
mod initial;
mod repair;
mod structural;
mod tables;
pub use tables::definition as table_definition;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::{Cell, ConfigRow, Mutation, Row, Timestamp, WriteSession, open_for_write};
use serde::Serialize;

use crate::portable::{
    ChangeContext, ExistingStructuralBuild, PublicationPlan, plan_change, plan_first_file,
};
use crate::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
use crate::snapshot::{
    ConfigurationSnapshot, PortableConfigurationState, StageIdentity, StoredRow, StoredTimestamp,
    file::{self, FileSnapshot},
};

#[derive(Debug, Serialize)]
pub struct FileApplyReport {
    pub operation: &'static str,
    pub backend: &'static str,
    pub ok: bool,
    pub nothing_to_apply: bool,
    pub generation: Option<String>,
    pub configuration_rows: usize,
    pub params_rows: usize,
    pub files_rows: usize,
    pub created_tables: usize,
    pub restructured_tables: usize,
    pub backup: Option<PathBuf>,
    pub preserved_platform_state: Vec<String>,
    pub warnings: Vec<String>,
}

fn report(snapshot: &ConfigurationSnapshot) -> FileApplyReport {
    FileApplyReport {
        operation: "infobase config apply",
        backend: "file-infobase-own-apply",
        ok: true,
        nothing_to_apply: false,
        generation: None,
        configuration_rows: snapshot.active.len(),
        params_rows: snapshot.params.len(),
        files_rows: snapshot.files.len(),
        created_tables: 0,
        restructured_tables: 0,
        backup: None,
        preserved_platform_state: Vec::new(),
        warnings: Vec::new(),
    }
}

/// Plan from the same physical descriptor that will publish the result.
pub fn apply(path: &Path, profile: Option<BootstrapProfile>) -> Result<FileApplyReport> {
    apply_with_expected_stage(path, profile, None)
}

pub fn apply_with_expected_stage(
    path: &Path,
    profile: Option<BootstrapProfile>,
    expected_stage: Option<StageIdentity>,
) -> Result<FileApplyReport> {
    apply_with_structural_build(path, profile, expected_stage, None)
}

/// Preserve the explicit build's measured existing structural policy. An
/// unnamed build can still use first, module-only and empty-stage routes.
pub fn apply_with_structural_build(
    path: &Path,
    profile: Option<BootstrapProfile>,
    expected_stage: Option<StageIdentity>,
    structural_build: Option<ExistingStructuralBuild>,
) -> Result<FileApplyReport> {
    apply_with_target(path, profile, expected_stage, structural_build, None)
}

/// Retain the explicitly resolved target for first-application exchange seeds.
pub fn apply_with_target(
    path: &Path,
    profile: Option<BootstrapProfile>,
    expected_stage: Option<StageIdentity>,
    structural_build: Option<ExistingStructuralBuild>,
    target: Option<ibcmd_platform_spec::platform::PlatformSpec>,
) -> Result<FileApplyReport> {
    let mut session = open_for_write(path)?;
    let (raw, settled_generation) = file::read_for_apply(&mut session)?;
    if raw.object_stage.is_some() {
        ensure!(
            profile == Some(BootstrapProfile::Platform854),
            "Для применения конфигурации из хранилища 8.5.4 укажите --platform=8.5.4 или используйте штатный ibcmd."
        );
    }
    if let Some(expected) = expected_stage {
        expected.require_first(&raw.configuration)?;
    }
    if let Some(generation) = settled_generation {
        // An applied object tree has no classic generation UUID or pending
        // rows. Report its config OID without planning a schema transition.
        let mut result = report(&raw.configuration);
        result.nothing_to_apply = true;
        result.generation = Some(generation);
        return Ok(result);
    }
    // Selected classic stages can inherit the active version. Check the
    // effective mode before planning, including stages left by create.
    if !raw.configuration.staged.is_empty()
        && (session.has_object_tables()? || profile == Some(BootstrapProfile::Platform854))
    {
        let admission = require_file_854_mode(&raw.configuration.staged, &raw.configuration.active);
        if raw.storage == ibcmd_filedb::ConfigStorage::Objects && raw.object_stage.is_none() {
            admission.context(
                "Штатный ibcmd 8.5.4 не видит эту подготовку в CONFIGSAVE. Чтобы заменить её, выполните ibcmd-rs infobase config reset и повторите импорт или загрузку штатным ibcmd.",
            )?;
        } else {
            admission?;
        }
    }
    let (source, pending_files) = repair::resume(&mut session, raw)?;
    let state = source.configuration.validate_for_publication()?;
    if state.staged.is_none() {
        let mut result = report(&source.configuration);
        result.nothing_to_apply = true;
        result.generation = state.active.map(|generation| generation.to_string());
        return Ok(result);
    }
    // Compatibility and the stored descriptor tuple are not the target
    // platform: 8.5.1 can apply configurations at 8.3.27 compatibility.
    // The empty-stage return above is independent of the publication profile.
    let profile = profile.context(
        "nonempty File stage requires an explicit target platform (--platform=8.3.27, 8.3.27.1989, 8.3.27.2214, 8.3.27.2342, 8.5.1, 8.5.1.1150, 8.5.1.1529, 8.5.4, 8.5.4.2072 or an explicit target setting). XML source version and configuration compatibility do not identify it",
    )?;
    let options = BootstrapOptions {
        profile,
        ..BootstrapOptions::default()
    };
    let now = StoredTimestamp::File(Timestamp::now_local()?.0);
    let plan = if state.is_first_application() {
        plan_first_file(
            &source.configuration,
            &options,
            &now,
            structural_build,
            target,
        )?
    } else {
        let context =
            read_change_context_with_build(&mut session, &source, profile, structural_build)?;
        plan_change(&source.configuration, &context, &now)?
    };
    if let Some(files) = pending_files {
        files.require_plan(&plan)?;
    }
    apply_plan(session, &source, &plan)
}

fn require_file_854_mode(staged: &[StoredRow], active: &[StoredRow]) -> Result<()> {
    use ibcmd_restructure::service_cache::configuration_rows::VERSION;

    let version = staged
        .iter()
        .chain(active)
        .find(|row| row.name.eq_ignore_ascii_case(VERSION))
        .context("Для применения в базе 8.5.4 нужна строка version. Используйте штатный ibcmd.")?;
    ensure!(
        version.part == 0 && version.data_size == version.bytes.len() as u64,
        "Неполная строка version в базе 8.5.4. Используйте штатный ibcmd."
    );
    ibcmd_filedb::ConfigStorage::require_classic_apply(&version.bytes)?;
    Ok(())
}

pub fn repair_first(
    path: &Path,
    profile: Option<BootstrapProfile>,
) -> Result<crate::config_repair::Report> {
    repair::repair(path, profile)
}

/// Read real registration and extension-state facts through the same locked
/// File descriptor; the opaque context is bound to its entire physical source.
pub fn read_change_context(
    session: &mut WriteSession,
    source: &FileSnapshot,
    profile: BootstrapProfile,
) -> Result<ChangeContext> {
    read_change_context_with_build(session, source, profile, None)
}

/// Bind an explicitly identified target build to the held physical source.
pub fn read_change_context_with_build(
    session: &mut WriteSession,
    source: &FileSnapshot,
    profile: BootstrapProfile,
    structural_build: Option<ExistingStructuralBuild>,
) -> Result<ChangeContext> {
    source.require_current(session)?;
    // Existing active/pending extension publication is a separate transition.
    initial::check_environment(session, &source.configuration, true)?;
    let mut work = crate::portable::node_transition_required(&source.configuration)?;
    for role in ["_ConfigChngR", "_ConfigChngR_ExtProps"] {
        let names = session
            .tables()
            .filter(|table| table.name.eq_ignore_ascii_case(role))
            .map(|table| table.name.clone())
            .collect::<Vec<_>>();
        ensure!(
            names.len() <= 1,
            "ambiguous File registration relation {role}"
        );
        if let Some(name) = names.first() {
            work |= !session.rows(name)?.is_empty();
        }
    }
    let context = ChangeContext::verified(
        &source.configuration,
        source.source_identity().to_owned(),
        profile,
        work,
    )?
    .with_structural_build(structural_build)
    .with_file_enum_order();
    if let Some(eds) =
        crate::portable::EdsPublication::plan(&source.configuration, profile, structural_build)?
    {
        let schema = ibcmd_restructure::schema::DbSchema::parse_strict(
            &source.configuration.published_schema,
        )?;
        structural::require_relation_inventory(session, &schema)?;
        source.require_current(session)?;
        Ok(context.with_eds_field(eds))
    } else if let Some(report) = crate::portable::ReportSchemaPublication::plan(
        &source.configuration,
        profile,
        structural_build,
    )? {
        let schema = ibcmd_restructure::schema::DbSchema::parse_strict(
            &source.configuration.published_schema,
        )?;
        structural::require_relation_inventory(session, &schema)?;
        source.require_current(session)?;
        Ok(context.with_file_report_schema(report))
    } else if crate::portable::has_descriptor_changes(&source.configuration)? {
        Ok(context.with_structural_facts(structural::facts(session, source)?))
    } else if let Some(body) = crate::portable::retained_role_rights(&source.configuration)? {
        require_role_security_census(session)?;
        Ok(context.with_file_role_rights(body))
    } else {
        Ok(context)
    }
}

/// Dry-run the ordinary atomic consumer under the same File write lock
/// before this selected descriptor may be written to ConfigSave.
pub fn preflight_retained_eds_stage(
    session: &mut WriteSession,
    source: &FileSnapshot,
    build: ExistingStructuralBuild,
    rows: &[ConfigRow],
) -> Result<()> {
    source.require_current(session)?;
    let prospective = source.prospective_selected_stage(rows)?;
    let context =
        read_change_context_with_build(session, &prospective, build.profile(), Some(build))?;
    ensure!(
        context.has_eds_field(),
        "selected EDS descriptor did not produce a supported File publication"
    );
    let now = StoredTimestamp::File(Timestamp::now_local()?.0);
    plan_change(&prospective.configuration, &context, &now)?;
    source.require_current(session)
}

/// This census is bound by the File source identity under the writer lock.
/// Only the ordered relation layout and record slots are read.
fn require_role_security_census(session: &mut WriteSession) -> Result<()> {
    // Ordered fields measured on both retained File role controls.
    let relations: [(&str, &[&str]); 4] = [
        (
            "v8users",
            &[
                "id", "name", "descr", "osname", "changed", "rolesid", "show", "data", "eauth",
                "admrole", "ussprh", "email",
            ],
        ),
        ("v8userpwdplcs", &["name", "data"]),
        ("v8usersmatkeys", &["id", "providersh", "matkeysh", "data"]),
        (
            "_usersworkhistory",
            &[
                "_id",
                "_userid",
                "_url",
                "_date",
                "_urlhash",
                "_ecsactivity",
            ],
        ),
    ];
    let mut names = Vec::with_capacity(relations.len());
    for (name, fields) in relations {
        let mut matches = session
            .tables()
            .filter(|table| table.name.eq_ignore_ascii_case(name));
        let table = matches
            .next()
            .with_context(|| format!("missing File Role security relation {name}"))?;
        ensure!(
            matches.next().is_none(),
            "ambiguous File Role security relation {name}"
        );
        ensure!(
            table.fields.len() == fields.len()
                && table
                    .fields
                    .iter()
                    .zip(fields)
                    .all(|(field, expected)| field.name.eq_ignore_ascii_case(expected)),
            "unknown File Role security columns in {name}"
        );
        names.push(table.name.clone());
    }
    let table_names = names.iter().map(String::as_str).collect::<Vec<_>>();
    session.validate_table_layouts(&table_names)?;
    for name in &names {
        session.record_count(name)?;
    }
    Ok(())
}

/// The backend consumes a shared semantic plan; it does not manufacture schema
/// or service changes by copying staging rows or interpreting SQL strings.
pub fn apply_plan(
    mut session: WriteSession,
    source: &FileSnapshot,
    plan: &PublicationPlan,
) -> Result<FileApplyReport> {
    source.require_current(&session)?;
    plan.require_source(&source.configuration)?;
    plan.require_context_binding(source.source_identity())?;
    let first = source
        .configuration
        .validate_for_publication()?
        .is_first_application();
    ensure!(
        first || plan.context_binding().is_some(),
        "existing File plan has no bound backend context"
    );
    initial::check_environment(
        &mut session,
        &source.configuration,
        !first
            && plan.structural_plan().is_none()
            && plan.output().published_schema == source.configuration.published_schema
            && plan.output().schema_storage == source.configuration.schema_storage,
    )?;
    let output = plan.output();
    let state = if first {
        PortableConfigurationState::from(output.validate()?)
    } else {
        output.validate_for_portable_apply()?
    };
    ensure!(
        output.staged.is_empty(),
        "File publication plan leaves a pending stage"
    );
    let generation_matches = state.active == Some(plan.generation());
    ensure!(
        generation_matches,
        "File publication output has a different active generation"
    );
    if session.has_object_tables()? {
        require_file_854_mode(&output.active, &[])?;
    }
    let config = physical(&output.active)?;
    session.require_config_write(&config)?;
    let stage = physical(&output.staged)?;
    let params = physical(&output.params)?;
    let files = physical(&output.files)?;
    let schemas = schema_storage(&session, output)?;
    let published = published_schema(&session, output)?;
    let definitions = tables::definitions(&output.published_schema, plan.created_tables())?;
    let initial_records = definitions
        .iter()
        .map(|definition| {
            tables::initial_records(definition, plan.initial_rows_for(&definition.name))
        })
        .collect::<Result<Vec<_>>>()?;
    let mut existing_records = Vec::new();
    for group in plan.existing_initial_rows() {
        ensure!(first, "core seeds require first publication");
        let definition = tables::definition(
            &crate::restructure::schema::DbSchema::parse(&output.published_schema)?,
            group.definition(),
        )?;
        // The File catalog uses uppercase identifiers. Keep the portable
        // mixed-case spelling for the typed row/descriptor comparison.
        let actual_name = group.table().to_ascii_uppercase();
        session.validate_table_layouts(&[&actual_name])?;
        let actual = session
            .table(&actual_name)
            .context("File initial core seed table is absent")?;
        ensure!(
            actual.fields == definition.fields && actual.indexes == definition.indexes,
            "File existing core seed definition differs from the measured schema"
        );
        ensure!(
            session.rows(&actual_name)?.is_empty(),
            "File initial core seed preimage is not empty"
        );
        existing_records.push((
            actual_name,
            tables::initial_records(&definition, Some(group))?,
        ));
    }
    let rewritten = if plan.structural_plan().is_some() {
        Some(structural::prepare(&mut session, source, plan)?)
    } else {
        None
    };
    let reordered = plan
        .enum_order()
        .map(|order| {
            ensure!(
                output.published_schema == source.configuration.published_schema,
                "File Enum order changes the published schema"
            );
            enum_order::prepare(&mut session, &source.configuration, order)
        })
        .transpose()?;
    let mut mutations = vec![
        Mutation::Config {
            table: "CONFIG",
            rows: &config,
        },
        Mutation::Config {
            table: "CONFIGSAVE",
            rows: &stage,
        },
    ];
    if let Some(stage) = &source.object_stage {
        ensure!(first, "object transition requires a first publication");
        mutations.push(stage.mutation());
    }
    // Preserve pages of unmodified service tables in an existing publication,
    // rather than rewriting an unchanged physical preimage.
    if first || output.params != source.configuration.params {
        mutations.push(Mutation::Config {
            table: "PARAMS",
            rows: &params,
        });
    }
    if first || output.files != source.configuration.files {
        mutations.push(Mutation::Config {
            table: "FILES",
            rows: &files,
        });
    }
    if first || output.schema_storage != source.configuration.schema_storage {
        mutations.push(Mutation::Rows {
            table: "SCHEMASTORAGE",
            rows: &schemas,
        });
    }
    if first || output.published_schema != source.configuration.published_schema {
        mutations.push(Mutation::Rows {
            table: "DBSCHEMA",
            rows: &published,
        });
    }
    for (definition, rows) in definitions.iter().zip(&initial_records) {
        ensure!(
            !session
                .tables()
                .any(|table| table.name.eq_ignore_ascii_case(&definition.name)),
            "File plan would replace an existing application table {}",
            definition.name
        );
        mutations.push(Mutation::Define { definition, rows });
    }
    for (table, rows) in &existing_records {
        mutations.push(Mutation::Rows { table, rows });
    }
    if let Some(rewritten) = &rewritten {
        mutations.push(Mutation::Define {
            definition: &rewritten.definition,
            rows: &rewritten.rows,
        });
    }
    if let Some(reordered) = &reordered {
        for (table, rows) in reordered {
            mutations.push(Mutation::Rows { table, rows });
        }
    }
    let mut result = report(output);
    result.generation = Some(plan.generation().to_string());
    result.created_tables = definitions.len();
    result.restructured_tables = usize::from(rewritten.is_some());
    result.warnings = plan.warnings().to_vec();
    result.preserved_platform_state = plan
        .preserved_platform_state()
        .iter()
        .map(|value| (*value).to_owned())
        .collect();
    let reports =
        session.mutate_at_snapshot_guarded(source.source_identity(), &mutations, |_| {
            crate::cancel::check().map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))
        })?;
    result.backup = reports.first().map(|report| report.backup.clone());
    Ok(result)
}

fn timestamp(value: &StoredTimestamp) -> Result<Timestamp> {
    let StoredTimestamp::File(bytes) = value else {
        anyhow::bail!("File apply requires File timestamp representations");
    };
    Ok(Timestamp(*bytes))
}

fn physical(rows: &[StoredRow]) -> Result<Vec<ConfigRow>> {
    rows.iter()
        .map(|row| {
            Ok(ConfigRow {
                file_name: row.name.clone(),
                part_no: row.part,
                creation: timestamp(&row.creation)?,
                modified: timestamp(&row.modified)?,
                attributes: row.attributes,
                data_size: row.data_size,
                binary: row.bytes.clone(),
            })
        })
        .collect()
}

fn schema_storage(session: &WriteSession, output: &ConfigurationSnapshot) -> Result<Vec<Row>> {
    let table = session
        .table("SCHEMASTORAGE")
        .context("File has no SCHEMASTORAGE")?;
    output
        .schema_storage
        .iter()
        .map(|schema| {
            named_row(
                table,
                vec![
                    ("SCHEMAID", Cell::Number(schema.id.to_string())),
                    ("STATUS", Cell::Number(schema.status.to_string())),
                    ("CURRENTSCHEMA", Cell::Binary(schema.current_schema.clone())),
                    (
                        "NEWGENCREATED",
                        Cell::Binary(schema.new_generation_created.clone()),
                    ),
                    (
                        "NEWGENDROPPED",
                        Cell::Binary(schema.new_generation_dropped.clone()),
                    ),
                ],
            )
        })
        .collect()
}

fn published_schema(session: &WriteSession, output: &ConfigurationSnapshot) -> Result<Vec<Row>> {
    let table = session.table("DBSCHEMA").context("File has no DBSCHEMA")?;
    Ok(vec![named_row(
        table,
        vec![(
            "SERIALIZEDDATA",
            Cell::Binary(output.published_schema.clone()),
        )],
    )?])
}

fn named_row(table: &ibcmd_filedb::Table, values: Vec<(&str, Cell)>) -> Result<Row> {
    let mut values: std::collections::BTreeMap<_, _> = values.into_iter().collect();
    ensure!(
        table.fields.len() == values.len(),
        "{}: schema field count changed",
        table.name
    );
    table
        .fields
        .iter()
        .map(|field| {
            values
                .remove(field.name.as_str())
                .with_context(|| format!("{}: unknown schema field {}", table.name, field.name))
        })
        .collect()
}
