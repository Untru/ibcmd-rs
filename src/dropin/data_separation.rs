//! Local declarative separator inventory, never application data or values.
use super::{EXIT_FAILED, parse::Common, read_requested_password, sql_server_name};
use crate::{
    infobase::{ConnectionRequest, PlatformNeed, ensure_mssql, resolve_connection},
    sql::{SqlExec, SqlOptions},
};
use anyhow::Result;
use std::io::Write;

pub(super) fn run(mut common: Common) -> i32 {
    if let Err(error) = read_requested_password(&mut common) {
        eprintln!("[ERROR] {error}");
        return EXIT_FAILED;
    }
    let result = (|| -> Result<()> {
        let server = common.db_server.as_deref().map(sql_server_name);
        let password_env = common.db_pwd_env.as_deref().unwrap_or("IBCMD_DB_PSW");
        let config = resolve_connection(ConnectionRequest {
            settings: common.settings.as_deref(),
            native_config: common.native_config.as_deref(),
            format: None,
            platform: common.platform,
            source_version: common.source_version,
            db_path: common.db_path.as_deref(),
            dbms: common.dbms.as_deref(),
            db_server: server.as_deref(),
            db_name: common.db_name.as_deref(),
            db_user: common.db_user.as_deref(),
            db_pwd: common.db_pwd.as_deref(),
            db_pwd_env: password_env,
            need: PlatformNeed::Given,
        })?;
        let postgres = config.postgres()?;
        let sql = if config.file_infobase.is_some() || postgres.is_some() {
            SqlExec::detached("separator inventory uses the selected local reader")
        } else {
            ensure_mssql(&config.dbms)?;
            SqlExec::from_options(SqlOptions {
                sqlcmd: None,
                bcp: None,
                server: &config.db_server,
                user: config.db_user.as_deref(),
                password: config.db_pwd.as_deref(),
                password_env,
                trust_server_certificate: common.trust_server_certificate,
            })?
        };
        let names = crate::mssql_dump::data_separation::list(
            &sql,
            &config.db_name,
            config.file_infobase.as_deref(),
            postgres.as_ref(),
        )?;
        let ending = if cfg!(windows) { "\r\n" } else { "\n" };
        let mut output = String::new();
        for name in names {
            output.try_reserve(
                name.len()
                    .checked_add(ending.len())
                    .ok_or_else(|| anyhow::anyhow!("separator output length overflow"))?,
            )?;
            output.push_str(&name);
            output.push_str(ending);
        }
        crate::cancel::check()?;
        std::io::stdout().lock().write_all(output.as_bytes())?;
        Ok(())
    })();
    match result {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("[ERROR] {error:#}");
            EXIT_FAILED
        }
    }
}
