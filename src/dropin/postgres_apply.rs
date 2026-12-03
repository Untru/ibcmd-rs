//! PostgreSQL publication through the own typed planner and transaction adapter.
use anyhow::{Result, ensure};
use ibcmd_config_apply::postgres_apply::{self, Options, Report};
use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};

use super::{APPLY, ApplyRequest, Common, parse::DynamicMode, read_requested_password, write_json};
use crate::cli::InfobaseConfigSourceVersion;
use crate::infobase::{ConnectionConfig, ConnectionRequest, PlatformNeed, resolve_connection};
use crate::mssql_config_apply::BackupPolicy;
use crate::sql::postgres::PgClient;

fn resolve(common: &Common) -> Result<ConnectionConfig> {
    resolve_connection(ConnectionRequest {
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
        db_pwd_env: common.db_pwd_env.as_deref().unwrap_or("IBCMD_DB_PSW"),
        need: PlatformNeed::Given,
    })
}

/// Include a PostgreSQL backend supplied through settings in the route.
pub(super) fn requested(common: &Common) -> bool {
    super::is_postgres(common)
        || (common.db_path.is_none()
            && resolve(common).is_ok_and(|c| c.dbms.eq_ignore_ascii_case("PostgreSQL")))
}

pub(super) fn run(mut request: ApplyRequest) -> i32 {
    APPLY.start();
    let report = request.common.report.clone();
    if let Err(message) = read_requested_password(&mut request.common) {
        return APPLY.fail_with(&message, report.as_deref());
    }
    if request.common.extension.is_some() {
        return APPLY.refuse_with(
            "PostgreSQL apply расширения ещё не реализован",
            report.as_deref(),
        );
    }
    if matches!(request.backup, BackupPolicy::File(_)) {
        return APPLY.refuse_with("PostgreSQL --recovery-backup не создаёт SQL Server BACKUP; точные исходные данные собственного apply сохраняются в --data/config-apply-recovery", report.as_deref());
    }
    match execute(&request) {
        Ok(applied) => {
            for warning in &applied.warnings {
                eprintln!("[WARN] {warning}");
            }
            for state in &applied.preserved_platform_state {
                eprintln!("[INFO] {state}");
            }
            let file = serde_json::json!({"operation": APPLY.command, "ok":true,
                "nothing_to_apply":applied.nothing_to_apply, "apply":applied});
            if applied.nothing_to_apply {
                if let Some(path) = report.as_deref()
                    && let Err(error) = write_json(path, &file)
                {
                    return APPLY.fail_with(&format!("{error:#}"), None);
                }
                println!("[INFO] Обновление конфигурации базы данных не требуется");
                0
            } else {
                APPLY.succeed(report.as_deref(), &file)
            }
        }
        Err(error) => APPLY.fail_with(&format!("{error:#}"), report.as_deref()),
    }
}

pub(super) fn execute(request: &ApplyRequest) -> Result<Report> {
    let config = resolve(&request.common)?;
    let target = config
        .postgres()?
        .ok_or_else(|| anyhow::anyhow!("PostgreSQL backend required"))?;
    if let Some(platform) = request.common.platform {
        ensure!(
            matches!(platform.release(), [8, 3, 27] | [8, 5, 1]),
            "PostgreSQL apply profile is not represented for {platform}"
        );
    }
    let profile = match config.legacy_source_version()? {
        InfobaseConfigSourceVersion::V2_20 => BootstrapProfile::Platform83,
        InfobaseConfigSourceVersion::V2_21 => BootstrapProfile::Platform85,
    };
    let root = request
        .common
        .data
        .clone()
        .unwrap_or_else(|| std::env::temp_dir().join("ibcmd-rs"));
    let name_allocation = super::apply::portable_name_allocation(
        request.common.platform,
        config.legacy_adapter.version_axes().platform_build(),
    );
    let mode = if request.dynamic == DynamicMode::Force {
        ensure!(
            super::apply::portable_dynamic_help_supported(
                request.common.platform,
                config.legacy_adapter.version_axes().platform_build()
            ),
            "Для PostgreSQL --dynamic=force требуется точный измеренный профиль --platform=8.3.27.2214 или 8.5.1.1529"
        );
        ibcmd_config_apply::portable::PublicationMode::DynamicHelp
    } else {
        ibcmd_config_apply::portable::PublicationMode::Exclusive
    };
    postgres_apply::apply_with_mode(
        &PgClient::new(target),
        &Options {
            bootstrap: BootstrapOptions {
                profile,
                ..Default::default()
            },
            recovery_root: root.join("config-apply-recovery"),
            rehearse: false,
        },
        name_allocation,
        mode,
    )
}
