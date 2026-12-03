//! Native main-configuration generation identity, without creating an export.

use anyhow::Result;

use super::{EXIT_FAILED, parse::Common, read_requested_password, sql_server_name};
use crate::infobase::{ConnectionRequest, PlatformNeed, resolve_connection};

pub(super) fn run(mut common: Common) -> i32 {
    if let Err(error) = read_requested_password(&mut common) {
        eprintln!("[ERROR] {error}");
        return EXIT_FAILED;
    }
    match read(&common) {
        Ok(value) => {
            // Windows native stdout has a literal LF followed by the console
            // line terminator. The identifier itself is host-independent.
            if cfg!(windows) {
                print!("{value}\n\r\n");
            } else {
                print!("{value}\n\n");
            }
            0
        }
        Err(error) => {
            eprintln!("[ERROR] {error:#}");
            EXIT_FAILED
        }
    }
}

fn read(common: &Common) -> Result<String> {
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
        crate::sql::SqlExec::detached("read generation identity from the selected local backend")
    } else {
        anyhow::ensure!(
            config.dbms.eq_ignore_ascii_case("MSSQLServer"),
            "unsupported generation identity backend"
        );
        crate::sql::SqlExec::from_options(crate::sql::SqlOptions {
            sqlcmd: None,
            bcp: None,
            server: &config.db_server,
            user: config.db_user.as_deref(),
            password: config.db_pwd.as_deref(),
            password_env,
            trust_server_certificate: common.trust_server_certificate,
        })?
    };
    crate::mssql_dump::config_save::read_generation_id(
        &sql,
        &config.db_name,
        config.file_infobase.as_deref(),
        postgres.as_ref(),
    )
}
