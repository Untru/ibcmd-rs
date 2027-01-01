//! Combine creation/staging with the own backend executors, retaining the
//! actual created target and profile in both success and refusal reports.

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};

use super::{
    CREATE, Common, apply, file_apply,
    parse::{ApplyRequest, CreateRequest, DynamicMode, ExclusivityMode, SessionTerminate},
    postgres_apply, write_json,
};
use crate::{
    cli::InfobaseConfigSourceVersion, infobase_create::InfobaseCreateReport,
    mssql_config_apply::BackupPolicy,
};

pub(super) fn preflight(common: &Common) -> Result<()> {
    ensure!(
        common.extension.is_none()
            && common.user.is_none()
            && common.password.is_none()
            && common.rac.is_none()
            && common.ras_endpoint.is_none()
            && common.cluster_id.is_none()
            && common.infobase_id.is_none()
            && common.sqlcmd.is_none(),
        "create --apply uses only the own local main-configuration executor; managed/remote and external SQL-tool options are unsupported"
    );
    if common.db_path.is_some() {
        ensure!(
            !common.request_db_pwd && common.db_pwd.is_none() && common.db_pwd_env.is_none(),
            "File create --apply cannot use database credentials"
        );
    }
    if let Some(platform) = common.platform {
        crate::platform::require_apply_profile(platform)?;
        ensure!(
            matches!(platform.release(), [8, 3, 27] | [8, 5, 1])
                || (common.db_path.is_some() && platform.release() == [8, 5, 4]),
            "create --apply profile is not represented for {platform}"
        );
    }
    Ok(())
}

/// Resolve the selected SQL target once before create. Subsequent settings
/// reads may supply credentials/format but cannot redirect creation to another
/// database; the actual create result binds the apply step as well.
pub(super) fn bind_sql_target(common: &mut Common) -> Result<()> {
    if common.db_path.is_some() {
        return Ok(());
    }
    let config = postgres_apply::resolve(common)?;
    if !crate::infobase::is_postgres(&config.dbms) {
        crate::infobase::ensure_mssql(&config.dbms)?;
    }
    common.dbms = Some(config.dbms);
    common.db_server = Some(config.db_server);
    common.db_name = Some(config.db_name);
    Ok(())
}

fn request_for_created(
    request: &CreateRequest,
    created: &InfobaseCreateReport,
) -> Result<ApplyRequest> {
    let mut common = request.common.clone();
    let file = created.dbms.eq_ignore_ascii_case("File");
    if file {
        ensure!(
            common.db_path.is_some(),
            "created File storage has no explicit original path"
        );
    } else {
        ensure!(
            common.db_path.is_none(),
            "created SQL storage conflicts with original File target"
        );
        if !crate::infobase::is_postgres(&created.dbms) {
            crate::infobase::ensure_mssql(&created.dbms)?;
        }
        if let Some(expected) = common.dbms.as_deref() {
            ensure!(
                crate::infobase::is_postgres(expected)
                    == crate::infobase::is_postgres(&created.dbms),
                "created SQL backend differs from requested backend"
            );
        }
        ensure!(
            !created.db_server.is_empty() && !created.db_name.is_empty(),
            "created SQL target is incomplete"
        );
        common.dbms = Some(created.dbms.clone());
        common.db_server = Some(created.db_server.clone());
        common.db_name = Some(created.db_name.clone());
    }
    // Keep the actual explicitly requested file path, including a custom
    // .1CD leaf. The create report's db_name is its containing directory.
    common.report = None;
    let (platform, version) = match created.ibparams_profile {
        "8.5.4" if common.db_path.is_some() => ("8.5.4", InfobaseConfigSourceVersion::V2_22),
        "8.5" => ("8.5.1", InfobaseConfigSourceVersion::V2_21),
        "8.3.27" => ("8.3.27", InfobaseConfigSourceVersion::V2_20),
        other => bail!("created storage profile {other} has no own apply executor"),
    };
    // The exact profile chosen by create/stage is retained; don't rediscover
    // a different default or reinterpret an explicit platform build.
    let expected = crate::platform::parse(platform)?;
    ensure!(
        common
            .platform
            .is_none_or(|named| named.release() == expected.release()),
        "declared target platform conflicts with actual created profile"
    );
    common.platform = Some(common.platform.unwrap_or(expected));
    if common.source_version.is_none() {
        common.source_version = Some(version);
    }
    Ok(ApplyRequest {
        common,
        expected_stage: None,
        force: request.force,
        dynamic: DynamicMode::Disable,
        session_terminate: SessionTerminate::Disable,
        session_terminate_message: None,
        exclusivity: ExclusivityMode::Sql,
        backup: BackupPolicy::None,
    })
}

fn execute(request: &CreateRequest, created: &InfobaseCreateReport) -> Result<Value> {
    use ibcmd_config_apply::snapshot::StageIdentity;
    let mut apply_request = request_for_created(request, created)?;
    let has_source = request.import_dir.is_some() || request.load_cf.is_some();
    let expected = if has_source {
        let identity = created
            .import
            .as_ref()
            .and_then(|stage| stage.expected_stage)
            .context("creation did not confirm its prepared configuration stage")?;
        ensure!(
            !identity.is_empty(),
            "creation prepared an empty configuration stage"
        );
        identity
    } else {
        ensure!(
            created.dbms.eq_ignore_ascii_case("File") && created.import.is_none(),
            "combined creation without a configuration source requires a blank File base"
        );
        StageIdentity::from_parts(std::iter::empty())?
    };
    apply_request.expected_stage = Some(expected);
    if created.dbms.eq_ignore_ascii_case("File") {
        let applied = file_apply::execute(&apply_request)?;
        ensure!(
            applied.nothing_to_apply != has_source,
            "created configuration application result differs from its preparation"
        );
        return Ok(serde_json::to_value(applied)?);
    }
    if crate::infobase::is_postgres(&created.dbms) {
        let applied = postgres_apply::execute_create(&apply_request.common, created, expected)?;
        ensure!(!applied.nothing_to_apply, "created stage was not applied");
        return Ok(serde_json::to_value(applied)?);
    }
    match apply::execute(&apply_request) {
        apply::Outcome::Applied(value) => Ok(serde_json::to_value(value)?),
        apply::Outcome::NothingToApply(_) => bail!("created stage was not applied"),
        apply::Outcome::Refused(message) | apply::Outcome::Failed(message) => bail!(message),
        apply::Outcome::Cancelled => bail!("exclusive initial application was cancelled"),
    }
}

pub(super) fn finish(request: &CreateRequest, created: InfobaseCreateReport) -> i32 {
    let result = execute(request, &created);
    finish_result(request, created, result)
}

fn finish_result(
    request: &CreateRequest,
    mut created: InfobaseCreateReport,
    result: Result<Value>,
) -> i32 {
    let report = request.common.report.as_deref();
    match result {
        Ok(applied) => {
            if let Some(stage) = &mut created.import {
                stage.warning = None;
            }
            CREATE.succeed(
                report,
                &json!({"operation": CREATE.command, "ok": true, "create": created, "apply": applied}),
            )
        }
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

#[cfg(test)]
mod tests {
    use super::super::parse::{Invocation, parse_infobase};
    use super::*;

    fn request(dbms: &str, platform: Option<&str>) -> CreateRequest {
        let mut args: Vec<std::ffi::OsString> = [
            "create",
            "--db-name=declared",
            "--db-server=declared-server",
            "--import=tree",
            "--apply",
            "--create-database",
        ]
        .into_iter()
        .map(Into::into)
        .collect();
        args.push(format!("--dbms={dbms}").into());
        if let Some(platform) = platform {
            args.push(format!("--platform={platform}").into());
        }
        let Ok(Invocation::Create(request)) = parse_infobase(&args) else {
            panic!("combined route not parsed")
        };
        request
    }

    fn created(dbms: &str, profile: &'static str) -> InfobaseCreateReport {
        InfobaseCreateReport {
            operation: "infobase create",
            backend: "synthetic",
            dbms: dbms.into(),
            db_server: "created-server".into(),
            db_name: "created-base".into(),
            locale: "en_US".into(),
            date_offset: 2000,
            database_created: true,
            tables_created: 18,
            ibparams_profile: profile,
            import: None,
        }
    }

    #[test]
    fn sql_apply_checks_the_build_before_creation_or_connection() {
        for dbms in ["MSSQLServer", "PostgreSQL"] {
            let common = request(dbms, Some("8.5.1.1621")).common;
            let release = request(dbms, Some("8.5.1")).common;
            let error = preflight(&common).unwrap_err();
            assert!(error.to_string().contains("8.5.1.1621"));
            preflight(&release).unwrap();
            if dbms == "PostgreSQL" {
                let error = postgres_apply::require_unmanaged_main(&common).unwrap_err();
                assert!(error.to_string().contains("8.5.1.1621"));
                postgres_apply::require_unmanaged_main(&release).unwrap();
            }
        }
    }

    #[test]
    fn sql_created_target_and_profile_are_bound_before_publication() {
        for dbms in ["MSSQLServer", "PostgreSQL"] {
            for (build, profile, version) in [
                ("8.3.27.2214", "8.3.27", InfobaseConfigSourceVersion::V2_20),
                ("8.5.1.1529", "8.5", InfobaseConfigSourceVersion::V2_21),
            ] {
                let request = request(dbms, Some(build));
                preflight(&request.common).unwrap();
                let bound = request_for_created(&request, &created(dbms, profile)).unwrap();
                assert_eq!(bound.common.dbms.as_deref(), Some(dbms));
                assert_eq!(bound.common.db_server.as_deref(), Some("created-server"));
                assert_eq!(bound.common.db_name.as_deref(), Some("created-base"));
                assert_eq!(bound.common.platform, request.common.platform);
                assert_eq!(bound.common.source_version, Some(version));
                assert_eq!(bound.dynamic, DynamicMode::Disable);
                assert_eq!(bound.session_terminate, SessionTerminate::Disable);
                assert_eq!(bound.exclusivity, ExclusivityMode::Sql);
                assert!(bound.common.report.is_none());
                let other = if profile == "8.5" { "8.3.27" } else { "8.5" };
                assert!(request_for_created(&request, &created(dbms, other)).is_err());
            }
        }
        let unnamed = request("MSSQLServer", None);
        let actual = request_for_created(&unnamed, &created("MSSQLServer", "8.5")).unwrap();
        assert_eq!(actual.common.platform.unwrap().release(), [8, 5, 1]);
        assert!(request_for_created(&unnamed, &created("PostgreSQL", "8.5")).is_err());
    }

    #[test]
    fn managed_and_legacy_sql_tool_options_refuse_before_create() {
        let mut request = request("MSSQLServer", Some("8.5.1.1529"));
        request.common.user = Some("unsupported managed user".into());
        assert!(preflight(&request.common).is_err());
        request.common.user = None;
        request.common.rac = Some("not-started.exe".into());
        assert!(preflight(&request.common).is_err());
        request.common.rac = None;
        request.common.sqlcmd = Some("not-started.exe".into());
        assert!(preflight(&request.common).is_err());
    }

    #[test]
    fn bind_sql_target_pins_resolved_server_and_database_before_create() {
        for dbms in ["MSSQLServer", "PostgreSQL"] {
            let mut request = request(dbms, Some("8.3.27.2214"));
            request.common.db_user = Some("synthetic".into());
            request.common.db_pwd = Some("synthetic".into());
            if dbms == "PostgreSQL" {
                request.common.db_server = Some("127.0.0.1:5432".into());
            }
            let server = request.common.db_server.clone();
            bind_sql_target(&mut request.common).unwrap();
            assert_eq!(request.common.dbms.as_deref(), Some(dbms));
            assert_eq!(request.common.db_name.as_deref(), Some("declared"));
            assert_eq!(request.common.db_server, server);
        }
    }

    #[test]
    fn review_binding_combined_file_refuses_lost_or_replaced_stage() {
        use std::{fs, path::Path};

        struct Scratch(std::path::PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let dir = Scratch(std::env::temp_dir().join(format!(
            "ibcmd-create-expected-stage-{}",
            uuid::Uuid::new_v4()
        )));
        fs::create_dir(&dir.0).unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase");
        for (platform, source) in [
            ("8.3.27.2214", "empty-xml-8.3.27"),
            ("8.5.1.1529", "empty-xml-8.5.1"),
        ] {
            let mut args: Vec<std::ffi::OsString> = [
                "create",
                "--apply",
                "--create-database",
                "--locale=en_US",
                "--no-verify",
            ]
            .into_iter()
            .map(Into::into)
            .collect();
            args.push(format!("--platform={platform}").into());
            args.push(format!("--import={}", fixture.join(source).display()).into());
            for fault in ["none", "lost", "changed-attributes", "changed-bytes"] {
                let file = dir.0.join(format!("{platform}-{fault}.1CD"));
                let mut args = args.clone();
                args.push(format!("--db-path={}", file.display()).into());
                let Ok(Invocation::Create(request)) = parse_infobase(&args) else {
                    panic!("combined File route not parsed")
                };
                let created =
                    crate::infobase_create::create_infobase(&super::super::create_args(&request))
                        .unwrap();
                if fault != "none" {
                    let mut reader = ibcmd_filedb::FileDb::open(&file).unwrap();
                    let mut rows = reader.config_rows("CONFIGSAVE").unwrap();
                    drop(reader);
                    if fault == "lost" {
                        rows.clear();
                    } else if fault == "changed-attributes" {
                        // Keep the same versions row and physical name, and
                        // change a physical part attribute. Its source
                        // generation alone cannot identify the staged input.
                        let row = rows
                            .iter_mut()
                            .find(|row| row.file_name == "deleted")
                            .unwrap();
                        row.attributes ^= 1;
                    } else {
                        use std::io::Write;
                        // Even independently equivalent compressed content
                        // is not the prepared physical row. Leave the versions
                        // generation and every logical name unchanged.
                        let row = rows
                            .iter_mut()
                            .find(|row| row.file_name == "deleted")
                            .unwrap();
                        let plain = ibcmd_restructure::configuration_service::inflate_complete_row(
                            &row.binary,
                        )
                        .unwrap();
                        let mut deflate = flate2::write::DeflateEncoder::new(
                            Vec::new(),
                            flate2::Compression::none(),
                        );
                        deflate.write_all(&plain).unwrap();
                        let packed = deflate.finish().unwrap();
                        assert_ne!(packed, row.binary);
                        row.data_size = packed.len() as u64;
                        row.binary = packed;
                    }
                    ibcmd_filedb::replace_config_table(&file, "CONFIGSAVE", &rows).unwrap();
                }
                let before = fs::read(&file).unwrap();
                let backup = fs::read(ibcmd_filedb::backup_file(&file)).unwrap();
                let result = execute(&request, &created);
                if fault == "none" {
                    assert_eq!(result.unwrap()["nothing_to_apply"], false);
                    let mut reader = ibcmd_filedb::FileDb::open(&file).unwrap();
                    assert!(reader.config_rows("CONFIGSAVE").unwrap().is_empty());
                    assert!(!reader.config_rows("CONFIG").unwrap().is_empty());
                } else {
                    let error = result.expect_err("changed preparation must be refused");
                    assert!(
                        error
                            .to_string()
                            .contains("created stage no longer matches"),
                        "{platform} {fault}: {error:#}"
                    );
                    assert_eq!(fs::read(&file).unwrap(), before);
                    assert_eq!(fs::read(ibcmd_filedb::backup_file(&file)).unwrap(), backup);
                }
            }
        }
    }

    #[test]
    fn blank_combined_file_creation_remains_an_intentional_noop() {
        struct Scratch(std::path::PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let dir = Scratch(
            std::env::temp_dir().join(format!("ibcmd-blank-create-apply-{}", uuid::Uuid::new_v4())),
        );
        let args = [
            "create".into(),
            "--apply".into(),
            "--create-database".into(),
            "--platform=8.3.27.2214".into(),
            format!("--db-path={}", dir.0.display()).into(),
        ];
        let Ok(Invocation::Create(request)) = parse_infobase(&args) else {
            panic!("blank File create not parsed")
        };
        let created =
            crate::infobase_create::create_infobase(&super::super::create_args(&request)).unwrap();
        let data = ibcmd_filedb::data_file(&dir.0);
        let before = std::fs::read(&data).unwrap();
        assert_eq!(
            execute(&request, &created).unwrap()["nothing_to_apply"],
            true
        );
        assert_eq!(std::fs::read(data).unwrap(), before);
    }

    #[test]
    fn sql_creation_report_retains_created_target_on_apply_failure() {
        struct Scratch(std::path::PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.0);
            }
        }
        let output = Scratch(std::env::temp_dir().join(format!(
            "ibcmd-create-apply-report-{}.json",
            uuid::Uuid::new_v4()
        )));
        let mut request = request("MSSQLServer", Some("8.3.27.2214"));
        request.common.report = Some(output.0.clone());
        let code = finish_result(
            &request,
            created("MSSQLServer", "8.3.27"),
            Err(anyhow::anyhow!("synthetic apply refusal")),
        );
        assert_eq!(code, super::super::EXIT_FAILED);
        let report: Value = serde_json::from_slice(&std::fs::read(&output.0).unwrap()).unwrap();
        assert_eq!(report["ok"], false);
        assert_eq!(report["create"]["database_created"], true);
        assert_eq!(report["create"]["db_name"], "created-base");
        assert_eq!(report["apply"]["ok"], false);
        assert!(
            report["apply"]["error"]
                .as_str()
                .unwrap()
                .contains("synthetic apply refusal")
        );
        let code = finish_result(
            &request,
            created("MSSQLServer", "8.3.27"),
            Ok(json!({"executed": true})),
        );
        assert_eq!(code, 0);
        let report: Value = serde_json::from_slice(&std::fs::read(&output.0).unwrap()).unwrap();
        assert_eq!(report["ok"], true);
        assert_eq!(report["create"]["db_name"], "created-base");
        assert_eq!(report["apply"]["executed"], true);
    }
}
