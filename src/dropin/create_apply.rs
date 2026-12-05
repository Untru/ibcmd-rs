//! The combined create/stage/apply command uses the existing own executors.

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use super::{
    CREATE, apply, file_apply,
    parse::{ApplyRequest, CreateRequest, DynamicMode, ExclusivityMode, SessionTerminate},
    postgres_apply, write_json,
};
use crate::{
    cli::InfobaseConfigSourceVersion, infobase_create::InfobaseCreateReport,
    mssql_config_apply::BackupPolicy,
};

fn execute(request: &CreateRequest, created: &InfobaseCreateReport) -> Result<Value> {
    let mut common = request.common.clone();
    common.report = None;
    let file = created.dbms.eq_ignore_ascii_case("File");
    common.dbms = (!file).then(|| created.dbms.clone());
    common.db_path = if file {
        Some(
            request
                .common
                .db_path
                .clone()
                .context("created File target has no exact path")?,
        )
    } else {
        None
    };
    common.db_name = (!file).then(|| created.db_name.clone());
    common.db_server = (!file).then(|| created.db_server.clone());
    // Use the profile actually initialized by create, including inference
    // from an EDT source. Do not rediscover a different default for apply.
    let (platform, version) = match created.ibparams_profile {
        "8.5" => ("8.5.1", InfobaseConfigSourceVersion::V2_21),
        "8.3.27" => ("8.3.27", InfobaseConfigSourceVersion::V2_20),
        other => bail!("created storage profile {other} has no own apply executor"),
    };
    if common.platform.is_none() {
        common.platform = Some(crate::platform::parse(platform)?);
    }
    if common.source_version.is_none() {
        common.source_version = Some(version);
    }
    let apply_request = ApplyRequest {
        common,
        force: request.force,
        dynamic: DynamicMode::Disable,
        session_terminate: SessionTerminate::Disable,
        session_terminate_message: None,
        exclusivity: ExclusivityMode::Sql,
        backup: BackupPolicy::None,
        rehearse: false,
    };
    if file {
        return Ok(serde_json::to_value(file_apply::execute(&apply_request)?)?);
    }
    if crate::infobase::is_postgres(&created.dbms) {
        return Ok(serde_json::to_value(postgres_apply::execute(
            &apply_request,
        )?)?);
    }
    match apply::execute(&apply_request) {
        apply::Outcome::Applied(value) | apply::Outcome::NothingToApply(value) => {
            Ok(serde_json::to_value(value)?)
        }
        apply::Outcome::Refused(message) | apply::Outcome::Failed(message) => bail!(message),
        apply::Outcome::Cancelled => bail!("exclusive initial application was cancelled"),
    }
}

pub(super) fn finish(request: &CreateRequest, created: InfobaseCreateReport) -> i32 {
    let report = request.common.report.as_deref();
    match execute(request, &created) {
        Ok(applied) => CREATE.succeed(
            report,
            &json!({
                "operation": CREATE.command, "ok": true,
                "create": created, "apply": applied,
            }),
        ),
        Err(error) => {
            let message =
                format!("Информационная база создана, но конфигурация не применена: {error:#}");
            let failed = json!({
                "operation": CREATE.command, "ok": false,
                "create": created, "apply": {"ok": false, "error": message},
            });
            if let Some(path) = report
                && let Err(error) = write_json(path, &failed)
            {
                eprintln!("[ERROR] Не удалось записать отчёт: {error:#}");
            }
            CREATE.fail_with(&message, None)
        }
    }
}
