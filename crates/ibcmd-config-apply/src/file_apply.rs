//! Configuration publication in a closed File base, without platform executables.

mod context;
mod enum_order;
mod initial;
mod migration;
mod registrations;
mod repair;
mod resume;
mod scheduled_jobs;
mod structural;
mod tables;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::{Cell, ConfigRow, Mutation, Row, Timestamp, WriteSession, open_for_write};
use serde::Serialize;

use crate::portable::{
    ChangeContext, PublicationMode, PublicationPlan, plan_change, plan_dynamic_help,
    plan_first_with_empty_extension_store,
};
use crate::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
use crate::restructure::plan::NameAllocation;
use crate::snapshot::{
    ActiveConfiguration, ConfigurationSnapshot, StoredRow, StoredTimestamp,
    file::{self, FileSnapshot},
};

pub use repair::{FileRepairReport, repair, repair_with_profile};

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
    apply_with_name_allocation(path, profile, NameAllocation::default())
}

/// Use the exact native numbering contract when that build is explicitly
/// selected. The family-only API retains its historical allocation behavior.
pub fn apply_with_name_allocation(
    path: &Path,
    profile: Option<BootstrapProfile>,
    name_allocation: NameAllocation,
) -> Result<FileApplyReport> {
    apply_with_mode(path, profile, name_allocation, PublicationMode::Exclusive)
}

/// Reuse the existing locked, atomically replaced File publication path.
pub fn apply_with_mode(
    path: &Path,
    profile: Option<BootstrapProfile>,
    name_allocation: NameAllocation,
    mode: PublicationMode,
) -> Result<FileApplyReport> {
    let mut session = open_for_write(path)?;
    let raw = file::read_raw(&mut session)?;
    let (source, pending) = resume::project(raw)?;
    if pending.is_some() {
        repair::require_settled_core_catalog(&session)?;
    }
    let state = source.configuration.validate()?;
    if state.staged.is_none() {
        let mut result = report(&source.configuration);
        result.nothing_to_apply = true;
        result.generation = match state.active {
            ActiveConfiguration::Applied(versions) => Some(versions.generation.to_string()),
            ActiveConfiguration::Uninitialized => None,
        };
        return Ok(result);
    }
    let profile = profile
        .map(Ok)
        .unwrap_or_else(|| infer_profile(&source.configuration))?;
    let options = BootstrapOptions {
        profile,
        ..BootstrapOptions::default()
    };
    let now = StoredTimestamp::File(Timestamp::now_local()?.0);
    let plan = if state.is_first_application() {
        ensure!(
            mode == PublicationMode::Exclusive,
            "first configuration publication is not retained dynamic Help"
        );
        initial::require_environment(&mut session, &source.configuration)?;
        plan_first_with_empty_extension_store(&source.configuration, &options, &now, None)?
    } else {
        let context = read_change_context(&mut session, &source, profile)?
            .with_name_allocation(name_allocation);
        match mode {
            PublicationMode::Exclusive => plan_change(&source.configuration, &context, &now)?,
            PublicationMode::DynamicHelp => {
                plan_dynamic_help(&source.configuration, &context, &now)?
            }
        }
    };
    if let Some(pending) = pending {
        pending.require_plan(&plan)?;
    }
    apply_plan(session, &source, &plan)
}

/// Read backend facts through the same publication descriptor. The returned
/// context cannot be constructed or edited by an external caller.
pub fn read_change_context(
    session: &mut WriteSession,
    source: &FileSnapshot,
    profile: BootstrapProfile,
) -> Result<ChangeContext> {
    use crate::restructure::names::DbNames;
    use ibcmd_restructure::service_cache::{DB_NAMES, DB_NAMES_EXTENSION_PREFIX};
    source.require_current(session)?;
    let books = source
        .configuration
        .params
        .iter()
        .filter(|row| {
            row.part == 0
                && (row.name.eq_ignore_ascii_case(DB_NAMES)
                    || row
                        .name
                        .to_ascii_lowercase()
                        .starts_with(&DB_NAMES_EXTENSION_PREFIX.to_ascii_lowercase()))
        })
        .map(|row| row.name.clone())
        .collect::<Vec<_>>();
    ensure!(
        books.iter().any(|name| name.eq_ignore_ascii_case(DB_NAMES)),
        "existing File context has no main DBNames"
    );
    let mut registration_work = false;
    let mut has_jobs = false;
    for name in books {
        let bytes =
            logical(&source.configuration.params, &name).context("context DBNames vanished")?;
        let names = DbNames::parse_row(&bytes)?;
        registration_work |= names.numbers_of("Node").next().is_some();
        has_jobs |= names
            .numbers_of(ibcmd_restructure::scheduled_jobs::JobLayout::TABLE_KIND)
            .next()
            .is_some();
    }
    let mut config_registration_absent = true;
    for logical_name in ["_ConfigChngR", "_ConfigChngR_ExtProps"] {
        let name = session
            .tables()
            .find(|table| table.name.eq_ignore_ascii_case(logical_name))
            .map(|table| table.name.clone());
        if let Some(name) = name {
            config_registration_absent = false;
            registration_work |= !session.rows(&name)?.is_empty();
        }
    }
    let facts = context::read(session, source)?;
    let node_relations = crate::portable::NodeRelationCensus::read(
        session.tables().map(|table| table.name.as_str()),
    )?;
    let jobs =
        if has_jobs || crate::portable::scheduled_jobs::may_add_definition(&source.configuration) {
            scheduled_jobs::read(session, &source.configuration, profile)?
        } else {
            None
        };
    let option_stores = crate::portable::FunctionalOptionStoreCensus::read(
        &source.configuration,
        profile,
        |table| {
            let schema =
                ibcmd_restructure::schema::DbSchema::parse(&source.configuration.published_schema)?;
            let expected = tables::definition(&schema, table)?;
            let names = session
                .tables()
                .filter(|actual| actual.name.eq_ignore_ascii_case(&expected.name))
                .map(|table| table.name.clone())
                .collect::<Vec<_>>();
            let [name] = names.as_slice() else {
                anyhow::bail!("File FunctionalOption store relation is missing or ambiguous")
            };
            let actual = session
                .table(name)
                .context("File FunctionalOption store relation vanished")?;
            ensure!(
                actual.fields == expected.fields && actual.indexes == expected.indexes,
                "File FunctionalOption store has a wrong physical definition"
            );
            Ok(())
        },
    )?;
    let empty_registration = if config_registration_absent {
        None
    } else {
        registrations::read(session, &source.configuration, profile)?
    };
    ChangeContext::verified(
        &source.configuration,
        source.source_identity().to_owned(),
        profile,
        registration_work,
    )?
    .with_configuration_registration_absent(config_registration_absent)
    .with_distributed_registration(empty_registration)
    .with_node_relations(node_relations)
    .with_scheduled_jobs(jobs)
    .with_functional_option_stores(option_stores)
    .with_structural_facts(&source.configuration, facts)
}

fn logical(rows: &[StoredRow], name: &str) -> Option<Vec<u8>> {
    let mut parts: Vec<_> = rows
        .iter()
        .filter(|row| row.name.eq_ignore_ascii_case(name))
        .collect();
    if parts.is_empty() {
        return None;
    }
    parts.sort_by_key(|row| row.part);
    Some(
        parts
            .into_iter()
            .flat_map(|row| row.bytes.iter().copied())
            .collect(),
    )
}

/// Match the repository's unnamed-export default: compatibility chooses the
/// 8.3.27 or 8.5 source family unless a CLI/settings profile already names it.
fn infer_profile(snapshot: &ConfigurationSnapshot) -> Result<BootstrapProfile> {
    use crate::restructure::plan::{configuration_uuid, row_bytes};
    use ibcmd_metadata_model::metadata_model::{
        brace::parse_row, root::export::configuration_service_facts,
    };
    let root = logical(&snapshot.staged, "root")
        .or_else(|| logical(&snapshot.active, "root"))
        .context("configuration has no root")?;
    let uuid = configuration_uuid(&root)?;
    let descriptor = logical(&snapshot.staged, &uuid)
        .or_else(|| logical(&snapshot.active, &uuid))
        .context("configuration has no root descriptor")?;
    let facts = configuration_service_facts(&parse_row(&row_bytes(&descriptor))?)?;
    Ok(if facts.compatibility >= 80500 {
        BootstrapProfile::Platform85
    } else {
        BootstrapProfile::Platform83
    })
}

/// The backend consumes a shared semantic plan; it does not manufacture schema
/// or service changes by copying staging rows or interpreting SQL strings.
pub fn apply_plan(
    session: WriteSession,
    source: &FileSnapshot,
    plan: &PublicationPlan,
) -> Result<FileApplyReport> {
    apply_plan_guarded(session, source, plan, |_| Ok(()))
}

fn apply_plan_guarded(
    mut session: WriteSession,
    source: &FileSnapshot,
    plan: &PublicationPlan,
    mut check: impl FnMut(&std::fs::Metadata) -> ibcmd_filedb::Result<()>,
) -> Result<FileApplyReport> {
    source.require_current(&session)?;
    plan.require_source(&source.configuration)?;
    plan.require_context_binding(source.source_identity())?;
    if source.configuration.validate()?.is_first_application() {
        initial::require_environment(&mut session, &source.configuration)?;
    }
    let output = plan.output();
    output.validate()?;
    let application = structural::prepare(&mut session, source, plan)?;
    let job_records = scheduled_jobs::prepare(&mut session, &source.configuration, plan)?;
    let registration_records = registrations::prepare(&mut session, &source.configuration, plan)?;
    let enum_records = enum_order::prepare(&mut session, &source.configuration, plan)?;
    ensure!(
        output.staged.is_empty(),
        "File publication plan leaves a pending stage"
    );
    let config = physical(&output.active)?;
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
        let definition = tables::definition(
            &ibcmd_restructure::schema::DbSchema::parse(&output.published_schema)?,
            group.definition(),
        )?;
        // The native File catalog stores physical names in uppercase; the
        // portable DBSchema definition preserves the mixed-case SQL name.
        let actual_name = group.table().to_ascii_uppercase();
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
    let mut mutations = vec![
        Mutation::Config {
            table: "CONFIG",
            rows: &config,
        },
        Mutation::Config {
            table: "CONFIGSAVE",
            rows: &stage,
        },
        Mutation::Config {
            table: "PARAMS",
            rows: &params,
        },
        Mutation::Config {
            table: "FILES",
            rows: &files,
        },
        Mutation::Rows {
            table: "SCHEMASTORAGE",
            rows: &schemas,
        },
        Mutation::Rows {
            table: "DBSCHEMA",
            rows: &published,
        },
    ];
    for (definition, rows) in definitions.iter().zip(&initial_records) {
        ensure!(
            session.table(&definition.name).is_none(),
            "File plan would replace an existing application table {}",
            definition.name
        );
        mutations.push(Mutation::Define { definition, rows });
    }
    if let Some(application) = &application {
        mutations.extend(application.mutations());
    }
    for (table, rows) in &existing_records {
        mutations.push(Mutation::Rows { table, rows });
    }
    mutations.extend(job_records.mutations());
    mutations.extend(registration_records.mutations());
    for (table, rows) in &enum_records {
        mutations.push(Mutation::Rows { table, rows });
    }
    let mut result = report(output);
    result.generation = Some(plan.generation().to_string());
    result.created_tables = definitions.len() + job_records.created.len();
    if let Some(structural) = plan.structural_plan() {
        result.created_tables += structural.tables().filter(|table| table.create).count();
        result.restructured_tables = structural.tables().filter(|table| !table.create).count();
    }
    result.warnings = plan.warnings().to_vec();
    result.preserved_platform_state = plan
        .preserved_platform_state()
        .iter()
        .map(|value| (*value).to_owned())
        .collect();
    let reports =
        session.mutate_at_snapshot_guarded(source.source_identity(), &mutations, |metadata| {
            crate::cancel::check()
                .map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))?;
            check(metadata)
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
