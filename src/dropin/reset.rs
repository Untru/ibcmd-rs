//! Local CLI adaptor for the own main-stage reset.
use anyhow::{Context, Result, ensure};
use ibcmd_config_apply::config_reset;

use super::{Operation, parse::Common, read_requested_password, sql_server_name};
use crate::{
    infobase::{ConnectionRequest, PlatformNeed, resolve_connection},
    sql::{SqlExec, SqlOptions, postgres::PgClient},
};

const RESET: Operation = Operation {
    command: "infobase config reset",
    title: "Возврат к конфигурации базы данных",
    ended: "завершен",
};

pub(super) fn run(mut common: Common) -> i32 {
    RESET.start();
    if let Err(error) = read_requested_password(&mut common) {
        return RESET.fail_with(&error, None);
    }
    match execute(&common) {
        Ok(count) => RESET.succeed(None, &count),
        Err(error) => RESET.fail_with(&format!("{error:#}"), None),
    }
}

fn execute(common: &Common) -> Result<usize> {
    let password_env = common.db_pwd_env.as_deref().unwrap_or("IBCMD_DB_PSW");
    let config = resolve_connection(ConnectionRequest {
        settings: common.settings.as_deref(),
        native_config: common.native_config.as_deref(),
        format: None,
        platform: common.platform,
        source_version: common.source_version,
        db_path: common.db_path.as_deref(),
        dbms: common.dbms.as_deref(),
        db_server: common.db_server.as_deref(),
        db_name: common.db_name.as_deref(),
        db_user: common.db_user.as_deref(),
        db_pwd: common.db_pwd.as_deref(),
        db_pwd_env: password_env,
        need: PlatformNeed::Given,
    })?;
    if let Some(path) = config.file_infobase.as_deref() {
        return config_reset::file(path);
    }
    if let Some(target) = config.postgres()? {
        return config_reset::postgres(&PgClient::new(target));
    }
    ensure!(
        config.dbms.eq_ignore_ascii_case("MSSQLServer"),
        "unsupported reset backend"
    );
    let server = sql_server_name(&config.db_server);
    let sql = SqlExec::from_options(SqlOptions {
        sqlcmd: None,
        bcp: None,
        server: &server,
        user: config.db_user.as_deref(),
        password: config.db_pwd.as_deref(),
        password_env,
        trust_server_certificate: common.trust_server_certificate
            || config.trust_server_certificate,
    })?;
    config_reset::mssql(
        sql.client()
            .context("reset requires the built-in SQL Server client")?,
        &config.db_name,
    )
}
