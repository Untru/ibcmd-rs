//! The dedicated TDS transaction binds the complete held reset preimage.
use anyhow::{Result, ensure};

use crate::{
    mssql_config_apply::model::{quote_ident, quote_string},
    snapshot::{self, ConfigurationSnapshot},
    sql::{Dbms, ScriptVariables, SqlClient},
};

// Exact ordinary ConfigSave DDL independently retained in
// docs/apply/evidence/native-create-8.3.27/ddl-ru_RU.sql. The reset does not
// delete previously unclassified column data or allow persistent callbacks.
const ADMISSION: &str = r#"
IF ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW DEFINITION'),0)<>1
  THROW 57340,'reset requires visible storage definitions',1;
DECLARE @core TABLE(Id int PRIMARY KEY);
INSERT INTO @core SELECT t.object_id FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id
  WHERE s.name=N'dbo' AND t.name IN(N'Config',N'ConfigSave',N'Params',N'Files',N'DBSchema',N'SchemaStorage')
    AND t.is_ms_shipped=0 AND t.is_memory_optimized=0 AND t.is_external=0 AND t.is_remote_data_archive_enabled=0;
IF (SELECT COUNT_BIG(*) FROM @core)<>6
  THROW 57340,'reset requires ordinary core storage tables',1;
IF EXISTS(SELECT 1 FROM sys.security_predicates WHERE target_object_id IN(SELECT Id FROM @core))
 OR EXISTS(SELECT 1 FROM sys.masked_columns WHERE object_id IN(SELECT Id FROM @core) AND is_masked=1)
  THROW 57340,'reset requires complete unfiltered storage visibility',1;
DECLARE @saved int=OBJECT_ID(N'dbo.ConfigSave',N'U');
IF @saved IS NULL THROW 57340,'reset lacks ConfigSave',1;
DECLARE @expected TABLE(Line nvarchar(256) COLLATE Latin1_General_100_BIN2 NOT NULL);
INSERT INTO @expected VALUES
 (N'1|FileName|nvarchar|256|0|0'),
 (N'2|Creation|datetime2|6|19|0'),
 (N'3|Modified|datetime2|6|19|0'),
 (N'4|Attributes|smallint|2|5|0'),
 (N'5|DataSize|bigint|8|19|0'),
 (N'6|BinaryData|varbinary|-1|0|0'),
 (N'7|PartNo|int|4|10|0');
DECLARE @actual TABLE(Line nvarchar(256) COLLATE Latin1_General_100_BIN2 NOT NULL);
INSERT INTO @actual
 SELECT CONCAT(c.column_id,N'|',c.name,N'|',TYPE_NAME(c.user_type_id),N'|',c.max_length,N'|',c.precision,N'|',c.scale)
 FROM sys.columns c WHERE c.object_id=@saved AND c.is_nullable=0 AND c.is_identity=0 AND c.is_computed=0
   AND c.is_sparse=0 AND c.is_column_set=0 AND c.is_filestream=0 AND c.is_hidden=0
   AND c.is_rowguidcol=0 AND c.generated_always_type=0 AND c.default_object_id=0 AND c.system_type_id=c.user_type_id;
IF (SELECT COUNT_BIG(*) FROM sys.columns WHERE object_id=@saved)<>7
 OR (SELECT COUNT_BIG(*) FROM @actual)<>7
 OR EXISTS(SELECT Line FROM @actual EXCEPT SELECT Line FROM @expected)
 OR EXISTS(SELECT Line FROM @expected EXCEPT SELECT Line FROM @actual)
 THROW 57340,'reset requires the measured ConfigSave column layout',1;
DECLARE @index int;
SELECT @index=index_id FROM sys.indexes WHERE object_id=@saved AND type=1 AND is_unique=1 AND is_primary_key=1
   AND is_disabled=0 AND is_hypothetical=0 AND has_filter=0;
IF @index IS NULL OR (SELECT COUNT_BIG(*) FROM sys.indexes WHERE object_id=@saved AND index_id>0)<>1
 OR (SELECT COUNT_BIG(*) FROM sys.index_columns WHERE object_id=@saved AND index_id=@index)<>2
 OR NOT EXISTS(SELECT 1 FROM sys.index_columns k JOIN sys.columns c ON c.object_id=k.object_id AND c.column_id=k.column_id
   WHERE k.object_id=@saved AND k.index_id=@index AND k.key_ordinal=1 AND c.name=N'FileName' AND k.is_descending_key=0 AND k.is_included_column=0)
 OR NOT EXISTS(SELECT 1 FROM sys.index_columns k JOIN sys.columns c ON c.object_id=k.object_id AND c.column_id=k.column_id
   WHERE k.object_id=@saved AND k.index_id=@index AND k.key_ordinal=2 AND c.name=N'PartNo' AND k.is_descending_key=0 AND k.is_included_column=0)
 THROW 57340,'reset requires the measured ConfigSave key layout',1;
IF EXISTS(SELECT 1 FROM sys.triggers WHERE parent_id=@saved AND is_disabled=0)
 OR EXISTS(SELECT 1 FROM sys.foreign_keys WHERE is_disabled=0 AND (referenced_object_id=@saved OR parent_object_id=@saved))
 OR EXISTS(SELECT 1 FROM sys.tables WHERE object_id=@saved AND (temporal_type<>0 OR is_tracked_by_cdc=1
   OR is_memory_optimized=1 OR is_filetable=1 OR is_replicated=1 OR is_merge_published=1 OR is_sync_tran_subscribed=1))
 OR EXISTS(SELECT 1 FROM sys.change_tracking_tables WHERE object_id=@saved)
 THROW 57341,'reset refuses unclassified ConfigSave deletion side effects',1;
"#;

fn scoped(statement: &str) -> String {
    format!("EXEC sys.sp_executesql N'{}';\n", quote_string(statement))
}

fn work(database: &str, mut source: ConfigurationSnapshot, count: usize) -> Result<String> {
    let database = quote_ident(database)?;
    let mut sql = format!(
        "USE {database};\nSET NOCOUNT ON; SET XACT_ABORT ON; SET LOCK_TIMEOUT 0;\nSET TRANSACTION ISOLATION LEVEL SERIALIZABLE;\nBEGIN TRANSACTION;\nDECLARE @reset_lock int;\nEXEC @reset_lock=sys.sp_getapplock @Resource=N'ibcmd-rs:config-apply',@LockMode='Exclusive',@LockOwner='Transaction',@LockTimeout=0;\nIF @reset_lock<0 THROW 57340,'configuration publication lock is busy',1;\n"
    );
    // The complete source was admitted outside this dedicated connection;
    // the exact row/header/schema guard binds it under these same locks.
    sql.push_str(&scoped(&snapshot::mssql::guard_sql(&source)?));
    sql.push_str(&scoped(ADMISSION));
    if count != 0 {
        sql.push_str(&format!("DELETE FROM dbo.ConfigSave;\nIF ROWCOUNT_BIG()<>{count} THROW 57340,'reset deletion count differs from its stage',1;\n"));
    }
    source.staged.clear();
    sql.push_str(&scoped(&snapshot::mssql::guard_sql(&source)?));
    sql.push_str(&scoped(ADMISSION));
    // No COMMIT in this script: the dedicated session's precommit seam
    // confirms cancellation, postconditions, and the exact completion receipt.
    Ok(sql)
}

pub fn reset(client: &dyn SqlClient, database: &str) -> Result<usize> {
    ensure!(
        client.dbms() == Dbms::SqlServer,
        "reset requires the built-in SQL Server client"
    );
    let source = snapshot::mssql::read(client, database)?;
    let count = super::admit(&source)?;
    let script = work(database, source, count)?;
    crate::cancel::check()?;
    client.run_script_with_precommit(&script, ScriptVariables::Refuse, &mut |session| {
        let rows = session.query_rows("SELECT COUNT_BIG(*) FROM dbo.ConfigSave", &[])?;
        ensure!(
            rows.len() == 1 && rows[0].i64(0)? == 0,
            "reset stage is not empty"
        );
        Ok(crate::cancel::check()?)
    })?;
    Ok(count)
}
