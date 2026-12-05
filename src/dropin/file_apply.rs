//! The File CLI route uses the portable plan and the descriptor-bound executor.
use anyhow::{Result, bail};

use super::{
    APPLY,
    parse::{ApplyRequest, DynamicMode},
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
    if request.rehearse {
        bail!("--rehearse поддерживается только для основной конфигурации PostgreSQL");
    }
    let common = &request.common;
    if common.extension.is_some() {
        bail!("Применение расширения в файловой базе ещё не реализовано собственным исполнителем");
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
    let profile = if config.xml_version_given {
        Some(match config.legacy_source_version()?.as_str() {
            "2.20" => BootstrapProfile::Platform83,
            "2.21" => BootstrapProfile::Platform85,
            other => bail!(
                "Для собственного File apply не задан профиль формата {other}: используются 8.3.27 и 8.5.1"
            ),
        })
    } else {
        None
    };
    let name_allocation = super::apply::portable_name_allocation(
        common.platform,
        config.legacy_adapter.version_axes().platform_build(),
    );
    let mode = if request.dynamic == DynamicMode::Force {
        if !super::apply::portable_dynamic_help_supported(
            common.platform,
            config.legacy_adapter.version_axes().platform_build(),
        ) {
            bail!(
                "Для --dynamic=force файловой базы требуется точный измеренный профиль --platform=8.3.27.2214 или 8.5.1.1529"
            );
        }
        ibcmd_config_apply::portable::PublicationMode::DynamicHelp
    } else {
        ibcmd_config_apply::portable::PublicationMode::Exclusive
    };
    ibcmd_config_apply::file_apply::apply_with_mode(path, profile, name_allocation, mode)
}
