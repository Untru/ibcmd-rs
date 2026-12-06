use super::*;
use crate::test_scratch::TestScratch;
use ibcmd_filedb::FileDb;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};

const FROZEN_85_SHA256: &str = "be6b7623e6e806546347f9b1bd401de3ce5c92ccadda9ba7538e0326e4bb9234";

/// Synthetic packed plan for the held SQL transport tests; not a prepared or
/// installed real registry, and not a substitute for the real File source proof.
pub(super) fn synthetic_plan(version: Version) -> StagePlan {
    use ibcmd_mssql_extensions::mssql_extension_stage::ConfigInfoIdentity;
    let mut plan = StagePlan::default();
    for n in 1..=2u128 {
        let name = format!("peer{n}");
        let identity = ConfigInfoIdentity {
            storage_format: if version == Version::V2_20 {
                Layout::SOURCE_8327_FORMAT
            } else {
                Layout::SOURCE_851529_FORMAT
            },
            configuration_id: uuid::Uuid::from_u128(n),
            descriptor: vec![0x12],
        };
        let rows = [
            ExtensionStageRow::new(
                identity.configuration_id.to_string(),
                crate::module_blob::deflate_raw(
                    format!("synthetic ordinary root {version:?} {n}").as_bytes(),
                )
                .unwrap(),
            ),
            ExtensionStageRow::new(
                format!("{}.0", identity.configuration_id),
                crate::module_blob::deflate_raw(b"synthetic ordinary body").unwrap(),
            ),
        ];
        let manifest = generate_source_configinfo_manifest(
            &identity,
            &rows,
            Layout::source_content_name,
            &mut || Ok(()),
        )
        .unwrap();
        let archive = Archive::admit(
            rows.into_iter()
                .map(|row| (row.logical_name, row.binary_data))
                .chain(std::iter::once((
                    "configinfo".to_owned(),
                    crate::module_blob::deflate_raw(&manifest).unwrap(),
                ))),
        )
        .unwrap();
        let prefix = extension_namespace_prefix([n as u8; 16]);
        for (key, bytes) in archive.rows {
            assert!(
                plan.rows
                    .insert(format!("{prefix}__{key}"), bytes)
                    .is_none()
            );
        }
        plan.changed.push(name);
    }
    plan
}

fn fixture(version: Version) -> Option<Vec<u8>> {
    if version == Version::V2_20 {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/file-infobase/extensions-8327/applied.1CD.gz");
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(fs::File::open(path).unwrap())
            .read_to_end(&mut bytes)
            .unwrap();
        Some(bytes)
    } else {
        let path = std::env::var_os("IBCMD_TEST_903_FROZEN_85")?;
        let bytes = fs::read(&path).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), FROZEN_85_SHA256);
        Some(bytes)
    }
}

fn setup(bytes: &[u8], tag: &str) -> (TestScratch, PathBuf) {
    let scratch = TestScratch::new(tag);
    let db = scratch.join("1Cv8.1CD");
    fs::write(&db, bytes).unwrap();
    (scratch, db)
}

fn edit(source: &Path, version: Version) {
    if version == Version::V2_20 {
        let path = walkdir::WalkDir::new(source)
            .into_iter()
            .map(Result::unwrap)
            .find(|entry| {
                entry.file_type().is_file()
                    && entry.path().extension().is_some_and(|ext| ext == "bsl")
            })
            .unwrap()
            .into_path();
        fs::OpenOptions::new()
            .append(true)
            .open(path)
            .unwrap()
            .write_all(b"\r\n// ordinary atomic source peer\r\n")
            .unwrap();
    } else {
        let path = source.join("Configuration.xml");
        let before = fs::read_to_string(&path).unwrap();
        let updated = if before.contains("<Version/>") {
            before.replace("<Version/>", "<Version>1.0.903</Version>")
        } else {
            before.replace("<Version></Version>", "<Version>1.0.903</Version>")
        };
        assert_ne!(updated, before, "measured blank Version control");
        fs::write(path, updated).unwrap();
    }
}

fn check_publication(db: &Path, before: &[u8], prior: impl FnOnce(&mut FileDb), plan: &StagePlan) {
    assert_eq!(fs::read(ibcmd_filedb::backup_file(db)).unwrap(), before);
    let mut actual = FileDb::open(db).unwrap();
    prior(&mut actual);
    let rows = actual.config_rows("CONFIGCASSAVE").unwrap();
    assert_eq!(rows.len(), plan.rows.len());
    assert_eq!(actual.verify_index("CONFIGCASSAVE").unwrap(), rows.len());
    let clock = rows[0].creation;
    for row in rows {
        assert_eq!(row.binary, plan.rows[&row.file_name]);
        assert_eq!(row.part_no, 0);
        assert_eq!(row.attributes, 0);
        assert_eq!(row.data_size, row.binary.len() as u64);
        assert_eq!((row.creation, row.modified), (clock, clock));
    }
}

fn unchanged(db: &Path) -> impl FnOnce(&mut FileDb) {
    let tables = ["CONFIG", "CONFIGSAVE", "CONFIGCAS", "PARAMS"];
    let mut original = FileDb::open(db).unwrap();
    let rows = tables
        .iter()
        .map(|name| original.config_rows(name).unwrap())
        .collect::<Vec<_>>();
    let registry = original.extension_registry_inventory().unwrap();
    let schema = ["DBSCHEMA", "SCHEMASTORAGE"].map(|name| (name, original.rows(name).unwrap()));
    move |actual| {
        for (table, expected) in tables.into_iter().zip(rows) {
            assert_eq!(actual.config_rows(table).unwrap(), expected);
        }
        for (table, expected) in schema {
            assert_eq!(actual.rows(table).unwrap(), expected);
        }
        assert_eq!(actual.extension_registry_inventory().unwrap(), registry);
    }
}

fn file_bundle_cycle(version: Version, original: &[u8]) {
    let (scratch, db) = setup(original, "extension-bundle-import");
    let temp = scratch.join("temp");
    fs::create_dir(&temp).unwrap();
    let bundle = scratch.join("bundle");
    crate::file_extension_export::export_all(&db, &bundle, Some(version)).unwrap();
    let plan = super::file::stage(
        &db,
        &mut Input::Bundle(SourceBundle::open(&bundle).unwrap()),
        Some(&temp),
    )
    .unwrap();
    assert!(plan.0.changed.is_empty() && plan.1.is_none());
    assert_eq!(fs::read(&db).unwrap(), original);
    let mut names = fs::read_dir(&bundle)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect::<Vec<_>>();
    names.sort();
    assert!(names.len() >= 2);
    for name in &names[..2] {
        edit(&bundle.join(name), version);
    }
    // A late invalid peer must prevent publication of an earlier valid edit.
    let invalid = bundle.join(&names[1]).join("unclassified.xml");
    fs::write(&invalid, b"unknown").unwrap();
    assert!(
        super::file::stage(
            &db,
            &mut Input::Bundle(SourceBundle::open(&bundle).unwrap()),
            Some(&temp)
        )
        .is_err()
    );
    assert_eq!(fs::read(&db).unwrap(), original);
    assert!(!ibcmd_filedb::backup_file(&db).exists());
    assert_eq!(fs::read_dir(&temp).unwrap().count(), 0);
    fs::remove_file(invalid).unwrap();
    let retain = unchanged(&db);
    let (plan, backup) = super::file::stage(
        &db,
        &mut Input::Bundle(SourceBundle::open(&bundle).unwrap()),
        Some(&temp),
    )
    .unwrap();
    assert!(backup.is_some());
    assert_eq!(plan.changed, names[..2]);
    assert_eq!(plan.unchanged, names[2..]);
    assert_eq!(
        plan.rows
            .keys()
            .filter(|name| name.ends_with("__configinfo"))
            .count(),
        2
    );
    check_publication(&db, original, retain, &plan);
    let prepared = fs::read(&db).unwrap();
    let backup = fs::read(ibcmd_filedb::backup_file(&db)).unwrap();
    assert!(
        super::file::stage(
            &db,
            &mut Input::Bundle(SourceBundle::open(&bundle).unwrap()),
            Some(&temp)
        )
        .is_err()
    );
    assert_eq!(fs::read(&db).unwrap(), prepared);
    assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), backup);
    assert_eq!(fs::read_dir(temp).unwrap().count(), 0);
}

fn file_named_cycle(version: Version, original: &[u8]) {
    let (scratch, db) = setup(original, "extension-cfe-stage");
    let temp = scratch.join("temp");
    fs::create_dir(&temp).unwrap();
    let bundle = scratch.join("bundle");
    crate::file_extension_export::export_all(&db, &bundle, Some(version)).unwrap();
    let mut names = fs::read_dir(&bundle)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect::<Vec<_>>();
    names.sort();
    let name = names[0].clone();
    let mut reader = FileDb::open(&db).unwrap();
    let (active, base) =
        super::super::extension_save::capture_file_export(&mut reader, &name, Some(version))
            .unwrap();
    drop(reader);
    let active = Archive::from_active(active).unwrap();
    let base_path = scratch.join("active");
    let report = active
        .render(&base_path, base.clone(), "storage:file-configcas")
        .unwrap();
    let original_cfe = scratch.join("original.cfe");
    super::super::extension_save::write_test_cfe(copy_rows(&active.rows).unwrap(), &original_cfe)
        .unwrap();
    let mut source = SourceCfe::open(&original_cfe).unwrap();
    let archive = source.decode().unwrap();
    let (no_op, backup) = super::file::stage(
        &db,
        &mut Input::Named {
            name: name.clone(),
            source,
            archive,
        },
        Some(&temp),
    )
    .unwrap();
    assert!(no_op.changed.is_empty() && backup.is_none());
    assert_eq!(fs::read(&db).unwrap(), original);
    let changed_source = bundle.join(&name);
    edit(&changed_source, version);
    let candidate = overlay(&active, &base_path, &changed_source, &report)
        .unwrap()
        .unwrap();
    let changed_cfe = scratch.join("changed.cfe");
    super::super::extension_save::write_test_cfe(copy_rows(&candidate.rows).unwrap(), &changed_cfe)
        .unwrap();
    let mut source = SourceCfe::open(&changed_cfe).unwrap();
    let archive = source.decode().unwrap();
    let retain = unchanged(&db);
    let (plan, backup) = super::file::stage(
        &db,
        &mut Input::Named {
            name: name.clone(),
            source,
            archive,
        },
        Some(&temp),
    )
    .unwrap();
    assert_eq!(plan.changed, [name]);
    assert!(backup.is_some());
    assert_eq!(
        plan.rows
            .keys()
            .filter(|name| name.ends_with("__configinfo"))
            .count(),
        1
    );
    check_publication(&db, original, retain, &plan);
    assert_eq!(fs::read_dir(temp).unwrap().count(), 0);
}

#[test]
fn existing_file_bundle_and_named_cfe_stage_atomically() {
    let _engine = ibcmd_cancel::engine();
    for version in [Version::V2_20, Version::V2_21] {
        let Some(bytes) = fixture(version) else {
            eprintln!(
                "external frozen modern File control not supplied; only tracked 27 proof runs"
            );
            continue;
        };
        file_bundle_cycle(version, &bytes);
        file_named_cycle(version, &bytes);
    }
}

#[test]
fn complete_source_census_and_bound_copy_reject_changed_or_unowned_paths() {
    let _engine = ibcmd_cancel::engine();
    let scratch = TestScratch::new("extension-source-census");
    let source = scratch.join("input");
    fs::create_dir_all(source.join("One")).unwrap();
    let root = source.join("One/Configuration.xml");
    fs::write(&root, b"<MetaDataObject version=\"2.20\"/>").unwrap();
    let captured = SourceBundle::open(&source).unwrap();
    fs::write(&root, b"<MetaDataObject version=\"2.21\"/>").unwrap();
    assert!(captured.verify().is_err());
    assert!(captured.copy_child("One", &scratch.join("copy")).is_err());
    fs::create_dir(source.join("Empty")).unwrap();
    assert!(SourceBundle::open(&source).is_err());
}
