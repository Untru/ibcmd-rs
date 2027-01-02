//! Shared native version contract for CLI and RPC consumers.
mod common;

use ibcmd_rs::native_export_status::{ChangeKind, ConfigDumpInfoSnapshot};
fn tiny() -> Vec<u8> {
    include_bytes!("fixtures/file-infobase/tiny-xml/ConfigDumpInfo.xml").to_vec()
}

#[test]
fn config_check_is_read_only_and_rejects_missing_effective_descriptor() {
    use std::io::Read;
    use std::process::Command;

    let scratch = common::temp_dir("check-file-main");
    std::fs::create_dir(&*scratch).unwrap();
    let db = scratch.join("1Cv8.1CD");
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(&include_bytes!("fixtures/file-infobase/tiny.1CD.gz")[..])
        .read_to_end(&mut bytes)
        .unwrap();
    std::fs::write(&db, &bytes).unwrap();
    let fixture_rows = ibcmd_filedb::FileDb::open(&db)
        .unwrap()
        .config_rows("CONFIG")
        .unwrap();
    let descriptor = "6d1c2a0e-1cd0-4f00-9a00-000000000001";
    assert!(fixture_rows.iter().any(|row| row.file_name == descriptor));
    let missing = fixture_rows
        .iter()
        .filter(|row| row.file_name != descriptor)
        .cloned()
        .collect::<Vec<_>>();
    let check = |force: bool| {
        let before = std::fs::read(&db).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        command
            .args(["infobase", "config", "check"])
            .arg(format!("--db-path={}", scratch.display()))
            .current_dir(&*scratch)
            .env("PATH", "");
        if force {
            command.arg("--force");
        }
        let output = command.output().unwrap();
        assert_eq!(std::fs::read(&db).unwrap(), before);
        assert!(!scratch.join("configuration-check").exists());
        output
    };
    let assert_pass = |output: std::process::Output| {
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .collect::<Vec<_>>(),
            vec![
                "[INFO] Проверка корректности метаданных...",
                "[INFO] Проверка корректности метаданных успешно завершена",
            ]
        );
        assert!(
            output.stderr.is_empty(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    assert_pass(check(false));
    assert_pass(check(true));
    for table in ["CONFIG", "CONFIGSAVE"] {
        std::fs::write(&db, &bytes).unwrap();
        if table == "CONFIGSAVE" {
            ibcmd_filedb::open_for_write(&db)
                .unwrap()
                .replace("CONFIG", &[])
                .unwrap();
            ibcmd_filedb::open_for_write(&db)
                .unwrap()
                .replace("CONFIGSAVE", &fixture_rows)
                .unwrap();
            assert_pass(check(false));
            // Measured native check: redundant/absent deletions are harmless;
            // malformed counts, unknown flags and still-declared row names aren't.
            for (plain, valid) in [
                (format!("\u{feff}1,\"{descriptor}\",0"), false),
                (format!("\u{feff}1,\"{descriptor}\",1"), false),
                ("\u{feff}2,\"absent\",0".to_owned(), false),
                ("\u{feff}1,\"absent\",42".to_owned(), false),
                ("\u{feff}1,\"absent\",1".to_owned(), true),
                ("\u{feff}2,\"absent\",0,\"absent\",0".to_owned(), true),
            ] {
                let mut stage = fixture_rows.clone();
                let mut deleted = stage
                    .iter()
                    .find(|row| row.file_name == "versions")
                    .unwrap()
                    .clone();
                deleted.file_name = "deleted".to_owned();
                deleted.binary = ibcmd_module_blob::deflate_raw(plain.as_bytes()).unwrap();
                deleted.data_size = deleted.binary.len() as u64;
                stage.push(deleted);
                ibcmd_filedb::open_for_write(&db)
                    .unwrap()
                    .replace("CONFIGSAVE", &stage)
                    .unwrap();
                let result = check(false);
                if valid {
                    assert_pass(result);
                } else {
                    assert!(!result.status.success(), "accepted invalid deletion list");
                    assert!(
                        String::from_utf8_lossy(&result.stderr)
                            .contains("Нарушена целостность структуры конфигурации")
                    );
                }
            }
        }
        ibcmd_filedb::open_for_write(&db)
            .unwrap()
            .replace(table, &missing)
            .unwrap();
        let output = check(false);
        assert!(
            !output.status.success(),
            "missing {table} descriptor accepted"
        );
        assert!(
            String::from_utf8_lossy(&output.stderr)
                .contains("Нарушена целостность структуры конфигурации")
        );
    }
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(&include_bytes!("fixtures/file-infobase/empty.1CD.gz")[..])
        .read_to_end(&mut bytes)
        .unwrap();
    std::fs::write(&db, &bytes).unwrap();
    assert_pass(check(false));
}

#[test]
fn config_reset_discards_complete_file_stage_without_changing_retained_rows() {
    use std::{io::Read, process::Command};
    let fixtures =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase");
    for seed in ["tiny.1CD.gz", "empty.1CD.gz", "own-8327"] {
        let scratch = common::temp_dir(&format!("reset-{seed}"));
        std::fs::create_dir(&*scratch).unwrap();
        let db = scratch.join("1Cv8.1CD");
        let connection = format!("--db-path={}", scratch.display());
        let platform = if seed == "own-8327" {
            "--platform=8.3.27.2214"
        } else {
            "--platform=8.5.1.1529"
        };
        if seed == "own-8327" {
            let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
                .args([
                    "infobase",
                    "create",
                    platform,
                    "--locale=en_US",
                    "--create-database",
                    &connection,
                ])
                .env("PATH", "")
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
        } else {
            let mut bytes = Vec::new();
            flate2::read::GzDecoder::new(std::fs::File::open(fixtures.join(seed)).unwrap())
                .read_to_end(&mut bytes)
                .unwrap();
            std::fs::write(&db, bytes).unwrap();
        }
        let staged = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["infobase", "config", "import", platform, &connection])
            .arg(fixtures.join(if seed == "own-8327" {
                "empty-xml-8.3.27"
            } else {
                "tiny-source"
            }))
            .env("PATH", "")
            .output()
            .unwrap();
        assert!(
            staged.status.success(),
            "{}",
            String::from_utf8_lossy(&staged.stderr)
        );
        // One small, ordinary unrelated data table. Neither its description
        // nor record is in the reset's mutation set.
        {
            use ibcmd_filedb::{Cell, Field, FieldKind, Mutation, TableDefinition};
            let definition = TableDefinition {
                name: "_RESETPROBE".into(),
                fields: vec![Field {
                    name: "COUNTER".into(),
                    kind: FieldKind::Numeric,
                    nullable: false,
                    length: 10,
                    precision: 0,
                    case_insensitive: false,
                }],
                indexes: vec![],
            };
            ibcmd_filedb::open_for_write(&db)
                .unwrap()
                .mutate(&[Mutation::Define {
                    definition: &definition,
                    rows: &[vec![Cell::Number("42".into())]],
                }])
                .unwrap();
        }
        let snapshot = || {
            let mut reader = ibcmd_filedb::FileDb::open(&db).unwrap();
            let config = ["CONFIG", "CONFIGSAVE", "FILES", "PARAMS"].map(|table| {
                let mut rows = reader.config_rows(table).unwrap();
                rows.sort_by_key(|row| (row.file_name.clone(), row.part_no));
                rows
            });
            let retained = ["DBSCHEMA", "SCHEMASTORAGE", "_RESETPROBE"]
                .map(|table| reader.rows(table).unwrap());
            (config, retained)
        };
        let before = snapshot();
        assert!(!before.0[1].is_empty());
        let before_file = std::fs::read(&db).unwrap();
        let backup = scratch.join("1Cv8.1CD.ibcmd-rs.bak");
        let prior_backup = std::fs::read(&backup).unwrap();
        for denied in [
            "--extension=Unmeasured",
            "--ras-endpoint=127.0.0.1:1599",
            "--remote=unmeasured",
            "--user=Unmeasured",
            "--report=unmeasured.json",
        ] {
            let refused = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
                .args(["infobase", "config", "reset", &connection, denied])
                .env("PATH", "")
                .output()
                .unwrap();
            assert!(!refused.status.success(), "accepted {denied}");
            assert_eq!(std::fs::read(&db).unwrap(), before_file);
            assert_eq!(std::fs::read(&backup).unwrap(), prior_backup);
        }
        let reset = || {
            Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
                .args(["infobase", "config", "reset", &connection])
                .env("PATH", "")
                .output()
                .unwrap()
        };
        let result = reset();
        assert!(
            result.status.success(),
            "{seed}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        let after = snapshot();
        assert!(after.0[1].is_empty());
        assert_eq!(after.0[0], before.0[0]);
        assert_eq!(after.0[2], before.0[2]);
        assert_eq!(after.0[3], before.0[3]);
        assert_eq!(after.1, before.1);
        assert_eq!(std::fs::read(&backup).unwrap(), before_file);
        let after_file = std::fs::read(&db).unwrap();
        assert!(reset().status.success());
        assert_eq!(std::fs::read(&db).unwrap(), after_file);
        assert_eq!(std::fs::read(&backup).unwrap(), before_file);
    }
}

#[test]
fn config_reset_refuses_truncated_and_missing_stage_inventory_preserving_file_and_backup() {
    use std::{io::Read, process::Command};
    for truncated in [false, true] {
        let scratch = common::temp_dir("reset-invalid-stage");
        std::fs::create_dir(&*scratch).unwrap();
        let db = scratch.join("1Cv8.1CD");
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(&include_bytes!("fixtures/file-infobase/tiny.1CD.gz")[..])
            .read_to_end(&mut bytes)
            .unwrap();
        std::fs::write(&db, bytes).unwrap();
        let connection = format!("--db-path={}", scratch.display());
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/file-infobase/tiny-source");
        let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args([
                "infobase",
                "config",
                "import",
                "--platform=8.5.1.1529",
                &connection,
            ])
            .arg(source)
            .env("PATH", "")
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let mut session = ibcmd_filedb::open_for_write(&db).unwrap();
        let mut rows = session.config_rows("CONFIGSAVE").unwrap();
        if truncated {
            rows.iter_mut()
                .find(|row| row.file_name != "versions")
                .unwrap()
                .data_size += 1;
        } else {
            rows.retain(|row| row.file_name != "versions");
        }
        session.replace("CONFIGSAVE", &rows).unwrap();
        let before = std::fs::read(&db).unwrap();
        let backup = scratch.join("1Cv8.1CD.ibcmd-rs.bak");
        let before_backup = std::fs::read(&backup).unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["infobase", "config", "reset", &connection])
            .env("PATH", "")
            .output()
            .unwrap();
        assert!(!result.status.success(), "invalid stage was reset");
        assert!(String::from_utf8_lossy(&result.stderr).contains("incomplete"));
        assert_eq!(std::fs::read(&db).unwrap(), before);
        assert_eq!(std::fs::read(&backup).unwrap(), before_backup);
    }
}
#[test]
fn generation_id_reads_native_main_configuration_without_mutating_file() {
    use ibcmd_restructure::configuration_service::{inflate_complete_row, parse_versions_plain};
    use std::io::Read;
    use std::process::Command;
    let scratch = common::temp_dir("generation-id");
    std::fs::create_dir(&*scratch).unwrap();
    let db = scratch.join("1Cv8.1CD");
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(&include_bytes!("fixtures/file-infobase/tiny.1CD.gz")[..])
        .read_to_end(&mut bytes)
        .unwrap();
    std::fs::write(&db, &bytes).unwrap();
    let mut reader = ibcmd_filedb::FileDb::open(&db).unwrap();
    let rows = reader.config_rows("CONFIG").unwrap();
    let row = rows.iter().find(|row| row.file_name == "versions").unwrap();
    let generation = parse_versions_plain(&inflate_complete_row(&row.binary).unwrap())
        .unwrap()
        .generation;
    let id = uuid::Uuid::parse_str(&generation).unwrap();
    let mut expected = format!(
        "{}00000000",
        id.to_bytes_le()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    );
    expected.push_str(if cfg!(windows) { "\n\r\n" } else { "\n\n" });
    drop(reader);
    let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["infobase", "config", "generation-id"])
        .arg(format!("--db-path={}", scratch.display()))
        .env("PATH", "")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, expected.as_bytes());
    for options in [
        &["--user=test-user", "--password="][..],
        &["-u", "test-user", "-P", "test-secret"],
        &["--password=test-secret"],
    ] {
        let compatible = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["infobase", "config", "generation-id"])
            .arg(format!("--db-path={}", scratch.display()))
            .args(options)
            .env("PATH", "")
            .output()
            .unwrap();
        assert!(compatible.status.success());
        assert_eq!(compatible.stdout, expected.as_bytes());
        let stderr = String::from_utf8_lossy(&compatible.stderr);
        assert!(stderr.contains("[WARN]"));
        assert!(!stderr.contains("test-user") && !stderr.contains("test-secret"));
    }
    let refused = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["infobase", "config", "generation-id"])
        .arg(format!("--db-path={}", scratch.display()))
        .env("PATH", "")
        .env("IBCMD_RS_ROW_OVERRIDE_DIR", &*scratch)
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert!(refused.stdout.is_empty());
    assert_eq!(std::fs::read(db).unwrap(), bytes);
}

fn read_native_generation(rows: &[ibcmd_filedb::ConfigRow]) -> String {
    use ibcmd_restructure::configuration_service::{inflate_complete_row, parse_versions_plain};
    let row = rows.iter().find(|row| row.file_name == "versions").unwrap();
    parse_versions_plain(&inflate_complete_row(&row.binary).unwrap())
        .unwrap()
        .generation
}

fn generation_command(args: &[std::ffi::OsString]) -> std::process::Output {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    command.args(args).env("PATH", "");
    for (key, _) in std::env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("IBCMD_")
        {
            command.env_remove(key);
        }
    }
    command.output().unwrap()
}

fn generation_read(db: &std::path::Path, expected: Option<&str>) {
    let data = db.join("1Cv8.1CD");
    let before = std::fs::read(&data).unwrap();
    let backup = ibcmd_filedb::backup_file(db);
    let backup_before = std::fs::read(&backup).ok();
    let entries = std::fs::read_dir(db).unwrap().count();
    let result = generation_command(&[
        "infobase".into(),
        "config".into(),
        "generation-id".into(),
        format!("--db-path={}", db.display()).into(),
    ]);
    if let Some(expected) = expected {
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let id = uuid::Uuid::parse_str(expected).unwrap();
        let mut wire = format!(
            "{}00000000",
            id.to_bytes_le()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
        wire.push_str(if cfg!(windows) { "\n\r\n" } else { "\n\n" });
        assert_eq!(result.stdout, wire.as_bytes());
    } else {
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
    }
    assert_eq!(std::fs::read(data).unwrap(), before);
    assert_eq!(std::fs::read(backup).ok(), backup_before);
    assert_eq!(std::fs::read_dir(db).unwrap().count(), entries);
}

fn staged_version(
    active: &[ibcmd_filedb::ConfigRow],
    generation: &str,
    uncounted: bool,
    ghost: bool,
) -> ibcmd_filedb::ConfigRow {
    use ibcmd_restructure::configuration_service::{inflate_complete_row, parse_versions_plain};
    let mut row = active
        .iter()
        .find(|row| row.file_name == "versions")
        .unwrap()
        .clone();
    let mut versions = parse_versions_plain(&inflate_complete_row(&row.binary).unwrap()).unwrap();
    versions.generation = generation.into();
    if ghost {
        versions.entries.insert(
            uuid::Uuid::new_v4().to_string(),
            uuid::Uuid::new_v4().to_string(),
        );
    }
    let mut plain = format!(
        "\u{feff}{{1,{},\"\",{}",
        versions.entries.len() + 1 - usize::from(uncounted),
        versions.generation
    );
    for (name, value) in versions.entries {
        plain.push_str(&format!(",\r\n\"{name}\",{value}"));
    }
    plain.push('}');
    row.binary = ibcmd_restructure::names::deflate(plain.as_bytes()).unwrap();
    row.data_size = row.binary.len() as u64;
    row
}

#[test]
fn generation_id_file_both_profiles_selects_complete_stage_and_preserves_bytes() {
    use ibcmd_filedb::{FileDb, Mutation, open_for_write};
    use std::fs;
    for (platform, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let scratch = common::temp_dir("generation-id-both-profiles");
        fs::create_dir(&*scratch).unwrap();
        let db = scratch.join("base");
        let source = scratch.join("source");
        fs::create_dir_all(source.join("Languages")).unwrap();
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/file-infobase")
            .join(fixture);
        fs::copy(
            fixture.join("Configuration.xml"),
            source.join("Configuration.xml"),
        )
        .unwrap();
        for language in fs::read_dir(fixture.join("Languages")).unwrap() {
            let language = language.unwrap();
            fs::copy(
                language.path(),
                source.join("Languages").join(language.file_name()),
            )
            .unwrap();
        }
        let dbarg = std::ffi::OsString::from(format!("--db-path={}", db.display()));
        let platform = std::ffi::OsString::from(format!("--platform={platform}"));
        let create = generation_command(&[
            "infobase".into(),
            "create".into(),
            dbarg.clone(),
            platform.clone(),
            "--create-database".into(),
            "--locale=en_US".into(),
        ]);
        assert!(
            create.status.success(),
            "{}",
            String::from_utf8_lossy(&create.stderr)
        );
        generation_read(&db, Some("00000000-0000-0000-0000-000000000000"));
        let import = generation_command(&[
            "infobase".into(),
            "config".into(),
            "import".into(),
            dbarg,
            platform,
            source.into_os_string(),
        ]);
        assert!(
            import.status.success(),
            "{}",
            String::from_utf8_lossy(&import.stderr)
        );
        let mut opened = FileDb::open(&db).unwrap();
        let mut active = opened.config_rows("CONFIGSAVE").unwrap();
        drop(opened);
        let initial = read_native_generation(&active);
        generation_read(&db, Some(&initial));
        // Synthetic promotion of this small owned fixture, not an apply
        // executor or a claim of native apply parity.
        active.retain(|row| row.file_name != "deleted");
        open_for_write(&db)
            .unwrap()
            .mutate(&[
                Mutation::Config {
                    table: "CONFIG",
                    rows: &active,
                },
                Mutation::Config {
                    table: "CONFIGSAVE",
                    rows: &[],
                },
            ])
            .unwrap();
        generation_read(&db, Some(&initial));
        let stage_generation = uuid::Uuid::new_v4().to_string();
        let selected = staged_version(&active, &stage_generation, true, false);
        open_for_write(&db)
            .unwrap()
            .replace("CONFIGSAVE", &[selected.clone()])
            .unwrap();
        generation_read(&db, Some(&stage_generation));
        let incomplete = active
            .iter()
            .find(|row| row.file_name == "root")
            .unwrap()
            .clone();
        open_for_write(&db)
            .unwrap()
            .replace("CONFIGSAVE", &[incomplete])
            .unwrap();
        generation_read(&db, Some(&initial));
        let ghost = staged_version(&active, &stage_generation, false, true);
        open_for_write(&db)
            .unwrap()
            .replace("CONFIGSAVE", &[ghost])
            .unwrap();
        generation_read(&db, None);
        let mut broken = active
            .iter()
            .find(|row| row.file_name == "version")
            .unwrap()
            .clone();
        broken.binary = vec![42];
        broken.data_size = 1;
        open_for_write(&db)
            .unwrap()
            .replace("CONFIGSAVE", &[selected, broken])
            .unwrap();
        generation_read(&db, None);
    }
}

#[test]
fn versions_are_observed_even_when_source_xml_was_not_changed() {
    let baseline = tiny();
    let old = ConfigDumpInfoSnapshot::parse(&baseline).unwrap();
    let text = String::from_utf8(baseline).unwrap();
    // No source-file input is involved: native import can restamp these rows
    // while retaining exactly the same Configuration/Language XML bytes.
    let changed = text
        .replace("a86111168911c14b90b4fc704b63ebe600000000", &"0".repeat(40))
        .replace("446fd6627b646645af71333b00c13f6f00000000", &"1".repeat(40));
    assert_ne!(changed, text);
    let current = ConfigDumpInfoSnapshot::parse(changed.as_bytes()).unwrap();
    let result = current.compare(&old);
    assert!(!result.full_required);
    assert_eq!(result.changes.len(), 2);
    assert!(
        result
            .changes
            .iter()
            .all(|entry| entry.kind == ChangeKind::Modified)
    );
    assert_eq!(result.changes[0].name, "Configuration.Configuration");
    assert_eq!(result.changes[1].name, "Language.English");
    assert!(
        result
            .changes
            .iter()
            .all(|entry| entry.reference_version.as_deref() != Some(entry.config_version.as_str()))
    );
}
#[test]
fn native_header_only_difference_is_not_a_version_change() {
    let bytes = tiny();
    let current = ConfigDumpInfoSnapshot::parse(&bytes).unwrap();
    let older = String::from_utf8(bytes)
        .unwrap()
        .replace("version=\"2.21\"", "version=\"2.20\"");
    let status = current.compare(&ConfigDumpInfoSnapshot::parse(older.as_bytes()).unwrap());
    assert!(!status.full_required);
    assert!(status.changes.is_empty());
    assert_eq!(status.text(false), "");
}
#[test]
fn rename_or_deleted_reference_requires_full_export() {
    let bytes = tiny();
    let current = ConfigDumpInfoSnapshot::parse(&bytes).unwrap();
    let renamed = String::from_utf8(bytes).unwrap().replace(
        "CommonModule.ФайловаяБазаПроверка\"",
        "CommonModule.PreviousName\"",
    );
    let status = current.compare(&ConfigDumpInfoSnapshot::parse(renamed.as_bytes()).unwrap());
    assert!(status.full_required);
    assert_eq!(status.text(false), "modified: all\n");
    assert_eq!(status.text(true), "M: all\n");
}
#[test]
fn rename_under_second_owner_of_shared_part_requires_full_export() {
    let xml = r#"<ConfigDumpInfo><ConfigVersions>
        <Metadata name="AccumulationRegister.A" id="a" configVersion="v1">
            <Metadata name="AccumulationRegister.A.Attribute.First" id="p"/>
        </Metadata>
        <Metadata name="AccumulationRegister.B" id="b" configVersion="v2">
            <Metadata name="AccumulationRegister.B.Attribute.Second" id="p"/>
        </Metadata>
        </ConfigVersions></ConfigDumpInfo>"#;
    let original = ConfigDumpInfoSnapshot::parse(xml.as_bytes()).unwrap();
    let encoded = serde_json::to_value(&original).unwrap();
    assert_eq!(
        encoded["parts"]["a/p"],
        "AccumulationRegister.A.Attribute.First"
    );
    assert_eq!(
        encoded["parts"]["b/p"],
        "AccumulationRegister.B.Attribute.Second"
    );
    assert_eq!(
        serde_json::from_value::<ConfigDumpInfoSnapshot>(encoded).unwrap(),
        original
    );
    let mut legacy = original.clone();
    legacy.parts.clear();
    legacy
        .parts
        .insert("p".into(), "AccumulationRegister.B.Attribute.Second".into());
    assert!(!original.compare(&legacy).full_required);
    assert!(legacy.compare(&original).full_required);
    let renamed = xml.replace("Attribute.Second", "Attribute.Renamed");
    let current = ConfigDumpInfoSnapshot::parse(renamed.as_bytes()).unwrap();
    assert!(!original.compare(&original).full_required);
    assert!(current.compare(&original).full_required);
}
#[test]
fn malformed_inventory_is_rejected() {
    assert!(ConfigDumpInfoSnapshot::parse(b"<ConfigDumpInfo/>").is_err());
    assert!(
        ConfigDumpInfoSnapshot::parse(b"<ConfigDumpInfo><Anything/></ConfigDumpInfo>").is_err()
    );
    assert!(
        ConfigDumpInfoSnapshot::parse(
            b"<ConfigDumpInfo><ConfigVersions/><ConfigVersions/></ConfigDumpInfo>"
        )
        .is_err()
    );
    assert!(ConfigDumpInfoSnapshot::parse(b"not XML").is_err());
    assert!(ConfigDumpInfoSnapshot::parse(b"<ConfigDumpInfo><ConfigVersions><Metadata name=\"X\"/></ConfigVersions></ConfigDumpInfo>").is_err());
}

#[test]
fn inventory_reader_refuses_diagnostic_writes_before_reading_any_source() {
    use clap::Parser;
    use ibcmd_rs::cli::{Cli, Commands};
    let root = std::env::temp_dir().join(format!("inventory-no-write-{}", uuid::Uuid::new_v4()));
    let _scratch = crate::common::Scratch::adopt(&root);
    let journal = root.join("journal.json");
    let cli = Cli::try_parse_from([
        std::ffi::OsString::from("ibcmd-rs"),
        "mssql-dump-config".into(),
        "--rows-dir".into(),
        root.join("absent-rows").into_os_string(),
        "--runtime-journal".into(),
        journal.clone().into_os_string(),
        "--extract-metadata-xml".into(),
        "--extract-module-text".into(),
        "--no-binary-rows".into(),
        "-o".into(),
        root.join("out").into_os_string(),
    ])
    .unwrap();
    let Commands::MssqlDumpConfig(args) = cli.command else {
        panic!("dump args expected")
    };
    let error = ibcmd_rs::mssql_dump::read_config_dump_info(&args).unwrap_err();
    assert!(error.to_string().contains("runtime_journal"));
    assert!(!root.exists());
}

#[test]
fn owner_mapping_uses_canonical_descriptors_and_exposes_missing_coverage() {
    let snapshot = ConfigDumpInfoSnapshot::parse(&tiny()).unwrap();
    let owners = snapshot.owners();
    assert!(owners.unmapped_ids.is_empty());
    assert_eq!(owners.by_id.len(), snapshot.entries.len());
    let module = owners
        .by_id
        .get("6d1c2a0e-1cd0-4f00-9a00-000000000001.0")
        .unwrap();
    assert_eq!(module.object, "CommonModule.ФайловаяБазаПроверка");
    assert_eq!(module.root, module.object);
    assert_eq!(
        owners
            .by_id
            .get("afb733a6-eae8-418b-b73c-fb9eb581e093")
            .unwrap()
            .object,
        "Configuration"
    );
    let orphan=ConfigDumpInfoSnapshot::parse(b"<ConfigDumpInfo><ConfigVersions><Metadata name=\"FutureKind.X.Module\" id=\"00000000-0000-0000-0000-000000000001.0\" configVersion=\"v\"/></ConfigVersions></ConfigDumpInfo>").unwrap();
    assert_eq!(orphan.owners().unmapped_ids.len(), 1);
}

#[test]
#[ignore = "optional private read-only corpus: set IBCMD_RS_NATIVE_STATUS_PRIVATE_XML"]
fn private_inventory_owner_coverage_is_complete() {
    let path = std::env::var_os("IBCMD_RS_NATIVE_STATUS_PRIVATE_XML")
        .expect("explicit private fixture path");
    let bytes = std::fs::read(path).unwrap();
    let snapshot = ConfigDumpInfoSnapshot::parse(&bytes).unwrap();
    let owners = snapshot.owners();
    println!(
        "version_entries={} mapped={} unmapped={}",
        snapshot.entries.len(),
        owners.by_id.len(),
        owners.unmapped_ids.len()
    );
    assert!(
        owners.unmapped_ids.is_empty(),
        "unmapped count={}",
        owners.unmapped_ids.len()
    );
    assert_eq!(owners.by_id.len(), snapshot.entries.len());
}

#[test]
fn nested_owner_is_never_silently_collapsed_to_its_root() {
    let xml=b"<ConfigDumpInfo><ConfigVersions><Metadata name=\"Catalog.X\" id=\"00000000-0000-0000-0000-000000000001\" configVersion=\"v\"/><Metadata name=\"Catalog.X.FutureKind.Y\" id=\"00000000-0000-0000-0000-000000000002\" configVersion=\"v\"/><Metadata name=\"Catalog.X.Form.F.Form\" id=\"00000000-0000-0000-0000-000000000003.0\" configVersion=\"v\"/></ConfigVersions></ConfigDumpInfo>";
    let owners = ConfigDumpInfoSnapshot::parse(xml).unwrap().owners();
    assert_eq!(
        owners.unmapped_ids,
        vec!["00000000-0000-0000-0000-000000000002"]
    );
    // A recognized nested owner is retained even in an incomplete snapshot.
    let form = owners
        .by_id
        .get("00000000-0000-0000-0000-000000000003.0")
        .unwrap();
    assert_eq!(form.object, "Catalog.X.Form.F");
    assert_eq!(form.root, "Catalog.X");
}

#[test]
fn inline_command_module_preserves_native_owner_and_rolls_into_owning_xml() {
    let xml=b"<ConfigDumpInfo><ConfigVersions><Metadata name=\"Catalog.X\" id=\"00000000-0000-0000-0000-000000000001\" configVersion=\"v\"/><Metadata name=\"Catalog.X.Command.C.CommandModule\" id=\"00000000-0000-0000-0000-000000000002.0\" configVersion=\"v\"/></ConfigVersions></ConfigDumpInfo>";
    let owners = ConfigDumpInfoSnapshot::parse(xml).unwrap().owners();
    assert!(owners.unmapped_ids.is_empty());
    let command = owners
        .by_id
        .get("00000000-0000-0000-0000-000000000002.0")
        .unwrap();
    assert_eq!(command.object, "Catalog.X");
    assert_eq!(command.root, "Catalog.X");
    assert_eq!(command.native_object, "Catalog.X.Command.C");
}

#[test]
fn metadata_name_command_is_not_mistaken_for_an_inline_command_kind() {
    let xml=b"<ConfigDumpInfo><ConfigVersions><Metadata name=\"Catalog.Command\" id=\"00000000-0000-0000-0000-000000000001\" configVersion=\"v\"/><Metadata name=\"Catalog.Command.ObjectModule\" id=\"00000000-0000-0000-0000-000000000001.0\" configVersion=\"v\"/></ConfigVersions></ConfigDumpInfo>";
    let owners = ConfigDumpInfoSnapshot::parse(xml).unwrap().owners();
    assert!(owners.unmapped_ids.is_empty());
    assert!(
        owners
            .by_id
            .values()
            .all(|owner| owner.object == "Catalog.Command")
    );
}

#[test]
fn nonempty_malformed_stored_rows_never_become_an_empty_inventory() {
    use clap::Parser;
    use ibcmd_rs::cli::{Cli, Commands};
    let root = std::env::temp_dir().join(format!("inventory-bad-rows-{}", uuid::Uuid::new_v4()));
    let _scratch = crate::common::Scratch::adopt(&root);
    let rows = root.join("rows");
    std::fs::create_dir_all(&rows).unwrap();
    std::fs::write(rows.join("root__part0.bin"), [0xff, 0xff, 0xff]).unwrap();
    let out = root.join("out");
    let cli = Cli::try_parse_from([
        std::ffi::OsString::from("ibcmd-rs"),
        "mssql-dump-config".into(),
        "--rows-dir".into(),
        rows.into_os_string(),
        "--extract-metadata-xml".into(),
        "--extract-module-text".into(),
        "--no-binary-rows".into(),
        "-o".into(),
        out.clone().into_os_string(),
    ])
    .unwrap();
    let Commands::MssqlDumpConfig(args) = cli.command else {
        panic!("dump args expected")
    };
    assert!(ibcmd_rs::mssql_dump::read_config_dump_info(&args).is_err());
    assert!(!out.exists());
}

#[test]
fn inventory_reader_refuses_inflate_debug_directories_for_a_valid_source() {
    use clap::Parser;
    use ibcmd_rs::cli::{Cli, Commands};
    use std::io::Read;
    let root = std::env::temp_dir().join(format!("inventory-no-inflate-{}", uuid::Uuid::new_v4()));
    let _scratch = crate::common::Scratch::adopt(&root);
    let db = root.join("db");
    std::fs::create_dir_all(&db).unwrap();
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(
        std::fs::File::open(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/file-infobase/tiny.1CD.gz"),
        )
        .unwrap(),
    )
    .read_to_end(&mut bytes)
    .unwrap();
    std::fs::write(db.join("1Cv8.1CD"), bytes).unwrap();
    let out = root.join("out");
    let cli = Cli::try_parse_from([
        std::ffi::OsString::from("ibcmd-rs"),
        "mssql-dump-config".into(),
        "--file-infobase".into(),
        db.into_os_string(),
        "--inflate".into(),
        "--extract-metadata-xml".into(),
        "--extract-module-text".into(),
        "--no-binary-rows".into(),
        "-o".into(),
        out.clone().into_os_string(),
    ])
    .unwrap();
    let Commands::MssqlDumpConfig(args) = cli.command else {
        panic!("dump args expected")
    };
    let error = ibcmd_rs::mssql_dump::read_config_dump_info(&args).unwrap_err();
    assert!(error.to_string().contains("inflate"));
    assert!(!out.exists());
}
