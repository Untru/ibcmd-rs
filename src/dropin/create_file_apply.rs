//! Combine creation/staging with the own, descriptor-bound File executor.

use anyhow::{Result, bail};
use serde_json::{Value, json};

use super::{
    CREATE, file_apply,
    parse::{ApplyRequest, CreateRequest, DynamicMode, ExclusivityMode, SessionTerminate},
    write_json,
};
use crate::{
    cli::InfobaseConfigSourceVersion, infobase_create::InfobaseCreateReport,
    mssql_config_apply::BackupPolicy,
};

fn execute(request: &CreateRequest, created: &InfobaseCreateReport) -> Result<Value> {
    let mut common = request.common.clone();
    if !created.dbms.eq_ignore_ascii_case("File") || common.db_path.is_none() {
        bail!("created storage has no own File apply executor");
    }
    // Keep the actual explicitly requested file path, including a custom
    // .1CD leaf. The create report's db_name is its containing directory.
    common.report = None;
    let (platform, version) = match created.ibparams_profile {
        "8.5" => ("8.5.1", InfobaseConfigSourceVersion::V2_21),
        "8.3.27" => ("8.3.27", InfobaseConfigSourceVersion::V2_20),
        other => bail!("created storage profile {other} has no own File apply executor"),
    };
    // The exact profile chosen by create/stage is retained; don't rediscover
    // a different default or reinterpret an explicit platform build.
    if common.platform.is_none() {
        common.platform = Some(crate::platform::parse(platform)?);
    }
    if common.source_version.is_none() {
        common.source_version = Some(version);
    }
    let apply = ApplyRequest {
        common,
        force: request.force,
        dynamic: DynamicMode::Disable,
        session_terminate: SessionTerminate::Disable,
        session_terminate_message: None,
        exclusivity: ExclusivityMode::Sql,
        backup: BackupPolicy::None,
    };
    Ok(serde_json::to_value(file_apply::execute(&apply)?)?)
}

pub(super) fn finish(request: &CreateRequest, created: InfobaseCreateReport) -> i32 {
    let report = request.common.report.as_deref();
    match execute(request, &created) {
        Ok(applied) => CREATE.succeed(
            report,
            &json!({"operation": CREATE.command, "ok": true, "create": created, "apply": applied}),
        ),
        Err(error) => {
            // A successful creation/staging is retained after a later apply
            // refusal; preserve its recovery artifacts and report both outcomes.
            let message =
                format!("Информационная база создана, но конфигурация не применена: {error:#}");
            if let Some(path) = report
                && let Err(error) = write_json(
                    path,
                    &json!({
                        "operation": CREATE.command, "ok": false, "create": created,
                        "apply": {"ok": false, "error": message}
                    }),
                )
            {
                eprintln!("[ERROR] Не удалось записать отчёт: {error:#}");
            }
            CREATE.fail_with(&message, None)
        }
    }
}
