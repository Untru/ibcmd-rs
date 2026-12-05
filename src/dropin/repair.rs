//! Native-free recovery of measured main configuration publication states.
use anyhow::{Context, Result, bail, ensure};
use ibcmd_config_apply::restructure::bootstrap::BootstrapProfile;

use super::{Operation, parse::RepairRequest, read_requested_password, sql_server_name};
use crate::infobase::{ConnectionRequest, PlatformNeed, resolve_connection};
use crate::sql::{SqlExec, SqlOptions, postgres::PgClient};

const REPAIR: Operation = Operation {
    command: "infobase config repair",
    title: "Восстановление конфигурации после незавершенной операции",
    ended: "завершено",
};

pub(super) fn run(mut request: RepairRequest) -> i32 {
    REPAIR.start();
    if let Err(error) = read_requested_password(&mut request.common) {
        return REPAIR.fail_with(&error, None);
    }
    match execute(&request) {
        Ok(report) => REPAIR.succeed(None, &report),
        Err(error) => REPAIR.fail_with(&format!("{error:#}"), None),
    }
}

fn execute(request: &RepairRequest) -> Result<serde_json::Value> {
    let common = &request.common;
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
    let profile = if config.xml_version_given {
        Some(match config.legacy_source_version()?.as_str() {
            "2.20" => BootstrapProfile::Platform83,
            "2.21" => BootstrapProfile::Platform85,
            other => bail!("unsupported recovery profile {other}"),
        })
    } else {
        None
    };
    // Native default, commit, rollback and fix-metadata agree for the measured
    // states. Every executor refuses unclassified later phases before writing.
    if let Some(path) = config.file_infobase.as_deref() {
        return Ok(serde_json::to_value(
            ibcmd_config_apply::file_apply::repair_with_profile(path, profile)?,
        )?);
    }
    if let Some(target) = config.postgres()? {
        return Ok(serde_json::to_value(
            ibcmd_config_apply::postgres_apply::repair(&PgClient::new(target), profile)?,
        )?);
    }
    ensure!(
        config.dbms.eq_ignore_ascii_case("MSSQLServer"),
        "unsupported repair backend"
    );
    let sql = SqlExec::from_options(SqlOptions {
        sqlcmd: None,
        bcp: None,
        server: &config.db_server,
        user: config.db_user.as_deref(),
        password: config.db_pwd.as_deref(),
        password_env,
        trust_server_certificate: common.trust_server_certificate,
    })?;
    let client = sql
        .client()
        .context("repair requires the built-in SQL Server client")?;
    Ok(serde_json::to_value(
        ibcmd_config_apply::mssql_config_apply::repair::repair(client, &config.db_name, profile)?,
    )?)
}
