//! SQL Server adapter for the shared retained runtime row transition. SQL
//! expressions derive solely from schema-owned names and typed row values.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    io::Write as _,
    path::Path,
};

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    initial::{InitialDateTime, InitialTableRows, InitialValue},
    scheduled_jobs::JobLayout,
    schema::{PhysicalTable, SqlType, create_first_publication_table_sql, create_index_sql},
};
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;
use serde::Serialize;

use crate::{
    portable::{check_change, scheduled_jobs as jobs},
    snapshot::ConfigurationSnapshot,
    sql::SqlClient,
};

use super::{
    first,
    model::{hex_upper, quote_ident, quote_string},
};

fn predicate() -> String {
    format!(
        "LOWER(s.name COLLATE Latin1_General_100_BIN2)=N'dbo' AND LOWER(t.name COLLATE Latin1_General_100_BIN2) LIKE N'[_]{}[0-9]%'",
        JobLayout::TABLE_KIND.to_ascii_lowercase()
    )
}

fn rows(
    client: &dyn SqlClient,
    db: &str,
    actual: &str,
    table: &jobs::Table,
    offset: i64,
) -> Result<Vec<Vec<InitialValue>>> {
    let relation = quote_ident(actual)?;
    let columns = table
        .definition
        .columns
        .iter()
        .map(|column| {
            let name = quote_ident(&column.name)?;
            Ok(match column.sql_type {
                SqlType::Binary(16) | SqlType::VarBinaryMax | SqlType::Boolean => name,
                SqlType::NVarChar(_) => format!("CONVERT(varbinary(max),{name})"),
                SqlType::Numeric(_, 0) => format!("CONVERT(varchar(32),{name})"),
                SqlType::DateTime2 => format!("CONVERT(varchar(33),{name},126)"),
                _ => anyhow::bail!("unmeasured SQL Server ScheduledJob column"),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let empty = InitialDateTime::new([1, 1, 1, 0, 0, 0])?.with_year_offset(offset)?;
    let mut result = Vec::new();
    client.read_rows(
        &format!("SELECT {} FROM {db}.dbo.{relation}", columns.join(",")),
        &[],
        &mut |row| {
            crate::cancel::check()?;
            use InitialValue as V;
            let cells = table
                .definition
                .columns
                .iter()
                .enumerate()
                .map(|(index, column)| {
                    Ok(match column.sql_type {
                        SqlType::Binary(16) => V::Binary16(row.binary(index)?.try_into()?),
                        SqlType::VarBinaryMax => V::Blob(row.binary(index)?.to_vec()),
                        SqlType::Boolean => match row.binary(index)? {
                            [0] => V::Boolean(false),
                            [1] => V::Boolean(true),
                            _ => anyhow::bail!("unrecognized SQL Server ScheduledJob boolean"),
                        },
                        SqlType::NVarChar(_) => {
                            let bytes = row.binary(index)?;
                            ensure!(
                                bytes.len() % 2 == 0,
                                "malformed SQL Server ScheduledJob UTF16 cell"
                            );
                            V::Text(String::from_utf16(
                                &bytes
                                    .chunks_exact(2)
                                    .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                                    .collect::<Vec<_>>(),
                            )?)
                        }
                        SqlType::Numeric(_, 0) => V::UnsignedDecimal(row.text(index)?.parse()?),
                        SqlType::DateTime2 => {
                            let date = InitialDateTime::from_sql_clock(row.text(index)?)?;
                            if date == empty {
                                V::EmptyDateTime
                            } else {
                                V::DateTime(date)
                            }
                        }
                        _ => anyhow::bail!("unmeasured SQL Server ScheduledJob column"),
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            result.push(cells);
            Ok(())
        },
    )?;
    Ok(result)
}

#[derive(Clone, Debug, Serialize)]
struct Journal {
    definition: PhysicalTable,
    before: Vec<Vec<InitialValue>>,
    after: Vec<Vec<InitialValue>>,
    created: bool,
    dropped: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct BoundRuntime {
    source: [u8; 32],
    /// Preimage and lock checks must precede *all* publication mutations.
    pub(super) guard: String,
    /// DML and full postimage checks run before commit, not during preview.
    pub(super) publish: String,
    changed: bool,
    journal: Vec<Journal>,
    reasons: Option<super::check_gate::RegistryReasonProof>,
    removed_config_rows: BTreeSet<String>,
}

impl BoundRuntime {
    pub(super) fn require_removed_rows(&self, names: &[String]) -> Result<()> {
        let actual = names
            .iter()
            .map(|name| name.to_ascii_lowercase())
            .collect::<BTreeSet<_>>();
        ensure!(
            actual.len() == names.len() && actual == self.removed_config_rows,
            "ScheduledJob Config removal inventory differs from the bound lifecycle"
        );
        Ok(())
    }
    pub(super) fn gate_reasons(&self) -> Option<&super::check_gate::RegistryReasonProof> {
        self.reasons.as_ref()
    }
    pub(super) fn changed(&self) -> bool {
        self.changed
    }
    pub(super) fn require_source(&self, source: &ConfigurationSnapshot) -> Result<()> {
        ensure!(
            source.fingerprint()? == self.source,
            "SQL Server ScheduledJob runtime proof is stale"
        );
        if let Some(reasons) = &self.reasons {
            reasons.require_source(source)?;
        }
        Ok(())
    }
    pub(super) fn write_journal(&self, dir: &Path) -> Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join("scheduled-job-runtime.json"))?;
        serde_json::to_writer(&mut file, &self.journal)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        Ok(())
    }
}

fn census_guard(names: &BTreeMap<String, String>) -> Result<String> {
    let predicate = predicate();
    let catalog = "sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id";
    let mut exact = format!(
        "IF (SELECT COUNT_BIG(*) FROM {catalog} WHERE {predicate}) <> {} THROW 57316, 'ScheduledJob table census drifted', 1;\n",
        names.len()
    );
    for name in names.values() {
        writeln!(
            exact,
            "IF NOT EXISTS(SELECT 1 FROM {catalog} WHERE {predicate} AND t.name COLLATE Latin1_General_100_BIN2=N'{}') THROW 57316, 'ScheduledJob table identity drifted', 1;",
            quote_string(name)
        )?;
    }
    Ok(exact)
}

fn scope_guard(names: &BTreeMap<String, String>, offset: Option<i64>) -> Result<String> {
    let exact = census_guard(names)?;
    let mut guard = exact.clone();
    guard.push_str("DECLARE @ibcmd817_job_scope_touch int;\nSELECT TOP(1) @ibcmd817_job_scope_touch=Offset FROM dbo._YearOffset WITH(TABLOCKX,HOLDLOCK);\n");
    writeln!(
        guard,
        "IF (SELECT COUNT_BIG(*) FROM dbo._YearOffset)<>{}{} THROW 57316, '_YearOffset drifted before ScheduledJob publication',1;",
        usize::from(offset.is_some()),
        offset
            .map(|n| format!(" OR NOT EXISTS(SELECT 1 FROM dbo._YearOffset WHERE Offset={n})"))
            .unwrap_or_default()
    )?;
    for name in names.values() {
        let identifier = quote_ident(name)?;
        let literal = quote_string(name);
        writeln!(
            guard,
            "SELECT TOP(1) @ibcmd817_job_scope_touch=NULL FROM dbo.{identifier} WITH(TABLOCKX,HOLDLOCK);\nIF EXISTS(SELECT 1 FROM sys.triggers WHERE parent_id=OBJECT_ID(N'dbo.{literal}',N'U')) OR EXISTS(SELECT 1 FROM sys.foreign_keys WHERE parent_object_id=OBJECT_ID(N'dbo.{literal}',N'U') OR referenced_object_id=OBJECT_ID(N'dbo.{literal}',N'U')) OR EXISTS(SELECT 1 FROM sys.check_constraints WHERE parent_object_id=OBJECT_ID(N'dbo.{literal}',N'U')) OR EXISTS(SELECT 1 FROM sys.columns WHERE object_id=OBJECT_ID(N'dbo.{literal}',N'U') AND (is_identity=1 OR is_computed=1 OR default_object_id<>0)) OR EXISTS(SELECT 1 FROM sys.indexes WHERE object_id=OBJECT_ID(N'dbo.{literal}',N'U') AND (type NOT IN(0,1,2) OR is_disabled=1 OR has_filter=1 OR is_hypothetical=1)) OR EXISTS(SELECT 1 FROM sys.security_predicates WHERE target_object_id=OBJECT_ID(N'dbo.{literal}',N'U')) OR EXISTS(SELECT 1 FROM sys.tables WHERE object_id=OBJECT_ID(N'dbo.{literal}',N'U') AND (temporal_type<>0 OR is_memory_optimized=1 OR is_filetable=1)) THROW 57316, 'unrecognized ScheduledJob relation behavior',1;"
        )?;
    }
    guard.push_str(&exact);
    Ok(guard)
}

fn exact_rows(
    sql: &mut String,
    definition: &PhysicalTable,
    rows: &[Vec<InitialValue>],
    offset: i64,
) -> Result<()> {
    let group = if rows.is_empty() {
        None
    } else {
        Some(InitialTableRows::new(definition, rows.to_vec())?)
    };
    first::assert_initial_records(sql, definition, group.as_ref(), false, None, offset)
}

pub(super) fn plan(
    client: &dyn SqlClient,
    database: &str,
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
) -> Result<Option<BoundRuntime>> {
    let verdict = check_change(source, profile)?;
    let Some(proof) = jobs::prove(source, profile, &verdict)? else {
        return Ok(None);
    };
    let tables = jobs::tables(source, &proof)?;
    let db = quote_ident(database)?;
    let mut names = BTreeMap::new();
    client.read_rows(&format!("SELECT t.name FROM {db}.sys.tables t JOIN {db}.sys.schemas s ON s.schema_id=t.schema_id WHERE {}",predicate()),&[],&mut |row| {
        let actual = row.text(0)?;
        ensure!(jobs::is_job_relation(actual) && names.insert(actual.to_ascii_lowercase(),actual.to_owned()).is_none(),"ambiguous SQL Server ScheduledJob table census");
        Ok(())
    })?;
    let offsets = client.query_rows(&format!("SELECT Offset FROM {db}.dbo._YearOffset"), &[])?;
    ensure!(
        offsets.len() <= 1,
        "ambiguous SQL Server ScheduledJob calendar offset"
    );
    let offset = offsets.first().map(|row| row.i64(0)).transpose()?;
    let year_offset = offset.unwrap_or(0);
    let census = jobs::Census::read(
        source,
        tables,
        names.values().map(String::as_str),
        |table| {
            let name = names
                .get(&table.definition.name.to_ascii_lowercase())
                .context("SQL Server ScheduledJob table absent")?;
            rows(client, &db, name, table, year_offset)
        },
    )?;
    let generation = source
        .validate()?
        .staged
        .context("ScheduledJob stage absent")?
        .generation;
    let transitions = census.plan(source, &proof, generation)?;
    Ok(Some(bind(
        source,
        proof.source_fingerprint(),
        transitions,
        &names,
        offset,
        verdict.reasons,
    )?))
}

pub(super) fn bind(
    source: &ConfigurationSnapshot,
    proof_source: [u8; 32],
    transitions: Vec<jobs::Transition>,
    names: &BTreeMap<String, String>,
    offset: Option<i64>,
    mut reasons: Vec<crate::apply_check::Reason>,
) -> Result<BoundRuntime> {
    let removed_config_rows = transitions
        .iter()
        .flat_map(|transition| transition.table.removed_config_rows())
        .collect::<BTreeSet<_>>();
    if transitions
        .iter()
        .any(|transition| transition.table.dropped() || transition.table.schedule_removed())
    {
        reasons.retain(|reason| !jobs::deletion_reason(reason));
    }
    ensure!(
        jobs::runtime_reasons(&reasons),
        "ScheduledJob checker names a field outside the closed descriptor"
    );
    let reasons = if reasons.is_empty() {
        ensure!(
            source.fingerprint()? == proof_source,
            "ScheduledJob registry proof is stale"
        );
        None
    } else {
        Some(super::check_gate::RegistryReasonProof::verified(
            source,
            proof_source,
            reasons,
            |reason| jobs::runtime_reason(reason) || jobs::membership_reason(reason),
        )?)
    };
    let year_offset = offset.unwrap_or(0);
    let mut guard = scope_guard(names, offset)?;
    let mut publish = String::new();
    let mut journal = Vec::new();
    let changed = transitions.iter().any(jobs::Transition::changed);
    let definitions = jobs::definition_changes(source, &transitions)?;
    let mut after_names = names.clone();
    if definitions.is_some() {
        guard.push_str("IF EXISTS(SELECT 1 FROM sys.triggers WHERE parent_class=0 AND is_disabled=0) THROW 57316,'ScheduledJob DDL has an unrepresented database trigger',1;\n");
    }
    // First bind the complete before census, including any ordinary rows.
    for transition in transitions {
        let mut definition = transition.table.definition.clone();
        let created = transition.table.created();
        let dropped = transition.table.dropped();
        if created {
            ensure!(
                !after_names.contains_key(&definition.name.to_ascii_lowercase()),
                "new ScheduledJob relation already in census"
            );
            writeln!(
                publish,
                "IF OBJECT_ID(N'dbo.{}') IS NOT NULL THROW 57316, 'new ScheduledJob relation already exists',1;",
                quote_string(&definition.name)
            )?;
            publish.push_str(&create_first_publication_table_sql(&definition, ""));
            publish.push('\n');
            for index in &definition.indexes {
                publish.push_str(&create_index_sql(&definition.name, index, ""));
                publish.push('\n');
            }
            after_names.insert(
                definition.name.to_ascii_lowercase(),
                definition.name.clone(),
            );
        } else {
            definition.name = names
                .get(&definition.name.to_ascii_lowercase())
                .context("missing bound ScheduledJob physical table")?
                .clone();
            exact_rows(&mut guard, &definition, &transition.before, year_offset)?;
        }
        if dropped {
            writeln!(
                guard,
                "IF EXISTS(SELECT 1 FROM sys.sql_expression_dependencies WHERE referenced_id=OBJECT_ID(N'dbo.{}',N'U')) THROW 57316,'ScheduledJob removal has an unrepresented dependent SQL object',1;",
                quote_string(&definition.name)
            )?;
            writeln!(
                publish,
                "DROP TABLE dbo.{};",
                quote_ident(&definition.name)?
            )?;
            after_names.remove(&definition.name.to_ascii_lowercase());
        }
        if let Some(id) = transition.removed {
            let column = &definition.columns[transition.table.column(JobLayout::ID)?].name;
            writeln!(
                publish,
                "DELETE FROM dbo.{} WHERE {}=0x{}; IF @@ROWCOUNT<>1 THROW 57316, 'ScheduledJob predefined removal changed cardinality',1;",
                quote_ident(&definition.name)?,
                quote_ident(column)?,
                hex_upper(&id)
            )?;
        }
        if let Some(seed) = transition.seed {
            let group = InitialTableRows::new(&definition, seed.rows().to_vec())?;
            first::insert_initial_records(&mut publish, &group, year_offset)?;
        }
        journal.push(Journal {
            definition,
            before: transition.before,
            after: transition.after,
            created,
            dropped,
        });
    }
    // Verify all relations after all DML, not only the inserted/removed row.
    for entry in &journal {
        if entry.dropped {
            writeln!(
                publish,
                "IF OBJECT_ID(N'dbo.{}') IS NOT NULL THROW 57316, 'removed ScheduledJob relation remains',1;",
                quote_string(&entry.definition.name)
            )?;
        } else {
            exact_rows(&mut publish, &entry.definition, &entry.after, year_offset)?;
        }
    }
    if let Some(definitions) = definitions {
        let schema = hex_upper(&definitions.schema);
        writeln!(
            publish,
            "UPDATE dbo.DBSchema SET SerializedData=0x{schema}; IF @@ROWCOUNT<>1 THROW 57316,'ScheduledJob DBSchema cardinality changed',1;\nUPDATE dbo.SchemaStorage SET CurrentSchema=0x{schema} WHERE SchemaID=0; IF @@ROWCOUNT<>1 THROW 57316,'ScheduledJob SchemaStorage cardinality changed',1;\nIF NOT EXISTS(SELECT 1 FROM dbo.DBSchema WHERE SerializedData=0x{schema}) OR NOT EXISTS(SELECT 1 FROM dbo.SchemaStorage WHERE SchemaID=0 AND CurrentSchema=0x{schema}) THROW 57316,'ScheduledJob schema postimage differs',1;"
        )?;
        if let Some((names, version)) = definitions.names {
            use super::sqlgen::{LogicalServiceRewrite, LogicalServiceTable, ScriptInputs};
            use ibcmd_restructure::service_cache::{DB_NAMES, DB_NAMES_VERSION};
            let rewrites = [(DB_NAMES, names), (DB_NAMES_VERSION, version)]
                .into_iter()
                .map(|(name, bytes)| {
                    LogicalServiceRewrite::new(
                        LogicalServiceTable::Params,
                        source
                            .params
                            .iter()
                            .filter(|row| row.name.eq_ignore_ascii_case(name))
                            .cloned()
                            .collect(),
                        bytes,
                        false,
                    )
                })
                .collect::<Result<Vec<_>>>()?;
            super::sqlgen::render_help_service_rewrites(
                &mut publish,
                &ScriptInputs {
                    help_service_rewrites: rewrites,
                    ..Default::default()
                },
            )?;
        }
    }
    publish.push_str(&census_guard(&after_names)?);
    Ok(BoundRuntime {
        source: source.fingerprint()?,
        guard,
        publish,
        changed,
        journal,
        reasons,
        removed_config_rows,
    })
}
