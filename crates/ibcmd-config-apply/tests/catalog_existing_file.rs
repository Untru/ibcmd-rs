//! Populated ordinary File catalog lifecycle; no platform or external database.
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

use ibcmd_config_apply::restructure::plan::NameAllocation;
use ibcmd_config_apply::{file_apply, restructure::bootstrap::BootstrapProfile, snapshot::file};
use ibcmd_filedb::{Cell, ConfigRow, FieldKind, FileDb, Mutation, Timestamp, open_for_write};
use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
use ibcmd_restructure::names::{DbNames, deflate};
use uuid::Uuid;

#[path = "../../../tests/common/owner_members.rs"]
#[allow(dead_code)]
mod owner_members;

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture() -> Scratch {
    let path = std::env::temp_dir().join(format!("ibcmd-existing-catalog-{}", Uuid::new_v4()));
    fs::create_dir(&path).unwrap();
    let scratch = Scratch(path);
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/file-infobase/empty.1CD.gz")[..],
    )
    .read_to_end(&mut bytes)
    .unwrap();
    fs::write(scratch.0.join("1Cv8.1CD"), bytes).unwrap();
    scratch
}

fn stage(path: &Path, profile: BootstrapProfile, extra: bool) {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let (base, version, catalog) = match profile {
        BootstrapProfile::Platform83 => (
            "empty-xml-8.3.27",
            "2.20",
            "1c-fixtures/coverage/8.3.27.2342/catalogs/native/Catalogs/CovTemplate.xml",
        ),
        BootstrapProfile::Platform85 => (
            "empty-xml-8.5.1",
            "2.21",
            "1c-fixtures/coverage/8.5.1.1529/combined/native/Catalogs/CovTemplate.xml",
        ),
    };
    let base = fixtures.join("file-infobase").join(base);
    let source = path.join("source");
    let config = fs::read_to_string(base.join("Configuration.xml"))
        .unwrap()
        .replace(
            "</ChildObjects>",
            "<Catalog>CovTemplate</Catalog></ChildObjects>",
        );
    let mut files = vec![(
        source.join("Configuration.xml"),
        Arc::new(config.as_bytes().to_vec()),
    )];
    for entry in fs::read_dir(base.join("Languages")).unwrap() {
        let file = entry.unwrap().path();
        if file.extension().is_some_and(|ext| ext == "xml") {
            files.push((
                source.join("Languages").join(file.file_name().unwrap()),
                Arc::new(fs::read(file).unwrap()),
            ));
        }
    }
    let mut children =
        owner_members::attribute_xml(&Uuid::from_u128(0x817001).to_string(), "StableText", true);
    if extra {
        children.push_str(&owner_members::attribute_xml(
            &Uuid::from_u128(0x817002).to_string(),
            "ExtraText",
            true,
        ));
    }
    let catalog = owner_members::append_children(
        &fs::read_to_string(fixtures.join(catalog)).unwrap(),
        &children,
    );
    files.push((
        source.join("Catalogs/CovTemplate.xml"),
        Arc::new(catalog.into_bytes()),
    ));
    let context = DescriptorContext::with_files(&source, version, &files).unwrap();
    let facts = root::configuration_facts(config.as_bytes()).unwrap();
    let mut rows = BTreeMap::from([
        ("root".to_owned(), deflate(&root::root_row(&facts)).unwrap()),
        (
            "version".to_owned(),
            deflate(&root::version_row(&facts).unwrap()).unwrap(),
        ),
    ]);
    for entry in context.index.objects.values() {
        let xml = &files.iter().find(|(p, _)| p == &entry.path).unwrap().1;
        rows.insert(
            entry.uuid.clone(),
            deflate(&compile_descriptor(&entry.kind, &entry.path, xml, &context).unwrap()).unwrap(),
        );
    }
    let names = rows.keys().cloned().collect::<Vec<_>>();
    rows.insert(
        "versions".into(),
        deflate(&root::versions_row(&names, || Uuid::new_v4().to_string())).unwrap(),
    );
    rows.insert("deleted".into(), deflate("\u{feff}0".as_bytes()).unwrap());
    let rows = rows
        .into_iter()
        .map(|(file_name, binary)| ConfigRow {
            file_name,
            part_no: 0,
            creation: Timestamp([0; 7]),
            modified: Timestamp([0; 7]),
            attributes: 0,
            data_size: binary.len() as u64,
            binary,
        })
        .collect::<Vec<_>>();
    open_for_write(path)
        .unwrap()
        .replace("CONFIGSAVE", &rows)
        .unwrap();
}

fn apply_exact(
    path: &Path,
    profile: BootstrapProfile,
) -> anyhow::Result<file_apply::FileApplyReport> {
    let policy = match profile {
        BootstrapProfile::Platform83 => NameAllocation::AppendOnly,
        BootstrapProfile::Platform85 => NameAllocation::Platform85_1529,
    };
    file_apply::apply_with_name_allocation(path, Some(profile), None, policy)
}

fn names(db: &mut FileDb) -> DbNames {
    DbNames::parse_row(
        &db.config_rows("PARAMS")
            .unwrap()
            .iter()
            .find(|r| r.file_name == "DBNames")
            .unwrap()
            .binary,
    )
    .unwrap()
}

#[test]
fn existing_catalog_adds_ordinary_string_preserving_population_and_repeat() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let scratch = fixture();
        stage(&scratch.0, profile, false);
        apply_exact(&scratch.0, profile).unwrap();
        let mut db = FileDb::open(&scratch.0).unwrap();
        let before_names = names(&mut db);
        let owner = before_names
            .entries
            .iter()
            .find(|e| e.kind == "Reference")
            .unwrap();
        let table = format!("_Reference{}", owner.number);
        let original_def = db.table(&table).unwrap().clone();
        drop(db);
        let records = (0..2)
            .map(|ordinal| {
                original_def
                    .fields
                    .iter()
                    .map(|f| match f.kind {
                        FieldKind::Binary => {
                            Cell::Binary(vec![
                                if f.name == "_IDRREF" { 4 + ordinal } else { 0 };
                                f.length as usize
                            ])
                        }
                        FieldKind::RowVersion => Cell::RowVersion([8 + ordinal; 16]),
                        FieldKind::Bool => Cell::Bool(false),
                        FieldKind::Numeric => Cell::Number("0".into()),
                        FieldKind::VarString | FieldKind::FixedString => {
                            Cell::String(match f.name.as_str() {
                                "_CODE" => format!("R0{ordinal}"),
                                "_DESCRIPTION" => format!("row-{ordinal}"),
                                _ => format!("kept α{ordinal}"),
                            })
                        }
                        FieldKind::DateTime => Cell::DateTime(Timestamp([0; 7])),
                        FieldKind::Image => Cell::Binary(Vec::new()),
                        FieldKind::Text => Cell::String(String::new()),
                    })
                    .collect()
            })
            .collect::<Vec<_>>();
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Rows {
                table: &table,
                rows: &records,
            }])
            .unwrap();
        let mut db = FileDb::open(&scratch.0).unwrap();
        let old = db.rows(&table).unwrap();
        db.verify_table_indexes(&table).unwrap();
        drop(db);
        stage(&scratch.0, profile, true);
        let image = scratch.0.join("1Cv8.1CD");
        let backup = ibcmd_filedb::backup_file(&scratch.0);
        let before = fs::read(&image).unwrap();
        let prior_backup = fs::read(&backup).unwrap();
        let result = apply_exact(&scratch.0, profile);
        if result.is_err() {
            assert_eq!(fs::read(&image).unwrap(), before);
            assert_eq!(fs::read(&backup).unwrap(), prior_backup);
        }
        let result = result.unwrap_or_else(|e| panic!("{profile:?}: {e:#}"));
        assert!(!result.nothing_to_apply);
        assert_eq!(result.restructured_tables, 1);
        assert_eq!(fs::read(&backup).unwrap(), before);
        let mut db = FileDb::open(&scratch.0).unwrap();
        let after_names = names(&mut db);
        let added = after_names
            .number_of(&Uuid::from_u128(0x817002).to_string(), "Fld")
            .unwrap();
        let occupied = before_names
            .entries
            .iter()
            .map(|e| e.number)
            .collect::<std::collections::BTreeSet<_>>();
        let expected = match profile {
            BootstrapProfile::Platform83 => before_names.max + 1,
            BootstrapProfile::Platform85 => (owner.number..=before_names.max)
                .find(|n| !occupied.contains(n))
                .unwrap_or(before_names.max + 1),
        };
        assert_eq!(added, expected, "exact-profile ledger allocation");
        println!(
            "{profile:?}: previous max={}, added={added}, rows={}",
            before_names.max,
            old.len()
        );
        assert_eq!(
            after_names.number_of(&Uuid::from_u128(0x817001).to_string(), "Fld"),
            before_names.number_of(&Uuid::from_u128(0x817001).to_string(), "Fld")
        );
        let added_field = format!("_FLD{added}");
        let def = db.table(&table).unwrap().clone();
        let actual = db.rows(&table).unwrap();
        assert_eq!(actual.len(), old.len());
        assert_eq!(def.fields.len(), original_def.fields.len() + 1);
        for (ordinal, (actual, old)) in actual.iter().zip(&old).enumerate() {
            for (field, cell) in def.fields.iter().zip(actual) {
                if field.name == added_field {
                    assert_eq!(cell, &Cell::String(String::new()));
                } else if field.kind == FieldKind::RowVersion {
                    let mut expected = [0; 16];
                    for half in expected.chunks_exact_mut(8) {
                        half[..4].copy_from_slice(&1u32.to_le_bytes());
                        half[4..].copy_from_slice(&(ordinal as u32).to_le_bytes());
                    }
                    assert_eq!(cell, &Cell::RowVersion(expected));
                } else {
                    let slot = original_def
                        .fields
                        .iter()
                        .position(|f| f.name == field.name)
                        .unwrap();
                    assert_eq!(cell, &old[slot]);
                }
            }
        }
        db.verify_table_indexes(&table).unwrap();
        assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
        drop(db);
        let mut session = open_for_write(&scratch.0).unwrap();
        let after = file::read(&mut session).unwrap();
        assert!(after.configuration.validate().unwrap().staged.is_none());
        drop(session);
        let published = fs::read(&image).unwrap();
        assert!(apply_exact(&scratch.0, profile).unwrap().nothing_to_apply);
        assert_eq!(fs::read(&image).unwrap(), published);
        assert_eq!(fs::read(&backup).unwrap(), before);
    }
}

fn assert_refusal(path: &Path, profile: BootstrapProfile, reason: &str) {
    let image = path.join("1Cv8.1CD");
    let backup = ibcmd_filedb::backup_file(path);
    let before = fs::read(&image).unwrap();
    let prior = fs::read(&backup).unwrap();
    let error = apply_exact(path, profile).unwrap_err();
    assert!(
        format!("{error:#}").contains(reason),
        "{profile:?}: {error:#}"
    );
    assert_eq!(fs::read(&image).unwrap(), before);
    assert_eq!(fs::read(&backup).unwrap(), prior);
}

#[test]
fn existing_catalog_refuses_removal_and_wrong_physical_preimage() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let scratch = fixture();
        stage(&scratch.0, profile, true);
        file_apply::apply(&scratch.0, Some(profile)).unwrap();
        stage(&scratch.0, profile, false);
        let expected = match profile {
            BootstrapProfile::Platform83 => {
                "existing File route requires one additive Catalog attribute"
            }
            BootstrapProfile::Platform85 => {
                "1529 reusable-name allocation requires an observed existing plain Catalog own variable-string attribute addition"
            }
        };
        assert_refusal(&scratch.0, profile, expected);

        let scratch = fixture();
        stage(&scratch.0, profile, false);
        file_apply::apply(&scratch.0, Some(profile)).unwrap();
        let mut db = FileDb::open(&scratch.0).unwrap();
        let ids = names(&mut db);
        let table = format!(
            "_Reference{}",
            ids.entries
                .iter()
                .find(|e| e.kind == "Reference")
                .unwrap()
                .number
        );
        let field = format!(
            "_FLD{}",
            ids.number_of(&Uuid::from_u128(0x817001).to_string(), "Fld")
                .unwrap()
        );
        let existing = db.table(&table).unwrap();
        let mut wrong = ibcmd_filedb::TableDefinition {
            name: existing.name.clone(),
            fields: existing.fields.clone(),
            indexes: existing.indexes.clone(),
        };
        wrong
            .fields
            .iter_mut()
            .find(|f| f.name == field)
            .unwrap()
            .length += 1;
        drop(db);
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Define {
                definition: &wrong,
                rows: &[],
            }])
            .unwrap();
        stage(&scratch.0, profile, true);
        assert_refusal(&scratch.0, profile, "differs from old DBSchema");
    }
}

#[test]
fn exact_1529_allocation_refuses_already_occupied_physical_slot() {
    let profile = BootstrapProfile::Platform85;
    let scratch = fixture();
    stage(&scratch.0, profile, false);
    apply_exact(&scratch.0, profile).unwrap();
    let mut db = FileDb::open(&scratch.0).unwrap();
    let ledger = names(&mut db);
    let catalog = ledger
        .entries
        .iter()
        .find(|e| e.kind == "Reference")
        .unwrap();
    let occupied = ledger
        .entries
        .iter()
        .map(|e| e.number)
        .collect::<std::collections::BTreeSet<_>>();
    let next = (catalog.number..=ledger.max)
        .find(|number| !occupied.contains(number))
        .unwrap_or(ledger.max + 1);
    let physical = format!("_Reference{}", catalog.number);
    let table = db.table(&physical).unwrap();
    let mut wrong = ibcmd_filedb::TableDefinition {
        name: table.name.clone(),
        fields: table.fields.clone(),
        indexes: table.indexes.clone(),
    };
    wrong.fields.push(ibcmd_filedb::Field {
        name: format!("_FLD{next}"),
        kind: FieldKind::VarString,
        nullable: false,
        length: 12,
        precision: 0,
        case_insensitive: false,
    });
    drop(db);
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Define {
            definition: &wrong,
            rows: &[],
        }])
        .unwrap();
    stage(&scratch.0, profile, true);
    assert_refusal(
        &scratch.0,
        profile,
        "proposed DBNames allocation is occupied by an actual File field",
    );
}

#[test]
fn existing_catalog_plan_binds_complete_service_postimage_and_physical_source() {
    use ibcmd_config_apply::{portable::plan_change, snapshot::StoredTimestamp};
    use ibcmd_restructure::service_cache::{CACHE_ORDER, DB_NAMES, DB_NAMES_VERSION, SI_VERSIONS};
    let profile = BootstrapProfile::Platform83;
    let scratch = fixture();
    stage(&scratch.0, profile, false);
    file_apply::apply(&scratch.0, Some(profile)).unwrap();
    stage(&scratch.0, profile, true);
    let mut session = open_for_write(&scratch.0).unwrap();
    let source = file::read(&mut session).unwrap();
    let context = file_apply::read_change_context(&mut session, &source, profile).unwrap();
    let plan = plan_change(
        &source.configuration,
        &context,
        &StoredTimestamp::File(Timestamp::now_local().unwrap().0),
    )
    .unwrap();
    let before = source.configuration.fingerprint().unwrap();
    assert_ne!(before, plan.output().fingerprint().unwrap());
    let structural = plan.structural_plan().unwrap();
    assert_eq!(structural.caches.len(), CACHE_ORDER.len() + 1);
    let changed = |name: &str| {
        [DB_NAMES, DB_NAMES_VERSION, SI_VERSIONS]
            .iter()
            .chain(CACHE_ORDER.iter())
            .any(|service| name.eq_ignore_ascii_case(service))
    };
    let untouched = |rows: &[ibcmd_config_apply::snapshot::StoredRow]| {
        rows.iter()
            .filter(|row| !changed(&row.name))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(
        untouched(&source.configuration.params),
        untouched(&plan.output().params)
    );
    let expected = plan.output().fingerprint().unwrap();
    // A populated application record changes the held physical image while
    // leaving the complete configuration snapshot byte-identical.
    drop(session);
    let mut db = FileDb::open(&scratch.0).unwrap();
    let ledger = names(&mut db);
    let catalog = ledger
        .entries
        .iter()
        .find(|entry| entry.kind == "Reference")
        .unwrap();
    let table = format!("_Reference{}", catalog.number);
    let record = db
        .table(&table)
        .unwrap()
        .fields
        .iter()
        .map(|field| match field.kind {
            FieldKind::Binary => Cell::Binary(vec![
                if field.name == "_IDRREF" { 5 } else { 0 };
                field.length as usize
            ]),
            FieldKind::RowVersion => Cell::RowVersion([9; 16]),
            FieldKind::Bool => Cell::Bool(false),
            FieldKind::Numeric => Cell::Number("0".into()),
            FieldKind::VarString | FieldKind::FixedString => Cell::String("a".into()),
            FieldKind::DateTime => Cell::DateTime(Timestamp([0; 7])),
            FieldKind::Image => Cell::Binary(Vec::new()),
            FieldKind::Text => Cell::String(String::new()),
        })
        .collect::<Vec<_>>();
    drop(db);
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Rows {
            table: &table,
            rows: &[record],
        }])
        .unwrap();
    let image = scratch.0.join("1Cv8.1CD");
    let backup = ibcmd_filedb::backup_file(&scratch.0);
    let current = fs::read(&image).unwrap();
    let prior = fs::read(&backup).unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    assert_eq!(
        file::read(&mut session)
            .unwrap()
            .configuration
            .fingerprint()
            .unwrap(),
        before
    );
    assert!(file_apply::apply_plan(session, &source, &plan).is_err());
    assert_eq!(fs::read(&image).unwrap(), current);
    assert_eq!(fs::read(&backup).unwrap(), prior);
    // A new held plan on the real stage can publish its exact postimage.
    let mut session = open_for_write(&scratch.0).unwrap();
    let source = file::read(&mut session).unwrap();
    let context = file_apply::read_change_context(&mut session, &source, profile).unwrap();
    let plan = plan_change(
        &source.configuration,
        &context,
        &StoredTimestamp::File(Timestamp::now_local().unwrap().0),
    )
    .unwrap();
    let expected_new = plan.output().fingerprint().unwrap();
    assert_ne!(expected_new, expected);
    file_apply::apply_plan(session, &source, &plan).unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    let after = file::read(&mut session).unwrap();
    assert_eq!(after.configuration.fingerprint().unwrap(), expected_new);
}
