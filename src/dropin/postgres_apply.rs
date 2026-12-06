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
        ensure!(
            matches!(platform.release(), [8, 3, 27] | [8, 5, 1]),
            "PostgreSQL apply profile is not represented for {platform}"
        );
    }
    Ok(())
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
    if let Err(error) = require_unmanaged_main(&request.common) {
        return APPLY.refuse_with(&format!("{error:#}"), report.as_deref());
    }
    if request.dynamic == DynamicMode::Force {
        return APPLY.refuse_with("PostgreSQL --dynamic=force ещё не реализован; для монопольного применения используйте --dynamic=disable", report.as_deref());
    }
    if request.session_terminate != SessionTerminate::Disable
        || request.session_terminate_message.is_some()
    {
        return APPLY.refuse_with("PostgreSQL apply использует собственные монопольные блокировки; завершение чужих сеансов не поддерживается", report.as_deref());
    }
    if matches!(request.backup, BackupPolicy::File(_)) {
        return APPLY.refuse_with("PostgreSQL --recovery-backup не создаёт SQL Server BACKUP; точные исходные данные собственного apply сохраняются в --data/config-apply-recovery", report.as_deref());
    }
    match execute(&request) {
        Ok(applied) => {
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
    execute_common(&request.common, None)
}

pub(super) fn execute_create(
    common: &Common,
    created: &crate::infobase_create::InfobaseCreateReport,
) -> Result<Report> {
    let profile = match created.ibparams_profile {
        "8.3.27" => BootstrapProfile::Platform83,
        "8.5" => BootstrapProfile::Platform85,
        other => anyhow::bail!("unknown PostgreSQL created profile {other}"),
    };
    execute_common(common, Some(profile))
}

fn named_profile(common: &Common, config: &ConnectionConfig) -> Result<Option<BootstrapProfile>> {
    let named = common.platform.or(config
        .legacy_adapter
        .version_axes()
        .platform_build()
        .map(|build| crate::platform::parse(&build.to_string()))
        .transpose()?);
    named
        .map(|platform| match platform.release() {
            [8, 3, 27] => Ok(BootstrapProfile::Platform83),
            [8, 5, 1] => Ok(BootstrapProfile::Platform85),
            _ => anyhow::bail!("PostgreSQL apply profile is not represented for {platform}"),
        })
        .transpose()
}

fn execute_common(common: &Common, created_profile: Option<BootstrapProfile>) -> Result<Report> {
    let config = resolve(common)?;
    let target = config
        .postgres()?
        .ok_or_else(|| anyhow::anyhow!("PostgreSQL backend required"))?;
    let named_profile = named_profile(common, &config)?;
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
    postgres_apply::apply(
        &PgClient::new(target),
        &Options {
            bootstrap: profile.map(|profile| BootstrapOptions {
                profile,
                ..Default::default()
            }),
            recovery_root: root.join("config-apply-recovery"),
            rehearse: false,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::InfobaseConfigSourceVersion;

    #[test]
    fn only_named_platform_selects_postgres_physical_publication_profile() {
        let mut common = Common {
            dbms: Some("PostgreSQL".into()),
            db_server: Some("127.0.0.1:1".into()),
            db_name: Some("synthetic".into()),
            db_user: Some("synthetic".into()),
            db_pwd: Some("synthetic".into()),
            ..Default::default()
        };
        assert_eq!(
            named_profile(&common, &resolve(&common).unwrap()).unwrap(),
            None
        );
        common.source_version = Some(InfobaseConfigSourceVersion::V2_20);
        assert_eq!(
            named_profile(&common, &resolve(&common).unwrap()).unwrap(),
            None
        );
        common.source_version = Some(InfobaseConfigSourceVersion::V2_21);
        assert_eq!(
            named_profile(&common, &resolve(&common).unwrap()).unwrap(),
            None
        );
        for (build, expected) in [
            ("8.3.27.2214", BootstrapProfile::Platform83),
            ("8.5.1.1529", BootstrapProfile::Platform85),
        ] {
            common.platform = Some(crate::platform::parse(build).unwrap());
            assert_eq!(
                named_profile(&common, &resolve(&common).unwrap()).unwrap(),
                Some(expected)
            );
        }
    }
}
