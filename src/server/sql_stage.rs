//! SQL stage caches are process-wide and retain the first target's rows.
//! Compile each confirmed import in a fresh process with its own target.
use super::{ImportParams, Session};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

#[derive(Deserialize, Serialize)]
struct Request {
    server: String,
    database: String,
    user: Option<String>,
    password: Option<String>,
    platform: String,
    source_root: PathBuf,
    prefixes: Vec<String>,
    #[serde(default)]
    files: Vec<String>,
    verify: bool,
    confirm: bool,
    #[serde(default)]
    trust_server_certificate: bool,
}

pub(super) fn stage(
    session: &Session,
    params: ImportParams,
    prefixes: Vec<String>,
) -> Result<Value> {
    stage_prepared(
        session,
        params.source_dir,
        prefixes,
        Vec::new(),
        params.verify.unwrap_or(true),
        params.confirm,
    )
}

pub(super) fn stage_prepared(
    session: &Session,
    source_root: PathBuf,
    prefixes: Vec<String>,
    files: Vec<String>,
    verify: bool,
    confirm: bool,
) -> Result<Value> {
    let request = Request {
        server: session.server.clone(),
        database: session.database.clone(),
        user: session.login.user.clone(),
        password: session
            .login
            .password
            .as_ref()
            .map(|secret| secret.expose().to_owned()),
        platform: session.entry.platform.clone(),
        source_root,
        prefixes,
        files,
        verify,
        confirm,
        trust_server_certificate: session.entry.trust_server_certificate,
    };
    let bytes = serde_json::to_vec(&request)?;
    crate::cancel::check()?;
    let mut child = Command::new(std::env::current_exe()?)
        .arg("editor-sql-stage-worker")
        .env_remove(crate::settings::ENV_DB_PASSWORD)
        .env_remove("IBCMD_RS_BASE_ROWS_DIR")
        .env_remove("IBCMD_RS_STAGE_VERIFY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("start SQL import worker")?;
    let sent = child.stdin.take().expect("piped stdin").write_all(&bytes);
    let mut stdout = child.stdout.take().expect("piped stdout");
    let stdout_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        stdout.read_to_end(&mut buf).map(|_| buf)
    });
    // Poll child status while checking cooperative cancellation. Terminating the
    // child before publication prevents a late commit to ConfigSave; if the
    // worker already exited with a committed reply, never report it cancelled.
    let mut cancelled = false;
    let status = loop {
        if let Some(status) = child
            .try_wait()
            .context("SQL import outcome unknown; inspect ConfigSave")?
        {
            break status;
        }
        if crate::cancel::check().is_err() {
            cancelled = true;
            let _ = child.kill();
            break child
                .wait()
                .context("SQL import outcome unknown; inspect ConfigSave")?;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let stdout_bytes = stdout_reader
        .join()
        .ok()
        .and_then(|res| res.ok())
        .unwrap_or_default();
    if status.success()
        && sent.is_ok()
        && let Ok(Ok(value)) = serde_json::from_slice::<Result<Value, String>>(&stdout_bytes)
    {
        return Ok(value);
    }
    if cancelled {
        return Err(crate::cancel::Cancelled.into());
    }
    sent.context("could not send import request; inspect ConfigSave")?;
    ensure!(
        status.success(),
        "SQL import worker exited {}; inspect ConfigSave before retrying",
        status
    );
    let reply: Result<Value, String> = serde_json::from_slice(&stdout_bytes)
        .context("SQL import outcome unknown; inspect ConfigSave")?;
    reply.map_err(anyhow::Error::msg)
}

/// Private child entry point. Only the pipe carries the editor's password.
pub fn run_worker() -> Result<()> {
    let request: Request = serde_json::from_reader(std::io::stdin().lock())?;
    let reply = compile(request).map_err(|error| format!("{error:#}"));
    serde_json::to_writer(std::io::stdout().lock(), &reply)?;
    Ok(())
}

fn compile(request: Request) -> Result<crate::mssql::StageSourceObjectsReport> {
    ensure!(
        request.confirm && (!request.prefixes.is_empty() || !request.files.is_empty()),
        "selected object import requires confirmation"
    );
    let platform = crate::platform::parse_flag(&request.platform).map_err(anyhow::Error::msg)?;
    let sql = super::infobases::editor_sql(
        &request.server,
        request.user.as_deref(),
        request.password.as_deref(),
        request.trust_server_certificate,
    )?;
    crate::settings::commands::check_tree(platform, &request.source_root, &request.database)?;
    let args = crate::cli::MssqlStageSourceObjectsArgs {
        server: request.server,
        trust_server_certificate: request.trust_server_certificate,
        database: request.database,
        sql_user: None,
        sql_pwd: None,
        sql_pwd_env: crate::settings::ENV_DB_PASSWORD.to_owned(),
        source_root: request.source_root,
        sqlcmd: None,
        replace_config_save: true,
        allow_non_lab: true,
        batch_size: None,
        platform: Some(platform),
        source_version: Some(platform.xml_version()),
        path_prefix: request.prefixes,
        files: request.files,
        native_files: None,
        script_output: Some(
            std::env::temp_dir()
                .join("ibcmd-rs-serve")
                .join(format!("{}_import.sql", uuid::Uuid::new_v4())),
        ),
        script_only: false,
        bulk: false,
        per_row: false,
        bcp_executable: None,
        base_free: false,
        verify: request.verify,
    };
    crate::mssql::stage_source_objects_with_sql(&args, Some(sql))
}
