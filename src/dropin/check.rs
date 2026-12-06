//! Metadata consistency check of one own local main configuration.
use std::path::PathBuf;

use anyhow::{Result, ensure};

use super::{Operation, generation_id, parse::Common, postgres_apply, read_requested_password};
use crate::{infobase::dump_args, mssql_dump::config_check};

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
    let _engine = ibcmd_cancel::engine();
    ensure!(
        std::env::var_os("IBCMD_RS_ROW_OVERRIDE_DIR").is_none(),
        "metadata check cannot use a research row override"
    );
    let config = postgres_apply::resolve(common)?;
    let postgres = config.postgres()?;
    let checked = if config.file_infobase.is_some() || postgres.is_some() {
        config_check::capture_local(config.file_infobase.as_deref(), postgres.as_ref())?
    } else {
        generation_id::with_mssql_reader(common, &config, |sql, counts| {
            config_check::capture_mssql(sql, &config.db_name, counts)
        })?
    };
    let args = dump_args(
        &config,
        None,
        None,
        common.trust_server_certificate,
        common.db_pwd_env.as_deref().unwrap_or("IBCMD_DB_PSW"),
        PathBuf::from("configuration-check"),
        Vec::new(),
        checked.source_version,
    );
    checked.verify(args)
}
