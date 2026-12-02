//! Explicit own recovery entry point; all mutation policy remains in the adapter.
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Args;

use crate::infobase::{ConnectionRequest, PlatformNeed, resolve_connection};
use crate::sql::postgres::PgClient;

#[derive(Debug, Args)]
pub struct PostgresConfigRecoverArgs {
    /// Immutable directory produced by own PostgreSQL config apply.
    pub artifact: PathBuf,
    /// Existing connection settings file.
    #[arg(long)]
    pub settings: Option<PathBuf>,
    /// Native-format configuration file; only its connection settings are read.
    #[arg(long = "config")]
    pub native_config: Option<PathBuf>,
    #[arg(long)]
    pub db_server: Option<String>,
    #[arg(long)]
    pub db_name: Option<String>,
    #[arg(long)]
    pub db_user: Option<String>,
    /// Prefer --db-pwd-env so the password is absent from process arguments.
    #[arg(long)]
    pub db_pwd: Option<String>,
    #[arg(long, default_value = "IBCMD_DB_PSW")]
    pub db_pwd_env: String,
}

pub fn run(args: &PostgresConfigRecoverArgs) -> Result<()> {
    ibcmd_config_apply::postgres_apply::recover(&client(args)?, &args.artifact)?;
    // Deliberately report no connection configuration or credential values.
    println!("{{\"operation\":\"postgres-config-recover\",\"restored\":true}}");
    Ok(())
}

pub(crate) fn client(args: &PostgresConfigRecoverArgs) -> Result<PgClient> {
    let config = resolve_connection(ConnectionRequest {
        settings: args.settings.as_deref(),
        native_config: args.native_config.as_deref(),
        format: None,
        platform: None,
        source_version: None,
        db_path: None,
        dbms: Some("PostgreSQL"),
        db_server: args.db_server.as_deref(),
        db_name: args.db_name.as_deref(),
        db_user: args.db_user.as_deref(),
        db_pwd: args.db_pwd.as_deref(),
        db_pwd_env: &args.db_pwd_env,
        need: PlatformNeed::Given,
    })?;
    let target = config
        .postgres()?
        .context("PostgreSQL recovery target required")?;
    Ok(PgClient::new(target))
}
