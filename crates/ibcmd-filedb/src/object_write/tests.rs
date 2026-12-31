use std::io::Read;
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
const VERSIONS: &str = concat!(
    r#"{1,4,"",aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa,"#,
    r#""11111111-2222-3333-4444-555555555555",00112233-4455-6677-8899-aabbccddeeff,"#,
    r#""11111111-2222-3333-4444-555555555555.0",10112233-4455-6677-8899-aabbccddeeff,"#,
    r#""11111111-2222-3333-4444-555555555555.1c",20112233-4455-6677-8899-aabbccddeeff}"#,
);

fn fixture() -> TestScratch {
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
    let template = include_bytes!("../../../../src/resources/file-infobase/ru-854-empty.1CD.gz");
    let mut image = Vec::new();
    GzDecoder::new(&template[..])
        .read_to_end(&mut image)
        .unwrap();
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

fn prepare(path: &Path, module: &[u8]) -> PreparedGeneration {
    open_for_write(path)
        .unwrap()
        .prepare_object_configuration(
            ObjectConfigSource::Import,
            input(module).into_iter().map(Ok),
        )
        .unwrap()
}

fn verify(path: &Path, prepared: &PreparedGeneration, old_db: Option<&Cell>) {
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
    assert_eq!(inflate_complete_row(&marker.binary).unwrap(), MARKER);
    let refs = db.rows(REFS).unwrap();
    let head = |name: &str| {
        refs.iter()
            .find(|r| r[0] == Cell::String(name.into()))
            .map(|r| &r[1])
    };
    assert_eq!(head("db:head"), old_db);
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
        verify(&path, &first, Some(&db));

        // The same file versions can arrive on the logical rows instead.
        let mut rows = input(b"module");
        rows.retain(|r| r.name != "versions");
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
            .prepare_object_configuration(source, rows.into_iter().rev().map(Ok))
            .unwrap();
        assert_eq!(repeated.commit, first.commit);
        assert_eq!(repeated.objects_appended, 0);
        assert!(!repeated.generation_appended);
        verify(&path, &repeated, Some(&db));
    }
}

#[test]
fn change_and_return_reuse_the_original_commit_and_parent() {
    let path = fixture();
    let db = database_head(&path);
    let first = prepare(&path, b"one");
    let second = prepare(&path, b"two");
    assert_ne!(first.commit, second.commit);
    assert_eq!(second.objects_appended, 5);
    verify(&path, &second, Some(&db));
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
        verify(&path, &restored, Some(&db));
        let mut after = FileDb::open(&path).unwrap();
        assert_eq!(after.rows(GENERATIONS).unwrap(), generations);
        assert_eq!(after.rows(BLOBS).unwrap(), objects);
    }
}

#[test]
fn classic_apply_preserves_config_and_absence_of_database_head() {
    let path = fixture();
    let first = prepare(&path, b"one");
    let mut session = open_for_write(&path).unwrap();
    let mut refs = session.rows(REFS).unwrap();
    refs.retain(|r| r[0] == Cell::String("main:head".into()));
    let now = Timestamp::now_utc();
    let classic: Vec<_> = input(b"one")
        .into_iter()
        .filter(|r| r.name != "deleted")
        .map(|r| ConfigRow {
            file_name: r.name,
            part_no: 0,
            creation: now,
            modified: now,
            attributes: 0,
            data_size: r.binary.len() as u64,
            binary: r.binary,
        })
        .collect();
    session
        .mutate(&[
            Mutation::Config {
                table: "CONFIG",
                rows: &classic,
            },
            Mutation::Config {
                table: "CONFIGSAVE",
                rows: &[],
            },
            Mutation::Rows {
                table: REFS,
                rows: &refs,
            },
        ])
        .unwrap();
    let second = prepare(&path, b"two");
    verify(&path, &second, None);
    let mut db = FileDb::open(&path).unwrap();
    assert_eq!(db.config_rows("CONFIG").unwrap(), classic);
    assert_eq!(
        db.rows(GENERATIONS).unwrap()[2][1],
        Cell::Binary(first.genid.to_vec())
    );
}

#[test]
fn distinct_files_across_batches_reach_both_object_indexes() {
    let path = fixture();
    let db = database_head(&path);
    let rows = input(b"module")
        .into_iter()
        .filter(|r| r.name != "versions")
        .chain((1..=2050).map(|n| row(&format!("{NAME}.{n}"), n.to_string().as_bytes())));
    let prepared = open_for_write(&path)
        .unwrap()
        .prepare_object_configuration(ObjectConfigSource::Import, rows.map(Ok))
        .unwrap();
    // Four distinct base blobs, 2050 new files, four trees and one commit.
    assert_eq!(prepared.objects_appended, 2059);
    verify(&path, &prepared, Some(&db));
}

#[test]
fn failed_stream_and_final_guard_preserve_both_files() {
    let path = fixture();
    prepare(&path, b"one");
    let original = fs::read(data_file(&path)).unwrap();
    let backup = fs::read(backup_file(&path)).unwrap();
    // Force the first batch to disk before the producer fails.
    let rows = (0..2050).map(|n| Ok(row(&format!("{NAME}.{n}"), n.to_string().as_bytes())));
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
    for version in [
        b"{{217,0,{80504,0}}}".as_slice(),
        MARKER,
        b"{{217,0,{80505,0}}}",
    ] {
        let mut rows = input(b"one");
        rows.retain(|r| r.name != "version");
        rows.push(row("version", version));
        reject(ObjectConfigSource::Import, rows, "unsupported storage");
    }
    let mut rows = input(b"one");
    rows.retain(|r| r.name != NAME);
    reject(ObjectConfigSource::Import, rows, "missing root descriptor");
    let mut rows = input(b"one");
    rows.retain(|r| r.name != "versions");
    reject(ObjectConfigSource::CfLoad, rows, "missing CF version");
    let mut rows = input(b"one");
    rows.push(row(NAME, b"different"));
    reject(ObjectConfigSource::Import, rows, "duplicate");
    let mut rows = input(b"one");
    rows[0].binary.push(0);
    reject(ObjectConfigSource::Import, rows, "trailing");
    assert!(limit(MAX_VALUE).is_ok());
    let mut rows = input(b"one");
    rows[0].binary = vec![0; MAX_VALUE + 1];
    reject(ObjectConfigSource::Import, rows, "inline size");
}

#[test]
fn reuse_checks_the_content_behind_an_existing_id() {
    use std::io::Write as _;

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
fn missing_main_and_block_storage_refuse_before_publication() {
    for table in [REFS, BLOCKS] {
        let path = fixture();
        let mut session = open_for_write(&path).unwrap();
        let rows = if table == REFS {
            let mut refs = session.rows(REFS).unwrap();
            refs.retain(|r| r[0] != Cell::String("main:head".into()));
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
        let reason = if table == REFS {
            "missing main:head"
        } else {
            BLOCKS
        };
        assert!(err.to_string().contains(reason), "{err}");
        assert_eq!(fs::read(data_file(&path)).unwrap(), original);
    }
}
