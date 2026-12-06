//! Native 8.3.27 clean-room file infobases: two independent extensions, one
//! adopting a common module. Expected hashes come from ibcmd, not our writer.
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Output},
};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase/extensions-8327")
}
fn setup(tag: &str, state: &str) -> Scratch {
    let root = std::env::temp_dir().join(format!("file-extension-{tag}-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&root).unwrap();
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(
        fs::File::open(fixture().join(format!("{state}.1CD.gz"))).unwrap(),
    )
    .read_to_end(&mut bytes)
    .unwrap();
    fs::write(root.join("1Cv8.1CD"), bytes).unwrap();
    Scratch(root)
}
fn export(root: &Path, name: &str, output: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["infobase", "config", "export", "--platform=8.3.27"])
        .arg(format!("--db-path={}", root.display()))
        .arg(format!("--extension={name}"))
        .arg(output)
        .output()
        .unwrap()
}

fn export_named_profile(root: &Path, name: &str, output: &Path, platform: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    command
        .env("PATH", "")
        .args(["infobase", "config", "export"]);
    if let Some(platform) = platform {
        command.arg(format!("--platform={platform}"));
    }
    command
        .arg(format!("--db-path={}", root.display()))
        .arg(format!("--extension={name}"))
        .arg(output)
        .output()
        .unwrap()
}
fn hashes(root: &Path) -> BTreeMap<String, String> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .map(Result::unwrap)
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            (
                e.path()
                    .strip_prefix(root)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .replace('\\', "/"),
                format!("{:x}", Sha256::digest(fs::read(e.path()).unwrap())),
            )
        })
        .collect()
}
#[test]
fn named_extensions_match_native_in_active_and_prepared_states() {
    let expected: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture().join("native-hashes.json")).unwrap()).unwrap();
    for state in ["staged", "applied", "mixed"] {
        let root = setup(&format!("native-{state}"), state);
        let before = fs::read(root.0.join("1Cv8.1CD")).unwrap();
        for (i, name) in ["ТестРасширение", "ДругоеРасширение"].iter().enumerate()
        {
            let output = root.0.join(format!("out-{i}"));
            let result = export(&root.0, name, &output);
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            let actual = serde_json::to_value(hashes(&output)).unwrap();
            assert_eq!(actual, expected["cases"][state][name], "{state}/{name}");
            assert_eq!(fs::read(root.0.join("1Cv8.1CD")).unwrap(), before);
        }
    }
}

fn export_all(root: &Path, output: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .env("PATH", "")
        .args([
            "infobase",
            "config",
            "export",
            "all-extensions",
            "--platform=8.3.27.2214",
        ])
        .arg(format!("--db-path={}", root.display()))
        .arg(output)
        .output()
        .unwrap()
}

#[test]
fn all_file_extensions_match_independent_native_active_trees() {
    let expected: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture().join("native-hashes.json")).unwrap()).unwrap();
    let root = setup("bundle-active", "applied");
    let before = fs::read(root.0.join("1Cv8.1CD")).unwrap();
    let output = root.0.join("bundle");
    let result = export_all(&root.0, &output);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let names = fs::read_dir(&output)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        names,
        ["ДругоеРасширение".to_owned(), "ТестРасширение".to_owned()]
            .into_iter()
            .collect()
    );
    for name in names {
        let actual = serde_json::to_value(hashes(&output.join(&name))).unwrap();
        assert_eq!(
            actual,
            expected["cases"]["applied"][name.as_str()],
            "bundle/{name}"
        );
    }
    assert_eq!(fs::read(root.0.join("1Cv8.1CD")).unwrap(), before);
    let before_output = hashes(&output);
    assert!(!export_all(&root.0, &output).status.success());
    assert_eq!(hashes(&output), before_output);
    assert_eq!(fs::read(root.0.join("1Cv8.1CD")).unwrap(), before);
}

#[test]
fn all_file_extensions_refuse_any_prepared_generation_without_publication() {
    for state in ["staged", "mixed"] {
        let root = setup("bundle-prepared", state);
        let before = fs::read(root.0.join("1Cv8.1CD")).unwrap();
        let output = root.0.join("bundle");
        assert!(!export_all(&root.0, &output).status.success());
        assert!(!output.exists());
        assert_eq!(fs::read(root.0.join("1Cv8.1CD")).unwrap(), before);
    }
}

#[test]
fn all_file_extensions_publish_a_complete_empty_inventory() {
    let lab = Scratch(std::env::temp_dir().join(format!(
        "file-extension-bundle-empty-{}",
        uuid::Uuid::new_v4()
    )));
    fs::create_dir(&lab.0).unwrap();
    let path = lab.0.join("1Cv8.1CD");
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(
        fs::File::open(fixture().parent().unwrap().join("ru-empty.1CD.gz")).unwrap(),
    )
    .read_to_end(&mut bytes)
    .unwrap();
    fs::write(&path, &bytes).unwrap();
    let output = lab.0.join("bundle");
    let result = export_all(&lab.0, &output);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(output.is_dir());
    assert_eq!(fs::read_dir(&output).unwrap().count(), 0);
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn extension_property_update_is_atomic_and_preserves_every_other_file_row() {
    use ibcmd_filedb::{Cell, FileDb, Row};
    use ibcmd_mssql_extensions::registry::decode_extension_zipped_info;
    let lab = setup("property-update", "applied");
    let image = lab.0.join("1Cv8.1CD");
    let original = fs::read(&image).unwrap();
    let capture = || {
        let mut db = FileDb::open(&lab.0).unwrap();
        let tables = db.tables().map(|t| t.name.clone()).collect::<Vec<_>>();
        tables
            .into_iter()
            .map(|name| {
                let rows = db.rows(&name).unwrap();
                (name, rows)
            })
            .collect::<BTreeMap<String, Vec<Row>>>()
    };
    let before = capture();
    let query = |extra: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .env("PATH", "")
            .args([
                "infobase",
                "config",
                "extension",
                "update",
                "--name=ТестРасширение",
            ])
            .args(extra)
            .arg(format!("--db-path={}", lab.0.display()))
            .output()
            .unwrap()
    };
    let flags = [
        "--active=no",
        "--safe-mode=no",
        "--unsafe-action-protection=no",
        "--security-profile-name=ТестПрофиль",
        "--used-in-distributed-infobase=yes",
    ];
    let result = query(&flags);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let after = capture();
    assert_eq!(
        before.keys().collect::<Vec<_>>(),
        after.keys().collect::<Vec<_>>()
    );
    for (name, rows) in &before {
        if name != "_EXTENSIONSINFO" {
            assert_eq!(rows, &after[name], "{name}");
        }
    }
    let rows_before = &before["_EXTENSIONSINFO"];
    let rows_after = &after["_EXTENSIONSINFO"];
    for (old, new) in rows_before.iter().zip(rows_after) {
        let [
            _,
            _,
            Cell::String(name),
            _,
            _,
            _,
            Cell::Binary(blob),
            _,
            _,
            Cell::RowVersion(previous),
        ] = old.as_slice()
        else {
            panic!("fixture registry shape")
        };
        if name != "ТестРасширение" {
            assert_eq!(old, new);
            continue;
        }
        let [
            _,
            _,
            _,
            Cell::DateTime(clock),
            _,
            _,
            Cell::Binary(updated),
            _,
            Cell::Bool(distributed),
            Cell::RowVersion(version),
        ] = new.as_slice()
        else {
            panic!("postimage registry shape")
        };
        assert_eq!(clock.0, [0; 7]);
        assert!(*distributed);
        let old_info = decode_extension_zipped_info(blob).unwrap();
        let new_info = decode_extension_zipped_info(updated).unwrap();
        assert_eq!(old_info.active_cas_root, new_info.active_cas_root);
        assert_eq!(old_info.version, new_info.version);
        assert!(!new_info.active && !new_info.safe_mode && !new_info.unsafe_action_protection);
        assert_eq!(new_info.security_profile_name, "ТестПрофиль");
        assert_eq!(&previous[..8], &version[..8]);
        assert_ne!(previous, version);
        let previous_counter = u32::from_le_bytes(previous[8..12].try_into().unwrap());
        assert_eq!(&updated[27..31], &previous_counter.to_be_bytes());
    }
    assert_eq!(
        fs::read(lab.0.join("1Cv8.1CD.ibcmd-rs.bak")).unwrap(),
        original
    );
    let post = fs::read(&image).unwrap();
    let repeat = query(&flags);
    assert!(
        repeat.status.success(),
        "{}",
        String::from_utf8_lossy(&repeat.stderr)
    );
    assert_eq!(fs::read(&image).unwrap(), post);
    for refused in [
        vec!["--scope=data-separation"],
        vec!["--active=maybe"],
        vec!["--active=yes", "--active=no"],
    ] {
        let result = query(&refused);
        assert!(!result.status.success());
        assert_eq!(fs::read(&image).unwrap(), post);
    }
    let pending = setup("property-update-pending", "mixed");
    let bytes = fs::read(pending.0.join("1Cv8.1CD")).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .env("PATH", "")
        .args([
            "infobase",
            "config",
            "extension",
            "update",
            "--name=ТестРасширение",
            "--active=no",
        ])
        .arg(format!("--db-path={}", pending.0.display()))
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert_eq!(fs::read(pending.0.join("1Cv8.1CD")).unwrap(), bytes);
}

#[test]
fn native_registry_queries_report_active_digest_in_prepared_and_applied_states() {
    // Exact native stdout on the already committed clean-room snapshots.
    let entry = |name: &str, hash: &str| {
        format!(
            concat!(
                "name                         : \"{}\"\n",
                "version                      : \n",
                "active                       : yes\n",
                "purpose                      : customization\n",
                "safe-mode                    : yes\n",
                "security-profile-name        : \n",
                "unsafe-action-protection     : yes\n",
                "used-in-distributed-infobase : no\n",
                "scope                        : infobase\n",
                "hash-sum                     : \"{}\"\n\n",
            ),
            name, hash
        )
    };
    let terminator = if cfg!(windows) { "\r\n" } else { "\n" };
    for state in ["staged", "applied", "mixed"] {
        let lab = setup("registry-query", state);
        let before = fs::read(lab.0.join("1Cv8.1CD")).unwrap();
        let names = ["ТестРасширение", "ДругоеРасширение"];
        let hashes = if state == "staged" {
            ["AAAAAAAAAAAAAAAAAAAAAAAAAAA="; 2]
        } else {
            [
                "srijN1vTXmQ5lqDQDucX8cN4Q5E=",
                "g/xg7NUgjxJuOXyvx4MH5BVWe8c=",
            ]
        };
        let query = |args: &[&str]| {
            Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
                .env("PATH", "")
                .args(["infobase", "config", "extension"])
                .args(args)
                .arg(format!("--db-path={}", lab.0.display()))
                .output()
                .unwrap()
        };
        let listed = query(&["list"]);
        assert!(
            listed.status.success(),
            "{}",
            String::from_utf8_lossy(&listed.stderr)
        );
        assert_eq!(
            listed.stdout,
            format!(
                "{}{}{}",
                entry(names[0], hashes[0]),
                entry(names[1], hashes[1]),
                terminator
            )
            .as_bytes()
        );
        for (name, hash) in names.into_iter().zip(hashes) {
            let info = query(&["info", &format!("--name={name}")]);
            assert!(
                info.status.success(),
                "{}",
                String::from_utf8_lossy(&info.stderr)
            );
            assert_eq!(
                info.stdout,
                format!("{}{}", entry(name, hash), terminator).as_bytes()
            );
        }
        let missing = query(&["info", "--name=тестрасширение"]);
        assert_eq!(missing.status.code(), Some(1));
        assert!(missing.stdout.is_empty());
        assert!(String::from_utf8_lossy(&missing.stderr).contains("'тестрасширение' не найдено"));
        assert_eq!(query(&["info"]).status.code(), Some(2));
        assert_eq!(
            query(&["list", "--name=ТестРасширение"]).status.code(),
            Some(2)
        );
        let repeated = query(&["list"]);
        assert_eq!(repeated.stdout, listed.stdout);
        assert_eq!(fs::read(lab.0.join("1Cv8.1CD")).unwrap(), before);
    }
}

#[test]
fn empty_and_corrupt_registry_do_not_become_partial_inventory() {
    let lab = Scratch(
        std::env::temp_dir().join(format!("file-extension-empty-{}", uuid::Uuid::new_v4())),
    );
    fs::create_dir(&lab.0).unwrap();
    let path = lab.0.join("1Cv8.1CD");
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(
        fs::File::open(fixture().parent().unwrap().join("ru-empty.1CD.gz")).unwrap(),
    )
    .read_to_end(&mut bytes)
    .unwrap();
    fs::write(&path, &bytes).unwrap();
    let run = |root: &Path, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .env("PATH", "")
            .args(["infobase", "config", "extension"])
            .args(args)
            .arg(format!("--db-path={}", root.display()))
            .output()
            .unwrap()
    };
    let empty = run(&lab.0, &["list"]);
    assert!(
        empty.status.success(),
        "{}",
        String::from_utf8_lossy(&empty.stderr)
    );
    assert!(empty.stdout.is_empty());
    assert_eq!(
        run(&lab.0, &["info", "--name=Absent"]).status.code(),
        Some(1)
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);

    let corrupted = setup("registry-query-corrupt", "applied");
    let path = corrupted.0.join("1Cv8.1CD");
    let mut bytes = fs::read(&path).unwrap();
    let magic = ibcmd_schema::extension_registry::ExtensionRegistryLayout::MAGIC;
    let position = bytes
        .windows(magic.len())
        .position(|value| value == magic)
        .unwrap();
    bytes[position] = 0xff;
    fs::write(&path, &bytes).unwrap();
    for args in [&["list"][..], &["info", "--name=ТестРасширение"][..]] {
        let refused = run(&corrupted.0, args);
        assert!(!refused.status.success());
        assert!(refused.stdout.is_empty());
        assert!(String::from_utf8_lossy(&refused.stderr).contains("magic"));
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
}

#[test]
fn postgres_registry_queries_hold_one_snapshot_and_refuse_unclassified_states() {
    use ibcmd_schema::extension_registry::{
        ExtensionRegistryLayout as L, SqlExtensionStorageLayout as S,
    };
    use std::{
        io::Write,
        net::{TcpListener, TcpStream},
        thread,
        time::{Duration, Instant},
    };
    fn send(stream: &mut TcpStream, tag: u8, bytes: &[u8]) {
        stream.write_all(&[tag]).unwrap();
        stream
            .write_all(&((bytes.len() + 4) as u32).to_be_bytes())
            .unwrap();
        stream.write_all(bytes).unwrap();
    }
    fn row(stream: &mut TcpStream, values: &[&str]) {
        let mut body = (values.len() as u16).to_be_bytes().to_vec();
        for value in values {
            body.extend_from_slice(&(value.len() as u32).to_be_bytes());
            body.extend_from_slice(value.as_bytes());
        }
        send(stream, b'D', &body);
    }
    let lab = Scratch(std::env::temp_dir().join(format!(
        "ibcmd-pg-extension-registry-{}",
        uuid::Uuid::new_v4()
    )));
    fs::create_dir(&lab.0).unwrap();
    let defaults = lab.0.join("empty.toml");
    fs::write(&defaults, b"").unwrap();
    let block = |name: &str, purpose: &str, digest: &str| {
        format!(
            concat!(
                "name                         : \"{}\"\n",
                "version                      : \"1.0\"\n",
                "active                       : yes\n",
                "purpose                      : {}\n",
                "safe-mode                    : yes\n",
                "security-profile-name        : \n",
                "unsafe-action-protection     : yes\n",
                "used-in-distributed-infobase : no\n",
                "scope                        : infobase\n",
                "hash-sum                     : \"{}\"\n\n"
            ),
            name, purpose, digest
        )
    };
    for (scenario, selected, expected_queries, last) in [
        ("valid", None, 10, "COMMIT"),
        ("mixed", None, 10, "COMMIT"),
        ("mixed", Some("PreparedProbe"), 10, "COMMIT"),
        ("mixed", Some("ActiveProbe"), 10, "COMMIT"),
        ("topology", None, 6, "ROLLBACK"),
        ("drift", None, 7, "ROLLBACK"),
        ("ngs", None, 8, "ROLLBACK"),
        ("corrupt", None, 10, "ROLLBACK"),
        // A server returning ReadyForQuery alone does not prove BEGIN or
        // COMMIT. Never render any of the already fetched registry rows
        // after a wrong/ambiguous tag or unconfirmed transaction status.
        ("begin-tag", None, 2, "ROLLBACK"),
        ("begin-tags", None, 2, "ROLLBACK"),
        (
            "begin-idle",
            None,
            1,
            "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY",
        ),
        ("begin-failed", None, 2, "ROLLBACK"),
        (
            "lock-idle",
            None,
            4,
            "LOCK TABLE public._extensionsinfo, public._extensionsinfongs IN ACCESS SHARE MODE",
        ),
        ("payload-idle", None, 9, "SELECT encode(_idrref,'hex')"),
        ("payload-failed", None, 10, "ROLLBACK"),
        ("commit-tag", None, 10, "COMMIT"),
        ("commit-tags", None, 10, "COMMIT"),
        ("commit-status", None, 11, "ROLLBACK"),
        ("rollback-tag", None, 10, "ROLLBACK"),
        ("rollback-status", None, 10, "ROLLBACK"),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let server = listener.local_addr().unwrap().to_string();
        let worker = thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(15);
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(error)
                        if error.kind() == std::io::ErrorKind::WouldBlock
                            && Instant::now() < deadline =>
                    {
                        thread::sleep(Duration::from_millis(5))
                    }
                    Err(error) => panic!("registry listener: {error}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(15)))
                .unwrap();
            let mut length = [0; 4];
            stream.read_exact(&mut length).unwrap();
            let mut start = vec![0; u32::from_be_bytes(length) as usize - 4];
            stream.read_exact(&mut start).unwrap();
            send(&mut stream, b'R', &0u32.to_be_bytes());
            send(&mut stream, b'Z', b"I");
            let mut queries = Vec::new();
            loop {
                let mut header = [0; 5];
                match stream.read_exact(&mut header) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => break,
                    Err(error) => panic!("registry wire read: {error}"),
                };
                let mut bytes =
                    vec![0; u32::from_be_bytes(header[1..].try_into().unwrap()) as usize - 4];
                stream.read_exact(&mut bytes).unwrap();
                if header[0] == b'X' {
                    break;
                }
                assert_eq!(header[0], b'Q');
                let query = String::from_utf8(bytes[..bytes.len() - 1].to_vec()).unwrap();
                match query.as_str() {
                    q if q.starts_with("SELECT count(*)=2 AND NOT EXISTS") => row(
                        &mut stream,
                        &[if scenario == "topology" { "f" } else { "t" }],
                    ),
                    q if q.starts_with("SELECT c.relname::text,a.attnum") => {
                        for table in ["_extensionsinfo", "_extensionsinfongs"] {
                            for (ordinal, (name, namespace, kind, modifier)) in
                                S::POSTGRES_REGISTRY_COLUMNS.iter().enumerate()
                            {
                                let width = if scenario == "drift" && *name == "_extname" {
                                    modifier + 1
                                } else {
                                    *modifier
                                };
                                row(
                                    &mut stream,
                                    &[
                                        table,
                                        &(ordinal + 1).to_string(),
                                        name,
                                        namespace,
                                        kind,
                                        &width.to_string(),
                                        "1",
                                    ],
                                );
                            }
                        }
                    }
                    "SELECT count(*) FROM ONLY public._extensionsinfongs" => {
                        row(&mut stream, &[if scenario == "ngs" { "1" } else { "0" }])
                    }
                    q if q.starts_with("SELECT count(*),coalesce(max(octet_length") => row(
                        &mut stream,
                        &[
                            if scenario == "mixed" { "2" } else { "1" },
                            "13",
                            "100",
                            "34",
                        ],
                    ),
                    q if q.starts_with("SELECT encode(_idrref,'hex')") => {
                        let envelope = |digest| {
                            let mut packed = L::MAGIC.to_vec();
                            packed.extend([digest; L::DIGEST_BYTES]);
                            let mut body = vec![0; L::MIN_BODY_HEADER_BYTES];
                            body[..L::UNSAFE_ENABLED_HEADER.len()]
                                .copy_from_slice(&L::UNSAFE_ENABLED_HEADER);
                            body[L::SAFE_MODE] = 0x82;
                            body[L::SECURITY_PROFILE] = L::EMPTY_STRING_MARKER;
                            body[L::SECURITY_PROFILE + 1] = L::UTF8_MARKER;
                            body[L::SECURITY_PROFILE + 2] = 1;
                            packed.extend(body);
                            packed.push(b'x');
                            packed.extend([L::UTF8_MARKER, 3, b'1', b'.', b'0', 0x82, 0x82, 0x20]);
                            packed
                                .iter()
                                .map(|byte| format!("{byte:02x}"))
                                .collect::<String>()
                        };
                        if scenario == "mixed" {
                            // Send active before prepared: native order is
                            // purpose then registry order, not wire order.
                            row(
                                &mut stream,
                                &[
                                    &"02".repeat(16),
                                    "ActiveProbe",
                                    "1",
                                    "1",
                                    "1",
                                    "f",
                                    &envelope(7),
                                    L::EMPTY_FILE_MASTER_NODE,
                                ],
                            );
                        }
                        let hex =
                            if matches!(scenario, "corrupt" | "rollback-tag" | "rollback-status") {
                                "ff".to_owned()
                            } else {
                                envelope(0)
                            };
                        row(
                            &mut stream,
                            &[
                                &"01".repeat(16),
                                if scenario == "mixed" {
                                    "PreparedProbe"
                                } else {
                                    "CoverageProbe"
                                },
                                "1",
                                "0",
                                "1",
                                "f",
                                &hex,
                                L::EMPTY_FILE_MASTER_NODE,
                            ],
                        );
                    }
                    "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY"
                    | "SET LOCAL search_path=pg_catalog,public"
                    | "SET LOCAL row_security=off"
                    | "LOCK TABLE public._extensionsinfo, public._extensionsinfongs IN ACCESS SHARE MODE"
                    | "ROLLBACK"
                    | "COMMIT" => {}
                    _ => panic!("unexpected registry query {query}"),
                }
                let (tag, status): (&[u8], &[u8]) = match query.as_str() {
                    "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY" => match scenario {
                        "begin-tag" => (b"ROLLBACK\0", b"T"),
                        "begin-idle" => (b"BEGIN\0", b"I"),
                        "begin-failed" => (b"BEGIN\0", b"E"),
                        _ => (b"BEGIN\0", b"T"),
                    },
                    "COMMIT" => match scenario {
                        "commit-tag" => (b"ROLLBACK\0", b"I"),
                        "commit-status" => (b"COMMIT\0", b"T"),
                        _ => (b"COMMIT\0", b"I"),
                    },
                    "ROLLBACK" => match scenario {
                        "rollback-tag" => (b"COMMIT\0", b"I"),
                        "rollback-status" => (b"ROLLBACK\0", b"T"),
                        _ => (b"ROLLBACK\0", b"I"),
                    },
                    "LOCK TABLE public._extensionsinfo, public._extensionsinfongs IN ACCESS SHARE MODE"
                        if scenario == "lock-idle" =>
                    {
                        (b"LOCK TABLE\0", b"I")
                    }
                    q if q.starts_with("SELECT encode(_idrref,'hex')")
                        && scenario == "payload-idle" =>
                    {
                        (b"SELECT 1\0", b"I")
                    }
                    q if q.starts_with("SELECT encode(_idrref,'hex')")
                        && scenario == "payload-failed" =>
                    {
                        (b"SELECT 1\0", b"E")
                    }
                    _ => (b"OK\0", b"T"),
                };
                send(&mut stream, b'C', tag);
                if (scenario == "begin-tags" && query.starts_with("BEGIN"))
                    || (scenario == "commit-tags" && query == "COMMIT")
                {
                    send(&mut stream, b'C', tag);
                }
                send(&mut stream, b'Z', status);
                queries.push(query);
            }
            queries
        });
        let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        command
            .current_dir(&lab.0)
            .env("PATH", "")
            .env("IBCMD_RS_CONFIG", &defaults)
            .env_remove("IBCMD_DB_PSW")
            .args([
                "infobase",
                "config",
                "extension",
                if selected.is_some() { "info" } else { "list" },
                "--dbms=PostgreSQL",
                &format!("--db-server={server}"),
                "--db-name=synthetic",
                "--db-user=synthetic",
            ]);
        if let Some(name) = selected {
            command.arg(format!("--name={name}"));
        }
        let output = command.output().unwrap();
        let queries = worker.join().unwrap();
        let setup = [
            "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY",
            "SET LOCAL search_path=pg_catalog,public",
            "SET LOCAL row_security=off",
            "LOCK TABLE public._extensionsinfo, public._extensionsinfongs IN ACCESS SHARE MODE",
        ];
        assert_eq!(queries.first().unwrap(), setup[0]);
        assert!(
            !queries
                .iter()
                .any(|query| query.to_ascii_lowercase().contains("configcas"))
        );
        if matches!(scenario, "valid" | "mixed") {
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let end = if cfg!(windows) { "\r\n" } else { "\n" };
            let prepared = block(
                if scenario == "mixed" {
                    "PreparedProbe"
                } else {
                    "CoverageProbe"
                },
                "patch",
                "AAAAAAAAAAAAAAAAAAAAAAAAAAA=",
            );
            let active = block(
                "ActiveProbe",
                "customization",
                "BwcHBwcHBwcHBwcHBwcHBwcHBwc=",
            );
            let expected = match (scenario, selected) {
                ("mixed", None) => format!("{prepared}{active}{end}"),
                ("mixed", Some("ActiveProbe")) => format!("{active}{end}"),
                _ => format!("{prepared}{end}"),
            };
            assert_eq!(output.stdout, expected.into_bytes());
            assert!(output.stderr.is_empty());
        } else {
            assert!(
                !output.status.success(),
                "{scenario}: unconfirmed snapshot published"
            );
            assert!(
                output.stdout.is_empty(),
                "{scenario}: partial registry stdout"
            );
            if scenario.starts_with("rollback-") {
                assert!(
                    String::from_utf8_lossy(&output.stderr)
                        .contains("rollback could not be confirmed")
                );
            }
        }
        assert_eq!(queries.len(), expected_queries, "{scenario}: {queries:?}");
        assert!(
            queries.last().unwrap().starts_with(last),
            "{scenario}: {queries:?}"
        );
        if expected_queries >= 4 {
            assert_eq!(&queries[..4], setup);
        }
        if expected_queries >= 6 {
            assert!(queries[4].starts_with("SELECT count(*)=2 AND NOT EXISTS"));
        }
    }
}
#[test]
fn missing_extension_does_not_publish_a_tree_or_change_the_database() {
    let root = setup("missing", "applied");
    let before = fs::read(root.0.join("1Cv8.1CD")).unwrap();
    let output = root.0.join("missing");
    let run = export(&root.0, "ОтсутствующееРасширение", &output);
    assert_eq!(
        run.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(
        String::from_utf8_lossy(&run.stderr)
            .contains("расширение ОтсутствующееРасширение не найдено")
    );
    assert!(!output.exists());
    assert_eq!(fs::read(root.0.join("1Cv8.1CD")).unwrap(), before);
}

#[test]
fn implicit_named_file_version_uses_the_selected_active_or_prepared_cas() {
    let expected: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture().join("native-hashes.json")).unwrap()).unwrap();
    for state in ["staged", "applied", "mixed"] {
        let root = setup("named-implicit", state);
        let before = fs::read(root.0.join("1Cv8.1CD")).unwrap();
        let out = root.0.join("out");
        let run = export_named_profile(&root.0, "тестрасширение ", &out, None);
        assert!(
            run.status.success(),
            "{state}: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(
            serde_json::to_value(hashes(&out)).unwrap(),
            expected["cases"][state]["ТестРасширение"]
        );
        let missing_parent = root.0.join("absent-parent");
        let run = export_named_profile(
            &root.0,
            "ОтсутствующееРасширение",
            &missing_parent.join("out"),
            None,
        );
        assert_eq!(
            run.status.code(),
            Some(1),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert!(
            String::from_utf8_lossy(&run.stderr)
                .contains("расширение ОтсутствующееРасширение не найдено")
        );
        assert!(!missing_parent.exists());
        assert_eq!(fs::read(root.0.join("1Cv8.1CD")).unwrap(), before);
    }
}

#[cfg(unix)]
#[test]
fn named_file_output_never_canonicalizes_linked_empty_leaf_or_ancestor() {
    let root = setup("named-linked", "applied");
    let before = fs::read(root.0.join("1Cv8.1CD")).unwrap();
    let target = root.0.join("target");
    fs::create_dir_all(target.join("empty")).unwrap();
    let link = root.0.join("link");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let leaf = root.0.join("leaf");
    std::os::unix::fs::symlink(target.join("empty"), &leaf).unwrap();
    for platform in [None, Some("8.3.27.2214"), Some("8.5.1.1529")] {
        for output in [&leaf, &link.join("empty")] {
            let run = export_named_profile(&root.0, "ТестРасширение", output, platform);
            assert!(!run.status.success());
            assert!(
                String::from_utf8_lossy(&run.stderr).contains("linked output path"),
                "{}",
                String::from_utf8_lossy(&run.stderr)
            );
            assert_eq!(fs::read_dir(target.join("empty")).unwrap().count(), 0);
            assert!(leaf.is_symlink() && link.is_symlink());
        }
    }
    assert_eq!(fs::read(root.0.join("1Cv8.1CD")).unwrap(), before);
}

#[test]
fn native_name_case_and_trailing_spaces_select_the_same_extension() {
    let root = setup("name-spelling", "applied");
    let expected: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture().join("native-hashes.json")).unwrap()).unwrap();
    for (i, name) in ["тестрасширение", "ТестРасширение "].iter().enumerate()
    {
        let out = root.0.join(format!("spelling-{i}"));
        let run = export(&root.0, name, &out);
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(
            serde_json::to_value(hashes(&out)).unwrap(),
            expected["cases"]["applied"]["ТестРасширение"]
        );
    }
}

#[test]
fn corrupt_cas_and_unknown_registry_fail_before_publication() {
    for kind in [
        "missing-cas",
        "bad-digest",
        "registry-layout",
        "registry-envelope",
    ] {
        let root = setup(kind, "applied");
        let file = root.0.join("1Cv8.1CD");
        if kind == "missing-cas" || kind == "bad-digest" {
            let rows = ibcmd_filedb::FileDb::open(&root.0)
                .unwrap()
                .config_rows("CONFIGCAS")
                .unwrap();
            let mut bytes = fs::read(&file).unwrap();
            if kind == "missing-cas" {
                let needle: Vec<u8> = rows[0]
                    .file_name
                    .encode_utf16()
                    .flat_map(u16::to_le_bytes)
                    .collect();
                let at = bytes
                    .windows(needle.len())
                    .position(|v| v == needle)
                    .unwrap();
                bytes[at] = if bytes[at] == b'f' { b'e' } else { b'f' };
            } else {
                let needle = &rows[0].binary[..16];
                let at = bytes
                    .windows(needle.len())
                    .position(|v| v == needle)
                    .unwrap();
                bytes[at] ^= 1;
            }
            fs::write(&file, bytes).unwrap();
        } else {
            let mut bytes = fs::read(&file).unwrap();
            let needle: &[u8] = if kind == "registry-layout" {
                b"_EXTNAME"
            } else {
                &[0x43, 0xc2, 0x9a, 0x14]
            };
            let at = bytes
                .windows(needle.len())
                .position(|v| v == needle)
                .unwrap();
            bytes[at] ^= 1;
            fs::write(&file, bytes).unwrap();
        }
        let before = fs::read(&file).unwrap();
        let out = root.0.join("rejected");
        let result = export(&root.0, "ТестРасширение", &out);
        assert!(!result.status.success(), "{kind}");
        assert!(!out.exists(), "{kind}");
        assert_eq!(fs::read(&file).unwrap(), before, "{kind}");
        assert!(
            !fs::read_dir(&root.0).unwrap().map(Result::unwrap).any(|e| e
                .file_name()
                .to_string_lossy()
                .starts_with(".ibcmd-rs-extension-export-"))
        );
    }
}

#[test]
fn incomplete_staging_is_not_replaced_by_the_active_image() {
    let root = setup("incomplete", "staged");
    let rows = ibcmd_filedb::FileDb::open(&root.0)
        .unwrap()
        .config_rows("CONFIGCASSAVE")
        .unwrap();
    let row = rows
        .iter()
        .find(|r| r.file_name.ends_with("__configinfo"))
        .unwrap();
    let needle: Vec<u8> = row
        .file_name
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let mut bytes = fs::read(root.0.join("1Cv8.1CD")).unwrap();
    let at = bytes
        .windows(needle.len())
        .position(|v| v == needle)
        .unwrap();
    // Preserve the physical record size while removing the required root name.
    bytes[at + needle.len() - 2] ^= 1;
    fs::write(root.0.join("1Cv8.1CD"), bytes).unwrap();
    let before = fs::read(root.0.join("1Cv8.1CD")).unwrap();
    let out = root.0.join("out");
    let run = export(&root.0, "ТестРасширение", &out);
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("configinfo"));
    assert!(!out.exists());
    assert_eq!(fs::read(root.0.join("1Cv8.1CD")).unwrap(), before);
}

#[test]
fn output_contents_and_incremental_refusals_are_preserved() {
    let root = setup("output", "applied");
    let out = root.0.join("out");
    fs::create_dir(&out).unwrap();
    fs::write(out.join("keep"), b"original").unwrap();
    let result = export(&root.0, "ТестРасширение", &out);
    assert!(!result.status.success());
    assert_eq!(fs::read(out.join("keep")).unwrap(), b"original");
    for option in ["--sync", "--base=missing.xml"] {
        let output = root.0.join(option.replace(['=', '/'], "_"));
        let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["infobase", "config", "export", "--platform=8.3.27", option])
            .arg(format!("--db-path={}", root.0.display()))
            .arg("--extension=ТестРасширение")
            .arg(&output)
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(!output.exists());
    }
}

#[test]
fn a_staged_record_not_classified_by_the_manifest_is_refused() {
    let root = setup("unclassified", "staged");
    let rows = ibcmd_filedb::FileDb::open(&root.0)
        .unwrap()
        .config_rows("CONFIGCASSAVE")
        .unwrap();
    let row = rows
        .iter()
        .find(|r| !r.file_name.ends_with("__configinfo"))
        .unwrap();
    let needle: Vec<u8> = row
        .file_name
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let file = root.0.join("1Cv8.1CD");
    let mut bytes = fs::read(&file).unwrap();
    let at = bytes
        .windows(needle.len())
        .position(|v| v == needle)
        .unwrap();
    let logical_offset = row.file_name.find("__").unwrap() + 2;
    bytes[at + logical_offset * 2] ^= 1;
    fs::write(&file, bytes).unwrap();
    let out = root.0.join("out");
    let result = export(&root.0, "ТестРасширение", &out);
    assert!(!result.status.success());
    assert!(!out.exists());
    assert!(String::from_utf8_lossy(&result.stderr).contains("not classified"));
}

#[cfg(unix)]
#[test]
fn output_symlinks_are_refused_without_writing_the_target() {
    let root = setup("symlink", "applied");
    let target = root.0.join("target");
    fs::create_dir(&target).unwrap();
    let link = root.0.join("linked");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let result = export(&root.0, "ТестРасширение", &link);
    assert!(!result.status.success());
    assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
    assert!(link.is_symlink());
}

#[test]
fn an_oversized_physical_part_number_cannot_wrap_into_part_zero() {
    let root = setup("part-range", "applied");
    let mut db = ibcmd_filedb::FileDb::open(&root.0).unwrap();
    let rows = db.config_rows("CONFIGCAS").unwrap();
    let table = db.table("CONFIGCAS").unwrap();
    let part_offset = 1 + table
        .fields
        .iter()
        .take_while(|f| f.name != "PARTNO")
        .map(ibcmd_filedb::Field::size)
        .sum::<usize>();
    let needle: Vec<u8> = rows[0]
        .file_name
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    drop(db);
    let file = root.0.join("1Cv8.1CD");
    let mut bytes = fs::read(&file).unwrap();
    let text_at = bytes
        .windows(needle.len())
        .position(|v| v == needle)
        .unwrap();
    // The free flag and NVC character count precede the first UTF-16 unit.
    let record_at = text_at - 1 - std::mem::size_of::<u16>();
    // N(10): positive 4294967296, one past u32::MAX; formerly cast to zero.
    bytes[record_at + part_offset..record_at + part_offset + 6]
        .copy_from_slice(&[0x14, 0x29, 0x49, 0x67, 0x29, 0x60]);
    fs::write(&file, bytes).unwrap();
    let before = fs::read(&file).unwrap();
    let out = root.0.join("out");
    let result = export(&root.0, "ТестРасширение", &out);
    assert!(
        !result.status.success(),
        "an invalid physical part was published"
    );
    assert!(!out.exists());
    assert_eq!(fs::read(&file).unwrap(), before);
}

#[test]
fn unknown_staging_record_flags_cannot_hide_a_prepared_image() {
    let root = setup("unknown-staging-flag", "mixed");
    let file = root.0.join("1Cv8.1CD");
    let mut bytes = fs::read(&file).unwrap();
    let rows = ibcmd_filedb::FileDb::open(&root.0)
        .unwrap()
        .config_rows("CONFIGCASSAVE")
        .unwrap();
    assert!(!rows.is_empty());
    for row in rows {
        let needle: Vec<_> = row
            .file_name
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let positions: Vec<_> = bytes
            .windows(needle.len())
            .enumerate()
            .filter(|(at, value)| *at >= 3 && *value == needle && bytes[*at - 3] == 0)
            .map(|(at, _)| at)
            .collect();
        assert_eq!(positions.len(), 1);
        let record_start = positions[0] - 3;
        assert_eq!(bytes[record_start], 0);
        bytes[record_start] = 0xff;
    }
    fs::write(&file, &bytes).unwrap();
    let output = root.0.join("unknown-flag");
    let result = export(&root.0, "ТестРасширение", &output);
    assert!(
        !result.status.success(),
        "a corrupt prepared image fell back to active"
    );
    assert!(!output.exists());
    assert_eq!(fs::read(file).unwrap(), bytes);
}

#[test]
fn unmeasured_config_field_precision_and_collation_are_refused() {
    for (tag, from, to) in [
        (
            "part-precision",
            r#"{"PARTNO","N",0,10,0,"CS"}"#,
            r#"{"PARTNO","N",0,10,1,"CS"}"#,
        ),
        (
            "size-precision",
            r#"{"DATASIZE","N",0,20,0,"CS"}"#,
            r#"{"DATASIZE","N",0,20,1,"CS"}"#,
        ),
        (
            "name-collation",
            r#"{"FILENAME","NVC",0,128,0,"CI"}"#,
            r#"{"FILENAME","NVC",0,128,0,"CS"}"#,
        ),
        (
            "part-collation",
            r#"{"PARTNO","N",0,10,0,"CS"}"#,
            r#"{"PARTNO","N",0,10,0,"CI"}"#,
        ),
    ] {
        let root = setup(tag, "applied");
        let file = root.0.join("1Cv8.1CD");
        let mut bytes = fs::read(&file).unwrap();
        assert_eq!(from.len(), to.len());
        let offsets: Vec<_> = bytes
            .windows(from.len())
            .enumerate()
            .filter(|(_, value)| *value == from.as_bytes())
            .map(|(at, _)| at)
            .collect();
        assert!(!offsets.is_empty());
        for at in offsets {
            bytes[at..at + to.len()].copy_from_slice(to.as_bytes());
        }
        fs::write(&file, &bytes).unwrap();
        let output = root.0.join("unknown-profile");
        let result = export(&root.0, "ТестРасширение", &output);
        assert!(
            !result.status.success(),
            "unmeasured {tag} profile was published"
        );
        assert!(!output.exists());
        assert_eq!(fs::read(file).unwrap(), bytes);
    }
}

#[test]
fn unmeasured_cas_attributes_refuse_before_publication() {
    let root = setup("cas-attributes", "applied");
    let mut db = ibcmd_filedb::FileDb::open(&root.0).unwrap();
    let row = db.config_rows("CONFIGCAS").unwrap().remove(0);
    let table = db.table("CONFIGCAS").unwrap();
    let offset = 1 + table
        .fields
        .iter()
        .take_while(|f| f.name != "ATTRIBUTES")
        .map(ibcmd_filedb::Field::size)
        .sum::<usize>();
    let needle: Vec<_> = row
        .file_name
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    drop(db);
    let path = root.0.join("1Cv8.1CD");
    let mut bytes = fs::read(&path).unwrap();
    let positions: Vec<_> = bytes
        .windows(needle.len())
        .enumerate()
        .filter(|(at, v)| *at >= 3 && **v == needle && bytes[*at - 3] == 0)
        .map(|(at, _)| at)
        .collect();
    assert_eq!(positions.len(), 1);
    let record = positions[0] - 3;
    // N(5), positive one instead of the measured zero.
    bytes[record + offset..record + offset + 3].copy_from_slice(&[0x10, 0, 1]);
    fs::write(&path, &bytes).unwrap();
    let out = root.0.join("out");
    let result = export(&root.0, "ТестРасширение", &out);
    assert!(
        !result.status.success(),
        "unmeasured CAS Attributes were published"
    );
    assert!(!out.exists());
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn unknown_main_configuration_preparation_refuses_extension_publication() {
    let root = setup("main-prepared", "applied");
    let mut db = ibcmd_filedb::FileDb::open(&root.0).unwrap();
    assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
    let main = db.table("CONFIG").unwrap();
    let stage = db.table("CONFIGSAVE").unwrap();
    let old = format!(
        "{{\"Files\",{},{},{}}}",
        stage.records_page, stage.blob_page, stage.index_page
    );
    let replacement = format!(
        "{{\"Files\",{:02},{:02},{:02}}}",
        main.records_page, main.blob_page, main.index_page
    );
    assert_eq!(old.len(), replacement.len());
    drop(db);
    let path = root.0.join("1Cv8.1CD");
    let mut before = fs::read(&path).unwrap();
    let positions: Vec<_> = before
        .windows(old.len())
        .enumerate()
        .filter_map(|(i, bytes)| (bytes == old.as_bytes()).then_some(i))
        .collect();
    assert_eq!(positions.len(), 1);
    // Reuse valid CONFIG objects under the identical CONFIGSAVE schema. This
    // creates a nonempty, unclassified main stage without invoking a writer.
    before[positions[0]..positions[0] + old.len()].copy_from_slice(replacement.as_bytes());
    fs::write(&path, &before).unwrap();
    let mut db = ibcmd_filedb::FileDb::open(&root.0).unwrap();
    assert!(!db.config_rows("CONFIGSAVE").unwrap().is_empty());
    drop(db);
    let output = root.0.join("out");
    let result = export(&root.0, "ТестРасширение", &output);
    assert!(
        !result.status.success(),
        "an unmeasured prepared main configuration was ignored"
    );
    assert!(!output.exists());
    assert_eq!(fs::read(path).unwrap(), before);
}
