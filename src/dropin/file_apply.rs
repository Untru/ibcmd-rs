//! The File CLI route uses the portable plan and the descriptor-bound executor.
use anyhow::{Result, bail};

use super::{
    APPLY,
    parse::{ApplyRequest, DynamicMode, ExclusivityMode, SessionTerminate},
    write_json,
};
use crate::infobase::{ConnectionRequest, PlatformNeed, resolve_connection};
use crate::mssql_config_apply::BackupPolicy;
use ibcmd_config_apply::restructure::bootstrap::BootstrapProfile;

pub(super) fn run(request: ApplyRequest) -> i32 {
    let report = request.common.report.as_deref();
    APPLY.start();
    match execute(&request) {
        Ok(value) if value.nothing_to_apply => {
            if let Some(path) = report
                && let Err(error) = write_json(path, &value)
            {
                return APPLY.fail_with(&format!("{error:#}"), None);
            }
            println!("[INFO] Обновление конфигурации базы данных не требуется");
            0
        }
        Ok(value) => APPLY.succeed(report, &value),
        Err(error) => APPLY.fail_with(&format!("{error:#}"), report),
    }
}

pub(super) fn execute(
    request: &ApplyRequest,
) -> Result<ibcmd_config_apply::file_apply::FileApplyReport> {
    let common = &request.common;
    if common.extension.is_some() {
        bail!("Применение расширения в файловой базе ещё не реализовано собственным исполнителем");
    }
    if request.dynamic == DynamicMode::Force {
        bail!(
            "Динамическое применение в файловой базе ещё не реализовано собственным исполнителем"
        );
    }
    if request.session_terminate != SessionTerminate::Disable
        || request.session_terminate_message.is_some()
        || request.exclusivity != ExclusivityMode::Sql
    {
        bail!(
            "Файловое применение всегда требует собственную монопольную блокировку и не завершает сеансы"
        );
    }
    if common.user.is_some()
        || common.password.is_some()
        || common.request_db_pwd
        || common.db_pwd.is_some()
        || common.db_pwd_env.is_some()
    {
        bail!(
            "Файловое применение не выполняет аутентификацию платформы: параметры учётных данных не поддерживаются"
        );
    }
    if common.sqlcmd.is_some()
        || common.rac.is_some()
        || common.ras_endpoint.is_some()
        || common.cluster_id.is_some()
        || common.infobase_id.is_some()
    {
        bail!(
            "Файловое применение использует собственную блокировку и не принимает параметры SQL/RAS/RAC"
        );
    }
    if matches!(request.backup, BackupPolicy::File(_)) {
        bail!(
            "Для файловой базы --recovery-backup SQL не используется: исходный файл сохраняется рядом как .ibcmd-rs.bak"
        );
    }
    let password_env = common.db_pwd_env.as_deref().unwrap_or("IBCMD_DB_PSW");
    let config = resolve_connection(ConnectionRequest {
        settings: common.settings.as_deref(),
        native_config: common.native_config.as_deref(),
        format: None,
        platform: common.platform,
        source_version: common.source_version,
        db_path: common.db_path.as_deref(),
        dbms: common.dbms.as_deref(),
        db_server: common.db_server.as_deref(),
        db_name: common.db_name.as_deref(),
        db_user: common.db_user.as_deref(),
        db_pwd: common.db_pwd.as_deref(),
        db_pwd_env: password_env,
        need: PlatformNeed::Given,
    })?;
    let path = config
        .file_infobase
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("no File infobase"))?;
    // An XML dialect by itself (or its default) is not a target platform.
    // Retain the named CLI/settings platform, not the source codec selector.
    let platform = match common.platform {
        Some(platform) => Some(platform),
        None => config
            .legacy_adapter
            .version_axes()
            .platform_build()
            .map(|build| crate::platform::parse(&build.to_string()))
            .transpose()?,
    };
    let profile = platform
        .map(|platform| match platform.release() {
            [8, 3, 27] => Ok(BootstrapProfile::Platform83),
            [8, 5, 1] => Ok(BootstrapProfile::Platform85),
            _ => bail!("File apply profile is not represented for {platform}"),
        })
        .transpose()?;
    ibcmd_config_apply::file_apply::apply(path, profile)
}
