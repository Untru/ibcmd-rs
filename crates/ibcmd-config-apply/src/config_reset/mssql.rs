//! The dedicated TDS transaction binds the complete held reset preimage.
use anyhow::{Result, ensure};

use crate::{
    mssql_config_apply::model::{quote_ident, quote_string},
    snapshot::{self, ConfigurationSnapshot},
    sql::{Dbms, ScriptVariables, SqlClient},
};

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
    sql.push_str(&scoped(snapshot::mssql::CONFIGSAVE_LAYOUT_GUARD_SQL));
    if count != 0 {
        sql.push_str(&format!("DELETE FROM dbo.ConfigSave;\nIF ROWCOUNT_BIG()<>{count} THROW 57340,'reset deletion count differs from its stage',1;\n"));
    }
    source.staged.clear();
    sql.push_str(&scoped(&snapshot::mssql::guard_sql(&source)?));
    sql.push_str(&scoped(snapshot::mssql::CONFIGSAVE_LAYOUT_GUARD_SQL));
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
