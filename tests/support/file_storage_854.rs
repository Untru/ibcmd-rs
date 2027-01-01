//! Native 8.5.4 storage selection, reading and write guard (#1649).

#[path = "file_storage_854_read.rs"]
mod read;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use flate2::Compression;
use flate2::write::ZlibEncoder;
use ibcmd_filedb::{Cell, ConfigRow, ConfigStorage, FileDb, Mutation, Row, open_for_write};
use sha1::{Digest, Sha1};

use super::{db_path, export, fixtures, infobase, ok};
use crate::common::{self, storage_version as version};

const REFS: &str = "METADATAGENERATIONREFS";
const GENERATIONS: &str = "METADATAGENERATIONS";
const BLOBS: &str = "METADATABLOBSTORAGE";
const MARKED: &str = "{{217,0,{80327,1,{3b294bed-fed0-4338-ba85-4a9e4d03f4ed}}}}";

fn empty(dir: &Path, language: &str) -> PathBuf {
    let db = dir.join(language);
    common::empty_854(&db, language);
    db
}

#[test]
fn storage_depends_only_on_tables_and_config_version() {
    let dir = common::temp_dir("storage-854-rule");
    let db = empty(&dir, "en");
    let storage = || FileDb::open(&db).unwrap().configuration_storage();
    assert_eq!(storage().unwrap(), ConfigStorage::Objects);
    assert_eq!(
        FileDb::open(&db).unwrap().require_main_config().unwrap(),
        ConfigStorage::Objects
    );
    for (text, expected) in [
        ("{{216,0,{80327,0}}}", ConfigStorage::Classic),
        ("{{217,0,{80501,0}}}", ConfigStorage::Classic),
        ("{{216,0,{80502,0}}}", ConfigStorage::Classic),
        ("{{216,0,{80503,0}}}", ConfigStorage::Objects),
        ("{{216,0,{80504,0}}}", ConfigStorage::Objects),
        (MARKED, ConfigStorage::Objects),
        ("{{217,0,{80505,0}}}", ConfigStorage::FutureObjects(80505)),
    ] {
        open_for_write(&db)
            .unwrap()
            .replace("CONFIG", &[version(text)])
            .unwrap();
        assert_eq!(storage().unwrap(), expected, "{text}");
    }
    let error = FileDb::open(&db)
        .unwrap()
        .require_main_config()
        .unwrap_err();
    assert!(error.to_string().contains("80505"));
    open_for_write(&db)
        .unwrap()
        .replace("CONFIG", &[version("{{217,0,{80327,1}}}")])
        .unwrap();
    assert!(storage().is_err());
    let old = infobase(&dir, "empty");
    assert_eq!(
        FileDb::open(&old).unwrap().configuration_storage().unwrap(),
        ConfigStorage::Classic
    );
}

fn object(rows: &mut Vec<Row>, kind: &str, body: &[u8]) -> Vec<u8> {
    let mut raw = format!("{kind} {}\0", body.len()).into_bytes();
    raw.extend(body);
    let oid = Sha1::digest(&raw).to_vec();
    if rows
        .iter()
        .any(|row| matches!(&row[0], Cell::Binary(id) if *id == oid))
    {
        return oid;
    }
    let mut writer = ZlibEncoder::new(Vec::new(), Compression::default());
    writer.write_all(&raw).unwrap();
    let data = writer.finish().unwrap();
    let code = match kind {
        "commit" => "1",
        "tree" => "2",
        "blob" => "3",
        _ => unreachable!(),
    };
    rows.push(vec![
        Cell::Binary(oid.clone()),
        Cell::Number(code.into()),
        Cell::Number(body.len().to_string()),
        Cell::Number(data.len().to_string()),
        Cell::Binary(data),
    ]);
    oid
}

fn refused(result: Output) {
    assert!(!result.status.success(), "{result:?}");
    let message = String::from_utf8_lossy(&result.stderr);
    assert!(
        message.contains("8.5.4") && message.contains("штатный ibcmd"),
        "{result:?}"
    );
}

#[test]
fn populated_object_storage_refuses_partial_and_unmeasured_writes() {
    let dir = common::temp_dir("storage-854-prepared");
    let db = empty(&dir, "ru");
    assert_eq!(
        FileDb::open(&db).unwrap().require_main_config().unwrap(),
        ConfigStorage::Objects
    );
    let donor = infobase(&dir, "tiny");
    read::prepare_tiny(&db, &donor);
    // A readable, populated store should not be refused for a decoding error.
    let error = FileDb::open(&db)
        .unwrap()
        .require_main_config()
        .unwrap_err();
    assert!(error.to_string().ends_with("штатный ibcmd."), "{error}");
    let snapshot =
        ibcmd_dump::mssql_dump::file_db_rows_from_reader(&mut FileDb::open(&db).unwrap());
    assert!(snapshot.unwrap().contains_key("root"));
    // Readers see the empty db:head, not the staged main:head.
    // The write provider still requires classic storage.
    use ibcmd_dump::mssql_dump::extension::{
        file_active_extension_base_provider, file_active_extension_base_provider_for_write,
    };
    let xml = ibcmd_dump::mssql_dump::file_extension_base_provider(
        &mut FileDb::open(&db).unwrap(),
        ibcmd_rs::platform::parse_flag("8.5.4")
            .unwrap()
            .xml_version(),
    );
    assert!(xml.unwrap()().unwrap().object_refs.is_empty());
    let read = file_active_extension_base_provider(&mut FileDb::open(&db).unwrap());
    assert!(read.unwrap()().unwrap().object_refs.is_empty());
    let write = file_active_extension_base_provider_for_write(&mut open_for_write(&db).unwrap());
    assert!(write.err().unwrap().to_string().contains("штатный ibcmd"));
    let out = dir.join("out");
    let before = common::files(&db);
    let command = |args: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        cmd.args(["infobase", "config"])
            .args(args)
            .arg(db_path(&db));
        cmd
    };
    refused(
        command(&["apply", "--force", "--platform=8.5.1"])
            .output()
            .unwrap(),
    );
    let base = fixtures().join("tiny-xml");
    let report = dir.canonicalize().unwrap().join("report.json");
    let input = dir.join("invalid.zip");
    fs::write(&input, b"invalid archive").unwrap();
    let invalid = command(&["import"])
        .arg("--report")
        .arg(&report)
        .arg(&input)
        .output()
        .unwrap();
    assert!(!invalid.status.success());
    let failure: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(failure["operation"], "infobase config import");
    assert_eq!(failure["ok"], false);
    assert!(!failure["error"].as_str().unwrap().is_empty());
    assert_eq!(fs::read(input).unwrap(), b"invalid archive");
    for (file, partial) in [
        ("CommonModules/Absent/Ext/Module.bsl", true),
        ("CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl", false),
    ] {
        let mut cmd = command(&["import", "files"]);
        cmd.arg("--base-dir").arg(&base);
        if partial {
            cmd.arg("--partial");
        }
        refused(cmd.arg(file).output().unwrap());
    }
    assert!(!out.exists());
    assert!(before == common::files(&db));

    let mut rows = FileDb::open(&donor).unwrap().config_rows("CONFIG").unwrap();
    let slot = rows.iter().position(|r| r.file_name == "version").unwrap();
    let original = std::mem::replace(&mut rows[slot], version("{{217,0,{80504,0}}}"));
    open_for_write(&db)
        .unwrap()
        .replace("CONFIG", &rows)
        .unwrap();
    let inconsistent = common::files(&db);
    refused(command(&["reset"]).output().unwrap());
    refused(command(&["import"]).arg(&base).output().unwrap());
    assert!(inconsistent == common::files(&db));
    assert!(!out.exists());
    // Switching back to the old mode ignores the same populated object store.
    rows[slot] = original;
    open_for_write(&db)
        .unwrap()
        .replace("CONFIG", &rows)
        .unwrap();
    ok(&export(&db, &out));
    assert!(out.join("Configuration.xml").is_file());
}

#[test]
fn unknown_locale_reads_classic_config_and_follows_object_refs() {
    let dir = common::temp_dir("storage-854-locale");
    let db = empty(&dir, "ru");
    let path = db.join("1Cv8.1CD");
    let change_locale = || {
        let mut bytes = fs::read(&path).unwrap();
        // Root object, first data page, metadata block 1 after the chain header.
        let page_size = FileDb::open(&db).unwrap().page_size();
        let at = 2 * page_size + 24;
        let page = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        let start = page * page_size + 256 + 6;
        assert_eq!(&bytes[start..start + 5], b"ru_RU");
        bytes[start..start + 5].copy_from_slice(b"de_DE");
        fs::write(&path, bytes).unwrap();
        assert_eq!(FileDb::open(&db).unwrap().locale(), "de_DE");
    };
    let pristine = fs::read(&path).unwrap();
    change_locale();
    assert_eq!(
        FileDb::open(&db).unwrap().require_main_config().unwrap(),
        ConfigStorage::Objects
    );
    fs::write(&path, pristine).unwrap();
    let donor = infobase(&dir, "tiny");
    read::prepare_tiny(&db, &donor);
    let prepared = fs::read(&path).unwrap();
    change_locale();
    let error = FileDb::open(&db)
        .unwrap()
        .require_main_config()
        .unwrap_err();
    assert!(error.to_string().ends_with("штатный ibcmd."), "{error}");
    let out = dir.join("out");
    let object_out = dir.join("objects");
    ok(&export(&db, &object_out));

    fs::write(&path, prepared).unwrap();
    let rows = FileDb::open(&donor).unwrap().config_rows("CONFIG").unwrap();
    open_for_write(&db)
        .unwrap()
        .mutate(&[
            Mutation::Config {
                table: "CONFIG",
                rows: &rows,
            },
            Mutation::Config {
                table: "CONFIGSAVE",
                rows: &[],
            },
        ])
        .unwrap();
    change_locale();
    assert_eq!(
        FileDb::open(&db).unwrap().require_main_config().unwrap(),
        ConfigStorage::Classic
    );
    ok(&export(&db, &out));
    assert!(out.join("Configuration.xml").is_file());
    super::assert_same_tree(&object_out, &out, &[]);
    ok(&super::save(&db, &dir.join("saved.cf"), true));
    ok(&Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["infobase", "config", "check"])
        .arg(db_path(&db))
        .output()
        .unwrap());
}

#[test]
fn incomplete_tables_and_orphan_version_part_are_not_an_empty_store() {
    let dir = common::temp_dir("storage-854-incomplete");
    let db = empty(&dir, "en");
    let mut orphan = version("{{216,0,{80327,0}}}");
    orphan.part_no = 1;
    open_for_write(&db)
        .unwrap()
        .replace("CONFIG", &[orphan])
        .unwrap();
    let error = FileDb::open(&db)
        .unwrap()
        .configuration_storage()
        .unwrap_err();
    assert!(error.to_string().contains("CONFIG.version"), "{error}");
    open_for_write(&db)
        .unwrap()
        .mutate(&[Mutation::Drop { table: REFS }])
        .unwrap();
    let error = FileDb::open(&db)
        .unwrap()
        .configuration_storage()
        .unwrap_err();
    assert!(error.to_string().contains("Неполный набор"), "{error}");
}

#[test]
fn multilevel_config_index_miss_must_be_confirmed_from_headers() {
    let dir = common::temp_dir("storage-854-config-index");
    let db = empty(&dir, "en");
    let service = version("{{216,0,{80327,0}}}");
    let mut rows = (0..2048)
        .map(|n| ConfigRow {
            file_name: format!("{n:04}-0000-0000-0000-000000000000"),
            ..service.clone()
        })
        .collect::<Vec<_>>();
    rows.push(service);
    open_for_write(&db)
        .unwrap()
        .replace("CONFIG", &rows)
        .unwrap();
    let mut reader = FileDb::open(&db).unwrap();
    assert_eq!(
        reader.configuration_storage().unwrap(),
        ConfigStorage::Classic
    );
    let key = ibcmd_filedb::index::config_key(reader.collation().unwrap(), "version", 0).unwrap();
    let size = reader.page_size();
    drop(reader);
    // An intact index must succeed without scanning all 2049 headers.
    #[cfg(unix)]
    assert_eq!(bounded_storage(&db, 128), ConfigStorage::Classic);
    // The last key is uncompressed in every branch on the rightmost path.
    let path = db.join("1Cv8.1CD");
    let mut bytes = fs::read(&path).unwrap();
    let mut levels = 0;
    let mut changed_root = false;
    for page in bytes.chunks_exact_mut(size) {
        let flags = u16::from_le_bytes([page[0], page[1]]);
        let count = u16::from_le_bytes([page[2], page[3]]) as usize;
        if flags <= 1 && count > 0 {
            let at = 12 + (count - 1) * (key.len() + 8);
            if page.get(at..at + key.len()) == Some(key.as_slice()) {
                levels += 1;
                if flags == 1 {
                    page[at] = 0;
                    changed_root = true;
                }
            }
        }
    }
    assert!(levels >= 2 && changed_root);
    fs::write(path, bytes).unwrap();
    // Allow all headers but still only a small binary payload.
    #[cfg(unix)]
    assert_eq!(bounded_storage(&db, 2200), ConfigStorage::Classic);
    assert_eq!(
        FileDb::open(&db).unwrap().configuration_storage().unwrap(),
        ConfigStorage::Classic
    );
}

#[cfg(unix)]
#[test]
fn guard_reads_only_head_records_across_index_branches() {
    let dir = common::temp_dir("storage-854-index");
    let db = empty(&dir, "en");
    let mut writer = open_for_write(&db).unwrap();
    let mut blobs = writer.rows(BLOBS).unwrap();
    for n in 0..512u32 {
        object(&mut blobs, "blob", &n.to_le_bytes());
    }
    writer
        .mutate(&[Mutation::Rows {
            table: BLOBS,
            rows: &blobs,
        }])
        .unwrap();
    assert_eq!(bounded_storage(&db, 128), ConfigStorage::Objects);
}

#[cfg(unix)]
fn bounded_storage(db: &Path, max_records: usize) -> ConfigStorage {
    let limits = ibcmd_filedb::ReadLimits {
        max_records,
        max_binary_bytes: 1024,
        max_object_bytes: 4 * 1024 * 1024,
    };
    let file = fs::File::open(db.join("1Cv8.1CD")).unwrap();
    let mut reader = FileDb::from_file_with_limits(file, limits, || Ok(())).unwrap();
    reader.require_main_config().unwrap()
}

#[test]
fn unreadable_head_is_not_an_empty_base() {
    let dir = common::temp_dir("storage-854-broken");
    let db = empty(&dir, "en");
    let mut writer = open_for_write(&db).unwrap();
    let mut blobs = writer.rows(BLOBS).unwrap();
    let commit = blobs
        .iter_mut()
        .find(|r| r[1] == Cell::Number("1".into()))
        .unwrap();
    commit[4] = Cell::Null;
    writer
        .mutate(&[Mutation::Rows {
            table: BLOBS,
            rows: &blobs,
        }])
        .unwrap();
    let out = dir.join("xml");
    let report = dir.canonicalize().unwrap().join("report.json");
    refused(
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["infobase", "config", "export"])
            .arg(db_path(&db))
            .arg("--report")
            .arg(&report)
            .arg(&out)
            .output()
            .unwrap(),
    );
    let failure: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(failure["operation"], "infobase config export");
    assert_eq!(failure["ok"], false);
    assert!(failure["error"].as_str().unwrap().contains("штатный ibcmd"));
    assert!(!out.exists());
}

#[test]
fn unknown_block_storage_does_not_get_the_empty_base_exception() {
    let dir = common::temp_dir("storage-854-blocks");
    let db = empty(&dir, "ru");
    open_for_write(&db)
        .unwrap()
        .mutate(&[Mutation::Rows {
            table: "METADATABLOCKSTORAGE",
            rows: &[vec![
                Cell::Binary(vec![1; 20]),
                Cell::Number("0".into()),
                Cell::Number("1".into()),
                Cell::Binary(vec![1]),
            ]],
        }])
        .unwrap();
    let out = dir.join("xml");
    refused(export(&db, &out));
    assert!(!out.exists());
}

fn classic_xml() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/1c-fixtures/coverage-records/platform-854/xml")
}

#[test]
fn creation_and_invalid_markers_refuse_but_classic_staging_can_cross_the_threshold() {
    use ibcmd_restructure::configuration_service::{inflate_complete_row, parse_version_plain};
    use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};

    let dir = common::temp_dir("storage-854-write");
    let db = empty(&dir, "en");
    let (_source, xml) = super::export_empty("8.5.4", "en");
    let root = xml.join("Configuration.xml");
    let original = fs::read_to_string(&root).unwrap();

    // Keep the CF descriptor's compatibility and change only the feature list.
    let cf = dir.join("marked.cf");
    let (counter, mut entries) = super::packed_cf_rows(&fixtures().join("tiny.cf"));
    let plain = inflate_complete_row(&entries["version"]).unwrap();
    let mode = parse_version_plain(&plain).unwrap().compatibility;
    let marked = version(&MARKED.replace("80327", &mode.to_string()));
    entries.insert("version".into(), marked.binary.clone());
    let archive = Format15Document::new(
        counter,
        entries
            .iter()
            .map(|(name, bytes)| Format15Element::named(name, Some(bytes.clone())))
            .collect(),
    );
    fs::write(&cf, write_format15_to_vec(&archive).unwrap()).unwrap();

    let run = |target: &Path, args: &[&str]| {
        let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .arg("infobase")
            .args(args)
            .arg(db_path(target))
            .args(["--platform=8.5.4.2072", "--no-prompt"])
            .output()
            .unwrap();
        refused(result);
    };
    for (operation, input) in [("import", &xml), ("load", &cf)] {
        let before = common::files(&db);
        if operation == "load" {
            run(&db, &["config", operation, input.to_str().unwrap()]);
        }
        assert!(before == common::files(&db));
        let new_db = dir.join(operation);
        let option = format!("--{operation}={}", input.display());
        run(&new_db, &["create", &option]);
        assert!(!new_db.exists());
        run(&new_db, &["create", &option, "--apply", "--force"]);
        assert!(!new_db.exists());
    }
    let donor = infobase(&dir, "tiny");
    let mut rows = FileDb::open(&donor).unwrap().config_rows("CONFIG").unwrap();
    let slot = rows.iter().position(|r| r.file_name == "version").unwrap();
    // The tables can also remain in a classic database after its first apply.
    open_for_write(&db)
        .unwrap()
        .replace("CONFIG", &rows)
        .unwrap();
    let before = common::files(&db);
    run(&db, &["config", "load", cf.to_str().unwrap()]);
    assert!(before == common::files(&db));
    let import = || {
        let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args([
                "infobase",
                "config",
                "import",
                "--platform=8.5.4",
                "--base-free",
            ])
            .arg(db_path(&db))
            .arg(&xml)
            .output()
            .unwrap();
        ok(&result);
        let staged = FileDb::open(&db)
            .unwrap()
            .config_rows("CONFIGSAVE")
            .unwrap();
        let service = staged.iter().find(|r| r.file_name == "version").unwrap();
        (result, inflate_complete_row(&service.binary).unwrap())
    };
    let (imported, plain) = import();
    assert!(String::from_utf8_lossy(&imported.stderr).contains("штатный ibcmd"));
    assert_eq!(plain, b"\xef\xbb\xbf{\r\n{217,0,\r\n{80504,1,\r\n{3b294bed-fed0-4338-ba85-4a9e4d03f4ed}\r\n}\r\n}\r\n}");
    let before = common::files(&db);
    run(&db, &["config", "apply", "--force"]);
    assert!(before == common::files(&db));
    fs::write(
        root,
        original.replace(
            "<CompatibilityMode>Version8_5_4<",
            "<CompatibilityMode>Version8_3_24<",
        ),
    )
    .unwrap();
    let (_, plain) = import();
    assert_eq!(plain, b"\xef\xbb\xbf{\r\n{216,0,\r\n{80324,0}\r\n}\r\n}");

    // An older writer could leave an unsupported stage behind. Keep the
    // rest of the stage intact so the guard runs before ordinary planning.
    open_for_write(&db).unwrap().replace("CONFIG", &[]).unwrap();
    for row in [
        version("{{217,0,{80504,0}}}"),
        version("{{217,0,{80505,0}}}"),
        marked,
    ] {
        rows[slot] = row;
        open_for_write(&db)
            .unwrap()
            .replace("CONFIGSAVE", &rows)
            .unwrap();
        let before = common::files(&db);
        run(&db, &["config", "apply", "--force"]);
        assert!(before == common::files(&db));
    }
}

#[test]
fn format_only_build_refuses_invisible_creation_and_unmeasured_cf_load() {
    let dir = common::Scratch::new("storage-854-format-only");
    for (op, input) in [
        ("import", classic_xml()),
        ("load", fixtures().join("tiny.cf")),
    ] {
        let new = dir.join(op);
        let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["infobase", "create", "--platform=8.5.4.2145", "--no-prompt"])
            .arg(db_path(&new))
            .arg(format!("--{op}={}", input.display()))
            .output()
            .unwrap();
        assert!(!result.status.success());
        let message = String::from_utf8_lossy(&result.stderr);
        for expected in ["8.5.4.2145", "не увидит", "штатный ibcmd", "Version8_3_27"]
        {
            assert!(message.contains(expected), "{result:?}");
        }
        assert!(!new.exists());
    }

    let db = empty(&dir, "ru");
    let before = common::files(&db);
    refused(
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["infobase", "config", "load", "--platform=8.5.4.2145"])
            .arg(db_path(&db))
            .arg(fixtures().join("tiny.cf"))
            .output()
            .unwrap(),
    );
    assert!(before == common::files(&db));
}

#[test]
fn combined_creation_reports_the_first_apply_warning_once() {
    let dir = common::Scratch::new("storage-854-create-warning");
    let report = dir.canonicalize().unwrap().join("report.json");
    let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["infobase", "create", "--platform=8.5.4.2072", "--no-prompt"])
        .arg(db_path(&dir.join("ib")))
        .arg(format!("--import={}", classic_xml().display()))
        .arg("--report")
        .arg(&report)
        .output()
        .unwrap();
    ok(&result);
    let json: serde_json::Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
    let warning = json["import"]["warning"].as_str().unwrap();
    assert!(warning.contains("ibcmd-rs infobase config apply --platform=8.5.4"));
    assert_eq!(
        String::from_utf8_lossy(&result.stderr)
            .matches(warning)
            .count(),
        1
    );
}

#[test]
fn import_and_edit_use_main_head_and_preserve_the_database_generation() {
    use ibcmd_filedb::ConfigHead;
    use ibcmd_restructure::configuration_service::{inflate_complete_row, parse_version_plain};

    let dir = common::temp_dir("storage-854-import");
    let db = empty(&dir, "ru");
    let tree = dir.join("source");
    for (name, bytes) in common::files(&fixtures().join("tiny-xml")) {
        let path = tree.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    let module = tree.join("CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl");
    let mut previous = None;
    for (step, mode) in [("new", "base-free"), ("prepared", "patch")] {
        if step == "prepared" {
            let text = fs::read_to_string(&module).unwrap();
            assert!(text.contains("Возврат 42;"));
            fs::write(&module, text.replace("Возврат 42;", "Возврат 43;")).unwrap();
        }
        let report = dir.canonicalize().unwrap().join(format!("{step}.json"));
        let prior = fs::read(db.join("1Cv8.1CD")).unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["infobase", "config", "import", "--platform=8.5.1"])
            .arg(db_path(&db))
            .arg("--report")
            .arg(&report)
            .arg(&tree)
            .output()
            .unwrap();
        ok(&result);
        let value: serde_json::Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
        assert_eq!(value["backend"], "file-infobase-object-stage");
        assert_eq!(value["stage_mode"], mode);
        assert_eq!(value["staged_rows_before"], usize::from(previous.is_some()));
        assert_eq!(value["staged_rows_after"], 1);
        assert!(fs::read(value["backup"].as_str().unwrap()).unwrap() == prior);
        let mut reader = FileDb::open(&db).unwrap();
        let main = reader
            .object_configuration(ConfigHead::Main)
            .unwrap()
            .unwrap();
        let active = reader
            .object_configuration(ConfigHead::Database)
            .unwrap()
            .unwrap();
        assert!(main.pending && active.rows.is_empty());
        assert!(main.blob_versions.is_some());
        assert_ne!(previous.as_ref(), Some(&main.generation));
        previous = Some(main.generation);
        let version =
            parse_version_plain(&inflate_complete_row(&main.rows["version"]).unwrap()).unwrap();
        assert_eq!((version.format.code(), version.compatibility), (216, 80501));
        assert!(reader.config_rows("CONFIG").unwrap().is_empty());
        drop(reader);
        let out = dir.join(step);
        ok(&export(&db, &out));
        super::assert_same_tree(&tree, &out, &["ConfigDumpInfo.xml"]);
    }
}

#[test]
fn classic_mode_import_is_visible_before_and_after_first_apply() {
    let dir = common::temp_dir("storage-854-roundtrip");
    let db = dir.join("ib");
    let source = classic_xml();
    let out = dir.join("xml");
    let run = |args: &[&str], path: Option<&Path>| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        cmd.arg("infobase")
            .args(args)
            .arg(db_path(&db))
            .args(["--platform=8.5.4.2072", "--no-prompt"]);
        if let Some(path) = path {
            cmd.arg(path);
        }
        let result = cmd.output().unwrap();
        ok(&result);
        assert!(
            !String::from_utf8_lossy(&result.stderr).contains("ibcmd-rs infobase config apply")
        );
    };
    run(&["create", "--locale=ru_RU"], None);
    run(&["config", "import"], Some(&source));
    let file_versions = {
        let mut reader = FileDb::open(&db).unwrap();
        let staged = reader.config_headers("CONFIGSAVE").unwrap();
        assert_eq!(staged.len(), 1);
        assert_eq!(staged[0].file_name, "version");
        let main = reader
            .object_configuration(ibcmd_filedb::ConfigHead::Main)
            .unwrap()
            .unwrap();
        assert!(main.pending);
        assert!(!main.rows.is_empty());
        assert_eq!(
            reader.object_pending().unwrap(),
            Some((true, main.rows.len()))
        );
        ibcmd_config_apply::mssql_config_apply::versions::parse_versions(&main.rows["versions"])
            .unwrap()
            .entries
    };
    let prepared = dir.join("before-apply");
    run(&["config", "export"], Some(&prepared));
    let retained = FileDb::open(&db)
        .unwrap()
        .rows(REFS)
        .unwrap()
        .into_iter()
        .filter(|row| row[0] == Cell::String("main:head".into()))
        .collect::<Vec<_>>();
    let before = fs::read(db.join("1Cv8.1CD")).unwrap();
    let initial_files = common::files(&db);
    refused(
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["infobase", "config", "apply", "--force", "--platform=8.5.1"])
            .arg(db_path(&db))
            .output()
            .unwrap(),
    );
    assert!(initial_files == common::files(&db));
    run(&["config", "apply", "--force"], None);
    assert!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap() == before);
    {
        let mut reader = FileDb::open(&db).unwrap();
        assert_eq!(
            reader.configuration_storage().unwrap(),
            ConfigStorage::Classic
        );
        assert_eq!(reader.rows(REFS).unwrap(), retained);
        assert!(reader.config_rows("CONFIGSAVE").unwrap().is_empty());
        let rows = reader.config_rows("CONFIG").unwrap();
        let versions = rows.iter().find(|row| row.file_name == "versions").unwrap();
        let map =
            ibcmd_config_apply::mssql_config_apply::versions::parse_versions(&versions.binary)
                .unwrap();
        assert_eq!(map.generation.get_version_num(), 4);
        let entries = map
            .entries
            .into_iter()
            .collect::<std::collections::BTreeMap<_, _>>();
        assert_eq!(entries.len(), rows.len());
        assert!(entries["root"].is_nil() && entries["version"].is_nil());
        assert_eq!(entries["versions"].get_version_num(), 4);
        for (file, id) in file_versions {
            assert_eq!(entries[&file], id, "{file}");
        }
        let schema = fs::read(source.parent().unwrap().join("DBSchema.txt")).unwrap();
        assert_eq!(
            reader.rows("DBSCHEMA").unwrap(),
            vec![vec![Cell::Binary(schema)]]
        );
        assert!(reader.rows("_Reference60").unwrap().is_empty());
    }
    run(&["config", "export"], Some(&out));
    super::assert_same_tree(&source, &prepared, &["ConfigDumpInfo.xml"]);
    super::assert_same_tree(&source, &out, &["ConfigDumpInfo.xml"]);
    // A classic applied configuration may still have the object tables.
    let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args([
            "infobase",
            "config",
            "import",
            "--base-free",
            "--platform=8.5.4.2145",
        ])
        .arg(db_path(&db))
        .arg(&source)
        .output()
        .unwrap();
    ok(&result);
    assert!(!String::from_utf8_lossy(&result.stderr).contains("ibcmd-rs infobase config apply"));
}
