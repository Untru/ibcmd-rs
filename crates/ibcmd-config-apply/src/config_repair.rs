//! Backend admission for native-free repair. File owns the represented
//! first-creation rollback; SQL currently owns only certified settled no-ops.

use crate::{
    mssql_config_apply::model::{quote_ident, quote_string},
    snapshot::{
        self, ConfigurationSnapshot,
        repair::{Disposition, classify},
    },
    sql::{Dbms, ScriptVariables, SqlClient, postgres::PgClient},
};
use anyhow::{Result, ensure};
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize)]
pub struct Report {
    pub operation: &'static str,
    pub backend: &'static str,
    pub nothing_to_repair: bool,
    pub rolled_back_tables: usize,
    pub backup: Option<PathBuf>,
}

impl Report {
    pub(crate) fn noop(backend: &'static str) -> Self {
        Self {
            operation: "infobase config repair",
            backend,
            nothing_to_repair: true,
            rolled_back_tables: 0,
            backup: None,
        }
    }
}

pub fn file(path: &Path, profile: Option<BootstrapProfile>) -> Result<Report> {
    crate::file_apply::repair_first(path, profile)
}

pub(crate) fn require_settled_sql(source: &ConfigurationSnapshot) -> Result<()> {
    let settled = matches!(classify(source)?, Disposition::Settled);
    ensure!(
        settled,
        "interrupted SQL first-publication repair requires unimplemented catalog and prospective-service recovery proof"
    );
    Ok(())
}

pub fn postgres(client: &PgClient) -> Result<Report> {
    crate::postgres_apply::repair_settled(client)
}

// Refuse filtered, masked, substituted or unclassified core relations. The
// exact held snapshot guard binds their entire physical row sets, not merely
// an observed SchemaStorage status. No SQL repair writes are admitted here.
const CORE_ADMISSION: &str = r#"
IF ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW DEFINITION'),0)<>1
 THROW 57340,'repair requires visible storage definitions',1;
DECLARE @core TABLE(Id int PRIMARY KEY);
INSERT INTO @core SELECT t.object_id FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id
 WHERE s.name=N'dbo' AND t.name IN(N'Config',N'ConfigSave',N'Params',N'Files',N'DBSchema',N'SchemaStorage')
 AND t.is_ms_shipped=0 AND t.is_memory_optimized=0 AND t.is_external=0 AND t.is_remote_data_archive_enabled=0;
IF (SELECT COUNT_BIG(*) FROM @core)<>6
 THROW 57340,'repair requires ordinary core storage tables',1;
IF EXISTS(SELECT 1 FROM sys.security_predicates WHERE target_object_id IN(SELECT Id FROM @core))
 OR EXISTS(SELECT 1 FROM sys.masked_columns WHERE object_id IN(SELECT Id FROM @core) AND is_masked=1)
 THROW 57340,'repair requires complete unfiltered storage visibility',1;
IF EXISTS(SELECT 1 FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id
 WHERE s.name=N'dbo' AND UPPER(RIGHT(t.name,2))=N'NG')
 THROW 57340,'repair refuses unclassified pending SQL relation',1;
"#;

fn scoped(statement: &str) -> String {
    format!("EXEC sys.sp_executesql N'{}';\n", quote_string(statement))
}

fn settled_work(database: &str, source: &ConfigurationSnapshot) -> Result<String> {
    let db = quote_ident(database)?;
    let mut sql = format!(
        "USE {db};\nSET NOCOUNT ON; SET XACT_ABORT ON; SET LOCK_TIMEOUT 0;\nSET TRANSACTION ISOLATION LEVEL SERIALIZABLE;\nBEGIN TRANSACTION;\nDECLARE @repair_lock int;\nEXEC @repair_lock=sys.sp_getapplock @Resource=N'ibcmd-rs:config-apply',@LockMode='Exclusive',@LockOwner='Transaction',@LockTimeout=0;\nIF @repair_lock<0 THROW 57340,'configuration publication lock is busy',1;\n"
    );
    sql.push_str(&scoped(CORE_ADMISSION));
    sql.push_str(&scoped(&snapshot::mssql::guard_sql(source)?));
    sql.push_str(&scoped(CORE_ADMISSION));
    Ok(sql)
}

pub fn mssql(client: &dyn SqlClient, database: &str) -> Result<Report> {
    ensure!(
        client.dbms() == Dbms::SqlServer,
        "repair requires the built-in SQL Server client"
    );
    let source = snapshot::mssql::read(client, database)?;
    require_settled_sql(&source)?;
    let work = settled_work(database, &source)?;
    crate::cancel::check()?;
    client.run_script_with_precommit(&work, ScriptVariables::Refuse, &mut |session| {
        let rows = session.query_rows("SELECT COUNT_BIG(*) FROM dbo.SchemaStorage", &[])?;
        ensure!(
            rows.len() == 1
                && rows[0].values.len() == 1
                && rows[0].i64(0)? == i64::try_from(source.schema_storage.len())?,
            "repair schema receipt changed"
        );
        Ok(crate::cancel::check()?)
    })?;
    Ok(Report::noop("mssql-own-settled-repair"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sql::{SqlCommitReceipt, SqlParam, SqlRow, SqlSession, SqlValue};
    use ibcmd_restructure_engine::restructure::storage;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Case {
        Settled,
        BadPrecommit,
        MissingCommit,
        Interrupted,
    }
    struct Peer {
        case: Case,
        work_called: AtomicBool,
        pooled_read: AtomicBool,
    }
    struct Session(i64);
    fn emit(values: Vec<SqlValue>, each: &mut dyn FnMut(SqlRow) -> Result<()>) -> Result<()> {
        each(SqlRow {
            result_set: 0,
            values,
        })
    }
    impl SqlSession for Session {
        fn read_rows(
            &mut self,
            query: &str,
            _: &[SqlParam<'_>],
            each: &mut dyn FnMut(SqlRow) -> Result<()>,
        ) -> Result<()> {
            ensure!(
                query == "SELECT COUNT_BIG(*) FROM dbo.SchemaStorage",
                "unexpected repair precommit"
            );
            emit(vec![SqlValue::Int(self.0)], each)
        }
    }
    impl SqlClient for Peer {
        fn dbms(&self) -> Dbms {
            Dbms::SqlServer
        }
        fn max_connections(&self) -> usize {
            1
        }
        fn run_script(&self, _: &str, _: ScriptVariables) -> Result<()> {
            anyhow::bail!("ordinary script cannot own repair completion")
        }
        fn execute(&self, _: &str, _: &[SqlParam<'_>]) -> Result<u64> {
            anyhow::bail!("settled repair cannot mutate")
        }
        fn query_json(&self, _: &str) -> Result<Option<String>> {
            anyhow::bail!("unexpected JSON")
        }
        fn write_rows(&self, _: &str, _: &[&str], _: &[Vec<SqlParam<'_>>]) -> Result<u64> {
            anyhow::bail!("settled repair cannot mutate")
        }
        fn read_rows(
            &self,
            query: &str,
            _: &[SqlParam<'_>],
            each: &mut dyn FnMut(SqlRow) -> Result<()>,
        ) -> Result<()> {
            self.pooled_read.store(true, Ordering::SeqCst);
            let empty = || SqlValue::Binary(storage::EMPTY_GENERATION.to_vec());
            if query.contains(".dbo.DBSchema") {
                return emit(vec![empty()], each);
            }
            if query.contains(".dbo.SchemaStorage") {
                let status = if self.case == Case::Interrupted {
                    storage::STATUS_CREATED
                } else {
                    storage::STATUS_IDLE
                };
                return emit(
                    vec![
                        SqlValue::Int(0),
                        SqlValue::Int(status),
                        empty(),
                        empty(),
                        empty(),
                    ],
                    each,
                );
            }
            ensure!(
                ["Config", "ConfigSave", "Params", "Files"]
                    .iter()
                    .any(|table| query.contains(&format!(".dbo.{table} ORDER BY"))),
                "unexpected snapshot read"
            );
            Ok(())
        }
        fn run_script_with_precommit(
            &self,
            work: &str,
            _: ScriptVariables,
            before_commit: &mut dyn FnMut(&mut dyn SqlSession) -> Result<()>,
        ) -> Result<SqlCommitReceipt> {
            self.work_called.store(true, Ordering::SeqCst);
            assert!(work.contains("USE [fixture]]db]"));
            assert_eq!(work.matches("VIEW DEFINITION").count(), 2);
            assert_eq!(work.matches("sys.security_predicates").count(), 2);
            assert_eq!(work.matches("sys.masked_columns").count(), 2);
            for table in [
                "Config",
                "ConfigSave",
                "Params",
                "Files",
                "DBSchema",
                "SchemaStorage",
            ] {
                assert!(
                    work.contains(&format!("FROM dbo.{table} WITH (TABLOCKX, HOLDLOCK)")),
                    "missing held {table}"
                );
            }
            assert!(
                !work.contains("DELETE FROM dbo.")
                    && !work.contains("UPDATE dbo.")
                    && !work.contains("COMMIT TRANSACTION")
            );
            before_commit(&mut Session(if self.case == Case::BadPrecommit {
                2
            } else {
                1
            }))?;
            ensure!(
                self.case != Case::MissingCommit,
                "synthetic missing COMMIT receipt"
            );
            Ok(SqlCommitReceipt {
                session_id: 1,
                database_id: 2,
            })
        }
    }

    #[test]
    fn mssql_settled_repair_binds_core_and_requires_completion_without_writes() {
        for case in [
            Case::Settled,
            Case::BadPrecommit,
            Case::MissingCommit,
            Case::Interrupted,
        ] {
            let peer = Peer {
                case,
                work_called: AtomicBool::new(false),
                pooled_read: AtomicBool::new(false),
            };
            let result = mssql(&peer, "fixture]db");
            assert!(
                !peer.pooled_read.load(Ordering::SeqCst),
                "settled repair read a core relation before ordinary held admission"
            );
            assert_eq!(
                peer.work_called.load(Ordering::SeqCst),
                case != Case::Interrupted
            );
            if case == Case::Settled {
                assert!(result.unwrap().nothing_to_repair);
            } else {
                assert!(result.is_err());
            }
        }
    }
}
