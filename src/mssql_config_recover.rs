//! Recover the original stage from a committed SQL Server Enum seal.

use std::path::PathBuf;

use anyhow::{Context, Result, ensure};
use clap::Args;

use crate::{
    infobase::{ConnectionRequest, PlatformNeed, resolve_connection},
    sql::{SqlExec, SqlOptions},
};

#[derive(Debug, Args)]
pub struct MssqlConfigRecoverArgs {
    /// Sealed recovery artifact from an own SQL Server publication.
    pub artifact: PathBuf,
    #[arg(long)]
    pub settings: Option<PathBuf>,
    #[arg(long = "config")]
    pub native_config: Option<PathBuf>,
    #[arg(long)]
    pub db_server: Option<String>,
    #[arg(long)]
    pub db_name: Option<String>,
    #[arg(long)]
    pub db_user: Option<String>,
    /// Read the SQL password from this environment variable.
    #[arg(long, default_value = "IBCMD_DB_PSW")]
    pub db_pwd_env: String,
    #[arg(long)]
    pub trust_server_certificate: bool,
}

pub fn run(args: &MssqlConfigRecoverArgs) -> Result<()> {
    let config = resolve_connection(ConnectionRequest {
        settings: args.settings.as_deref(),
        native_config: args.native_config.as_deref(),
        format: None,
        platform: None,
        source_version: None,
        db_path: None,
        dbms: Some("MSSQLServer"),
        db_server: args.db_server.as_deref(),
        db_name: args.db_name.as_deref(),
        db_user: args.db_user.as_deref(),
        db_pwd: None,
        db_pwd_env: &args.db_pwd_env,
        need: PlatformNeed::Given,
    })?;
    ensure!(
        config.dbms.eq_ignore_ascii_case("MSSQLServer") && config.file_infobase.is_none(),
        "SQL Server recovery target required"
    );
    let server = crate::dropin::sql_server_name(&config.db_server);
    let sql = SqlExec::from_options(SqlOptions {
        sqlcmd: None,
        bcp: None,
        server: &server,
        user: config.db_user.as_deref(),
        password: config.db_pwd.as_deref(),
        password_env: &args.db_pwd_env,
        trust_server_certificate: args.trust_server_certificate,
    })?;
    ibcmd_config_apply::mssql_config_apply::recover_retained_enum_order(
        sql.client()
            .context("recovery requires the built-in SQL Server client")?,
        &config.db_name,
        &args.artifact,
    )?;
    println!("{{\"operation\":\"mssql-config-recover\",\"restored\":true}}");
    Ok(())
}
