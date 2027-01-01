//! The drop-in command line, run as a process: every native mode and
//! command either served or refused by name, in Russian, without a panic and
//! without any database (the cases here fail before a connection would be
//! opened). Exit codes as the platform's: 2 for a malformed line, -1 (255 on
//! POSIX) for a failed operation; 1 for what ibcmd-rs does not serve.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use ibcmd_rs::dropin::parse::{NodeKind, OTHER_MODES, command_paths};

fn run(args: &[&str]) -> Output {
    run_with_stdin(args, None)
}

fn file_export_tree(path: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    walkdir::WalkDir::new(path)
        .into_iter()
        .map(Result::unwrap)
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| {
            (
                entry.path().strip_prefix(path).unwrap().to_owned(),
                fs::read(entry.path()).unwrap(),
            )
        })
        .collect()
}

#[test]
fn config_import_out_builds_selected_external_packages_on_both_profiles() {
    let scratch = TempDir::new("external-import-out");
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (profile, dialect, suffix, original, option) in [
        (
            "8.3.27.2214",
            "2.20",
            "epf",
            "tests/fixtures/external/test_processor/input.epf",
            "--out",
        ),
        (
            "8.3.27.2214",
            "2.20",
            "erf",
            "tests/fixtures/external/test_report/input.erf",
            "-o",
        ),
        (
            "8.5.1.1529",
            "2.21",
            "epf",
            "src/load/seeds/processor-8.5.1.1150.epf",
            "-o",
        ),
        (
            "8.5.1.1529",
            "2.21",
            "erf",
            "src/load/seeds/report-8.5.1.1150.erf",
            "--out",
        ),
    ] {
        let tag = format!("{profile}-{suffix}");
        let original = repo.join(original);
        let original_bytes = fs::read(&original).unwrap();
        let tree = scratch.path().join(format!("source-{tag}"));
        let actual = scratch.path().join(format!("actual-{tag}"));
        let context = scratch.path().join(format!("context-{tag}"));
        let absent_data = scratch.path().join(format!("absent-data-{tag}"));
        let report = scratch.path().join(format!("report-{tag}.json"));
        fs::create_dir(&context).unwrap();
        fs::write(context.join("1Cv8.1CD"), b"context sentinel").unwrap();
        let exported = run(&[
            "cf",
            "export",
            original.to_str().unwrap(),
            tree.to_str().unwrap(),
            "--source-version",
            dialect,
        ]);
        assert!(exported.status.success(), "{}", text(&exported.stderr));
        let expected = file_export_tree(&tree);
        let roots = expected
            .keys()
            .filter(|path| path.components().count() == 1)
            .collect::<Vec<_>>();
        assert_eq!(roots.len(), 1);
        let root = tree.join(roots[0]);
        assert_eq!(root.extension().unwrap(), "xml");
        let sibling = tree.join("unrelated.txt");
        fs::write(&sibling, b"not part of the selected package").unwrap();
        let output = tree.join(format!("built.{suffix}"));
        let args = [
            "infobase",
            "config",
            "import",
            option,
            output.to_str().unwrap(),
            "--platform",
            profile,
            "--db-path",
            context.to_str().unwrap(),
            "--data",
            absent_data.to_str().unwrap(),
            "--report",
            report.to_str().unwrap(),
            root.to_str().unwrap(),
        ];
        let result = run(&args);
        assert!(
            result.status.success(),
            "{}\n{}",
            text(&result.stdout),
            text(&result.stderr)
        );
        let result = run(&[
            "cf",
            "export",
            output.to_str().unwrap(),
            actual.to_str().unwrap(),
            "--source-version",
            dialect,
        ]);
        assert!(result.status.success(), "{}", text(&result.stderr));
        assert_eq!(file_export_tree(&actual), expected);
        assert_eq!(fs::read(&original).unwrap(), original_bytes);
        let mut retained = file_export_tree(&tree);
        retained
            .remove(Path::new(&format!("built.{suffix}")))
            .unwrap();
        assert_eq!(
            retained.remove(Path::new("unrelated.txt")).unwrap(),
            b"not part of the selected package"
        );
        assert_eq!(retained, expected);
        assert_eq!(
            fs::read(context.join("1Cv8.1CD")).unwrap(),
            b"context sentinel"
        );
        assert!(!absent_data.exists());
        let receipt: serde_json::Value =
            serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
        assert_eq!(
            receipt["source_files"].as_u64(),
            Some(expected.len() as u64)
        );
        assert_eq!(
            receipt["bytes_written"].as_u64(),
            Some(fs::metadata(&output).unwrap().len())
        );
        let committed = fs::read(&output).unwrap();
        let repeat = run(&[
            "infobase",
            "config",
            "import",
            "--out",
            output.to_str().unwrap(),
            "--platform",
            profile,
            root.to_str().unwrap(),
        ]);
        assert!(!repeat.status.success());
        assert_eq!(fs::read(&output).unwrap(), committed);
        let wrong = tree.join(if suffix == "epf" {
            "wrong.erf"
        } else {
            "wrong.epf"
        });
        let mismatch = run(&[
            "infobase",
            "config",
            "import",
            "--out",
            wrong.to_str().unwrap(),
            "--platform",
            profile,
            root.to_str().unwrap(),
        ]);
        assert!(!mismatch.status.success());
        assert!(!wrong.exists());
    }
}

#[test]
fn config_import_out_external_uses_only_requested_private_scratch() {
    let scratch = TempDir::new("external-import-requested-temp");
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let original = repo.join("tests/fixtures/external/test_processor/input.epf");
    let source = scratch.path().join("source");
    let result = run(&[
        "cf",
        "export",
        original.to_str().unwrap(),
        source.to_str().unwrap(),
    ]);
    assert!(result.status.success(), "{}", text(&result.stderr));
    let root = source.join("ТестОбработка.xml");
    let before = file_export_tree(&source);
    let requested = scratch.path().join("requested");
    fs::create_dir(&requested).unwrap();
    let sentinel = requested.join("unrelated.txt");
    fs::write(&sentinel, b"retained directory content").unwrap();
    let unrelated = file_export_tree(&requested);
    // The OS default is deliberately unusable. This proves that an explicit
    // --temp is propagated rather than merely cleaned up elsewhere later.
    let default = scratch.path().join("absent-default");
    let output = scratch.path().join("rebuilt.epf");
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["infobase", "config", "import", "--out"])
            .arg(&output)
            .arg("--temp")
            .arg(&requested)
            .arg(&root)
            .env("PATH", "")
            .env("TEMP", &default)
            .env("TMP", &default)
            .env("TMPDIR", &default)
            .output()
            .unwrap()
    };
    let result = build();
    assert!(
        result.status.success(),
        "{}\n{}",
        text(&result.stdout),
        text(&result.stderr)
    );
    assert!(output.is_file());
    assert_eq!(file_export_tree(&source), before);
    assert!(!default.exists());
    assert_eq!(file_export_tree(&requested), unrelated);
    assert_eq!(fs::read_dir(&requested).unwrap().count(), 1);
    fs::remove_file(&output).unwrap();

    let extra = source.join("ТестОбработка/unconsumed.bin");
    fs::write(&extra, b"not represented in the external package").unwrap();
    let augmented = file_export_tree(&source);
    let result = build();
    assert!(!result.status.success());
    assert!(!output.exists());
    assert!(!default.exists());
    assert_eq!(file_export_tree(&source), augmented);
    assert_eq!(file_export_tree(&requested), unrelated);
    assert_eq!(fs::read_dir(&requested).unwrap().count(), 1);
}

#[test]
fn config_import_out_refuses_unsafe_external_source_and_context() {
    let scratch = TempDir::new("external-import-out-refusal");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/external/test_processor/expected");
    let source = scratch.path().join("source");
    for (relative, bytes) in file_export_tree(&fixture) {
        let path = source.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    let root = source.join("ТестОбработка.xml");
    let companion = source.join("ТестОбработка");
    let output = scratch.path().join("out.epf");
    let in_source = companion.join("in-source.epf");
    let report_in_source = companion.join("report.json");
    let before = file_export_tree(&source);
    for (destination, argument, flags) in [
        (&output, &source, vec![]),
        (&output, &root, vec!["--platform", "8.5.1.1529"]),
        (&output, &root, vec!["--dbms=MSSQLServer"]),
        (&output, &root, vec!["--no-verify"]),
        (
            &output,
            &root,
            vec!["--report", report_in_source.to_str().unwrap()],
        ),
        (&output, &root, vec!["--temp", companion.to_str().unwrap()]),
        (&in_source, &root, vec![]),
    ] {
        let mut args = vec![
            "infobase",
            "config",
            "import",
            "--out",
            destination.to_str().unwrap(),
        ];
        args.extend(flags);
        args.push(argument.to_str().unwrap());
        let result = run(&args);
        assert!(!result.status.success(), "{args:?}");
        assert!(!output.exists() && !in_source.exists() && !report_in_source.exists());
        assert_eq!(file_export_tree(&source), before);
    }
    let extra = companion.join("unconsumed.bin");
    fs::write(&extra, b"not an authored external source body").unwrap();
    let augmented = file_export_tree(&source);
    let result = run(&[
        "infobase",
        "config",
        "import",
        "--out",
        output.to_str().unwrap(),
        root.to_str().unwrap(),
    ]);
    assert!(!result.status.success(), "{}", text(&result.stdout));
    assert!(!output.exists());
    assert_eq!(file_export_tree(&source), augmented);
}

#[test]
fn config_import_out_builds_local_extensions_on_both_profiles() {
    use sha2::{Digest, Sha256};

    let scratch = TempDir::new("standalone-cfe-import-out");
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (profile, legacy_fixture, modern, option) in [
        ("8.3.27.2214", "native-8.3.27", false, "--out"),
        ("8.5.1.1529", "native-8.5.1", true, "-o"),
    ] {
        // Two immutable native empty XML trees plus an own-module authored
        // variant on each dialect. The clean-room module fixture only needs
        // a maintained Version; its original native files stay unchanged.
        for rich in [false, true] {
            let tag = format!("{profile}-{rich}");
            let source = scratch.path().join(format!("source-{tag}"));
            let reference = repo
                .join("tests/fixtures/native-evidence/extension-empty")
                .join(legacy_fixture);
            if !rich {
                fs::create_dir_all(source.join("Languages")).unwrap();
                fs::copy(
                    reference.join("Configuration.xml"),
                    source.join("Configuration.xml"),
                )
                .unwrap();
                fs::copy(
                    reference.join("Language.xml"),
                    source.join("Languages/Русский.xml"),
                )
                .unwrap();
            } else {
                let reference = repo.join(if modern {
                    "tests/fixtures/external/v85_extension/test_extension"
                } else {
                    "tests/fixtures/external/test_extension/expected"
                });
                for (relative, mut bytes) in file_export_tree(&reference) {
                    if relative == Path::new("Configuration.xml") {
                        let xml = String::from_utf8(bytes).unwrap();
                        assert!(xml.contains("<Version/>"));
                        bytes = xml
                            .replace("<Version/>", "<Version>1.0.0.1</Version>")
                            .into_bytes();
                    }
                    let target = source.join(relative);
                    fs::create_dir_all(target.parent().unwrap()).unwrap();
                    fs::write(target, bytes).unwrap();
                }
            }
            let before = file_export_tree(&source);
            let mut expected = before.clone();
            expected.remove(Path::new("ConfigDumpInfo.xml"));
            let output = scratch.path().join(format!("{tag}.cfe"));
            let rendered = scratch.path().join(format!("rendered-{tag}"));
            let report = scratch.path().join(format!("report-{tag}.json"));
            let temp = scratch.path().join(format!("temp-{tag}"));
            fs::create_dir(&temp).unwrap();
            fs::write(temp.join("sentinel"), b"unrelated").unwrap();
            let default = scratch.path().join(format!("absent-default-{tag}"));
            let context = scratch.path().join(format!("context-{tag}"));
            fs::create_dir(&context).unwrap();
            fs::write(context.join("1Cv8.1CD"), b"not an infobase").unwrap();
            let data = scratch.path().join(format!("absent-data-{tag}"));
            let argument = if rich {
                source.join("Configuration.xml")
            } else {
                source.clone()
            };
            let compile = || {
                Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
                    .args(["infobase", "config", "import", option])
                    .arg(&output)
                    .args(["--platform", profile, "--db-path"])
                    .arg(&context)
                    .arg("--data")
                    .arg(&data)
                    .arg("--temp")
                    .arg(&temp)
                    .arg("--report")
                    .arg(&report)
                    .arg(&argument)
                    .env("PATH", "")
                    .env("TEMP", &default)
                    .env("TMP", &default)
                    .env("TMPDIR", &default)
                    .output()
                    .unwrap()
            };
            let result = compile();
            assert!(
                result.status.success(),
                "{tag}: {}\n{}",
                text(&result.stdout),
                text(&result.stderr)
            );
            let export = run(&[
                "cf",
                "export",
                output.to_str().unwrap(),
                rendered.to_str().unwrap(),
                "--platform",
                profile,
            ]);
            assert!(export.status.success(), "{tag}: {}", text(&export.stderr));
            assert_eq!(file_export_tree(&rendered), expected, "{tag}");
            let receipt: serde_json::Value =
                serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
            assert_eq!(
                receipt["source_files"].as_u64(),
                Some(expected.len() as u64)
            );
            assert_eq!(
                receipt["identical_files"].as_u64(),
                Some(expected.len() as u64)
            );
            assert_eq!(
                receipt["bytes_written"].as_u64(),
                Some(fs::metadata(&output).unwrap().len())
            );
            let prior = fs::read(&output).unwrap();
            println!(
                "{tag}: {} complete source files, {} bytes, Configuration.xml SHA256 {:x}, CFE SHA256 {:x}",
                expected.len(),
                expected.values().map(Vec::len).sum::<usize>(),
                Sha256::digest(&expected[Path::new("Configuration.xml")]),
                Sha256::digest(&prior),
            );
            let prior_report = fs::read(&report).unwrap();
            assert!(!compile().status.success());
            assert_eq!(fs::read(&output).unwrap(), prior);
            assert_eq!(fs::read(&report).unwrap(), prior_report);
            assert_eq!(file_export_tree(&source), before);
            assert_eq!(
                fs::read(context.join("1Cv8.1CD")).unwrap(),
                b"not an infobase"
            );
            assert!(!data.exists() && !default.exists());
            assert_eq!(fs::read_dir(&temp).unwrap().count(), 1);
            assert_eq!(fs::read(temp.join("sentinel")).unwrap(), b"unrelated");
        }
    }
}

#[test]
fn config_import_out_cfe_reports_one_warning_for_a_form_with_two_losses() {
    let scratch = TempDir::new("cfe-handler-report");
    let source = scratch.path().join("source");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/external/v85_extension/v85_form");
    let form = "CommonForms/ТестРасширение_Форма85/Ext/Form.xml";
    for (relative, mut bytes) in file_export_tree(&fixture) {
        if relative == Path::new("Configuration.xml") {
            bytes = String::from_utf8(bytes)
                .unwrap()
                .replace("<Version/>", "<Version>1.0.0.1</Version>")
                .into_bytes();
        } else if relative == Path::new(form) {
            bytes = String::from_utf8(bytes)
                .unwrap()
                .replacen(
                    "<Action>",
                    "<Action>OldOne</Action><Action>OldTwo</Action><Action>",
                    1,
                )
                .into_bytes();
        }
        let target = source.join(relative);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, bytes).unwrap();
    }
    let output = scratch.path().join("built.cfe");
    let report = scratch.path().join("report.json");
    let result = run(&[
        "infobase",
        "config",
        "import",
        "--out",
        output.to_str().unwrap(),
        "--platform",
        "8.5.1.1529",
        "--report",
        report.to_str().unwrap(),
        source.to_str().unwrap(),
    ]);
    assert!(result.status.success(), "{}", text(&result.stderr));
    let receipt: serde_json::Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
    let warnings = receipt["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 1);
    let message = warnings[0].as_str().unwrap();
    for part in [form, "OldOne", "OldTwo"] {
        assert!(message.contains(part));
        assert_eq!(text(&result.stderr).matches(part).count(), 1);
    }
}

#[test]
fn config_import_out_refuses_unavailable_extension_context_and_invalid_source() {
    let scratch = TempDir::new("standalone-cfe-refusals");
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture = repo.join("tests/fixtures/native-evidence/extension-empty/native-8.3.27");
    let source = scratch.path().join("source");
    fs::create_dir_all(source.join("Languages")).unwrap();
    fs::copy(
        fixture.join("Configuration.xml"),
        source.join("Configuration.xml"),
    )
    .unwrap();
    fs::copy(
        fixture.join("Language.xml"),
        source.join("Languages/Русский.xml"),
    )
    .unwrap();
    let before = file_export_tree(&source);
    let output = scratch.path().join("out.cfe");
    let temp = scratch.path().join("temp");
    fs::create_dir(&temp).unwrap();
    let inside = source.join("inside.cfe");
    let report_inside = source.join("report.json");
    let ordinary = repo.join("tests/fixtures/file-infobase/empty-xml-8.3.27");
    for (destination, argument, flags) in [
        (&output, &source, vec!["--platform", "8.5.1.1529"]),
        (&output, &source, vec!["--platform", "8.3.27"]),
        (&output, &source, vec!["--dbms=MSSQLServer"]),
        (&output, &source, vec!["--no-verify"]),
        (
            &output,
            &source,
            vec!["--report", report_inside.to_str().unwrap()],
        ),
        (&output, &source, vec!["--temp", source.to_str().unwrap()]),
        (&inside, &source, vec![]),
        (&output, &ordinary, vec![]),
    ] {
        let mut args = vec![
            "infobase",
            "config",
            "import",
            "--out",
            destination.to_str().unwrap(),
        ];
        args.extend(flags);
        args.push(argument.to_str().unwrap());
        assert!(!run(&args).status.success(), "{args:?}");
        assert!(!output.exists() && !inside.exists() && !report_inside.exists());
        assert_eq!(file_export_tree(&source), before);
    }
    let build = |argument: &Path, profile: &str| {
        run(&[
            "infobase",
            "config",
            "import",
            "--out",
            output.to_str().unwrap(),
            "--platform",
            profile,
            "--temp",
            temp.to_str().unwrap(),
            argument.to_str().unwrap(),
        ])
    };
    // Retain the exact measured unsupported root purpose from both native
    // fixtures. The compiler must not invent an unknown stored code.
    let old_mobile = scratch.path().join("mobile-27");
    let old_reference = repo.join("tests/fixtures/external/extension_roots/values");
    let result = run(&[
        "cf",
        "export",
        old_reference.join("input.cfe").to_str().unwrap(),
        old_mobile.to_str().unwrap(),
        "--platform",
        "8.3.27.2214",
    ]);
    assert!(result.status.success(), "{}", text(&result.stderr));
    assert_eq!(
        fs::read(old_mobile.join("Configuration.xml")).unwrap(),
        fs::read(old_reference.join("Configuration.xml")).unwrap()
    );
    let modern_mobile = repo.join("tests/fixtures/external/v85_extension/roots_values_v85");
    for (profile, mobile) in [("8.3.27.2214", &old_mobile), ("8.5.1.1529", &modern_mobile)] {
        let retained = file_export_tree(mobile);
        let result = build(mobile, profile);
        assert!(!result.status.success());
        let error = text(&result.stderr);
        assert!(
            error.contains("MobilePlatformApplication") && error.contains("no known stored code"),
            "{profile}: {error}"
        );
        assert!(!output.exists());
        assert_eq!(file_export_tree(mobile), retained);
    }
    let borrowed = repo.join("tests/fixtures/external/v85_extension/adopted_catalog_modules");
    let before_borrowed = file_export_tree(&borrowed);
    let result = build(&borrowed, "8.5.1.1529");
    assert!(!result.status.success());
    assert!(
        text(&result.stderr).contains("main-configuration context"),
        "{}",
        text(&result.stderr)
    );
    assert_eq!(file_export_tree(&borrowed), before_borrowed);
    assert!(!output.exists());
    let extra = source.join("unconsumed.bin");
    fs::write(&extra, b"unrepresented source").unwrap();
    let augmented = file_export_tree(&source);
    assert!(!build(&source, "8.3.27.2214").status.success());
    assert!(!output.exists());
    assert_eq!(file_export_tree(&source), augmented);
    fs::remove_file(&extra).unwrap();
    let root = source.join("Configuration.xml");
    let original = fs::read(&root).unwrap();
    let interface = source.join("Ext/CommandInterface.xml");
    fs::create_dir(interface.parent().unwrap()).unwrap();
    fs::write(&interface, b"<CommandInterface/>").unwrap();
    let result = build(&source, "8.3.27.2214");
    assert!(!result.status.success());
    assert!(text(&result.stderr).contains("inherited property state"));
    assert!(!output.exists());
    fs::remove_file(&interface).unwrap();
    fs::remove_dir(interface.parent().unwrap()).unwrap();
    let unmeasured = String::from_utf8(original.clone()).unwrap().replace(
        "<xr:Property>CommandInterface</xr:Property>",
        "<xr:Property>ManagedApplicationModule</xr:Property>",
    );
    fs::write(&root, unmeasured.as_bytes()).unwrap();
    let result = build(&source, "8.3.27.2214");
    assert!(!result.status.success());
    assert!(text(&result.stderr).contains("inherited property state"));
    assert!(!output.exists());
    let versionless = String::from_utf8(original.clone())
        .unwrap()
        .replace("<Version>1.0.1.1</Version>", "<Version/>");
    fs::write(&root, versionless.as_bytes()).unwrap();
    assert!(!build(&source, "8.3.27.2214").status.success());
    assert!(!output.exists());
    fs::write(&root, b"<corrupt").unwrap();
    assert!(!build(&source, "8.3.27.2214").status.success());
    assert!(!output.exists());
    fs::write(&root, &original).unwrap();
    let refusal = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["infobase", "config", "import", "--out"])
        .arg(&output)
        .arg("--temp")
        .arg(&temp)
        .arg(&source)
        .env("PATH", "")
        .env("IBCMD_RS_CFE_BUILD_KEEP", "1")
        .output()
        .unwrap();
    assert!(!refusal.status.success());
    assert!(text(&refusal.stderr).contains("research override"));
    assert!(!output.exists());
    assert_eq!(file_export_tree(&source), before);
    assert_eq!(fs::read_dir(&temp).unwrap().count(), 0);
}

#[test]
fn config_import_out_builds_ordinary_cf_without_accessing_context() {
    let scratch = TempDir::new("config-import-out");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase");
    for (profile, fixture, option) in [
        ("8.3.27.2214", "empty-xml-8.3.27", "--out"),
        ("8.5.1.1529", "empty-xml-8.5.1", "-o"),
    ] {
        let original = fixtures.join(fixture);
        let original_files = file_export_tree(&original);
        let output = scratch.path().join(format!("{profile}.cf"));
        let context = scratch.path().join(format!("context-{profile}"));
        let data = scratch.path().join(format!("absent-data-{profile}"));
        let actual = scratch.path().join(format!("export-{profile}"));
        let report = scratch.path().join(format!("report-{profile}.json"));
        // Even an existing, deliberately invalid context is never opened.
        fs::create_dir(&context).unwrap();
        fs::write(context.join("1Cv8.1CD"), b"context sentinel").unwrap();
        let context_before = file_export_tree(&context);
        let source = if option == "-o" {
            original.join("Configuration.xml")
        } else {
            original.clone()
        };
        let result = run(&[
            "infobase",
            "config",
            "import",
            option,
            output.to_str().unwrap(),
            "--db-path",
            context.to_str().unwrap(),
            "--data",
            data.to_str().unwrap(),
            "--platform",
            profile,
            "--report",
            report.to_str().unwrap(),
            source.to_str().unwrap(),
        ]);
        assert!(
            result.status.success(),
            "{}\n{}",
            text(&result.stdout),
            text(&result.stderr)
        );
        let exported = run(&[
            "infobase",
            "config",
            "export",
            "--file",
            output.to_str().unwrap(),
            "--platform",
            profile,
            actual.to_str().unwrap(),
        ]);
        assert!(exported.status.success(), "{}", text(&exported.stderr));
        let mut expected_files = original_files.clone();
        expected_files.remove(Path::new("ConfigDumpInfo.xml"));
        let mut actual_files = file_export_tree(&actual);
        assert!(
            actual_files
                .remove(Path::new("ConfigDumpInfo.xml"))
                .is_some()
        );
        assert_eq!(actual_files, expected_files);
        let receipt: serde_json::Value =
            serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
        assert_eq!(
            receipt["source_files"].as_u64(),
            Some(expected_files.len() as u64)
        );
        assert_eq!(
            receipt["identical_files"].as_u64(),
            Some(expected_files.len() as u64)
        );
        assert_eq!(
            receipt["bytes_written"].as_u64(),
            Some(fs::metadata(&output).unwrap().len())
        );
        assert_eq!(file_export_tree(&original), original_files);
        assert_eq!(file_export_tree(&context), context_before);
        assert!(!data.exists());

        // An existing artifact must never be replaced, even on a repeat.
        let bytes = fs::read(&output).unwrap();
        let repeat = run(&[
            "infobase",
            "config",
            "import",
            option,
            output.to_str().unwrap(),
            "--platform",
            profile,
            original.to_str().unwrap(),
        ]);
        assert!(!repeat.status.success());
        assert_eq!(fs::read(&output).unwrap(), bytes);
    }
}

#[test]
fn config_import_out_refuses_unconsumed_source_and_overlapping_outputs() {
    let scratch = TempDir::new("config-import-out-refusals");
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase/empty-xml-8.3.27");
    let source = scratch.path().join("source");
    for (relative, bytes) in file_export_tree(&fixture) {
        let path = source.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    let before = file_export_tree(&source);
    let output = scratch.path().join("out.cf");
    let inside = source.join("inside.cf");
    let report_inside = source.join("inside.json");
    let source_arg = source.to_str().unwrap();
    let out_arg = output.to_str().unwrap();
    for (flags, dest) in [
        (vec![], inside.to_str().unwrap()),
        (vec!["--report", report_inside.to_str().unwrap()], out_arg),
        (vec!["--temp", source_arg], out_arg),
        (vec!["--platform", "8.5.1.1529"], out_arg),
        (vec!["--no-verify"], out_arg),
    ] {
        let mut args = vec!["infobase", "config", "import", "--out", dest];
        args.extend(flags);
        args.push(source_arg);
        let result = run(&args);
        assert!(!result.status.success(), "{args:?}");
        assert!(!output.exists() && !inside.exists() && !report_inside.exists());
        assert_eq!(file_export_tree(&source), before);
    }

    let extra = source.join("unconsumed.bin");
    fs::write(&extra, b"not a configuration body").unwrap();
    let augmented = file_export_tree(&source);
    assert!(
        !run(&["infobase", "config", "import", "--out", out_arg, source_arg])
            .status
            .success()
    );
    assert!(!output.exists());
    assert_eq!(file_export_tree(&source), augmented);
    fs::remove_file(&extra).unwrap();
    assert_eq!(file_export_tree(&source), before);

    let refusal = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["infobase", "config", "import", "--out", out_arg, source_arg])
        .env("PATH", "")
        .env("IBCMD_RS_BASE_FREE_ENTRIES_FROM", "unrelated.cf")
        .output()
        .unwrap();
    assert!(!refusal.status.success());
    assert!(text(&refusal.stderr).contains("research override"));
    assert!(!output.exists());
    assert_eq!(file_export_tree(&source), before);
}

#[test]
fn config_import_out_rebuilds_nonempty_cf_trees_on_both_profiles() {
    let scratch = TempDir::new("config-import-out-nonempty");
    let input = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/external/home_page/two_variable/input.cf");
    let original_cf = fs::read(&input).unwrap();
    for profile in ["8.3.27.2214", "8.5.1.1529"] {
        let source = scratch.path().join(format!("source-{profile}"));
        let cf = scratch.path().join(format!("rebuilt-{profile}.cf"));
        let export = scratch.path().join(format!("export-{profile}"));
        let result = run(&[
            "infobase",
            "config",
            "export",
            "--file",
            input.to_str().unwrap(),
            "--platform",
            profile,
            source.to_str().unwrap(),
        ]);
        assert!(result.status.success(), "{}", text(&result.stderr));
        let source_files = file_export_tree(&source);
        assert_eq!(source_files.len(), 11);
        if profile == "8.3.27.2214" {
            fs::create_dir(source.join(".git")).unwrap();
            fs::write(source.join(".git/HEAD"), b"ref: refs/heads/fixture\n").unwrap();
        } else {
            fs::write(source.join(".git"), b"gitdir: not-a-compiler-input\n").unwrap();
        }
        fs::write(source.join(".gitignore"), b"*.tmp\n").unwrap();
        fs::write(source.join(".gitattributes"), b"*.bsl text\n").unwrap();
        let worktree_files = file_export_tree(&source);
        let result = run(&[
            "infobase",
            "config",
            "import",
            "--out",
            cf.to_str().unwrap(),
            "--platform",
            profile,
            source.to_str().unwrap(),
        ]);
        assert!(result.status.success(), "{}", text(&result.stderr));
        let result = run(&[
            "infobase",
            "config",
            "export",
            "--file",
            cf.to_str().unwrap(),
            "--platform",
            profile,
            export.to_str().unwrap(),
        ]);
        assert!(result.status.success(), "{}", text(&result.stderr));
        let mut expected = source_files.clone();
        expected.remove(Path::new("ConfigDumpInfo.xml"));
        let mut actual = file_export_tree(&export);
        assert!(actual.remove(Path::new("ConfigDumpInfo.xml")).is_some());
        assert_eq!(actual, expected);
        assert_eq!(file_export_tree(&source), worktree_files);
        assert_eq!(fs::read(&input).unwrap(), original_cf);
    }
}

#[test]
fn config_export_file_uses_own_complete_cf_reader_without_platform() {
    use std::collections::BTreeMap;

    let scratch = TempDir::new("config-export-file");
    let input = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/external/home_page/two_variable/input.cf");
    let original = fs::read(&input).unwrap();
    let input_arg = input.to_str().unwrap();
    for (profile, file_option) in [("8.3.27.2214", "--file"), ("8.5.1.1529", "-f")] {
        let expected = scratch.path().join(format!("expected-{profile}"));
        let actual = scratch.path().join(format!("actual-{profile}"));
        let context = scratch.path().join(format!("absent-context-{profile}"));
        let data = scratch.path().join(format!("absent-data-{profile}"));
        let reference = run(&[
            "cf",
            "export",
            input_arg,
            expected.to_str().unwrap(),
            "--platform",
            profile,
        ]);
        assert!(reference.status.success(), "{}", text(&reference.stderr));
        let result = run(&[
            "infobase",
            "config",
            "export",
            file_option,
            input_arg,
            "--db-path",
            context.to_str().unwrap(),
            "--data",
            data.to_str().unwrap(),
            "--platform",
            profile,
            actual.to_str().unwrap(),
        ]);
        assert!(result.status.success(), "{}", text(&result.stderr));
        let files = file_export_tree(&actual);
        assert_eq!(files, file_export_tree(&expected));
        assert_eq!(files.len(), 11);
        assert!(files.contains_key(Path::new("Configuration.xml")));
        assert!(files.contains_key(Path::new("ConfigDumpInfo.xml")));
        assert_eq!(fs::read(&input).unwrap(), original);
        assert!(!context.exists() && !data.exists());
    }

    let bad_input = scratch.path().join("invalid.cf");
    fs::write(&bad_input, b"not a CF").unwrap();
    let bad_output = scratch.path().join("bad-output");
    let failure = run(&[
        "infobase",
        "config",
        "export",
        "--file",
        bad_input.to_str().unwrap(),
        "--platform",
        "8.3.27.2214",
        bad_output.to_str().unwrap(),
    ]);
    assert!(!failure.status.success());
    assert!(!bad_output.exists());
    assert_eq!(fs::read(&bad_input).unwrap(), b"not a CF");
    let existing = scratch.path().join("existing");
    fs::create_dir(&existing).unwrap();
    fs::write(existing.join("sentinel"), b"preserve").unwrap();
    let failure = run(&[
        "infobase",
        "config",
        "export",
        "--file",
        input_arg,
        "--platform",
        "8.3.27.2214",
        existing.to_str().unwrap(),
    ]);
    assert!(!failure.status.success());
    assert_eq!(
        file_export_tree(&existing),
        BTreeMap::from([(PathBuf::from("sentinel"), b"preserve".to_vec())])
    );
    let override_output = scratch.path().join("override-output");
    let refusal = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args([
            "infobase",
            "config",
            "export",
            "--file",
            input_arg,
            "--platform",
            "8.3.27.2214",
            override_output.to_str().unwrap(),
        ])
        .env("PATH", "")
        .env("IBCMD_RS_FORM_BODY_OVERRIDE_DIR", scratch.path())
        .output()
        .unwrap();
    assert!(!refusal.status.success());
    assert!(text(&refusal.stderr).contains("research override"));
    assert!(!override_output.exists());
}

#[test]
fn config_export_file_exports_self_contained_cfe_on_both_profiles() {
    let scratch = TempDir::new("config-export-cfe");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/external");
    for (profile, fixture, native_tree, opt, case) in [
        (
            "8.3.27.2214",
            "test_extension",
            "test_extension/expected",
            "--file",
            "27",
        ),
        (
            "8.5.1.1529",
            "test_extension",
            "v85_extension/test_extension",
            "-f",
            "85",
        ),
        (
            "8.5.1.1529",
            "v85_extension_inputs/roots_captions_v85",
            "v85_extension/roots_captions_v85",
            "-f",
            "85-captions",
        ),
    ] {
        let base = fixtures.join(fixture);
        let input = base.join("input.cfe");
        let before = fs::read(&input).unwrap();
        let reference = scratch.path().join(format!("reference-{case}"));
        let delivery = scratch.path().join(format!("delivery-{case}"));
        let output = delivery.join("source");
        let context = scratch.path().join(format!("absent-db-{case}"));
        let data = scratch.path().join(format!("absent-data-{case}"));
        let report = delivery.join("receipt.json");
        let prior = run(&[
            "cf",
            "export",
            input.to_str().unwrap(),
            reference.to_str().unwrap(),
            "--platform",
            profile,
            "--fail-on-opaque",
        ]);
        assert!(
            prior.status.success(),
            "{} {}",
            text(&prior.stdout),
            text(&prior.stderr)
        );
        let mut native = file_export_tree(&fixtures.join(native_tree));
        assert!(native.remove(Path::new("ConfigDumpInfo.xml")).is_some());
        assert_eq!(file_export_tree(&reference), native);
        if opt == "-f" {
            fs::create_dir_all(&output).unwrap();
        }
        let result = run(&[
            "infobase",
            "config",
            "export",
            opt,
            input.to_str().unwrap(),
            "--platform",
            profile,
            "--db-path",
            context.to_str().unwrap(),
            "--data",
            data.to_str().unwrap(),
            "--report",
            report.to_str().unwrap(),
            output.to_str().unwrap(),
        ]);
        assert!(
            result.status.success(),
            "{} {}",
            text(&result.stdout),
            text(&result.stderr)
        );
        let actual = file_export_tree(&output);
        assert_eq!(actual, file_export_tree(&reference));
        assert!(!actual.contains_key(Path::new("ConfigDumpInfo.xml")));
        assert!(actual.contains_key(Path::new("Configuration.xml")));
        assert_eq!(actual, native);
        let receipt: serde_json::Value =
            serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
        assert_eq!(receipt["files_written"].as_u64(), Some(actual.len() as u64));
        assert_eq!(receipt["storage"]["failed"], 0);
        assert_eq!(receipt["storage"]["opaque"], 0);
        assert_eq!(fs::read(&input).unwrap(), before);
        assert!(!context.exists() && !data.exists());
    }
}

#[test]
fn config_export_file_binds_modern_cfe_storage_profile() {
    let scratch = TempDir::new("config-export-cfe-modern");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/external/v85_extension/test_extension");
    let source = scratch.path().join("source");
    for (relative, mut bytes) in file_export_tree(&fixture) {
        if relative == Path::new("ConfigDumpInfo.xml") {
            continue;
        }
        if relative == Path::new("Configuration.xml") {
            let text = String::from_utf8(bytes).unwrap();
            bytes = text.replace("<ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode>", "<ConfigurationExtensionCompatibilityMode>Version8_5_1</ConfigurationExtensionCompatibilityMode>").replace("<Version/>", "<Version>0.1.0.1</Version>").into_bytes();
        }
        let path = source.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    let input = scratch.path().join("authored-80501.cfe");
    let built = run(&[
        "cf",
        "bootstrap",
        source.to_str().unwrap(),
        input.to_str().unwrap(),
        "--base-free",
        "--platform",
        "8.5.1.1529",
    ]);
    assert!(
        built.status.success(),
        "{} {}",
        text(&built.stdout),
        text(&built.stderr)
    );
    let before = fs::read(&input).unwrap();
    let profile = run(&[
        "extension-first-install-check",
        "--platform-profile",
        "platform-8.5.1.1529",
        "--cfe",
        input.to_str().unwrap(),
    ]);
    assert!(
        profile.status.success(),
        "{} {}",
        text(&profile.stdout),
        text(&profile.stderr)
    );
    let manifest: serde_json::Value = serde_json::from_slice(&profile.stdout).unwrap();
    assert_eq!(manifest["storage_format"], 80_501);
    let output = scratch.path().join("out");
    let exported = run(&[
        "infobase",
        "config",
        "export",
        "--file",
        input.to_str().unwrap(),
        "--platform",
        "8.5.1.1529",
        output.to_str().unwrap(),
    ]);
    assert!(
        exported.status.success(),
        "{} {}",
        text(&exported.stdout),
        text(&exported.stderr)
    );
    assert_eq!(file_export_tree(&output), file_export_tree(&source));
    let old = scratch.path().join("wrong-profile");
    let incompatible = run(&[
        "infobase",
        "config",
        "export",
        "--file",
        input.to_str().unwrap(),
        "--platform",
        "8.3.27.2214",
        old.to_str().unwrap(),
    ]);
    assert!(!incompatible.status.success());
    assert!(!old.exists());
    assert_eq!(fs::read(&input).unwrap(), before);
}

#[test]
fn config_export_file_refuses_unclassified_cfe_and_overlapping_outputs() {
    let scratch = TempDir::new("config-export-cfe-refusals");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/external");
    let input = scratch.path().join("owned.cfe");
    fs::copy(fixtures.join("test_extension/input.cfe"), &input).unwrap();
    let before = fs::read(&input).unwrap();
    for relative in [
        "configinfo_mismatch/input.cfe",
        "adopted/foreign_links/input.cfe",
        "closed_module/input.cfe",
        "test_processor/input.epf",
        "test_report/input.erf",
    ] {
        let source = fixtures.join(relative);
        let original = fs::read(&source).unwrap();
        let output = scratch
            .path()
            .join(format!("bad-{}", relative.replace('/', "-")));
        let result = run(&[
            "infobase",
            "config",
            "export",
            "--file",
            source.to_str().unwrap(),
            "--platform",
            "8.3.27.2214",
            output.to_str().unwrap(),
        ]);
        assert!(!result.status.success(), "unexpected export of {relative}");
        assert!(!output.exists());
        assert_eq!(fs::read(&source).unwrap(), original);
    }
    // The root's mobile-purpose value is not covered by the independent
    // base-free writer. A valid CFE must still fail closed on that context.
    let source = fixtures.join("extension_roots/values_v85/input.cfe");
    let original = fs::read(&source).unwrap();
    let unsupported = scratch.path().join("unsupported-root-purpose");
    let refusal = run(&[
        "infobase",
        "config",
        "export",
        "--file",
        source.to_str().unwrap(),
        "--platform",
        "8.5.1.1529",
        unsupported.to_str().unwrap(),
    ]);
    assert!(!refusal.status.success());
    assert!(text(&refusal.stderr).contains("unsupported source context"));
    assert!(!unsupported.exists());
    assert_eq!(fs::read(&source).unwrap(), original);
    let output = scratch.path().join("out");
    let inside_report = output.join("receipt.json");
    let existing = scratch.path().join("existing");
    fs::create_dir(&existing).unwrap();
    fs::write(existing.join("sentinel"), b"keep").unwrap();
    for (target, report) in [
        (input.as_path(), None),
        (scratch.path(), None),
        (existing.as_path(), None),
        (output.as_path(), Some(input.as_path())),
        (output.as_path(), Some(inside_report.as_path())),
    ] {
        let mut args = vec![
            "infobase",
            "config",
            "export",
            "--file",
            input.to_str().unwrap(),
            "--platform",
            "8.3.27.2214",
            target.to_str().unwrap(),
        ];
        if let Some(report) = report {
            args.extend(["--report", report.to_str().unwrap()]);
        }
        let result = run(&args);
        assert!(!result.status.success());
        assert_eq!(fs::read(&input).unwrap(), before);
        assert_eq!(fs::read(existing.join("sentinel")).unwrap(), b"keep");
        assert!(!output.exists());
    }
    let override_output = scratch.path().join("override-out");
    let refusal = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args([
            "infobase",
            "config",
            "export",
            "--file",
            input.to_str().unwrap(),
            "--platform",
            "8.3.27.2214",
            override_output.to_str().unwrap(),
        ])
        .env("PATH", "")
        .env("IBCMD_RS_FORM_BODY_OVERRIDE_DIR", scratch.path())
        .output()
        .unwrap();
    assert!(!refusal.status.success());
    assert!(text(&refusal.stderr).contains("research override"));
    assert!(!override_output.exists());
    assert_eq!(fs::read(&input).unwrap(), before);
}

#[test]
fn config_export_file_admits_only_validated_ordinary_service_rows() {
    use ibcmd_cf::archive::decode_packed_archive;
    use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
    use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};

    fn write_cf(path: &Path, entries: &[(String, Vec<u8>)]) {
        let document = Format15Document::new(
            u32::try_from(entries.len()).unwrap(),
            entries
                .iter()
                .map(|(name, bytes)| Format15Element::named(name, Some(bytes.clone())))
                .collect(),
        );
        fs::write(path, write_format15_to_vec(&document).unwrap()).unwrap();
    }

    let scratch = TempDir::new("config-export-file-services");
    let input = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/external/home_page/two_variable/input.cf");
    let file = fs::File::open(&input).unwrap();
    let len = file.metadata().unwrap().len();
    let archive = decode_packed_archive(
        file,
        ResourceLimits::for_input_bytes(len),
        StorageProfileId::parse("storage:test").unwrap(),
    )
    .unwrap();
    let (_, _, packed) = archive.into_parts();
    let entries: Vec<_> = packed.into_iter().map(|entry| entry.into_parts()).collect();
    let export = |input: &Path, output: &Path| {
        run(&[
            "infobase",
            "config",
            "export",
            "--file",
            input.to_str().unwrap(),
            "--platform",
            "8.3.27.2214",
            output.to_str().unwrap(),
        ])
    };
    let reference = scratch.path().join("reference");
    let run_original = export(&input, &reference);
    assert!(
        run_original.status.success(),
        "{}",
        text(&run_original.stderr)
    );

    // Native config save may retain a documented empty deletion list. It
    // contributes no source file and must preserve the entire source tree.
    let mut saved = entries.clone();
    saved.push((
        "deleted".to_owned(),
        ibcmd_module_blob::deleted_row(&[]).unwrap(),
    ));
    let saved_cf = scratch.path().join("saved.cf");
    let saved_out = scratch.path().join("saved-out");
    write_cf(&saved_cf, &saved);
    let run_saved = export(&saved_cf, &saved_out);
    assert!(run_saved.status.success(), "{}", text(&run_saved.stderr));
    assert_eq!(file_export_tree(&saved_out), file_export_tree(&reference));

    saved.last_mut().unwrap().1 =
        ibcmd_module_blob::deflate_raw(br#"2,"old.0",0,"removed",1"#).unwrap();
    let history = scratch.path().join("history.cf");
    let history_out = scratch.path().join("history-out");
    write_cf(&history, &saved);
    let result = export(&history, &history_out);
    assert!(result.status.success(), "{}", text(&result.stderr));
    assert_eq!(file_export_tree(&history_out), file_export_tree(&reference));

    for (case, list, reason) in [
        ("bad-count", r#"2,"old.0",0"#, "deleted row count"),
        ("bad-flag", r#"1,"old.0",2"#, "unclassified deletion flag 2"),
    ] {
        saved.last_mut().unwrap().1 = ibcmd_module_blob::deflate_raw(list.as_bytes()).unwrap();
        let input = scratch.path().join(format!("{case}.cf"));
        let output = scratch.path().join(case);
        write_cf(&input, &saved);
        let refusal = export(&input, &output);
        assert!(!refusal.status.success());
        assert!(text(&refusal.stderr).contains(reason), "{refusal:?}");
        assert!(!output.exists());
    }

    let orphan_uuid = "cccccccc-cccc-4ccc-8ccc-cccccccccccc".to_owned();
    let mut orphan = entries;
    let payload = orphan
        .iter()
        .find(|(name, _)| uuid::Uuid::parse_str(name).is_ok())
        .unwrap()
        .1
        .clone();
    let versions = orphan
        .iter_mut()
        .find(|(name, _)| name == "versions")
        .unwrap();
    versions.1 = ibcmd_module_blob::patch_versions_blob_bytes_allowing_additions(
        &versions.1,
        std::slice::from_ref(&orphan_uuid),
        false,
    )
    .unwrap()
    .blob;
    orphan.push((orphan_uuid, payload));
    let orphan_cf = scratch.path().join("orphan.cf");
    let orphan_out = scratch.path().join("orphan-out");
    write_cf(&orphan_cf, &orphan);
    let refusal = export(&orphan_cf, &orphan_out);
    assert!(!refusal.status.success());
    assert!(text(&refusal.stderr).contains("unreferenced standalone descriptor"));
    assert!(!orphan_out.exists());
}

#[test]
fn first_install_diagnostic_is_own_read_only_route_and_not_activation() {
    let cfe = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/external/test_extension/input.cfe");
    let args = [
        "extension-first-install-check",
        "--platform-profile",
        "platform-8.3.27.2214",
        "--cfe",
        cfe.to_str().unwrap(),
    ];
    let result = run(&args);
    assert!(result.status.success(), "{}", text(&result.stderr));
    let value: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(value["read_only"], true);
    assert_eq!(value["publication_supported"], false);
    assert_eq!(value["strict_source_verified"], false);
    assert_eq!(value["runtime_build_verified"], false);
    assert!(value["registry"].is_null());
    assert!(value["graph_rows"].as_u64().unwrap() > 0);
    let invalid = run(&[
        "extension-first-install-check",
        "--platform-profile",
        "platform-8.3.27.2214",
        "--cfe",
        cfe.to_str().unwrap(),
        "--db-path",
        "not-an-infobase",
    ]);
    assert!(!invalid.status.success());
}

#[test]
fn actual_file_existing_extension_bundle_and_cfe_stage_without_platform() {
    let scratch = TempDir::new("existing-extension-stage-cli");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/file-infobase/extensions-8327/applied.1CD.gz");
    let mut original = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(fixture).unwrap())
        .read_to_end(&mut original)
        .unwrap();
    let db = scratch.path().join("1Cv8.1CD");
    fs::write(&db, &original).unwrap();
    let dbarg = format!("--db-path={}", scratch.arg());
    let profile = "--platform=8.3.27.2214";
    let temp = scratch.path().join("temp");
    fs::create_dir(&temp).unwrap();
    let temparg = format!("--temp={}", temp.display());
    let cfe = scratch.path().join("selected.cfe");
    let cfe_arg = cfe.to_str().unwrap();
    let bundle = scratch.path().join("bundle");
    let bundle_arg = bundle.to_str().unwrap();
    let ok = |args: &[&str]| {
        let result = run(args);
        assert!(
            result.status.success(),
            "{args:?}: {}",
            text(&result.stderr)
        );
    };
    ok(&[
        "infobase",
        "config",
        "save",
        &dbarg,
        profile,
        "--extension=ТестРасширение",
        cfe_arg,
    ]);
    ok(&[
        "infobase",
        "config",
        "load",
        &dbarg,
        profile,
        &temparg,
        "--extension=ТестРасширение",
        cfe_arg,
    ]);
    assert_eq!(fs::read(&db).unwrap(), original);
    ok(&[
        "infobase",
        "config",
        "export",
        "all-extensions",
        &dbarg,
        profile,
        bundle_arg,
    ]);
    let import = [
        "infobase",
        "config",
        "import",
        "all-extensions",
        &dbarg,
        profile,
        &temparg,
        bundle_arg,
    ];
    ok(&import);
    assert_eq!(fs::read(&db).unwrap(), original);
    for (name, module) in [
        ("ТестРасширение", "ТестРасширение_Модуль"),
        ("ДругоеРасширение", "ДругоеРасширение_Модуль"),
    ] {
        let path = bundle
            .join(name)
            .join("CommonModules")
            .join(module)
            .join("Ext/Module.bsl");
        fs::OpenOptions::new()
            .append(true)
            .open(path)
            .unwrap()
            .write_all(b"\r\n// ordinary source stage CLI\r\n")
            .unwrap();
    }
    ok(&import);
    let mut reader = ibcmd_filedb::FileDb::open(&db).unwrap();
    let stage = reader.config_rows("CONFIGCASSAVE").unwrap();
    assert_eq!(
        stage
            .iter()
            .filter(|row| row.file_name.ends_with("__configinfo"))
            .count(),
        2
    );
    assert_eq!(reader.verify_index("CONFIGCASSAVE").unwrap(), stage.len());
    let selected = reader
        .extension_registry_inventory()
        .unwrap()
        .into_iter()
        .find(|entry| entry.name == "ТестРасширение")
        .unwrap();
    let selected_prefix = format!(
        "{}__",
        ibcmd_mssql_extensions::mssql_extension_stage::extension_namespace_prefix(
            selected.physical_id
        )
    );
    let peer_stage = stage
        .into_iter()
        .filter(|row| !row.file_name.starts_with(&selected_prefix))
        .collect::<Vec<_>>();
    assert!(!peer_stage.is_empty());
    drop(reader);
    assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), original);
    let post = fs::read(&db).unwrap();
    assert!(!run(&import).status.success());
    assert_eq!(fs::read(&db).unwrap(), post);

    let apply = [
        "infobase",
        "config",
        "apply",
        &dbarg,
        profile,
        &temparg,
        "--extension=ТестРасширение",
    ];
    for rejected in [
        "--user=FixtureUser",
        "--session-terminate=force",
        "--dynamic=force",
    ] {
        assert!(
            !run(&[apply.as_slice(), &[rejected]].concat())
                .status
                .success()
        );
        assert_eq!(fs::read(&db).unwrap(), post);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), original);
    }
    let applied = run(&apply);
    assert!(
        applied.status.success(),
        "{}",
        String::from_utf8_lossy(&applied.stderr)
    );
    let published = fs::read(&db).unwrap();
    assert_ne!(published, post);
    assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), post);
    let mut reader = ibcmd_filedb::FileDb::open(&db).unwrap();
    assert_eq!(reader.config_rows("CONFIGCASSAVE").unwrap(), peer_stage);
    drop(reader);
    ok(&apply);
    assert_eq!(fs::read(&db).unwrap(), published);
    assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), post);
    assert_eq!(fs::read_dir(temp).unwrap().count(), 0);
}

fn run_with_stdin(args: &[&str], stdin: Option<&str>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(args)
        // nothing may be launched: no PATH to find a platform or sqlcmd on
        .env("PATH", "")
        .env_remove("IBCMD_DB_PSW")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(text) = stdin {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    } else {
        drop(child.stdin.take());
    }
    child.wait_with_output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// The optional upload invitation follows the command's diagnostics.
/// Only a contiguous report suffix can follow the final operation line.
fn operation_stderr(stderr: &str) -> &str {
    let mut output = stderr.trim_end();
    while let Some((previous, last)) = output.rsplit_once('\n')
        && last.starts_with("[REPORT] ")
    {
        output = previous.trim_end_matches('\r');
    }
    output
}

#[test]
fn only_trailing_report_lines_are_outside_operation_stderr() {
    let message = "[ERROR] detail\r\n[ERROR] failed";
    assert_eq!(operation_stderr(message), message);
    let reported = format!("{message}\r\n[REPORT] help\r\n[REPORT] upload\r\n");
    assert_eq!(operation_stderr(&reported), message);
    let unexpected = format!("{reported}[ERROR] another failure");
    assert_eq!(operation_stderr(&unexpected), unexpected);
}

/// What ibcmd-rs does not serve.
const UNSUPPORTED: i32 = 1;
/// A malformed or incomplete command line, as the platform's.
const MALFORMED: i32 = 2;
/// A failed operation, as the platform's: `exit(-1)`.
const FAILED: i32 = if cfg!(windows) { -1 } else { 255 };

fn assert_refused(args: &[&str], stream_has: &str) -> Output {
    assert_exit(args, UNSUPPORTED, stream_has)
}

fn assert_malformed(args: &[&str], stream_has: &str) -> Output {
    assert_exit(args, MALFORMED, stream_has)
}

fn assert_exit(args: &[&str], code: i32, stream_has: &str) -> Output {
    let output = run(args);
    let (stdout, stderr) = (text(&output.stdout), text(&output.stderr));
    assert_eq!(
        output.status.code(),
        Some(code),
        "{args:?}\n{stdout}\n{stderr}"
    );
    assert!(
        stdout.contains(stream_has) || stderr.contains(stream_has),
        "{args:?}: expected {stream_has:?}\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(!stderr.contains("panicked"), "{args:?}: {stderr}");
    assert!(
        !stderr.contains("unrecognized subcommand"),
        "{args:?}: {stderr}"
    );
    output
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "ibcmd-rs-dropin-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn arg(&self) -> &str {
        self.0.to_str().unwrap()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn every_other_native_mode_is_refused_by_name() {
    for (mode, _) in OTHER_MODES {
        for args in [
            vec![*mode],
            vec![*mode, "--help"],
            vec![*mode, "list", "--x=1"],
        ] {
            assert_refused(
                &args,
                &format!(
                    "Режим `{mode}` не поддерживается в этой версии ibcmd-rs (планируется в следующих)"
                ),
            );
        }
    }
}

#[test]
fn postgres_requires_the_effective_name_and_server_before_the_path() {
    let scratch = TempDir::new("postgres-parameters");
    let settings = scratch.path().join("defaults.toml");
    fs::write(&settings, "").unwrap();
    let config = scratch.path().join("native.yml");
    for (field, missing) in [
        ("name: test", "db-server"),
        ("server: localhost", "db-name"),
    ] {
        fs::write(
            &config,
            format!("database:\n  dbms: PostgreSQL\n  {field}\n"),
        )
        .unwrap();
        for operation in ["export", "import"] {
            let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
                .args(["infobase", "config", operation, "--config"])
                .arg(&config)
                .env("IBCMD_RS_CONFIG", &settings)
                .env_remove("IBCMD_RS_DB_SERVER")
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(MALFORMED));
            assert!(output.stdout.is_empty());
            assert_eq!(
                text(&output.stderr).trim_end(),
                format!("Не указано значение параметра: {missing}")
            );
        }
    }
}

#[test]
fn every_native_infobase_command_is_served_or_refused_by_name() {
    for (path, kind) in command_paths() {
        let mut args = vec!["infobase"];
        args.extend(path.iter().copied());
        args.extend(["--dbms=MSSQLServer", "--db-name=ibcmd_rs_dropin_test"]);
        match kind {
            NodeKind::Unsupported => {
                assert_refused(
                    &args,
                    &format!(
                        "Команда `infobase {}` не поддерживается в этой версии ibcmd-rs (планируется в следующих)",
                        path.join(" ")
                    ),
                );
            }
            NodeKind::ExportStatus => {
                assert_malformed(&args, "Не указан путь к файлу ConfigDumpInfo.xml");
            }
            NodeKind::ExportObjects => {
                assert_malformed(&args, "Не указано значение параметра: out");
            }
            NodeKind::ExtensionInfo | NodeKind::ExtensionUpdate | NodeKind::ExtensionDelete => {
                assert_malformed(&args, "Не указано значение параметра: name");
            }
            NodeKind::ExportInfo
            | NodeKind::GenerationId
            | NodeKind::DataSeparationList
            | NodeKind::Check
            | NodeKind::ExtensionList => {
                args.push("--db-user=sa");
                assert_exit(&args, FAILED, "не указан пароль пользователя сервера СУБД");
            }
            NodeKind::Group => {
                assert_malformed(&args, "Указана неполная команда");
            }
            // served: without its path it asks for one
            NodeKind::Export
            | NodeKind::ExportAllExtensions
            | NodeKind::ImportAllExtensions
            | NodeKind::Import
            | NodeKind::Save
            | NodeKind::Load => {
                assert_malformed(&args, "Не указано значение параметра");
            }
            // served: without its directory it asks for one
            NodeKind::ImportFiles => {
                assert_malformed(&args, "Не указано значение параметра: base-dir");
            }
            // served, and it needs no path: it starts, and stops at the
            // connection (a user without a password never reaches the server)
            NodeKind::Create => {
                args.push("--db-user=sa");
                let output =
                    assert_exit(&args, FAILED, "не указан пароль пользователя сервера СУБД");
                assert_eq!(
                    text(&output.stdout),
                    "[INFO] Создание информационной базы...\n"
                );
            }
            NodeKind::Apply => {
                args.push("--db-user=sa");
                let output =
                    assert_exit(&args, FAILED, "не указан пароль пользователя сервера СУБД");
                assert_eq!(
                    text(&output.stdout),
                    "[INFO] Обновление конфигурации базы данных...\n"
                );
            }
            NodeKind::Reset => {
                args.push("--db-user=sa");
                let output =
                    assert_exit(&args, FAILED, "не указан пароль пользователя сервера СУБД");
                assert_eq!(
                    text(&output.stdout),
                    "[INFO] Возврат к конфигурации базы данных...\n"
                );
            }
            NodeKind::Repair => {
                args.push("--db-user=sa");
                let output =
                    assert_exit(&args, FAILED, "не указан пароль пользователя сервера СУБД");
                assert_eq!(
                    text(&output.stdout),
                    "[INFO] Восстановление конфигурации после незавершенной операции...\n"
                );
            }
        }
    }
    assert_malformed(&["infobase"], "Указана неполная команда");
    assert_malformed(&["infobase", "config"], "ibcmd-rs infobase config load");
    assert_malformed(&["infobase", "bogus"], "Указана неполная команда");
}

#[test]
fn unsupported_options_and_malformed_lines_are_refused() {
    let out = TempDir::new("options");
    for (option, code, needle) in [
        ("--file=a.cf", UNSUPPORTED, "Параметр `--file`"),
        ("--sync=1", MALFORMED, "Ошибка разбора параметра: sync"),
        (
            "--base=",
            MALFORMED,
            "Недопустимое значение параметра --base: ",
        ),
        ("--remote=http://h:1545", UNSUPPORTED, "Параметр `--remote`"),
        ("--pid=1", UNSUPPORTED, "Параметр `--pid`"),
        ("--bogus", MALFORMED, "Ошибка разбора параметра: --bogus"),
        ("-T4", MALFORMED, "Ошибка разбора параметра: -T4"),
        (
            "--threads=many",
            MALFORMED,
            "Недопустимое значение параметра --threads: many",
        ),
    ] {
        assert_exit(
            &[
                "infobase",
                "config",
                "export",
                "--dbms=MSSQLServer",
                "--db-name=b",
                option,
                out.arg(),
            ],
            code,
            needle,
        );
    }
    for (option, code, needle) in [
        (
            "--out=a.cf",
            UNSUPPORTED,
            "Параметр `--out` команды `infobase config import`",
        ),
        (
            "--extension=E",
            FAILED,
            "extension writes require --cluster-id",
        ),
    ] {
        assert_exit(
            &[
                "infobase",
                "config",
                "import",
                "--db-name=b",
                option,
                out.arg(),
            ],
            code,
            needle,
        );
    }
    // `--base` and `--sync` cannot be combined even with `--extension`
    assert_malformed(
        &[
            "infobase",
            "config",
            "export",
            "--dbms=MSSQLServer",
            "--db-name=b",
            "-e",
            "E",
            "--base=i.xml",
            "--sync",
            out.arg(),
        ],
        "Опции base и sync не могут быть использованы одновременно.",
    );
    // PostgreSQL is exported (#369); the other servers are refused
    for dbms in ["IBMDB2", "OracleDatabase"] {
        assert_refused(
            &[
                "infobase",
                "config",
                "export",
                &format!("--dbms={dbms}"),
                out.arg(),
            ],
            &format!("СУБД `{dbms}` не поддерживается"),
        );
    }
    assert_malformed(
        &["infobase", "config", "export", "--dbms=Foo", out.arg()],
        "Указанный тип СУБД не поддерживается: 'Foo'",
    );
    assert_malformed(
        &["infobase", "config", "export", "--platform=8.4", out.arg()],
        "Недопустимое значение параметра --platform: 8.4 (известные версии: ",
    );
    assert_malformed(
        &[
            "infobase",
            "config",
            "export",
            "--platform=8.3.27",
            "--source-version=2.20",
            out.arg(),
        ],
        "Параметры --platform и --source-version нельзя указывать вместе",
    );
    // no database at all: the export starts and fails on the connection
    assert_exit(
        &["infobase", "config", "export", out.arg()],
        FAILED,
        "передайте --db-path",
    );
    // File apply reaches the own backend and requires an existing data file.
    let missing_file_base = format!("--db-path={}", out.path().join("missing-base").display());
    assert_exit(
        &["infobase", "config", "apply", &missing_file_base],
        FAILED,
        "Файловая информационная база не найдена",
    );
    assert_malformed(
        &[
            "infobase",
            "config",
            "export",
            "--db-path=C:\\ib",
            "--dbms=MSSQLServer",
            out.arg(),
        ],
        "--db-path",
    );
    let archive = out.path().join("tree.zip");
    fs::write(&archive, b"PK").unwrap();
    assert_exit(
        &[
            "infobase",
            "config",
            "import",
            "--db-name=b",
            archive.to_str().unwrap(),
        ],
        FAILED,
        "file is not a valid ZIP archive",
    );
}

#[test]
fn export_refuses_a_non_empty_directory_as_the_platform_does() {
    let out = TempDir::new("not-empty");
    fs::write(out.path().join("x.txt"), b"x").unwrap();
    let report = out.path().join("report.json");
    let output = run(&[
        "infobase",
        "config",
        "export",
        "--dbms=MSSQLServer",
        "--db-server=localhost",
        "--db-name=ibcmd_rs_dropin_test",
        "--force",
        &format!("--report={}", report.display()),
        out.arg(),
    ]);
    assert_eq!(output.status.code(), Some(FAILED));
    assert_eq!(
        text(&output.stdout),
        "[INFO] Экспорт конфигурации в XML...\n"
    );
    assert_eq!(
        operation_stderr(&text(&output.stderr)),
        format!(
            "[ERROR] Операция невозможна, при выполнении экспорта конфигурации в XML обнаружены ошибки: Каталог {} не пуст.",
            out.arg()
        )
    );
    // the directory is left as it was; the report records the failure
    assert!(out.path().join("x.txt").is_file());
    let report: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(report["ok"], false);
    assert_eq!(report["operation"], "infobase config export");
}

#[test]
fn an_extension_export_is_served_and_refuses_a_non_empty_directory_as_well() {
    // `--extension` is served: the line is not refused as unsupported, and the
    // directory is checked before any database is read
    let out = TempDir::new("extension-not-empty");
    fs::write(out.path().join("x.txt"), b"x").unwrap();
    for option in [vec!["--extension=E"], vec!["-e", "E"]] {
        let mut args = vec![
            "infobase",
            "config",
            "export",
            "--dbms=MSSQLServer",
            "--db-server=localhost",
            "--db-name=ibcmd_rs_dropin_test",
        ];
        args.extend(option);
        args.push(out.arg());
        let output = assert_exit(&args, FAILED, "не пуст");
        assert!(
            !text(&output.stderr).contains("не поддерживается"),
            "{args:?}: {}",
            text(&output.stderr)
        );
        assert!(out.path().join("x.txt").is_file());
    }
}

#[test]
fn data_separation_list_reads_an_empty_file_infobase_without_mutation() {
    let scratch = TempDir::new("data-separation-empty");
    let input =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase/empty.1CD.gz");
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(input).unwrap())
        .read_to_end(&mut bytes)
        .unwrap();
    let db = scratch.path().join("1Cv8.1CD");
    fs::write(&db, &bytes).unwrap();
    for profile in ["8.3.27.2214", "8.5.1.1529"] {
        let output = run(&[
            "infobase",
            "config",
            "data-separation",
            "list",
            &format!("--platform={profile}"),
            &format!("--db-path={}", scratch.arg()),
        ]);
        assert!(output.status.success(), "{}", text(&output.stderr));
        assert!(output.stdout.is_empty());
        assert!(output.stderr.is_empty());
        assert_eq!(fs::read(&db).unwrap(), bytes);
        assert_eq!(fs::read_dir(scratch.path()).unwrap().count(), 1);
    }
}

#[test]
fn data_separation_list_refuses_application_authentication_before_access() {
    let args = [
        "infobase",
        "config",
        "data-separation",
        "list",
        "--db-path=missing",
        "--user=unused",
    ];
    let output = assert_refused(&args, "--user");
    assert!(output.stdout.is_empty());
    let args = [
        "infobase",
        "config",
        "data-separation",
        "list",
        "--remote=unused",
    ];
    let output = assert_refused(&args, "--remote");
    assert!(output.stdout.is_empty());
}

#[test]
fn import_reports_a_missing_tree_in_the_platforms_words() {
    let out = TempDir::new("missing-tree");
    let missing = out.path().join("no-such-tree");
    let output = run(&[
        "infobase",
        "config",
        "import",
        "--dbms=MSSQLServer",
        "--db-name=ibcmd_rs_dropin_test",
        missing.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(FAILED));
    assert_eq!(
        text(&output.stdout),
        "[INFO] Импорт конфигурации из XML...\n"
    );
    let stderr = text(&output.stderr);
    assert!(
        stderr.contains("каталог файлов конфигурации не найден"),
        "{stderr}"
    );
    assert_eq!(
        operation_stderr(&stderr).lines().next_back(),
        Some("[ERROR] Импорт конфигурации из XML завершен с ошибкой"),
        "{stderr}"
    );
}

fn named_import_failure(input: &Path, report: &Path) -> String {
    // Omit the RAS binding so even a valid input fails before connecting.
    let output = run(&[
        "--telemetry",
        "infobase",
        "config",
        "import",
        "-e",
        "Example",
        "--db-name=b",
        &format!("--report={}", report.display()),
        input.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(FAILED));
    text(&output.stderr)
}

#[test]
fn named_extension_import_report_preserves_the_xml_tree() {
    let root = TempDir::new("extension-import-report");
    let tree = root.path().join("source");
    fs::create_dir(&tree).unwrap();
    let descriptor = tree.join("Configuration.xml");
    let xml = b"<MetaDataObject/>";
    fs::write(&descriptor, xml).unwrap();
    let error = named_import_failure(&tree, &descriptor);
    assert_eq!(fs::read(&descriptor).unwrap(), xml);
    assert!(error.contains("extension report overlaps"), "{error}");

    let nested = tree.join("reports/error.json");
    let error = named_import_failure(&tree, &nested);
    assert!(error.contains("extension report overlaps"), "{error}");
    assert!(!tree.join("reports").exists());

    let separate = root.path().join("reports/error.json");
    let error = named_import_failure(&tree, &separate);
    assert!(
        error.contains("extension writes require --cluster-id"),
        "{error}"
    );
    let report: serde_json::Value = serde_json::from_slice(&fs::read(separate).unwrap()).unwrap();
    assert_eq!(report["operation"], "infobase config import");
    assert_eq!(report["ok"], false);
    assert_eq!(fs::read(descriptor).unwrap(), xml);
}

#[test]
fn named_extension_import_report_cannot_overwrite_a_hard_link() {
    let root = TempDir::new("extension-import-hardlink");
    let tree = root.path().join("source");
    fs::create_dir(&tree).unwrap();
    let descriptor = tree.join("Configuration.xml");
    let alias = root.path().join("report.json");
    let xml = b"<MetaDataObject/>";
    fs::write(&descriptor, xml).unwrap();
    fs::hard_link(&descriptor, &alias).unwrap();
    let error = named_import_failure(&tree, &alias);
    assert!(error.contains("extension report already exists"), "{error}");
    assert_eq!(fs::read(descriptor).unwrap(), xml);
    assert_eq!(fs::read(alias).unwrap(), xml);
}

#[test]
fn named_extension_import_report_preserves_the_zip_before_and_after_extraction() {
    let root = TempDir::new("extension-import-zip");
    let archive = root.path().join("source.zip");
    // A truncated ZIP fails during extraction. An empty ZIP reaches the binding check.
    let mut empty_zip = [0u8; 22];
    empty_zip[..4].copy_from_slice(b"PK\x05\x06");
    for (bytes, reason) in [
        (b"PK".as_slice(), "file is not a valid ZIP archive"),
        (
            empty_zip.as_slice(),
            "extension writes require --cluster-id",
        ),
    ] {
        fs::write(&archive, bytes).unwrap();
        let error = named_import_failure(&archive, &archive);
        assert_eq!(fs::read(&archive).unwrap(), bytes);
        assert!(error.contains("extension report overlaps"), "{error}");

        let separate = root.path().join(format!("error-{}.json", bytes.len()));
        let error = named_import_failure(&archive, &separate);
        assert!(error.contains(reason), "{error}");
        let report: serde_json::Value =
            serde_json::from_slice(&fs::read(separate).unwrap()).unwrap();
        assert_eq!(report["ok"], false);
        assert!(report["error"].as_str().unwrap().contains(reason));
        assert_eq!(fs::read(&archive).unwrap(), bytes);
    }
}

#[test]
fn named_extension_report_cannot_alias_or_create_the_source_destination() {
    let root = TempDir::new("extension-report-custody");
    let absent_db = format!("--db-path={}", root.path().join("missing-db").display());
    let destination = root.path().join("out");
    let destination_arg = destination.to_str().unwrap();
    let invoke = |report: &Path| {
        let flag = format!("--report={}", report.display());
        run(&[
            "infobase",
            "config",
            "export",
            "--extension=Missing",
            &absent_db,
            &flag,
            destination_arg,
        ])
    };
    let inside = destination.join("Configuration.xml");
    let output = invoke(&inside);
    assert_eq!(output.status.code(), Some(FAILED));
    assert!(text(&output.stderr).contains("extension report overlaps"));
    assert!(
        !destination.exists(),
        "failure report created a partial source tree"
    );

    fs::create_dir(&destination).unwrap();
    let sentinel = b"existing destination sentinel";
    fs::write(&inside, sentinel).unwrap();
    assert_eq!(invoke(&inside).status.code(), Some(FAILED));
    assert_eq!(fs::read(&inside).unwrap(), sentinel);
    fs::create_dir(root.path().join("other")).unwrap();
    let normalized_alias = root.path().join("other/../out/Configuration.xml");
    assert_eq!(invoke(&normalized_alias).status.code(), Some(FAILED));
    assert_eq!(fs::read(&inside).unwrap(), sentinel);
    #[cfg(windows)]
    {
        let case_alias = root.path().join("OUT/configuration.xml");
        assert_eq!(invoke(&case_alias).status.code(), Some(FAILED));
        assert_eq!(fs::read(&inside).unwrap(), sentinel);
    }
    #[cfg(unix)]
    {
        let linked = root.path().join("link");
        std::os::unix::fs::symlink(&destination, &linked).unwrap();
        assert_eq!(
            invoke(&linked.join("Configuration.xml")).status.code(),
            Some(FAILED)
        );
        assert_eq!(fs::read(&inside).unwrap(), sentinel);
    }
    // A hard link to an existing source file is not a symbolic link. The
    // named protected route must never truncate an existing report target.
    let existing_report = root.path().join("old-report.json");
    fs::hard_link(&inside, &existing_report).unwrap();
    assert_eq!(invoke(&existing_report).status.code(), Some(FAILED));
    assert_eq!(fs::read(&inside).unwrap(), sentinel);

    // A genuinely separate new report remains available, even on refusal.
    let separate = root.path().join("reports/result.json");
    assert_eq!(invoke(&separate).status.code(), Some(FAILED));
    let report: serde_json::Value = serde_json::from_slice(&fs::read(&separate).unwrap()).unwrap();
    assert_eq!(report["ok"], false);
    assert_eq!(fs::read(&inside).unwrap(), sentinel);
}

#[test]
fn named_extension_query_reports_preserve_outputs() {
    let root = TempDir::new("extension-query-report");
    let absent_db = format!("--db-path={}", root.path().join("missing-db").display());
    let invoke = |query: &str, options: &[&str], out: &Path, report: &Path| {
        let report_flag = format!("--report={}", report.display());
        let mut args = vec![
            "--telemetry",
            "infobase",
            "config",
            "export",
            query,
            "-e",
            "Missing",
            &absent_db,
            "-o",
            out.to_str().unwrap(),
            &report_flag,
        ];
        args.extend_from_slice(options);
        let output = run(&args);
        assert_eq!(
            output.status.code(),
            Some(FAILED),
            "{args:?}: {}",
            text(&output.stderr)
        );
    };

    let archive = root.path().join("objects.zip");
    let objects = ["-A", "Catalog.Items"];
    fs::write(&archive, b"previous archive").unwrap();
    invoke("objects", &objects, &archive, &archive);
    assert_eq!(fs::read(&archive).unwrap(), b"previous archive");

    let tree = root.path().join("tree");
    let descriptor = tree.join("Catalogs/Items.xml");
    invoke("objects", &["Catalog.Items"], &tree, &descriptor);
    assert!(!tree.exists());

    fs::create_dir(&tree).unwrap();
    let info = tree.join("ConfigDumpInfo.xml");
    invoke("info", &[], &tree, &info);
    assert!(!info.exists());

    let status = root.path().join("status.txt");
    invoke("status", &["-b", info.to_str().unwrap()], &status, &status);
    assert!(!status.exists());

    let separate = root.path().join("report.json");
    invoke("objects", &objects, &archive, &separate);
    let report: serde_json::Value = serde_json::from_slice(&fs::read(separate).unwrap()).unwrap();
    assert_eq!(report["ok"], false);
    assert_eq!(report["operation"], "infobase config export objects");
}

#[test]
fn named_extension_stdout_queries_only_create_new_reports() {
    let root = TempDir::new("extension-stdout-report");
    let absent_db = format!("--db-path={}", root.path().join("missing-db").display());
    let base = root.path().join("ConfigDumpInfo.xml");
    fs::write(&base, b"previous export").unwrap();
    for query in ["status", "info"] {
        let separate = root.path().join(format!("{query}.json"));
        for report in [&base, &separate] {
            let report_flag = format!("--report={}", report.display());
            let mut args = vec![
                "--telemetry",
                "infobase",
                "config",
                "export",
                query,
                "-e",
                "Missing",
                &absent_db,
                &report_flag,
            ];
            if query == "status" {
                args.extend(["-b", base.to_str().unwrap()]);
            }
            let output = run(&args);
            assert_eq!(
                output.status.code(),
                Some(FAILED),
                "{args:?}: {}",
                text(&output.stderr)
            );
            assert_eq!(fs::read(&base).unwrap(), b"previous export", "{query}");
        }
        let report: serde_json::Value =
            serde_json::from_slice(&fs::read(separate).unwrap()).unwrap();
        assert_eq!(report["ok"], false);
        assert_eq!(
            report["operation"],
            format!("infobase config export {query}")
        );
    }
}

#[test]
fn busy_sync_does_not_write_a_failure_report_into_the_export() {
    let root = TempDir::new("busy-sync-report");
    let report = root.path().join("sync.json");
    fs::write(&report, b"previous").unwrap();
    let _lock = ibcmd_dump::mssql_dump::ExportLock::acquire(root.path()).unwrap();
    let output = run(&[
        "--telemetry",
        "infobase",
        "config",
        "export",
        "--sync",
        &format!("--db-path={}", root.path().join("missing-db").display()),
        &format!("--report={}", report.display()),
        root.path().to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(FAILED), "{output:?}");
    assert!(
        text(&output.stderr).contains("another export"),
        "{output:?}"
    );
    assert_eq!(fs::read(report).unwrap(), b"previous");
}

#[test]
fn named_extension_sync_reports_missing_directory() {
    let root = TempDir::new("extension-sync-report");
    let missing = root.path().join("missing");
    let report = root.path().join("sync.json");
    let output = run(&[
        "--telemetry",
        "infobase",
        "config",
        "export",
        "-e",
        "Missing",
        "--sync",
        &format!("--db-path={}", root.path().join("missing-db").display()),
        &format!("--report={}", report.display()),
        missing.to_str().unwrap(),
    ]);
    assert_eq!(
        output.status.code(),
        Some(FAILED),
        "{}",
        text(&output.stderr)
    );
    assert!(!missing.exists());
    let report: serde_json::Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
    assert_eq!(report["ok"], false);
    assert!(report["error"].as_str().unwrap().contains("не существует"));
}

#[test]
fn ordinary_sync_does_not_create_the_missing_directory_for_a_report() {
    let root = TempDir::new("ordinary-sync-report");
    let missing = root.path().join("missing");
    let output = run(&[
        "--telemetry",
        "infobase",
        "config",
        "export",
        "--sync",
        &format!("--db-path={}", root.path().join("missing-db").display()),
        &format!("--report={}", missing.join("sync.json").display()),
        missing.to_str().unwrap(),
    ]);
    assert_eq!(
        output.status.code(),
        Some(FAILED),
        "{}",
        text(&output.stderr)
    );
    assert!(!missing.exists());
}

#[test]
fn named_extension_cfe_report_cannot_alias_the_cfe_output() {
    let root = TempDir::new("extension-cfe-report");
    let absent_db = format!("--db-path={}", root.path().join("missing-db").display());
    let cfe = root.path().join("extension.cfe");
    let report = format!("--report={}", cfe.display());
    let result = run(&[
        "infobase",
        "config",
        "save",
        "--extension=Missing",
        &absent_db,
        &report,
        cfe.to_str().unwrap(),
    ]);
    assert_eq!(result.status.code(), Some(FAILED));
    assert!(text(&result.stderr).contains("extension report overlaps"));
    assert!(
        !cfe.exists(),
        "failure report created a CFE-shaped report file"
    );

    let separate = root.path().join("reports/receipt.json");
    let separate_flag = format!("--report={}", separate.display());
    let failure = run(&[
        "infobase",
        "config",
        "save",
        "--extension=Missing",
        &absent_db,
        &separate_flag,
        cfe.to_str().unwrap(),
    ]);
    assert_eq!(failure.status.code(), Some(FAILED));
    let report: serde_json::Value = serde_json::from_slice(&fs::read(&separate).unwrap()).unwrap();
    assert_eq!(report["ok"], false);
    assert!(!cfe.exists());
}

#[test]
fn complete_extension_bundle_report_is_protected_even_on_refusal() {
    let root = TempDir::new("extension-bundle-report");
    let absent_db = format!("--db-path={}", root.path().join("missing-db").display());
    let destination = root.path().join("bundle");
    let invoke = |report: &Path| {
        let flag = format!("--report={}", report.display());
        run(&[
            "infobase",
            "config",
            "export",
            "all-extensions",
            &absent_db,
            &flag,
            destination.to_str().unwrap(),
        ])
    };
    let inside = destination.join("receipt.json");
    let failure = invoke(&inside);
    assert_eq!(failure.status.code(), Some(FAILED));
    assert!(text(&failure.stderr).contains("extension report overlaps"));
    assert!(!destination.exists());
    let outside = root.path().join("reports/receipt.json");
    assert_eq!(invoke(&outside).status.code(), Some(FAILED));
    let report: serde_json::Value = serde_json::from_slice(&fs::read(outside).unwrap()).unwrap();
    assert_eq!(report["ok"], false);
    assert!(!destination.exists());
}

#[test]
fn save_starts_in_the_platforms_words_and_stops_at_the_connection() {
    // served: it starts, and stops at the connection (a user without a
    // password never reaches the server); no file is written
    let out = TempDir::new("save");
    let file = out.path().join("saved.cf");
    let report = out.path().join("report.json");
    let output = run(&[
        "infobase",
        "config",
        "save",
        "--dbms=MSSQLServer",
        "--db-name=ibcmd_rs_dropin_test",
        "--db-user=sa",
        "--db",
        &format!("--report={}", report.display()),
        file.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(FAILED));
    assert_eq!(
        text(&output.stdout),
        "[INFO] Сохранение конфигурации в файл...\n"
    );
    let stderr = text(&output.stderr);
    assert!(
        stderr.contains("не указан пароль пользователя сервера СУБД"),
        "{stderr}"
    );
    assert_eq!(
        operation_stderr(&stderr).lines().next_back(),
        Some("[ERROR] Сохранение конфигурации в файл завершено с ошибкой"),
        "{stderr}"
    );
    assert!(!file.exists());
    let report: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(report["ok"], false);
    assert_eq!(report["operation"], "infobase config save");
    // Named save is served locally; remote/application session options
    // remain an explicit refusal instead of invoking the platform.
    assert_refused(
        &[
            "infobase",
            "config",
            "save",
            "--db-name=b",
            "--extension=E",
            "--sqlcmd=unused",
            "x.cfe",
        ],
        "Параметр `--sqlcmd` команды `infobase config save` не поддерживается",
    );
    assert_malformed(
        &["infobase", "config", "save", "--db-name=b"],
        "Не указано значение параметра: путь к файлу конфигурации",
    );
    assert_malformed(
        &["infobase", "config", "load", "--db-name=b"],
        "Не указано значение параметра: путь к файлу конфигурации",
    );
}

#[test]
fn postgres_save_validates_its_target_and_preserves_prior_output() {
    let out = TempDir::new("postgres-save-target");
    let file = out.path().join("prior.cf");
    let report = out.path().join("report.json");
    fs::write(&file, b"prior CF remains intact").unwrap();
    let output = run(&[
        "infobase",
        "config",
        "save",
        "--dbms=PostgreSQL",
        "--db-name=save_target",
        "--db-server=127.0.0.1 port=0",
        "--db",
        &format!("--report={}", report.display()),
        file.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(FAILED), "{output:?}");
    assert_eq!(
        text(&output.stdout),
        "[INFO] Сохранение конфигурации в файл...\n"
    );
    assert_eq!(fs::read(&file).unwrap(), b"prior CF remains intact");
    let report: serde_json::Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
    assert_eq!(report["operation"], "infobase config save");
    assert_eq!(report["ok"], false);
}

#[test]
fn mssql_create_apply_reaches_target_validation_before_any_connection() {
    let output = run(&[
        "infobase",
        "create",
        "--dbms=MSSQLServer",
        "--db-server=127.0.0.1,0",
        "--create-database",
        "--load=not-opened.cf",
        "--apply",
    ]);
    assert_eq!(output.status.code(), Some(FAILED), "{output:?}");
    assert!(
        text(&output.stderr).contains("не указана информационная база"),
        "{output:?}"
    );
}

#[test]
fn postgres_save_publishes_exact_rows_in_both_profiles_and_modes() {
    use ibcmd_cf::archive::decode_packed_archive_with_policy;
    use ibcmd_core::{
        artifact::StorageProfileId, limits::ResourceLimits, source_policy::SourceOperationPolicy,
    };
    use std::{
        collections::BTreeMap,
        fmt::Write as _,
        io::{ErrorKind, Read},
        net::{TcpListener, TcpStream},
        time::{Duration, Instant},
    };

    fn packed(path: &Path) -> BTreeMap<String, Vec<u8>> {
        decode_packed_archive_with_policy(
            fs::File::open(path).unwrap(),
            ResourceLimits::for_input_bytes(fs::metadata(path).unwrap().len()),
            StorageProfileId::parse("storage:pg-save-test").unwrap(),
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap()
        .into_parts()
        .2
        .into_iter()
        .map(|entry| entry.into_parts())
        .collect()
    }
    fn message(stream: &mut TcpStream, tag: u8, body: &[u8]) {
        stream.write_all(&[tag]).unwrap();
        stream
            .write_all(&((body.len() + 4) as u32).to_be_bytes())
            .unwrap();
        stream.write_all(body).unwrap();
    }
    fn row(stream: &mut TcpStream, columns: &[&[u8]]) {
        let mut body = (columns.len() as u16).to_be_bytes().to_vec();
        for column in columns {
            body.extend_from_slice(&(column.len() as u32).to_be_bytes());
            body.extend_from_slice(column);
        }
        message(stream, b'D', &body);
    }
    let fixture_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for (platform, fixture) in [
        ("8.3.27.2214", "external/config_compat/c10_e27/input.cf"),
        ("8.5.1.1150", "file-infobase/tiny.cf"),
    ] {
        let expected = packed(&fixture_root.join(fixture));
        assert!(expected.contains_key("root"));
        for stored_only in [false, true] {
            let dir = TempDir::new("pg-save-exact");
            let destination = dir.path().join("saved.cf");
            fs::write(&destination, b"previous output").unwrap();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let address = listener.local_addr().unwrap();
            let rows = expected.clone();
            let server = std::thread::spawn(move || {
                let until = Instant::now() + Duration::from_secs(10);
                let mut stream = loop {
                    match listener.accept() {
                        Ok((stream, _)) => break stream,
                        Err(e) if e.kind() == ErrorKind::WouldBlock && Instant::now() < until => {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(e) => panic!("synthetic save endpoint: {e}"),
                    }
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let mut length = [0; 4];
                stream.read_exact(&mut length).unwrap();
                let mut startup = vec![0; u32::from_be_bytes(length) as usize - 4];
                stream.read_exact(&mut startup).unwrap();
                message(&mut stream, b'R', &0u32.to_be_bytes());
                message(&mut stream, b'Z', b"I");
                let mut queries = Vec::new();
                loop {
                    let mut header = [0; 5];
                    stream.read_exact(&mut header).unwrap();
                    let mut body =
                        vec![0; u32::from_be_bytes(header[1..].try_into().unwrap()) as usize - 4];
                    stream.read_exact(&mut body).unwrap();
                    if header[0] == b'X' {
                        break;
                    }
                    assert_eq!(header[0], b'Q');
                    let query = std::str::from_utf8(&body[..body.len() - 1]).unwrap();
                    let (tag, state) = if query.starts_with("BEGIN ") {
                        ("BEGIN".to_owned(), b"T")
                    } else if query == "COMMIT" {
                        ("COMMIT".to_owned(), b"I")
                    } else if query.starts_with("SET LOCAL ") {
                        ("SET".to_owned(), b"T")
                    } else if query.starts_with("LOCK TABLE ") {
                        assert_eq!(
                            query,
                            if stored_only {
                                "LOCK TABLE ONLY public.config IN ACCESS SHARE MODE"
                            } else {
                                "LOCK TABLE ONLY public.config, ONLY public.configsave IN ACCESS SHARE MODE"
                            }
                        );
                        ("LOCK TABLE".to_owned(), b"T")
                    } else if query
                        .starts_with("SELECT c.relname::pg_catalog.text, c.oid::pg_catalog.text")
                    {
                        row(&mut stream, &[b"config", b"100", b"t"]);
                        if !stored_only {
                            row(&mut stream, &[b"configsave", b"101", b"t"]);
                        }
                        let tag = if stored_only { "SELECT 1" } else { "SELECT 2" };
                        (tag.to_owned(), if queries.is_empty() { b"I" } else { b"T" })
                    } else if query.ends_with("FROM ONLY public.config") {
                        for (name, bytes) in &rows {
                            let mut hex = String::new();
                            for byte in bytes {
                                write!(&mut hex, "{byte:02x}").unwrap();
                            }
                            let size = bytes.len().to_string();
                            row(
                                &mut stream,
                                &[
                                    name.as_bytes(),
                                    b"0",
                                    hex.as_bytes(),
                                    size.as_bytes(),
                                    size.as_bytes(),
                                ],
                            );
                        }
                        (format!("SELECT {}", rows.len()), b"T")
                    } else if query == "SELECT DISTINCT filename::text FROM ONLY public.configsave"
                    {
                        assert!(!stored_only);
                        ("SELECT 0".to_owned(), b"T")
                    } else {
                        panic!("unexpected save query: {query}");
                    };
                    message(&mut stream, b'C', format!("{tag}\0").as_bytes());
                    message(&mut stream, b'Z', state);
                    queries.push(query.to_owned());
                }
                queries
            });
            let server_arg = format!("--db-server={address}");
            let platform_arg = format!("--platform={platform}");
            let mut args = vec![
                "infobase",
                "config",
                "save",
                "--dbms=PostgreSQL",
                "--db-name=synthetic_save",
                "--db-user=synthetic",
                &server_arg,
                &platform_arg,
            ];
            if stored_only {
                args.push("--db");
            }
            args.push(destination.to_str().unwrap());
            let output = run(&args);
            let queries = server.join().unwrap();
            assert!(
                output.status.success(),
                "{platform}/{stored_only}: {output:?}"
            );
            assert_eq!(packed(&destination), expected);
            assert_eq!(queries.last().map(String::as_str), Some("COMMIT"));
            assert_eq!(
                queries.iter().any(|q| q.contains("configsave")),
                !stored_only
            );
        }
    }
}

#[test]
fn the_database_password_can_come_from_stdin() {
    let out = TempDir::new("stdin");
    fs::write(out.path().join("x.txt"), b"x").unwrap();
    // -W reads the password; the run then stops at the non-empty directory,
    // before any connection.
    let output = run_with_stdin(
        &[
            "infobase",
            "config",
            "export",
            "--dbms=MSSQLServer",
            "--db-name=b",
            "--db-user=sa",
            "-W",
            out.arg(),
        ],
        Some("secret\r\n"),
    );
    assert_eq!(output.status.code(), Some(FAILED));
    assert!(text(&output.stderr).contains("не пуст"));
    // without -W and without a password the user is told how to give one
    let output = run(&[
        "infobase",
        "config",
        "export",
        "--dbms=MSSQLServer",
        "--db-name=b",
        "--db-user=sa",
        out.arg(),
    ]);
    assert_eq!(output.status.code(), Some(FAILED));
    assert!(
        text(&output.stderr).contains("не указан пароль пользователя сервера СУБД"),
        "{}",
        text(&output.stderr)
    );
}

#[test]
fn help_and_version() {
    let output = run(&["help"]);
    assert_eq!(output.status.code(), Some(0));
    for args in [
        vec!["infobase", "--help"],
        vec!["infobase", "-?"],
        vec!["infobase", "config", "export", "-h"],
        vec!["infobase", "config", "apply", "--help"],
        vec!["help", "infobase", "config", "apply"],
    ] {
        let overview = run(&args);
        assert_eq!(overview.status.code(), Some(0), "{args:?}");
        assert_eq!(text(&overview.stdout), text(&output.stdout), "{args:?}");
    }
    assert!(text(&output.stdout).contains("Поддерживаемые режимы"));
    assert!(text(&output.stdout).contains("config apply"));
    // the help of the mode describes apply, its words and its refusals
    let output = run(&["help", "infobase"]);
    let help = text(&output.stdout);
    assert!(!help.contains("export --base, --file, --extension"));
    for word in [
        "Режим управления информационной базой",
        "--db-server",
        "--extension=<name> | -e <name>",
        "--dynamic=<auto|disable|prompt|force>",
        "--session-terminate=<disable|prompt|force>",
        "--recovery-backup=<file>",
        "--i-have-a-backup",
        "требуется штатный config apply",
    ] {
        assert!(help.contains(word), "{word}");
    }
    let output = run(&["help", "source-diff"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(text(&output.stdout).contains("Usage"));
    assert_refused(&["help", "server"], "Режим `server` не поддерживается");
    assert_malformed(&["help", "bogus"], "Неизвестный режим: bogus");
    let output = run(&["infobase", "--version"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(text(&output.stdout).starts_with("ibcmd-rs "));
    // the platform's `ibcmd -v`
    for flag in ["-v", "-V", "--version"] {
        let output = run(&[flag]);
        assert_eq!(output.status.code(), Some(0), "{flag}");
        assert!(text(&output.stdout).starts_with("ibcmd-rs "), "{flag}");
    }
}

#[test]
fn apply_words_and_refusals_are_the_platforms_before_anything_runs() {
    // every case fails at the command line, before a connection: nothing on
    // stdout, the platform's exit code (2) for what its parser refuses too,
    // ibcmd-rs's (1) for what this version does not serve
    let common = [
        "infobase",
        "config",
        "apply",
        "--dbms=MSSQLServer",
        "--db-name=b",
    ];
    let refused = "не поддерживается в этой версии ibcmd-rs";
    for (option, code, needle) in [
        // measured on 8.3.27.2214: the words are case-sensitive, a missing word is a wrong one
        (
            "--dynamic=bogus",
            MALFORMED,
            "Некорректное значение параметра: dynamic",
        ),
        (
            "--dynamic=AUTO",
            MALFORMED,
            "Некорректное значение параметра: dynamic",
        ),
        (
            "--dynamic=",
            MALFORMED,
            "Некорректное значение параметра: dynamic",
        ),
        (
            "--dynamic",
            MALFORMED,
            "Некорректное значение параметра: dynamic",
        ),
        (
            "--session-terminate=bogus",
            MALFORMED,
            "Некорректное значение параметра: session-terminate",
        ),
        ("--force=yes", MALFORMED, "Ошибка разбора параметра: force"),
        ("--bogus", MALFORMED, "Ошибка разбора параметра: --bogus"),
        (
            "--exclusivity=maybe",
            MALFORMED,
            "Недопустимое значение параметра --exclusivity: maybe",
        ),
        (
            "--recovery-backup=",
            MALFORMED,
            "Недопустимое значение параметра --recovery-backup: ",
        ),
        (
            "--extension=E",
            FAILED,
            "ordinary extension apply requires the exact measured platform build",
        ),
        ("--remote=http://h:1545", UNSUPPORTED, "Параметр `--remote`"),
        ("--pid=1", UNSUPPORTED, "Параметр `--pid`"),
        (
            "--sqlcmd=C:\\sql\\SQLCMD.EXE",
            UNSUPPORTED,
            "работает только через встроенный клиент SQL Server",
        ),
    ] {
        let mut args = common.to_vec();
        args.push(option);
        let output = assert_exit(&args, code, needle);
        let expected_stdout = if option.starts_with("--extension") {
            "[INFO] Обновление конфигурации базы данных...\n"
        } else {
            ""
        };
        assert_eq!(text(&output.stdout), expected_stdout, "{option}");
        if code == UNSUPPORTED && !option.starts_with("--sqlcmd") {
            assert!(text(&output.stderr).contains(refused), "{option}");
        }
    }
    // Explicit managed selection is different from the new direct, measured
    // extension route. Its original verified-target guard still applies.
    assert_exit(
        &[
            "infobase",
            "config",
            "apply",
            "--dbms=MSSQLServer",
            "--db-name=b",
            "--extension=E",
            "--infobase-id=00000000-0000-0000-0000-000000000002",
        ],
        FAILED,
        "extension writes require --cluster-id",
    );
    for dbms in ["IBMDB2", "OracleDatabase"] {
        assert_refused(
            &["infobase", "config", "apply", &format!("--dbms={dbms}")],
            &format!("СУБД `{dbms}` не поддерживается"),
        );
    }
    assert_exit(
        &["infobase", "config", "apply", "--dbms=PostgreSQL"],
        FAILED,
        "не указана информационная база",
    );
    for (option, reason) in [
        ("--dynamic=force", "PostgreSQL --dynamic=force"),
        ("--session-terminate=force", "завершение чужих сеансов"),
        ("--user=Example", "параметры входа в информационную базу"),
    ] {
        assert_refused(
            &["infobase", "config", "apply", "--dbms=PostgreSQL", option],
            reason,
        );
    }
    // what the platform accepts is accepted: the short spellings, the
    // session options that need nobody connected, a stray argument; the
    // run stops at the connection (a user without a password)
    for extra in [
        vec!["-F"],
        vec![
            "--force",
            "--dynamic=disable",
            "--session-terminate=disable",
        ],
        vec![
            "--dynamic=auto",
            "--session-terminate=force",
            "--session-terminate-message=lab",
        ],
        vec!["--dynamic=prompt", "--session-terminate=prompt"],
        // the dynamic apply is served (#347): it parses, and the run stops at the connection like the others
        vec!["--dynamic=force"],
        vec!["--dynamic=force", "--session-terminate=force"],
        vec!["--recovery-backup=F:/lab/before.bak"],
        vec!["--i-have-a-backup"],
        vec!["--platform=8.5.1"],
        vec!["stray"],
    ] {
        let mut args = common.to_vec();
        args.push("--db-user=sa");
        args.extend(extra.iter().copied());
        let output = assert_exit(&args, FAILED, "не указан пароль пользователя сервера СУБД");
        assert_eq!(
            text(&output.stdout),
            "[INFO] Обновление конфигурации базы данных...\n",
            "{extra:?}"
        );
    }
}

#[test]
fn apply_failure_is_told_in_the_platforms_shape_and_recorded() {
    let out = TempDir::new("apply-failure");
    let report = out.path().join("report.json");
    let output = run(&[
        "infobase",
        "config",
        "apply",
        "--dbms=MSSQLServer",
        "--db-server=localhost",
        "--db-name=ibcmd_rs_dropin_test",
        "--db-user=sa",
        "--force",
        &format!("--report={}", report.display()),
    ]);
    assert_eq!(output.status.code(), Some(FAILED));
    assert_eq!(
        text(&output.stdout),
        "[INFO] Обновление конфигурации базы данных...\n"
    );
    let stderr = text(&output.stderr);
    let lines = stderr.lines().collect::<Vec<_>>();
    assert!(lines.len() >= 2, "{stderr}");
    assert!(
        lines[0].starts_with("[ERROR] не указан пароль пользователя сервера СУБД"),
        "{stderr}"
    );
    assert_eq!(
        lines[lines.len() - 1],
        "[ERROR] Обновление конфигурации базы данных завершено с ошибкой"
    );
    let report: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(report["ok"], false);
    assert_eq!(report["operation"], "infobase config apply");
}

#[test]
fn failed_config_input_must_survive_a_report_at_the_same_path() {
    let root = TempDir::new("config-source-report");
    let db = format!("--db-path={}", root.path().join("missing-db").display());
    for (operation, name) in [("import", "invalid.zip"), ("load", "invalid.cf")] {
        let input = root.path().join(name);
        let bytes = b"invalid input";
        fs::write(&input, bytes).unwrap();
        let output = run(&[
            "--telemetry",
            "infobase",
            "config",
            operation,
            &db,
            &format!("--report={}", input.display()),
            input.to_str().unwrap(),
        ]);
        assert_eq!(fs::read(&input).unwrap(), bytes, "{operation}");
        assert_eq!(output.status.code(), Some(FAILED));
        assert!(text(&output.stderr).contains("report overlaps"));
    }
}

#[test]
fn failed_config_load_can_refresh_a_separate_report() {
    let root = TempDir::new("load-cf-report");
    let input = root.path().join("invalid.cf");
    let report = root.path().join("out.json");
    fs::write(&input, b"invalid cf").unwrap();
    let db = root.path().join("base.1CD");
    fs::write(&report, b"old").unwrap();
    let output = run(&[
        "--telemetry",
        "infobase",
        "config",
        "load",
        &format!("--db-path={}", db.display()),
        &format!("--report={}", report.display()),
        input.to_str().unwrap(),
    ]);
    assert_eq!(
        output.status.code(),
        Some(FAILED),
        "{}",
        text(&output.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(json["operation"], "infobase config load");
    assert_eq!(json["ok"], false);
    assert_eq!(fs::read(&input).unwrap(), b"invalid cf");
}

#[test]
fn archive_import_distinguishes_open_failure_from_damaged_storage_before_extraction() {
    let root = TempDir::new("archive-storage-report");
    let input = root.path().join("invalid.zip");
    let report = root.path().join("out.json");
    let db = root.path().join("db");
    fs::create_dir(&db).unwrap();
    let file = db.join("1Cv8.1CD");
    fs::write(&input, b"PK").unwrap();
    let check = |expected: &str| {
        let before = fs::read(&file).unwrap();
        fs::write(&report, b"old").unwrap();
        let output = run(&[
            "--telemetry",
            "infobase",
            "config",
            "import",
            &format!("--db-path={}", db.display()),
            &format!("--report={}", report.display()),
            input.to_str().unwrap(),
        ]);
        assert_eq!(output.status.code(), Some(FAILED));
        let json: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
        assert_eq!(json["operation"], "infobase config import");
        assert_eq!(json["ok"], false);
        assert!(json["error"].as_str().unwrap().contains(expected), "{json}");
        assert_eq!(fs::read(&input).unwrap(), b"PK");
        assert!(fs::read(&file).unwrap() == before);
    };
    for bytes in [
        b"damaged".as_slice(),
        b"1CDBMSV8\x08\x02\x00\x00............",
    ] {
        fs::write(&file, bytes).unwrap();
        check("file is not a valid ZIP archive");
    }
    crate::common::empty_854(&db, "ru");
    ibcmd_filedb::open_for_write(&db)
        .unwrap()
        .replace(
            "CONFIG",
            &[crate::common::storage_version("{{217,0,{80327,1}}}")],
        )
        .unwrap();
    check("Не удалось прочитать строку version");
}

#[test]
fn named_extension_load_refuses_a_report_without_writing_either_path() {
    let root = TempDir::new("load-cfe-report");
    let input = root.path().join("invalid.cfe");
    let report = root.path().join("out.json");
    fs::write(&input, b"invalid cfe").unwrap();
    fs::write(&report, b"old").unwrap();
    assert_refused(
        &[
            "--telemetry",
            "infobase",
            "config",
            "load",
            "--extension=Test",
            &format!("--db-path={}", root.path().join("missing-db").display()),
            &format!("--report={}", report.display()),
            input.to_str().unwrap(),
        ],
        "--report",
    );
    assert_eq!(fs::read(&input).unwrap(), b"invalid cfe");
    assert_eq!(fs::read(&report).unwrap(), b"old");
}

fn import_files_with_report(source: &str, report: &Path) -> Output {
    import_selected_with_report(source, report, "Catalogs/X/Ext/ManagerModule.bsl")
}

fn import_selected_with_report(source: &str, report: &Path, selected: &str) -> Output {
    run(&[
        "--telemetry",
        "infobase",
        "config",
        "import",
        "files",
        "--db-name=ibcmd_rs_dropin_test",
        "--partial",
        source,
        &format!("--report={}", report.display()),
        selected,
    ])
}

#[test]
fn both_import_commands_remove_staging_after_crc_failure() {
    let root = TempDir::new("import-crc");
    let archive = root.path().join("bad.zip");
    // Stored file "x" with one byte and a deliberately zero CRC in both headers.
    let mut zip = [0u8; 32 + 47 + 22];
    zip[..4].copy_from_slice(b"PK\x03\x04");
    zip[4] = 20;
    zip[18] = 1;
    zip[22] = 1;
    zip[26] = 1;
    zip[30] = b'x';
    let central = &mut zip[32..79];
    central[..4].copy_from_slice(b"PK\x01\x02");
    central[4] = 20;
    central[6] = 20;
    central[20] = 1;
    central[24] = 1;
    central[28] = 1;
    central[46] = b'x';
    let end = &mut zip[79..];
    end[..4].copy_from_slice(b"PK\x05\x06");
    end[8] = 1;
    end[10] = 1;
    end[12] = 47;
    end[16] = 32;
    fs::write(&archive, zip).unwrap();

    let temp = TempDir::new("import-crc-staging");
    for files in [false, true] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        cmd.args(["infobase", "config", "import"]);
        if files {
            cmd.args(["files", "--db-name=b", "--partial"])
                .arg(format!("--archive={}", archive.display()))
                .arg("Catalogs/X/Ext/ManagerModule.bsl");
        } else {
            cmd.args(["-e", "Example", "--db-name=b"]).arg(&archive);
        }
        let output = cmd
            .env("PATH", "")
            .env_remove("IBCMD_DB_PSW")
            .env("IBCMD_RS_REPORT_ISSUE", "0")
            .env("IBCMD_RS_TELEMETRY", "0")
            .env("TMPDIR", temp.path())
            .env("TEMP", temp.path())
            .env("TMP", temp.path())
            .output()
            .unwrap();
        let error = text(&output.stderr);
        assert_eq!(output.status.code(), Some(FAILED), "{error}");
        assert!(error.contains("CRC-32 mismatch"), "{error}");
        assert!(fs::read_dir(temp.path()).unwrap().next().is_none());
    }
}

#[test]
fn import_files_report_preserves_the_archive_on_skip_and_failure() {
    let root = TempDir::new("import-files-zip-report");
    let archive = root.path().join("source.zip");
    let source = format!("--archive={}", archive.display());
    let mut empty_zip = [0u8; 22];
    empty_zip[..4].copy_from_slice(b"PK\x05\x06");
    for (bytes, code) in [(empty_zip.as_slice(), 0), (b"PK".as_slice(), FAILED)] {
        fs::write(&archive, bytes).unwrap();
        let separate = root.path().join(format!("report-{}.json", bytes.len()));
        let output = import_files_with_report(&source, &separate);
        assert_eq!(output.status.code(), Some(code), "{}", text(&output.stderr));
        let report: serde_json::Value =
            serde_json::from_slice(&fs::read(separate).unwrap()).unwrap();
        assert_eq!(report["ok"], code == 0);
        if code == 0 {
            assert_eq!(report["staged"], false);
        }

        let output = import_files_with_report(&source, &archive);
        assert_eq!(fs::read(&archive).unwrap(), bytes);
        assert_eq!(output.status.code(), Some(FAILED));
        assert!(text(&output.stderr).contains("report overlaps"));
    }
}

fn assert_import_files_report_can_be_reused(source: &str, report: &Path) {
    for attempt in 0..2 {
        if attempt == 1 {
            fs::write(report, b"old").unwrap();
        }
        let output = import_files_with_report(source, report);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let json: serde_json::Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
        assert_eq!(json["ok"], true);
        assert_eq!(json["staged"], false);
    }
}

#[test]
fn import_files_report_refuses_a_hard_link_before_import_and_allows_retry() {
    let root = TempDir::new("import-files-retry");
    let tree = root.path().join("src");
    fs::create_dir(&tree).unwrap();
    let source = format!("--base-dir={}", tree.display());
    let original = tree.join("Configuration.xml");
    let report = root.path().join("result.json");
    fs::write(&original, b"source").unwrap();
    fs::hard_link(&original, &report).unwrap();

    let output = import_files_with_report(&source, &report);
    assert_eq!(output.status.code(), Some(FAILED));
    assert!(output.stdout.is_empty());
    assert_eq!(fs::read(&original).unwrap(), b"source");
    assert_eq!(fs::read(&report).unwrap(), b"source");

    fs::remove_file(&report).unwrap();
    assert_import_files_report_can_be_reused(&source, &report);
    assert_eq!(fs::read(&original).unwrap(), b"source");
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
}

#[cfg(unix)]
use std::os::unix::fs::symlink as link_dir;
#[cfg(windows)]
fn link_dir(target: &Path, link: &Path) -> std::io::Result<()> {
    // A directory junction also exercises the reparse-point check on
    // machines that do not grant permission to create symbolic links.
    let status = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg("New-Item -ItemType Junction -Path $env:TEST_LINK -Target $env:TEST_TARGET -ErrorAction Stop")
        .env("TEST_LINK", link)
        .env("TEST_TARGET", target)
        .output()?;
    assert!(status.status.success(), "{}", text(&status.stderr));
    Ok(())
}

#[cfg(any(unix, windows))]
#[test]
fn import_files_report_preserves_selected_and_unselected_modules_behind_nested_links() {
    let root = TempDir::new("import-files-nested-links");
    let tree = root.path().join("src");
    let shared = root.path().join("shared");
    let defs = root.path().join("defs");
    fs::create_dir(&tree).unwrap();
    fs::create_dir(&shared).unwrap();
    fs::create_dir_all(defs.join("Ext")).unwrap();
    link_dir(&shared, &tree.join("Catalogs")).unwrap();
    link_dir(&defs, &shared.join("X")).unwrap();
    let module = defs.join("Ext/ManagerModule.bsl");
    let original = b"// original module";
    fs::write(&module, original).unwrap();

    let source = format!("--base-dir={}", tree.display());
    let other = "Catalogs/Y/Ext/ManagerModule.bsl";
    for selected in ["Catalogs/X/Ext/ManagerModule.bsl", other] {
        let output = import_selected_with_report(&source, &module, selected);
        assert_eq!(fs::read(&module).unwrap(), original, "{selected}");
        assert_eq!(output.status.code(), Some(FAILED));
        assert!(output.stdout.is_empty());
        assert!(text(&output.stderr).contains("report overlaps"));
    }
    let receipt = root.path().join("result.json");
    fs::write(&receipt, b"previous").unwrap();
    let output = import_selected_with_report(&source, &receipt, other);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(fs::read(&module).unwrap(), original);
}

#[cfg(any(unix, windows))]
#[test]
fn import_files_report_refuses_an_input_link_cycle_before_overwrite() {
    let root = TempDir::new("import-files-link-cycle");
    let tree = root.path().join("src");
    fs::create_dir(&tree).unwrap();
    link_dir(&tree, &tree.join("loop")).unwrap();
    let report = root.path().join("result.json");
    fs::write(&report, b"previous").unwrap();
    let output = import_files_with_report(&format!("--base-dir={}", tree.display()), &report);
    assert_eq!(output.status.code(), Some(FAILED));
    assert!(output.stdout.is_empty());
    assert_eq!(fs::read(&report).unwrap(), b"previous");
}

#[cfg(any(unix, windows))]
#[test]
fn import_files_report_cannot_create_a_skipped_module_in_a_linked_directory() {
    let root = TempDir::new("import-files-linked-skip");
    let tree = root.path().join("src");
    let shared = root.path().join("shared");
    fs::create_dir(&tree).unwrap();
    fs::create_dir_all(shared.join("X/Ext")).unwrap();
    link_dir(&shared, &tree.join("Catalogs")).unwrap();
    let missing = shared.join("X/Ext/ManagerModule.bsl");
    let source = format!("--base-dir={}", tree.display());

    let output = import_files_with_report(&source, &missing);
    assert!(!missing.try_exists().unwrap());
    assert_eq!(output.status.code(), Some(FAILED));
    assert!(output.stdout.is_empty());
    assert!(text(&output.stderr).contains("report overlaps"));

    assert_import_files_report_can_be_reused(&source, &root.path().join("result.json"));
    assert!(!missing.try_exists().unwrap());
}

#[cfg(any(unix, windows))]
fn assert_import_protects_link_target(root: &Path, target: &Path) {
    let tree = root.join("src");
    let import = |report: &Path| {
        run(&[
            "--telemetry",
            "infobase",
            "config",
            "import",
            "--dbms=MSSQLServer",
            "--db-name=ibcmd_rs_dropin_test",
            "--platform=8.3.27.2214",
            &format!("--report={}", report.display()),
            tree.to_str().unwrap(),
        ])
    };
    let original = fs::read(target).unwrap();
    let output = import(target);
    assert_eq!(fs::read(target).unwrap(), original);
    assert_eq!(output.status.code(), Some(FAILED));
    assert!(output.stdout.is_empty());
    assert!(text(&output.stderr).contains("report overlaps"));

    // An unrelated report remains usable. The malformed root fails before SQL.
    let report = root.join("result.json");
    for attempt in 0..2 {
        if attempt == 1 {
            fs::write(&report, b"old").unwrap();
        }
        let output = import(&report);
        assert_eq!(output.status.code(), Some(FAILED));
        assert!(!output.stdout.is_empty(), "{}", text(&output.stderr));
        let json: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
        assert_eq!(json["operation"], "infobase config import");
        assert_eq!(json["ok"], false);
        let error = json["error"].as_str().unwrap();
        assert!(error.contains("Configuration.xml"), "{error}");
        assert_eq!(fs::read(target).unwrap(), original);
    }
}

#[cfg(unix)]
#[test]
fn config_import_report_protects_a_linked_descriptor() {
    let root = TempDir::new("import-linked-descriptor");
    let tree = root.path().join("src");
    let shared = root.path().join("shared");
    fs::create_dir(&tree).unwrap();
    fs::create_dir(&shared).unwrap();
    let target = shared.join("Configuration.xml");
    fs::write(&target, b"invalid xml").unwrap();
    let descriptor = tree.join("Configuration.xml");
    std::os::unix::fs::symlink("../shared/Configuration.xml", descriptor).unwrap();
    assert_import_protects_link_target(root.path(), &target);
}

#[cfg(any(unix, windows))]
#[test]
fn config_import_report_protects_a_linked_subdirectory() {
    let root = TempDir::new("import-linked-subdirectory");
    let tree = root.path().join("src");
    let shared = root.path().join("shared");
    fs::create_dir(&tree).unwrap();
    fs::create_dir(&shared).unwrap();
    fs::write(tree.join("Configuration.xml"), b"invalid xml").unwrap();
    let target = shared.join("X.xml");
    fs::write(&target, b"catalog descriptor").unwrap();
    link_dir(&shared, &tree.join("Catalogs")).unwrap();
    assert_import_protects_link_target(root.path(), &target);
}

#[cfg(any(unix, windows))]
#[test]
fn import_files_allows_a_linked_base_dir_but_protects_the_real_tree_and_report() {
    let root = TempDir::new("import-files-linked-base");
    let tree = root.path().join("src");
    let alias = root.path().join("alias");
    fs::create_dir(&tree).unwrap();
    link_dir(&tree, &alias).unwrap();
    let source = format!("--base-dir={}", alias.display());
    let receipts = root.path().join("receipts");
    fs::create_dir(&receipts).unwrap();
    let report = receipts.join("result.json");
    assert_import_files_report_can_be_reused(&source, &report);

    let inside = tree.join("result.json");
    let output = import_files_with_report(&source, &inside);
    assert_eq!(output.status.code(), Some(FAILED));
    assert!(text(&output.stderr).contains("report overlaps"));
    assert!(!inside.exists());

    let linked = root.path().join("linked");
    fs::write(&report, b"keep").unwrap();
    link_dir(&receipts, &linked).unwrap();
    let output = import_files_with_report(&source, &linked.join("result.json"));
    assert_eq!(output.status.code(), Some(FAILED));
    assert!(output.stdout.is_empty());
    assert!(linked.is_dir());
    assert_eq!(fs::read(&report).unwrap(), b"keep");
}

#[test]
fn import_files_report_preserves_the_source_tree() {
    let root = TempDir::new("import-files-tree-report");
    let source = format!("--base-dir={}", root.path().display());
    let descriptor = root.path().join("Configuration.xml");
    let xml = b"<MetaDataObject/>";
    fs::write(&descriptor, xml).unwrap();
    let output = import_files_with_report(&source, &descriptor);
    assert_eq!(fs::read(&descriptor).unwrap(), xml);
    assert_eq!(output.status.code(), Some(FAILED));

    let missing = root.path().join("Catalogs/X/Ext/ManagerModule.bsl");
    let output = import_files_with_report(&source, &missing);
    assert!(!missing.exists());
    assert_eq!(output.status.code(), Some(FAILED));
}

/// `infobase config import files` (Untru/ibcmd-rs#363): the platform's lines,
/// the files checked against `--base-dir` before any connection, what is not
/// served refused with exit code 1.
#[test]
fn import_files_checks_the_files_before_the_connection() {
    let out = TempDir::new("import-files");
    let tree = out.path().join("tree");
    for file in [
        "Configuration.xml",
        "Catalogs/X.xml",
        "Catalogs/X/Ext/ObjectModule.bsl",
    ] {
        let path = tree.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"x").unwrap();
    }
    let sparse = out.path().join("sparse");
    fs::create_dir_all(sparse.join("Catalogs/X/Ext")).unwrap();
    fs::write(sparse.join("Catalogs/X.xml"), b"x").unwrap();
    fs::write(sparse.join("Catalogs/X/Ext/ObjectModule.bsl"), b"x").unwrap();
    let base_dir = format!("--base-dir={}", tree.display());
    let sparse_dir = format!("--base-dir={}", sparse.display());
    fn line<'a>(extra: &[&'a str]) -> Vec<&'a str> {
        let mut args = vec![
            "infobase",
            "config",
            "import",
            "files",
            "--dbms=MSSQLServer",
            "--db-name=ibcmd_rs_dropin_test",
            "--db-user=sa",
        ];
        args.extend_from_slice(extra);
        args
    }

    // the command line
    assert_malformed(
        &line(&[&base_dir]),
        "Не указано значение параметра: файлы конфигурации для загрузки",
    );
    assert_malformed(
        &line(&[&base_dir, "--verify", "--no-check", "Catalogs/X.xml"]),
        "Параметры --verify и --no-check нельзя указывать вместе",
    );
    assert_malformed(
        &[
            "infobase",
            "config",
            "import",
            "--partial",
            tree.to_str().unwrap(),
        ],
        "Ошибка разбора параметра: --partial",
    );
    assert_refused(
        &line(&[&base_dir, "--extension=E", "Catalogs/X.xml"]),
        "Параметр `--extension` команды `infobase config import files`",
    );
    assert_refused(
        &line(&[&base_dir, "--base-free", "Catalogs/X.xml"]),
        "Параметр `--base-free` не применяется",
    );

    // the files, before any connection: the platform's first line, the
    // reason, and the exit code
    for (extra, code, needle) in [
        (
            vec![base_dir.as_str(), "../elsewhere.xml"],
            FAILED,
            "находится вне каталога",
        ),
        (
            vec![base_dir.as_str(), "Catalogs/Y.xml"],
            UNSUPPORTED,
            "удаление файлов и объектов частичной загрузкой не поддерживается",
        ),
        (
            vec![base_dir.as_str(), "Configuration.xml"],
            UNSUPPORTED,
            "частичная загрузка Configuration.xml не поддерживается",
        ),
    ] {
        let output = assert_exit(&line(&extra), code, needle);
        assert_eq!(
            text(&output.stdout),
            "[INFO] Импорт файлов конфигурации из XML...\n",
            "{extra:?}"
        );
    }
    // a listed file the directory lacks is skipped under `--partial`: with
    // nothing left the platform succeeds and writes nothing (8.5.1.1529),
    // before any connection here
    let output = assert_exit(
        &line(&[&sparse_dir, "--partial", "Catalogs/X/Ext/ManagerModule.bsl"]),
        0,
        "",
    );
    assert_eq!(
        text(&output.stdout),
        "[INFO] Импорт файлов конфигурации из XML...\n\
         [INFO] Импорт файлов конфигурации из XML успешно завершен\n"
    );
    let report = out.path().join("report.json");
    let report_arg = format!("--report={}", report.display());
    let output = assert_exit(
        &line(&[&base_dir, &report_arg, "Catalogs/Y.xml"]),
        UNSUPPORTED,
        "удаление",
    );
    assert!(!text(&output.stderr).contains("завершен с ошибкой"));
    let recorded: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(recorded["ok"], false);
    assert_eq!(recorded["operation"], "infobase config import files");

    // files it can place: it goes on, and stops at the connection (a user
    // without a password never reaches the server)
    for extra in [
        vec![
            base_dir.as_str(),
            "Catalogs/X/Ext/ObjectModule.bsl",
            "Catalogs/X.xml",
        ],
        vec![
            sparse_dir.as_str(),
            "--partial",
            "--no-check",
            "Catalogs/X/Ext/ObjectModule.bsl",
        ],
    ] {
        let output = assert_exit(
            &line(&extra),
            FAILED,
            "не указан пароль пользователя сервера СУБД",
        );
        assert_eq!(
            text(&output.stdout),
            "[INFO] Импорт файлов конфигурации из XML...\n"
        );
        let stderr = text(&output.stderr);
        assert_eq!(
            operation_stderr(&stderr).lines().next_back(),
            Some("[ERROR] Импорт файлов конфигурации из XML завершен с ошибкой"),
            "{stderr}"
        );
    }
}

#[test]
fn standalone_pid_apply_routes_only_in_an_opted_in_oracle_build() {
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .env("IBCMD_RS_STANDALONE_ORACLE", "relative-ibcmd")
            .args(args)
            .output()
            .unwrap()
    };
    let output = run(&[
        "infobase",
        "config",
        "apply",
        "--pid=42",
        "--dynamic=prompt",
    ]);
    if cfg!(feature = "platform-oracle") {
        assert_eq!(output.status.code(), Some(MALFORMED));
        assert!(text(&output.stderr).contains("IBCMD_RS_STANDALONE_ORACLE"));
    } else {
        assert_eq!(output.status.code(), Some(UNSUPPORTED));
        assert!(text(&output.stderr).contains("--pid"));
    }

    let output = run(&["infobase", "config", "apply", "--pid=42", "--help"]);
    assert!(output.status.success());
    assert!(text(&output.stdout).contains("Поддерживаемые режимы"));

    let output = run(&["infobase", "config", "apply", "--remote=ssh://localhost"]);
    assert_eq!(output.status.code(), Some(UNSUPPORTED));
    assert!(text(&output.stderr).contains("--remote"));
}

#[cfg(feature = "platform-oracle")]
#[test]
#[ignore = "requires a private ibsrv with an empty ConfigSave and no clients"]
fn standalone_pid_apply_matches_native_on_a_private_server() {
    let native = std::env::var_os("IBCMD_RS_STANDALONE_ORACLE").unwrap();
    let pid = std::env::var("IBCMD_RS_TEST_STANDALONE_PID")
        .unwrap()
        .parse::<u32>()
        .unwrap();
    assert_ne!(pid, 0);
    let pid_arg = format!("--pid={pid}");
    let args = [
        "infobase",
        "config",
        "apply",
        &pid_arg,
        "--dynamic=disable",
        "--session-terminate=disable",
    ];
    let run = |exe: &std::ffi::OsStr| {
        Command::new(exe)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    };
    let expected = run(&native);
    assert!(expected.status.success());
    assert!(text(&expected.stdout).contains("не требуется"));
    let actual = run(std::ffi::OsStr::new(env!("CARGO_BIN_EXE_ibcmd-rs")));
    assert_eq!(actual.status, expected.status);
    assert_eq!(actual.stdout, expected.stdout);
    assert_eq!(actual.stderr, expected.stderr);
}

#[test]
fn actual_file_extension_delete_removes_selected_registry_and_stage_without_touching_peers() {
    let scratch = TempDir::new("existing-extension-delete-cli");
    let load_fixture = |name: &str, dest: &Path| {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/file-infobase/extensions-8327")
            .join(name);
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(fs::File::open(path).unwrap())
            .read_to_end(&mut bytes)
            .unwrap();
        fs::create_dir_all(dest).unwrap();
        fs::write(dest.join("1Cv8.1CD"), &bytes).unwrap();
        bytes
    };

    // Case 1: delete first active extension, keep second byte-identical, then delete second.
    let applied_dir = scratch.path().join("applied");
    let original_applied = load_fixture("applied.1CD.gz", &applied_dir);
    let db_arg = format!("--db-path={}", applied_dir.display());
    let mut before_db = ibcmd_filedb::FileDb::open(&applied_dir).unwrap();
    let before_rows = before_db.rows("_EXTENSIONSINFO").unwrap();
    let before_cas = before_db.config_rows("CONFIGCAS").unwrap();
    let peer_row = before_rows[1].clone();
    drop(before_db);

    // Missing extension refuses cleanly with native message and exit 1, leaving DB untouched.
    let missing = run(&[
        "infobase",
        "config",
        "extension",
        "delete",
        &db_arg,
        "--name=NoSuchExtension",
    ]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(
        text(&missing.stderr).contains("расширение конфигурации 'NoSuchExtension' не найдено."),
        "{}",
        text(&missing.stderr)
    );
    assert_eq!(
        fs::read(applied_dir.join("1Cv8.1CD")).unwrap(),
        original_applied
    );

    // Delete first extension `ТестРасширение`.
    let del_first = run(&[
        "infobase",
        "config",
        "extension",
        "delete",
        &db_arg,
        "--name=ТестРасширение",
    ]);
    assert!(del_first.status.success(), "{}", text(&del_first.stderr));
    assert!(
        text(&del_first.stdout).contains("Удаление расширения: 'ТестРасширение' успешно завершено")
    );

    let mut after_first = ibcmd_filedb::FileDb::open(&applied_dir).unwrap();
    let after_rows = after_first.rows("_EXTENSIONSINFO").unwrap();
    assert_eq!(after_rows.len(), 1);
    assert_eq!(
        after_rows[0], peer_row,
        "remaining peer row must stay byte-identical"
    );
    assert_eq!(after_first.config_rows("CONFIGCAS").unwrap(), before_cas);
    drop(after_first);

    // Repeat delete returns exit 1 (missing).
    let repeat = run(&[
        "infobase",
        "config",
        "extension",
        "delete",
        &db_arg,
        "--name=ТестРасширение",
    ]);
    assert_eq!(repeat.status.code(), Some(1));

    // Delete the remaining extension -> empty registry, `extension list` succeeds with empty output.
    let del_second = run(&[
        "infobase",
        "config",
        "extension",
        "delete",
        &db_arg,
        "--name=ДругоеРасширение",
    ]);
    assert!(del_second.status.success(), "{}", text(&del_second.stderr));
    let listed = run(&["infobase", "config", "extension", "list", &db_arg]);
    assert!(listed.status.success(), "{}", text(&listed.stderr));
    assert!(text(&listed.stdout).trim().is_empty());

    // Case 2: delete extension with prepared stage in `mixed.1CD.gz` removes its 6 CONFIGCASSAVE rows.
    let mixed_dir = scratch.path().join("mixed");
    load_fixture("mixed.1CD.gz", &mixed_dir);
    let mixed_arg = format!("--db-path={}", mixed_dir.display());
    let mut mixed_before = ibcmd_filedb::FileDb::open(&mixed_dir).unwrap();
    assert_eq!(mixed_before.config_rows("CONFIGCASSAVE").unwrap().len(), 6);
    let mixed_cas = mixed_before.config_rows("CONFIGCAS").unwrap();
    drop(mixed_before);

    let del_mixed = run(&[
        "infobase",
        "config",
        "extension",
        "delete",
        &mixed_arg,
        "--name=ТестРасширение",
    ]);
    assert!(del_mixed.status.success(), "{}", text(&del_mixed.stderr));
    let mut mixed_after = ibcmd_filedb::FileDb::open(&mixed_dir).unwrap();
    assert!(mixed_after.config_rows("CONFIGCASSAVE").unwrap().is_empty());
    assert_eq!(mixed_after.config_rows("CONFIGCAS").unwrap(), mixed_cas);
    assert_eq!(mixed_after.rows("_EXTENSIONSINFO").unwrap().len(), 1);
}
