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
            features: Vec::new(),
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

pub(super) fn fixture(version: Version) -> Option<Vec<u8>> {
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

pub(super) fn setup(bytes: &[u8], tag: &str) -> (TestScratch, PathBuf) {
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
    let candidate = overlay(&active, &base_path, &changed_source, &report, false)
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
    let _export = crate::test_scratch::extension_export_lock();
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
fn existing_file_ordinary_activation_consumes_only_selected_stage() {
    let _export = crate::test_scratch::extension_export_lock();
    for version in [Version::V2_20, Version::V2_21] {
        let Some(original) = fixture(version) else {
            continue;
        };
        let (scratch, db) = setup(&original, "extension-ordinary-apply");
        let engine = ibcmd_cancel::engine();
        let bundle = scratch.join("bundle");
        crate::file_extension_export::export_all(&db, &bundle, Some(version)).unwrap();
        let mut names = fs::read_dir(&bundle)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect::<Vec<_>>();
        names.sort();
        let mut chosen = FileDb::open(&db)
            .unwrap()
            .extension_registry_inventory()
            .unwrap()
            .into_iter()
            .filter(|entry| {
                crate::mssql_extensions::decode_extension_zipped_info(&entry.zipped_info)
                    .is_ok_and(|info| info.active)
            })
            .map(|entry| entry.name)
            .collect::<Vec<_>>();
        chosen.sort();
        assert!(chosen.len() >= 2, "retained active peer fixture census");
        let name = &chosen[0];
        for name in &chosen[..2] {
            edit(&bundle.join(name), version);
        }
        let stage = super::file::stage(
            &db,
            &mut Input::Bundle(SourceBundle::open(&bundle).unwrap()),
            Some(&scratch),
        )
        .unwrap()
        .0;
        assert_eq!(stage.changed, chosen[..2]);
        let (registry, raw_registry, prior_cas, prior_stage, protected, schema) = {
            let mut reader = FileDb::open(&db).unwrap();
            (
                reader.extension_registry_inventory().unwrap(),
                reader.rows("_EXTENSIONSINFO").unwrap(),
                reader.config_rows("CONFIGCAS").unwrap(),
                reader.config_rows("CONFIGCASSAVE").unwrap(),
                ["CONFIG", "CONFIGSAVE", "PARAMS"]
                    .map(|table| (table, reader.config_rows(table).unwrap())),
                [
                    "DBSCHEMA",
                    "SCHEMASTORAGE",
                    "_EXTENSIONSINFONGS",
                    "_EXTENSIONSRESTRUCT",
                    "_EXTENSIONSRESTRUCTNGS",
                ]
                .map(|table| (table, reader.rows(table).unwrap())),
            )
        };
        let selected = registry.iter().find(|entry| &entry.name == name).unwrap();
        let prefix = extension_namespace_prefix(selected.physical_id);
        let selected_root = stage.rows[&format!("{prefix}__configinfo")].clone();
        let old_file = fs::read(&db).unwrap();
        let old_backup = fs::read(ibcmd_filedb::backup_file(&db)).unwrap();
        let (expected_epoch, prior_counter) = {
            let mut locked = ibcmd_filedb::open_for_write(&db).unwrap();
            let state = locked.extension_registry_write_snapshot().unwrap();
            let row = state
                .entries
                .iter()
                .find(|row| row.entry.physical_id == selected.physical_id)
                .unwrap();
            (
                crate::mssql_extensions::update::file_registry_update_epoch(
                    row.row_version,
                    state.record_counter,
                )
                .unwrap(),
                state.record_counter,
            )
        };
        let platform = if version == Version::V2_20 {
            "8.3.27.2214"
        } else {
            "8.5.1.1529"
        };
        let args = [
            "config",
            "apply",
            "--dynamic=disable",
            &format!("--extension={name}"),
            &format!("--platform={platform}"),
            &format!("--db-path={}", db.display()),
        ];
        let args = args
            .iter()
            .map(std::ffi::OsString::from)
            .collect::<Vec<_>>();
        let parsed = crate::dropin::parse::parse_infobase(&args).unwrap();
        let crate::dropin::parse::Invocation::Apply(request) = parsed else {
            panic!("not apply")
        };
        drop(engine);
        let mut protected_report_request = request.clone();
        let protected_report = scratch.join("inside-database-report.json");
        protected_report_request.common.report = Some(protected_report.clone());
        assert_ne!(
            super::super::extension::run_apply(&protected_report_request),
            0
        );
        assert!(!protected_report.exists());
        assert_eq!(fs::read(&db).unwrap(), old_file);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&db)).unwrap(),
            old_backup
        );
        // Real malformed stage on a disposable copy: refuse before publishing
        // the selected graph, retain both original and existing backup.
        {
            let (_invalid_scratch, invalid_db) = setup(&old_file, "extension-invalid-stage");
            let mut bad = prior_stage.clone();
            let row = bad
                .iter_mut()
                .find(|row| row.file_name == format!("{prefix}__configinfo"))
                .unwrap();
            row.binary.clear();
            row.data_size = 0;
            ibcmd_filedb::open_for_write(&invalid_db)
                .unwrap()
                .replace("CONFIGCASSAVE", &bad)
                .unwrap();
            let invalid_before = fs::read(&invalid_db).unwrap();
            let invalid_backup = fs::read(ibcmd_filedb::backup_file(&invalid_db)).unwrap();
            let mut invalid_request = request.clone();
            invalid_request.common.db_path = Some(invalid_db.clone());
            assert_ne!(super::super::extension::run_apply(&invalid_request), 0);
            assert_eq!(fs::read(&invalid_db).unwrap(), invalid_before);
            assert_eq!(
                fs::read(ibcmd_filedb::backup_file(&invalid_db)).unwrap(),
                invalid_backup
            );
        }
        let result = crate::dropin::run_infobase(&args);
        if result != 0 {
            assert_eq!(fs::read(&db).unwrap(), old_file);
            assert_eq!(
                fs::read(ibcmd_filedb::backup_file(&db)).unwrap(),
                old_backup
            );
        }
        assert_eq!(
            result, 0,
            "{version:?} own ordinary File apply should not require cluster or native executable"
        );
        let mut after = FileDb::open(&db).unwrap();
        let rows = after.config_rows("CONFIGCASSAVE").unwrap();
        assert_eq!(
            rows,
            prior_stage
                .iter()
                .filter(|r| !r.file_name.starts_with(&format!("{prefix}__")))
                .cloned()
                .collect::<Vec<_>>()
        );
        assert!(
            !rows
                .iter()
                .any(|row| row.file_name.starts_with(&format!("{prefix}__")))
        );
        assert!(!rows.is_empty(), "peer stage retained");
        let after_registry = after.extension_registry_inventory().unwrap();
        for (table, before) in protected {
            assert_eq!(after.config_rows(table).unwrap(), before);
        }
        for (table, before) in schema {
            assert_eq!(after.rows(table).unwrap(), before);
        }
        let active_cas = after.config_rows("CONFIGCAS").unwrap();
        assert_eq!(&active_cas[..prior_cas.len()], prior_cas.as_slice());
        let expected_new = prior_stage
            .iter()
            .filter(|row| row.file_name.starts_with(&format!("{prefix}__")))
            .map(|row| {
                (
                    format!("{:x}", sha1::Sha1::digest(&row.binary)),
                    row.binary.as_slice(),
                )
            })
            .filter(|(hash, _)| !prior_cas.iter().any(|row| row.file_name == *hash))
            .collect::<BTreeMap<_, _>>();
        assert_eq!(
            active_cas[prior_cas.len()..]
                .iter()
                .map(|row| (row.file_name.clone(), row.binary.as_slice()))
                .collect::<BTreeMap<_, _>>(),
            expected_new
        );
        assert_eq!(after.verify_index("CONFIGCAS").unwrap(), active_cas.len());
        assert_eq!(after.verify_index("CONFIGCASSAVE").unwrap(), rows.len());
        let actual_raw = after.rows("_EXTENSIONSINFO").unwrap();
        for before in &raw_registry {
            let actual = actual_raw.iter().find(|row| row[0] == before[0]).unwrap();
            if before[0] != ibcmd_filedb::Cell::Binary(selected.physical_id.to_vec()) {
                assert_eq!(actual, before);
            } else {
                for (i, (a, b)) in actual.iter().zip(before).enumerate() {
                    if ![3, 6, 9].contains(&i) {
                        assert_eq!(a, b);
                    }
                }
                assert_ne!(
                    actual[3],
                    ibcmd_filedb::Cell::DateTime(ibcmd_filedb::Timestamp([0; 7]))
                );
                assert_eq!(
                    actual[9],
                    ibcmd_filedb::Cell::RowVersion(expected_epoch.new_row_version)
                );
            }
        }
        for peer in &registry {
            let actual = after_registry
                .iter()
                .find(|entry| entry.physical_id == peer.physical_id)
                .unwrap();
            if peer.physical_id != selected.physical_id {
                assert_eq!(actual, peer);
            }
        }
        let decoded = after_registry
            .iter()
            .map(|actual| {
                crate::mssql_extensions::inventory::NativeRegistryEntry::from_fields(
                    actual.physical_id,
                    actual.name.clone(),
                    i64::from(actual.order),
                    i64::from(actual.purpose),
                    i64::from(actual.scope),
                    actual.used_in_distributed_infobase,
                    &actual.zipped_info,
                )
                .unwrap()
            })
            .collect::<Vec<_>>();
        let actual = crate::mssql_extensions::inventory::local_stage_members(&decoded)
            .unwrap()
            .into_iter()
            .find(|(_, id, _)| id == &selected.physical_id)
            .unwrap();
        let expected: [u8; 20] = sha1::Sha1::digest(&selected_root).into();
        assert_eq!(actual.2, expected);
        drop(after);
        {
            let mut locked = ibcmd_filedb::open_for_write(&db).unwrap();
            assert_eq!(
                locked
                    .extension_registry_write_snapshot()
                    .unwrap()
                    .record_counter,
                prior_counter + 1
            );
        }
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), old_file);
        let published = fs::read(&db).unwrap();
        assert_eq!(crate::dropin::run_infobase(&args), 0);
        assert_eq!(fs::read(&db).unwrap(), published);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), old_file);
        let mut peer_request = request.clone();
        peer_request.common.extension = Some(chosen[1].clone());
        assert_eq!(super::super::extension::run_apply(&peer_request), 0);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), published);
        let mut reader = FileDb::open(&db).unwrap();
        assert!(reader.config_rows("CONFIGCASSAVE").unwrap().is_empty());
        drop(reader);
        let _engine = ibcmd_cancel::engine();
        let output = scratch.join("published");
        crate::file_extension_export::export_all(&db, &output, Some(version)).unwrap();
        for name in &names {
            prove_tree(&bundle.join(name), &output.join(name)).unwrap();
        }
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

#[test]
fn named_file_xml_stage_keeps_the_other_extension() {
    let _lock = crate::test_scratch::extension_export_lock();
    let original = fixture(Version::V2_20).unwrap();
    let (scratch, db) = setup(&original, "extension-named-file-xml");
    let bundle = scratch.join("bundle");
    crate::file_extension_export::export_all(&db, &bundle, Some(Version::V2_20)).unwrap();
    let path = fs::read_dir(bundle)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let name = path.file_name().unwrap().to_str().unwrap();
    edit(&path, Version::V2_20);
    let prior = unchanged(&db);
    assert_eq!(named_file_command(&db, name, Some(&path)), 0);
    let mut actual = FileDb::open(&db).unwrap();
    prior(&mut actual);
    let selected = actual
        .extension_registry_inventory()
        .unwrap()
        .into_iter()
        .find(|e| e.name == name)
        .unwrap();
    let prefix = format!("{}__", extension_namespace_prefix(selected.physical_id));
    let rows = actual.config_rows("CONFIGCASSAVE").unwrap();
    assert!(!rows.is_empty());
    assert!(rows.iter().all(|r| r.file_name.starts_with(&prefix)));
}

pub(super) fn named_file_command(db: &Path, name: &str, source: Option<&Path>) -> i32 {
    use crate::dropin::parse::{Invocation, parse_infobase};
    let mut args = vec![
        "config".into(),
        if source.is_some() { "import" } else { "apply" }.into(),
        format!("--extension={name}").into(),
        "--platform=8.3.27.2214".into(),
        format!("--db-path={}", db.display()).into(),
    ];
    if let Some(source) = source {
        args.push(source.as_os_str().to_owned());
    }
    match parse_infobase(&args).unwrap() {
        Invocation::Import(request) => crate::dropin::run_import(request),
        Invocation::Apply(request) => crate::dropin::extension::run_apply(&request),
        _ => panic!("expected import or apply"),
    }
}
