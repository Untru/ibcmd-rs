//! Backend admission for native-free repair. File and PostgreSQL own the
//! bounded empty first-creation rollback; SQL Server admits settled no-ops.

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
    postgres_with_profile(client, None)
}

pub fn postgres_with_profile(
    client: &PgClient,
    profile: Option<BootstrapProfile>,
) -> Result<Report> {
    crate::postgres_apply::repair_first(client, profile)
}

// Refuse filtered, masked, substituted or unclassified core relations. The
// exact held snapshot guard binds their entire physical row sets, not merely
// an observed SchemaStorage status. No SQL repair writes are admitted here.
const CORE_ADMISSION: &str = r#"
IF ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW DEFINITION'),0)<>1
 OR (EXISTS(SELECT 1 FROM sys.fn_builtin_permissions(N'DATABASE') WHERE permission_name=N'VIEW SECURITY DEFINITION')
     AND ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW SECURITY DEFINITION'),0)<>1)
 THROW 57340,'repair requires visible storage definitions',1;
DECLARE @core TABLE(Id int PRIMARY KEY);
INSERT INTO @core SELECT t.object_id FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id
 WHERE s.name=N'dbo' AND t.name IN(N'Config',N'ConfigSave',N'Params',N'Files',N'DBSchema',N'SchemaStorage')
 AND t.is_ms_shipped=0 AND t.is_memory_optimized=0 AND t.is_external=0 AND t.is_remote_data_archive_enabled=0 AND t.is_filetable=0;
IF (SELECT COUNT_BIG(*) FROM @core)<>6
 THROW 57340,'repair requires ordinary core storage tables',1;
IF EXISTS(SELECT 1 FROM sys.security_predicates WHERE target_object_id IN(SELECT Id FROM @core))
 OR EXISTS(SELECT 1 FROM sys.masked_columns WHERE object_id IN(SELECT Id FROM @core) AND is_masked=1)
 THROW 57340,'repair requires complete unfiltered storage visibility',1;
IF EXISTS(SELECT 1 FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id
 WHERE s.name=N'dbo' AND UPPER(RIGHT(t.name,2))=N'NG')
 THROW 57340,'repair refuses unclassified pending SQL relation',1;
"#;

const CORE_TABLES: [&str; 6] = [
    "Config",
    "ConfigSave",
    "Params",
    "Files",
    "DBSchema",
    "SchemaStorage",
];
const CORE_IDS: &str = "SELECT t.name COLLATE Latin1_General_100_BIN2,CONVERT(bigint,t.object_id) FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name COLLATE Latin1_General_100_BIN2=N'dbo' AND t.name COLLATE Latin1_General_100_BIN2 IN(N'Config',N'ConfigSave',N'Params',N'Files',N'DBSchema',N'SchemaStorage') AND t.is_ms_shipped=0 AND t.is_memory_optimized=0 AND t.is_external=0 AND t.is_remote_data_archive_enabled=0 AND t.is_filetable=0";

fn scoped(statement: &str) -> String {
    format!("EXEC sys.sp_executesql N'{}';\n", quote_string(statement))
}

fn settled_work(database: &str) -> Result<String> {
    let db = quote_ident(database)?;
    let mut sql = format!(
        "USE {db};\nSET NOCOUNT ON; SET XACT_ABORT ON; SET LOCK_TIMEOUT 0;\nSET TRANSACTION ISOLATION LEVEL SERIALIZABLE;\nBEGIN TRANSACTION;\nDECLARE @repair_lock int;\nEXEC @repair_lock=sys.sp_getapplock @Resource=N'ibcmd-rs:config-apply',@LockMode='Exclusive',@LockOwner='Transaction',@LockTimeout=0;\nIF @repair_lock<0 THROW 57340,'configuration publication lock is busy',1;\n"
    );
    sql.push_str(&scoped(CORE_ADMISSION));
    sql.push_str(&format!(
        "DECLARE @repair_core TABLE(Name nvarchar(128) COLLATE Latin1_General_100_BIN2 NOT NULL PRIMARY KEY, Id bigint NOT NULL UNIQUE);\nINSERT INTO @repair_core {CORE_IDS};\nIF (SELECT COUNT_BIG(*) FROM @repair_core)<>6 THROW 57340,'repair requires exact core relation identities',1;\n"
    ));
    // Compile the table-dependent reads only after ordinary catalog admission.
    let mut locks = String::from("DECLARE @repair_count bigint;\n");
    for table in CORE_TABLES {
        locks.push_str(&format!("SELECT @repair_count=COUNT_BIG(*) FROM dbo.{table} WITH (TABLOCKX, HOLDLOCK) OPTION (EXPAND VIEWS);\n"));
    }
    sql.push_str(&scoped(&locks));
    sql.push_str(&format!("IF EXISTS(SELECT Name,Id FROM @repair_core EXCEPT {CORE_IDS}) OR EXISTS({CORE_IDS} EXCEPT SELECT Name,Id FROM @repair_core) THROW 57340,'repair core relation identity changed',1;\n"));
    sql.push_str(&scoped(CORE_ADMISSION));
    Ok(sql)
}

pub fn mssql(client: &dyn SqlClient, database: &str) -> Result<Report> {
    ensure!(
        client.dbms() == Dbms::SqlServer,
        "repair requires the built-in SQL Server client"
    );
    let work = settled_work(database)?;
    crate::cancel::check()?;
    client.run_script_with_precommit(&work, ScriptVariables::Refuse, &mut |session| {
        let source = snapshot::mssql::read_session(session, database)?;
        require_settled_sql(&source)?;
        let expected = [
            source.active.len(),
            source.staged.len(),
            source.params.len(),
            source.files.len(),
            1,
            source.schema_storage.len(),
        ];
        for (table, count) in CORE_TABLES.into_iter().zip(expected) {
            let query = format!("SELECT COUNT_BIG(*) FROM dbo.{table} OPTION (EXPAND VIEWS)");
            let rows = session.query_rows(&query, &[])?;
            ensure!(
                rows.len() == 1
                    && rows[0].values.len() == 1
                    && rows[0].i64(0)? == i64::try_from(count)?,
                "repair physical census differs for {table}"
            );
        }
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
        Nonordinary,
    }
    struct Peer {
        case: Case,
        work_called: AtomicBool,
        pooled_read: AtomicBool,
    }
    struct Session(Case);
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
            let empty = || SqlValue::Binary(storage::EMPTY_GENERATION.to_vec());
            ensure!(
                query.contains("OPTION (EXPAND VIEWS)"),
                "repair read must use base tables"
            );
            if query.starts_with("SELECT COUNT_BIG(*) FROM dbo.") {
                let count = if query.contains("SchemaStorage") {
                    if self.0 == Case::BadPrecommit { 2 } else { 1 }
                } else if query.contains("DBSchema") {
                    1
                } else {
                    0
                };
                return emit(vec![SqlValue::Int(count)], each);
            }
            if query.contains(".dbo.DBSchema") {
                return emit(vec![empty()], each);
            }
            if query.contains(".dbo.SchemaStorage") {
                let status = if self.0 == Case::Interrupted {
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
                "unexpected held repair read"
            );
            Ok(())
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
            _: &str,
            _: &[SqlParam<'_>],
            _: &mut dyn FnMut(SqlRow) -> Result<()>,
        ) -> Result<()> {
            self.pooled_read.store(true, Ordering::SeqCst);
            anyhow::bail!("pooled repair read is not allowed")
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
            let preflight = work
                .find("repair requires ordinary core storage tables")
                .unwrap();
            let first_lock = work.find("WITH (TABLOCKX, HOLDLOCK)").unwrap();
            let recheck = work.find("repair core relation identity changed").unwrap();
            assert!(preflight < first_lock && first_lock < recheck);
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
            ensure!(
                self.case != Case::Nonordinary,
                "synthetic unclassified relation"
            );
            before_commit(&mut Session(self.case))?;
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
            Case::Nonordinary,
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
            assert!(peer.work_called.load(Ordering::SeqCst));
            if case == Case::Settled {
                assert!(result.unwrap().nothing_to_repair);
            } else {
                assert!(result.is_err());
            }
        }
    }
}
