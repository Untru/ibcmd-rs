//! Standard XML import keeps one transport policy and a target-bound preparation.

use anyhow::{Context, Result, bail, ensure};
use ibcmd_sql::mssql_import::{self, ImportSnapshot, PreparedPart};

use super::{BulkStageRow, CONFIG_ROW_PART_BYTES, ImportTargetState, bulk_stage_parts};
use crate::cli::MssqlStageSourceObjectsArgs;
use crate::sql::{SqlBackend, SqlExec};

pub(crate) struct PreparedImport {
    pub(super) sql: SqlExec,
    pub(super) snapshot: ImportSnapshot,
}

impl PreparedImport {
    pub(crate) fn target(&self) -> ImportTargetState {
        ImportTargetState {
            config_rows: self.snapshot.config_rows(),
            holds_configuration: self.snapshot.holds_configuration(),
        }
    }
}

fn import_client(sql: &SqlExec) -> Result<&dyn crate::sql::SqlClient> {
    match sql.backend() {
        SqlBackend::Client(client) => Ok(client),
        SqlBackend::Tools(_) => bail!(
            "direct XML import requires the built-in encrypted TDS client; the external sqlcmd/bcp backend is unsupported"
        ),
    }
}

fn text_reply(sql: &SqlExec, query: &str, prefix: &str) -> Result<String> {
    let client = import_client(sql)?;
    super::ensure_online("read import preparation")?;
    let mut rows = client.query_rows(query, &[])?;
    ensure!(
        rows.len() == 1 && !rows[0].values.is_empty(),
        "import preparation returned an unexpected result shape"
    );
    let reply = rows
        .remove(0)
        .values
        .iter()
        .map(crate::sql::SqlValue::to_text)
        .collect::<Vec<_>>()
        .join("|");
    ensure!(
        reply.starts_with(prefix),
        "import preparation returned an unknown record"
    );
    Ok(reply)
}

pub(super) fn prepare(
    args: &MssqlStageSourceObjectsArgs,
    trust_server_certificate: bool,
    configuration_uuid: Option<&str>,
) -> Result<PreparedImport> {
    let password = super::resolve_sqlcmd_password(
        args.sql_user.as_deref(),
        args.sql_pwd.as_deref(),
        &args.sql_pwd_env,
    );
    let sql = super::stage_sql_with_certificate_policy(
        args.sqlcmd.as_deref(),
        args.bcp_executable.as_deref(),
        &args.server,
        args.sql_user.as_deref(),
        password.as_deref(),
        &args.sql_pwd_env,
        trust_server_certificate,
    )?;
    prepare_with_sql(sql, &args.database, configuration_uuid)
}

/// A live diagnostic/CF stage which discovers a metadata deletion needs the
/// same held Config preimage as the public XML import. Preserve its already
/// selected transport (the public XML entry still requires built-in TDS).
pub(super) fn capture_snapshot(sql: &SqlExec, database: &str) -> Result<ImportSnapshot> {
    let query = mssql_import::snapshot_query(database, None);
    let reply = match sql.backend() {
        SqlBackend::Client(_) => text_reply(sql, &query, "IBCMD_IMPORT|")?,
        SqlBackend::Tools(tools) => {
            super::ensure_online("read import preparation")?;
            let output = super::sqlcmd_capture(sql, tools, &query)?;
            // All protocol fields are whitespace-free. Do not depend on
            // sqlcmd column padding, localized banners or header widths.
            let mut rows = output.lines().filter_map(|line| {
                let fields = line.split_whitespace().collect::<Vec<_>>();
                (fields.first() == Some(&"IBCMD_IMPORT")).then(|| fields.join("|"))
            });
            let row = rows.next().context("missing import preparation reply")?;
            ensure!(rows.next().is_none(), "ambiguous import preparation reply");
            row
        }
    };
    ImportSnapshot::parse(&reply)
}

fn prepare_with_sql(
    sql: SqlExec,
    database: &str,
    configuration_uuid: Option<&str>,
) -> Result<PreparedImport> {
    import_client(&sql)?;
    let reply = super::timed_stage_step("check SQL Server import capabilities", || {
        text_reply(&sql, &mssql_import::engine_query(database), "IBCMD_ENGINE|")
    })
        .context("direct import engine preflight failed (SQL Server 2019+ required; TLS/certificate policy was not relaxed)")?;
    mssql_import::require_engine(&reply)?;
    let query = configuration_uuid.map_or_else(
        || mssql_import::snapshot_query(database, None),
        |uuid| super::import_target_query(database, uuid),
    );
    let reply = super::timed_stage_step("capture the import preparation target", || {
        text_reply(&sql, &query, "IBCMD_IMPORT|")
    })
    .context("failed to capture the import preparation target")?;
    let snapshot = ImportSnapshot::parse(&reply)?;
    Ok(PreparedImport { sql, snapshot })
}

pub(super) fn protect(
    snapshot: Option<&ImportSnapshot>,
    database: &str,
    table: &str,
    rows: &[BulkStageRow<'_>],
    body: String,
) -> Result<String> {
    let Some(snapshot) = snapshot else {
        return Ok(body);
    };
    let mut parts = Vec::new();
    for row in rows {
        for (part_no, bytes) in bulk_stage_parts(row.blob, CONFIG_ROW_PART_BYTES) {
            parts.push(PreparedPart {
                file_name: row.file_name,
                requires_config_row: row.requires_config_row,
                data_size: row.blob.len(),
                part_no,
                bytes,
            });
        }
    }
    let protected = snapshot.protect(database, table, &parts, &body)?;
    Ok(crate::mssql_live_continue::guard_pending_live(
        database, &protected,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sql::{
        Dbms, ScriptVariables, SqlClient, SqlLogin, SqlParam, SqlRow, SqlTarget, SqlTools, SqlValue,
    };
    use anyhow::bail;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    struct Probe {
        version: &'static str,
        reads: Arc<AtomicUsize>,
        writes: Arc<AtomicUsize>,
    }

    impl SqlClient for Probe {
        fn dbms(&self) -> Dbms {
            Dbms::SqlServer
        }
        fn max_connections(&self) -> usize {
            1
        }
        fn run_script(&self, _: &str, _: ScriptVariables) -> Result<()> {
            self.writes.fetch_add(1, Ordering::SeqCst);
            bail!("unexpected write")
        }
        fn execute(&self, _: &str, _: &[SqlParam<'_>]) -> Result<u64> {
            self.writes.fetch_add(1, Ordering::SeqCst);
            bail!("unexpected write")
        }
        fn write_rows(&self, _: &str, _: &[&str], _: &[Vec<SqlParam<'_>>]) -> Result<u64> {
            self.writes.fetch_add(1, Ordering::SeqCst);
            bail!("unexpected write")
        }
        fn query_json(&self, _: &str) -> Result<Option<String>> {
            bail!("server JSON is forbidden")
        }
        fn read_rows(
            &self,
            query: &str,
            _: &[SqlParam<'_>],
            each: &mut dyn FnMut(SqlRow) -> Result<()>,
        ) -> Result<()> {
            assert!(!query.contains("FOR JSON"));
            let index = self.reads.fetch_add(1, Ordering::SeqCst);
            let reply = if index == 0 {
                format!("IBCMD_ENGINE|{}|150", self.version)
            } else {
                let hash = "A".repeat(64);
                format!(
                    "IBCMD_IMPORT|11111111-1111-4111-8111-111111111111|1|{hash}|0|{hash}|0|{hash}|1"
                )
            };
            each(SqlRow {
                result_set: 0,
                values: reply
                    .split('|')
                    .map(|value| SqlValue::Text(value.to_owned()))
                    .collect(),
            })
        }
    }

    #[test]
    fn builtin_initial_reads_preserve_certificate_policy_without_json_or_writes() {
        for trust in [false, true] {
            for version in ["15.0.2210.4", "17.0.1135.8"] {
                let reads = Arc::new(AtomicUsize::new(0));
                let writes = Arc::new(AtomicUsize::new(0));
                let sql = SqlExec::with_client(
                    SqlTarget {
                        server: "must-not-connect".into(),
                        database: None,
                        login: SqlLogin::Integrated,
                        trust_server_certificate: trust,
                    },
                    Box::new(Probe {
                        version,
                        reads: reads.clone(),
                        writes: writes.clone(),
                    }),
                );
                let prepared =
                    prepare_with_sql(sql, "db", Some("11111111-1111-4111-8111-111111111111"))
                        .unwrap();
                assert_eq!(prepared.sql.trust_server_certificate(), trust);
                assert!(prepared.target().holds_configuration);
                assert_eq!(prepared.target().config_rows, 1);
                assert_eq!(reads.load(Ordering::SeqCst), 2);
                assert_eq!(writes.load(Ordering::SeqCst), 0);
            }
        }
    }

    #[test]
    fn builtin_old_or_unknown_engine_refuses_before_snapshot_or_writes() {
        for version in ["11.0.7001.0", "14.0.1000.1", "15.x", ""] {
            let reads = Arc::new(AtomicUsize::new(0));
            let writes = Arc::new(AtomicUsize::new(0));
            let sql = SqlExec::with_client(
                SqlTarget {
                    server: "must-not-connect".into(),
                    database: None,
                    login: SqlLogin::Integrated,
                    trust_server_certificate: false,
                },
                Box::new(Probe {
                    version,
                    reads: reads.clone(),
                    writes: writes.clone(),
                }),
            );
            let error = prepare_with_sql(sql, "db", None).err().unwrap();
            assert!(error.to_string().contains("SQL Server 2019"), "{error:#}");
            assert_eq!(reads.load(Ordering::SeqCst), 1);
            assert_eq!(writes.load(Ordering::SeqCst), 0);
        }
    }

    fn tools_transport_refusal(trust_server_certificate: bool) {
        // An unsupported backend must refuse without trying to start even a
        // nonexistent executable. No external SQL process or network is used.
        let executable = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("ibcmd-rs-test-missing-sqlcmd-572.exe");
        assert!(!executable.exists());
        let sql = SqlExec::with_tools(
            SqlTarget {
                server: "must-not-connect".into(),
                database: None,
                login: SqlLogin::Integrated,
                trust_server_certificate,
            },
            SqlTools::new(&executable, Some(&executable)),
        );
        let error = prepare_with_sql(sql, "db", None).err().unwrap();
        assert!(
            error
                .to_string()
                .contains("requires the built-in encrypted TDS client"),
            "Tools must refuse before invoking an executable: {error:#}"
        );
    }

    #[test]
    fn tools_transport_refuses_with_certificate_validation() {
        tools_transport_refusal(false);
    }

    #[test]
    fn certificate_trust_does_not_admit_the_tools_transport() {
        tools_transport_refusal(true);
    }
}
