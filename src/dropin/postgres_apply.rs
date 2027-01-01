//! PostgreSQL publication through the own typed planner and transaction adapter.
use anyhow::{Result, ensure};
use ibcmd_config_apply::postgres_apply::{self, Options, Report};
use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};

use super::{
    APPLY, ApplyRequest, Common,
    parse::{DynamicMode, SessionTerminate},
    read_requested_password, write_json,
};
use crate::infobase::{ConnectionConfig, ConnectionRequest, PlatformNeed, resolve_connection};
use crate::mssql_config_apply::BackupPolicy;
use crate::sql::postgres::PgClient;

pub(super) fn resolve(common: &Common) -> Result<ConnectionConfig> {
    resolve_for(common, PlatformNeed::Given)
}

fn resolve_for(common: &Common, need: PlatformNeed<'_>) -> Result<ConnectionConfig> {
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
        need,
    })
}

/// Include a PostgreSQL backend supplied through settings in the route.
pub(super) fn requested(common: &Common) -> bool {
    super::is_postgres(common)
        || (common.db_path.is_none()
            && resolve(common).is_ok_and(|c| c.dbms.eq_ignore_ascii_case("PostgreSQL")))
}

pub(super) fn require_unmanaged_main(common: &Common) -> Result<()> {
    ensure!(
        common.extension.is_none()
            && common.user.is_none()
            && common.password.is_none()
            && common.rac.is_none()
            && common.ras_endpoint.is_none()
            && common.cluster_id.is_none()
            && common.infobase_id.is_none(),
        "PostgreSQL apply поддерживает только основную конфигурацию через прямое разрешённое подключение к СУБД; параметры входа в информационную базу и управляемого сеанса не реализованы"
    );
    if let Some(platform) = common.platform {
        crate::platform::require_apply_profile(platform)?;
        ensure!(
            matches!(platform.release(), [8, 3, 27] | [8, 5, 1]),
            "PostgreSQL apply profile is not represented for {platform}"
        );
    }
    Ok(())
}

pub(super) fn require_supported_options(request: &ApplyRequest) -> Result<()> {
    ensure!(
        request.session_terminate == SessionTerminate::Disable
            && request.session_terminate_message.is_none(),
        "PostgreSQL apply использует собственные монопольные блокировки; завершение чужих сеансов не поддерживается"
    );
    ensure!(
        !matches!(request.backup, BackupPolicy::File(_)),
        "PostgreSQL --recovery-backup не создаёт SQL Server BACKUP; точные исходные данные собственного apply сохраняются в --data/config-apply-recovery"
    );
    Ok(())
}

pub(super) fn run(mut request: ApplyRequest) -> i32 {
    APPLY.start();
    let report = request.common.report.clone();
    if let Err(message) = read_requested_password(&mut request.common) {
        return APPLY.fail_with(&message, report.as_deref());
    }
    if let Err(error) = require_supported_options(&request) {
        return APPLY.refuse_with(&format!("{error:#}"), report.as_deref());
    }
    if request.common.extension.is_some() {
        use super::extension_bundle_import::activation;
        if let Err(error) = activation::require_direct_postgres(&request.common) {
            return APPLY.refuse_with(&format!("{error:#}"), report.as_deref());
        }
        return activation::run_cli(&request, true);
    }
    if let Err(error) = require_unmanaged_main(&request.common) {
        return APPLY.refuse_with(&format!("{error:#}"), report.as_deref());
    }
    if request.dynamic == DynamicMode::Force {
        return APPLY.refuse_with("PostgreSQL --dynamic=force ещё не реализован; для монопольного применения используйте --dynamic=disable", report.as_deref());
    }
    match execute(&request) {
        Ok(applied) => {
            for warning in &applied.warnings {
                eprintln!("[WARN] {warning}");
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

fn execute(request: &ApplyRequest) -> Result<Report> {
    execute_common(&request.common, None, request.expected_stage)
}

pub(super) fn execute_create(
    common: &Common,
    created: &crate::infobase_create::InfobaseCreateReport,
    expected_stage: ibcmd_config_apply::snapshot::StageIdentity,
) -> Result<Report> {
    let profile = match created.ibparams_profile {
        "8.3.27" => BootstrapProfile::Platform83,
        "8.5" => BootstrapProfile::Platform85,
        other => anyhow::bail!("unknown PostgreSQL created profile {other}"),
    };
    execute_common(common, Some(profile), Some(expected_stage))
}

fn execute_common(
    common: &Common,
    created_profile: Option<BootstrapProfile>,
    expected_stage: Option<ibcmd_config_apply::snapshot::StageIdentity>,
) -> Result<Report> {
    let config = resolve_for(common, PlatformNeed::Apply)?;
    let target = config
        .postgres()?
        .ok_or_else(|| anyhow::anyhow!("PostgreSQL backend required"))?;
    let (named_profile, structural_build, platform) =
        super::first_profile::for_existing_file(common, &config)?;
    if let Some(created) = created_profile {
        ensure!(
            named_profile.is_none_or(|named| named == created),
            "created PostgreSQL target platform differs from its named profile"
        );
    }
    // A supplied XML-only dialect, a compatibility mode, and a default XML
    // selector cannot identify 8.3 versus 8.5 physical publication.
    let profile = created_profile.or(named_profile);
    let root = common
        .data
        .clone()
        .unwrap_or_else(|| std::env::temp_dir().join("ibcmd-rs"));
    postgres_apply::apply_with_target(
        &PgClient::new(target),
        &Options {
            bootstrap: profile.map(|profile| BootstrapOptions {
                profile,
                ..Default::default()
            }),
            recovery_root: root.join("config-apply-recovery"),
            rehearse: false,
        },
        expected_stage,
        structural_build,
        platform,
    )
}
