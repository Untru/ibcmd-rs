//! Native 8.5.4 storage selection and refusal before publication (#1649).

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use flate2::Compression;
use flate2::write::{DeflateEncoder, ZlibEncoder};
use ibcmd_filedb::{
    Cell, ConfigRow, ConfigStorage, FileDb, Mutation, Row, Timestamp, open_for_write,
};
use sha1::{Digest, Sha1};

use super::{db_path, export, fixtures, infobase, ok};
use crate::common;

const REFS: &str = "METADATAGENERATIONREFS";
const GENERATIONS: &str = "METADATAGENERATIONS";
const BLOBS: &str = "METADATABLOBSTORAGE";
const MARKED: &str = "{{217,0,{80327,1,{3b294bed-fed0-4338-ba85-4a9e4d03f4ed}}}}";

fn empty(dir: &Path, language: &str) -> PathBuf {
    let db = dir.join(language);
    fs::create_dir_all(&db).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "src/resources/file-infobase/{language}-854-empty.1CD.gz"
    ));
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(path).unwrap())
        .read_to_end(&mut bytes)
        .unwrap();
    fs::write(db.join("1Cv8.1CD"), bytes).unwrap();
    db
}

fn version(text: &str) -> ConfigRow {
    let mut writer = DeflateEncoder::new(Vec::new(), Compression::default());
    writer.write_all(text.as_bytes()).unwrap();
    let binary = writer.finish().unwrap();
    let now = Timestamp::new(2026, 12, 31, 12, 0, 0).unwrap();
    ConfigRow {
        file_name: "version".into(),
        part_no: 0,
        creation: now,
        modified: now,
        attributes: 0,
        data_size: binary.len() as u64,
        binary,
    }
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
    let report = dir.join("report.json");
    refused(
        command(&["export"])
            .arg("--report")
            .arg(&report)
            .arg(&out)
            .output()
            .unwrap(),
    );
    assert!(!report.exists());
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
    // Enough for the descriptors and the head chain, never the whole table.
    let limits = ibcmd_filedb::ReadLimits {
        max_records: 128,
        max_binary_bytes: 1024,
        max_object_bytes: 4 * 1024 * 1024,
    };
    let file = fs::File::open(db.join("1Cv8.1CD")).unwrap();
    let mut reader = FileDb::from_file_with_limits(file, limits, || Ok(())).unwrap();
    assert_eq!(
        reader.require_main_config().unwrap(),
        ConfigStorage::Objects
    );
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

#[test]
fn own_import_warns_once_and_apply_makes_the_tree_exportable() {
    let dir = common::temp_dir("storage-854-roundtrip");
    let db = dir.join("ib");
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/1c-fixtures/coverage-records/platform-854/xml");
    let out = dir.join("xml");
    let run = |args: &[&str], path: Option<&Path>, warnings: usize| {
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
}
