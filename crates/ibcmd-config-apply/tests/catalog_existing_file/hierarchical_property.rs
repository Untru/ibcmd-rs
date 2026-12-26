//! A retained hierarchy is outside the flat Catalog LevelCount transition.
use super::*;
use ibcmd_platform_spec::platform;
use ibcmd_restructure_engine::restructure::caches::facts::ObjectFacts;

fn check_levels(db: &mut FileDb, table: &str, owner: &str, levels: i64) {
    let rows = db.config_rows(table).unwrap();
    let row = rows.iter().find(|row| row.file_name == owner).unwrap();
    let bytes = ibcmd_restructure::names::inflate(&row.binary).unwrap();
    let descriptor = ibcmd_restructure::brace::parse_row_strict(&bytes).unwrap();
    let facts = ObjectFacts::parse("Catalog", &descriptor).unwrap();
    assert_eq!(facts.uuid, owner);
    assert_eq!(facts.number("Hierarchical").unwrap(), 1);
    assert_eq!(facts.number("LimitLevelCount").unwrap(), 0);
    assert_eq!(facts.number("LevelCount").unwrap(), levels);
}

fn populate_hierarchy(path: &Path, table: &str) -> Vec<ibcmd_filedb::Row> {
    let fields = FileDb::open(path)
        .unwrap()
        .table(table)
        .unwrap()
        .fields
        .clone();
    for name in ["_PARENTIDRREF", "_FOLDER"] {
        assert!(fields.iter().any(|field| field.name == name), "{name}");
    }
    let folder = [4; 16];
    let rows = [
        (folder, [0; 16], false, "G00000001", "Group"),
        ([5; 16], folder, true, "I00000001", "Child"),
    ]
    .into_iter()
    .map(|(id, parent, is_item, code, description)| {
        fields
            .iter()
            .map(|field| match field.name.as_str() {
                "_IDRREF" => Cell::Binary(id.to_vec()),
                "_VERSION" => Cell::RowVersion(id),
                "_MARKED" => Cell::Bool(false),
                "_PREDEFINEDID" => Cell::Binary(vec![0; 16]),
                "_PARENTIDRREF" => Cell::Binary(parent.to_vec()),
                // The stored marker is false for folders and true for items.
                "_FOLDER" => Cell::Bool(is_item),
                "_CODE" => Cell::String(code.into()),
                "_DESCRIPTION" => Cell::String(description.into()),
                other => panic!("unexpected hierarchical Catalog field {other}"),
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

#[test]
fn hierarchical_level_count_refusal_preserves_tree_stage_and_backup() {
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
        let scratch = fixture();
        let path = &scratch.0;
        let apply =
            || file_apply::apply_with_target(path, Some(profile), None, structural, Some(target));
        let xml = fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/1c-fixtures/coverage")
                .join(build)
                .join("combined/native/Catalogs/CovHierarchical_true.xml"),
        )
        .unwrap()
        .replace("CovHierarchical_true", "CovTemplate");
        let edited = xml.replacen(
            "<LevelCount>2</LevelCount>",
            "<LevelCount>3</LevelCount>",
            1,
        );
        let owner = stage_catalog_xml(path, profile, xml, None, false);
        apply().unwrap_or_else(|err| panic!("{build} first apply: {err:#}"));
        let registry = names(&mut FileDb::open(path).unwrap());
        let reference = registry.number_of(&owner, "Reference").unwrap();
        let table = format!("_Reference{reference}");
        let rows = populate_hierarchy(path, &table);
        assert_eq!(stage_catalog_xml(path, profile, edited, None, false), owner);

        let mut db = FileDb::open(path).unwrap();
        check_levels(&mut db, "CONFIG", &owner, 2);
        check_levels(&mut db, "CONFIGSAVE", &owner, 3);
        let pending = db.config_rows("CONFIGSAVE").unwrap();
        assert_eq!(db.rows(&table).unwrap(), rows);
        db.verify_table_indexes(&table).unwrap();
        drop(db);

        let image = path.join("1Cv8.1CD");
        let backup = ibcmd_filedb::backup_file(path);
        let before = fs::read(&image).unwrap();
        let prior = fs::read(&backup).unwrap();
        let error = apply().unwrap_err();
        assert_eq!(
            error.root_cause().to_string(),
            "unmeasured File Catalog layout for LevelCount",
            "{build}: {error:#}"
        );
        assert_eq!(fs::read(&image).unwrap(), before);
        assert_eq!(fs::read(&backup).unwrap(), prior);

        let mut reopened = FileDb::open(path).unwrap();
        assert_eq!(reopened.config_rows("CONFIGSAVE").unwrap(), pending);
        check_levels(&mut reopened, "CONFIG", &owner, 2);
        assert_eq!(reopened.rows(&table).unwrap(), rows);
        reopened.verify_table_indexes(&table).unwrap();
    }
}
