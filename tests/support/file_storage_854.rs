//! Native 8.5.4 storage selection and refusal before publication (#1649).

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

fn prepare(db: &Path) {
    let mut writer = open_for_write(db).unwrap();
    let mut blobs = writer.rows(BLOBS).unwrap();
    let mut generations = writer.rows(GENERATIONS).unwrap();
    let mut refs = writer.rows(REFS).unwrap();
    let Cell::Binary(parent) = generations[0][0].clone() else {
        panic!()
    };
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let id = "11111111-1111-4111-8111-111111111111";
    let descriptor = object(&mut blobs, "blob", b"{1}");
    let objects = object(
        &mut blobs,
        "tree",
        &[format!("100600 {id}\0").into_bytes(), descriptor].concat(),
    );
    let info = object(&mut blobs, "blob", format!("{{2,{id},}}").as_bytes());
    let service = object(&mut blobs, "blob", b"{{216,0,{80327,0}}}");
    let config = object(
        &mut blobs,
        "tree",
        &[
            b"100600 info\0".to_vec(),
            info,
            b"40000 objects\0".to_vec(),
            objects,
            b"100600 version\0".to_vec(),
            service,
        ]
        .concat(),
    );
    let root = object(
        &mut blobs,
        "tree",
        &[b"40000 config\0".to_vec(), config].concat(),
    );
    let commit = format!(
        "tree {}\nparent {}\nauthor  <> 0 +0000\ncommitter  <> 0 +0000\nencoding utf-8\n\n",
        hex(&root),
        hex(&parent)
    );
    let head = Cell::Binary(object(&mut blobs, "commit", commit.as_bytes()));
    generations.push(vec![
        Cell::Binary(root),
        Cell::Binary(parent),
        Cell::Number("1".into()),
        head.clone(),
    ]);
    refs.iter_mut()
        .find(|r| r[0] == Cell::String("main:head".into()))
        .unwrap()[1] = head;
    writer
        .mutate(&[
            Mutation::Rows {
                table: BLOBS,
                rows: &blobs,
            },
            Mutation::Rows {
                table: GENERATIONS,
                rows: &generations,
            },
            Mutation::Rows {
                table: REFS,
                rows: &refs,
            },
            Mutation::Config {
                table: "CONFIGSAVE",
                rows: &[version(MARKED)],
            },
        ])
        .unwrap();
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
fn prepared_or_stale_database_refuses_before_any_output_or_write() {
    let dir = common::temp_dir("storage-854-prepared");
    let db = empty(&dir, "ru");
    assert_eq!(
        FileDb::open(&db).unwrap().require_main_config().unwrap(),
        ConfigStorage::Objects
    );
    prepare(&db);
    // A readable, populated store should not be refused for a decoding error.
    let error = FileDb::open(&db)
        .unwrap()
        .require_main_config()
        .unwrap_err();
    assert!(error.to_string().ends_with("штатный ibcmd."), "{error}");
    let snapshot =
        ibcmd_dump::mssql_dump::file_db_rows_from_reader(&mut FileDb::open(&db).unwrap());
    assert!(snapshot.unwrap_err().to_string().contains("штатный ibcmd"));
    // All extension routes must reject stale base references before
    // attempting to decode the (empty here) classic descriptor graph.
    use ibcmd_dump::mssql_dump::extension::{
        file_active_extension_base_provider, file_active_extension_base_provider_for_write,
    };
    let xml = ibcmd_dump::mssql_dump::file_extension_base_provider(
        &mut FileDb::open(&db).unwrap(),
        ibcmd_rs::platform::parse_flag("8.5.4")
            .unwrap()
            .xml_version(),
    );
    assert!(xml.err().unwrap().to_string().contains("штатный ibcmd"));
    let read = file_active_extension_base_provider(&mut FileDb::open(&db).unwrap());
    assert!(read.err().unwrap().to_string().contains("штатный ibcmd"));
    let write = file_active_extension_base_provider_for_write(&mut open_for_write(&db).unwrap());
    assert!(write.err().unwrap().to_string().contains("штатный ibcmd"));
    let out = dir.join("out");
    let before = common::files(&db);
    refused(export(&db, &out));
    assert!(!out.exists());
    for name in [
        "generation-id",
        "check",
        "save",
        "apply",
        "reset",
        "import",
        "load",
    ] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        cmd.args(["infobase", "config", name]).arg(db_path(&db));
        match name {
            "save" => cmd.arg(&out),
            "apply" => cmd.arg("--force"),
            "import" => cmd.arg("--no-verify").arg(fixtures().join("tiny-xml")),
            "load" => cmd.arg(fixtures().join("tiny.cf")),
            _ => &mut cmd,
        };
        refused(cmd.output().unwrap());
        assert!(!out.exists());
    }
    let command = |args: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        cmd.args(["infobase", "config"])
            .args(args)
            .arg(db_path(&db));
        cmd
    };
    refused(command(&["save", "--db"]).arg(&out).output().unwrap());
    refused(command(&["export", "info"]).output().unwrap());
    refused(command(&["data-separation", "list"]).output().unwrap());
    let base = fixtures().join("tiny-xml");
    refused(
        command(&["export", "objects"])
            .arg("--out")
            .arg(dir.canonicalize().unwrap().join("out"))
            .arg("CommonModule.ФайловаяБазаПроверка")
            .output()
            .unwrap(),
    );
    assert!(!out.exists());
    refused(
        command(&["export"])
            .arg("--base")
            .arg(base.join("ConfigDumpInfo.xml"))
            .arg(&out)
            .output()
            .unwrap(),
    );
    assert!(!out.exists());
    let report = dir.canonicalize().unwrap().join("report.json");
    refused(
        command(&["export"])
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
    let input = dir.join("invalid.zip");
    fs::write(&input, b"invalid archive").unwrap();
    refused(
        command(&["import"])
            .arg("--report")
            .arg(&report)
            .arg(&input)
            .output()
            .unwrap(),
    );
    let failure: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(failure["operation"], "infobase config import");
    assert_eq!(failure["ok"], false);
    assert!(failure["error"].as_str().unwrap().contains("штатный ibcmd"));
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

    let donor = infobase(&dir, "tiny");
    let mut rows = FileDb::open(&donor).unwrap().config_rows("CONFIG").unwrap();
    let slot = rows.iter().position(|r| r.file_name == "version").unwrap();
    let original = std::mem::replace(&mut rows[slot], version("{{217,0,{80504,0}}}"));
    open_for_write(&db)
        .unwrap()
        .replace("CONFIG", &rows)
        .unwrap();
    refused(export(&db, &out));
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
    prepare(&db);
    let prepared = fs::read(&path).unwrap();
    change_locale();
    let error = FileDb::open(&db)
        .unwrap()
        .require_main_config()
        .unwrap_err();
    assert!(error.to_string().ends_with("штатный ibcmd."), "{error}");
    let out = dir.join("out");
    refused(export(&db, &out));
    assert!(!out.exists());

    fs::write(&path, prepared).unwrap();
    let donor = infobase(&dir, "tiny");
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
    refused(export(&db, &out));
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
fn object_mode_and_mark_refuse_before_creation_staging_or_apply() {
    use ibcmd_restructure::configuration_service::{inflate_complete_row, parse_version_plain};
    use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};

    let dir = common::temp_dir("storage-854-write");
    let db = empty(&dir, "en");
    let xml = dir.join("xml");
    for (name, bytes) in common::files(&classic_xml()) {
        let path = xml.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    let root = xml.join("Configuration.xml");
    let original = fs::read_to_string(&root).unwrap();
    let changed = original.replace(
        "<CompatibilityMode>Version8_3_27<",
        "<CompatibilityMode>Version8_5_4<",
    );
    assert_ne!(original, changed);
    fs::write(root, changed).unwrap();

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
        assert!(
            String::from_utf8_lossy(&result.stderr).contains("в файловой базе"),
            "{result:?}"
        );
        refused(result);
    };
    for (operation, input) in [("import", &xml), ("load", &cf)] {
        let before = common::files(&db);
        run(&db, &["config", operation, input.to_str().unwrap()]);
        if operation == "import" {
            run(
                &db,
                &["config", operation, "--no-verify", input.to_str().unwrap()],
            );
        }
        assert!(before == common::files(&db));
        let new_db = dir.join(operation);
        let option = format!("--{operation}={}", input.display());
        run(&new_db, &["create", &option]);
        assert!(!new_db.exists());
        run(&new_db, &["create", &option, "--apply", "--force"]);
        assert!(!new_db.exists());
    }
    // An older writer could leave an unsupported stage behind. Keep the
    // rest of the stage intact so the guard runs before ordinary planning.
    let donor = infobase(&dir, "tiny");
    let mut rows = FileDb::open(&donor).unwrap().config_rows("CONFIG").unwrap();
    let slot = rows.iter().position(|r| r.file_name == "version").unwrap();
    // The tables can also remain in a classic database after its first apply.
    open_for_write(&db)
        .unwrap()
        .replace("CONFIG", &rows)
        .unwrap();
    let before = common::files(&db);
    run(&db, &["config", "import", xml.to_str().unwrap()]);
    run(&db, &["config", "load", cf.to_str().unwrap()]);
    assert!(before == common::files(&db));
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
fn format_only_build_refuses_invisible_stage_before_creation_or_write() {
    let dir = common::temp_dir("storage-854-format-only");
    let db = empty(&dir, "ru");
    let before = common::files(&db);
    for (op, input) in [
        ("import", classic_xml()),
        ("load", fixtures().join("tiny.cf")),
    ] {
        let new = dir.join(op);
        for create in [false, true] {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
            cmd.arg("infobase");
            if create {
                cmd.arg("create")
                    .arg(db_path(&new))
                    .arg(format!("--{op}={}", input.display()));
            } else {
                cmd.args(["config", op]).arg(db_path(&db)).arg(&input);
            }
            let result = cmd
                .args(["--platform=8.5.4.2145", "--no-prompt"])
                .output()
                .unwrap();
            assert!(!result.status.success());
            let message = String::from_utf8_lossy(&result.stderr);
            for expected in ["8.5.4.2145", "не увидит", "штатный ibcmd", "Version8_3_27"]
            {
                assert!(message.contains(expected), "{result:?}");
            }
            assert!(!new.exists());
            assert!(before == common::files(&db));
        }
    }
}

#[test]
fn classic_mode_import_warns_once_and_apply_makes_the_tree_exportable() {
    let dir = common::temp_dir("storage-854-roundtrip");
    fs::create_dir(&*dir).unwrap();
    let db = dir.join("ib");
    let source = classic_xml();
    let out = dir.join("xml");
    let report = dir.canonicalize().unwrap().join("report.json");
    let run = |args: &[&str], path: Option<&Path>, warnings: usize| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        cmd.arg("infobase")
            .args(args)
            .arg(db_path(&db))
            .args(["--platform=8.5.4.2072", "--no-prompt"]);
        if let Some(path) = path {
            cmd.arg(path);
        }
        if warnings > 0 {
            cmd.arg("--report").arg(&report);
        }
        let result = cmd.output().unwrap();
        ok(&result);
        if warnings > 0 {
            let json: serde_json::Value =
                serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
            let warning = json["warning"].as_str().unwrap();
            assert!(warning.contains("ibcmd-rs infobase config apply --platform=8.5.4"));
            assert!(String::from_utf8_lossy(&result.stderr).contains(warning));
        }
        assert_eq!(
            String::from_utf8_lossy(&result.stderr)
                .matches("ibcmd-rs infobase config apply")
                .count(),
            warnings
        );
    };
    run(&["create", "--locale=ru_RU"], None, 0);
    run(&["config", "import"], Some(&source), 1);
    run(&["config", "apply", "--force"], None, 0);
    run(&["config", "export"], Some(&out), 0);
    // Import renews generation IDs. Check the complete inventory and module
    // payload independently of the XML writer's form serialization.
    let expected = common::files(&source);
    let actual = common::files(&out);
    assert_eq!(
        actual.keys().collect::<Vec<_>>(),
        expected.keys().collect::<Vec<_>>()
    );
    let module = "CommonModules/CovLegacyModule/Ext/Module.bsl";
    assert_eq!(actual[module], expected[module]);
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
