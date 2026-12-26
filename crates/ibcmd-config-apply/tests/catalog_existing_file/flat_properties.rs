//! The flat Coverage catalog is staged in full, with no synthetic attributes.
use super::*;
use ibcmd_platform_spec::platform;
use ibcmd_restructure_engine::restructure::caches::facts::ObjectFacts;

#[test]
fn code_length_widens_existing_codes() {
    check_edit(11, 2, None);
}

#[test]
fn level_count_preserves_flat_storage() {
    check_edit(9, 3, None);
}

#[test]
fn mixed_property_change_keeps_pending_image() {
    check_edit(11, 3, Some("isolated property edit"));
}

#[test]
fn narrowing_refuses_to_truncate_boundary_codes() {
    check_edit(8, 2, Some("unsupported File Catalog CodeLength transition"));
}

#[test]
fn decreasing_level_count_keeps_pending_image() {
    check_edit(9, 1, Some("unsupported File Catalog LevelCount transition"));
}

#[test]
fn inherited_ru_allocation_mismatch_preserves_database_stage_and_backup() {
    check_fixture_edit(
        legacy_ru_fixture,
        11,
        2,
        Some("table=STTSettings, DBSchema=1, DBNames=45"),
    );
}

#[test]
fn ru_seed_keeps_system_allocations_across_first_apply_and_widening() {
    check_fixture_edit(ru_fixture, 11, 2, None);
}

fn ru_fixture() -> Scratch {
    use ibcmd_restructure::brace::NIL_UUID;

    let path = std::env::temp_dir().join(format!("ibcmd-catalog-ru-{}", Uuid::new_v4()));
    fs::create_dir(&path).unwrap();
    let scratch = Scratch(path);
    let seed = include_bytes!("../../../../tests/fixtures/file-infobase/ru-empty.1CD.gz");
    std::io::copy(
        &mut flate2::read::GzDecoder::new(&seed[..]),
        &mut fs::File::create_new(scratch.0.join("1Cv8.1CD")).unwrap(),
    )
    .unwrap();

    let original = names(&mut FileDb::open(&scratch.0).unwrap());
    assert_eq!(original.number_of(NIL_UUID, "STTSettings"), Some(1));
    scratch
}

fn legacy_ru_fixture() -> Scratch {
    use ibcmd_restructure::service_cache::DB_NAMES;

    let scratch = ru_fixture();
    // The old File creator replaced this seed's ledger with the shared
    // creation ledger before the first apply. Keep the original DBSchema.
    let mut session = open_for_write(&scratch.0).unwrap();
    let mut params = session.config_rows("PARAMS").unwrap();
    let ledger = params
        .iter_mut()
        .find(|row| row.file_name.eq_ignore_ascii_case(DB_NAMES))
        .unwrap();
    let shared = include_bytes!("../../../../docs/apply/evidence/native-create-8.3.27/DBNames.txt");
    ledger.binary = deflate(shared).unwrap();
    ledger.data_size = ledger.binary.len() as u64;
    session.replace("PARAMS", &params).unwrap();
    scratch
}

pub(super) fn properties(db: &mut FileDb, table: &str, owner: &str) -> (i64, i64) {
    let rows = db.config_rows(table).unwrap();
    let row = rows.iter().find(|row| row.file_name == owner).unwrap();
    let bytes = ibcmd_restructure::names::inflate(&row.binary).unwrap();
    let actual = ObjectFacts::parse(
        "Catalog",
        &ibcmd_restructure::brace::parse_row_strict(&bytes).unwrap(),
    )
    .unwrap();
    assert_eq!(actual.uuid, owner);
    assert_eq!(actual.number("Hierarchical").unwrap(), 0);
    assert_eq!(actual.number("LimitLevelCount").unwrap(), 0);
    (
        actual.number("CodeLength").unwrap(),
        actual.number("LevelCount").unwrap(),
    )
}

pub(super) fn populate(path: &Path, table: &str) -> Vec<ibcmd_filedb::Row> {
    let fields = FileDb::open(path)
        .unwrap()
        .table(table)
        .unwrap()
        .fields
        .clone();
    let rows = ["X00000001", "X00000002"]
        .into_iter()
        .enumerate()
        .map(|(n, code)| {
            fields
                .iter()
                .map(|field| match field.name.as_str() {
                    "_IDRREF" => Cell::Binary(vec![4 + n as u8; 16]),
                    "_VERSION" => Cell::RowVersion([8 + n as u8; 16]),
                    "_MARKED" => Cell::Bool(false),
                    "_PREDEFINEDID" => Cell::Binary(vec![0; 16]),
                    "_CODE" => Cell::String(code.into()),
                    "_DESCRIPTION" => Cell::String(format!("marker-{n}")),
                    other => panic!("unexpected flat Catalog field {other}"),
                })
                .collect()
        })
        .collect::<Vec<ibcmd_filedb::Row>>();
    open_for_write(path)
        .unwrap()
        .mutate(&[Mutation::Rows { table, rows: &rows }])
        .unwrap();
    rows
}

fn check_service_epoch(before: &[ConfigRow], after: &[ConfigRow]) {
    use ibcmd_restructure::service_cache::{CACHE_ORDER, DB_NAMES, DB_NAMES_VERSION, SI_VERSIONS};
    use std::collections::BTreeSet;

    // The small fixture stores each Params value in a single part.
    fn param<'a>(rows: &'a [ConfigRow], name: &str) -> &'a ConfigRow {
        let mut parts = rows
            .iter()
            .filter(|row| row.file_name.eq_ignore_ascii_case(name));
        let row = parts
            .next()
            .unwrap_or_else(|| panic!("missing Params.{name}"));
        assert!(row.part_no == 0 && parts.next().is_none(), "{name}");
        assert_eq!(row.binary.len() as u64, row.data_size, "{name}");
        row
    }

    let versions = |params: &[ConfigRow]| {
        let bytes = &param(params, SI_VERSIONS).binary;
        ibcmd_restructure_engine::si::validate_cache_versions(bytes).unwrap();
        let map = ibcmd_restructure::brace::parse_row_strict(bytes).unwrap();
        map.as_list().unwrap()[2..]
            .chunks_exact(2)
            .map(|pair| Uuid::parse_str(pair[1].as_atom().unwrap()).unwrap())
            .collect::<BTreeSet<_>>()
    };
    let prior = versions(before);
    let published = versions(after);
    assert_eq!(published.len(), CACHE_ORDER.len());
    assert!(published.is_disjoint(&prior), "old service version reused");

    for name in CACHE_ORDER {
        // Publication may retimestamp the unchanged SI bodies.
        assert_eq!(
            param(before, name).binary,
            param(after, name).binary,
            "{name}"
        );
    }
    for name in [DB_NAMES, DB_NAMES_VERSION] {
        assert_eq!(param(before, name), param(after, name), "{name}");
    }
}

fn check_edit(length: u32, levels: i64, refusal: Option<&str>) {
    check_fixture_edit(fixture, length, levels, refusal);
}

fn check_fixture_edit(
    make_fixture: fn() -> Scratch,
    length: u32,
    levels: i64,
    refusal: Option<&str>,
) {
    use BootstrapProfile::{Platform83, Platform85};
    for (build, profile, structural) in [
        (
            "8.3.27.2214",
            Platform83,
            Some(ExistingStructuralBuild::Platform83_2214),
        ),
        ("8.5.1.1150", Platform85, None),
        (
            "8.5.1.1529",
            Platform85,
            Some(ExistingStructuralBuild::Platform85_1529),
        ),
    ] {
        let target = platform::parse(build).unwrap();
        let scratch = make_fixture();
        let path = &scratch.0;
        let apply =
            || file_apply::apply_with_target(path, Some(profile), None, structural, Some(target));
        let xml = fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/1c-fixtures/coverage")
                .join(build)
                .join("combined/native/Catalogs/CovTemplate.xml"),
        )
        .unwrap();
        let edited = xml
            .replace(
                "<CodeLength>9</CodeLength>",
                &format!("<CodeLength>{length}</CodeLength>"),
            )
            .replace(
                "<LevelCount>2</LevelCount>",
                &format!("<LevelCount>{levels}</LevelCount>"),
            );
        let owner = stage_catalog_xml(path, profile, xml, None, false);
        let seed = names(&mut FileDb::open(path).unwrap());
        let initial = seed.structural_allocation_ledger().unwrap();
        assert_eq!(seed.number_of(&owner, "Reference"), None);

        let first = apply().unwrap_or_else(|err| panic!("{build} first apply: {err:#}"));
        let registry = names(&mut FileDb::open(path).unwrap());
        let published = registry.structural_allocation_ledger().unwrap();
        for (number, entry) in initial {
            assert_eq!(published.get(&number), Some(&entry), "{build}: {entry:?}");
        }
        let reference = registry.number_of(&owner, "Reference").unwrap();
        let table = format!("_Reference{reference}");
        let rows = populate(path, &table);
        assert_eq!(stage_catalog_xml(path, profile, edited, None, false), owner);

        let mut db = FileDb::open(path).unwrap();
        assert_eq!(properties(&mut db, "CONFIG", &owner), (9, 2));
        assert_eq!(
            properties(&mut db, "CONFIGSAVE", &owner),
            (i64::from(length), levels)
        );
        assert_eq!(db.rows(&table).unwrap(), rows);
        db.verify_table_indexes(&table).unwrap();
        let pending = db.config_rows("CONFIGSAVE").unwrap();
        let params = db.config_rows("PARAMS").unwrap();
        let mut expected = db.table(&table).unwrap().clone();
        drop(db);

        let image = path.join("1Cv8.1CD");
        let before = fs::read(&image).unwrap();
        let backup = ibcmd_filedb::backup_file(path);
        let prior = fs::read(&backup).unwrap();
        let check_refusal = |error: anyhow::Error, reason: &str| {
            assert!(
                format!("{error:#}").contains(reason),
                "{build} {length}/{levels}: {error:#}"
            );
            assert_eq!(fs::read(&image).unwrap(), before);
            assert_eq!(fs::read(&backup).unwrap(), prior);
            let mut reopened = FileDb::open(path).unwrap();
            assert_eq!(reopened.config_rows("CONFIGSAVE").unwrap(), pending);
        };
        if let Some(reason) = refusal {
            check_refusal(apply().unwrap_err(), reason);
            continue;
        }
        // The stored dialect alone must not authorize either edit. Retry the
        // exact same pending generation once its build is known.
        check_refusal(
            file_apply::apply_with_target(path, Some(profile), None, None, None).unwrap_err(),
            "exact",
        );
        let code = expected
            .fields
            .iter_mut()
            .find(|f| f.name == "_CODE")
            .unwrap();
        assert_eq!((code.kind, code.length), (FieldKind::VarString, 9));
        code.length = length;
        let key = expected
            .indexes
            .iter_mut()
            .find(|idx| {
                idx.unique
                    && idx
                        .fields
                        .iter()
                        .map(|f| f.name.as_str())
                        .eq(["_CODE", "_IDRREF"])
            })
            .expect("full code and reference index");
        assert_eq!(key.fields[0].length, 9);
        key.fields[0].length = length;

        let applied = apply().unwrap_or_else(|err| panic!("{build} {length}/{levels}: {err:#}"));
        assert!(!applied.nothing_to_apply);
        assert!(applied.generation.is_some());
        assert_ne!(applied.generation, first.generation);
        assert_eq!(applied.restructured_tables, usize::from(length != 9));
        assert_eq!(fs::read(&backup).unwrap(), before);
        let mut db = FileDb::open(path).unwrap();
        assert_eq!(
            properties(&mut db, "CONFIG", &owner),
            (i64::from(length), levels)
        );
        assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
        assert_eq!(names(&mut db), registry);
        check_service_epoch(&params, &db.config_rows("PARAMS").unwrap());
        let actual = db.table(&table).unwrap();
        assert_eq!(actual.fields, expected.fields);
        assert_eq!(actual.indexes, expected.indexes);
        db.verify_table_indexes(&table).unwrap();
        let mut expected_rows = rows;
        if length != 9 {
            // A rebuilt File table regenerates both eight-byte halves of the
            // counter. An unchanged layout must preserve the original bytes.
            let slot = expected
                .fields
                .iter()
                .position(|field| field.kind == FieldKind::RowVersion)
                .unwrap();
            for (ordinal, row) in expected_rows.iter_mut().enumerate() {
                let mut version = [0; 16];
                for half in version.chunks_exact_mut(8) {
                    half[..4].copy_from_slice(&1u32.to_le_bytes());
                    half[4..].copy_from_slice(&(ordinal as u32).to_le_bytes());
                }
                row[slot] = Cell::RowVersion(version);
            }
        }
        assert_eq!(db.rows(&table).unwrap(), expected_rows);
        drop(db);
        let published = fs::read(&image).unwrap();
        let repeat = apply().unwrap();
        assert!(repeat.nothing_to_apply);
        assert_eq!(repeat.generation, applied.generation);
        assert_eq!(fs::read(&image).unwrap(), published);
        assert_eq!(fs::read(&backup).unwrap(), before);
    }
}
