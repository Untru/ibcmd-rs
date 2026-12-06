//! Configuration publication in a closed File base, without platform executables.

mod initial;
mod tables;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::{Cell, ConfigRow, Mutation, Row, Timestamp, WriteSession, open_for_write};
use serde::Serialize;

use crate::portable::{PublicationPlan, plan_first};
use crate::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
use crate::snapshot::{
    ActiveConfiguration, ConfigurationSnapshot, StoredRow, StoredTimestamp,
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
    pub backup: Option<PathBuf>,
    pub preserved_platform_state: Vec<String>,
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
        backup: None,
        preserved_platform_state: Vec::new(),
    }
}

/// Plan from the same physical descriptor that will publish the result.
pub fn apply(path: &Path, profile: Option<BootstrapProfile>) -> Result<FileApplyReport> {
    let mut session = open_for_write(path)?;
    let source = file::read(&mut session)?;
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
    ensure!(
        state.is_first_application(),
        "File first publication requires an empty active configuration; an existing-configuration change is not admitted"
    );
    let profile = profile
        .map(Ok)
        .unwrap_or_else(|| infer_profile(&source.configuration))?;
    let options = BootstrapOptions {
        profile,
        ..BootstrapOptions::default()
    };
    let now = StoredTimestamp::File(Timestamp::now_local()?.0);
    let plan = plan_first(&source.configuration, &options, &now)?;
    apply_plan(session, &source, &plan)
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
    mut session: WriteSession,
    source: &FileSnapshot,
    plan: &PublicationPlan,
) -> Result<FileApplyReport> {
    source.require_current(&session)?;
    plan.require_source(&source.configuration)?;
    ensure!(
        source.configuration.validate()?.is_first_application(),
        "File executor only admits a first configuration publication"
    );
    initial::require_environment(&mut session, &source.configuration)?;
    let output = plan.output();
    let state = output.validate()?;
    ensure!(
        output.staged.is_empty(),
        "File publication plan leaves a pending stage"
    );
    let generation_matches = matches!(state.active, ActiveConfiguration::Applied(ref versions) if versions.generation == plan.generation());
    ensure!(
        generation_matches,
        "File publication output has a different active generation"
    );
    let config = physical(&output.active)?;
    let stage = physical(&output.staged)?;
    let params = physical(&output.params)?;
    let files = physical(&output.files)?;
    let schemas = schema_storage(&session, output)?;
    let published = published_schema(&session, output)?;
    let definitions = tables::definitions(&output.published_schema, plan.created_tables())?;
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
    for definition in &definitions {
        ensure!(
            !session
                .tables()
                .any(|table| table.name.eq_ignore_ascii_case(&definition.name)),
            "File plan would replace an existing application table {}",
            definition.name
        );
        mutations.push(Mutation::Define {
            definition,
            rows: &[],
        });
    }
    let mut result = report(output);
    result.generation = Some(plan.generation().to_string());
    result.created_tables = definitions.len();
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
