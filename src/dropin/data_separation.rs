//! Read-only local declarative separator names. No session or tenant data.
use anyhow::{Result, ensure};
use std::io::Write;

use super::{EXIT_FAILED, generation_id, parse::Common, postgres_apply, read_requested_password};
use crate::{mssql_dump::config_save, sql::SqlExec};

pub(super) fn run(mut common: Common) -> i32 {
    const COMMAND: &str = "infobase config data-separation list";
    if let Err(error) = read_requested_password(&mut common) {
        eprintln!("[ERROR] {error}");
        crate::error_report::record_error(Some(COMMAND), &error);
        return EXIT_FAILED;
    }
    let result = (|| -> Result<()> {
        let _engine = ibcmd_cancel::engine();
        ensure!(
            std::env::var_os("IBCMD_RS_ROW_OVERRIDE_DIR").is_none(),
            "separator inventory cannot use a research row override"
        );
        let config = postgres_apply::resolve(&common)?;
        let postgres = config.postgres()?;
        let names = if config.file_infobase.is_some() || postgres.is_some() {
            config_save::read_separator_list(
                &SqlExec::detached("declarative inventory from local File/PG metadata"),
                &config.db_name,
                config.file_infobase.as_deref(),
                postgres.as_ref(),
            )?
        } else {
            generation_id::with_mssql_reader(&common, &config, |sql, counts| {
                config_save::read_mssql_separator_list(sql, &config.db_name, counts)
            })?
        };
        let ending = if cfg!(windows) { "\r\n" } else { "\n" };
        let mut out = String::new();
        for name in names {
            out.try_reserve(
                name.len()
                    .checked_add(ending.len())
                    .ok_or_else(|| anyhow::anyhow!("separator output length overflow"))?,
            )?;
            out.push_str(&name);
            out.push_str(ending);
        }
        crate::cancel::check()?;
        std::io::stdout().lock().write_all(out.as_bytes())?;
        Ok(())
    })();
    match result {
        Ok(()) => 0,
        Err(error) => {
            let message = format!("{error:#}");
            eprintln!("[ERROR] {message}");
            crate::error_report::record_error(Some(COMMAND), &message);
            EXIT_FAILED
        }
    }
}
