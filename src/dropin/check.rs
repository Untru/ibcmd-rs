//! Read-only check of the main configuration, without using the platform.

use anyhow::{Result, ensure};
use std::path::PathBuf;

use super::{Operation, parse::Common, read_requested_password, sql_server_name};
use crate::infobase::{ConnectionRequest, PlatformNeed, dump_args, resolve_connection};
use crate::mssql_dump::config_check;
use crate::sql::{SqlExec, SqlOptions};

const CHECK: Operation = Operation {
    command: "infobase config check",
    title: "Проверка корректности метаданных",
    ended: "завершена",
};

pub(super) fn run(mut common: Common) -> i32 {
    crate::mssql_dump::model_export::set_quiet_summaries(true);
    CHECK.start();
    if let Err(error) = read_requested_password(&mut common) {
        return CHECK.fail_with(&error, None);
    }
    match execute(&common) {
        Ok(()) => CHECK.succeed(None, &()),
        Err(error) => CHECK.fail_with(&format!("{error:#}"), None),
    }
}

fn execute(common: &Common) -> Result<()> {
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
        SqlExec::detached("metadata check uses the selected local reader")
    } else {
        ensure!(
            config.dbms.eq_ignore_ascii_case("MSSQLServer"),
            "unsupported metadata check backend"
        );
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
    let snapshot = config_check::capture(
        &sql,
        &config.db_name,
        config.file_infobase.as_deref(),
        postgres.as_ref(),
    )?;
    let args = dump_args(
        &config,
        None,
        None,
        common.trust_server_certificate,
        password_env,
        PathBuf::from("configuration-check"),
        Vec::new(),
        snapshot.source_version,
    );
    snapshot.verify(args)
}
