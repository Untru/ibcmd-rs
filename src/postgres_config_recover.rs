//! Explicit own resident-generation operations. The artifact never supplies SQL.
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Args;

use crate::infobase::{ConnectionRequest, PlatformNeed, resolve_connection};
use crate::sql::postgres::PgClient;

#[derive(Debug, Args)]
pub struct PostgresConfigRecoverArgs {
    /// Immutable artifact directory of an own Catalog rebuild or retained Enum reorder.
    pub artifact: PathBuf,
    #[arg(long)]
    pub settings: Option<PathBuf>,
    /// Native-format settings file; only its configured connection is read.
    #[arg(long = "config")]
    pub native_config: Option<PathBuf>,
    #[arg(long)]
    pub db_server: Option<String>,
    #[arg(long)]
    pub db_name: Option<String>,
    #[arg(long)]
    pub db_user: Option<String>,
    /// Read the password from an explicitly named environment variable.
    #[arg(long, default_value = "IBCMD_DB_PSW")]
    pub db_pwd_env: String,
}

pub fn run(args: &PostgresConfigRecoverArgs, finalize: bool) -> Result<()> {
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
        db_pwd: None,
        db_pwd_env: &args.db_pwd_env,
        need: PlatformNeed::Given,
    })?;
    let target = config
        .postgres()?
        .context("PostgreSQL resident recovery target required")?;
    let client = PgClient::new(target);
    if finalize {
        ibcmd_config_apply::postgres_apply::finalize(&client, &args.artifact)?;
        println!(
            "{{\"operation\":\"postgres-config-finalize\",\"finalized\":true,\"exact_recovery_available\":false}}"
        );
    } else {
        ibcmd_config_apply::postgres_apply::recover(&client, &args.artifact)?;
        println!("{{\"operation\":\"postgres-config-recover\",\"restored\":true}}");
    }
    Ok(())
}
