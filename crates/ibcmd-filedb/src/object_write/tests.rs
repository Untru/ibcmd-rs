use std::fmt::Write;
use std::io::{Read, Write as _};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use flate2::read::{GzDecoder, ZlibDecoder};
use ibcmd_restructure::configuration_service::inflate_complete_row;
use ibcmd_restructure::names::deflate;
use sha1::{Digest, Sha1};

use super::*;
use crate::test_scratch::TestScratch;
use crate::{ConfigRow, FileDb, Timestamp, backup_file, data_file, open_for_write};

const NAME: &str = "11111111-2222-3333-4444-555555555555";
const CLASSIC: &[u8] = b"{{216,0,{80327,0}}}";
const MARKER: &[u8] = b"\xef\xbb\xbf{\r\n{217,0,\r\n{80327,1,\r\n{3b294bed-fed0-4338-ba85-4a9e4d03f4ed}\r\n}\r\n}\r\n}";
const MARKER_854: &[u8] = b"\xef\xbb\xbf{\r\n{217,0,\r\n{80504,1,\r\n{3b294bed-fed0-4338-ba85-4a9e4d03f4ed}\r\n}\r\n}\r\n}";
const VERSIONS: &str = concat!(
    r#"{1,4,"",aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa,"#,
    r#""11111111-2222-3333-4444-555555555555",00112233-4455-6677-8899-aabbccddeeff,"#,
    r#""11111111-2222-3333-4444-555555555555.0",10112233-4455-6677-8899-aabbccddeeff,"#,
    r#""11111111-2222-3333-4444-555555555555.1c",20112233-4455-6677-8899-aabbccddeeff}"#,
);

fn fixture() -> TestScratch {
    from_template(include_bytes!(
        "../../../../src/resources/file-infobase/ru-854-empty.1CD.gz"
    ))
}

fn from_template(template: &[u8]) -> TestScratch {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "ibcmd-object-write-{}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&path).unwrap();
    let scratch = TestScratch::adopt(path);
    let mut image = Vec::new();
    GzDecoder::new(template).read_to_end(&mut image).unwrap();
    fs::write(data_file(&scratch), image).unwrap();
    scratch
}

fn row(name: &str, body: &[u8]) -> ObjectConfigRow {
    ObjectConfigRow {
        name: name.to_owned(),
        binary: deflate(body).unwrap(),
        version: None,
    }
}

fn input(module: &[u8]) -> Vec<ObjectConfigRow> {
    vec![
        row(&format!("{NAME}.1c"), module),
        row("root", format!("{{2,{NAME},}}").as_bytes()),
        row(NAME, b"descriptor"),
        row("version", CLASSIC),
        row(&format!("{NAME}.0"), module),
        row("versions", VERSIONS.as_bytes()),
        row("deleted", b"{0}"),
    ]
}

fn with_version(body: &[u8]) -> Vec<ObjectConfigRow> {
    let mut rows = input(b"module");
    rows.retain(|r| r.name != "version");
    rows.push(row("version", body));
    rows
}

fn physical(row: ObjectConfigRow) -> ConfigRow {
    let now = Timestamp::now_utc();
    ConfigRow {
        file_name: row.name,
        part_no: 0,
        creation: now,
        modified: now,
        attributes: 0,
        data_size: row.binary.len() as u64,
        binary: row.binary,
    }
}

fn prepare(path: &Path, module: &[u8]) -> PreparedGeneration {
    open_for_write(path)
        .unwrap()
        .prepare_object_configuration(
            ObjectConfigSource::Import,
            input(module).into_iter().map(Ok),
        )
        .unwrap()
}

fn verify(path: &Path, prepared: &PreparedGeneration, old_db: &Cell, expected_marker: &[u8]) {
    let mut db = FileDb::open(path).unwrap();
    for name in [BLOBS, GENERATIONS, REFS] {
        let rows = db.rows(name).unwrap();
        assert_eq!(db.verify_table_indexes(name).unwrap(), 2 * rows.len());
    }
    assert_eq!(db.verify_index("CONFIGSAVE").unwrap(), 1);
    let rows = db.config_rows("CONFIGSAVE").unwrap();
    assert_eq!(rows.len(), 1);
    let marker = &rows[0];
    assert_eq!(marker.file_name, "version");
    assert_eq!((marker.part_no, marker.attributes), (0, 0));
    assert_eq!(marker.data_size, marker.binary.len() as u64);
    assert_eq!(
        inflate_complete_row(&marker.binary).unwrap(),
        expected_marker
    );
    let refs = db.rows(REFS).unwrap();
    let head = |name: &str| {
        refs.iter()
            .find(|r| r[0] == Cell::String(name.into()))
            .map(|r| &r[1])
    };
    assert_eq!(head("db:head"), Some(old_db));
    assert_eq!(
        head("main:head"),
        Some(&Cell::Binary(prepared.commit.to_vec()))
    );
    let generations = db.rows(GENERATIONS).unwrap();
    assert!(generations.iter().any(|g| {
        g[0] == Cell::Binary(prepared.genid.to_vec())
            && g[2] == Cell::Number("1".into())
            && g[3] == Cell::Binary(prepared.commit.to_vec())
    }));
    for r in db.rows(BLOBS).unwrap() {
        let [
            Cell::Binary(id),
            Cell::Number(kind),
            Cell::Number(size),
            Cell::Number(packed),
            Cell::Binary(data),
        ] = r.as_slice()
        else {
            panic!("invalid image row")
        };
        assert_eq!(packed, &data.len().to_string());
        let mut raw = Vec::new();
        let mut decoder = ZlibDecoder::new(data.as_slice());
        decoder.read_to_end(&mut raw).unwrap();
        assert_eq!(decoder.total_in(), data.len() as u64);
        assert_eq!(&Sha1::digest(&raw)[..], id.as_slice());
        let kind = match kind.as_str() {
            "1" => "commit",
            "2" => "tree",
            "3" => "blob",
            _ => panic!("unknown type"),
        };
        let header = format!("{kind} {size}\0");
        assert!(raw.starts_with(header.as_bytes()));
        assert_eq!(raw.len() - header.len(), size.parse::<usize>().unwrap());
    }
}

fn database_head(path: &Path) -> Cell {
    FileDb::open(path)
        .unwrap()
        .rows(REFS)
        .unwrap()
        .into_iter()
        .find(|row| row[0] == Cell::String("db:head".into()))
        .unwrap()
        .pop()
        .unwrap()
}

fn frame(kind: &str, body: &[u8]) -> Vec<u8> {
    [format!("{kind} {}\0", body.len()).as_bytes(), body].concat()
}

fn entries(items: &[(&str, Oid)]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (prefix, id) in items {
        bytes.extend_from_slice(prefix.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(id);
    }
    bytes
}

fn stored_bytes(images: &[Row], id: &Oid) -> Vec<u8> {
    let key = Cell::Binary(id.to_vec());
    let image = images.iter().find(|row| row[0] == key).unwrap();
    let Cell::Binary(data) = &image[4] else {
        panic!("missing DATA")
    };
    let mut raw = Vec::new();
    ZlibDecoder::new(data.as_slice())
        .read_to_end(&mut raw)
        .unwrap();
    raw
}

// Spell out the wire order, modes, and UUID bytes independently of the
// production encoder. Compare the actual zlib payloads before projection.
fn check_prototype_objects(path: &Path, source: ObjectConfigSource, expected_root: &str) {
    let mut db = FileDb::open(path).unwrap();
    let images = db.rows(BLOBS).unwrap();
    let expect = |kind: &str, body: &[u8]| -> Oid {
        let raw = frame(kind, body);
        let id = Sha1::digest(&raw).into();
        assert_eq!(stored_bytes(&images, &id), raw);
        id
    };
    let info = expect("blob", format!("{{2,{NAME},}}").as_bytes());
    let version = expect("blob", CLASSIC);
    let descriptor = expect("blob", b"descriptor");
    let module = expect("blob", b"module");
    let file = format!("100600 {NAME}");
    let first = format!("{file}.0");
    let second = format!("{file}.1c");
    let objects = expect("tree", &entries(&[(&file, descriptor)]));
    let externals = expect("tree", &entries(&[(&first, module), (&second, module)]));
    let mut config = entries(&[
        ("40000 externals", externals),
        ("100600 info", info),
        ("40000 objects", objects),
        ("100600 version", version),
    ]);
    if source == ObjectConfigSource::CfLoad {
        let uuid = |prefix| {
            [
                0x33, 0x22, 0x11, prefix, 0x55, 0x44, 0x77, 0x66, 0x88, 0x99, 0xaa, 0xbb, 0xcc,
                0xdd, 0xee, 0xff, 0, 0, 0, 0,
            ]
        };
        let versions = expect(
            "tree",
            &entries(&[
                (&file, uuid(0)),
                (&first, uuid(0x10)),
                (&second, uuid(0x20)),
            ]),
        );
        config.extend(entries(&[("40000 versions", versions)]));
    }
    let config = expect("tree", &config);
    let root = expect("tree", &entries(&[("40000 config", config)]));
    let generations = db.rows(GENERATIONS).unwrap();
    let Cell::Binary(parent) = &generations[0][0] else {
        panic!("missing initial GENID")
    };
    // The embedded template's initial GENID is the parent tree.
    let initial = "787964c32253997aab43b024c71a8d1c029dcdc3";
    let body = format!(
        "tree {expected_root}\nparent {initial}\nauthor  <> 0 +0000\ncommitter  <> 0 +0000\nencoding utf-8\n\n"
    );
    let commit = expect("commit", body.as_bytes());
    assert_eq!(
        generations[1],
        vec![
            Cell::Binary(root.to_vec()),
            Cell::Binary(parent.clone()),
            Cell::Number("1".into()),
            Cell::Binary(commit.to_vec()),
        ]
    );
    assert!(db.rows(REFS).unwrap().contains(&vec![
        Cell::String("main:head".into()),
        Cell::Binary(commit.to_vec()),
    ]));
}

#[test]
fn prototype_ids_on_empty_template() {
    // Computed with the Python prototype's config_tree, Git.tree and stage
    // on these synthetic rows and the embedded empty template's GENID.
    for (source, config, root, commit, count) in [
        (
            ObjectConfigSource::Import,
            "e57e121b546adb77dd4d04fada8a474afe0fde49",
            "cc7e0da89beeb2f2cef1d266e643c605a7f10770",
            "d47c0b011d2e18593216c7f69688ef523e3853ec",
            9,
        ),
        (
            ObjectConfigSource::CfLoad,
            "b6b9a4b47afcd13b0b384488cd87166b62b5316b",
            "521e5fc9c7ceb51549fc2abc00103ce46cecdf2f",
            "7666ebad909ddf11247c0c1836bbcc7b85cf4472",
            10,
        ),
    ] {
        let path = fixture();
        let db = database_head(&path);
        let first = open_for_write(&path)
            .unwrap()
            .prepare_object_configuration(source, input(b"module").into_iter().map(Ok))
            .unwrap();
        assert_eq!(first.generation, config);
        assert_eq!(hex(&first.genid), root);
        assert_eq!(hex(&first.commit), commit);
        assert_eq!(first.objects_appended, count);
        assert!(first.generation_appended);
        let marker = match source {
            ObjectConfigSource::Import => MARKER,
            ObjectConfigSource::CfLoad => MARKER_854,
        };
        verify(&path, &first, &db, marker);
        check_prototype_objects(&path, source, root);

        // Per-file UUIDs agree with the required inventory.
        let mut rows = input(b"module");
        for r in &mut rows {
            let prefix = if r.name == NAME {
                "00"
            } else if r.name.ends_with(".0") {
                "10"
            } else if r.name.ends_with(".1c") {
                "20"
            } else {
                continue;
            };
            r.version = Some(
                Uuid::parse_str(&format!("{prefix}112233-4455-6677-8899-aabbccddeeff")).unwrap(),
            );
        }
        let repeated = open_for_write(&path)
            .unwrap()
            .prepare_object_configuration(source, rows.into_iter().rev().map(Ok));
        if source == ObjectConfigSource::CfLoad {
            assert!(
                repeated
                    .unwrap_err()
                    .to_string()
                    .contains("CONFIGSAVE.version")
            );
            verify(&path, &first, &db, marker);
            continue;
        }
        let repeated = repeated.unwrap();
        assert_eq!(repeated.commit, first.commit);
        assert_eq!(repeated.objects_appended, 0);
        assert!(!repeated.generation_appended);
        verify(&path, &repeated, &db, marker);
    }
}

#[test]
fn xml_keeps_the_exact_cf_versions_tree_even_for_removed_files() {
    let path = fixture();
    let loaded = open_for_write(&path)
        .unwrap()
        .prepare_object_configuration(
            ObjectConfigSource::CfLoad,
            input(b"module").into_iter().map(Ok),
        )
        .unwrap();
    let db = database_head(&path);
    let repeated = prepare(&path, b"module");
    assert_eq!(repeated.commit, loaded.commit);
    verify(&path, &repeated, &db, MARKER_854);

    let mut rows = input(b"changed");
    rows.retain(|r| !r.name.ends_with(".1c") && r.name != "versions");
    let shorter = format!(
        r#"{{1,3,"",aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa,"{NAME}",00112233-4455-6677-8899-aabbccddeeff,"{NAME}.0",10112233-4455-6677-8899-aabbccddeeff}}"#
    );
    rows.push(row("versions", shorter.as_bytes()));
    let changed = open_for_write(&path)
        .unwrap()
        .prepare_object_configuration(ObjectConfigSource::Import, rows.into_iter().map(Ok))
        .unwrap();
    let mut reader = FileDb::open(&path).unwrap();
    let images = reader.rows(BLOBS).unwrap();
    let versions = |root: &Oid| {
        let raw = stored_bytes(&images, root);
        let config = raw.strip_prefix(b"tree 33\x0040000 config\0").unwrap();
        let body = stored_bytes(&images, config.try_into().unwrap());
        let suffix = body.last_chunk::<35>().unwrap();
        assert!(suffix.starts_with(b"40000 versions\0"));
        *suffix.last_chunk::<20>().unwrap()
    };
    assert_eq!(versions(&changed.genid), versions(&loaded.genid));
    let main = reader
        .object_configuration(crate::ConfigHead::Main)
        .unwrap()
        .unwrap();
    assert!(!main.rows.contains_key(&format!("{NAME}.1c")));
    assert!(main.blob_versions.is_none());
    drop(reader);
    assert_eq!(prepare(&path, b"module").commit, loaded.commit);
}

#[test]
fn xml_refuses_an_unmeasured_addition_to_explicit_versions() {
    let path = fixture();
    open_for_write(&path)
        .unwrap()
        .prepare_object_configuration(
            ObjectConfigSource::CfLoad,
            input(b"module").into_iter().map(Ok),
        )
        .unwrap();
    let mut rows = input(b"module");
    rows.retain(|r| !r.name.ends_with(".1c") && r.name != "versions");
    rows.push(row(&format!("{NAME}.2"), b"added"));
    rows.push(row("versions", VERSIONS.replace(".1c", ".2").as_bytes()));
    let original = fs::read(data_file(&path)).unwrap();
    let backup = fs::read(backup_file(&path)).unwrap();
    let error = open_for_write(&path)
        .unwrap()
        .prepare_object_configuration(ObjectConfigSource::Import, rows.into_iter().map(Ok))
        .unwrap_err();
    assert!(error.to_string().contains("config/versions"), "{error}");
    assert_eq!(fs::read(data_file(&path)).unwrap(), original);
    assert_eq!(fs::read(backup_file(&path)).unwrap(), backup);
}

#[test]
fn change_and_return_reuse_the_original_commit_and_parent() {
    let path = fixture();
    let db = database_head(&path);
    let first = prepare(&path, b"one");
    let second = prepare(&path, b"two");
    assert_ne!(first.commit, second.commit);
    assert_eq!(second.objects_appended, 5);
    verify(&path, &second, &db, MARKER);
    let mut before = FileDb::open(&path).unwrap();
    let generations = before.rows(GENERATIONS).unwrap();
    assert_eq!(generations.len(), 3);
    assert_eq!(generations[2][1], Cell::Binary(first.genid.to_vec()));
    let objects = before.rows(BLOBS).unwrap();
    drop(before);
    for _ in 0..2 {
        let restored = prepare(&path, b"one");
        assert_eq!(restored.genid, first.genid);
        assert_eq!(restored.commit, first.commit);
        assert_eq!(restored.objects_appended, 0);
        assert!(!restored.generation_appended);
        verify(&path, &restored, &db, MARKER);
        let mut after = FileDb::open(&path).unwrap();
        assert_eq!(after.rows(GENERATIONS).unwrap(), generations);
        assert_eq!(after.rows(BLOBS).unwrap(), objects);
    }
}

#[test]
fn classic_version_refuses_even_with_surviving_object_heads() {
    // Classic apply can leave main:head alone. With both refs still present,
    // CONFIG.version still routes the platform to the classic preparation.
    for keep_database in [false, true] {
        let path = fixture();
        prepare(&path, b"one");
        let mut session = open_for_write(&path).unwrap();
        let mut refs = session.rows(REFS).unwrap();
        if !keep_database {
            refs.retain(|r| r[0] == Cell::String("main:head".into()));
        }
        let classic: Vec<_> = input(b"one").into_iter().map(physical).collect();
        let pending: Vec<_> = input(b"pending").into_iter().map(physical).collect();
        session
            .mutate(&[
                Mutation::Config {
                    table: "CONFIG",
                    rows: &classic,
                },
                Mutation::Config {
                    table: "CONFIGSAVE",
                    rows: &pending,
                },
                Mutation::Rows {
                    table: REFS,
                    rows: &refs,
                },
            ])
            .unwrap();
        assert_eq!(
            FileDb::open(&path)
                .unwrap()
                .configuration_storage()
                .unwrap(),
            ConfigStorage::Classic
        );
        let original = fs::read(data_file(&path)).unwrap();
        let backup = fs::read(backup_file(&path)).unwrap();
        let mut consumed = 0;
        let rows = input(b"two").into_iter().inspect(|_| consumed += 1);
        let err = open_for_write(&path)
            .unwrap()
            .prepare_object_configuration(ObjectConfigSource::Import, rows.map(Ok))
            .unwrap_err();
        assert!(matches!(err, Error::Refused(ref s) if s.contains("classic")));
        assert_eq!(consumed, 0);
        assert_eq!(fs::read(data_file(&path)).unwrap(), original);
        assert_eq!(fs::read(backup_file(&path)).unwrap(), backup);
    }
}

#[test]
fn measured_import_modes_on_english_template() {
    for (version, mode) in [
        (b"{{216,0,{1,0}}}".as_slice(), "1"),
        (b"{{216,0,{2,0}}}", "2"),
        (b"{{216,0,{80214,0}}}", "80214"),
        (b"{{216,0,{80308,0}}}", "80308"),
        (b"{{216,0,{80324,0}}}", "80324"),
        (CLASSIC, "80327"),
        (b"{{216,0,{80501,0}}}", "80501"),
        (b"{{216,0,{80502,0}}}", "80502"),
        (
            b"{{217,0,{80503,1,{3b294bed-fed0-4338-ba85-4a9e4d03f4ed}}}}",
            "80503",
        ),
        (MARKER_854, "80504"),
        (
            b"{{217,0,{80504,2,{3b294bed-fed0-4338-ba85-4a9e4d03f4ed},{d9a36878-00ca-4552-aca4-ca39ced07242}}}}",
            "80504",
        ),
        (
            b"{{217,0,{80501,1,{2dd2d9e1-40c8-430b-a433-a81ec6856ab0}}}}",
            "80501",
        ),
        (
            b"{{217,0,{80505,1,{3b294bed-fed0-4338-ba85-4a9e4d03f4ed}}}}",
            "80505",
        ),
    ] {
        let path = from_template(include_bytes!(
            "../../../../src/resources/file-infobase/en-854-empty.1CD.gz"
        ));
        let db = database_head(&path);
        let prepared = open_for_write(&path)
            .unwrap()
            .prepare_object_configuration(
                ObjectConfigSource::Import,
                with_version(version).into_iter().map(Ok),
            )
            .unwrap();
        let expected = std::str::from_utf8(MARKER).unwrap().replace("80327", mode);
        verify(&path, &prepared, &db, expected.as_bytes());
        let supported = matches!(mode, "80327" | "80501");
        assert_eq!(prepared.requires_native_apply, !supported);
        let stage = open_for_write(&path).unwrap().first_object_apply();
        if supported {
            assert!(matches!(
                stage.unwrap(),
                Some(ObjectApplyStage::First { .. })
            ));
        } else {
            assert!(matches!(stage, Err(Error::Refused(_))));
        }
        let mut file = FileDb::open(&path).unwrap();
        assert_eq!(file.locale(), "en_US");
        let main = file
            .object_configuration(crate::ConfigHead::Main)
            .unwrap()
            .unwrap();
        assert_eq!(
            inflate_complete_row(&main.rows["version"]).unwrap(),
            version
        );
    }
}

#[test]
fn xml_mode_switches_retain_the_first_marker_and_stage_the_latest_blob() {
    for (first, second, expected) in [
        (CLASSIC, b"{{216,0,{80501,0}}}".as_slice(), MARKER),
        (CLASSIC, MARKER_854, MARKER),
        (MARKER_854, CLASSIC, MARKER_854),
    ] {
        let path = fixture();
        let db = database_head(&path);
        let write = |version: &[u8]| {
            open_for_write(&path)
                .unwrap()
                .prepare_object_configuration(
                    ObjectConfigSource::Import,
                    with_version(version).into_iter().map(Ok),
                )
                .unwrap()
        };
        verify(&path, &write(first), &db, expected);
        let saved = || {
            FileDb::open(&path)
                .unwrap()
                .config_rows("CONFIGSAVE")
                .unwrap()
        };
        let retained = saved();
        verify(&path, &write(second), &db, expected);
        assert_eq!(saved(), retained);
        let mut session = open_for_write(&path).unwrap();
        let main = session
            .object_configuration(crate::ConfigHead::Main)
            .unwrap()
            .unwrap();
        assert_eq!(inflate_complete_row(&main.rows["version"]).unwrap(), second);
        assert!(matches!(
            session.object_reset().unwrap(),
            ObjectReset::Prepared(_)
        ));
    }
}

#[test]
fn replacement_retains_first_marker_but_apply_and_reset_use_main() {
    use ObjectConfigSource::{CfLoad, Import};
    let path = fixture();
    let db = database_head(&path);
    let write = |source, version: &[u8]| {
        open_for_write(&path)
            .unwrap()
            .prepare_object_configuration(source, with_version(version).into_iter().map(Ok))
            .unwrap()
    };
    let saved = || {
        FileDb::open(&path)
            .unwrap()
            .config_rows("CONFIGSAVE")
            .unwrap()
    };
    let first = write(Import, b"{{216,0,{80324,0}}}");
    let marker = std::str::from_utf8(MARKER)
        .unwrap()
        .replace("80327", "80324");
    verify(&path, &first, &db, marker.as_bytes());
    let retained = saved();
    let second = write(Import, MARKER_854);
    verify(&path, &second, &db, marker.as_bytes());
    assert!(second.requires_native_apply);
    let mut session = open_for_write(&path).unwrap();
    assert!(session.first_object_apply().is_err());
    assert!(matches!(
        session.object_reset().unwrap(),
        ObjectReset::Prepared(_)
    ));
    drop(session);

    let lower = b"\xef\xbb\xbf{\r\n{216,0,\r\n{80501,0}\r\n}\r\n}";
    let error = open_for_write(&path)
        .unwrap()
        .prepare_object_configuration(CfLoad, with_version(b"{{216,0,{1,0}}}").into_iter().map(Ok))
        .unwrap_err();
    assert!(error.to_string().contains("Version8_1"));
    let third = write(Import, lower);
    assert!(!third.requires_native_apply);
    let ObjectApplyStage::First { rows, .. } = open_for_write(&path)
        .unwrap()
        .first_object_apply()
        .unwrap()
        .unwrap()
    else {
        panic!("expected a pending first application");
    };
    assert_eq!(
        inflate_complete_row(&rows["version"]).unwrap(),
        lower.as_slice()
    );
    assert_eq!(saved(), retained);
    let restored = write(Import, MARKER_854);
    assert_eq!(restored.commit, second.commit);
    assert_eq!(write(Import, MARKER_854).commit, restored.commit);
    assert_eq!(saved(), retained);
}

fn other_pages(path: &Path) -> BTreeMap<u32, Vec<u8>> {
    let mut db = FileDb::open(path).unwrap();
    let mut pages = BTreeMap::new();
    for table in db.tables.values() {
        if matches!(
            table.name.as_str(),
            BLOBS | GENERATIONS | REFS | "CONFIGSAVE"
        ) {
            continue;
        }
        for page in config::table_pages(&mut db.pager, table).unwrap() {
            pages.insert(page, db.pager.read_page(page).unwrap());
        }
    }
    pages
}

fn synthetic_object(images: &mut Vec<Row>, kind: &str, code: &str, body: &[u8]) -> Oid {
    let raw = frame(kind, body);
    let id = Sha1::digest(&raw);
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&raw).unwrap();
    let data = encoder.finish().unwrap();
    images.push(vec![
        Cell::Binary(id.to_vec()),
        Cell::Number(code.into()),
        Cell::Number(body.len().to_string()),
        Cell::Number(data.len().to_string()),
        Cell::Binary(data),
    ]);
    id.into()
}

// Publish the prepared config subtree with an allocation book large
// enough to cross the service limit even after compression.
fn large_applied_book(
    images: &mut Vec<Row>,
    generations: &mut Vec<Row>,
    refs: &mut [Row],
    parent: &Oid,
    prepared: &Oid,
) -> (Oid, String) {
    let mut book = String::from("\u{feff}{4096,\r\n{4096");
    for n in 1_u32..=4096 {
        let digest = Sha1::digest(n.to_le_bytes());
        let id = Uuid::from_slice(&digest[..16]).unwrap();
        write!(book, ",\r\n{{{id},\"Reference\",{n}}}").unwrap();
    }
    book.push_str("\r\n}\r\n}");
    let blob = synthetic_object(images, "blob", "3", book.as_bytes());
    assert!(matches!(images.last().unwrap().last(), Some(Cell::Binary(b)) if b.len() > 65536));
    let folder = synthetic_object(images, "tree", "2", &entries(&[("100600 DBNames", blob)]));
    let raw = stored_bytes(images, prepared);
    let (_, body) = raw.split_at(raw.iter().position(|b| *b == 0).unwrap() + 1);
    let config = config_storage::tree(body).unwrap()[b"config".as_slice()].1;
    let root = synthetic_object(
        images,
        "tree",
        "2",
        &entries(&[("40000 config", config), ("40000 dbnames", folder)]),
    );
    let commit = format!(
        "tree {}\nparent {}\nauthor  <> 0 +0000\ncommitter  <> 0 +0000\nencoding utf-8\n\n",
        hex(&root),
        hex(parent)
    );
    let id = synthetic_object(images, "commit", "1", commit.as_bytes());
    let head = Cell::Binary(id.to_vec());
    generations.push(vec![
        Cell::Binary(root.to_vec()),
        Cell::Binary(parent.to_vec()),
        Cell::Number("3".into()),
        head.clone(),
    ]);
    for row in refs {
        row[1] = head.clone();
    }
    (root, book)
}

#[test]
fn zone_projection_checks_the_generation_and_all_three_leaves() {
    for fault in [
        "valid", "kind", "parent", "tree", "dbnames", "dbschema", "metadata",
    ] {
        let path = fixture();
        let head = database_head(&path);
        let prepared = (fault == "valid").then(|| {
            open_for_write(&path)
                .unwrap()
                .prepare_object_configuration(
                    ObjectConfigSource::Import,
                    with_version(MARKER_854).into_iter().map(Ok),
                )
                .unwrap()
        });
        let mut session = open_for_write(&path).unwrap();
        let mut images = session.rows(BLOBS).unwrap();
        let mut generations = session.rows(GENERATIONS).unwrap();
        let mut refs = session.rows(REFS).unwrap();
        let db = generations.iter().find(|row| row[3] == head).unwrap();
        let Cell::Binary(id) = &db[0] else {
            panic!("missing db GENID")
        };
        let parent: Oid = id.as_slice().try_into().unwrap();
        let (published, book) = if let Some(prepared) = prepared {
            large_applied_book(
                &mut images,
                &mut generations,
                &mut refs,
                &parent,
                &prepared.genid,
            )
        } else {
            (parent, String::new())
        };
        let published = hex(&published);
        let metadata = format!("\u{feff}{{1,\"{published}\",\r\n{{0}}\r\n}}");
        let mut dirs = Vec::new();
        for (name, file, value) in [
            ("dbnames", "100600 DBNames", "\u{feff}{0,\r\n{0}\r\n}"),
            ("dbschema", "100600 data", "\u{feff}{0,\r\n{0},0}"),
            ("metadata", "100600 data", metadata.as_str()),
        ] {
            let body = if fault == name { "invalid" } else { value };
            let blob = synthetic_object(&mut images, "blob", "3", body.as_bytes());
            let dir = synthetic_object(&mut images, "tree", "2", &entries(&[(file, blob)]));
            dirs.extend(entries(&[(&format!("40000 {name}"), dir)]));
        }
        if fault == "tree" {
            dirs.extend(entries(&[("40000 unknown", [9; 20])]));
        }
        let root = synthetic_object(&mut images, "tree", "2", &dirs);
        let commit = format!(
            "tree {}\nauthor  <> 0 +0000\ncommitter  <> 0 +0000\nencoding utf-8\n\n",
            hex(&root)
        );
        let zone = synthetic_object(&mut images, "commit", "1", commit.as_bytes());
        // The template already holds some of the empty objects.
        let mut seen = std::collections::BTreeSet::new();
        images.retain(|row| matches!(&row[0], Cell::Binary(id) if seen.insert(id.clone())));
        let oid = Cell::Binary(zone.to_vec());
        generations.push(vec![
            Cell::Binary(root.to_vec()),
            Cell::Binary(vec![u8::from(fault == "parent"); 20]),
            Cell::Number(if fault == "kind" { "3" } else { "5" }.into()),
            oid.clone(),
        ]);
        for name in ["zone:head:1".into(), format!("zone:tag:{published}")] {
            refs.push(vec![Cell::String(name), oid.clone()]);
        }
        session
            .mutate(&[
                Mutation::Rows {
                    table: BLOBS,
                    rows: &images,
                },
                Mutation::Rows {
                    table: GENERATIONS,
                    rows: &generations,
                },
                Mutation::Rows {
                    table: REFS,
                    rows: &refs,
                },
            ])
            .unwrap();
        let mut db = FileDb::open(&path).unwrap();
        assert!(db.object_base_descriptors().is_err());
        let result = db.object_zone_descriptors();
        if fault == "valid" {
            let name = format!("{NAME}.1c");
            assert!(!result.unwrap().unwrap().rows.contains_key(&name));
            let selected = db
                .object_zone_descriptors_with_file(Some(&name))
                .unwrap()
                .unwrap();
            assert_eq!(
                inflate_complete_row(&selected.rows[&name]).unwrap(),
                b"module"
            );
            // Even when the .0 and .1c names point to the same blob.
            assert!(!selected.rows.contains_key(&format!("{NAME}.0")));
            assert_eq!(db.object_zone_db_names().unwrap(), book.as_bytes());
        } else {
            assert!(result.is_err(), "{fault}");
        }
    }
}

#[test]
fn applied_object_base_keeps_old_rows_and_the_reset_marker() {
    let path = fixture();
    let prepared = open_for_write(&path)
        .unwrap()
        .prepare_object_configuration(
            ObjectConfigSource::Import,
            with_version(MARKER_854).into_iter().map(Ok),
        )
        .unwrap();
    // Model a second KIND 3 and reset both heads to it. Only the config
    // subtree is relevant here, so the synthetic dbnames directory is empty.
    let mut session = open_for_write(&path).unwrap();
    let mut images = session.rows(BLOBS).unwrap();
    let tree = stored_bytes(&images, &prepared.genid);
    let config_id = tree
        .strip_prefix(b"tree 33\x0040000 config\0")
        .unwrap()
        .try_into()
        .unwrap();
    let dbnames = synthetic_object(&mut images, "tree", "2", &[]);
    let root = synthetic_object(
        &mut images,
        "tree",
        "2",
        &entries(&[("40000 config", config_id), ("40000 dbnames", dbnames)]),
    );
    let mut generations = session.rows(GENERATIONS).unwrap();
    let parent = generations[0][0].clone();
    let commit = synthetic_object(
        &mut images,
        "commit",
        "1",
        format!(
            "tree {}\nparent {}\nauthor  <> 0 +0000\ncommitter  <> 0 +0000\nencoding utf-8\n\n",
            hex(&root),
            hex(&prepared.genid)
        )
        .as_bytes(),
    );
    let head = Cell::Binary(commit.to_vec());
    generations.push(vec![
        Cell::Binary(root.to_vec()),
        parent,
        Cell::Number("3".into()),
        head.clone(),
    ]);
    let mut refs = session.rows(REFS).unwrap();
    for r in &mut refs {
        r[1] = head.clone();
    }
    let marker = physical(row("version", MARKER_854));
    let old: Vec<_> = (0..11)
        .map(|n| physical(row(&format!("{NAME}.{n}"), b"old")))
        .collect();
    session
        .mutate(&[
            Mutation::Rows {
                table: BLOBS,
                rows: &images,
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
                table: "CONFIG",
                rows: &[marker],
            },
            Mutation::Config {
                table: "CONFIGSAVE",
                rows: &old,
            },
            Mutation::Config {
                table: "CONFIGCASSAVE",
                rows: &old[..1],
            },
        ])
        .unwrap();
    let before = other_pages(&path);
    let first = open_for_write(&path)
        .unwrap()
        .prepare_object_configuration(
            ObjectConfigSource::Import,
            with_version(MARKER_854).into_iter().map(Ok),
        )
        .unwrap();
    assert_eq!(first.commit, prepared.commit);
    let mut saved = FileDb::open(&path)
        .unwrap()
        .config_rows("CONFIGSAVE")
        .unwrap();
    assert_eq!(saved.len(), 12);
    assert_eq!(&saved[..11], &old);
    assert_eq!(inflate_complete_row(&saved[11].binary).unwrap(), MARKER_854);
    // Reset leaves CONFIGSAVE.version intact. An import of 80327 after
    // reset keeps that same 80504 marker, down to its timestamps.
    let stamp = Timestamp::new(2025, 1, 2, 3, 4, 5).unwrap();
    saved[11].creation = stamp;
    saved[11].modified = stamp;
    open_for_write(&path)
        .unwrap()
        .mutate(&[
            Mutation::Rows {
                table: REFS,
                rows: &refs,
            },
            Mutation::Config {
                table: "CONFIGSAVE",
                rows: &saved,
            },
        ])
        .unwrap();
    let next = prepare(&path, b"next");
    assert_eq!(database_head(&path), head);
    assert_eq!(other_pages(&path), before);
    let mut db = FileDb::open(&path).unwrap();
    assert_eq!(db.config_rows("CONFIGSAVE").unwrap(), saved);
    assert_eq!(db.verify_index("CONFIGSAVE").unwrap(), 12);
    let after = db.rows(GENERATIONS).unwrap();
    assert_eq!(&after[..generations.len()], &generations);
    let last = after.last().unwrap();
    assert_eq!(last[0], Cell::Binary(next.genid.to_vec()));
    assert_eq!(last[1], Cell::Binary(root.to_vec()));
}

#[test]
fn future_active_mode_and_invalid_marker_preserve_both_files() {
    for (table, version, reason) in [
        ("CONFIG", b"{{217,0,{80505,0}}}".as_slice(), "80505"),
        ("CONFIGSAVE", CLASSIC, "CONFIGSAVE.version"),
    ] {
        let path = fixture();
        open_for_write(&path)
            .unwrap()
            .mutate(&[Mutation::Config {
                table,
                rows: &[physical(row("version", version))],
            }])
            .unwrap();
        let original = fs::read(data_file(&path)).unwrap();
        let backup = fs::read(backup_file(&path)).unwrap();
        let error = open_for_write(&path)
            .unwrap()
            .prepare_object_configuration(
                ObjectConfigSource::Import,
                input(b"one").into_iter().map(Ok),
            )
            .unwrap_err();
        assert!(error.to_string().contains(reason), "{error}");
        assert_eq!(fs::read(data_file(&path)).unwrap(), original);
        assert_eq!(fs::read(backup_file(&path)).unwrap(), backup);
    }
}

#[test]
fn missing_marker_on_a_prepared_store_is_not_an_initial_cf_load() {
    let path = fixture();
    prepare(&path, b"prepared");
    open_for_write(&path)
        .unwrap()
        .replace("CONFIGSAVE", &[])
        .unwrap();
    let before = fs::read(data_file(&path)).unwrap();
    let backup = fs::read(backup_file(&path)).unwrap();
    let error = open_for_write(&path)
        .unwrap()
        .prepare_object_configuration(
            ObjectConfigSource::CfLoad,
            input(b"replacement").into_iter().map(Ok),
        )
        .unwrap_err();
    assert!(error.to_string().contains("CONFIGSAVE.version"));
    assert_eq!(fs::read(data_file(&path)).unwrap(), before);
    assert_eq!(fs::read(backup_file(&path)).unwrap(), backup);
}

#[test]
fn invalid_markers_and_modes_refuse_before_copy() {
    use ObjectConfigSource::{CfLoad, Import};
    for (previous, source, incoming, reason) in [
        (Some(CLASSIC), Import, CLASSIC, "216"),
        (Some(MARKER), Import, b"{{216,0,{80503,0}}}", "80503"),
        (Some(MARKER_854), CfLoad, b"{{217,0,{80502,0}}}", "80502"),
        (Some(MARKER), CfLoad, CLASSIC, "80327"),
        (Some(MARKER), CfLoad, b"{{216,0,{80501,0}}}", "80501"),
        (None, CfLoad, b"{{216,0,{80216,0}}}", "80216"),
        (None, CfLoad, MARKER_854, "80504"),
        (
            None,
            Import,
            b"{{217,0,{80506,1,{3b294bed-fed0-4338-ba85-4a9e4d03f4ed}}}}",
            "80506",
        ),
        (None, Import, b"{{216,0,{42,0}}}", "42"),
    ] {
        let path = fixture();
        let save = previous.map(|body| physical(row("version", body)));
        open_for_write(&path)
            .unwrap()
            .mutate(&[Mutation::Config {
                table: "CONFIGSAVE",
                rows: save.as_slice(),
            }])
            .unwrap();
        // A call to publish_copy would fail on the existing work file.
        let work = crate::sibling(&data_file(&path), crate::WORK_SUFFIX);
        fs::write(&work, b"occupied").unwrap();
        let original = fs::read(data_file(&path)).unwrap();
        let backup = fs::read(backup_file(&path)).unwrap();
        let rows = with_version(incoming)
            .into_iter()
            .map(Ok)
            .chain([Err(refused("read past version"))]);
        let error = open_for_write(&path)
            .unwrap()
            .prepare_object_configuration(source, rows)
            .unwrap_err();
        let message = error.to_string();
        assert!(message.contains(reason), "{message}");
        assert!(message.contains("native ibcmd"), "{message}");
        assert_eq!(fs::read(work).unwrap(), b"occupied");
        assert_eq!(fs::read(data_file(&path)).unwrap(), original);
        assert_eq!(fs::read(backup_file(&path)).unwrap(), backup);
    }
}

#[test]
fn sample_sizes_do_not_limit_inline_objects() {
    packed_limit(60_822_647).unwrap();
    unpacked_limit(86_663_587).unwrap();
    packed_limit(MAX_STORAGE_PAYLOAD_BYTES).unwrap();
    unpacked_limit(MAX_STORAGE_PAYLOAD_BYTES).unwrap();
    assert!(packed_limit(MAX_STORAGE_PAYLOAD_BYTES + 1).is_err());
    assert!(unpacked_limit(MAX_STORAGE_PAYLOAD_BYTES + 1).is_err());
}

#[test]
fn large_body_can_be_stored_and_reused() {
    let path = fixture();
    let compressed = deflate(&vec![0; 40_000_851]).unwrap();
    let rows = || {
        let mut rows = input(b"small");
        rows[0].binary.clone_from(&compressed);
        rows.into_iter().map(Ok)
    };
    let original = fs::read(data_file(&path)).unwrap();
    let limits = crate::ReadLimits {
        max_records: usize::MAX,
        max_binary_bytes: u64::MAX,
        max_object_bytes: 16 * 1024 * 1024,
    };
    let err = crate::open_for_write_with_limits(&path, limits, || Ok(()), &mut |_| Ok(()))
        .unwrap()
        .prepare_object_configuration(ObjectConfigSource::Import, rows())
        .unwrap_err();
    assert!(err.to_string().contains("planned length"), "{err}");
    assert_eq!(fs::read(data_file(&path)).unwrap(), original);
    assert!(!backup_file(&path).exists());

    let write = || {
        open_for_write(&path)
            .unwrap()
            .prepare_object_configuration(ObjectConfigSource::Import, rows())
            .unwrap()
    };
    let first = write();
    let repeated = write();
    assert_eq!(first.commit, repeated.commit);
    assert_eq!(repeated.objects_appended, 0);
}

#[test]
fn late_version_replays_a_spilled_prefix_and_the_remaining_stream() {
    let path = fixture();
    let session = open_for_write(&path).unwrap();
    let mut pager = session.pager(&session.file).unwrap();
    let first = ObjectConfigRow {
        name: NAME.into(),
        binary: vec![7; objects::BATCH_BYTES + 1],
        version: Some(Uuid::from_u128(1)),
    };
    let rows = [first, row("version", CLASSIC), row("root", b"tail")];
    let input = tree::preflight(&mut pager, rows.into_iter().map(Ok)).unwrap();
    let mut replay = input.rows;
    let first = replay.next().unwrap().unwrap();
    assert_eq!(first.name, NAME);
    assert_eq!(first.version, Some(Uuid::from_u128(1)));
    assert_eq!(first.binary.len(), objects::BATCH_BYTES + 1);
    assert!(first.binary.iter().all(|&b| b == 7));
    assert_eq!(replay.next().unwrap().unwrap().name, "root");
    assert!(replay.next().is_none());
}

#[test]
fn distinct_files_across_batches_reach_both_object_indexes() {
    let path = fixture();
    let db = database_head(&path);
    let rows = input(b"module")
        .into_iter()
        .filter(|r| r.name != "versions")
        .chain((1..=2050).map(|n| row(&format!("{NAME}.{n}"), n.to_string().as_bytes())));
    let mut inventory = VERSIONS.replace("{1,4,", "{1,2054,");
    assert_eq!(inventory.pop(), Some('}'));
    for n in 1..=2050 {
        write!(
            inventory,
            r#","{NAME}.{n}",{n:08x}-4455-6677-8899-aabbccddeeff"#
        )
        .unwrap();
    }
    inventory.push('}');
    let rows = rows.chain([row("versions", inventory.as_bytes())]);
    let prepared = open_for_write(&path)
        .unwrap()
        .prepare_object_configuration(ObjectConfigSource::Import, rows.map(Ok))
        .unwrap();
    // Four distinct base blobs, 2050 new files, four trees and one commit.
    assert_eq!(prepared.objects_appended, 2059);
    verify(&path, &prepared, &db, MARKER);
}

#[test]
fn failed_stream_and_final_guard_preserve_both_files() {
    let path = fixture();
    prepare(&path, b"one");
    let original = fs::read(data_file(&path)).unwrap();
    let backup = fs::read(backup_file(&path)).unwrap();
    // Force the first batch to disk before the producer fails.
    let rows = std::iter::once(Ok(row("version", CLASSIC)))
        .chain((0..2050).map(|n| Ok(row(&format!("{NAME}.{n}"), n.to_string().as_bytes()))));
    let failure = Err(refused("producer stopped"));
    let err = open_for_write(&path)
        .unwrap()
        .prepare_object_configuration(ObjectConfigSource::Import, rows.chain([failure]))
        .unwrap_err();
    assert_eq!(err.to_string(), "producer stopped");
    assert_eq!(fs::read(data_file(&path)).unwrap(), original);
    assert_eq!(fs::read(backup_file(&path)).unwrap(), backup);
    let mut checks = 0;
    let err = open_for_write(&path)
        .unwrap()
        .prepare_object_configuration_guarded(
            ObjectConfigSource::Import,
            input(b"two").into_iter().map(Ok),
            |_| {
                checks += 1;
                if checks == 2 {
                    return Err(refused("publication stopped"));
                }
                Ok(())
            },
        )
        .unwrap_err();
    assert_eq!(err.to_string(), "publication stopped");
    assert_eq!(fs::read(data_file(&path)).unwrap(), original);
    assert_eq!(fs::read(backup_file(&path)).unwrap(), backup);
}

#[test]
fn locked_heads_and_reports_follow_the_snapshot_used_for_planning() {
    use crate::ConfigHead;

    let path = fixture();
    let session = open_for_write(&path).unwrap();
    let stale = session.snapshot().unwrap();
    assert_eq!(
        session.configuration_storage().unwrap(),
        ConfigStorage::Objects
    );
    let read = |session: &WriteSession, head| session.object_configuration(head).unwrap().unwrap();
    let empty = read(&session, ConfigHead::Database);
    assert!(empty.rows.is_empty());
    drop(session);

    let first = prepare(&path, b"one");
    assert_eq!((first.rows_before, first.rows_after), (0, 1));
    assert_eq!(first.backup, backup_file(&path));
    let original = fs::read(data_file(&path)).unwrap();
    let backup = fs::read(&first.backup).unwrap();
    let session = open_for_write(&path).unwrap();
    assert_eq!(
        read(&session, ConfigHead::Main).generation,
        first.generation
    );
    assert_eq!(
        read(&session, ConfigHead::Database).generation,
        empty.generation
    );
    let error = session
        .prepare_object_configuration_at_snapshot_guarded(
            &stale,
            ObjectConfigSource::Import,
            std::iter::from_fn(|| panic!("consumed stale input")),
            |_| Ok(()),
        )
        .unwrap_err();
    assert!(error.to_string().contains("snapshot changed"), "{error}");
    assert_eq!(fs::read(data_file(&path)).unwrap(), original);
    assert_eq!(fs::read(&first.backup).unwrap(), backup);
    let second = prepare(&path, b"two");
    assert_eq!((second.rows_before, second.rows_after), (1, 1));
}

#[cfg(any(unix, windows))]
#[test]
fn object_publication_rechecks_the_snapshot_after_the_final_callback() {
    use std::io::{Seek, SeekFrom};

    let path = fixture();
    prepare(&path, b"one");
    let mut original = fs::read(data_file(&path)).unwrap();
    let backup = fs::read(backup_file(&path)).unwrap();
    let session = open_for_write(&path).unwrap();
    let identity = session.snapshot().unwrap();
    let mut injected = session.file.try_clone().unwrap();
    let mut calls = 0;
    let error = session
        .prepare_object_configuration_at_snapshot_guarded(
            &identity,
            ObjectConfigSource::Import,
            input(b"two").into_iter().map(Ok),
            |_| {
                calls += 1;
                if calls == 2 {
                    let byte = original.last_mut().unwrap();
                    *byte ^= 1;
                    injected.seek(SeekFrom::End(-1))?;
                    injected.write_all(&[*byte])?;
                    injected.sync_all()?;
                }
                Ok(())
            },
        )
        .unwrap_err();
    drop(injected);
    assert_eq!(calls, 2);
    assert!(error.to_string().contains("source snapshot"), "{error}");
    assert_eq!(fs::read(data_file(&path)).unwrap(), original);
    assert_eq!(fs::read(backup_file(&path)).unwrap(), backup);
    assert_eq!(fs::read_dir(&path).unwrap().count(), 2);
}

#[test]
fn unsupported_or_incomplete_input_is_not_published() {
    let path = fixture();
    let original = fs::read(data_file(&path)).unwrap();
    let reject = |source, rows: Vec<ObjectConfigRow>, reason: &str| {
        let error = open_for_write(&path)
            .unwrap()
            .prepare_object_configuration(source, rows.into_iter().map(Ok))
            .unwrap_err();
        assert!(error.to_string().contains(reason), "{error}");
        assert_eq!(fs::read(data_file(&path)).unwrap(), original);
        assert!(!backup_file(&path).exists());
    };
    for (version, mode) in [
        (b"{{217,0,{80505,0}}}".as_slice(), "80505"),
        (b"{{217,0,{80504,0}}}", "80504"),
        (b"{{216,0,{80503,0}}}", "80503"),
        (MARKER, "80327"),
    ] {
        reject(ObjectConfigSource::Import, with_version(version), mode);
    }
    reject(
        ObjectConfigSource::Import,
        with_version(b"{{217,0,{80504,2,{3b294bed-fed0-4338-ba85-4a9e4d03f4ed},{00000000-0000-0000-0000-000000000001}}}}"),
        "00000000-0000-0000-0000-000000000001",
    );
    reject(ObjectConfigSource::CfLoad, with_version(MARKER), "80327");
    let mut rows = input(b"one");
    rows.retain(|r| r.name != "versions");
    reject(ObjectConfigSource::Import, rows, "missing versions");
    let mut rows = input(b"one");
    rows.retain(|r| !r.name.ends_with(".1c"));
    reject(ObjectConfigSource::Import, rows, "unbound");
    let mut rows = input(b"one");
    rows.retain(|r| r.name != NAME);
    reject(ObjectConfigSource::Import, rows, "missing root descriptor");
    let mut rows = input(b"one");
    rows.retain(|r| r.name != "versions" && !r.name.ends_with(".1c"));
    for file in &mut rows {
        file.version = Some(Uuid::from_u128(1));
    }
    reject(ObjectConfigSource::CfLoad, rows, "missing versions");
    let mut rows = input(b"one");
    rows.retain(|r| !r.name.ends_with(".1c"));
    reject(ObjectConfigSource::CfLoad, rows, "unbound");
    let mut rows = input(b"one");
    rows[0].version = Some(Uuid::from_u128(1));
    reject(ObjectConfigSource::CfLoad, rows, "conflicting CF versions");
    let mut rows = input(b"one");
    rows.push(row(NAME, b"different"));
    reject(ObjectConfigSource::Import, rows, "duplicate");
    let mut rows = input(b"one");
    rows.push(row("version", MARKER_854));
    reject(ObjectConfigSource::Import, rows, "duplicate");
    let mut rows = input(b"one");
    rows[0].binary.push(0);
    reject(ObjectConfigSource::Import, rows, "trailing");
}

#[test]
fn reuse_checks_the_content_behind_an_existing_id() {
    let path = fixture();
    prepare(&path, b"module");
    let mut session = open_for_write(&path).unwrap();
    let mut rows = session.rows(BLOBS).unwrap();
    let id = Cell::Binary(Sha1::digest(b"blob 6\0module").to_vec());
    let image = rows.iter_mut().find(|row| row[0] == id).unwrap();
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(b"blob 6\0broken").unwrap();
    let packed = encoder.finish().unwrap();
    image[3] = Cell::Number(packed.len().to_string());
    image[4] = Cell::Binary(packed);
    session
        .mutate(&[Mutation::Rows {
            table: BLOBS,
            rows: &rows,
        }])
        .unwrap();
    let original = fs::read(data_file(&path)).unwrap();
    let err = open_for_write(&path)
        .unwrap()
        .prepare_object_configuration(
            ObjectConfigSource::Import,
            input(b"module").into_iter().map(Ok),
        )
        .unwrap_err();
    assert!(err.to_string().contains("SHA-1"), "{err}");
    assert_eq!(fs::read(data_file(&path)).unwrap(), original);
}

#[test]
fn missing_heads_and_block_storage_refuse_before_publication() {
    for (table, missing) in [(REFS, "main:head"), (REFS, "db:head"), (BLOCKS, "")] {
        let path = fixture();
        let mut session = open_for_write(&path).unwrap();
        let rows = if table == REFS {
            let mut refs = session.rows(REFS).unwrap();
            refs.retain(|r| r[0] != Cell::String(missing.into()));
            refs
        } else {
            vec![vec![
                Cell::Binary(vec![0; 20]),
                Cell::Number("0".into()),
                Cell::Number("1".into()),
                Cell::Binary(vec![1]),
            ]]
        };
        session
            .mutate(&[Mutation::Rows { table, rows: &rows }])
            .unwrap();
        let original = fs::read(data_file(&path)).unwrap();
        let err = open_for_write(&path)
            .unwrap()
            .prepare_object_configuration(
                ObjectConfigSource::Import,
                input(b"one").into_iter().map(Ok),
            )
            .unwrap_err();
        let reason = if table == REFS { missing } else { BLOCKS };
        assert!(err.to_string().contains(reason), "{err}");
        assert_eq!(fs::read(data_file(&path)).unwrap(), original);
    }
}
