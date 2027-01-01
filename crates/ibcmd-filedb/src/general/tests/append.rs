use super::fixture;
use crate::{
    Cell::{Binary, Null, Number, String as Text},
    Error, Field, FieldKind, FileDb, IndexDefinition, IndexField, Mutation, ReadLimits, Row,
    TableDefinition, backup_file, blob, data_file,
    general::append::plan,
    index,
    object::Object,
    open_for_write, open_for_write_with_limits,
    pager::Pager,
    test_scratch::TestScratch,
};
use std::{collections::BTreeMap, fs, io::Read, path::Path};

fn field(name: &str, kind: FieldKind, length: u32) -> Field {
    Field {
        name: name.into(),
        kind,
        nullable: kind == FieldKind::Image,
        length,
        precision: 0,
        case_insensitive: false,
    }
}

fn definition(name: &str) -> TableDefinition {
    let by = |name: &str, unique| IndexDefinition {
        name: format!("BY{name}"),
        unique,
        fields: vec![IndexField {
            name: name.into(),
            length: 0,
        }],
    };
    TableDefinition {
        name: name.into(),
        fields: vec![
            field("ID", FieldKind::Binary, 256),
            field("KIND", FieldKind::Numeric, 1),
            field("DATA", FieldKind::Image, 0),
        ],
        indexes: vec![by("KIND", false), by("ID", true)],
    }
}

fn row(id: u32) -> Row {
    let mut key = vec![0x55; 256];
    key[..4].copy_from_slice(&id.wrapping_mul(2_654_435_761).to_be_bytes());
    vec![Binary(key), Number((id % 3).to_string()), Null]
}

fn define(path: &Path, definition: &TableDefinition, rows: &[Row]) {
    open_for_write(path)
        .unwrap()
        .mutate(&[Mutation::Define { definition, rows }])
        .unwrap();
}

fn writable_pager(path: &Path) -> Pager<'static> {
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(data_file(path))
        .unwrap();
    Pager::new(file).unwrap()
}

fn append(path: &Path, table: &str, rows: &[Row]) -> crate::ReplaceReport {
    open_for_write(path)
        .unwrap()
        .mutate(&[Mutation::Append { table, rows }])
        .unwrap()
        .remove(0)
}

// The regular verifier checks the leaf stream against every record. Also
// check every horizontal link, root flag and branch maximum independently.
fn check_levels(data: &[u8], ps: usize, slot: usize) -> usize {
    let le = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    let desc = le((slot + 1) * 4) as usize * ps;
    let width = u16::from_le_bytes(data[desc + 4..desc + 6].try_into().unwrap()) as usize;
    let mut level = vec![(le(desc), None)];
    for depth in 0..=16 {
        let mut children = Vec::new();
        let mut leaves = None;
        for (i, (page, expected)) in level.iter().enumerate() {
            let at = *page as usize * ps;
            let p = &data[at..at + ps];
            assert_eq!(p[0] & 1 != 0, depth == 0);
            let leaf = p[0] & 2 != 0;
            assert_eq!(*leaves.get_or_insert(leaf), leaf);
            assert_eq!(le(at + 4), if i == 0 { u32::MAX } else { level[i - 1].0 });
            assert_eq!(le(at + 8), level.get(i + 1).map_or(u32::MAX, |e| e.0));
            let count = u16::from_le_bytes([p[2], p[3]]) as usize;
            let last = if leaf {
                let mut last = None;
                index::read_leaf(p, width, count, &mut |_| Ok(()), |number, key| {
                    last = Some((number, key.to_vec()));
                    Ok(())
                })
                .unwrap();
                last.unwrap()
            } else {
                for entry in p[12..].chunks_exact(width + 8).take(count) {
                    let record = u32::from_be_bytes(entry[width..width + 4].try_into().unwrap());
                    let child = u32::from_be_bytes(entry[width + 4..].try_into().unwrap());
                    children.push((child, Some((record, entry[..width].to_vec()))));
                }
                children.last().unwrap().1.clone().unwrap()
            };
            if let Some(expected) = expected {
                assert_eq!(&last, expected);
            }
        }
        if children.is_empty() {
            return depth;
        }
        level = children;
    }
    panic!("tree exceeds reader depth");
}

fn indexes(db: &mut FileDb, name: &str) -> Vec<u8> {
    let page = db.table(name).unwrap().index_page;
    Object::open(&mut db.pager, page)
        .unwrap()
        .read_all(&mut db.pager)
        .unwrap()
}

#[test]
fn shuffled_batches_split_multiple_levels_and_match_a_full_rewrite() {
    let path = fixture();
    let def = definition("WIDEKEYS");
    let mut ids: Vec<u32> = (0..5000).collect();
    let mut seed = 39u32;
    for i in (1..ids.len()).rev() {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ids.swap(i, seed as usize % (i + 1));
    }
    let rows: Vec<_> = ids.into_iter().map(row).collect();
    define(&path, &def, &rows[..320]);
    let mut db = FileDb::open(&path).unwrap();
    let ps = db.page_size();
    let original = indexes(&mut db, &def.name);
    let depth = check_levels(&original, ps, 1);
    assert!(depth >= 2);
    drop(db);
    // A duplicate equal to the first branch fence must follow the left
    // child even though the incoming record number is greater.
    let le = |at: usize| u32::from_le_bytes(original[at..at + 4].try_into().unwrap()) as usize;
    let root = le(le(8) * ps) * ps;
    let at = root + 12 + 256;
    let rec = u32::from_be_bytes(original[at..at + 4].try_into().unwrap()) as usize;
    let error = open_for_write(&path)
        .unwrap()
        .mutate(&[Mutation::Append {
            table: &def.name,
            rows: std::slice::from_ref(&rows[rec - 1]),
        }])
        .unwrap_err();
    assert!(matches!(error, Error::Refused(reason) if reason.contains("duplicate")));
    let mut count = 320;
    for batch in rows[320..].chunks(937) {
        let report = append(&path, &def.name, batch);
        assert_eq!(report.rows_before, count);
        count += batch.len();
        assert_eq!(report.rows_after, count);
        let mut db = FileDb::open(&path).unwrap();
        assert_eq!(db.rows(&def.name).unwrap(), rows[..count]);
        assert_eq!(db.verify_table_indexes(&def.name).unwrap(), 2 * count);
        let data = indexes(&mut db, &def.name);
        for slot in 0..2 {
            check_levels(&data, ps, slot);
        }
    }
    let mut db = FileDb::open(&path).unwrap();
    let actual = indexes(&mut db, &def.name);
    assert!(check_levels(&actual, ps, 1) > depth);
    drop(db);
    open_for_write(&path)
        .unwrap()
        .mutate(&[Mutation::Rows {
            table: &def.name,
            rows: &rows,
        }])
        .unwrap();
    let mut db = FileDb::open(&path).unwrap();
    assert_eq!(db.rows(&def.name).unwrap(), rows);
    let expected = indexes(&mut db, &def.name);
    for slot in 0..2 {
        let entries =
            |data: &[u8]| index::read_index_checked(data, ps, slot, None, &mut |_| Ok(())).unwrap();
        assert_eq!(entries(&actual), entries(&expected));
    }
}

#[test]
fn single_insert_keeps_distant_index_pages_in_place() {
    let path = fixture();
    let def = definition("LOCALINSERT");
    let mut rows: Vec<_> = (1..=320).map(row).collect();
    define(&path, &def, &rows);
    let mut db = FileDb::open(&path).unwrap();
    let ps = db.page_size();
    let before = indexes(&mut db, &def.name);
    drop(db);
    // The all-zero leading ID sorts before every original key. A rebuild
    // would shift the boundaries of all subsequent full leaves.
    let first = row(0);
    append(&path, &def.name, std::slice::from_ref(&first));
    rows.push(first);
    let mut db = FileDb::open(&path).unwrap();
    let after = indexes(&mut db, &def.name);
    let changed = before
        .chunks_exact(ps)
        .zip(after.chunks_exact(ps))
        .filter(|(a, b)| a != b)
        .count();
    // At most the two paths, one backlink per split and the descriptors.
    assert!((1..10).contains(&changed));
    assert_eq!(db.rows(&def.name).unwrap(), rows);
    assert_eq!(db.verify_table_indexes(&def.name).unwrap(), rows.len() * 2);
    check_levels(&after, ps, 1);
}

#[test]
fn freed_records_blocks_and_index_pages_are_reused() {
    let path = fixture();
    let def = definition("REUSE");
    let rows: Vec<_> = (0..120)
        .map(|i| {
            let mut value = row(i);
            value[2] = Binary(vec![i as u8; 751]);
            value
        })
        .collect();
    define(&path, &def, &rows);
    open_for_write(&path)
        .unwrap()
        .mutate(&[Mutation::Rows {
            table: &def.name,
            rows: &rows[..1],
        }])
        .unwrap();
    // Native free pages retain the old contents after the link.
    let header = FileDb::open(&path)
        .unwrap()
        .table(&def.name)
        .unwrap()
        .index_page;
    let first_free = {
        let mut pager = writable_pager(&path);
        let object = Object::open(&mut pager, header).unwrap();
        let mut link = [0; 4];
        object.read_at(&mut pager, 0, &mut link).unwrap();
        let first = u32::from_le_bytes(link);
        assert_ne!(first, 0);
        let page = object.pages[first as usize];
        let mut bytes = pager.read_page(page).unwrap();
        bytes[4..].fill(0xa5);
        pager.write_page(page, &bytes).unwrap();
        pager.sync().unwrap();
        first
    };
    for batch in [&rows[1..7], &rows[7..40]] {
        let report = append(&path, &def.name, batch);
        assert_eq!(report.pages_before, report.pages_after);
    }
    let mut db = FileDb::open(&path).unwrap();
    assert_eq!(db.rows(&def.name).unwrap(), rows[..40]);
    assert_eq!(db.verify_table_indexes(&def.name).unwrap(), 80);
    let data = indexes(&mut db, &def.name);
    assert_ne!(&data[..4], &first_free.to_le_bytes());
    let ps = db.page_size();
    let at = first_free as usize * ps;
    // The half-filled leaf has a zeroed gap between entries and keys.
    assert_eq!(data[at] & 2, 2);
    assert_eq!(data[at + ps / 2], 0);
}

#[test]
fn readback_reuses_the_planned_row_and_object_budget() {
    let path = fixture();
    let def = definition("BUDGET");
    define(&path, &def, &[row(1)]);
    let db = FileDb::open(&path).unwrap();
    let table = db.table(&def.name).unwrap().clone();
    let collation = db.collation().unwrap();
    drop(db);
    let mut pager = writable_pager(&path);
    let limits = ReadLimits {
        max_records: 1,
        max_binary_bytes: 0,
        max_object_bytes: 1024 * 1024,
    };
    pager.set_read_budget(Some(crate::read_limits::ReadBudget::new(limits, || Ok(()))));
    let rows = [row(2)];
    let mut batch = plan(&mut pager, &table, &rows, collation).unwrap();
    batch.apply(&mut pager).unwrap();
    let charged = pager.object_bytes();
    batch.verify(&mut pager, &table, &rows, collation).unwrap();
    assert_eq!(pager.object_bytes(), charged);
    assert!(pager.materialize_record(0).is_err());
    pager
        .materialize_object(limits.max_object_bytes - charged)
        .unwrap();
    assert!(pager.materialize_object(1).is_err());
}

#[test]
fn large_value_promotes_fat_and_next_append_does_not_read_old_values() {
    let path = fixture();
    let mut def = definition("LARGEVALUES");
    def.indexes.clear();
    def.fields.push(field("NOTE", FieldKind::Text, 0));
    define(&path, &def, &[]);
    let mut first = row(1);
    first[2] = Binary(vec![0xa5; 60 * 1024 * 1024]);
    first.push(Text("data".repeat(130)));
    append(&path, &def.name, std::slice::from_ref(&first));
    let mut second = row(2);
    second[2] = Binary(vec![0xab; 16384]);
    second.push(Text(String::new()));
    let limits = ReadLimits {
        max_records: 100_000,
        max_binary_bytes: 8 * 1024 * 1024,
        max_object_bytes: 32 * 1024 * 1024,
    };
    open_for_write_with_limits(&path, limits, || Ok(()), &mut |_| Ok(()))
        .unwrap()
        .mutate(&[Mutation::Append {
            table: &def.name,
            rows: std::slice::from_ref(&second),
        }])
        .unwrap();
    let mut db = FileDb::open(&path).unwrap();
    assert_eq!(db.rows(&def.name).unwrap(), [first, second]);
}

#[test]
fn unique_conflict_rejects_the_session_and_success_shares_one_backup() {
    let path = fixture();
    let a = definition("FIRSTTABLE");
    let b = definition("SECONDTABLE");
    define(&path, &a, &[row(1)]);
    define(&path, &b, &[row(2)]);
    let original = fs::read(data_file(&path)).unwrap();
    let backup = fs::read(backup_file(&path)).unwrap();
    let replacement = [row(5)];
    let replace = Mutation::Rows {
        table: &a.name,
        rows: &replacement,
    };
    for batch in [[row(3), row(2)], [row(3), row(3)]] {
        let error = open_for_write(&path)
            .unwrap()
            .mutate(&[
                replace,
                Mutation::Append {
                    table: &b.name,
                    rows: &batch,
                },
            ])
            .unwrap_err();
        assert!(matches!(error, Error::Refused(reason) if reason.contains("duplicate")));
        assert_eq!(fs::read(data_file(&path)).unwrap(), original);
        assert_eq!(fs::read(backup_file(&path)).unwrap(), backup);
    }
    let batch = [row(3)];
    let mutations = [
        replace,
        Mutation::Append {
            table: &b.name,
            rows: &batch,
        },
    ];
    let mut checks = 0;
    open_for_write(&path)
        .unwrap()
        .mutate_guarded(&mutations, |_| {
            checks += 1;
            if checks == 2 {
                return Err(Error::Refused("stop before publication".into()));
            }
            Ok(())
        })
        .unwrap_err();
    assert_eq!(checks, 2);
    assert_eq!(fs::read(data_file(&path)).unwrap(), original);
    assert_eq!(fs::read(backup_file(&path)).unwrap(), backup);
    open_for_write(&path).unwrap().mutate(&mutations).unwrap();
    assert_eq!(fs::read(backup_file(&path)).unwrap(), original);
    let mut db = FileDb::open(&path).unwrap();
    assert_eq!(db.rows(&a.name).unwrap(), replacement);
    assert_eq!(db.rows(&b.name).unwrap(), [row(2), row(3)]);
    assert_eq!(db.verify_table_indexes(&b.name).unwrap(), 4);
}

#[test]
fn copy_rejects_a_self_consistent_plan_with_wrong_values_or_index_routes() {
    let path = fixture();
    let mut def = definition("READBACK");
    def.fields.push(field("ALT", FieldKind::Binary, 256));
    let with_alt = |id| {
        let mut value = row(id);
        value.push(Binary(vec![0xff; 256]));
        value
    };
    let initial: Vec<_> = (1..=320).map(with_alt).collect();
    define(&path, &def, &initial);
    let original = fs::read(data_file(&path)).unwrap();
    let backup = fs::read(backup_file(&path)).unwrap();
    let mut incoming = with_alt(0);
    incoming[2] = Binary(vec![0x5a; 500]);
    let table = def.name.as_str();
    let rows = std::slice::from_ref(&incoming);
    for fault in ["record", "blob", "index"] {
        let session = open_for_write(&path).unwrap();
        let mut schema = session.tables[table].clone();
        let mut planned = incoming.clone();
        // Every dirty page will match its plan. Only the logical checks
        // against the requested row and the original schema can fail.
        match fault {
            "record" => planned[1] = Number("2".into()),
            "blob" => planned[2] = Binary(vec![0x5b; 500]),
            // Route the last index right instead of left, keeping the
            // same width and leaving all record bytes correct.
            _ => schema.indexes[1].fields[0].name = "ALT".into(),
        }
        let bad = plan(
            &mut session.pager(&session.file).unwrap(),
            &schema,
            &[planned],
            session.collation,
        )
        .unwrap();
        let work = session.path.with_file_name(format!("bad-{fault}"));
        let mut copy = session.paths.create_new(&work, true).unwrap();
        session.initialize_copy(&mut copy).unwrap();
        let error = session
            .write_mutation_copy(
                &[Mutation::Append { table, rows }],
                BTreeMap::from([(table, bad)]),
                &mut copy,
                &backup_file(&path),
                None,
                None,
            )
            .unwrap_err();
        assert!(matches!(error, Error::Corrupt(reason) if reason.contains(fault)));
    }
    assert_eq!(fs::read(data_file(&path)).unwrap(), original);
    assert_eq!(fs::read(backup_file(&path)).unwrap(), backup);
}

#[test]
fn unknown_leaf_packing_is_refused_before_publication() {
    let path = fixture();
    let def = definition("BADLEAF");
    define(&path, &def, &[]);
    let header = FileDb::open(&path)
        .unwrap()
        .table(&def.name)
        .unwrap()
        .index_page;
    let file = data_file(&path);
    {
        let mut pager = Pager::new(
            fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&file)
                .unwrap(),
        )
        .unwrap();
        let object = Object::open(&mut pager, header).unwrap();
        let page = object.pages[2];
        let mut leaf = pager.read_page(page).unwrap();
        leaf[14] = 0;
        pager.write_page(page, &leaf).unwrap();
        pager.sync().unwrap();
    }
    let before = fs::read(&file).unwrap();
    let error = open_for_write(&path)
        .unwrap()
        .mutate(&[Mutation::Append {
            table: &def.name,
            rows: &[row(1)],
        }])
        .unwrap_err();
    assert!(error.to_string().contains("leaf packing"));
    assert_eq!(fs::read(file).unwrap(), before);
}

fn native_fixture(locale: &str) -> TestScratch {
    let path = fixture();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../src/resources/file-infobase/{locale}-854-empty.1CD.gz"
    ));
    let mut image = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(source).unwrap())
        .read_to_end(&mut image)
        .unwrap();
    fs::write(data_file(&path), image).unwrap();
    path
}

fn storage_row(id: u32, len: usize) -> Row {
    let mut key = vec![0; 20];
    key[..4].copy_from_slice(&id.to_be_bytes());
    vec![
        Binary(key),
        Number("1".into()),
        Number(len.to_string()),
        Number(len.to_string()),
        Binary(vec![0xa5; len]),
    ]
}

#[test]
fn native_leaves_split_and_the_next_append_routes_through_both_roots() {
    let path = native_fixture("ru");
    let table = "METADATABLOBSTORAGE";
    let mut expected = FileDb::open(&path).unwrap().rows(table).unwrap();
    let batch: Vec<_> = (0..600).map(|i| storage_row(2 * i, blob::DATA)).collect();
    append(&path, table, &batch);
    expected.extend(batch);
    // The odd ID sorts inside a leaf. The repeated type sorts by record.
    let extra = storage_row(1, 0);
    append(&path, table, std::slice::from_ref(&extra));
    expected.push(extra);
    let mut db = FileDb::open(&path).unwrap();
    assert_eq!(db.rows(table).unwrap(), expected);
    assert_eq!(db.verify_table_indexes(table).unwrap(), 2 * expected.len());
    let data = indexes(&mut db, table);
    for slot in 0..2 {
        assert!(check_levels(&data, db.page_size(), slot) > 0);
    }
}

#[test]
fn native_blob_ends_on_a_full_fat_page_then_grows_by_two_whole_blocks() {
    let path = native_fixture("en");
    let table = "METADATABLOBSTORAGE";
    let mut db = FileDb::open(&path).unwrap();
    let ps = db.page_size();
    let header = db.table(table).unwrap().blob_page;
    let original = db.rows(table).unwrap();
    let old = Object::open(&mut db.pager, header).unwrap();
    let mut free = [0; 4];
    old.read_at(&mut db.pager, 0, &mut free).unwrap();
    assert_eq!(free, [0; 4]);
    let boundary = 2 * (ps / 4) * ps;
    let blocks = (boundary - old.len as usize) / blob::BLOCK;
    drop(db);
    let first = storage_row(0, blocks * blob::DATA);
    append(&path, table, std::slice::from_ref(&first));
    let word = |p: &[u8], at: usize| u32::from_le_bytes(p[at..at + 4].try_into().unwrap());
    let mut db = FileDb::open(&path).unwrap();
    let full = db.pager.read_page(header).unwrap();
    assert_eq!(
        Object::open(&mut db.pager, header).unwrap().len,
        boundary as u64
    );
    assert_eq!(word(&full, 28), word(&full, 24) + 1);
    assert_eq!(word(&full, 32), 0);
    // Two adjacent FAT pages form one run, as in the native measurements.
    assert_eq!(word(&full, 12), 1);
    drop(db);
    let second = storage_row(1, 2 * blob::DATA);
    append(&path, table, std::slice::from_ref(&second));
    let mut db = FileDb::open(&path).unwrap();
    let grown = db.pager.read_page(header).unwrap();
    assert_eq!(&grown[24..32], &full[24..32]);
    assert!(word(&grown, 32) > word(&grown, 28) + 1);
    assert_eq!(word(&grown, 12), 2);
    let object = Object::open(&mut db.pager, header).unwrap();
    assert_eq!(object.len as usize, boundary + 2 * blob::BLOCK);
    assert_eq!(&db.rows(table).unwrap()[original.len()..], &[first, second]);
    drop(db);

    // Earlier versions of this writer stored the FAT page count: still accepted.
    {
        let mut pager = Pager::new(
            fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(data_file(&path))
                .unwrap(),
        )
        .unwrap();
        let mut page = pager.read_page(header).unwrap();
        page[12..16].copy_from_slice(&3u32.to_le_bytes());
        pager.write_page(header, &page).unwrap();
        crate::object::patch::Patch::open(&mut pager, header).unwrap();

        // An unknown word blocks a patch but is replaced by a full rewrite.
        page[12..16].copy_from_slice(&7u32.to_le_bytes());
        pager.write_page(header, &page).unwrap();
        let Err(error) = crate::object::patch::Patch::open(&mut pager, header) else {
            panic!("patch accepted an unknown allocation word");
        };
        assert!(error.to_string().contains(&format!(
            "object header {header}: allocation word 7, expected 2 runs or 3 FAT pages"
        )));
        pager.sync().unwrap();
    }

    // Replacement retains the allocation even when fewer blocks are live.
    open_for_write(&path)
        .unwrap()
        .mutate(&[Mutation::Rows {
            table,
            rows: &original,
        }])
        .unwrap();
    let file = data_file(&path);
    {
        let mut pager = Pager::new(
            fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&file)
                .unwrap(),
        )
        .unwrap();
        let rewritten = pager.read_page(header).unwrap();
        assert_eq!(word(&rewritten, 12), 2);
        let last = word(&rewritten, 32);
        let mut fat = pager.read_page(last).unwrap();
        assert_eq!(word(&fat, 4), 0);
        fat[4..8].copy_from_slice(&header.to_le_bytes());
        pager.write_page(last, &fat).unwrap();
        pager.sync().unwrap();
    }
    let before = fs::read(&file).unwrap();
    let incoming = [storage_row(2, blob::DATA)];
    for mutation in [
        Mutation::Append {
            table,
            rows: &incoming,
        },
        Mutation::Rows {
            table,
            rows: &original,
        },
    ] {
        let error = open_for_write(&path)
            .unwrap()
            .mutate(&[mutation])
            .unwrap_err();
        assert!(error.to_string().contains("FAT tail"));
        assert_eq!(fs::read(&file).unwrap(), before);
    }
}

#[test]
fn native_compact_leaves_and_reference_keys_in_both_locales() {
    for locale in ["en", "ru"] {
        let path = native_fixture(locale);
        let table = "METADATABLOBSTORAGE";
        let mut db = FileDb::open(&path).unwrap();
        let refs = "METADATAGENERATIONREFS";
        assert_eq!(db.verify_table_indexes(refs).unwrap(), 4);
        let mut expected = db.rows(table).unwrap();
        let mut pointers = db.rows(refs).unwrap();
        let key = Text("main:head".into());
        let head = pointers.iter_mut().find(|r| r[0] == key).unwrap();
        head[1] = Binary(vec![0; 20]);
        drop(db);
        let incoming = vec![
            Binary(vec![0; 20]),
            Number("1".into()),
            Number("3".into()),
            Number("3".into()),
            Binary(vec![1, 2, 3]),
        ];
        open_for_write(&path)
            .unwrap()
            .mutate(&[
                Mutation::Append {
                    table,
                    rows: std::slice::from_ref(&incoming),
                },
                Mutation::Rows {
                    table: refs,
                    rows: &pointers,
                },
            ])
            .unwrap();
        expected.push(incoming);
        let mut db = FileDb::open(&path).unwrap();
        assert_eq!(db.rows(refs).unwrap(), pointers);
        assert_eq!(db.verify_table_indexes(refs).unwrap(), 4);
        assert_eq!(db.rows(table).unwrap(), expected);
        assert_eq!(db.verify_table_indexes(table).unwrap(), 2 * expected.len());
    }
}
