//! Own local repair; unsupported SQL phases never delegate to another tool.
use super::{Operation, parse::Common, read_requested_password, sql_server_name};
use crate::{
    infobase::{ConnectionRequest, PlatformNeed, resolve_connection},
    sql::{SqlExec, SqlOptions, postgres::PgClient},
};
use anyhow::{Context, Result, ensure};
use ibcmd_config_apply::config_repair;

const REPAIR: Operation = Operation {
    command: "infobase config repair",
    title: "Восстановление конфигурации после незавершенной операции",
    ended: "завершено",
};

pub(super) fn run(mut common: Common) -> i32 {
    REPAIR.start();
    if let Err(message) = read_requested_password(&mut common) {
        return REPAIR.fail_with(&message, None);
    }
    match execute(&common) {
        Ok(report) => REPAIR.succeed(None, &report),
        Err(error) => REPAIR.fail_with(&format!("{error:#}"), None),
    }
}

fn execute(common: &Common) -> Result<config_repair::Report> {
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
        let profile = super::first_profile::for_existing(common, &config)?;
        return config_repair::file(path, profile);
    }
    if let Some(target) = config.postgres()? {
        let profile = super::first_profile::for_existing(common, &config)?;
        return config_repair::postgres_with_profile(&PgClient::new(target), profile);
    }
    ensure!(
        config.dbms.eq_ignore_ascii_case("MSSQLServer"),
        "unsupported repair backend"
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
    config_repair::mssql(
        sql.client()
            .context("repair requires built-in SQL Server client")?,
        &config.db_name,
    )
}
