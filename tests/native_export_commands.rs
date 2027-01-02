//! Native query protocols measured on 8.5.1.1592; own tiny fixture only.
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Output},
};
// Native failure is -1; POSIX process status retains its low byte.
const FAILED: i32 = if cfg!(windows) { -1 } else { 255 };

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase")
}
fn lab(tag: &str) -> (crate::common::Scratch, PathBuf) {
    // IBCMD_TEST_KEEP_FIXTURES=1 keeps the lab for debugging.
    let root = crate::common::Scratch::adopt(std::env::temp_dir().join(format!(
        "native-export-{}-{tag}-{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    )));
    let db = root.join("db");
    fs::create_dir_all(&db).unwrap();
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(fixture().join("tiny.1CD.gz")).unwrap())
        .read_to_end(&mut bytes)
        .unwrap();
    fs::write(db.join("1Cv8.1CD"), bytes).unwrap();
    (root, db)
}
fn run(db: &Path, words: &[&str], options: &[OsString]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // A hidden console still has a code page. Detach to test the
        // no-console UTF-8 path independently of the test runner's locale.
        command.creation_flags(windows_sys::Win32::System::Threading::DETACHED_PROCESS);
    }
    command
        .args(["infobase", "config", "export"])
        .args(words)
        .arg(format!("--db-path={}", db.display()))
        .arg("--platform=8.5.1")
        .args(options)
        .output()
        .unwrap()
}
fn redirected_text(expected: &str) -> String {
    if cfg!(windows) {
        expected.replace('\n', "\r\n")
    } else {
        expected.to_owned()
    }
}
fn redirected_inventory(file: &[u8]) -> String {
    redirected_text(std::str::from_utf8(file.strip_prefix(b"\xef\xbb\xbf").unwrap()).unwrap())
}
fn opt(name: &str, value: &Path) -> OsString {
    let mut s = OsString::from(format!("--{name}="));
    s.push(value);
    s
}
fn ok(o: &Output) {
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(
        o.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
}
fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .map(Result::unwrap)
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            (
                e.path()
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
                fs::read(e.path()).unwrap(),
            )
        })
        .collect()
}
#[test]
fn info_stdout_and_directory_match_native_bytes_without_database_changes() {
    let (root, db) = lab("info");
    let before = fs::read(db.join("1Cv8.1CD")).unwrap();
    let expected = fs::read(fixture().join("tiny-xml/ConfigDumpInfo.xml")).unwrap();
    let stdout = run(&db, &["info"], &[]);
    ok(&stdout);
    assert_eq!(stdout.stdout, redirected_inventory(&expected).as_bytes());
    let out = root.join("info");
    fs::create_dir(&out).unwrap();
    let output = run(&db, &["info"], &[opt("out", &out)]);
    ok(&output);
    assert_eq!(fs::read(out.join("ConfigDumpInfo.xml")).unwrap(), expected);
    assert_eq!(output.stdout,"[INFO] Получение информации о состоянии конфигурации информационной базы...\n[INFO] Получение информации о состоянии конфигурации информационной базы успешно завершено.\n".as_bytes());
    assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
}
#[test]
fn status_protocol_and_reference_changes_match_native() {
    let (root, db) = lab("status");
    let current = run(&db, &["info"], &[]);
    ok(&current);
    let xml = String::from_utf8(current.stdout).unwrap();
    let reference = root.join("base.xml");
    fs::write(&reference, &xml).unwrap();
    let same = run(&db, &["status"], &[opt("base", &reference)]);
    ok(&same);
    assert!(same.stdout.is_empty());
    let target = root.join("status.txt");
    ok(&run(
        &db,
        &["status"],
        &[opt("base", &reference), opt("out", &target)],
    ));
    assert_eq!(fs::read(&target).unwrap(), b"\xef\xbb\xbf");
    let changed = xml.replace("c57df04f818190488e0bdade6c7ca93900000000", &"0".repeat(40));
    assert_ne!(changed, xml);
    fs::write(&reference, changed).unwrap();
    for (extra, expected) in [
        (
            vec![],
            "modified: CommonModule.ФайловаяБазаПроверка.Module\n",
        ),
        (
            vec![OsString::from("--short")],
            "M: CommonModule.ФайловаяБазаПроверка.Module\n",
        ),
    ] {
        let mut args = vec![opt("base", &reference)];
        args.extend(extra);
        let output = run(&db, &["status"], &args);
        ok(&output);
        assert_eq!(output.stdout, redirected_text(expected).as_bytes());
        args.push(opt("out", &target));
        ok(&run(&db, &["status"], &args));
        assert_eq!(
            fs::read(&target).unwrap(),
            format!("\u{feff}{}", redirected_text(expected)).into_bytes()
        );
    }
    fs::write(
        &reference,
        xml.replace(
            "CommonModule.ФайловаяБазаПроверка\"",
            "CommonModule.PreviousName\"",
        ),
    )
    .unwrap();
    let renamed = run(&db, &["status"], &[opt("base", &reference)]);
    ok(&renamed);
    assert_eq!(
        renamed.stdout,
        redirected_text("modified: all\n").as_bytes()
    );
}
#[test]
fn objects_select_only_native_files_and_fail_before_writing_unknown_objects() {
    let (root, db) = lab("objects");
    let out = root.join("out");
    let output = run(
        &db,
        &["objects"],
        &[opt("out", &out), "CommonModule.ФайловаяБазаПроверка".into()],
    );
    ok(&output);
    let expected = tree(&fixture().join("tiny-xml"))
        .into_iter()
        .filter(|(name, _)| name.starts_with("CommonModules/"))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(tree(&out), expected);
    let absent = root.join("absent");
    let output = run(
        &db,
        &["objects"],
        &[opt("out", &absent), "CommonModule.NoSuchLabObject".into()],
    );
    assert_eq!(output.status.code(), Some(FAILED));
    assert!(!absent.exists());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "[ERROR] Операция невозможна, при выполнении экспорта объектов конфигурации в XML обнаружены ошибки: Объект метаданных CommonModule.NoSuchLabObject не существует в конфигурации.\n"
    );
}
#[test]
fn native_base_noop_creates_no_directory_and_conflict_precedes_database_read() {
    let (root, db) = lab("base");
    let current = run(&db, &["info"], &[]);
    ok(&current);
    let base = root.join("base.xml");
    fs::write(&base, current.stdout).unwrap();
    let out = root.join("out");
    let output = run(
        &db,
        &[],
        &[opt("base", &base), out.clone().into_os_string()],
    );
    ok(&output);
    assert!(!out.exists());
    let output = run(
        &root.join("does-not-exist"),
        &[],
        &[opt("base", &base), "--sync".into(), out.into_os_string()],
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(
        output.stderr,
        "Опции base и sync не могут быть использованы одновременно.\n".as_bytes()
    );
}
#[test]
fn malformed_status_and_invalid_file_target_match_native_exit_codes() {
    let (root, db) = lab("errors");
    let missing = run(&db, &["status"], &[]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(missing.stdout.is_empty());
    assert_eq!(
        missing.stderr,
        "Не указан путь к файлу ConfigDumpInfo.xml\n".as_bytes()
    );
    let info = run(&db, &["info"], &[]);
    ok(&info);
    let base = root.join("base.xml");
    fs::write(&base, info.stdout).unwrap();
    let target = root.join("dir");
    fs::create_dir(&target).unwrap();
    let error = run(&db, &["status"], &[opt("base", &base), opt("out", &target)]);
    assert_eq!(error.status.code(), Some(FAILED));
    assert_eq!(error.stderr,"[ERROR] Операция невозможна, при вычислении изменений конфигурации информационной базы относительно ранее сохраненного состояния обнаружены ошибки: Ошибка приемника потока\n".as_bytes());
    assert!(!fs::read_dir(&root).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".ibcmd-export-")
    }));
}

#[test]
fn status_directory_target_does_not_mask_input_or_inventory_errors() {
    let (root, db) = lab("status-error-order");
    let target = root.join("out");
    fs::create_dir(&target).unwrap();
    let base = root.join("base.xml");
    for contents in [None, Some(b"invalid inventory".as_slice())] {
        if let Some(contents) = contents {
            fs::write(&base, contents).unwrap();
        }
        let ordinary = run(&db, &["status"], &[opt("base", &base)]);
        let directory = run(&db, &["status"], &[opt("base", &base), opt("out", &target)]);
        assert_eq!(ordinary.status.code(), Some(FAILED));
        assert_eq!(directory.status.code(), Some(FAILED));
        assert_eq!(directory.stderr, ordinary.stderr);
        assert!(!String::from_utf8_lossy(&directory.stderr).contains("Ошибка приемника потока"));
    }
    let bad = root.join("malformed.1CD");
    fs::write(&bad, b"not a database").unwrap();
    let ordinary = run(&bad, &["status"], &[opt("base", &base)]);
    let directory = run(
        &bad,
        &["status"],
        &[opt("base", &base), opt("out", &target)],
    );
    assert_eq!(directory.status.code(), Some(FAILED));
    assert_eq!(directory.stderr, ordinary.stderr);
    assert!(tree(&target).is_empty());
    assert!(!fs::read_dir(&root).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".ibcmd-export-")
    }));
}

#[test]
fn sync_failure_has_no_success_period_before_error_suffix() {
    let (root, db) = lab("sync-failure-punctuation");
    let target = root.join("out");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("ConfigDumpInfo.xml"), b"invalid").unwrap();
    let output = run(&db, &[], &["--sync".into(), target.into_os_string()]);
    assert_eq!(output.status.code(), Some(FAILED));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.ends_with("завершен с ошибкой\n"), "{stderr}");
    assert!(!stderr.contains("завершен. с ошибкой"));
}

#[test]
fn query_file_target_never_reinterprets_directory_required_spelling() {
    let (root, db) = lab("query-directory-spelling");
    let base = root.join("base.xml");
    fs::write(&base, run(&db, &["info"], &[]).stdout).unwrap();
    let sentinel = root.join("sentinel.txt");
    fs::write(&sentinel, b"untouched").unwrap();
    let absent = root.join("must-not-exist");
    let separators = if cfg!(windows) {
        vec!["/", "\\"]
    } else {
        vec!["/"]
    };
    for target in [&sentinel, &absent] {
        for separator in &separators {
            for suffix in [format!("{separator}."), separator.to_string()] {
                let mut spelling = target.as_os_str().to_owned();
                spelling.push(suffix);
                let output = run(
                    &db,
                    &["status"],
                    &[opt("base", &base), opt("out", Path::new(&spelling))],
                );
                assert_eq!(output.status.code(), Some(FAILED));
            }
        }
    }
    let traversal = root.join("missing/../sentinel.txt");
    let output = run(
        &db,
        &["status"],
        &[opt("base", &base), opt("out", &traversal)],
    );
    assert_eq!(output.status.code(), Some(FAILED));
    assert_eq!(fs::read(&sentinel).unwrap(), b"untouched");
    assert!(!absent.exists());
    assert!(!root.join("missing").exists());
}

#[cfg(unix)]
#[test]
fn query_output_resolves_directory_aliases_but_rejects_leaf_links() {
    use std::os::unix::fs::symlink;
    let (root, db) = lab("query-alias");
    let real = root.join("real");
    let alias = root.join("alias");
    fs::create_dir_all(real.join("info")).unwrap();
    symlink(&real, &alias).unwrap();
    let info = run(&db, &["info"], &[opt("out", &alias.join("info"))]);
    ok(&info);
    let base = real.join("info/ConfigDumpInfo.xml");
    assert_eq!(
        fs::read(&base).unwrap(),
        fs::read(fixture().join("tiny-xml/ConfigDumpInfo.xml")).unwrap()
    );
    let target = alias.join("missing/nested/chosen-name.txt");
    ok(&run(
        &db,
        &["status"],
        &[opt("base", &base), opt("out", &target)],
    ));
    assert_eq!(
        fs::read(real.join("missing/nested/chosen-name.txt")).unwrap(),
        b"\xef\xbb\xbf"
    );
    let sentinel = real.join("sentinel");
    fs::write(&sentinel, b"untouched").unwrap();
    let linked = alias.join("linked.txt");
    symlink(&sentinel, &linked).unwrap();
    let dangling = alias.join("dangling.txt");
    symlink(real.join("must-not-exist"), &dangling).unwrap();
    for leaf in [&linked, &dangling] {
        let output = run(&db, &["status"], &[opt("base", &base), opt("out", leaf)]);
        assert_eq!(output.status.code(), Some(FAILED));
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("linked output path is not allowed")
        );
        assert!(fs::symlink_metadata(leaf).unwrap().file_type().is_symlink());
    }
    assert_eq!(fs::read(&sentinel).unwrap(), b"untouched");
    assert!(!real.join("must-not-exist").exists());
}

fn recorded_lab(case: &str) -> (crate::common::Scratch, PathBuf, PathBuf) {
    let root = crate::common::Scratch::adopt(std::env::temp_dir().join(format!(
        "native-export-recorded-{}-{}",
        case,
        uuid::Uuid::new_v4()
    )));
    let db = root.join("db");
    fs::create_dir_all(&db).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/native-export-commands")
        .join(case);
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(fixture.join("database.1CD.gz")).unwrap())
        .read_to_end(&mut bytes)
        .unwrap();
    fs::write(db.join("1Cv8.1CD"), bytes).unwrap();
    (root, db, fixture)
}

#[cfg(windows)]
#[test]
fn redirected_payloads_match_windows_native_console_bytes() {
    use sha2::{Digest, Sha256};
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::CREATE_NEW_CONSOLE;

    let (root, db, _) = recorded_lab("change");
    // cmd creates a fresh console so chcp does not change the test runner.
    // The payload is redirected by cmd, never decoded by PowerShell or Rust.
    let script = concat!(
        "@echo off\r\n",
        "chcp %1 >code-page.txt || exit /b 127\r\n",
        "\"%IBCMD_RS_CONSOLE_TEST_EXE%\" infobase config export info ",
        "--platform=8.5.1.1529 --db-path=\"%IBCMD_RS_CONSOLE_TEST_DB%\" >info.bin\r\n",
        "if errorlevel 1 exit /b 1\r\n",
        "\"%IBCMD_RS_CONSOLE_TEST_EXE%\" infobase config export status ",
        "--platform=8.5.1.1529 --db-path=\"%IBCMD_RS_CONSOLE_TEST_DB%\" ",
        "--base=\"%IBCMD_RS_CONSOLE_TEST_BASE%\" >status.bin\r\n",
        "if errorlevel 1 exit /b 1\r\n",
        "\"%IBCMD_RS_CONSOLE_TEST_EXE%\" infobase config export status ",
        "--platform=8.5.1.1529 --db-path=\"%IBCMD_RS_CONSOLE_TEST_DB%\" ",
        "--base=\"%IBCMD_RS_CONSOLE_TEST_BASE%\" --out=status.txt\r\n",
        "exit /b %errorlevel%\r\n",
    );
    fs::write(root.join("probe.cmd"), script).unwrap();
    for (page, info_expected, status_expected) in [
        (
            "866",
            "f666bcf0964810251b5c1fd06922acc93e7807bb823d3123e65d004464fbf331",
            "0a2590629fb757522f9c2760379710c98a5e5f81be70fa121cdd839d6f1dc41f",
        ),
        (
            "65001",
            "b6c3307cec55aad6fbc6ff46fd5131cb466a1b05b1a20392b935fd5d9b0b41e0",
            "926fc64fffbdc671856d7dbc2968b5a7bebf645e506204d2fd8d5ed7178b268c",
        ),
    ] {
        let output = Command::new("cmd.exe")
            .current_dir(&*root)
            .args(["/D", "/C", "probe.cmd", page])
            .creation_flags(CREATE_NEW_CONSOLE)
            .env("IBCMD_RS_CONSOLE_TEST_EXE", env!("CARGO_BIN_EXE_ibcmd-rs"))
            .env("IBCMD_RS_CONSOLE_TEST_DB", &db)
            .env(
                "IBCMD_RS_CONSOLE_TEST_BASE",
                fixture().join("tiny-xml/ConfigDumpInfo.xml"),
            )
            .status()
            .unwrap();
        assert!(output.success(), "console probe {page}: {output}");
        let actual_page = fs::read(root.join("code-page.txt")).unwrap();
        assert!(
            String::from_utf8_lossy(&actual_page)
                .trim_end()
                .ends_with(page)
        );
        for (name, expected) in [
            ("info.bin", info_expected),
            ("status.bin", status_expected),
            (
                "status.txt",
                "c77308aec54303f879445d2645daafcbc2e989c496234dfd2e3c829f079709b4",
            ),
        ] {
            let bytes = fs::read(root.join(name)).unwrap();
            assert_eq!(
                format!("{:x}", Sha256::digest(&bytes)),
                expected,
                "{page} {name}"
            );
        }
    }
}

#[test]
fn real_native_change_add_delete_rename_matrix_is_byte_exact() {
    for case in ["change", "add", "delete", "rename"] {
        let (root, db, recorded) = recorded_lab(case);
        let info = run(&db, &["info"], &[]);
        ok(&info);
        let expected = fs::read(recorded.join("full/ConfigDumpInfo.xml")).unwrap();
        assert_eq!(
            info.stdout,
            redirected_inventory(&expected).as_bytes(),
            "{case} info"
        );
        let base = fixture().join("tiny-xml/ConfigDumpInfo.xml");
        let status = run(&db, &["status"], &[opt("base", &base)]);
        ok(&status);
        assert_eq!(
            status.stdout,
            redirected_text(&fs::read_to_string(recorded.join("status.txt")).unwrap()).as_bytes(),
            "{case} status"
        );
        let out = root.join("base");
        let output = run(
            &db,
            &[],
            &[opt("base", &base), out.clone().into_os_string()],
        );
        if matches!(case, "delete" | "rename") {
            assert_eq!(output.status.code(), Some(FAILED));
            assert!(!out.exists());
            assert_eq!(output.stderr,"[ERROR] Операция невозможна, при выполнении экспорта изменений конфигурации в XML обнаружены ошибки: Требуется экспортировать конфигурацию полностью.\n".as_bytes());
        } else {
            ok(&output);
            assert_eq!(tree(&out), tree(&recorded.join("base")), "{case} base");
        }
        let sync = root.join("sync");
        for (name, bytes) in tree(&fixture().join("tiny-xml")) {
            let target = sync.join(name);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(target, bytes).unwrap();
        }
        let before = tree(&sync);
        let output = run(&db, &[], &["--sync".into(), sync.clone().into_os_string()]);
        if matches!(case, "delete" | "rename") {
            assert_eq!(output.status.code(), Some(FAILED));
            assert_eq!(tree(&sync), before);
        } else {
            ok(&output);
            assert_eq!(tree(&sync), tree(&recorded.join("full")), "{case} sync");
        }
    }
}
#[test]
fn native_recursion_and_configuration_selection_match_recorded_files() {
    let (root, db, recorded) = recorded_lab("owned");
    for (tag, flags) in [
        ("shallow", vec![]),
        ("recursive", vec![OsString::from("--recursive")]),
    ] {
        let out = root.join(tag);
        let mut args = vec![opt("out", &out)];
        args.extend(flags);
        args.push("Catalog.CorpusList".into());
        let output = run(&db, &["objects"], &args);
        ok(&output);
        assert_eq!(tree(&out), tree(&recorded.join(tag)), "{tag}");
    }
    let (root, db) = lab("configuration-recursion");
    let out = root.join("recursive");
    let output = run(
        &db,
        &["objects"],
        &[
            opt("out", &out),
            "--recursive".into(),
            "Configuration.Configuration".into(),
        ],
    );
    ok(&output);
    let mut expected = tree(&fixture().join("tiny-xml"));
    expected.remove("ConfigDumpInfo.xml");
    assert_eq!(tree(&out), expected);
}
#[test]
#[cfg(unix)]
fn linked_object_output_is_rejected_without_writing_outside_destination() {
    let (root, db) = lab("links");
    let out = root.join("out");
    let outside = root.join("outside");
    fs::create_dir(&out).unwrap();
    fs::create_dir(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, out.join("CommonModules")).unwrap();
    let result = run(
        &db,
        &["objects"],
        &[opt("out", &out), "CommonModule.ФайловаяБазаПроверка".into()],
    );
    assert_eq!(result.status.code(), Some(FAILED));
    assert!(tree(&outside).is_empty());
}

#[test]
fn interrupted_cf_overwrite_protects_recovery_files_from_other_exporters() {
    use ibcmd_xml::source_tree::{OVERWRITE_PENDING, OVERWRITE_RECOVERY};

    let (root, db) = lab("interrupted-overwrite");
    let out = root.join("out");
    let scratch = format!(".ibcmd-export-{}", uuid::Uuid::new_v4());
    let old = out.join(&scratch).join("old");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("Configuration.xml"), b"only original").unwrap();
    fs::write(out.join(OVERWRITE_PENDING), format!("pending\n{scratch}\n")).unwrap();
    fs::write(out.join("Configuration.xml"), b"partly published").unwrap();
    let before = tree(&out);
    let refused = |output: Output| {
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{error}");
        assert!(error.contains(OVERWRITE_PENDING), "{error}");
        assert!(error.contains(OVERWRITE_RECOVERY), "{error}");
        assert_eq!(tree(&out), before);
    };
    refused(run(
        &db,
        &["objects"],
        &[opt("out", &out), "CommonModule.ФайловаяБазаПроверка".into()],
    ));
    refused(run(&db, &["info"], &[opt("out", &out)]));
    refused(run(
        &db,
        &["status"],
        &[
            opt("base", &fixture().join("tiny-xml/ConfigDumpInfo.xml")),
            opt("out", &out.join("status.txt")),
        ],
    ));
    refused(run(
        &db,
        &["objects", "--archive"],
        &[
            opt("out", &out.join("objects.zip")),
            "CommonModule.ФайловаяБазаПроверка".into(),
        ],
    ));
    refused(
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["mssql-dump-config", "--file-infobase"])
            .arg(&db)
            .args([
                "--main-configuration",
                "--platform=8.5.1",
                "--extract-metadata-xml",
                "--extract-module-text",
                "--no-binary-rows",
                "--overwrite",
                "-o",
            ])
            .arg(&out)
            .output()
            .unwrap(),
    );
}

fn custom_configuration_export(db: &Path, out: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["mssql-dump-config", "--file-infobase"])
        .arg(db)
        .args([
            "--object",
            "Configuration",
            "--main-configuration",
            "--platform",
            "8.5.1",
            "--extract-metadata-xml",
            "--extract-module-text",
            "--no-binary-rows",
            "-o",
        ])
        .arg(out)
        .output()
        .unwrap()
}

#[test]
fn custom_configuration_object_selection_keeps_its_existing_scope() {
    let (root, db) = lab("custom-config");
    let out = root.join("out");
    let result = custom_configuration_export(&db, &out);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let mut actual = tree(&out);
    actual.remove("manifest.json");
    assert_eq!(
        actual,
        BTreeMap::from([(
            "Configuration.xml".to_owned(),
            fs::read(fixture().join("tiny-xml/Configuration.xml")).unwrap()
        )])
    );
}

#[test]
fn native_version_comparison_ignores_xml_header_and_requires_object_names() {
    let (root, db) = lab("header");
    let current = run(&db, &["info"], &[]);
    ok(&current);
    let xml = String::from_utf8(current.stdout).unwrap();
    let reference = root.join("older.xml");
    fs::write(
        &reference,
        xml.replace("version=\"2.21\"", "version=\"2.20\""),
    )
    .unwrap();
    let status = run(&db, &["status"], &[opt("base", &reference)]);
    ok(&status);
    assert!(status.stdout.is_empty());
    let out = root.join("out");
    let export = run(
        &db,
        &[],
        &[opt("base", &reference), out.clone().into_os_string()],
    );
    ok(&export);
    assert!(!out.exists());
    // Native 8.5.1.1592 keeps a changed row incremental even with a 2.20 reference header.
    let changed = xml
        .replace("version=\"2.21\"", "version=\"2.20\"")
        .replace("c57df04f818190488e0bdade6c7ca93900000000", &"0".repeat(40));
    fs::write(&reference, changed).unwrap();
    ok(&run(
        &db,
        &[],
        &[opt("base", &reference), out.clone().into_os_string()],
    ));
    let written = tree(&out);
    assert_eq!(written.len(), 2);
    assert_eq!(
        written["ConfigDumpInfo.xml"],
        fs::read(fixture().join("tiny-xml/ConfigDumpInfo.xml")).unwrap()
    );
    let module = "CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl";
    assert_eq!(
        written[module],
        fs::read(fixture().join("tiny-xml").join(module)).unwrap()
    );
    let objects = run(&db, &["objects"], &[opt("out", &out)]);
    assert_eq!(objects.status.code(), Some(2));
    assert!(objects.stdout.is_empty());
    assert_eq!(
        objects.stderr,
        "Не указано ни одного объекта метаданных.\n".as_bytes()
    );
}

#[test]
fn empty_published_inventory_matches_native_and_malformed_nonempty_stays_closed() {
    let (root, db) = lab("empty-info");
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(fixture().join("empty.1CD.gz")).unwrap())
        .read_to_end(&mut bytes)
        .unwrap();
    fs::write(db.join("1Cv8.1CD"), bytes).unwrap();
    for (platform, version) in [("8.3.27", "2.20"), ("8.5.1", "2.21")] {
        let output = run(&db, &["info"], &[format!("--platform={platform}").into()]);
        ok(&output);
        let expected = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "tests/fixtures/native-export-commands/empty-info-{version}.xml"
        )))
        .unwrap();
        assert_eq!(output.stdout, redirected_inventory(&expected).as_bytes());
    }
    // Default platform resolution must also tolerate a genuinely empty table.
    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .env_remove("IBCMD_RS_PLATFORM")
        .args(["infobase", "config", "export", "info"])
        .arg(opt("db-path", &db))
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        output.stdout,
        redirected_inventory(
            &fs::read(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/native-export-commands/empty-info-2.20.xml")
            )
            .unwrap()
        )
        .as_bytes()
    );
    let warning = format!(
        "warning: no platform is configured for {}; assuming 8.3.27 (XML 2.20). Name it with --platform, a [[database]] entry or `platform` in ibcmd-rs.toml, or IBCMD_RS_PLATFORM.\n",
        fs::canonicalize(&db).unwrap().display()
    );
    assert_eq!(output.stderr, warning.as_bytes());
    let bad = root.join("malformed.1CD");
    fs::write(&bad, b"not a file database").unwrap();
    let output = run(&bad, &["info"], &[]);
    assert_eq!(output.status.code(), Some(FAILED));
    assert!(output.stdout.is_empty());
}

#[test]
fn empty_query_outputs_fail_before_database_read_or_cwd_publication() {
    let (root, db) = lab("empty-object-output");
    let cwd = root.join("selected-cwd");
    fs::create_dir_all(cwd.join("CommonModules")).unwrap();
    let sentinel = cwd.join("CommonModules/ФайловаяБазаПроверка.xml");
    fs::write(&sentinel, b"keep this source").unwrap();
    for database in [&db, &root.join("missing-db")] {
        for out in [
            vec![OsString::from("--out=")],
            vec!["--out".into(), "".into()],
        ] {
            let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
                .current_dir(&cwd)
                .args(["infobase", "config", "export", "objects"])
                .arg(opt("db-path", database))
                .arg("--platform=8.5.1")
                .args(out)
                .arg("CommonModule.ФайловаяБазаПроверка")
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(2));
            assert!(output.stdout.is_empty());
            assert!(
                String::from_utf8_lossy(&output.stderr)
                    .contains("Не указано значение параметра: out")
            );
            assert_eq!(fs::read(&sentinel).unwrap(), b"keep this source");
            assert_eq!(tree(&cwd).len(), 1);
        }
    }
}

#[test]
fn query_failure_reports_replace_stale_success_and_preserve_original_error() {
    let (root, db) = lab("failure-reports");
    let base = root.join("malformed-reference.xml");
    fs::write(&base, b"not inventory XML").unwrap();
    let report = root.join("report.json");
    for (command, options) in [
        (
            "objects",
            vec![
                opt("out", &root.join("objects")),
                "CommonModule.NoSuchObject".into(),
            ],
        ),
        ("status", vec![opt("base", &base)]),
        ("info", vec![opt("out", &root.join("missing-directory"))]),
    ] {
        fs::write(&report, br#"{"operation":"previous run","ok":true}"#).unwrap();
        let mut options = options;
        options.push(opt("report", &report));
        let output = run(&db, &[command], &options);
        assert_eq!(output.status.code(), Some(FAILED));
        let value: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
        assert_eq!(value["ok"], false);
        assert_eq!(
            value["operation"],
            format!("infobase config export {command}")
        );
        let message = value["error"].as_str().unwrap();
        assert!(!message.is_empty());
        assert!(String::from_utf8_lossy(&output.stderr).contains(message));
    }
    let invalid_report = root.join("report-directory");
    fs::create_dir(&invalid_report).unwrap();
    fs::write(invalid_report.join("keep"), b"unchanged").unwrap();
    let output = run(
        &db,
        &["objects"],
        &[
            opt("out", &root.join("out")),
            opt("report", &invalid_report),
            "CommonModule.NoSuchObject".into(),
        ],
    );
    assert_eq!(output.status.code(), Some(FAILED));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Объект метаданных CommonModule.NoSuchObject не существует"));
    assert!(stderr.contains("failed to write the report"));
    assert_eq!(fs::read(invalid_report.join("keep")).unwrap(), b"unchanged");
}

#[cfg(unix)]
#[test]
fn object_root_and_ancestor_links_are_rejected_before_any_target_file_changes() {
    use std::os::unix::fs::symlink;
    let (root, db) = lab("object-root-aliases");
    for nested in [false, true] {
        let tag = if nested { "ancestor" } else { "root" };
        let target = root.join(format!("{tag}-target"));
        fs::create_dir(&target).unwrap();
        let alias = root.join(format!("{tag}-alias"));
        symlink(&target, &alias).unwrap();
        let (out, actual) = if nested {
            fs::create_dir(target.join("nested")).unwrap();
            (alias.join("nested"), target.join("nested"))
        } else {
            (alias, target.clone())
        };
        fs::create_dir(actual.join("CommonModules")).unwrap();
        let sentinel = actual.join("CommonModules/ФайловаяБазаПроверка.xml");
        fs::write(&sentinel, b"keep target bytes").unwrap();
        let before = tree(&target);
        let report = root.join(format!("{tag}-report.json"));
        let output = run(
            &db,
            &["objects"],
            &[
                opt("out", &out),
                opt("report", &report),
                "CommonModule.ФайловаяБазаПроверка".into(),
            ],
        );
        assert_eq!(output.status.code(), Some(FAILED));
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("linked output path is not allowed")
        );
        assert_eq!(tree(&target), before);
        let value: serde_json::Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
        assert_eq!(value["ok"], false);
    }
}

#[test]
fn sync_with_equal_versions_skips_conversion_and_preserves_local_edits() {
    let (root, db) = lab("sync-edited-descriptor");
    assert_unchanged_sync(&root, &db, None, None);
}

#[test]
fn sync_warns_about_an_unknown_tail_even_without_conversion() {
    for id in [
        "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.0",
        "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.9",
        "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.a",
    ] {
        check_unknown_tail(id);
    }
}

fn check_unknown_tail(id: &str) {
    let (root, db) = lab("sync-unknown-tail");
    let mut source = ibcmd_filedb::FileDb::open(&db).unwrap();
    let mut rows = source.config_rows("CONFIG").unwrap();
    drop(source);
    let mut row = rows[0].clone();
    row.file_name = id.into();
    row.binary = ibcmd_module_blob::deflate_raw(b"unknown").unwrap();
    row.data_size = row.binary.len() as u64;
    rows.push(row);
    replace_config_with_fresh_versions(&db, rows);
    move_to_uncounted_tail(&db, id);

    let out = root.join("tree");
    let report = root.join("sync.json");
    let check = |output: Output| {
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        assert!(
            stderr.contains("unknown_storage_row") && stderr.contains(id),
            "{stderr}"
        );
    };
    check(run(&db, &[], &[out.clone().into_os_string()]));
    fs::write(out.join("Configuration.xml"), b"local edit").unwrap();
    let before = tree(&out);
    check(run(
        &db,
        &["--sync"],
        &[opt("report", &report), out.clone().into_os_string()],
    ));
    let value: serde_json::Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
    assert!(value["warnings"].to_string().contains(id));
    assert_eq!(value["incremental"]["reads"]["conversion_rows"], 0);
    assert_eq!(value["incremental"]["written_files"], 0);
    assert_eq!(tree(&out), before);
}

#[test]
fn sync_matches_a_stored_row_with_a_nil_version_and_keeps_local_edits() {
    use ibcmd_rs::metadata_model::brace::Brace;

    let (root, db) = lab("sync-nil");
    let language = "9a236262-c0b7-41e5-a4f6-48c9778f198e";
    mutate_descriptor(&db, "versions", |versions| {
        let pair = versions.as_list_mut().unwrap()[2..]
            .chunks_exact_mut(2)
            .find(|pair| pair[0].as_str() == Some(language))
            .unwrap();
        pair[1] = Brace::nil_uuid();
    });
    let out = root.join("tree");
    ok(&run(&db, &[], &[out.clone().into_os_string()]));
    let info = fs::read_to_string(out.join("ConfigDumpInfo.xml")).unwrap();
    let line = info.lines().find(|line| line.contains(language)).unwrap();
    assert!(!line.contains("configVersion"), "{line}");
    fs::write(out.join("Languages/English.xml"), "local edit").unwrap();
    let before = tree(&out);
    ok(&run(&db, &["--sync"], &[out.clone().into_os_string()]));
    assert_eq!(tree(&out), before);
}

#[test]
fn sync_skips_an_uncounted_versions_tail_when_the_inventory_matches() {
    const LANGUAGE: &str = "9a236262-c0b7-41e5-a4f6-48c9778f198e";
    let (root, db) = lab("sync-tail");
    move_to_uncounted_tail(&db, LANGUAGE);
    assert_unchanged_sync(
        &root,
        &db,
        Some((LANGUAGE, "Languages/English.xml")),
        Some("uncounted_config_version"),
    );
    let report = fs::read(root.join("sync.json")).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&report).unwrap();
    let warnings = value["warnings"].to_string();
    assert!(warnings.contains("uncounted_config_version") && warnings.contains(LANGUAGE));
}

fn move_to_uncounted_tail(db: &Path, id: &str) {
    use ibcmd_rs::metadata_model::brace::Brace;

    mutate_descriptor(db, "versions", |versions| {
        let fields = versions.as_list_mut().unwrap();
        let pairs = &mut fields[2..];
        let index = pairs
            .chunks_exact(2)
            .position(|pair| pair[0].as_str() == Some(id))
            .unwrap();
        pairs[2 * index..].rotate_left(2);
        let counted = pairs.len() / 2 - 1;
        fields[1] = Brace::num(counted as i64);
    });
}

#[test]
fn sync_skips_the_vendor_file_when_the_inventory_matches() {
    use crate::export_base_sync::properties::{VENDOR, vendor_rows};

    const CONFIG: &str = "afb733a6-eae8-418b-b73c-fb9eb581e093";
    let (root, db) = lab("sync-vendor");
    let supplier = fs::read(crate::common::fixture("choice_list_dates").join("input.cf")).unwrap();
    let mut source = ibcmd_filedb::FileDb::open(&db).unwrap();
    let mut rows = source.config_rows("CONFIG").unwrap();
    drop(source);
    let config = rows.iter().find(|row| row.file_name == CONFIG).unwrap();
    for (name, bytes) in vendor_rows(CONFIG, &config.binary, &supplier).unwrap() {
        let mut row = rows[0].clone();
        row.file_name = name;
        row.binary = bytes;
        row.data_size = row.binary.len() as u64;
        rows.push(row);
    }
    replace_config_with_fresh_versions(&db, rows);
    assert_unchanged_sync(
        &root,
        &db,
        Some((VENDOR, "Ext/ParentConfigurations/Supplier.cf")),
        None,
    );
}

fn assert_unchanged_sync(
    root: &Path,
    db: &Path,
    unlisted_file: Option<(&str, &str)>,
    warning: Option<&str>,
) {
    let check = |output: &Output| {
        if let Some(code) = warning {
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{stderr}");
            assert!(
                stderr.contains(code) && stderr.contains(unlisted_file.unwrap().0),
                "{stderr}"
            );
        } else {
            ok(output);
        }
    };
    let out = root.join("tree");
    check(&run(db, &[], &[out.clone().into_os_string()]));
    assert!(!out.join("manifest.json").exists());
    let info = out.join("ConfigDumpInfo.xml");
    let stamp = fs::metadata(&info).unwrap().modified().unwrap();
    let original = fs::read(out.join("Configuration.xml")).unwrap();
    fs::write(out.join("Configuration.xml"), b"local edit").unwrap();
    if let Some((id, file)) = unlisted_file {
        assert!(!fs::read_to_string(&info).unwrap().contains(id));
        assert!(out.join(file).is_file());
        fs::write(out.join(file), b"local edit").unwrap();
    }
    let before = tree(&out);
    let report = root.join("sync.json");
    check(&run(
        db,
        &[],
        &[
            "--sync".into(),
            opt("report", &report),
            out.clone().into_os_string(),
        ],
    ));
    let value: serde_json::Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
    assert_eq!(value["unchanged"], true);
    assert_eq!(value["incremental"]["mode"], "incremental");
    assert_eq!(value["incremental"]["reads"]["conversion_rows"], 0);
    assert_eq!(value["incremental"]["written_files"], 0);
    assert_eq!(tree(&out), before);
    assert_eq!(fs::metadata(info).unwrap().modified().unwrap(), stamp);

    if unlisted_file.is_some() {
        // Repairing the root must not convert unlisted rows either.
        fs::rename(out.join("Configuration.xml"), root.join("edited.xml")).unwrap();
        let mut expected = before;
        expected.insert("Configuration.xml".to_owned(), original);
        check(&run(db, &["--sync"], &[out.clone().into_os_string()]));
        assert_eq!(tree(&out), expected);
    }
}

#[test]
fn sync_refuses_a_foreign_directory_without_an_inventory() {
    let (root, db) = lab("sync-foreign");
    let out = root.join("tree");
    fs::create_dir(&out).unwrap();
    fs::write(out.join("Configuration.xml"), b"unrelated tree").unwrap();
    let before = tree(&out);
    let output = run(&db, &[], &["--sync".into(), out.clone().into_os_string()]);
    assert_eq!(output.status.code(), Some(FAILED));
    assert!(String::from_utf8_lossy(&output.stderr).contains("ConfigDumpInfo.xml"));
    assert_eq!(tree(&out), before);
    // A file with the right name but no valid withdrawn inventory cannot authorize recovery.
    fs::write(
        out.join(".ibcmd-sync-pending.json"),
        br#"{"inventory":"invalid","variants":{}}"#,
    )
    .unwrap();
    let before = tree(&out);
    let output = run(&db, &[], &["--sync".into(), out.clone().into_os_string()]);
    assert_eq!(output.status.code(), Some(FAILED));
    assert_eq!(tree(&out), before);
}

#[test]
fn sync_accepts_an_empty_existing_directory() {
    let (root, db) = lab("sync-empty-directory");
    let out = root.join("tree");
    fs::create_dir(&out).unwrap();
    ok(&run(
        &db,
        &[],
        &["--sync".into(), out.clone().into_os_string()],
    ));
    assert_eq!(tree(&out), tree(&fixture().join("tiny-xml")));
}

// Re-publish the fixture's real inventory, then stop before removing the
// backup. The next native invocation has no version changes to process.
fn stop_after_inventory_rename(out: &Path) {
    use ibcmd_dump::mssql_dump::incremental::{CONFIG_DUMP_INFO, SyncPublication};

    let info = out.join(CONFIG_DUMP_INFO);
    let inventory = fs::read(&info).unwrap();
    let old = br#"<ConfigDumpInfo format="Hierarchical" version="2.20"><ConfigVersions/></ConfigDumpInfo>"#;
    assert_ne!(inventory, old);
    fs::write(&info, old).unwrap();
    let mut publication = SyncPublication::prepare(out, true, &Default::default()).unwrap();
    let staged = out.join("staged.xml");
    let descriptor = out.join("Configuration.xml");
    fs::copy(&descriptor, &staged).unwrap();
    publication.replace(&staged, &descriptor).unwrap();
    fs::write(&staged, inventory).unwrap();
    publication.replace(&staged, &info).unwrap();
    drop(publication);
    assert!(out.join(".ibcmd-sync-pending.json").is_file());
}

#[test]
fn unchanged_sync_finishes_an_interrupted_inventory_publication() {
    let (root, db) = lab("sync-after-inventory");
    let out = root.join("tree");
    ok(&run(&db, &[], &[out.clone().into_os_string()]));
    let expected = tree(&out);
    stop_after_inventory_rename(&out);
    ok(&run(
        &db,
        &[],
        &["--sync".into(), out.clone().into_os_string()],
    ));
    assert_eq!(tree(&out), expected);
}

#[test]
fn sync_retries_a_withdrawn_inventory_and_keeps_foreign_files() {
    use ibcmd_dump::mssql_dump::incremental::SyncPublication;

    let (root, db) = lab("sync-full");
    let out = root.join("tree");
    ok(&run(&db, &[], &[out.clone().into_os_string()]));
    let expected = tree(&out);
    let mut interrupted = SyncPublication::prepare(&out, true, &Default::default()).unwrap();
    let staged = root.join("partial.xml");
    fs::write(&staged, b"partial export").unwrap();
    interrupted
        .replace(&staged, &out.join("Configuration.xml"))
        .unwrap();
    drop(interrupted);
    let partial = tree(&out);
    let patch = run(
        &db,
        &[],
        &[
            opt("base", &out.join("ConfigDumpInfo.xml")),
            out.clone().into_os_string(),
        ],
    );
    assert_eq!(patch.status.code(), Some(FAILED));
    let message = String::from_utf8_lossy(&patch.stderr);
    assert!(message.contains("--sync without --base"), "{message}");
    assert_eq!(tree(&out), partial);
    let notes = "Catalogs/Local/notes.md";
    fs::create_dir_all(out.join("Catalogs/Local")).unwrap();
    fs::write(out.join(notes), b"mine").unwrap();
    let report = root.join("sync.json");
    let output = run(
        &db,
        &[],
        &[
            "--sync".into(),
            opt("report", &report),
            out.clone().into_os_string(),
        ],
    );
    ok(&output);
    let value: serde_json::Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
    assert_eq!(value["incremental"]["mode"], "full");
    let reason = value["incremental"]["reason"].as_str().unwrap();
    assert!(reason.contains("ConfigDumpInfo.xml"));
    assert!(reason.contains("interrupted"));
    assert!(String::from_utf8_lossy(&output.stdout).contains(reason));
    let mut after = tree(&out);
    assert_eq!(after.remove(notes).unwrap(), b"mine");
    assert_eq!(after, expected);
}

#[test]
fn native_empty_base_and_sync_noops_preserve_their_output_contracts() {
    let (root, db) = lab("empty-incremental-noop");
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(fixture().join("empty.1CD.gz")).unwrap())
        .read_to_end(&mut bytes)
        .unwrap();
    fs::write(db.join("1Cv8.1CD"), bytes).unwrap();
    let current = run(&db, &["info"], &[]);
    ok(&current);
    let base = root.join("base.xml");
    fs::write(&base, &current.stdout).unwrap();
    let absent = root.join("absent-output");
    ok(&run(
        &db,
        &[],
        &[opt("base", &base), absent.clone().into_os_string()],
    ));
    assert!(
        !absent.exists(),
        "native equal-base export must stay a no-op"
    );
    let output = root.join("sync-output");
    fs::create_dir(&output).unwrap();
    fs::write(output.join("ConfigDumpInfo.xml"), current.stdout).unwrap();
    fs::write(output.join("notes.txt"), b"keep local bytes").unwrap();
    let before = tree(&output);
    ok(&run(
        &db,
        &[],
        &["--sync".into(), output.clone().into_os_string()],
    ));
    assert_eq!(
        tree(&output),
        before,
        "native unchanged sync must not publish or prune"
    );
}

#[test]
fn postgres_query_routes_report_connection_failure_without_publishing() {
    use std::{
        io::ErrorKind,
        net::TcpListener,
        sync::{
            Arc,
            atomic::{AtomicBool, AtomicUsize, Ordering},
        },
        thread,
        time::Duration,
    };

    let root = std::env::temp_dir().join(format!("native-pg-query-{}", uuid::Uuid::new_v4()));
    let _scratch = crate::common::Scratch::adopt(&root);
    fs::create_dir(&root).unwrap();
    let reference_bytes = fs::read(fixture().join("tiny-xml/ConfigDumpInfo.xml")).unwrap();
    let mut failures = Vec::new();
    for from_settings in [false, true] {
        for query in ["info", "status", "objects"] {
            let origin = if from_settings { "settings" } else { "flags" };
            let case = root.join(format!("{origin}-{query}"));
            fs::create_dir(&case).unwrap();
            let reference = case.join("reference.xml");
            fs::write(&reference, &reference_bytes).unwrap();
            let defaults = case.join("empty.toml");
            fs::write(&defaults, b"").unwrap();
            let destination = case.join("output");
            if query == "info" {
                fs::create_dir(&destination).unwrap();
                fs::write(destination.join("keep.txt"), b"keep existing output").unwrap();
            }
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let server = listener.local_addr().unwrap().to_string();
            let connections = Arc::new(AtomicUsize::new(0));
            let done = Arc::new(AtomicBool::new(false));
            let counted = Arc::clone(&connections);
            let finished = Arc::clone(&done);
            let trap = thread::spawn(move || {
                loop {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            counted.fetch_add(1, Ordering::SeqCst);
                            drop(stream); // A bad probe must fail promptly instead of waiting for a reply.
                        }
                        Err(error) if error.kind() == ErrorKind::WouldBlock => {
                            if finished.load(Ordering::SeqCst) {
                                break;
                            }
                            thread::sleep(Duration::from_millis(2));
                        }
                        Err(error) => panic!("synthetic PostgreSQL listener: {error}"),
                    }
                }
            });
            let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
            command
                .current_dir(&case)
                .env("PATH", "")
                .env("IBCMD_RS_CONFIG", &defaults)
                .env_remove("IBCMD_RS_PLATFORM")
                .env_remove("IBCMD_RS_DB_SERVER")
                .env_remove("IBCMD_RS_DB_USER")
                .env_remove("IBCMD_DB_PSW")
                .args(["infobase", "config", "export", query])
                .arg(opt("out", &destination));
            if query == "status" {
                command.arg(opt("base", &reference));
            } else if query == "objects" {
                command.arg("CommonModule.ФайловаяБазаПроверка");
            }
            if from_settings {
                let settings = case.join("connection.json");
                fs::write(
                    &settings,
                    serde_json::to_vec(&serde_json::json!({
                        "vrunner": {
                            "dbms-type": "PostgreSQL",
                            "dbms-server": server,
                            "dbms-base": "synthetic_query",
                            "dbms-user": "synthetic"
                        }
                    }))
                    .unwrap(),
                )
                .unwrap();
                command.arg(opt("settings", &settings));
            } else {
                command.args([
                    "--dbms=PostgreSQL".to_owned(),
                    format!("--db-server={server}"),
                    "--db-name=synthetic_query".to_owned(),
                    "--db-user=synthetic".to_owned(),
                ]);
            }
            let before = tree(&case);
            let output = command.output().unwrap();
            done.store(true, Ordering::SeqCst);
            trap.join().unwrap();
            let connections = connections.load(Ordering::SeqCst);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let unchanged = tree(&case) == before && destination.exists() == (query == "info");
            eprintln!(
                "{origin}/{query}: code={:?}, connections={connections}, unchanged={unchanged}",
                output.status.code()
            );
            if output.status.code() != Some(FAILED)
                || stderr.is_empty()
                || stderr.contains("для PostgreSQL не поддерживается")
                || connections != 1
                || !unchanged
            {
                failures.push(format!("{origin}/{query}: code={:?}, connections={connections}, unchanged={unchanged}, stderr={stderr}", output.status.code()));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "PostgreSQL read-failure regressions:\n{}",
        failures.join("\n")
    );
}

// Serve the exact clean-room native stored row parts through a local wire
// harness. This is an offline adapter test, not a PostgreSQL parity claim.
fn postgres_wire_query(
    case: &Path,
    rows: &[ibcmd_filedb::ConfigRow],
    saved: &[ibcmd_filedb::ConfigRow],
    args: &[OsString],
) -> (Output, Vec<Vec<String>>) {
    postgres_wire_query_with_admission(case, rows, saved, args, true)
}

fn postgres_wire_query_with_admission(
    case: &Path,
    rows: &[ibcmd_filedb::ConfigRow],
    saved: &[ibcmd_filedb::ConfigRow],
    args: &[OsString],
    ordinary_tables: bool,
) -> (Output, Vec<Vec<String>>) {
    postgres_wire_query_with_completion(
        case,
        rows,
        saved,
        args,
        ordinary_tables,
        QueryReceipt::Complete,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QueryReceipt {
    Complete,
    CommitRolledBack,
    ActiveCountMismatch,
    NullPayload,
    WrongOctetLength,
    SavedCensusMismatch,
    MissingPart,
}

fn postgres_wire_query_with_completion(
    case: &Path,
    rows: &[ibcmd_filedb::ConfigRow],
    saved: &[ibcmd_filedb::ConfigRow],
    args: &[OsString],
    ordinary_tables: bool,
    receipt: QueryReceipt,
) -> (Output, Vec<Vec<String>>) {
    use std::{
        io::{ErrorKind, Write},
        net::{TcpListener, TcpStream},
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        thread,
        time::Duration,
    };

    fn message(stream: &mut TcpStream, tag: u8, body: &[u8]) {
        stream.write_all(&[tag]).unwrap();
        stream
            .write_all(&((body.len() + 4) as u32).to_be_bytes())
            .unwrap();
        stream.write_all(body).unwrap();
    }
    fn data_row(stream: &mut TcpStream, columns: &[&[u8]]) {
        let columns: Vec<_> = columns.iter().copied().map(Some).collect();
        optional_row(stream, &columns);
    }
    fn optional_row(stream: &mut TcpStream, columns: &[Option<&[u8]>]) {
        let mut body = (columns.len() as u16).to_be_bytes().to_vec();
        for column in columns {
            if let Some(column) = column {
                body.extend_from_slice(&(column.len() as u32).to_be_bytes());
                body.extend_from_slice(column);
            } else {
                body.extend_from_slice(&(-1i32).to_be_bytes());
            }
        }
        message(stream, b'D', &body);
    }

    fn session(
        mut stream: TcpStream,
        rows: &[ibcmd_filedb::ConfigRow],
        saved: &[ibcmd_filedb::ConfigRow],
        ordinary_tables: bool,
        receipt: QueryReceipt,
    ) -> Vec<String> {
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
            let query = String::from_utf8(body[..body.len() - 1].to_vec()).unwrap();
            let mut result_rows = 0;
            let catalog = query.starts_with("SELECT c.relname::pg_catalog.text")
                && query.contains("pg_catalog.pg_class");
            let preflight = catalog && queries.is_empty();
            if catalog {
                let ordinary = if ordinary_tables { b"t" } else { b"f" };
                data_row(&mut stream, &[b"config", b"100", ordinary]);
                data_row(&mut stream, &[b"configsave", b"101", ordinary]);
                result_rows = 2;
            } else if matches!(
                query.as_str(),
                "SELECT DISTINCT filename::text FROM public.configsave"
                    | "SELECT DISTINCT filename::text FROM ONLY public.configsave"
            ) {
                let mut names: std::collections::BTreeSet<_> =
                    saved.iter().map(|r| r.file_name.clone()).collect();
                if receipt == QueryReceipt::SavedCensusMismatch {
                    names.insert("synthetic-missing-payload".into());
                }
                result_rows = names.len();
                for name in names {
                    data_row(&mut stream, &[name.as_bytes()]);
                }
            } else if query.starts_with("SELECT filename::text, partno, encode(binarydata") {
                let selected = match query.rsplit_once(" FROM ").map(|(_, table)| table) {
                    Some("public.config" | "ONLY public.config") => rows,
                    Some("public.configsave" | "ONLY public.configsave") => saved,
                    _ => panic!("unexpected synthetic PostgreSQL query {query}"),
                };
                result_rows = selected.len();
                for (index, row) in selected.iter().enumerate() {
                    use std::fmt::Write as _;
                    let mut hex = String::with_capacity(row.binary.len() * 2);
                    for byte in &row.binary {
                        write!(&mut hex, "{byte:02x}").unwrap();
                    }
                    let part = row.part_no.to_string();
                    let fault = index == 0 && query.ends_with("FROM ONLY public.config");
                    let total = if fault && receipt == QueryReceipt::MissingPart {
                        row.data_size + 1
                    } else {
                        row.data_size
                    }
                    .to_string();
                    let length = (row.binary.len()
                        + usize::from(fault && receipt == QueryReceipt::WrongOctetLength))
                    .to_string();
                    optional_row(
                        &mut stream,
                        &[
                            Some(row.file_name.as_bytes()),
                            Some(part.as_bytes()),
                            if fault && receipt == QueryReceipt::NullPayload {
                                None
                            } else {
                                Some(hex.as_bytes())
                            },
                            Some(total.as_bytes()),
                            Some(length.as_bytes()),
                        ],
                    );
                }
            } else {
                assert!(
                    matches!(
                        query.as_str(),
                        "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY"
                            | "SET LOCAL search_path=pg_catalog,public"
                            | "SET LOCAL row_security=off"
                            | "LOCK TABLE ONLY public.config, ONLY public.configsave IN ACCESS SHARE MODE"
                            | "COMMIT"
                            | "ROLLBACK"
                    ),
                    "unexpected synthetic PostgreSQL query {query}"
                );
            }
            let (tag, status) = match query.as_str() {
                "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY" => ("BEGIN".into(), b"T"),
                "COMMIT" if receipt != QueryReceipt::CommitRolledBack => ("COMMIT".into(), b"I"),
                "COMMIT" | "ROLLBACK" => ("ROLLBACK".into(), b"I"),
                _ if query.starts_with("SET LOCAL ") => ("SET".into(), b"T"),
                _ if query.starts_with("LOCK TABLE ") => ("LOCK TABLE".into(), b"T"),
                _ if receipt == QueryReceipt::ActiveCountMismatch
                    && query.starts_with("SELECT filename::text, partno, encode(binarydata")
                    && query.ends_with("FROM ONLY public.config") =>
                {
                    (format!("SELECT {}", result_rows + 1), b"T")
                }
                _ => (
                    format!("SELECT {result_rows}"),
                    if preflight { b"I" } else { b"T" },
                ),
            };
            message(&mut stream, b'C', format!("{tag}\0").as_bytes());
            message(&mut stream, b'Z', status);
            queries.push(query);
        }
        queries
    }

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let done = Arc::new(AtomicBool::new(false));
    let finished = Arc::clone(&done);
    let rows = rows.to_vec();
    let saved = saved.to_vec();
    let server = thread::spawn(move || {
        let mut sessions = Vec::new();
        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    sessions.push(session(stream, &rows, &saved, ordinary_tables, receipt))
                }
                Err(error) if error.kind() == ErrorKind::WouldBlock => {
                    if finished.load(Ordering::SeqCst) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(2));
                }
                Err(error) => panic!("synthetic PostgreSQL listener: {error}"),
            }
        }
        sessions
    });
    let defaults = case.join("empty.toml");
    fs::write(&defaults, b"").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .current_dir(case)
        .env("PATH", "")
        .env("IBCMD_RS_CONFIG", defaults)
        .env_remove("IBCMD_RS_PLATFORM")
        .env_remove("IBCMD_RS_DB_SERVER")
        .env_remove("IBCMD_RS_DB_USER")
        .env_remove("IBCMD_DB_PSW")
        .args(["infobase", "config", "export"])
        .args(args)
        .args([
            "--dbms=PostgreSQL",
            &format!("--db-server={address}"),
            "--db-name=synthetic_query",
            "--db-user=synthetic",
        ])
        .output()
        .unwrap();
    done.store(true, Ordering::SeqCst);
    (output, server.join().unwrap())
}

fn assert_postgres_query_snapshot(sessions: &[Vec<String>]) {
    assert_eq!(
        sessions.len(),
        1,
        "query did not consume exactly one generation"
    );
    let queries = &sessions[0];
    assert_eq!(
        &queries[1..5],
        [
            "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY",
            "SET LOCAL search_path=pg_catalog,public",
            "SET LOCAL row_security=off",
            "LOCK TABLE ONLY public.config, ONLY public.configsave IN ACCESS SHARE MODE",
        ]
    );
    assert!(queries[0].starts_with("SELECT c.relname::pg_catalog.text"));
    assert!(queries[0].contains("pg_catalog.pg_inherits"));
    assert!(queries[0].contains("relkind='r' AND NOT c.relrowsecurity"));
    assert_eq!(queries[5], queries[0]);
    assert!(queries[6].ends_with("FROM ONLY public.config"));
    assert_eq!(
        queries[7],
        "SELECT DISTINCT filename::text FROM ONLY public.configsave"
    );
    assert_eq!(queries.last().map(String::as_str), Some("COMMIT"));
}

#[test]
fn postgres_empty_objects_names_require_both_physical_tables_empty() {
    let (root, db) = lab("pg-empty-object-names");
    let mut donor = ibcmd_filedb::FileDb::open(&db).unwrap();
    let root_row = donor
        .config_rows("CONFIG")
        .unwrap()
        .into_iter()
        .find(|row| row.file_name == "root")
        .unwrap();
    drop(donor);
    for platform in ["8.3.27.2214", "8.5.1.1529"] {
        for (state, active, stage) in [
            ("empty", &[][..], &[][..]),
            ("active-only", std::slice::from_ref(&root_row), &[][..]),
            ("stage-only", &[][..], std::slice::from_ref(&root_row)),
        ] {
            let case = root.join(format!("{platform}-{state}"));
            fs::create_dir(&case).unwrap();
            let out = case.join("absent");
            let (output, sessions) = postgres_wire_query(
                &case,
                active,
                stage,
                &[
                    "objects".into(),
                    opt("out", &out),
                    format!("--platform={platform}").into(),
                    "Catalog.NoSuchLabObject".into(),
                ],
            );
            assert_postgres_query_snapshot(&sessions);
            assert_eq!(output.status.code(), Some(FAILED));
            let diagnostic = String::from_utf8(output.stderr).unwrap();
            if state == "empty" {
                assert_eq!(
                    diagnostic,
                    "[ERROR] Операция невозможна, при выполнении экспорта объектов конфигурации в XML обнаружены ошибки: Объект метаданных Catalog.NoSuchLabObject не существует в конфигурации.\n"
                );
            } else {
                assert!(
                    diagnostic.contains("the Config table has no versions row"),
                    "{state}: {diagnostic}"
                );
                assert!(!diagnostic.contains("Объект метаданных Catalog.NoSuchLabObject"));
            }
            assert!(!out.exists());
        }
    }
}

#[test]
fn postgres_query_routes_preserve_output_when_snapshot_completion_is_unconfirmed() {
    let (root, db) = lab("postgres-query-unconfirmed-completion");
    let frozen = fs::read(db.join("1Cv8.1CD")).unwrap();
    let mut source = ibcmd_filedb::FileDb::open(&db).unwrap();
    let rows = source.config_rows("CONFIG").unwrap();
    let saved = source.config_rows("CONFIGSAVE").unwrap();
    drop(source);
    let reference = fixture().join("tiny-xml/ConfigDumpInfo.xml");

    for (receipt, explicit) in [
        (QueryReceipt::CommitRolledBack, false),
        (QueryReceipt::CommitRolledBack, true),
        (QueryReceipt::ActiveCountMismatch, false),
        (QueryReceipt::ActiveCountMismatch, true),
        (QueryReceipt::NullPayload, false),
        (QueryReceipt::NullPayload, true),
        (QueryReceipt::WrongOctetLength, false),
        (QueryReceipt::WrongOctetLength, true),
        (QueryReceipt::MissingPart, false),
        (QueryReceipt::MissingPart, true),
    ] {
        let case = root.join(format!(
            "{receipt:?}-{}",
            if explicit { "explicit" } else { "implicit" }
        ));
        fs::create_dir(&case).unwrap();
        let info = case.join("info");
        fs::create_dir(&info).unwrap();
        fs::write(info.join("ConfigDumpInfo.xml"), b"previous inventory").unwrap();
        let status = case.join("status.txt");
        fs::write(&status, b"previous status").unwrap();
        let objects = case.join("objects");

        for mut args in [
            vec!["info".into(), opt("out", &info)],
            vec![
                "status".into(),
                opt("base", &reference),
                opt("out", &status),
            ],
            vec![
                "objects".into(),
                opt("out", &objects),
                "CommonModule.ФайловаяБазаПроверка".into(),
            ],
        ] {
            if explicit {
                args.push("--platform=8.5.1.1529".into());
            }
            let (output, sessions) =
                postgres_wire_query_with_completion(&case, &rows, &saved, &args, true, receipt);
            assert_eq!(
                output.status.code(),
                Some(FAILED),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            // File-output queries emit their initial progress line even on a
            // database error. They must not emit payload or a success line.
            let stdout = String::from_utf8(output.stdout).unwrap();
            assert_eq!(stdout.lines().count(), 1, "{stdout}");
            assert!(
                stdout.starts_with("[INFO] ") && stdout.trim_end().ends_with("..."),
                "{stdout}"
            );
            let diagnostic = String::from_utf8(output.stderr).unwrap();
            if receipt == QueryReceipt::CommitRolledBack {
                assert!(
                    diagnostic
                        .contains("PostgreSQL configuration snapshot completion not confirmed"),
                    "{diagnostic}"
                );
                assert_postgres_query_snapshot(&sessions);
            } else {
                let expected = match receipt {
                    QueryReceipt::NullPayload => "NULL PostgreSQL BinaryData",
                    QueryReceipt::WrongOctetLength => "physical byte length differs",
                    QueryReceipt::MissingPart => "incomplete declared total",
                    _ => "PostgreSQL configuration query completion not confirmed",
                };
                assert!(diagnostic.contains(expected), "{diagnostic}");
                assert_eq!(sessions.len(), 1);
                let queries = &sessions[0];
                assert_eq!(queries.len(), 8, "{queries:?}");
                assert!(queries[6].ends_with("FROM ONLY public.config"));
                assert_eq!(queries[7], "ROLLBACK");
            }
            assert_eq!(
                fs::read(info.join("ConfigDumpInfo.xml")).unwrap(),
                b"previous inventory"
            );
            assert_eq!(fs::read_dir(&info).unwrap().count(), 1);
            assert_eq!(fs::read(&status).unwrap(), b"previous status");
            assert!(!objects.exists());
            assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), frozen);
        }
    }
}

#[test]
fn postgres_query_routes_reuse_the_native_inventory_and_selected_tree() {
    let (root, db) = lab("postgres-query-rows");
    let frozen = fs::read(db.join("1Cv8.1CD")).unwrap();
    let mut source = ibcmd_filedb::FileDb::open(&db.join("1Cv8.1CD")).unwrap();
    let rows = source.config_rows("CONFIG").unwrap();
    let saved = source.config_rows("CONFIGSAVE").unwrap();
    drop(source);
    let expected = fs::read(fixture().join("tiny-xml/ConfigDumpInfo.xml")).unwrap();
    let expected_objects = tree(&fixture().join("tiny-xml"))
        .into_iter()
        .filter(|(name, _)| name.starts_with("CommonModules/"))
        .collect::<BTreeMap<_, _>>();
    let reference = root.join("reference.xml");
    fs::write(&reference, &expected).unwrap();
    let changed_reference = root.join("changed-reference.xml");
    let expected_text = std::str::from_utf8(&expected).unwrap();
    let changed_text =
        expected_text.replace("c57df04f818190488e0bdade6c7ca93900000000", &"0".repeat(40));
    assert_ne!(changed_text, expected_text);
    fs::write(&changed_reference, changed_text).unwrap();
    for explicit in [false, true] {
        let case = root.join(if explicit { "explicit" } else { "implicit" });
        fs::create_dir(&case).unwrap();
        let info = case.join("info");
        fs::create_dir(&info).unwrap();
        let status = case.join("status.txt");
        let changed = case.join("changed.txt");
        let objects = case.join("objects");
        let unknown = case.join("unknown");
        for (mut args, success) in [
            (vec!["info".into(), opt("out", &info)], true),
            (
                vec![
                    "status".into(),
                    opt("base", &reference),
                    opt("out", &status),
                ],
                true,
            ),
            (
                vec![
                    "status".into(),
                    opt("base", &changed_reference),
                    opt("out", &changed),
                    "--short".into(),
                ],
                true,
            ),
            (
                vec![
                    "objects".into(),
                    opt("out", &objects),
                    "CommonModule.ФайловаяБазаПроверка".into(),
                ],
                true,
            ),
            (
                vec![
                    "objects".into(),
                    opt("out", &unknown),
                    "CommonModule.NoSuchLabObject".into(),
                ],
                false,
            ),
        ] {
            if explicit {
                args.push("--platform=8.5.1".into());
            }
            let (output, sessions) = postgres_wire_query(&case, &rows, &saved, &args);
            if success {
                ok(&output);
            } else {
                assert_eq!(
                    output.status.code(),
                    Some(FAILED),
                    "{}",
                    String::from_utf8_lossy(&output.stderr)
                );
                assert!(!unknown.exists());
                assert!(
                    String::from_utf8_lossy(&output.stderr)
                        .contains("CommonModule.NoSuchLabObject")
                );
            }
            assert_postgres_query_snapshot(&sessions);
        }
        assert_eq!(fs::read(info.join("ConfigDumpInfo.xml")).unwrap(), expected);
        assert_eq!(fs::read(status).unwrap(), b"\xef\xbb\xbf");
        assert_eq!(
            fs::read(changed).unwrap(),
            format!(
                "\u{feff}{}",
                redirected_text("M: CommonModule.ФайловаяБазаПроверка.Module\n")
            )
            .into_bytes()
        );
        assert_eq!(tree(&objects), expected_objects);
    }
    assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), frozen);
}

#[test]
fn postgres_query_routes_match_the_same_8327_main_file_snapshot() {
    let (root, db) = lab("postgres-query-8327-main");
    let mut native = Vec::new();
    flate2::read::GzDecoder::new(
        fs::File::open(fixture().join("extensions-8327/applied.1CD.gz")).unwrap(),
    )
    .read_to_end(&mut native)
    .unwrap();
    fs::write(db.join("1Cv8.1CD"), &native).unwrap();
    let mut source = ibcmd_filedb::FileDb::open(&db).unwrap();
    let rows = source.config_rows("CONFIG").unwrap();
    let saved = source.config_rows("CONFIGSAVE").unwrap();
    drop(source);
    assert!(!rows.is_empty());
    let reference = root.join("file-reference");
    fs::create_dir(&reference).unwrap();
    let file_objects = root.join("file-objects");
    let file_query = |args: &[OsString]| {
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .env("PATH", "")
            .args(["infobase", "config", "export"])
            .args(args)
            .arg(opt("db-path", &db))
            .arg("--platform=8.3.27.2214")
            .output()
            .unwrap()
    };
    ok(&file_query(&["info".into(), opt("out", &reference)]));
    ok(&file_query(&[
        "objects".into(),
        opt("out", &file_objects),
        "Language.Русский".into(),
    ]));
    let inventory = reference.join("ConfigDumpInfo.xml");
    for explicit in [false, true] {
        let case = root.join(if explicit {
            "pg-explicit"
        } else {
            "pg-implicit"
        });
        fs::create_dir(&case).unwrap();
        let out = case.join("objects");
        let status = case.join("status.txt");
        for mut args in [
            vec!["info".into(), opt("out", &case)],
            vec![
                "status".into(),
                opt("base", &inventory),
                opt("out", &status),
            ],
            vec![
                "objects".into(),
                opt("out", &out),
                "Language.Русский".into(),
            ],
        ] {
            if explicit {
                args.push("--platform=8.3.27.2214".into());
            }
            let (output, sessions) = postgres_wire_query(&case, &rows, &saved, &args);
            // The ordinary 8.3.27 fixture's runtime profile is not uniquely
            // encoded by its root. The shared implicit-format fallback warns
            // and selects XML 2.20; compare the actual inventory below.
            if explicit {
                ok(&output);
            } else {
                assert!(
                    output.status.success(),
                    "{}",
                    String::from_utf8_lossy(&output.stderr)
                );
                assert!(
                    String::from_utf8_lossy(&output.stderr).contains("assuming 8.3.27 (XML 2.20)"),
                    "{}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            assert_postgres_query_snapshot(&sessions);
        }
        assert_eq!(
            fs::read(case.join("ConfigDumpInfo.xml")).unwrap(),
            fs::read(&inventory).unwrap()
        );
        assert_eq!(fs::read(&status).unwrap(), b"\xef\xbb\xbf");
        assert_eq!(tree(&out), tree(&file_objects));
    }
    assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), native);
}

#[test]
fn postgres_query_routes_empty_profiles_and_complete_prepared_view() {
    let (root, db) = lab("postgres-query-effective-view");
    let native =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/native-export-commands");
    let read_rows = |compressed: &Path| {
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(fs::File::open(compressed).unwrap())
            .read_to_end(&mut bytes)
            .unwrap();
        let file = db.join("1Cv8.1CD");
        fs::write(&file, &bytes).unwrap();
        let mut source = ibcmd_filedb::FileDb::open(&file).unwrap();
        let rows = source.config_rows("CONFIG").unwrap();
        let saved = source.config_rows("CONFIGSAVE").unwrap();
        drop(source);
        assert_eq!(fs::read(&file).unwrap(), bytes);
        (rows, saved)
    };
    let (empty, empty_stage) = read_rows(&fixture().join("empty.1CD.gz"));
    assert!(empty.is_empty());
    for (platform, version) in [("8.3.27", "2.20"), ("8.5.1", "2.21")] {
        let case = root.join(version);
        fs::create_dir(&case).unwrap();
        let (output, sessions) = postgres_wire_query(
            &case,
            &empty,
            &empty_stage,
            &[
                "info".into(),
                opt("out", &case),
                format!("--platform={platform}").into(),
            ],
        );
        ok(&output);
        assert_postgres_query_snapshot(&sessions);
        assert_eq!(
            fs::read(case.join("ConfigDumpInfo.xml")).unwrap(),
            fs::read(native.join(format!("empty-info-{version}.xml"))).unwrap()
        );
    }
    let (active, prepared) = read_rows(&native.join("change/database.1CD.gz"));
    assert!(!active.is_empty() && !prepared.is_empty());
    let case = root.join("prepared");
    fs::create_dir(&case).unwrap();
    let (output, sessions) = postgres_wire_query(
        &case,
        &active,
        &prepared,
        &["info".into(), opt("out", &case), "--platform=8.5.1".into()],
    );
    ok(&output);
    assert_postgres_query_snapshot(&sessions);
    let expected = native.join("change/full");
    assert_eq!(
        fs::read(case.join("ConfigDumpInfo.xml")).unwrap(),
        fs::read(expected.join("ConfigDumpInfo.xml")).unwrap()
    );
    let out = case.join("objects");
    let (output, sessions) = postgres_wire_query(
        &case,
        &active,
        &prepared,
        &[
            "objects".into(),
            opt("out", &out),
            "CommonModule.ФайловаяБазаПроверка".into(),
            "--platform=8.5.1".into(),
        ],
    );
    ok(&output);
    assert_postgres_query_snapshot(&sessions);
    assert_eq!(
        tree(&out),
        tree(&expected)
            .into_iter()
            .filter(|(name, _)| name.starts_with("CommonModules/"))
            .collect::<BTreeMap<_, _>>()
    );

    // A complete CommandComplete receipt does not excuse payload/header
    // discrepancies. Preserve the preceding successful outputs in all routes.
    let status = case.join("status.txt");
    fs::write(&status, b"previous status").unwrap();
    let unchanged = tree(&case);
    for mut args in [
        vec!["info".into(), opt("out", &case)],
        vec![
            "status".into(),
            opt("base", &expected.join("ConfigDumpInfo.xml")),
            opt("out", &status),
        ],
        vec![
            "objects".into(),
            opt("out", &out),
            "CommonModule.ФайловаяБазаПроверка".into(),
        ],
    ] {
        args.push("--platform=8.5.1".into());
        let (output, sessions) = postgres_wire_query_with_completion(
            &case,
            &active,
            &prepared,
            &args,
            true,
            QueryReceipt::SavedCensusMismatch,
        );
        assert_eq!(output.status.code(), Some(FAILED));
        assert!(
            String::from_utf8_lossy(&output.stderr)
                .contains("staged payload differs from its held name census"),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].last().map(String::as_str), Some("ROLLBACK"));
        assert_eq!(tree(&case), unchanged);
    }
}

#[test]
fn postgres_query_rejects_inconsistent_multipart_total() {
    let (root, db) = lab("postgres-inconsistent-parts");
    let mut source = ibcmd_filedb::FileDb::open(&db).unwrap();
    let mut rows = source.config_rows("CONFIG").unwrap();
    let index = rows
        .iter()
        .position(|r| r.part_no == 0 && r.binary.len() > 1 && r.data_size == r.binary.len() as u64)
        .unwrap();
    let mut second = rows[index].clone();
    let head = rows[index].binary.len() / 2;
    second.binary = rows[index].binary.split_off(head);
    second.part_no = 1;
    second.data_size += 1;
    rows.insert(index + 1, second);
    let case = root.join("case");
    fs::create_dir(&case).unwrap();
    let (output, sessions) = postgres_wire_query(
        &case,
        &rows,
        &[],
        &[
            "info".into(),
            opt("out", &case),
            "--platform=8.5.1.1529".into(),
        ],
    );
    assert_eq!(output.status.code(), Some(FAILED));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("inconsistent declared total"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(sessions[0].last().map(String::as_str), Some("ROLLBACK"));
    assert!(!case.join("ConfigDumpInfo.xml").exists());
}

#[test]
fn postgres_query_routes_implicit_empty_and_corrupt_root() {
    let (root, db) = lab("postgres-query-empty-default");
    let native = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/native-export-commands/empty-info-2.20.xml");
    let case = root.join("implicit-empty");
    fs::create_dir(&case).unwrap();
    let (output, sessions) =
        postgres_wire_query(&case, &[], &[], &["info".into(), opt("out", &case)]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_postgres_query_snapshot(&sessions);
    assert_eq!(
        fs::read(case.join("ConfigDumpInfo.xml")).unwrap(),
        fs::read(&native).unwrap()
    );
    let status = case.join("status.txt");
    let (output, sessions) = postgres_wire_query(
        &case,
        &[],
        &[],
        &["status".into(), opt("base", &native), opt("out", &status)],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_postgres_query_snapshot(&sessions);
    assert_eq!(fs::read(status).unwrap(), b"\xef\xbb\xbf");

    let mut source = ibcmd_filedb::FileDb::open(&db.join("1Cv8.1CD")).unwrap();
    let mut rows = source.config_rows("CONFIG").unwrap();
    rows.retain(|r| r.file_name != "root");
    assert!(!rows.is_empty());
    let case = root.join("missing-root");
    fs::create_dir(&case).unwrap();
    let (output, sessions) =
        postgres_wire_query(&case, &rows, &[], &["info".into(), opt("out", &case)]);
    assert_eq!(output.status.code(), Some(FAILED));
    assert!(String::from_utf8_lossy(&output.stderr).contains("no `root` row"));
    assert!(!case.join("ConfigDumpInfo.xml").exists());
    assert_postgres_query_snapshot(&sessions);
}

#[test]
fn postgres_query_routes_reject_nonordinary_configuration_tables_before_reading() {
    let (root, db) = lab("postgres-query-invalid-table");
    let mut source = ibcmd_filedb::FileDb::open(&db.join("1Cv8.1CD")).unwrap();
    let rows = source.config_rows("CONFIG").unwrap();
    let saved = source.config_rows("CONFIGSAVE").unwrap();
    let reference = fixture().join("tiny-xml/ConfigDumpInfo.xml");
    for query in ["info", "status", "objects"] {
        let case = root.join(query);
        fs::create_dir(&case).unwrap();
        let out = case.join("out");
        if query == "status" {
            fs::write(&out, b"prior output").unwrap();
        } else if query == "info" {
            fs::create_dir(&out).unwrap();
            fs::write(out.join("keep.txt"), b"prior output").unwrap();
        }
        let defaults = case.join("empty.toml");
        fs::write(&defaults, b"").unwrap();
        let before = tree(&case);
        let mut args = vec![query.into(), opt("out", &out), "--platform=8.5.1".into()];
        if query == "status" {
            args.push(opt("base", &reference));
        }
        if query == "objects" {
            args.push("CommonModule.ФайловаяБазаПроверка".into());
        }
        let (output, sessions) =
            postgres_wire_query_with_admission(&case, &rows, &saved, &args, false);
        assert_eq!(
            output.status.code(),
            Some(FAILED),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stderr).contains("ordinary, unfiltered"));
        assert_eq!(tree(&case), before);
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].len(), 1);
        assert!(sessions[0][0].starts_with("SELECT c.relname::pg_catalog.text"));
    }
}

fn mutate_descriptor(
    db: &Path,
    id: &str,
    mutate: impl FnOnce(&mut ibcmd_rs::metadata_model::brace::Brace),
) {
    use ibcmd_rs::metadata_model::brace::{parse_row, serialize_row};
    use std::io::Write;
    let mut source = ibcmd_filedb::FileDb::open(db).unwrap();
    let mut rows = source.config_rows("CONFIG").unwrap();
    drop(source);
    let row = rows.iter_mut().find(|row| row.file_name == id).unwrap();
    let mut plain = Vec::new();
    flate2::read::DeflateDecoder::new(row.binary.as_slice())
        .read_to_end(&mut plain)
        .unwrap();
    let mut descriptor = parse_row(&plain).unwrap();
    mutate(&mut descriptor);
    let mut packed = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    packed.write_all(&serialize_row(&descriptor)).unwrap();
    row.binary = packed.finish().unwrap();
    row.data_size = row.binary.len() as u64;
    ibcmd_filedb::replace_config_table(db, "CONFIG", &rows).unwrap();
}

fn mutate_configuration(
    db: &Path,
    mutate: impl FnOnce(&mut Vec<ibcmd_rs::metadata_model::brace::Brace>),
) {
    mutate_descriptor(db, "afb733a6-eae8-418b-b73c-fb9eb581e093", |row| {
        let fields = row.as_list_mut().unwrap()[3].as_list_mut().unwrap()[1]
            .as_list_mut()
            .unwrap()[1]
            .as_list_mut()
            .unwrap();
        mutate(fields);
    });
}

#[test]
fn sync_restores_a_missing_descriptor_even_with_current_versions() {
    let (root, db) = lab("sync-missing-root");
    let sync = root.join("sync");
    ok(&run(&db, &[], &[sync.clone().into_os_string()]));
    fs::write(
        sync.join("CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl"),
        b"local edit",
    )
    .unwrap();
    let mut expected = tree(&sync);
    fs::rename(sync.join("Configuration.xml"), root.join("original.xml")).unwrap();
    ok(&run(&db, &["--sync"], &[sync.clone().into_os_string()]));
    assert_eq!(tree(&sync), expected);

    // An inventory alone authorizes the same repair, not a full export.
    let sparse = root.join("sparse");
    fs::create_dir(&sparse).unwrap();
    fs::copy(
        sync.join("ConfigDumpInfo.xml"),
        sparse.join("ConfigDumpInfo.xml"),
    )
    .unwrap();
    ok(&run(&db, &["--sync"], &[sparse.clone().into_os_string()]));
    expected.retain(|name, _| matches!(name.as_str(), "Configuration.xml" | "ConfigDumpInfo.xml"));
    assert_eq!(tree(&sparse), expected);
}

#[test]
fn refused_configuration_fails_full_sync_and_selected_exports() {
    use ibcmd_rs::metadata_model::brace::Brace;
    let (root, db) = lab("refused-configuration");
    mutate_configuration(&db, |fields| {
        fields[40].as_list_mut().unwrap()[0] = Brace::num(0);
    });
    let sync = root.join("sync");
    fs::create_dir(&sync).unwrap();
    // Only the root has changed. A stale file on disk cannot prove this
    // export wrote the descriptor, and refusal must not advance the base.
    let base = fs::read_to_string(fixture().join("tiny-xml/ConfigDumpInfo.xml")).unwrap();
    let older = base.replace("a86111168911c14b90b4fc704b63ebe600000000", &"0".repeat(40));
    assert_ne!(older, base);
    fs::write(sync.join("ConfigDumpInfo.xml"), &older).unwrap();
    fs::write(sync.join("Configuration.xml"), b"previous").unwrap();
    let before = tree(&sync);
    let selected = root.join("selected");
    for output in [
        run(&db, &[], &[root.join("full").into_os_string()]),
        run(&db, &["--sync"], &[sync.clone().into_os_string()]),
        run(
            &db,
            &["objects"],
            &[opt("out", &selected), "Configuration.Configuration".into()],
        ),
    ] {
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(FAILED), "{stderr}");
        assert!(stderr.contains("Configuration.xml"), "{stderr}");
        assert!(stderr.contains("field 40"), "{stderr}");
    }
    assert_eq!(tree(&sync), before);
    assert!(!selected.exists());
    assert!(!root.join("full/ConfigDumpInfo.xml").exists());

    let custom = custom_configuration_export(&db, &root.join("custom"));
    let stderr = String::from_utf8_lossy(&custom.stderr);
    assert!(!custom.status.success(), "{stderr}");
    assert!(stderr.contains("Configuration.xml"), "{stderr}");
    assert!(stderr.contains("field 40"), "{stderr}");

    // The root is an index dependency for this selection, not an output.
    let language = root.join("language");
    ok(&run(
        &db,
        &["objects"],
        &[opt("out", &language), "Language.English".into()],
    ));
    assert!(language.join("Languages/English.xml").is_file());
}

#[test]
fn an_unrecognized_configuration_cannot_disappear_from_the_selection() {
    use ibcmd_rs::metadata_model::brace::Brace;
    let (root, db) = lab("unrecognized-configuration");
    // The service row still identifies the descriptor, but its envelope
    // cannot contribute a kind or path to the metadata index.
    mutate_descriptor(&db, "afb733a6-eae8-418b-b73c-fb9eb581e093", |row| {
        *row = Brace::list(vec![Brace::num(999)]);
    });
    for output in [
        run(&db, &[], &[root.join("full").into_os_string()]),
        run(
            &db,
            &["objects"],
            &[opt("out", &root.join("selected")), "Configuration".into()],
        ),
    ] {
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(FAILED), "{stderr}");
        assert!(stderr.contains("Configuration.xml"), "{stderr}");
        assert!(stderr.contains("unreadable"), "{stderr}");
    }
}

#[test]
fn newer_configuration_names_the_required_platform_when_none_was_given() {
    use ibcmd_rs::metadata_model::brace::Brace;
    let (root, db) = lab("newer-configuration");
    mutate_configuration(&db, |fields| {
        assert_eq!(fields[0], Brace::num(76));
        fields[26] = Brace::num(80504);
        fields[43] = Brace::num(80504);
    });
    let settings = root.join("settings.toml");
    fs::write(&settings, "").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .env("IBCMD_RS_CONFIG", settings)
        .env_remove("IBCMD_RS_PLATFORM")
        .args(["infobase", "config", "export"])
        .arg(opt("db-path", &db))
        .arg(root.join("out"))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(FAILED), "{stderr}");
    for expected in ["Configuration.xml", "80504", "--platform 8.5.4"] {
        assert!(stderr.contains(expected), "{stderr}");
    }
}

fn install_unadmitted_common_module_descriptor(db: &Path) {
    use ibcmd_rs::metadata_model::brace::Brace;
    mutate_descriptor(db, "6d1c2a0e-1cd0-4f00-9a00-000000000001", |descriptor| {
        let fields = descriptor.as_list_mut().unwrap()[1].as_list_mut().unwrap();
        assert_eq!(fields[0].as_atom(), Some("12"));
        assert_eq!(fields[8].as_atom(), Some("0"));
        // A clean-room unknown ReturnValuesReuse discriminator leaves the object's
        // identity and its independent, valid module body intact.
        fields[8] = Brace::num(99);
    });
}

#[test]
fn selected_object_conversion_refusal_preserves_the_entire_destination() {
    let (root, db) = lab("selected-incomplete-descriptor");
    install_unadmitted_common_module_descriptor(&db);
    let database_before = fs::read(db.join("1Cv8.1CD")).unwrap();
    let mut failures = Vec::new();
    for existing in [false, true] {
        let target = root.join(if existing { "existing" } else { "absent" });
        if existing {
            let module = target.join("CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl");
            fs::create_dir_all(module.parent().unwrap()).unwrap();
            fs::write(module, b"keep selected existing module").unwrap();
            fs::write(target.join("sentinel.txt"), b"keep unrelated local bytes").unwrap();
        }
        let before = if existing {
            tree(&target)
        } else {
            BTreeMap::new()
        };
        let output = run(
            &db,
            &["objects"],
            &[
                opt("out", &target),
                "CommonModule.ФайловаяБазаПроверка".into(),
            ],
        );
        let after = if target.exists() {
            tree(&target)
        } else {
            BTreeMap::new()
        };
        let preserved = after == before && target.exists() == existing;
        eprintln!(
            "selected unsupported descriptor: existing={existing}, code={:?}, preserved={preserved}, files={}",
            output.status.code(),
            after.len()
        );
        if output.status.code() != Some(FAILED) || !preserved {
            failures.push(format!(
                "existing={existing}, code={:?}, preserved={preserved}, files={:?}, stderr={}",
                output.status.code(),
                after.keys(),
                String::from_utf8_lossy(&output.stderr)
            ));
        }
    }
    assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), database_before);
    assert!(
        failures.is_empty(),
        "incomplete selected export published output:\n{}",
        failures.join("\n")
    );
}

#[test]
fn unselected_unsupported_descriptor_does_not_block_a_selected_object() {
    let (root, db) = lab("unselected-incomplete-descriptor");
    install_unadmitted_common_module_descriptor(&db);
    let target = root.join("language");
    let output = run(
        &db,
        &["objects"],
        &[opt("out", &target), "Language.English".into()],
    );
    ok(&output);
    assert_eq!(
        tree(&target),
        tree(&fixture().join("tiny-xml"))
            .into_iter()
            .filter(|(name, _)| name.starts_with("Languages/"))
            .collect()
    );
}

fn install_synthetic_object(
    db: &Path,
    kind: &str,
    name: &str,
    uuid: &str,
    object: &[u8],
    body: Option<&[u8]>,
) {
    use ibcmd_rs::metadata_model::{DescriptorContext, compile_descriptor, root};
    use std::{io::Write, sync::Arc};
    let source = fixture().join("tiny-source");
    let configuration = fs::read_to_string(source.join("Configuration.xml"))
        .unwrap()
        .replace(
            "</ChildObjects>",
            &format!("<{kind}>{name}</{kind}></ChildObjects>"),
        )
        .into_bytes();
    let mut files = tree(&source)
        .into_iter()
        .filter(|(name, _)| name.ends_with(".xml"))
        .map(|(name, bytes)| (source.join(name), Arc::new(bytes)))
        .collect::<Vec<_>>();
    *files
        .iter_mut()
        .find(|(path, _)| *path == source.join("Configuration.xml"))
        .unwrap() = (
        source.join("Configuration.xml"),
        Arc::new(configuration.clone()),
    );
    let object_path = source.join(format!("{kind}s/{name}.xml"));
    files.push((object_path.clone(), Arc::new(object.to_vec())));
    let context = DescriptorContext::with_files(&source, "2.21", &files).unwrap();
    let configuration_uuid = root::configuration_facts(&configuration).unwrap().uuid;
    let configuration = compile_descriptor(
        "Configuration",
        &source.join("Configuration.xml"),
        &configuration,
        &context,
    )
    .unwrap();
    let object = compile_descriptor(kind, &object_path, object, &context).unwrap();
    let mut source = ibcmd_filedb::FileDb::open(db).unwrap();
    let mut rows = source.config_rows("CONFIG").unwrap();
    drop(source);
    let template = rows[0].clone();
    let mut replace = |name: String, bytes: &[u8]| {
        let mut packed =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        packed.write_all(bytes).unwrap();
        let mut row = template.clone();
        row.file_name = name.clone();
        row.binary = packed.finish().unwrap();
        row.data_size = row.binary.len() as u64;
        if let Some(old) = rows.iter_mut().find(|row| row.file_name == name) {
            *old = row;
        } else {
            rows.push(row);
        }
    };
    replace(configuration_uuid, &configuration);
    replace(uuid.into(), &object);
    if let Some(body) = body {
        replace(format!("{uuid}.0"), body);
    }
    replace_config_with_fresh_versions(db, rows);
}

fn replace_config_with_fresh_versions(db: &Path, mut rows: Vec<ibcmd_filedb::ConfigRow>) {
    use ibcmd_rs::metadata_model::root;
    use std::io::Write;

    let versions = root::versions_row(
        &rows
            .iter()
            .map(|row| row.file_name.clone())
            .collect::<Vec<_>>(),
        || uuid::Uuid::new_v4().to_string(),
    );
    let versions_row = rows
        .iter_mut()
        .find(|row| row.file_name == "versions")
        .unwrap();
    let mut packed = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    packed.write_all(&versions).unwrap();
    versions_row.binary = packed.finish().unwrap();
    versions_row.data_size = versions_row.binary.len() as u64;
    ibcmd_filedb::replace_config_table(db, "CONFIG", &rows).unwrap();
}

fn install_unadmitted_form_asset(db: &Path, opaque: bool) {
    let form_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaa1";
    let form = format!(r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21"><CommonForm uuid="{form_uuid}"><Properties><Name>OpaqueForm</Name><FormType>Managed</FormType><IncludeHelpInContents>false</IncludeHelpInContents><UseStandardCommands>false</UseStandardCommands></Properties></CommonForm></MetaDataObject>"#).into_bytes();
    // This clean-room managed-form body has a valid module and a diagnosed,
    // unsupported dynamic-list property. The form XML must be withheld.
    let attribute = format!(
        r##"{{9,{{17}},0,"List",{{1,0}},{{"Pattern",{{"#",65abad24-838b-4987-8b35-ed9e2bd4d9c8}}}},{{0,{{0,{{"B",1}},0}}}},{{0,{{0,{{"B",1}},0}}}},{{0,0}},{{0,0}},0,0,0,0,{{0,3,"MainTable",{{"#",fc01b5df-97fe-449b-83d4-218a090e681e,11111111-1111-4111-8111-111111111111}},"AutoSaveUserSettings",{{"B",1}},"ItemsViewMode",{{"S","{}"}}}},{{0,0}}}}"##,
        '\u{1}'
    );
    let opaque_radio = r#"{37,{38,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,5,"OpaqueRadio",1,0,{1,0},{1,0},{0},{0},1,0,2,0,2,{1,0},{1,0},1,1,0,3,0,3,1,3,0,{4,0,{0},"",-1,-1,1,0,""},{4,0,{0},"",-1,-1,1,0,""},{3,4,{0}},{7,3,0,1,100},{3,4,{0}},{3,4,{0}},{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{8,{9,2}}}"#;
    let body = if opaque {
        // The module can be written even when ChoiceList withholds Form.xml.
        format!("{{4,{{50,1,cccccccc-cccc-4ccc-8ccc-cccccccccccc,{opaque_radio}}},\"Procedure KeepMe()\r\nEndProcedure\r\n\",{{0}}}}")
    } else {
        format!("{{4,{{0}},\"Procedure KeepMe()\r\nEndProcedure\r\n\",{{4,1,{attribute}}}}}")
    }.into_bytes();
    install_synthetic_object(
        db,
        "CommonForm",
        "OpaqueForm",
        form_uuid,
        &form,
        Some(&body),
    );
}

#[test]
fn sync_keeps_the_existing_tree_when_a_form_has_only_its_module() {
    let (root, db) = lab("sync-withheld-form");
    let out = root.join("tree");
    ok(&run(&db, &[], &[out.clone().into_os_string()]));
    fs::write(out.join("Configuration.xml"), b"local edit").unwrap();
    let before = tree(&out);
    install_unadmitted_form_asset(&db, true);
    let result = run(&db, &["--sync"], &[out.clone().into_os_string()]);
    let error = String::from_utf8_lossy(&result.stderr);
    assert_eq!(result.status.code(), Some(FAILED), "{error}");
    assert!(
        error.contains("OpaqueForm/Ext/Form.xml") && error.contains("choice_list"),
        "{error}"
    );
    assert_eq!(tree(&out), before);
}

#[test]
fn selected_source_asset_refusal_preserves_existing_and_absent_destinations() {
    let mut failures = Vec::new();
    for opaque in [true, false] {
        let (root, db) = lab("selected-incomplete-asset");
        install_unadmitted_form_asset(&db, opaque);
        let database_before = fs::read(db.join("1Cv8.1CD")).unwrap();
        for existing in [false, true] {
            let target = root.join(if existing { "existing" } else { "absent" });
            if existing {
                fs::create_dir(&target).unwrap();
                fs::write(target.join("sentinel.txt"), b"keep local bytes").unwrap();
            }
            let before = if existing {
                tree(&target)
            } else {
                BTreeMap::new()
            };
            let output = run(
                &db,
                &["objects"],
                &[opt("out", &target), "CommonForm.OpaqueForm".into()],
            );
            let after = if target.exists() {
                tree(&target)
            } else {
                BTreeMap::new()
            };
            let preserved = before == after && target.exists() == existing;
            eprintln!(
                "selected unsupported source asset: opaque={opaque}, existing={existing}, code={:?}, preserved={preserved}, files={}",
                output.status.code(),
                after.len()
            );
            if output.status.code() != Some(FAILED) || !preserved {
                failures.push(format!(
                    "existing={existing}, code={:?}, preserved={preserved}, files={:?}, stderr={}",
                    output.status.code(),
                    after.keys(),
                    String::from_utf8_lossy(&output.stderr)
                ));
            }
        }
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), database_before);
        // The same unsupported body is outside this selection and must not turn
        // a complete selected module into a whole-configuration strict check.
        let target = root.join("module");
        ok(&run(
            &db,
            &["objects"],
            &[
                opt("out", &target),
                "CommonModule.ФайловаяБазаПроверка".into(),
            ],
        ));
        assert_eq!(
            tree(&target),
            tree(&fixture().join("tiny-xml"))
                .into_iter()
                .filter(|(name, _)| name.starts_with("CommonModules/"))
                .collect()
        );
    }
    assert!(
        failures.is_empty(),
        "incomplete selected source asset published output:\n{}",
        failures.join("\n")
    );
}

#[test]
fn selected_nested_descriptor_refusal_does_not_hide_behind_the_root_inventory() {
    use ibcmd_rs::metadata_model::brace::Brace;
    let (_recorded_root, recorded_db, recorded) = recorded_lab("owned");
    let mut source = ibcmd_filedb::FileDb::open(&recorded_db).unwrap();
    let rows = source.config_rows("CONFIG").unwrap();
    drop(source);
    // Keep the measured writable collation of the own tiny database. The
    // recorded export-only source uses en_US, which this writer refuses.
    let (root, db) = lab("nested-descriptor");
    ibcmd_filedb::replace_config_table(&db, "CONFIG", &rows).unwrap();
    mutate_descriptor(&db, "c099c30b-8a08-45b0-be7d-9594366e78a5", |descriptor| {
        let wrapper = descriptor.as_list_mut().unwrap()[1].as_list_mut().unwrap();
        assert_eq!(wrapper[0].as_atom(), Some("0"));
        let form = wrapper[1].as_list_mut().unwrap();
        assert_eq!(form[0].as_atom(), Some("13"));
        assert_eq!(form[2].as_atom(), Some("0"));
        form[2] = Brace::num(99); // Unknown IncludeHelpInContents; form type stays valid.
    });
    let database_before = fs::read(db.join("1Cv8.1CD")).unwrap();
    let mut failures = Vec::new();
    for (tag, names) in [
        ("leaf", vec!["Catalog.CorpusList.Form.ListForm".into()]),
        (
            "recursive",
            vec!["--recursive".into(), "Catalog.CorpusList".into()],
        ),
    ] {
        let target = root.join(tag);
        fs::create_dir(&target).unwrap();
        fs::write(target.join("sentinel.txt"), b"unchanged").unwrap();
        let before = tree(&target);
        let mut options = vec![opt("out", &target)];
        options.extend(names);
        let output = run(&db, &["objects"], &options);
        let preserved = tree(&target) == before;
        eprintln!(
            "selected nested descriptor: {tag}, code={:?}, preserved={preserved}",
            output.status.code()
        );
        if output.status.code() != Some(FAILED) || !preserved {
            failures.push(format!(
                "{tag}: code={:?}, preserved={preserved}, stderr={}",
                output.status.code(),
                String::from_utf8_lossy(&output.stderr)
            ));
        }
    }
    // Its parent without --recursive does not select this form.
    let target = root.join("shallow");
    ok(&run(
        &db,
        &["objects"],
        &[opt("out", &target), "Catalog.CorpusList".into()],
    ));
    assert_eq!(tree(&target), tree(&recorded.join("shallow")));
    assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), database_before);
    assert!(
        failures.is_empty(),
        "nested descriptor conversion was not checked:\n{}",
        failures.join("\n")
    );
}

#[test]
fn unselected_orphan_form_diagnostics_do_not_expand_selected_completeness() {
    use std::io::Write;
    let (_recorded_root, recorded_db, recorded) = recorded_lab("owned");
    let mut source = ibcmd_filedb::FileDb::open(&recorded_db).unwrap();
    let mut rows = source.config_rows("CONFIG").unwrap();
    drop(source);
    let form_uuid = "c099c30b-8a08-45b0-be7d-9594366e78a5";
    let orphan_uuid = "dddddddd-dddd-4ddd-8ddd-dddddddddddd";
    let mut orphan = rows
        .iter()
        .find(|row| row.file_name == form_uuid)
        .unwrap()
        .clone();
    let mut plain = String::new();
    flate2::read::DeflateDecoder::new(orphan.binary.as_slice())
        .read_to_string(&mut plain)
        .unwrap();
    let mut packed = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    packed
        .write_all(
            plain
                .replace(form_uuid, orphan_uuid)
                .replace("ListForm", "OrphanForm")
                .as_bytes(),
        )
        .unwrap();
    orphan.file_name = orphan_uuid.into();
    orphan.binary = packed.finish().unwrap();
    orphan.data_size = orphan.binary.len() as u64;
    let mut body = rows
        .iter()
        .find(|row| row.file_name == format!("{form_uuid}.0"))
        .unwrap()
        .clone();
    body.file_name = format!("{orphan_uuid}.0");
    rows.extend([orphan, body]);
    let (root, db) = lab("unselected-orphan-form");
    ibcmd_filedb::replace_config_table(&db, "CONFIG", &rows).unwrap();
    let before = fs::read(db.join("1Cv8.1CD")).unwrap();
    // A broad owner index sees this form with no owner. The selected parent
    // still has its own, valid child identity and its shallow native output.
    for (tag, flags, expected) in [
        ("shallow", vec![], recorded.join("shallow")),
        (
            "recursive",
            vec![OsString::from("--recursive")],
            recorded.join("recursive"),
        ),
    ] {
        let target = root.join(tag);
        let mut options = vec![opt("out", &target), "Catalog.CorpusList".into()];
        options.extend(flags);
        ok(&run(&db, &["objects"], &options));
        assert_eq!(tree(&target), tree(&expected));
    }
    assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
}

fn selected_with_legacy(db: &Path, target: &Path, names: &[&str], legacy: bool) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["infobase", "config", "export", "objects"])
        .arg(opt("db-path", db))
        .arg("--platform=8.5.1")
        .arg(opt("out", target))
        .args(names)
        .env("IBCMD_RS_LEGACY_EXPORT", if legacy { "1" } else { "0" })
        .env_remove("IBCMD_RS_MODEL_EXPORT")
        .output()
        .unwrap()
}

#[test]
fn selected_semantic_refusal_also_checks_narrow_and_legacy_writer_paths() {
    use ibcmd_rs::metadata_model::brace::Brace;
    let (root, db) = lab("invalid-module-bool");
    mutate_descriptor(&db, "6d1c2a0e-1cd0-4f00-9a00-000000000001", |descriptor| {
        let fields = descriptor.as_list_mut().unwrap()[1].as_list_mut().unwrap();
        assert_eq!(fields[2].as_atom(), Some("1"));
        fields[2] = Brace::num(99);
    });
    let mut failures = Vec::new();
    for legacy in [false, true] {
        let target = root.join(if legacy { "legacy" } else { "default" });
        let output =
            selected_with_legacy(&db, &target, &["CommonModule.ФайловаяБазаПроверка"], legacy);
        eprintln!(
            "selected invalid bool: legacy={legacy}, code={:?}, absent={}",
            output.status.code(),
            !target.exists()
        );
        if output.status.code() != Some(FAILED) || target.exists() {
            failures.push(format!(
                "legacy={legacy}, code={:?}, absent={}, stderr={}",
                output.status.code(),
                !target.exists(),
                String::from_utf8_lossy(&output.stderr)
            ));
        }
    }
    let (_recorded_root, recorded_db, _) = recorded_lab("owned");
    let mut source = ibcmd_filedb::FileDb::open(&recorded_db).unwrap();
    let rows = source.config_rows("CONFIG").unwrap();
    drop(source);
    for (tag, invalid) in [
        ("numeric", Brace::num(99)),
        ("token", Brace::atom("unknown")),
        ("string", Brace::str("unknown")),
        ("list", Brace::list(vec![Brace::num(0)])),
    ] {
        let (root, db) = lab("invalid-form-bool");
        ibcmd_filedb::replace_config_table(&db, "CONFIG", &rows).unwrap();
        mutate_descriptor(&db, "c099c30b-8a08-45b0-be7d-9594366e78a5", |descriptor| {
            let wrapper = descriptor.as_list_mut().unwrap()[1].as_list_mut().unwrap();
            wrapper[1].as_list_mut().unwrap()[2] = invalid;
        });
        for legacy in [false, true] {
            let target = root.join(if legacy { "legacy" } else { "default" });
            let output =
                selected_with_legacy(&db, &target, &["--recursive", "Catalog.CorpusList"], legacy);
            eprintln!(
                "selected invalid form bool: {tag}, legacy={legacy}, code={:?}, absent={}",
                output.status.code(),
                !target.exists()
            );
            if output.status.code() != Some(FAILED) || target.exists() {
                failures.push(format!(
                    "{tag}, legacy={legacy}, code={:?}, absent={}, stderr={}",
                    output.status.code(),
                    !target.exists(),
                    String::from_utf8_lossy(&output.stderr)
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "selected semantic refusal bypassed:\n{}",
        failures.join("\n")
    );
}

#[test]
fn selected_subsystem_with_existing_use_one_command_is_upgraded_in_the_model() {
    use ibcmd_rs::metadata_model::brace::Brace;
    let (root, db) = lab("supported-old-subsystem");
    let uuid = "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee";
    let xml = format!(
        r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21"><Subsystem uuid="{uuid}"><Properties><Name>LegacySubsystem</Name><IncludeHelpInContents>false</IncludeHelpInContents><IncludeInCommandInterface>true</IncludeInCommandInterface><UseOneCommand>true</UseOneCommand><Picture/><Explanation/><Content/></Properties><ChildObjects/></Subsystem></MetaDataObject>"#
    );
    install_synthetic_object(
        &db,
        "Subsystem",
        "LegacySubsystem",
        uuid,
        xml.as_bytes(),
        None,
    );
    let expected_path = root.join("current");
    let output = selected_with_legacy(
        &db,
        &expected_path,
        &["--recursive", "Configuration.Configuration"],
        false,
    );
    ok(&output);
    let expected = tree(&expected_path);
    mutate_descriptor(&db, uuid, |descriptor| {
        let fields = descriptor.as_list_mut().unwrap()[1].as_list_mut().unwrap();
        assert_eq!(fields[0].as_atom(), Some("22"));
        // The ninth field already stores UseOneCommand on this v21 row.
        fields[0] = Brace::num(21);
    });
    for legacy in [false, true] {
        let target = root.join(if legacy { "legacy" } else { "model-fallback" });
        let output = selected_with_legacy(
            &db,
            &target,
            &["--recursive", "Configuration.Configuration"],
            legacy,
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{stderr}");
        assert_eq!(tree(&target), expected);
        assert!(!stderr.contains("model export:"), "{stderr}");
    }
}

fn install_legacy_fallback_object(db: &Path, command: bool, invalid_slot: Option<usize>) -> String {
    use ibcmd_rs::metadata_model::brace::Brace;
    let uuid = "ffffffff-ffff-4fff-8fff-ffffffffffff";
    let (kind, name, properties) = if command {
        (
            "CommonCommand",
            "LegacyCommand",
            "<Group>ActionsPanelTools</Group><Representation>Auto</Representation><Picture/><ToolTip/><Shortcut/><IncludeHelpInContents>false</IncludeHelpInContents><CommandParameterType/><ParameterUseMode>Single</ParameterUseMode><ModifiesData>false</ModifiesData><OnMainServerUnavalableBehavior>Auto</OnMainServerUnavalableBehavior>",
        )
    } else {
        (
            "Subsystem",
            "LegacySubsystem",
            "<IncludeHelpInContents>false</IncludeHelpInContents><IncludeInCommandInterface>true</IncludeInCommandInterface><UseOneCommand>false</UseOneCommand><Picture/><Explanation/><Content/>",
        )
    };
    let xml = format!(
        r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21"><{kind} uuid="{uuid}"><Properties><Name>{name}</Name>{properties}</Properties><ChildObjects/></{kind}></MetaDataObject>"#
    );
    install_synthetic_object(db, kind, name, uuid, xml.as_bytes(), None);
    mutate_descriptor(db, uuid, |descriptor| {
        let payload = descriptor.as_list_mut().unwrap()[1].as_list_mut().unwrap();
        let fields = if command {
            let body = payload[1].as_list_mut().unwrap();
            let fields = body[2].as_list_mut().unwrap();
            assert_eq!(fields[0].as_atom(), Some("9"));
            assert_eq!(fields.pop().unwrap().as_atom(), Some("0"));
            fields[0] = Brace::num(8);
            fields
        } else {
            assert_eq!(payload[0].as_atom(), Some("22"));
            payload[0] = Brace::num(21);
            payload
        };
        if let Some(slot) = invalid_slot {
            if slot == fields.len() {
                fields.push(Brace::num(99));
            } else {
                fields[slot] = Brace::num(99);
            }
        }
    });
    format!("{kind}.{name}")
}

#[test]
fn selected_legacy_aliases_never_default_present_invalid_scalars() {
    let mut failures = Vec::new();
    for (command, slot) in [
        (false, 2),
        (false, 4),
        (false, 8),
        (true, 6),
        (true, 10),
        (true, 2),
        (true, 11),
        (true, 12),
    ] {
        let (root, db) = lab("legacy-alias-invalid-scalar");
        let name = install_legacy_fallback_object(&db, command, Some(slot));
        let database_before = fs::read(db.join("1Cv8.1CD")).unwrap();
        for legacy in [false, true] {
            for existing in [false, true] {
                let target = root.join(format!("out-{legacy}-{existing}"));
                if existing {
                    fs::create_dir(&target).unwrap();
                    fs::write(target.join("sentinel.txt"), b"unchanged").unwrap();
                }
                let before = if existing {
                    tree(&target)
                } else {
                    BTreeMap::new()
                };
                let output = selected_with_legacy(&db, &target, &[&name], legacy);
                let preserved =
                    target.exists() == existing && (!existing || tree(&target) == before);
                eprintln!(
                    "legacy alias scalar: command={command}, slot={slot}, legacy={legacy}, existing={existing}, code={:?}, preserved={preserved}",
                    output.status.code()
                );
                if output.status.code() != Some(FAILED) || !preserved {
                    failures.push(format!("command={command}, slot={slot}, legacy={legacy}, existing={existing}, code={:?}, preserved={preserved}, stderr={}",output.status.code(),String::from_utf8_lossy(&output.stderr)));
                }
            }
        }
        let target = root.join("unselected-language");
        let output = selected_with_legacy(&db, &target, &["Language.English"], false);
        ok(&output);
        assert_eq!(
            tree(&target),
            tree(&fixture().join("tiny-xml"))
                .into_iter()
                .filter(|(name, _)| name.starts_with("Languages/"))
                .collect()
        );
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), database_before);
    }
    assert!(
        failures.is_empty(),
        "legacy aliases silently accepted invalid present scalar values:\n{}",
        failures.join("\n")
    );
}

#[test]
fn selected_common_command_rev8_exports_through_model() {
    let (root, db) = lab("legacy-command-coverage");
    let name = install_legacy_fallback_object(&db, true, None);
    let target = root.join("model-export");
    let output = selected_with_legacy(&db, &target, &[&name], false);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    assert!(
        !stderr.contains("the legacy converter writes it"),
        "rev-8 CommonCommand should export natively through the model: {stderr}"
    );
    let exported = fs::read_to_string(target.join("CommonCommands/LegacyCommand.xml")).unwrap();
    assert!(
        exported.contains("<OnMainServerUnavalableBehavior>Auto</OnMainServerUnavalableBehavior>"),
        "{exported}"
    );
}

#[test]
fn extension_export_info_status_objects_and_base_sync_match_native_8327_hashes() {
    use sha2::{Digest, Sha256};

    let sha256 = |bytes: &[u8]| format!("{:x}", Sha256::digest(bytes));
    let hashes: serde_json::Value = serde_json::from_slice(
        &fs::read(fixture().join("extensions-8327/native-hashes.json")).unwrap(),
    )
    .unwrap();
    let root = crate::common::Scratch::adopt(std::env::temp_dir().join(format!(
        "native-ext-export-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    )));
    let applied_db = root.join("applied");
    let mixed_db = root.join("mixed");
    for (dir, gz) in [
        (&applied_db, "extensions-8327/applied.1CD.gz"),
        (&mixed_db, "extensions-8327/mixed.1CD.gz"),
    ] {
        fs::create_dir_all(dir).unwrap();
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(fs::File::open(fixture().join(gz)).unwrap())
            .read_to_end(&mut bytes)
            .unwrap();
        fs::write(dir.join("1Cv8.1CD"), bytes).unwrap();
    }
    let applied_before = fs::read(applied_db.join("1Cv8.1CD")).unwrap();
    let mixed_before = fs::read(mixed_db.join("1Cv8.1CD")).unwrap();

    let run_ext = |db: &Path, words: &[&str], options: &[OsString]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(windows_sys::Win32::System::Threading::DETACHED_PROCESS);
        }
        command
            .env("PATH", "")
            .args(["infobase", "config", "export"])
            .args(words)
            .arg(opt("db-path", db))
            .arg("--platform=8.3.27.2214")
            .args(options)
            .output()
            .unwrap()
    };

    // 1. `export info --extension` (stdout and --out) matches native ConfigDumpInfo.xml hash.
    let ext = "ТестРасширение";
    let applied_expected = &hashes["cases"]["applied"][ext];
    let mixed_expected = &hashes["cases"]["mixed"][ext];

    let info_dir = root.join("info-applied");
    fs::create_dir(&info_dir).unwrap();
    let info_out = run_ext(
        &applied_db,
        &["info", "--extension", ext],
        &[opt("out", &info_dir)],
    );
    ok(&info_out);
    let applied_info_path = info_dir.join("ConfigDumpInfo.xml");
    let applied_info_bytes = fs::read(&applied_info_path).unwrap();
    assert_eq!(
        sha256(&applied_info_bytes),
        applied_expected["ConfigDumpInfo.xml"].as_str().unwrap()
    );
    let info_stdout = run_ext(&applied_db, &["info", "-e", ext], &[]);
    ok(&info_stdout);
    assert_eq!(
        info_stdout.stdout,
        redirected_inventory(&applied_info_bytes).as_bytes()
    );

    // 2. `export status --extension`: unchanged on applied, detects modified module on mixed.
    let status_same = run_ext(
        &applied_db,
        &["status", "--extension", ext],
        &[opt("base", &applied_info_path)],
    );
    ok(&status_same);
    assert!(status_same.stdout.is_empty());

    let status_changed = run_ext(
        &mixed_db,
        &["status", "--extension", ext],
        &[opt("base", &applied_info_path)],
    );
    ok(&status_changed);
    let status_text = String::from_utf8(status_changed.stdout).unwrap();
    assert!(
        status_text.contains("modified: CommonModule.ТестРасширение_Модуль.Module"),
        "unexpected status output: {status_text:?}"
    );

    let status_short = run_ext(
        &mixed_db,
        &["status", "-e", ext, "--short"],
        &[opt("base", &applied_info_path)],
    );
    ok(&status_short);
    assert!(
        String::from_utf8(status_short.stdout)
            .unwrap()
            .contains("M: CommonModule.ТестРасширение_Модуль.Module")
    );

    // 3. `export objects --extension`: exports only requested object without ConfigDumpInfo.xml.
    let obj_dir = root.join("objects-ext");
    let obj_out = run_ext(
        &applied_db,
        &["objects", "--extension", ext],
        &[
            opt("out", &obj_dir),
            "CommonModule.ТестРасширение_Модуль".into(),
        ],
    );
    ok(&obj_out);
    let obj_tree = tree(&obj_dir);
    assert!(!obj_tree.contains_key("ConfigDumpInfo.xml"));
    assert_eq!(
        obj_tree.len(),
        2,
        "expected descriptor + module: {obj_tree:?}"
    );
    assert_eq!(
        sha256(&obj_tree["CommonModules/ТестРасширение_Модуль.xml"]),
        applied_expected["CommonModules/ТестРасширение_Модуль.xml"]
            .as_str()
            .unwrap()
    );
    assert_eq!(
        sha256(&obj_tree["CommonModules/ТестРасширение_Модуль/Ext/Module.bsl"]),
        applied_expected["CommonModules/ТестРасширение_Модуль/Ext/Module.bsl"]
            .as_str()
            .unwrap()
    );

    // Unknown object fails with exact native diagnostic.
    let bad_obj = run_ext(
        &applied_db,
        &["objects", "--extension", ext],
        &[
            opt("out", &root.join("bad-obj")),
            "CommonModule.NoSuchObject".into(),
        ],
    );
    assert_eq!(bad_obj.status.code(), Some(FAILED));
    assert!(
        String::from_utf8_lossy(&bad_obj.stderr)
            .contains("Объект метаданных CommonModule.NoSuchObject не существует в конфигурации.")
    );

    // 4. `export --extension --base`: writes only the changed module file + ConfigDumpInfo.xml.
    let base_out = root.join("incremental-base");
    let inc_out = run_ext(
        &mixed_db,
        &["--extension", ext],
        &[
            opt("base", &applied_info_path),
            base_out.as_os_str().to_owned(),
        ],
    );
    ok(&inc_out);
    let inc_tree = tree(&base_out);
    assert_eq!(
        inc_tree.keys().cloned().collect::<Vec<_>>(),
        vec![
            "CommonModules/ТестРасширение_Модуль/Ext/Module.bsl".to_owned(),
            "ConfigDumpInfo.xml".to_owned(),
        ]
    );
    assert_eq!(
        sha256(&inc_tree["CommonModules/ТестРасширение_Модуль/Ext/Module.bsl"]),
        mixed_expected["CommonModules/ТестРасширение_Модуль/Ext/Module.bsl"]
            .as_str()
            .unwrap()
    );
    assert_eq!(
        sha256(&inc_tree["ConfigDumpInfo.xml"]),
        mixed_expected["ConfigDumpInfo.xml"].as_str().unwrap()
    );

    // 5. `export --extension --sync`: no-op when unchanged, updates only changed files + preserves sidecar.
    let sync_dir = root.join("sync-ext");
    ok(&run_ext(
        &applied_db,
        &["--extension", ext],
        &[sync_dir.as_os_str().to_owned()],
    ));
    let sidecar = sync_dir.join("README.md");
    fs::write(&sidecar, b"keep-me").unwrap();
    let sync_noop = run_ext(
        &applied_db,
        &["--extension", ext, "--sync"],
        &[sync_dir.as_os_str().to_owned()],
    );
    ok(&sync_noop);
    fs::write(
        sync_dir.join("CommonModules/ТестРасширение_Модуль/Ext/Module.bsl"),
        b"local edit",
    )
    .unwrap();
    let expected = tree(&sync_dir);
    let descriptor = sync_dir.join("Configuration.xml");
    fs::rename(&descriptor, root.join("original.xml")).unwrap();
    ok(&run_ext(
        &applied_db,
        &["--extension", ext, "--sync"],
        &[sync_dir.as_os_str().to_owned()],
    ));
    assert_eq!(tree(&sync_dir), expected);
    stop_after_inventory_rename(&sync_dir);
    // A local edit alone does not change the extension inventory.
    fs::write(&descriptor, b"local edit").unwrap();
    ok(&run_ext(
        &applied_db,
        &["--extension", ext, "--sync"],
        &[sync_dir.as_os_str().to_owned()],
    ));
    assert!(!sync_dir.join(".ibcmd-sync-pending.json").exists());
    assert_eq!(fs::read(&descriptor).unwrap(), b"local edit");
    let sync_update = run_ext(
        &mixed_db,
        &["--extension", ext, "--sync"],
        &[sync_dir.as_os_str().to_owned()],
    );
    ok(&sync_update);
    assert_eq!(fs::read(&sidecar).unwrap(), b"keep-me");
    let synced = tree(&sync_dir);
    for (rel, expected_hash) in mixed_expected.as_object().unwrap() {
        assert_eq!(
            sha256(&synced[rel]),
            expected_hash.as_str().unwrap(),
            "mismatch after --sync on {rel}"
        );
    }

    // 6. Missing extension refuses cleanly with exit code 1.
    let missing = run_ext(
        &applied_db,
        &["info", "--extension", "NoSuchExtension"],
        &[],
    );
    assert_eq!(missing.status.code(), Some(1));

    // Read-only guarantee: neither database file changed.
    assert_eq!(
        fs::read(applied_db.join("1Cv8.1CD")).unwrap(),
        applied_before
    );
    assert_eq!(fs::read(mixed_db.join("1Cv8.1CD")).unwrap(), mixed_before);
}

#[test]
fn archive_export_import_and_dropin_flags_roundtrip_end_to_end() {
    let (root, db) = lab("archive-roundtrip");

    // 1. Export full main config to directory AND to ZIP archive, verify round-trip.
    let dir_out = root.join("main-dir");
    let zip_out = root.join("main.zip");
    ok(&run(&db, &[], &[dir_out.as_os_str().to_owned()]));
    ok(&run(&db, &["--archive"], &[zip_out.as_os_str().to_owned()]));
    assert!(zip_out.is_file());

    // 2. Export selected object to ZIP archive with --ignore-unresolved-refs.
    let obj_zip = root.join("obj.zip");
    ok(&run(
        &db,
        &["objects", "--archive", "--ignore-unresolved-refs"],
        &[
            opt("out", &obj_zip),
            "CommonModule.ФайловаяБазаПроверка".into(),
        ],
    ));
    assert!(obj_zip.is_file());

    // 3. Import full config from ZIP archive with --threads=2 into a fresh copy of the DB.
    let db_import = root.join("db-import");
    fs::create_dir(&db_import).unwrap();
    fs::copy(db.join("1Cv8.1CD"), db_import.join("1Cv8.1CD")).unwrap();
    let import_out = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args([
            "infobase",
            "config",
            "import",
            "--platform=8.5.1.1529",
            "--threads=2",
        ])
        .arg(opt("db-path", &db_import))
        .arg(&zip_out)
        .output()
        .unwrap();
    ok(&import_out);
    let after_import = root.join("after-import");
    ok(&run(
        &db_import,
        &[],
        &[after_import.as_os_str().to_owned()],
    ));
    assert_eq!(tree(&after_import), tree(&dir_out));

    // 4. Import selected file from ZIP archive via `import files --archive=<zip>`.
    let db_files = root.join("db-files");
    fs::create_dir(&db_files).unwrap();
    fs::copy(db.join("1Cv8.1CD"), db_files.join("1Cv8.1CD")).unwrap();
    let files_out = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args([
            "infobase",
            "config",
            "import",
            "files",
            "--platform=8.5.1.1529",
            "--threads=2",
        ])
        .arg(opt("db-path", &db_files))
        .arg(opt("archive", &obj_zip))
        .arg("CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl")
        .output()
        .unwrap();
    ok(&files_out);

    // 5. `config save` + `config load --force` round-trip.
    let saved_cf = root.join("saved.cf");
    let save_out = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["infobase", "config", "save"])
        .arg(opt("db-path", &db))
        .arg(&saved_cf)
        .output()
        .unwrap();
    ok(&save_out);
    let db_load = root.join("db-load");
    fs::create_dir(&db_load).unwrap();
    fs::copy(db.join("1Cv8.1CD"), db_load.join("1Cv8.1CD")).unwrap();
    let load_out = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["infobase", "config", "load", "--force"])
        .arg(opt("db-path", &db_load))
        .arg(&saved_cf)
        .output()
        .unwrap();
    ok(&load_out);
}
