use std::{
    fs,
    io::Read,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use ibcmd_config_apply::{
    file_apply::apply_with_structural_build,
    portable::ExistingStructuralBuild,
    restructure::bootstrap::BootstrapProfile,
    snapshot::{ActiveConfiguration, StoredTimestamp, file},
};
use ibcmd_filedb::{Cell, ConfigRow, FileDb, Timestamp, open_for_write};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    names::DbNames,
    service_cache::{CACHE_C77BC206, DB_NAMES, rows},
};
use ibcmd_restructure_engine::{
    restructure::caches::{
        help_props::HelpProps, names_tables::NamesTables, type_index::TypeIndex,
        xdto_types::XdtoModel,
    },
    si,
};
use sha2::{Digest, Sha256};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch() -> Scratch {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "ibcmd-file-snapshot-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).unwrap();
    Scratch(path)
}

fn fixture(name: &str) -> Scratch {
    let scratch = scratch();
    let input = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../tests/fixtures/file-infobase/{name}.1CD.gz"));
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(input).unwrap())
        .read_to_end(&mut bytes)
        .unwrap();
    fs::write(scratch.0.join("1Cv8.1CD"), bytes).unwrap();
    scratch
}

fn check_first_empty_exchange_node(
    profile: BootstrapProfile,
    build: ExistingStructuralBuild,
    fixture_version: &str,
    expected_stage: &str,
    expected_applied: &str,
) {
    let fixture_root = PathBuf::from(
        std::env::var_os("IBCMD_TEST_EMPTY_EXCHANGE_ORACLE")
            .expect("point IBCMD_TEST_EMPTY_EXCHANGE_ORACLE to the checked first-exchange corpus"),
    )
    .join(fixture_version)
    .join("one-empty");
    let staged = fixture_root.join("staged.1CD");
    let applied = fixture_root.join("applied.1CD");
    assert_eq!(
        format!("{:x}", Sha256::digest(fs::read(staged).unwrap())),
        expected_stage
    );
    assert_eq!(
        format!("{:x}", Sha256::digest(fs::read(&applied).unwrap())),
        expected_applied
    );
    let input = PathBuf::from(
        std::env::var_os("IBCMD_TEST_EMPTY_EXCHANGE_INPUT")
            .expect("provide the freshly staged own ExchangePlan/Language projection"),
    );
    let bytes = fs::read(input).unwrap();
    let scratch = scratch();
    let database = scratch.0.join("1Cv8.1CD");
    fs::write(&database, &bytes).unwrap();
    let backup = ibcmd_filedb::backup_file(&scratch.0);
    let mut baseline = FileDb::open(&database).unwrap();
    assert!(baseline.config_rows("CONFIG").unwrap().is_empty());
    assert!(!baseline.config_rows("CONFIGSAVE").unwrap().is_empty());
    assert!(baseline.table("_Node53").is_none());
    let baseline_tables = baseline
        .tables()
        .map(|table| table.name.clone())
        .collect::<std::collections::BTreeSet<_>>();
    drop(baseline);

    let refusal = apply_with_structural_build(&scratch.0, Some(profile), None, None).unwrap_err();
    assert!(format!("{refusal:#}").contains("schema/service generation for ExchangePlan"));
    assert_eq!(fs::read(&database).unwrap(), bytes);
    assert!(!backup.exists());

    let report = apply_with_structural_build(&scratch.0, Some(profile), None, Some(build))
        .unwrap_or_else(|error| {
            assert_eq!(fs::read(&database).unwrap(), bytes);
            assert!(!backup.exists());
            panic!("first ExchangePlan publication refused before writing: {error:#}");
        });
    assert!(!report.nothing_to_apply && report.created_tables == 1);
    assert_eq!(fs::read(&backup).unwrap(), bytes);

    let mut expected = FileDb::open(&applied).unwrap();
    let mut actual = FileDb::open(&database).unwrap();
    let node = "_Node53";
    let native_table = expected.table(node).unwrap();
    let actual_table = actual.table(node).unwrap();
    let actual_tables = actual
        .tables()
        .map(|table| table.name.clone())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        actual_tables
            .difference(&baseline_tables)
            .collect::<Vec<_>>(),
        vec![&actual_table.name]
    );
    assert!(baseline_tables.is_subset(&actual_tables));
    assert_eq!(actual_table.fields, native_table.fields);
    assert_eq!(actual_table.indexes, native_table.indexes);
    let expected_rows = expected.rows(node).unwrap();
    let actual_rows = actual.rows(node).unwrap();
    let [native] = expected_rows.as_slice() else {
        panic!("expected one native current node");
    };
    let [row] = actual_rows.as_slice() else {
        panic!("expected one published current node");
    };
    assert_eq!(row.len(), 9);
    assert_eq!(row[1..8], native[1..8]);
    let Cell::Binary(reference) = &row[0] else {
        panic!("expected stored current node reference");
    };
    assert!(reference.len() == 16 && reference.iter().any(|byte| *byte != 0));
    assert_ne!(row[0], native[0], "current node requires a new identity");
    assert_ne!(
        row[0], row[7],
        "physical reference must differ from ThisNode"
    );
    assert!(matches!(&row[8], Cell::DateTime(time) if time.0 != [0; 7]));
    assert_ne!(
        row[8], native[8],
        "current node requires the publication clock"
    );
    assert_eq!(actual.verify_table_indexes(node).unwrap(), 4);
    assert_eq!(expected.verify_table_indexes(node).unwrap(), 4);
    check_exchange_services(&mut actual, &mut expected);
    assert!(!actual.config_rows("CONFIG").unwrap().is_empty());
    assert!(actual.config_rows("CONFIGSAVE").unwrap().is_empty());
    drop(actual);

    let before_repeat = fs::read(&database).unwrap();
    let repeated =
        apply_with_structural_build(&scratch.0, Some(profile), None, Some(build)).unwrap();
    assert!(repeated.nothing_to_apply);
    assert_eq!(fs::read(database).unwrap(), before_repeat);
    assert_eq!(fs::read(backup).unwrap(), bytes);
}

fn check_exchange_services(actual: &mut FileDb, oracle: &mut FileDb) {
    const OWNER: &str = "669b0d42-64bf-5bb6-ae8c-98636030efc1";
    let read = |database: &mut FileDb| {
        database
            .config_rows("PARAMS")
            .unwrap()
            .into_iter()
            .map(|row| (row.file_name.to_lowercase(), row))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let actual = read(actual);
    let oracle = read(oracle);
    for service in [
        rows::TYPE_INDEX,
        rows::NAMES_TABLES,
        rows::HELP_PROPS,
        rows::XDTO,
        rows::REGISTRY,
        CACHE_C77BC206,
        DB_NAMES,
    ] {
        let key = service.to_lowercase();
        assert_eq!(actual[&key].part_no, 0);
        assert_eq!(oracle[&key].part_no, 0);
        let observed = inflate_complete_row(&actual[&key].binary).unwrap();
        let native = inflate_complete_row(&oracle[&key].binary).unwrap();
        match service {
            rows::TYPE_INDEX => {
                let find = |content: &[u8]| {
                    TypeIndex::parse(content)
                        .unwrap()
                        .sections
                        .into_iter()
                        .flat_map(|section| section.entries)
                        .find(|entry| entry.object == OWNER)
                        .unwrap()
                };
                assert_eq!(find(&observed), find(&native));
            }
            rows::NAMES_TABLES => {
                let find = |content: &[u8]| {
                    NamesTables::parse(content)
                        .unwrap()
                        .entries
                        .into_iter()
                        .find(|entry| entry.object == OWNER)
                        .unwrap()
                };
                assert_eq!(find(&observed), find(&native));
            }
            rows::HELP_PROPS => {
                let find = |content: &[u8]| {
                    HelpProps::parse(content)
                        .unwrap()
                        .entries
                        .into_iter()
                        .find(|entry| entry.key == OWNER)
                        .unwrap()
                };
                assert_eq!(find(&observed).props, find(&native).props);
            }
            rows::REGISTRY => {
                let find = |content: &[u8]| {
                    let registry = si::parse(content).unwrap();
                    let record = registry
                        .records
                        .iter()
                        .find(|record| record.uuid == OWNER)
                        .unwrap();
                    (
                        record.parent.clone(),
                        record.name.clone(),
                        registry.classes[record.kind].clone(),
                    )
                };
                assert_eq!(find(&observed), find(&native));
            }
            DB_NAMES => {
                let find = |content: &[u8]| {
                    DbNames::parse_strict(content)
                        .unwrap()
                        .entries
                        .into_iter()
                        .find(|entry| entry.uuid == OWNER && entry.kind == "Node")
                        .unwrap()
                };
                assert_eq!(find(&observed), find(&native));
            }
            rows::XDTO => {
                let find = |content: &[u8]| {
                    let xml = XdtoModel::parse(content).unwrap().xml;
                    let reference = xml
                        .lines()
                        .find(|line| line.contains("ExchangePlanRef.CovTemplate"))
                        .unwrap();
                    let (_, tail) = xml
                        .split_once("<objectType name=\"ExchangePlanObject.CovTemplate\">")
                        .unwrap();
                    let (body, _) = tail.split_once("</objectType>").unwrap();
                    (reference.to_owned(), body.to_owned())
                };
                assert_eq!(find(&observed), find(&native));
            }
            CACHE_C77BC206 => assert_eq!(observed, native),
            _ => unreachable!(),
        }
    }
}

#[test]
#[ignore = "requires the explicit frozen 8.3.27.2214 exchange-plan oracle"]
fn first_empty_exchange_node_file_83() {
    check_first_empty_exchange_node(
        BootstrapProfile::Platform83,
        ExistingStructuralBuild::Platform83_2214,
        "8.3.27.2214",
        "bb29b5832eb6f756b998e609aed21b78b1ddf0c0f1d32928f4aa33880ec1d5b1",
        "0233a294caeeedd5c153aaf639f5f60f8eee0ce146c1c14ab4f40d21e4b91ab0",
    );
}

#[test]
#[ignore = "requires the explicit frozen 8.5.1.1529 exchange-plan oracle"]
fn first_empty_exchange_node_file_85() {
    check_first_empty_exchange_node(
        BootstrapProfile::Platform85,
        ExistingStructuralBuild::Platform85_1529,
        "8.5.1.1529",
        "41c7f15a001e5ef7f861c13e93bd5ca274b1fde7c961731174ae52873b0db935",
        "ef758bcabb42d37ef6ed281fc65d79c43d7bcb80188a8108bb356b0184979f67",
    );
}

fn staged_tiny() -> Scratch {
    let tiny = fixture("tiny");
    let rows = FileDb::open(&tiny.0)
        .unwrap()
        .config_rows("CONFIG")
        .unwrap();
    let empty = fixture("empty");
    open_for_write(&empty.0)
        .unwrap()
        .replace("CONFIGSAVE", &rows)
        .unwrap();
    empty
}

// The retained empty/tiny native fixtures were created by 8.5.1.1150,
// independently of any configuration compatibility mode.
const FIXTURE_PROFILE: BootstrapProfile = BootstrapProfile::Platform85;

fn stage_existing_module(scratch: &Scratch) -> Vec<ConfigRow> {
    ibcmd_config_apply::file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE)).unwrap();
    let mut stage = FileDb::open(&scratch.0)
        .unwrap()
        .config_rows("CONFIG")
        .unwrap();
    let module = stage
        .iter_mut()
        .find(|row| row.file_name == "6d1c2a0e-1cd0-4f00-9a00-000000000001.0")
        .unwrap();
    let text =
        String::from_utf8(ibcmd_module_blob::unpack_module_blob_text(&module.binary).unwrap())
            .unwrap();
    let edited = text.replace("Возврат 42;", "Возврат 43;");
    assert_ne!(text, edited);
    module.binary =
        ibcmd_module_blob::pack_module_blob_bytes(edited.as_bytes(), Some(&module.binary), None)
            .unwrap()
            .blob;
    module.data_size = module.binary.len() as u64;
    module.modified = Timestamp::new(2026, 12, 2, 1, 2, 3).unwrap();
    let versions = stage
        .iter_mut()
        .find(|row| row.file_name == "versions")
        .unwrap();
    versions.binary = ibcmd_module_blob::patch_versions_blob_bytes(
        &versions.binary,
        &["6d1c2a0e-1cd0-4f00-9a00-000000000001.0".into()],
        false,
    )
    .unwrap()
    .blob;
    versions.data_size = versions.binary.len() as u64;
    open_for_write(&scratch.0)
        .unwrap()
        .replace("CONFIGSAVE", &stage)
        .unwrap();
    stage
}

fn refusal_preserves_file(
    scratch: &Scratch,
    reason: &str,
    run: impl FnOnce() -> anyhow::Result<ibcmd_config_apply::file_apply::FileApplyReport>,
) {
    let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    let backup = ibcmd_filedb::backup_file(&scratch.0);
    fs::write(&backup, b"prior backup").unwrap();
    let error = run().unwrap_err();
    assert!(format!("{error:#}").contains(reason), "{error:#}");
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(fs::read(backup).unwrap(), b"prior backup");
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 2);
}

// Reproduce the four native empty registry definitions after a DT restore,
// using the synthetic 7-digit separator from the #1614 measurement.
fn separated_module(case: &str) -> Scratch {
    use ibcmd_config_apply::file_apply::table_definition;
    use ibcmd_filedb::Mutation;
    use ibcmd_restructure::{
        brace::{Brace, parse_row_strict, serialize_row},
        schema::{DbSchema, physical_tables},
    };
    let scratch = staged_tiny();
    stage_existing_module(&scratch);
    let mut db = open_for_write(&scratch.0).unwrap();
    let mut published = db.rows("DBSCHEMA").unwrap();
    let mut storage = db.rows("SCHEMASTORAGE").unwrap();
    let Cell::Binary(bytes) = &mut published[0][0] else {
        panic!()
    };
    let old = bytes.clone();
    let mut schema = parse_row_strict(bytes).unwrap();
    let tables = schema.as_list_mut().unwrap()[1].as_list_mut().unwrap();
    let mut names = vec![];
    for table in &mut tables[1..] {
        let t = table.as_list_mut().unwrap();
        let name = t[0].as_str().unwrap().to_owned();
        if !matches!(
            name.as_str(),
            "ExtensionsInfo" | "ExtensionsInfoNGS" | "ExtensionsRestruct" | "ExtensionsRestructNGS"
        ) {
            continue;
        }
        let fields = t[4].as_list_mut().unwrap();
        fields.extend([
            parse_row_strict(br#"{"DataSeparationUse53",0,{1,{"L",0,0,"",0}},"",0}"#).unwrap(),
            parse_row_strict(br#"{"Fld54",1,{1,{"N",7,0,"",0}},"",0}"#).unwrap(),
        ]);
        fields[0] = Brace::atom(fields.len() - 1);
        if name.starts_with("ExtensionsInfo") {
            t[9] = parse_row_strict(br#"{1,{{1,"Fld54"}}}"#).unwrap();
        } else {
            t[6].as_list_mut().unwrap()[1].as_list_mut().unwrap()[2] =
                parse_row_strict(br#"{2,"Fld54","ExtDataID"}"#).unwrap();
        }
        names.push(name);
    }
    assert_eq!(names.len(), 4);
    *bytes = serialize_row(&schema);
    let parsed = DbSchema::parse_strict(bytes).unwrap();
    let mut definitions = vec![];
    for name in names {
        let table = physical_tables(&parsed.named(&name).unwrap()).unwrap();
        let mut def = table_definition(&parsed, &table[0]).unwrap();
        def.name.make_ascii_uppercase();
        if name.starts_with("ExtensionsInfo") {
            def.indexes[0].name.push('@');
        }
        if name == "ExtensionsRestructNGS" {
            match case {
                "index" => def.indexes[0].unique = true,
                "width" => def.fields.last_mut().unwrap().length = 8,
                _ => {}
            }
        }
        definitions.push(def);
    }
    if case == "schema" {
        *bytes = old.clone();
    }
    for cell in &mut storage[0] {
        if let Cell::Binary(data) = cell
            && *data == old
        {
            *data = bytes.clone();
        }
    }
    let mut mutations = definitions
        .iter()
        .map(|definition| Mutation::Define {
            definition,
            rows: &[],
        })
        .collect::<Vec<_>>();
    mutations.push(Mutation::Rows {
        table: "DBSCHEMA",
        rows: &published,
    });
    mutations.push(Mutation::Rows {
        table: "SCHEMASTORAGE",
        rows: &storage,
    });
    db.mutate(&mutations).unwrap();
    scratch
}

#[test]
fn existing_module_with_empty_separated_registries() {
    let scratch = separated_module("native");
    let snapshot = || {
        file::read(&mut open_for_write(&scratch.0).unwrap())
            .unwrap()
            .configuration
    };
    let before = snapshot();
    ibcmd_config_apply::file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE)).unwrap();
    let after = snapshot();
    assert!(after.staged.is_empty());
    let module = |rows: &[ibcmd_config_apply::snapshot::StoredRow]| {
        rows.iter()
            .find(|r| r.name == "6d1c2a0e-1cd0-4f00-9a00-000000000001.0")
            .unwrap()
            .bytes
            .clone()
    };
    assert_ne!(module(&before.active), module(&after.active));
    assert_eq!(module(&before.staged), module(&after.active));
    let mut db = FileDb::open(&scratch.0).unwrap();
    for name in [
        "_EXTENSIONSINFO",
        "_EXTENSIONSINFONGS",
        "_EXTENSIONSRESTRUCT",
        "_EXTENSIONSRESTRUCTNGS",
    ] {
        assert!(db.rows(name).unwrap().is_empty());
    }
    assert_eq!(before.published_schema, after.published_schema);
    assert_eq!(before.schema_storage, after.schema_storage);
}

#[test]
fn separated_registries_refuse_pending_cas_and_nonmodule_changes() {
    for case in ["pending", "descriptor"] {
        let scratch = separated_module("native");
        let mut db = open_for_write(&scratch.0).unwrap();
        let reason = if case == "pending" {
            let rows = db.config_rows("CONFIGSAVE").unwrap();
            db.replace("CONFIGCASSAVE", &rows[..1]).unwrap();
            "unresolved"
        } else {
            let mut rows = db.config_rows("CONFIGSAVE").unwrap();
            let descriptor = rows
                .iter_mut()
                .find(|r| r.file_name == "6d1c2a0e-1cd0-4f00-9a00-000000000001")
                .unwrap();
            descriptor.binary[0] ^= 1;
            db.replace("CONFIGSAVE", &rows).unwrap();
            "registry layout"
        };
        refusal_preserves_file(&scratch, reason, || {
            ibcmd_config_apply::file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE))
        });
    }
}

#[test]
fn separated_registries_require_consistent_schema_fields_and_indexes() {
    for case in ["schema", "width", "index"] {
        let scratch = separated_module(case);
        refusal_preserves_file(&scratch, "registry layout", || {
            ibcmd_config_apply::file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE))
        });
    }
}

#[test]
fn existing_module_plan_refuses_stale_backend_context_even_with_same_semantic_source() {
    use ibcmd_config_apply::{file_apply, portable::plan_change};
    use ibcmd_filedb::{Cell, Field, FieldKind, Mutation, TableDefinition};
    let scratch = staged_tiny();
    stage_existing_module(&scratch);
    let (context, semantic) = {
        let mut session = open_for_write(&scratch.0).unwrap();
        let source = file::read(&mut session).unwrap();
        (
            file_apply::read_change_context(&mut session, &source, FIXTURE_PROFILE).unwrap(),
            source.configuration.fingerprint().unwrap(),
        )
    };
    let control = TableDefinition {
        name: "CONTEXTCONTROL".into(),
        fields: vec![Field {
            name: "ID".into(),
            kind: FieldKind::Binary,
            nullable: false,
            length: 16,
            precision: 0,
            case_insensitive: false,
        }],
        indexes: vec![],
    };
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Define {
            definition: &control,
            rows: &[vec![Cell::Binary(vec![17; 16])]],
        }])
        .unwrap();
    refusal_preserves_file(&scratch, "context", || {
        let mut session = open_for_write(&scratch.0)?;
        let fresh = file::read(&mut session)?;
        assert_eq!(fresh.configuration.fingerprint()?, semantic);
        let plan = plan_change(
            &fresh.configuration,
            &context,
            &StoredTimestamp::File(Timestamp::now_local()?.0),
        )?;
        file_apply::apply_plan(session, &fresh, &plan)
    });
}

#[test]
fn existing_module_refuses_registration_and_incomplete_or_unclassified_stage() {
    use ibcmd_config_apply::{file_apply, restructure::names::DbNames};
    for case in [
        "registration",
        "framing",
        "inventory",
        "metadata",
        "extension",
        "unfinished",
        "dynamic",
        "removed",
        "missing",
        "unchanged-version",
    ] {
        let scratch = staged_tiny();
        let mut stage = stage_existing_module(&scratch);
        let reason = match case {
            "registration" => {
                let mut params = FileDb::open(&scratch.0)
                    .unwrap()
                    .config_rows("PARAMS")
                    .unwrap();
                let book = params
                    .iter_mut()
                    .find(|row| row.file_name == "DBNames")
                    .unwrap();
                let mut names = DbNames::parse_row(&book.binary).unwrap();
                names
                    .append(
                        "e28db98c-7f8d-451c-a255-3ad765829cb6",
                        "Node",
                        names.max + 1,
                    )
                    .unwrap();
                book.binary = names.to_row().unwrap();
                book.data_size = book.binary.len() as u64;
                open_for_write(&scratch.0)
                    .unwrap()
                    .replace("PARAMS", &params)
                    .unwrap();
                "registration"
            }
            "framing" => {
                let module = stage
                    .iter_mut()
                    .find(|row| row.file_name.ends_with(".0"))
                    .unwrap();
                module.binary = vec![42];
                module.data_size = 1;
                open_for_write(&scratch.0)
                    .unwrap()
                    .replace("CONFIGSAVE", &stage)
                    .unwrap();
                "framing"
            }
            "inventory" => {
                let mut other = stage[0].clone();
                other.file_name = "unclassified-stage".into();
                stage.push(other);
                open_for_write(&scratch.0)
                    .unwrap()
                    .replace("CONFIGSAVE", &stage)
                    .unwrap();
                "unclassified"
            }
            "metadata" => {
                let descriptor = stage
                    .iter_mut()
                    .find(|row| row.file_name == "6d1c2a0e-1cd0-4f00-9a00-000000000001")
                    .unwrap();
                let mut plain = ibcmd_restructure::configuration_service::inflate_complete_row(
                    &descriptor.binary,
                )
                .unwrap();
                plain.push(b' ');
                descriptor.binary = ibcmd_restructure::names::deflate(&plain).unwrap();
                descriptor.data_size = descriptor.binary.len() as u64;
                open_for_write(&scratch.0)
                    .unwrap()
                    .replace("CONFIGSAVE", &stage)
                    .unwrap();
                "metadata descriptor"
            }
            "extension" => {
                let mut other = stage[0].clone();
                other.file_name = "inert-unknown-extension-stage".into();
                open_for_write(&scratch.0)
                    .unwrap()
                    .replace("CONFIGCASSAVE", &[other])
                    .unwrap();
                "unresolved"
            }
            "unfinished" => {
                let mut other = stage[0].clone();
                other.file_name = "6d1c2a0e-1cd0-4f00-9a00-000000000001.new".into();
                stage.push(other);
                open_for_write(&scratch.0)
                    .unwrap()
                    .replace("CONFIGSAVE", &stage)
                    .unwrap();
                "unfinished"
            }
            "dynamic" => {
                let mut params = FileDb::open(&scratch.0)
                    .unwrap()
                    .config_rows("PARAMS")
                    .unwrap();
                let mut other = params[0].clone();
                // An unclassified incomplete alias, kept within the native
                // File key width so the intended apply guard is reached.
                other.file_name = "cache_dynupdate_x".into();
                params.push(other);
                open_for_write(&scratch.0)
                    .unwrap()
                    .replace("PARAMS", &params)
                    .unwrap();
                "dynamic-generation"
            }
            "removed" => {
                let mut other = stage[0].clone();
                other.file_name = "deleted".into();
                other.binary = ibcmd_restructure::names::deflate(b"1,\"ordinary\",0").unwrap();
                other.data_size = other.binary.len() as u64;
                stage.push(other);
                open_for_write(&scratch.0)
                    .unwrap()
                    .replace("CONFIGSAVE", &stage)
                    .unwrap();
                "deleted"
            }
            "missing" => {
                let mut active = FileDb::open(&scratch.0)
                    .unwrap()
                    .config_rows("CONFIG")
                    .unwrap();
                active.retain(|row| row.file_name != "6d1c2a0e-1cd0-4f00-9a00-000000000001.0");
                open_for_write(&scratch.0)
                    .unwrap()
                    .replace("CONFIG", &active)
                    .unwrap();
                "no complete physical row"
            }
            "unchanged-version" => {
                let active = FileDb::open(&scratch.0)
                    .unwrap()
                    .config_rows("CONFIG")
                    .unwrap();
                let old = active
                    .iter()
                    .find(|row| row.file_name == "versions")
                    .unwrap();
                let pending = stage
                    .iter_mut()
                    .find(|row| row.file_name == "versions")
                    .unwrap();
                // Advance only the configuration generation; a changed body
                // without its own new version identity is inconsistent.
                pending.binary =
                    ibcmd_module_blob::patch_versions_blob_bytes(&old.binary, &[], false)
                        .unwrap()
                        .blob;
                pending.data_size = pending.binary.len() as u64;
                open_for_write(&scratch.0)
                    .unwrap()
                    .replace("CONFIGSAVE", &stage)
                    .unwrap();
                "no new version identity"
            }
            _ => unreachable!(),
        };
        refusal_preserves_file(&scratch, reason, || {
            file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE))
        });
    }
}

#[test]
fn first_file_apply_refuses_unresolved_cas_even_through_public_plan_executor() {
    use ibcmd_config_apply::{
        file_apply, portable::plan_first, restructure::bootstrap::BootstrapOptions,
    };
    for table in ["CONFIGCAS", "CONFIGCASSAVE"] {
        for direct in [false, true] {
            let scratch = staged_tiny();
            // Deliberately invalid inert test marker, not an extension payload.
            let pending = [ConfigRow {
                file_name: "unclassified-marker".into(),
                part_no: 0,
                creation: Timestamp([0; 7]),
                modified: Timestamp([0; 7]),
                attributes: 0,
                data_size: 1,
                binary: vec![42],
            }];
            open_for_write(&scratch.0)
                .unwrap()
                .replace(table, &pending)
                .unwrap();
            refusal_preserves_file(&scratch, "unresolved", || {
                if direct {
                    let mut session = open_for_write(&scratch.0)?;
                    let source = file::read(&mut session)?;
                    let plan = plan_first(
                        &source.configuration,
                        &BootstrapOptions::default(),
                        &StoredTimestamp::File(Timestamp::now_utc().0),
                    )?;
                    file_apply::apply_plan(session, &source, &plan)
                } else {
                    file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE))
                }
            });
        }
    }
}

#[test]
fn first_file_apply_refuses_unclassified_empty_registry_definition() {
    use ibcmd_filedb::{Field, FieldKind, Mutation, TableDefinition};
    for table in [
        "_EXTENSIONSINFO",
        "_EXTENSIONSINFONGS",
        "_EXTENSIONSRESTRUCT",
        "_EXTENSIONSRESTRUCTNGS",
    ] {
        let scratch = staged_tiny();
        let definition = TableDefinition {
            name: table.into(),
            fields: vec![Field {
                name: "UNCLASSIFIED".into(),
                kind: FieldKind::Binary,
                nullable: false,
                length: 16,
                precision: 0,
                case_insensitive: false,
            }],
            indexes: vec![],
        };
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Define {
                definition: &definition,
                rows: &[],
            }])
            .unwrap();
        refusal_preserves_file(&scratch, "registry layout", || {
            ibcmd_config_apply::file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE))
        });
    }
}

#[test]
fn first_file_apply_refuses_native_fields_with_unclassified_registry_indexes() {
    use ibcmd_config_apply::{
        file_apply, portable::plan_first, restructure::bootstrap::BootstrapOptions,
    };
    use ibcmd_filedb::{Mutation, TableDefinition};
    for name in [
        "_EXTENSIONSINFO",
        "_EXTENSIONSINFONGS",
        "_EXTENSIONSRESTRUCT",
        "_EXTENSIONSRESTRUCTNGS",
    ] {
        for direct in [false, true] {
            let scratch = staged_tiny();
            let session = open_for_write(&scratch.0).unwrap();
            let table = session.table(name).unwrap();
            let mut indexes = table.indexes.clone();
            assert!(
                !indexes.is_empty(),
                "retained native registry has no indexes: {name}"
            );
            indexes.pop();
            let definition = TableDefinition {
                name: name.into(),
                fields: table.fields.clone(),
                indexes,
            };
            session
                .mutate(&[Mutation::Define {
                    definition: &definition,
                    rows: &[],
                }])
                .unwrap();
            refusal_preserves_file(&scratch, "registry layout", || {
                if direct {
                    let mut session = open_for_write(&scratch.0)?;
                    let source = file::read(&mut session)?;
                    let plan = plan_first(
                        &source.configuration,
                        &BootstrapOptions {
                            profile: FIXTURE_PROFILE,
                            ..Default::default()
                        },
                        &StoredTimestamp::File(Timestamp::now_utc().0),
                    )?;
                    file_apply::apply_plan(session, &source, &plan)
                } else {
                    file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE))
                }
            });
        }
    }
}

#[test]
fn first_file_apply_refuses_nonempty_registry_and_non_main_schema() {
    use ibcmd_filedb::{Cell, FieldKind, Mutation};
    for name in [
        "_EXTENSIONSINFO",
        "_EXTENSIONSINFONGS",
        "_EXTENSIONSRESTRUCT",
        "_EXTENSIONSRESTRUCTNGS",
        "SCHEMASTORAGE",
    ] {
        let scratch = staged_tiny();
        let mut session = open_for_write(&scratch.0).unwrap();
        let table = session.table(name).unwrap().clone();
        let mut rows = session.rows(name).unwrap();
        if name == "SCHEMASTORAGE" {
            let mut extra = rows.first().unwrap().clone();
            let id = table
                .fields
                .iter()
                .position(|field| field.name == "SCHEMAID")
                .unwrap();
            extra[id] = Cell::Number("1".into());
            rows.push(extra);
        } else {
            // A deliberately inert, unclassified row, not a generated or
            // usable extension descriptor. Its presence must block apply.
            rows.push(
                table
                    .fields
                    .iter()
                    .map(|field| match field.kind {
                        FieldKind::Binary => Cell::Binary(vec![17; field.length as usize]),
                        FieldKind::Bool => Cell::Bool(false),
                        FieldKind::Numeric => Cell::Number("0".into()),
                        FieldKind::FixedString | FieldKind::VarString | FieldKind::Text => {
                            Cell::String(String::new())
                        }
                        FieldKind::Image => Cell::Binary(vec![42]),
                        FieldKind::DateTime => Cell::DateTime(Timestamp([0; 7])),
                        FieldKind::RowVersion => Cell::RowVersion([1; 16]),
                    })
                    .collect(),
            );
        }
        session
            .mutate(&[Mutation::Rows {
                table: name,
                rows: &rows,
            }])
            .unwrap();
        refusal_preserves_file(&scratch, "unresolved", || {
            ibcmd_config_apply::file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE))
        });
    }
}

#[test]
fn first_file_publication_preserves_unrelated_application_records_and_repeat_is_read_only() {
    use ibcmd_filedb::{
        Cell, Field, FieldKind, IndexDefinition, IndexField, Mutation, TableDefinition,
    };
    let scratch = staged_tiny();
    let definition = TableDefinition {
        name: "APPLICATIONCONTROL".into(),
        fields: vec![
            Field {
                name: "ID".into(),
                kind: FieldKind::Binary,
                nullable: false,
                length: 16,
                precision: 0,
                case_insensitive: false,
            },
            Field {
                name: "PAYLOAD".into(),
                kind: FieldKind::Image,
                nullable: false,
                length: 0,
                precision: 0,
                case_insensitive: false,
            },
        ],
        indexes: vec![IndexDefinition {
            name: "CONTROLKEY".into(),
            unique: true,
            fields: vec![IndexField {
                name: "ID".into(),
                length: 16,
            }],
        }],
    };
    let rows = [vec![
        Cell::Binary(vec![17; 16]),
        Cell::Binary(vec![23; 40_000]),
    ]];
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Define {
            definition: &definition,
            rows: &rows,
        }])
        .unwrap();
    let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    let report = ibcmd_config_apply::file_apply::apply(
        &scratch.0,
        Some(ibcmd_config_apply::restructure::bootstrap::BootstrapProfile::Platform85),
    )
    .unwrap();
    assert!(!report.nothing_to_apply);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
        before
    );
    let mut db = FileDb::open(&scratch.0).unwrap();
    assert_eq!(db.rows("APPLICATIONCONTROL").unwrap(), rows);
    assert_eq!(db.verify_table_indexes("APPLICATIONCONTROL").unwrap(), 1);
    assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
    assert!(
        db.config_rows("PARAMS")
            .unwrap()
            .iter()
            .any(|row| row.file_name == "siVersions")
    );
    drop(db);
    let active = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    assert!(
        ibcmd_config_apply::file_apply::apply(&scratch.0, None)
            .unwrap()
            .nothing_to_apply
    );
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), active);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
        before
    );
}

#[test]
fn malformed_first_stage_preserves_file_and_prior_backup() {
    let scratch = staged_tiny();
    let mut rows = FileDb::open(&scratch.0)
        .unwrap()
        .config_rows("CONFIGSAVE")
        .unwrap();
    let version = rows
        .iter_mut()
        .find(|row| row.file_name == "version")
        .unwrap();
    version.binary = vec![42];
    version.data_size = 1;
    open_for_write(&scratch.0)
        .unwrap()
        .replace("CONFIGSAVE", &rows)
        .unwrap();
    refusal_preserves_file(&scratch, "version", || {
        ibcmd_config_apply::file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE))
    });
}

#[test]
fn first_publication_plan_cannot_cross_physical_file_identities() {
    use ibcmd_config_apply::{
        file_apply, portable::plan_first, restructure::bootstrap::BootstrapOptions,
    };
    let first = staged_tiny();
    let other = staged_tiny();
    let mut session = open_for_write(&first.0).unwrap();
    let source = file::read(&mut session).unwrap();
    let plan = plan_first(
        &source.configuration,
        &BootstrapOptions::default(),
        &StoredTimestamp::File(Timestamp::now_utc().0),
    )
    .unwrap();
    drop(session);
    refusal_preserves_file(&other, "source snapshot", || {
        file_apply::apply_plan(open_for_write(&other.0)?, &source, &plan)
    });
}

#[test]
fn interrupted_recovery_artifact_is_not_overwritten_by_file_apply() {
    let scratch = staged_tiny();
    let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    let backup = ibcmd_filedb::backup_file(&scratch.0);
    fs::write(&backup, b"prior backup").unwrap();
    let mut pending = backup.as_os_str().to_owned();
    pending.push(".new");
    fs::write(&pending, b"interrupted recovery generation").unwrap();
    let error = ibcmd_config_apply::file_apply::apply(
        &scratch.0,
        Some(ibcmd_config_apply::restructure::bootstrap::BootstrapProfile::Platform85),
    )
    .unwrap_err();
    assert!(
        format!("{error:#}").contains("pre-existing backup work file"),
        "{error:#}"
    );
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(fs::read(backup).unwrap(), b"prior backup");
    assert_eq!(
        fs::read(pending).unwrap(),
        b"interrupted recovery generation"
    );
}

#[test]
fn locked_tiny_and_empty_snapshots_preserve_physical_source_identity() {
    for name in ["tiny", "empty"] {
        let scratch = fixture(name);
        let mut session = open_for_write(&scratch.0).unwrap();
        let expected = session.snapshot().unwrap();
        let snapshot = file::read(&mut session).unwrap();
        assert_eq!(snapshot.source_identity(), expected);
        snapshot.require_current(&session).unwrap();
        let state = snapshot.configuration.validate().unwrap();
        assert_eq!(
            matches!(state.active, ActiveConfiguration::Uninitialized),
            name == "empty"
        );
        assert_eq!(snapshot.configuration.schema_storage.len(), 1);
        assert_eq!(snapshot.configuration.schema_storage[0].id, 0);
        assert_eq!(snapshot.configuration.schema_storage[0].status, 100);
        assert_eq!(
            snapshot.configuration.published_schema,
            snapshot.configuration.schema_storage[0].current_schema
        );
    }
}

#[test]
fn file_headers_parts_and_timestamp_bytes_do_not_become_sql_values() {
    let scratch = fixture("tiny");
    let stamp = Timestamp::new(2026, 12, 1, 21, 30, 45).unwrap();
    let rows = vec![
        ConfigRow {
            file_name: "parted".into(),
            part_no: 0,
            creation: stamp,
            modified: Timestamp([0; 7]),
            attributes: 99_999,
            data_size: 3,
            binary: vec![1, 2],
        },
        ConfigRow {
            file_name: "parted".into(),
            part_no: 1,
            creation: Timestamp([0; 7]),
            modified: stamp,
            attributes: 32768,
            data_size: 3,
            binary: vec![3],
        },
    ];
    open_for_write(&scratch.0)
        .unwrap()
        .replace("FILES", &rows)
        .unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    let snapshot = file::read(&mut session).unwrap();
    let files = &snapshot.configuration.files;
    assert_eq!(files.len(), 2);
    for (stored, expected) in files.iter().zip(rows) {
        assert_eq!(stored.name, expected.file_name);
        assert_eq!(stored.part, expected.part_no);
        assert_eq!(stored.creation, StoredTimestamp::File(expected.creation.0));
        assert_eq!(stored.modified, StoredTimestamp::File(expected.modified.0));
        assert_eq!(stored.attributes, expected.attributes);
        assert_eq!(stored.data_size, expected.data_size);
        assert_eq!(stored.bytes, expected.binary);
    }
}

#[test]
fn an_incomplete_part_set_is_refused_before_any_mutation() {
    let scratch = fixture("tiny");
    let rows = vec![ConfigRow {
        file_name: "incomplete".into(),
        part_no: 1,
        creation: Timestamp([0; 7]),
        modified: Timestamp([0; 7]),
        attributes: 0,
        data_size: 1,
        binary: vec![1],
    }];
    open_for_write(&scratch.0)
        .unwrap()
        .replace("FILES", &rows)
        .unwrap();
    let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    assert!(
        file::read(&mut session)
            .unwrap_err()
            .to_string()
            .contains("first part")
    );
    drop(session);
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
}

#[test]
fn a_saved_snapshot_rejects_a_header_edit_and_a_distinct_file_identity() {
    let scratch = fixture("tiny");
    let snapshot = {
        let mut session = open_for_write(&scratch.0).unwrap();
        file::read(&mut session).unwrap()
    };
    let mut rows = FileDb::open(&scratch.0)
        .unwrap()
        .config_rows("FILES")
        .unwrap();
    rows[0].attributes += 1;
    open_for_write(&scratch.0)
        .unwrap()
        .replace("FILES", &rows)
        .unwrap();
    assert!(
        snapshot
            .require_current(&open_for_write(&scratch.0).unwrap())
            .is_err()
    );
    let other = fixture("tiny");
    assert!(
        snapshot
            .require_current(&open_for_write(&other.0).unwrap())
            .is_err()
    );
}

#[test]
fn snapshot_rejects_an_in_memory_preimage_edit_while_physical_source_is_unchanged() {
    let scratch = fixture("tiny");
    let mut session = open_for_write(&scratch.0).unwrap();
    let mut snapshot = file::read(&mut session).unwrap();
    let original_identity = snapshot.source_identity().to_owned();
    snapshot.configuration.files[0].attributes += 1;
    assert_eq!(session.snapshot().unwrap(), original_identity);
    let error = snapshot.require_current(&session).unwrap_err();
    assert!(error.to_string().contains("semantic snapshot"), "{error}");
}

#[test]
fn reordered_physical_service_columns_keep_the_same_snapshot() {
    use ibcmd_filedb::{Mutation, TableDefinition};

    let scratch = fixture("tiny");
    let previous = file::read(&mut open_for_write(&scratch.0).unwrap()).unwrap();
    let mut db = FileDb::open(&scratch.0).unwrap();
    let mut rows = db.rows("SCHEMASTORAGE").unwrap();
    let table = db.table("SCHEMASTORAGE").unwrap();
    let mut definition = TableDefinition {
        name: table.name.clone(),
        fields: table.fields.clone(),
        indexes: table.indexes.clone(),
    };
    drop(db);
    definition.fields.reverse();
    for row in &mut rows {
        row.reverse();
    }
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Define {
            definition: &definition,
            rows: &rows,
        }])
        .unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    let current = file::read(&mut session).unwrap();
    assert_eq!(current.configuration, previous.configuration);
    assert_ne!(current.source_identity(), previous.source_identity());
    current.require_current(&session).unwrap();
}

#[test]
fn snapshot_bound_mutation_checks_the_source_before_work_and_publication() {
    use ibcmd_filedb::{Mutation, backup_file};
    let scratch = fixture("tiny");
    let original = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    fs::write(backup_file(&scratch.0), b"old backup").unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    let snapshot = file::read(&mut session).unwrap();
    let rows = session.config_rows("CONFIG").unwrap();
    let mut calls = 0;
    let error = session
        .mutate_at_snapshot_guarded(
            snapshot.source_identity(),
            &[Mutation::Config {
                table: "CONFIGSAVE",
                rows: &rows,
            }],
            |_| {
                calls += 1;
                if calls == 2 {
                    Err(ibcmd_filedb::Error::Refused(
                        "final publication refusal".into(),
                    ))
                } else {
                    Ok(())
                }
            },
        )
        .unwrap_err();
    assert!(error.to_string().contains("final publication refusal"));
    assert_eq!(calls, 2);
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), original);
    assert_eq!(fs::read(backup_file(&scratch.0)).unwrap(), b"old backup");
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 2);
    let other = fixture("tiny");
    let wrong = open_for_write(&other.0).unwrap().snapshot().unwrap();
    let error = open_for_write(&scratch.0)
        .unwrap()
        .mutate_at_snapshot(
            &wrong,
            &[Mutation::Config {
                table: "CONFIGSAVE",
                rows: &rows,
            }],
        )
        .unwrap_err();
    assert!(error.to_string().contains("source snapshot"), "{error}");
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), original);
    assert_eq!(fs::read(backup_file(&scratch.0)).unwrap(), b"old backup");
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 2);
    open_for_write(&scratch.0)
        .unwrap()
        .mutate_at_snapshot(
            snapshot.source_identity(),
            &[Mutation::Config {
                table: "CONFIGSAVE",
                rows: &rows,
            }],
        )
        .unwrap();
    assert_eq!(fs::read(backup_file(&scratch.0)).unwrap(), original);
}

#[test]
fn duplicate_schema_ids_pending_state_and_multiple_published_rows_are_refused() {
    use ibcmd_filedb::{Cell, Mutation, TableDefinition};
    for case in ["duplicate-id", "pending", "multiple-published"] {
        let scratch = fixture("tiny");
        let mut db = FileDb::open(&scratch.0).unwrap();
        let mut storage = db.rows("SCHEMASTORAGE").unwrap();
        let mut published = db.rows("DBSCHEMA").unwrap();
        let table = db.table("SCHEMASTORAGE").unwrap();
        let definition = TableDefinition {
            name: table.name.clone(),
            fields: table.fields.clone(),
            indexes: vec![],
        };
        let status = table
            .fields
            .iter()
            .position(|field| field.name == "STATUS")
            .unwrap();
        drop(db);
        match case {
            "duplicate-id" => {
                storage.push(storage.first().unwrap().clone());
                open_for_write(&scratch.0)
                    .unwrap()
                    .mutate(&[Mutation::Define {
                        definition: &definition,
                        rows: &storage,
                    }])
                    .unwrap();
            }
            "pending" => {
                storage.first_mut().unwrap()[status] = Cell::Number("200".into());
                open_for_write(&scratch.0)
                    .unwrap()
                    .mutate(&[Mutation::Rows {
                        table: "SCHEMASTORAGE",
                        rows: &storage,
                    }])
                    .unwrap();
            }
            _ => {
                published.push(published.first().unwrap().clone());
                open_for_write(&scratch.0)
                    .unwrap()
                    .mutate(&[Mutation::Rows {
                        table: "DBSCHEMA",
                        rows: &published,
                    }])
                    .unwrap();
            }
        }
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        let mut session = open_for_write(&scratch.0).unwrap();
        let error = file::read(&mut session).unwrap_err().to_string();
        assert!(
            match case {
                "duplicate-id" => error.contains("duplicate SchemaStorage"),
                "pending" => error.contains("unfinished"),
                _ => error.contains("exactly one row"),
            },
            "{case}: {error}"
        );
        drop(session);
        assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
    }
}

fn staged_role_rights(set_for_new_objects: bool) -> (Scratch, Vec<ConfigRow>, Vec<ConfigRow>) {
    use ibcmd_compiler::compiler::bodies::rights::{
        RoleObjectReference, RoleObjectRightsModel, RoleRightModel, RoleRightsBody, RoleRightsModel,
    };
    use ibcmd_config_apply::restructure::names::deflate;
    use ibcmd_filedb::{Cell, Field, FieldKind, Mutation, TableDefinition};
    use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
    use std::{collections::BTreeMap, path::Path, sync::Arc};

    let scratch = fixture("tiny");
    // The tiny control omits security storage. Build inert, ordered relations
    // here with synthetic cells. The actual File layouts and populated indexes
    // are checked by the separate exact-platform fixtures.
    let security_columns: [(&str, &[&str]); 4] = [
        (
            "V8USERS",
            &[
                "ID", "NAME", "DESCR", "OSNAME", "CHANGED", "ROLESID", "SHOW", "DATA", "EAUTH",
                "ADMROLE", "USSPRH", "EMAIL",
            ],
        ),
        ("V8USERPWDPLCS", &["NAME", "DATA"]),
        ("V8USERSMATKEYS", &["ID", "PROVIDERSH", "MATKEYSH", "DATA"]),
        (
            "_USERSWORKHISTORY",
            &[
                "_ID",
                "_USERID",
                "_URL",
                "_DATE",
                "_URLHASH",
                "_ECSACTIVITY",
            ],
        ),
    ];
    let definitions = security_columns.map(|(name, columns)| TableDefinition {
        name: name.into(),
        fields: columns
            .iter()
            .map(|name| Field {
                name: (*name).into(),
                kind: FieldKind::Binary,
                nullable: false,
                length: 1,
                precision: 0,
                case_insensitive: false,
            })
            .collect(),
        indexes: Vec::new(),
    });
    let records = definitions
        .each_ref()
        .map(|definition| [vec![Cell::Binary(vec![42]); definition.fields.len()]]);
    let mutations = definitions
        .iter()
        .zip(&records)
        .map(|(definition, rows)| Mutation::Define { definition, rows })
        .collect::<Vec<_>>();
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&mutations)
        .unwrap();
    let fixture_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/file-infobase/empty-xml-8.5.1");
    let configuration = fs::read_to_string(fixture_root.join("Configuration.xml"))
        .unwrap()
        .replace(
            "</ChildObjects>",
            "<Role>ProbeRetainedRole</Role></ChildObjects>",
        );
    let language = fs::read(fixture_root.join("Languages/Русский.xml")).unwrap();
    let role_id = "75251aa6-6d77-4f28-b653-2a562f52f136";
    let rights_name = format!("{role_id}.0");
    let role = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <Role uuid="{role_id}">
    <Properties><Name>ProbeRetainedRole</Name><Synonym/><Comment/></Properties>
  </Role>
</MetaDataObject>"#
    );
    let anchor = PathBuf::from("retained-role-fixture");
    let descriptors = [
        (
            anchor.join("Configuration.xml"),
            Arc::new(configuration.as_bytes().to_vec()),
        ),
        (anchor.join("Languages/Русский.xml"), Arc::new(language)),
        (
            anchor.join("Roles/ProbeRetainedRole.xml"),
            Arc::new(role.into_bytes()),
        ),
    ];
    let context = DescriptorContext::with_files(&anchor, "2.21", &descriptors).unwrap();
    let facts = root::configuration_facts(configuration.as_bytes()).unwrap();
    let rights = |allowed, set_for_new_objects| {
        let model = RoleRightsModel {
            set_for_new_objects,
            objects: vec![RoleObjectRightsModel {
                reference: RoleObjectReference::direct(facts.uuid.parse().unwrap()),
                rights: vec![RoleRightModel {
                    uuid: "aa6448f2-be0f-42ea-ba26-1af7f52b5b65".parse().unwrap(),
                    value: allowed,
                    restriction: None,
                }],
            }],
            ..RoleRightsModel::default()
        };
        deflate(
            &RoleRightsBody::from_model(&model)
                .unwrap()
                .plaintext()
                .unwrap(),
        )
        .unwrap()
    };
    let mut bodies = BTreeMap::from([
        ("root".to_owned(), deflate(&root::root_row(&facts)).unwrap()),
        (
            "version".to_owned(),
            deflate(&root::version_row(&facts).unwrap()).unwrap(),
        ),
        (rights_name.clone(), rights(true, false)),
    ]);
    for entry in context.index.objects.values() {
        let (_, xml) = descriptors
            .iter()
            .find(|(path, _)| *path == entry.path)
            .unwrap();
        let descriptor = compile_descriptor(&entry.kind, &entry.path, xml, &context).unwrap();
        bodies.insert(entry.uuid.clone(), deflate(&descriptor).unwrap());
    }
    let members = bodies
        .keys()
        .cloned()
        .chain(["versions".to_owned()])
        .collect::<Vec<_>>();
    bodies.insert(
        "versions".into(),
        deflate(&root::versions_row(&members, || {
            uuid::Uuid::new_v4().to_string()
        }))
        .unwrap(),
    );
    let time = Timestamp::new(2026, 12, 5, 3, 4, 5).unwrap();
    let row = |file_name: String, binary: Vec<u8>| ConfigRow {
        file_name,
        part_no: 0,
        creation: time,
        modified: time,
        attributes: 0,
        data_size: binary.len() as u64,
        binary,
    };
    let active = bodies
        .into_iter()
        .map(|(name, bytes)| row(name, bytes))
        .collect::<Vec<_>>();
    open_for_write(&scratch.0)
        .unwrap()
        .replace("CONFIG", &active)
        .unwrap();

    let versions = active
        .iter()
        .find(|row| row.file_name == "versions")
        .unwrap();
    let restamped = [
        rights_name.clone(),
        "root".to_owned(),
        "version".to_owned(),
        "versions".to_owned(),
    ];
    let next = ibcmd_module_blob::patch_versions_blob_bytes(&versions.binary, &restamped, false)
        .unwrap()
        .blob;
    let expected_rights = rights(false, set_for_new_objects);
    let mut stage = vec![
        row(rights_name.clone(), expected_rights.clone()),
        row("versions".into(), next),
    ];
    stage.extend(
        active
            .iter()
            .filter(|row| matches!(row.file_name.as_str(), "root" | "version"))
            .cloned(),
    );
    open_for_write(&scratch.0)
        .unwrap()
        .replace("CONFIGSAVE", &stage)
        .unwrap();
    (scratch, active, stage)
}

#[test]
fn existing_file_role_rights_replaces_only_the_retained_body() {
    use ibcmd_config_apply::file_apply;

    let (scratch, active, stage) = staged_role_rights(false);
    let image = scratch.0.join("1Cv8.1CD");
    let staged_image = fs::read(&image).unwrap();
    let report = file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE)).unwrap();
    assert_eq!(fs::read(report.backup.unwrap()).unwrap(), staged_image);
    let rights_name = &stage[0].file_name;
    let mut db = FileDb::open(&scratch.0).unwrap();
    let observed = db.config_rows("CONFIG").unwrap();
    assert_eq!(
        observed
            .iter()
            .find(|record| &record.file_name == rights_name),
        Some(&stage[0]),
    );
    for record in active {
        if &record.file_name != rights_name && record.file_name != "versions" {
            assert!(
                observed.contains(&record),
                "unrelated configuration row changed"
            );
        }
    }
    assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
    drop(db);
    let applied = fs::read(&image).unwrap();
    assert!(
        file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE))
            .unwrap()
            .nothing_to_apply
    );
    assert_eq!(fs::read(image).unwrap(), applied);
}

fn stage_role_rights_removal(stage: &mut Vec<ConfigRow>) -> String {
    use ibcmd_config_apply::restructure::names::deflate;
    use ibcmd_metadata_model::metadata_model::root;
    use ibcmd_restructure::configuration_service::parse_versions_plain;

    let rights_name = stage.remove(0).file_name;
    let versions = &mut stage[0];
    let mut map =
        parse_versions_plain(&ibcmd_module_blob::inflate_raw(&versions.binary).unwrap()).unwrap();
    assert!(map.entries.remove(&rights_name).is_some());
    let names = map.entries.keys().cloned().collect::<Vec<_>>();
    let mut ids = std::iter::once(map.generation).chain(map.entries.into_values());
    versions.binary = deflate(&root::versions_row(&names, || ids.next().unwrap())).unwrap();
    versions.data_size = versions.binary.len() as u64;
    let mut deleted = versions.clone();
    deleted.file_name = "deleted".into();
    deleted.binary = ibcmd_module_blob::deleted_row(std::slice::from_ref(&rights_name)).unwrap();
    deleted.data_size = deleted.binary.len() as u64;
    stage.push(deleted);
    rights_name
}

#[test]
fn existing_file_role_toggles_optional_rights_body() {
    use ibcmd_config_apply::file_apply;

    let (scratch, active, mut stage) = staged_role_rights(false);
    let rights = active
        .iter()
        .find(|row| row.file_name == stage[0].file_name)
        .unwrap();
    let rights_name = &rights.file_name;
    let image = scratch.0.join("1Cv8.1CD");
    assert_eq!(&stage_role_rights_removal(&mut stage), rights_name);
    open_for_write(&scratch.0)
        .unwrap()
        .replace("CONFIGSAVE", &stage)
        .unwrap();

    let staged_image = fs::read(&image).unwrap();
    let report = file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE))
        .expect("publish a deletion of the existing Role Rights body");
    assert_eq!(fs::read(report.backup.unwrap()).unwrap(), staged_image);
    let mut db = FileDb::open(&scratch.0).unwrap();
    let removed = db.config_rows("CONFIG").unwrap();
    assert!(!removed.iter().any(|row| row.file_name == *rights_name));
    assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
    drop(db);

    let versions = stage
        .iter_mut()
        .find(|row| row.file_name == "versions")
        .unwrap();
    versions.binary = ibcmd_module_blob::patch_versions_blob_bytes_allowing_additions(
        &versions.binary,
        std::slice::from_ref(rights_name),
        true,
    )
    .unwrap()
    .blob;
    versions.data_size = versions.binary.len() as u64;
    stage.retain(|row| row.file_name != "deleted");
    stage.push(rights.clone());
    open_for_write(&scratch.0)
        .unwrap()
        .replace("CONFIGSAVE", &stage)
        .unwrap();

    let staged_image = fs::read(&image).unwrap();
    let report = file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE))
        .expect("restore the Rights body of the same existing Role");
    assert_eq!(fs::read(report.backup.unwrap()).unwrap(), staged_image);
    let mut db = FileDb::open(&scratch.0).unwrap();
    let restored = db.config_rows("CONFIG").unwrap();
    assert!(
        active
            .iter()
            .filter(|row| row.file_name != "versions")
            .all(|row| restored.contains(row))
    );
    assert_eq!(restored.len(), active.len());
    assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
    drop(db);
    let settled = fs::read(&image).unwrap();
    assert!(
        file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE))
            .unwrap()
            .nothing_to_apply
    );
    assert_eq!(fs::read(image).unwrap(), settled);
}

#[test]
fn optional_file_role_rights_refuses_unbound_deletion_and_missing_census() {
    use ibcmd_config_apply::{file_apply, restructure::names::deflate};
    use ibcmd_filedb::Mutation;

    for (flag, count) in [(1, 1), (0, 2)] {
        let (scratch, _, mut stage) = staged_role_rights(false);
        let name = stage_role_rights_removal(&mut stage);
        let deleted = stage
            .iter_mut()
            .find(|row| row.file_name == "deleted")
            .unwrap();
        let markers = vec![format!("\"{name}\",{flag}"); count].join(",");
        deleted.binary = deflate(format!("{count},{markers}").as_bytes()).unwrap();
        deleted.data_size = deleted.binary.len() as u64;
        open_for_write(&scratch.0)
            .unwrap()
            .replace("CONFIGSAVE", &stage)
            .unwrap();
        refusal_preserves_file(&scratch, "matching physical deletion", || {
            file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE))
        });
    }

    let (scratch, _, mut stage) = staged_role_rights(false);
    stage_role_rights_removal(&mut stage);
    open_for_write(&scratch.0)
        .unwrap()
        .replace("CONFIGSAVE", &stage)
        .unwrap();
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Drop {
            table: "V8USERSMATKEYS",
        }])
        .unwrap();
    refusal_preserves_file(&scratch, "v8usersmatkeys", || {
        file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE))
    });
}

#[test]
fn existing_file_role_rights_rejects_an_invalid_body_or_missing_security_relation() {
    use ibcmd_config_apply::{file_apply, restructure::names::deflate};
    use ibcmd_filedb::Mutation;

    let (invalid, _, mut stage) = staged_role_rights(false);
    stage[0].binary = deflate(b"invalid Rights body").unwrap();
    stage[0].data_size = stage[0].binary.len() as u64;
    open_for_write(&invalid.0)
        .unwrap()
        .replace("CONFIGSAVE", &stage)
        .unwrap();
    refusal_preserves_file(&invalid, "invalid staged Role Rights", || {
        file_apply::apply(&invalid.0, Some(FIXTURE_PROFILE))
    });

    let (missing, _, _) = staged_role_rights(false);
    open_for_write(&missing.0)
        .unwrap()
        .mutate(&[Mutation::Drop {
            table: "V8USERSMATKEYS",
        }])
        .unwrap();
    refusal_preserves_file(&missing, "v8usersmatkeys", || {
        file_apply::apply(&missing.0, Some(FIXTURE_PROFILE))
    });
}

#[test]
fn existing_file_role_rights_refuses_changed_defaults() {
    use ibcmd_config_apply::file_apply;

    let (scratch, _, _) = staged_role_rights(true);
    refusal_preserves_file(
        &scratch,
        "retained Role Rights default policy changed",
        || file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE)),
    );
}

#[test]
fn existing_file_role_rights_refuses_trailing_compressed_bytes() {
    use ibcmd_config_apply::file_apply;

    let (scratch, _, mut stage) = staged_role_rights(false);
    stage[0].binary.push(0);
    stage[0].data_size = stage[0].binary.len() as u64;
    open_for_write(&scratch.0)
        .unwrap()
        .replace("CONFIGSAVE", &stage)
        .unwrap();
    refusal_preserves_file(&scratch, "trailing byte", || {
        file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE))
    });
}

#[test]
fn existing_file_role_rights_refuses_an_unrelated_version_stamp() {
    use ibcmd_config_apply::file_apply;

    let (scratch, active, mut stage) = staged_role_rights(false);
    let unrelated = active
        .iter()
        .find(|row| uuid::Uuid::parse_str(&row.file_name).is_ok())
        .unwrap();
    stage[1].binary = ibcmd_module_blob::patch_versions_blob_bytes(
        &stage[1].binary,
        std::slice::from_ref(&unrelated.file_name),
        false,
    )
    .unwrap()
    .blob;
    stage[1].data_size = stage[1].binary.len() as u64;
    stage.push(unrelated.clone());
    open_for_write(&scratch.0)
        .unwrap()
        .replace("CONFIGSAVE", &stage)
        .unwrap();
    refusal_preserves_file(&scratch, "changes unrelated versions", || {
        file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE))
    });
}

#[derive(Clone, Copy)]
enum FileHelpIndexCase {
    Stale,
    FormVersionAlias,
    IncompleteMaster,
    ReusedHelpVersion,
}

#[test]
fn existing_help_index_discards_only_documents_with_stale_help_versions() {
    check_existing_file_help_index(FileHelpIndexCase::Stale);
}

#[test]
fn existing_help_index_does_not_bind_a_stale_version_to_the_form_body() {
    check_existing_file_help_index(FileHelpIndexCase::FormVersionAlias);
}

#[test]
fn existing_help_index_refuses_an_incomplete_master_without_writes() {
    check_existing_file_help_index(FileHelpIndexCase::IncompleteMaster);
}

#[test]
fn existing_help_index_refuses_changed_help_with_a_reused_version() {
    check_existing_file_help_index(FileHelpIndexCase::ReusedHelpVersion);
}

fn check_existing_file_help_index(case: FileHelpIndexCase) {
    use ibcmd_config_apply::restructure::names::deflate;
    use ibcmd_restructure::configuration_service::{inflate_complete_row, parse_versions_plain};
    use std::fmt::Write as _;

    let scratch = fixture("default-button");
    let owner = "00dcfeab-7ba1-4a50-996e-4fd693dd0514";
    let help_name = format!("{owner}.1");
    let names = [
        "userDocs_en.bin",
        "userPostings_en.bin",
        "userVocabulary_en.bin",
    ];
    let timestamp = Timestamp::new(2026, 12, 3, 0, 0, 0).unwrap();
    let row = |file_name: String, binary: Vec<u8>| ConfigRow {
        file_name,
        part_no: 0,
        creation: timestamp,
        modified: timestamp,
        attributes: 0,
        data_size: binary.len() as u64,
        binary,
    };
    let help = |base64: &str| {
        deflate(format!("\u{feff}{{5,1,\"en\",\r\n{{#base64:{base64}}},0}}").as_bytes()).unwrap()
    };
    let utf16le = |text: &str| {
        text.encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>()
    };

    let mut db = FileDb::open(&scratch.0).unwrap();
    let mut active = db.config_rows("CONFIG").unwrap();
    let mut files = db.config_rows("FILES").unwrap();
    drop(db);
    // The original Help body contains the single indexed literal "old".
    active.push(row(
        help_name.clone(),
        help("PGh0bWw+PGJvZHk+b2xkPC9ib2R5PjwvaHRtbD4="),
    ));
    let versions = active
        .iter_mut()
        .find(|row| row.file_name == "versions")
        .unwrap();
    *versions = row(
        "versions".into(),
        ibcmd_module_blob::patch_versions_blob_bytes_allowing_additions(
            &versions.binary,
            std::slice::from_ref(&help_name),
            false,
        )
        .unwrap()
        .blob,
    );
    let version_map =
        parse_versions_plain(&inflate_complete_row(&versions.binary).unwrap()).unwrap();
    let version_name = match case {
        FileHelpIndexCase::FormVersionAlias => format!("{owner}.0"),
        _ => help_name.clone(),
    };
    let version = uuid::Uuid::parse_str(&version_map.entries[&version_name]).unwrap();
    let mut fingerprint = String::new();
    for byte in version.to_bytes_le() {
        write!(&mut fingerprint, "{byte:02x}").unwrap();
    }
    let docs = format!(
        "9\t1\t{fingerprint}00000000\tv8config://mdobject/id{owner}/038b5c85-fb1c-4082-9c4c-e69f8928bf3a\tGenerated form\r\n"
    );
    files.retain(|row| !names.contains(&row.file_name.as_str()));
    let indexed = [
        utf16le(&docs),
        vec![0x89, 0x81, 0x80],
        utf16le("old 3 0\r\n"),
    ];
    files.extend(
        names
            .into_iter()
            .zip(indexed)
            .map(|(name, payload)| row(name.into(), deflate(&payload).unwrap())),
    );
    if matches!(case, FileHelpIndexCase::IncompleteMaster) {
        files.retain(|row| row.file_name != "userPostings_en.bin");
    }
    let shard = row(
        "userDocs_en_0123456789abcdef0123456789abcdef01234567.bin".into(),
        vec![4, 1, 8],
    );
    let outside_language_set = row("userDocs_de.bin".into(), vec![3, 7, 9]);
    files.extend([shard.clone(), outside_language_set.clone()]);
    open_for_write(&scratch.0)
        .unwrap()
        .replace("CONFIG", &active)
        .unwrap();
    open_for_write(&scratch.0)
        .unwrap()
        .replace("FILES", &files)
        .unwrap();

    // Replace the existing Help body and issue a fresh effective version.
    let old_help = active
        .iter_mut()
        .find(|row| row.file_name == help_name)
        .unwrap();
    *old_help = row(
        help_name.clone(),
        help("PGh0bWw+PGJvZHk+bmV3PC9ib2R5PjwvaHRtbD4="),
    );
    let versions = active
        .iter_mut()
        .find(|row| row.file_name == "versions")
        .unwrap();
    let changed = if matches!(case, FileHelpIndexCase::ReusedHelpVersion) {
        Vec::new()
    } else {
        vec![help_name]
    };
    *versions = row(
        "versions".into(),
        ibcmd_module_blob::patch_versions_blob_bytes(&versions.binary, &changed, false)
            .unwrap()
            .blob,
    );
    open_for_write(&scratch.0)
        .unwrap()
        .replace("CONFIGSAVE", &active)
        .unwrap();

    let refusal = match case {
        FileHelpIndexCase::IncompleteMaster => Some("HelpSearch posting stream missing"),
        FileHelpIndexCase::ReusedHelpVersion => Some("has no new version identity"),
        _ => None,
    };
    let file = scratch.0.join("1Cv8.1CD");
    let backup = ibcmd_filedb::backup_file(&scratch.0);
    let read_backup = || match fs::read(&backup) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => panic!("cannot read File backup: {error}"),
    };
    let before = refusal.map(|_| (fs::read(&file).unwrap(), read_backup()));
    let result = ibcmd_config_apply::file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE));
    if let Some(reason) = refusal {
        let error = result.unwrap_err();
        assert!(format!("{error:#}").contains(reason), "{error:#}");
        assert_eq!((fs::read(&file).unwrap(), read_backup()), before.unwrap());
        return;
    }
    result.unwrap();
    let mut after = FileDb::open(&scratch.0).unwrap();
    let files = after.config_rows("FILES").unwrap();
    for name in names {
        let master = files.iter().find(|row| row.file_name == name).unwrap();
        assert!(
            inflate_complete_row(&master.binary).unwrap().is_empty(),
            "{name} retained a stale Help version"
        );
    }
    assert!(
        files.contains(&shard),
        "the per-SHA HelpSearch shard changed"
    );
    assert!(
        files.contains(&outside_language_set),
        "a File row outside the declared Language set changed"
    );
    assert!(after.config_rows("CONFIGSAVE").unwrap().is_empty());
    drop(after);
    let before_repeat = fs::read(&file).unwrap();
    let repeat = ibcmd_config_apply::file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE)).unwrap();
    assert!(repeat.nothing_to_apply);
    assert_eq!(fs::read(&file).unwrap(), before_repeat);
}

#[test]
fn a_complete_identical_stage_reuses_its_generation_and_promotes_only_stage_headers() {
    let scratch = staged_tiny();
    let profile = Some(BootstrapProfile::Platform85);
    ibcmd_config_apply::file_apply::apply(&scratch.0, profile).unwrap();
    let mut db = FileDb::open(&scratch.0).unwrap();
    let mut stage = db.config_rows("CONFIG").unwrap();
    let params_before = db.config_rows("PARAMS").unwrap();
    let files_before = db.config_rows("FILES").unwrap();
    drop(db);
    let stamp = Timestamp::new(2026, 12, 3, 12, 0, 0).unwrap();
    for row in &mut stage {
        row.creation = stamp;
        row.modified = stamp;
    }
    let expected = stage.clone();
    let deleted = ibcmd_module_blob::deleted_row(&[]).unwrap();
    stage.push(ConfigRow {
        file_name: "deleted".into(),
        part_no: 0,
        creation: stamp,
        modified: stamp,
        attributes: 0,
        data_size: deleted.len() as u64,
        binary: deleted,
    });
    open_for_write(&scratch.0)
        .unwrap()
        .replace("CONFIGSAVE", &stage)
        .unwrap();
    let result = ibcmd_config_apply::file_apply::apply(&scratch.0, profile).unwrap();
    assert!(!result.nothing_to_apply);
    let mut after = FileDb::open(&scratch.0).unwrap();
    assert_eq!(after.config_rows("CONFIG").unwrap(), expected);
    assert!(after.config_rows("CONFIGSAVE").unwrap().is_empty());
    assert_eq!(params_before, after.config_rows("PARAMS").unwrap());
    let after_files = after.config_rows("FILES").unwrap();
    assert!(
        files_before
            .iter()
            .filter(|row| !row.file_name.eq_ignore_ascii_case("MobileVersions.dat"))
            .all(|row| after_files.contains(row))
    );
    assert_ne!(files_before, after_files);
    drop(after);
    let settled = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    assert!(
        ibcmd_config_apply::file_apply::apply(&scratch.0, profile)
            .unwrap()
            .nothing_to_apply
    );
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), settled);
}

#[test]
fn identical_reimport_keeps_native_counted_prefix_for_a_module_pair() {
    use ibcmd_restructure::configuration_service::{
        parse_native_database_versions_plain, parse_versions_plain,
    };
    let scratch = staged_tiny();
    let apply = || ibcmd_config_apply::file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE));
    apply().unwrap();
    let mut rows = FileDb::open(&scratch.0)
        .unwrap()
        .config_rows("CONFIG")
        .unwrap();
    let owner = "6d1c2a0e-1cd0-4f00-9a00-000000000001";
    let body = format!("{owner}.0");
    let names = rows.iter().map(|r| r.file_name.clone()).collect::<Vec<_>>();
    assert!(names.contains(&body));
    let bytes = ibcmd_metadata_model::metadata_model::root::versions_row(&names, || {
        uuid::Uuid::new_v4().to_string()
    });
    let versions = parse_versions_plain(&bytes).unwrap();
    let mut plain = String::from_utf8(bytes).unwrap();
    for key in ["root", "version", owner, &body] {
        plain = plain.replace(&versions.entries[key], &uuid::Uuid::nil().to_string());
    }
    let count = versions.entries.len() + 1;
    let native = plain.replacen(&format!("{{1,{count},"), &format!("{{1,{},", count - 2), 1);
    assert!(parse_versions_plain(native.as_bytes()).is_err());
    parse_native_database_versions_plain(native.as_bytes()).unwrap();
    let version = rows.iter_mut().find(|r| r.file_name == "versions").unwrap();
    version.binary = ibcmd_restructure::names::deflate(native.as_bytes()).unwrap();
    version.data_size = version.binary.len() as u64;
    let mut marker = version.clone();
    marker.file_name = "deleted".into();
    marker.binary = ibcmd_module_blob::deleted_row(&[]).unwrap();
    marker.data_size = marker.binary.len() as u64;
    let mut stage = rows.clone();
    stage.push(marker);
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[
            ibcmd_filedb::Mutation::Config {
                table: "CONFIG",
                rows: &rows,
            },
            ibcmd_filedb::Mutation::Config {
                table: "CONFIGSAVE",
                rows: &stage,
            },
        ])
        .unwrap();
    assert!(!apply().unwrap().nothing_to_apply);
    let mut db = FileDb::open(&scratch.0).unwrap();
    assert_eq!(db.config_rows("CONFIG").unwrap(), rows);
    assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
}

#[test]
fn identical_reimport_refuses_incomplete_or_mutated_active_preimages() {
    let scratch = staged_tiny();
    let run = || ibcmd_config_apply::file_apply::apply(&scratch.0, Some(FIXTURE_PROFILE));
    run().unwrap();
    let mut stage = FileDb::open(&scratch.0)
        .unwrap()
        .config_rows("CONFIG")
        .unwrap();
    let mut deleted = stage.first().unwrap().clone();
    deleted.file_name = "deleted".into();
    deleted.part_no = 0;
    deleted.attributes = 0;
    deleted.binary = ibcmd_module_blob::deleted_row(&[]).unwrap();
    deleted.data_size = deleted.binary.len() as u64;
    stage.push(deleted);
    let target = stage
        .iter()
        .position(|r| r.file_name.ends_with(".0"))
        .unwrap();
    let name = stage[target].file_name.clone();
    for edit in [
        "missing",
        "extra",
        "payload",
        "case",
        "attributes",
        "absent-list",
        "nonempty-list",
        "invalid-list",
    ] {
        let mut rows = stage.clone();
        match edit {
            "missing" => {
                rows.remove(target);
            }
            "extra" => {
                let mut extra = rows[target].clone();
                extra.file_name = "2521fb31-b28b-4960-8754-5db238fdb312.0".into();
                rows.push(extra);
            }
            "payload" => {
                rows[target].binary[0] ^= 1;
            }
            "case" => {
                rows[target].file_name = name.to_ascii_uppercase();
                assert_ne!(name, rows[target].file_name);
            }
            "attributes" => {
                rows[target].attributes ^= 1;
            }
            "absent-list" => {
                rows.pop();
            }
            "nonempty-list" | "invalid-list" => {
                let marker = rows.last_mut().unwrap();
                marker.binary = if edit == "nonempty-list" {
                    ibcmd_module_blob::deleted_row(std::slice::from_ref(&name)).unwrap()
                } else {
                    vec![0x11]
                };
                marker.data_size = marker.binary.len() as u64;
            }
            _ => unreachable!(),
        }
        open_for_write(&scratch.0)
            .unwrap()
            .replace("CONFIGSAVE", &rows)
            .unwrap();
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        let backup = ibcmd_filedb::backup_file(&scratch.0);
        fs::write(&backup, b"prior backup").unwrap();
        assert!(run().is_err(), "{edit}");
        assert_eq!(
            fs::read(scratch.0.join("1Cv8.1CD")).unwrap(),
            before,
            "{edit}"
        );
        assert_eq!(fs::read(&backup).unwrap(), b"prior backup", "{edit}");
    }
}
