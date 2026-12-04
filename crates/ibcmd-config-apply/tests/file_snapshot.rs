use std::{
    fs,
    io::Read,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use ibcmd_config_apply::snapshot::{ActiveConfiguration, StoredTimestamp, file};
use ibcmd_filedb::{ConfigRow, FileDb, Timestamp, open_for_write};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture(name: &str) -> Scratch {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "ibcmd-file-snapshot-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).unwrap();
    let scratch = Scratch(path);
    let input = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../tests/fixtures/file-infobase/{name}.1CD.gz"));
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(input).unwrap())
        .read_to_end(&mut bytes)
        .unwrap();
    fs::write(scratch.0.join("1Cv8.1CD"), bytes).unwrap();
    scratch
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
fn changing_the_public_semantic_snapshot_cannot_reuse_its_physical_binding() {
    let scratch = fixture("tiny");
    let mut session = open_for_write(&scratch.0).unwrap();
    let mut snapshot = file::read(&mut session).unwrap();
    snapshot.configuration.files.first_mut().unwrap().attributes += 1;
    assert!(snapshot.require_current(&session).is_err());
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

#[test]
fn first_file_apply_refuses_unresolved_cas_even_through_public_plan_executor() {
    use ibcmd_config_apply::{portable::plan_first, restructure::bootstrap::BootstrapOptions};
    for table in ["CONFIGCAS", "CONFIGCASSAVE"] {
        for direct in [false, true] {
            let scratch = staged_tiny();
            let pending = vec![ConfigRow {
                file_name: "orphan-extension-payload".into(),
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
            let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
            fs::write(ibcmd_filedb::backup_file(&scratch.0), b"prior backup").unwrap();
            let result = if direct {
                let mut session = open_for_write(&scratch.0).unwrap();
                let source = file::read(&mut session).unwrap();
                let plan = plan_first(
                    &source.configuration,
                    &BootstrapOptions::default(),
                    &StoredTimestamp::File(Timestamp::now_utc().0),
                )
                .unwrap();
                ibcmd_config_apply::file_apply::apply_plan(session, &source, &plan)
            } else {
                ibcmd_config_apply::file_apply::apply(&scratch.0, None)
            };
            assert!(
                result.is_err(),
                "published {table} pending state via direct={direct}"
            );
            assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
            assert_eq!(
                fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
                b"prior backup"
            );
        }
    }
}

#[test]
fn first_file_apply_rejects_an_untrusted_empty_extension_registry_definition() {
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
                name: "UNTRUSTED".into(),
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
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        fs::write(ibcmd_filedb::backup_file(&scratch.0), b"prior backup").unwrap();
        assert!(
            ibcmd_config_apply::file_apply::apply(&scratch.0, None).is_err(),
            "trusted empty forged registry {table}"
        );
        assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
            b"prior backup"
        );
    }
}

#[test]
fn first_file_apply_refuses_live_extension_registries_and_nonmain_schema_state() {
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
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        fs::write(ibcmd_filedb::backup_file(&scratch.0), b"prior backup").unwrap();
        let error = ibcmd_config_apply::file_apply::apply(&scratch.0, None).unwrap_err();
        assert!(
            format!("{error:#}").contains("unresolved"),
            "{name}: {error:#}"
        );
        assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
            b"prior backup"
        );
    }
}

#[test]
fn an_existing_configuration_snapshot_does_not_blanket_refuse_extension_storage() {
    let scratch = fixture("tiny");
    let pending = vec![ConfigRow {
        file_name: "extension-state".into(),
        part_no: 0,
        creation: Timestamp([0; 7]),
        modified: Timestamp([0; 7]),
        attributes: 0,
        data_size: 1,
        binary: vec![42],
    }];
    open_for_write(&scratch.0)
        .unwrap()
        .replace("CONFIGCASSAVE", &pending)
        .unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    let source = file::read(&mut session).unwrap();
    assert!(matches!(
        source.configuration.validate().unwrap().active,
        ActiveConfiguration::Applied(_)
    ));
}

fn assert_service_epoch(before: &[ConfigRow], after: &[ConfigRow], edited: &[&str]) {
    use ibcmd_restructure::service_cache::{CACHE_ORDER, SI_VERSIONS};
    let find = |rows: &[ConfigRow], name: &str| {
        rows.iter()
            .position(|r| r.file_name.eq_ignore_ascii_case(name) && r.part_no == 0)
            .unwrap()
    };
    let old_map = &before[find(before, SI_VERSIONS)];
    let next_map = &after[find(after, SI_VERSIONS)];
    ibcmd_config_apply::mssql_config_apply::si::validate_cache_versions(&old_map.binary).unwrap();
    ibcmd_config_apply::mssql_config_apply::si::validate_cache_versions(&next_map.binary).unwrap();
    assert_ne!(old_map.binary, next_map.binary);
    assert_eq!(old_map.creation, next_map.creation);
    for &name in CACHE_ORDER {
        let old = &before[find(before, name)];
        let next = &after[find(after, name)];
        assert_eq!(next.creation, next_map.modified);
        assert_eq!(next.modified, next_map.modified);
        if !edited.contains(&name) {
            assert_eq!(old.binary, next.binary);
        }
        assert_eq!(old.attributes, next.attributes);
    }
    assert!(
        before
            .iter()
            .filter(|r| !r.file_name.eq_ignore_ascii_case(SI_VERSIONS)
                && !CACHE_ORDER
                    .iter()
                    .any(|name| r.file_name.eq_ignore_ascii_case(name)))
            .all(|row| after.contains(row))
    );
}

#[test]
fn an_existing_file_module_change_uses_shared_admission_and_advances_mobile_state() {
    use ibcmd_config_apply::restructure::bootstrap::BootstrapProfile;
    let scratch = staged_tiny();
    ibcmd_config_apply::file_apply::apply(&scratch.0, Some(BootstrapProfile::Platform85)).unwrap();
    let (stage, params_before, mobile_before) = stage_module_change(&scratch);
    let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    let result =
        ibcmd_config_apply::file_apply::apply(&scratch.0, Some(BootstrapProfile::Platform85))
            .unwrap();
    assert!(!result.nothing_to_apply);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
        before
    );
    let mut after = FileDb::open(&scratch.0).unwrap();
    assert_eq!(after.config_rows("CONFIG").unwrap(), stage);
    assert!(after.config_rows("CONFIGSAVE").unwrap().is_empty());
    assert_service_epoch(&params_before, &after.config_rows("PARAMS").unwrap(), &[]);
    let mobile = after
        .config_rows("FILES")
        .unwrap()
        .into_iter()
        .find(|row| row.file_name == "MobileVersions.dat")
        .unwrap()
        .binary;
    assert_ne!(mobile, mobile_before);
    assert!(
        String::from_utf8(mobile)
            .unwrap()
            .trim_start_matches('\u{feff}')
            .starts_with("{2,")
    );
}

#[test]
fn a_complete_identical_stage_reuses_its_generation_and_promotes_only_stage_headers() {
    use ibcmd_config_apply::restructure::bootstrap::BootstrapProfile;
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
    let deleted =
        ibcmd_config_apply::mssql_config_apply::versions::deflate_row(b"\xef\xbb\xbf0").unwrap();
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
    assert_service_epoch(&params_before, &after.config_rows("PARAMS").unwrap(), &[]);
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
fn stale_backend_context_cannot_be_rebound_to_a_fresh_semantic_snapshot() {
    use ibcmd_config_apply::{portable::plan_change, restructure::bootstrap::BootstrapProfile};
    use ibcmd_filedb::{Cell, Field, FieldKind, Mutation, TableDefinition};
    let scratch = staged_tiny();
    ibcmd_config_apply::file_apply::apply(&scratch.0, Some(BootstrapProfile::Platform85)).unwrap();
    stage_module_change(&scratch);
    let (context, fingerprint) = {
        let mut session = open_for_write(&scratch.0).unwrap();
        let source = file::read(&mut session).unwrap();
        let context = ibcmd_config_apply::file_apply::read_change_context(
            &mut session,
            &source,
            BootstrapProfile::Platform85,
        )
        .unwrap();
        (context, source.configuration.fingerprint().unwrap())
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
    let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    fs::write(ibcmd_filedb::backup_file(&scratch.0), b"prior backup").unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    let fresh = file::read(&mut session).unwrap();
    assert_eq!(fresh.configuration.fingerprint().unwrap(), fingerprint);
    let plan = plan_change(
        &fresh.configuration,
        &context,
        &StoredTimestamp::File(Timestamp::now_utc().0),
    )
    .unwrap();
    let error = ibcmd_config_apply::file_apply::apply_plan(session, &fresh, &plan).unwrap_err();
    assert!(error.to_string().contains("context"), "{error:#}");
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
        b"prior backup"
    );
}

#[test]
fn existing_registration_facts_are_not_assumed_to_be_empty() {
    use ibcmd_config_apply::restructure::{bootstrap::BootstrapProfile, names::DbNames};
    let scratch = staged_tiny();
    ibcmd_config_apply::file_apply::apply(&scratch.0, Some(BootstrapProfile::Platform85)).unwrap();
    stage_module_change(&scratch);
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
    let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    fs::write(ibcmd_filedb::backup_file(&scratch.0), b"prior backup").unwrap();
    let error =
        ibcmd_config_apply::file_apply::apply(&scratch.0, Some(BootstrapProfile::Platform85))
            .unwrap_err();
    assert!(error.to_string().contains("registration"), "{error:#}");
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
        b"prior backup"
    );
}

#[test]
fn an_existing_module_with_unknown_payload_framing_is_not_published() {
    use ibcmd_config_apply::restructure::bootstrap::BootstrapProfile;
    let scratch = staged_tiny();
    ibcmd_config_apply::file_apply::apply(&scratch.0, Some(BootstrapProfile::Platform85)).unwrap();
    let (mut stage, _, _) = stage_module_change(&scratch);
    let module = stage
        .iter_mut()
        .find(|row| row.file_name == "6d1c2a0e-1cd0-4f00-9a00-000000000001.0")
        .unwrap();
    module.binary = vec![42];
    module.data_size = 1;
    open_for_write(&scratch.0)
        .unwrap()
        .replace("CONFIGSAVE", &stage)
        .unwrap();
    let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    fs::write(ibcmd_filedb::backup_file(&scratch.0), b"prior backup").unwrap();
    assert!(
        ibcmd_config_apply::file_apply::apply(&scratch.0, Some(BootstrapProfile::Platform85))
            .is_err()
    );
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
        b"prior backup"
    );
}

#[test]
fn first_file_publication_preserves_unrelated_records_and_repeat_is_read_only() {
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
    let rows = vec![vec![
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
    let mut actual = FileDb::open(&scratch.0).unwrap();
    assert_eq!(actual.rows("APPLICATIONCONTROL").unwrap(), rows);
    assert_eq!(
        actual.verify_table_indexes("APPLICATIONCONTROL").unwrap(),
        1
    );
    assert!(actual.config_rows("CONFIGSAVE").unwrap().is_empty());
    assert!(
        actual
            .config_rows("PARAMS")
            .unwrap()
            .iter()
            .any(|row| row.file_name == "siVersions")
    );
    drop(actual);
    let active = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    let repeat = ibcmd_config_apply::file_apply::apply(&scratch.0, None).unwrap();
    assert!(repeat.nothing_to_apply);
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
    let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    fs::write(
        ibcmd_filedb::backup_file(&scratch.0),
        b"prior recovery snapshot",
    )
    .unwrap();
    assert!(ibcmd_config_apply::file_apply::apply(&scratch.0, None).is_err());
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
        b"prior recovery snapshot"
    );
}

#[test]
fn publication_plan_cannot_cross_physical_file_identities() {
    use ibcmd_config_apply::{portable::plan_first, restructure::bootstrap::BootstrapOptions};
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
    let before = fs::read(other.0.join("1Cv8.1CD")).unwrap();
    fs::write(
        ibcmd_filedb::backup_file(&other.0),
        b"unrelated prior backup",
    )
    .unwrap();
    let error = ibcmd_config_apply::file_apply::apply_plan(
        open_for_write(&other.0).unwrap(),
        &source,
        &plan,
    )
    .unwrap_err();
    assert!(error.to_string().contains("source snapshot"), "{error:#}");
    assert_eq!(fs::read(other.0.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&other.0)).unwrap(),
        b"unrelated prior backup"
    );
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
        error.to_string().contains("pre-existing backup work file"),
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

fn stage_module_change(scratch: &Scratch) -> (Vec<ConfigRow>, Vec<ConfigRow>, Vec<u8>) {
    let mut db = FileDb::open(&scratch.0).unwrap();
    let mut stage = db.config_rows("CONFIG").unwrap();
    let params_before = db.config_rows("PARAMS").unwrap();
    let mobile_before = db
        .config_rows("FILES")
        .unwrap()
        .into_iter()
        .find(|row| row.file_name == "MobileVersions.dat")
        .unwrap()
        .binary;
    drop(db);
    let module = stage
        .iter_mut()
        .find(|row| row.file_name == "6d1c2a0e-1cd0-4f00-9a00-000000000001.0")
        .unwrap();
    let text =
        String::from_utf8(ibcmd_module_blob::unpack_module_blob_text(&module.binary).unwrap())
            .unwrap();
    let changed = text.replace("Возврат 42;", "Возврат 43;");
    assert_ne!(text, changed);
    module.binary =
        ibcmd_module_blob::pack_module_blob_bytes(changed.as_bytes(), Some(&module.binary), None)
            .unwrap()
            .blob;
    module.data_size = module.binary.len() as u64;
    module.modified = Timestamp::new(2026, 12, 2, 1, 2, 3).unwrap();
    let version = stage
        .iter_mut()
        .find(|row| row.file_name == "versions")
        .unwrap();
    version.binary = ibcmd_module_blob::patch_versions_blob_bytes(
        &version.binary,
        &["6d1c2a0e-1cd0-4f00-9a00-000000000001.0".into()],
        false,
    )
    .unwrap()
    .blob;
    version.data_size = version.binary.len() as u64;
    open_for_write(&scratch.0)
        .unwrap()
        .replace("CONFIGSAVE", &stage)
        .unwrap();
    (stage, params_before, mobile_before)
}

fn stage_form_body(scratch: &Scratch, bytes: Vec<u8>) {
    let mut db = FileDb::open(&scratch.0).unwrap();
    let mut rows = db.config_rows("CONFIG").unwrap();
    drop(db);
    let name = "00dcfeab-7ba1-4a50-996e-4fd693dd0514.0";
    let body = rows.iter_mut().find(|row| row.file_name == name).unwrap();
    body.binary = bytes;
    body.data_size = body.binary.len() as u64;
    let versions = rows
        .iter_mut()
        .find(|row| row.file_name == "versions")
        .unwrap();
    versions.binary =
        ibcmd_module_blob::patch_versions_blob_bytes(&versions.binary, &[name.to_owned()], false)
            .unwrap()
            .blob;
    versions.data_size = versions.binary.len() as u64;
    open_for_write(&scratch.0)
        .unwrap()
        .replace("CONFIGSAVE", &rows)
        .unwrap();
}

#[test]
fn existing_form_publication_refuses_invalid_payload_without_changing_source_or_backup() {
    use ibcmd_config_apply::restructure::{bootstrap::BootstrapProfile, names::deflate};
    for payload in [
        vec![42],
        deflate(&[255]).unwrap(),
        deflate(b"{4,{50},\"\",{0},{0,0},{0,0},{0}}").unwrap(),
    ] {
        let scratch = fixture("default-button");
        stage_form_body(&scratch, payload);
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        let backup = ibcmd_filedb::backup_file(&scratch.0);
        fs::write(&backup, b"earlier valid backup").unwrap();
        let result =
            ibcmd_config_apply::file_apply::apply(&scratch.0, Some(BootstrapProfile::Platform85));
        assert!(result.is_err(), "invalid form was published: {result:?}");
        assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
        assert_eq!(fs::read(backup).unwrap(), b"earlier valid backup");
    }
}

#[test]
fn existing_form_module_change_retains_the_complete_bundle() {
    use ibcmd_config_apply::restructure::{bootstrap::BootstrapProfile, names::deflate};
    let scratch = fixture("default-button");
    let mut db = FileDb::open(&scratch.0).unwrap();
    let row = db
        .config_rows("CONFIG")
        .unwrap()
        .into_iter()
        .find(|row| row.file_name == "00dcfeab-7ba1-4a50-996e-4fd693dd0514.0")
        .unwrap();
    drop(db);
    let plain =
        ibcmd_restructure::configuration_service::inflate_complete_row(&row.binary).unwrap();
    let mut text = String::from_utf8(plain).unwrap();
    let container = ibcmd_form_body::FormBodyContainer::parse(&text).unwrap();
    text.replace_range(container.module_range, "\"// Changed form module\"\n");
    let changed = deflate(text.as_bytes()).unwrap();
    stage_form_body(&scratch, changed.clone());
    ibcmd_config_apply::file_apply::apply(&scratch.0, Some(BootstrapProfile::Platform85)).unwrap();
    let mut db = FileDb::open(&scratch.0).unwrap();
    let published = db
        .config_rows("CONFIG")
        .unwrap()
        .into_iter()
        .find(|row| row.file_name == "00dcfeab-7ba1-4a50-996e-4fd693dd0514.0")
        .unwrap();
    assert_eq!(published.binary, changed);
    assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
}

#[test]
fn existing_help_index_discards_only_documents_with_stale_help_versions() {
    for change_help in [false, true] {
        check_existing_help_fingerprint(change_help, HelpFingerprint::Exact, false);
    }
}

#[test]
fn existing_help_index_does_not_bind_a_stale_version_to_a_form_body() {
    check_existing_help_fingerprint(false, HelpFingerprint::Form, false);
}

#[test]
fn existing_help_index_accepts_a_help_version_shared_with_a_form_body() {
    for change_help in [false, true] {
        check_existing_help_fingerprint(change_help, HelpFingerprint::Shared, false);
    }
}

#[test]
fn existing_help_index_binds_configuration_to_its_module_group() {
    for change_help in [false, true] {
        check_existing_help_fingerprint(change_help, HelpFingerprint::Exact, true);
    }
}

#[test]
fn existing_help_body_changed_under_reused_fingerprint_is_refused() {
    check_existing_help_fingerprint(true, HelpFingerprint::Reused, false);
}

#[derive(Clone, Copy)]
enum HelpFingerprint {
    Exact,
    Form,
    Shared,
    Reused,
}

fn check_existing_help_fingerprint(
    change_help: bool,
    fingerprint: HelpFingerprint,
    configuration_owner: bool,
) {
    use ibcmd_config_apply::restructure::{bootstrap::BootstrapProfile, names::deflate};
    use ibcmd_restructure::{
        configuration_service::inflate_complete_row,
        help_search::{self, HelpDocument, HelpSearchIndex},
        service_cache::{help_search_document_url, help_search_file_names},
    };
    use std::collections::BTreeMap;
    use uuid::Uuid;

    {
        let scratch = fixture("default-button");
        let time = Timestamp::new(2026, 12, 3, 0, 0, 0).unwrap();
        let row = |file_name: String, binary: Vec<u8>| ConfigRow {
            file_name,
            part_no: 0,
            creation: time,
            modified: time,
            attributes: 0,
            data_size: binary.len() as u64,
            binary,
        };
        let help_body = |base64: &str| {
            let body = format!("\u{feff}{{5,1,\"en\",\r\n{{#base64:{base64}}},0}}");
            deflate(body.as_bytes()).unwrap()
        };
        let mut db = FileDb::open(&scratch.0).unwrap();
        let mut active = db.config_rows("CONFIG").unwrap();
        let mut files = db.config_rows("FILES").unwrap();
        drop(db);
        let (owner, help_name) = if configuration_owner {
            use ibcmd_metadata_model::metadata_model::{
                brace::parse_row_strict, root::export::configuration_service_facts,
            };
            let plain = |name: &str| {
                inflate_complete_row(
                    &active
                        .iter()
                        .find(|row| row.file_name == name)
                        .unwrap()
                        .binary,
                )
                .unwrap()
            };
            let root =
                ibcmd_restructure::configuration_service::parse_root_plain(&plain("root")).unwrap();
            let facts = configuration_service_facts(
                &parse_row_strict(&plain(&root.configuration_uuid)).unwrap(),
            )
            .unwrap();
            (facts.uuid, format!("{}.3", facts.module_group_uuid))
        } else {
            let owner = "00dcfeab-7ba1-4a50-996e-4fd693dd0514".to_owned();
            let help_name = format!("{owner}.1");
            (owner, help_name)
        };
        // <html><body>old text</body></html>
        active.push(row(
            help_name.clone(),
            help_body("PGh0bWw+PGJvZHk+b2xkIHRleHQ8L2JvZHk+PC9odG1sPg=="),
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
        let mut parsed = ibcmd_restructure::configuration_service::parse_versions_plain(
            &inflate_complete_row(&versions.binary).unwrap(),
        )
        .unwrap();
        let form_name = format!("{owner}.0");
        if matches!(fingerprint, HelpFingerprint::Shared) {
            // Distinct physical rows may have the same version UUID; its role
            // and declared owner determine which entry binds the document.
            let plain = String::from_utf8(inflate_complete_row(&versions.binary).unwrap()).unwrap();
            let old = format!("\"{form_name}\",{}", parsed.entries[&form_name]);
            let new = format!("\"{form_name}\",{}", parsed.entries[&help_name]);
            assert_eq!(plain.matches(&old).count(), 1);
            *versions = row(
                "versions".into(),
                deflate(plain.replace(&old, &new).as_bytes()).unwrap(),
            );
            parsed = ibcmd_restructure::configuration_service::parse_versions_plain(
                &inflate_complete_row(&versions.binary).unwrap(),
            )
            .unwrap();
            assert_eq!(parsed.entries[&form_name], parsed.entries[&help_name]);
        }
        let fingerprint_name = if matches!(fingerprint, HelpFingerprint::Form) {
            &form_name
        } else {
            &help_name
        };
        let document = HelpDocument {
            id: 9,
            version_le: Uuid::parse_str(&parsed.entries[fingerprint_name])
                .unwrap()
                .to_bytes_le(),
            url: help_search_document_url(&owner),
            title: "Generated form".into(),
            positions: BTreeMap::from([("old".into(), vec![0]), ("text".into(), vec![1])]),
        };
        let index = help_search::encode(std::slice::from_ref(&document)).unwrap();
        let names = help_search_file_names("en").collect::<Vec<_>>();
        files.retain(|row| !names.contains(&row.file_name));
        files.extend(
            names
                .iter()
                .cloned()
                .zip([index.documents, index.postings, index.vocabulary])
                .map(|(name, payload)| row(name, deflate(&payload).unwrap())),
        );
        let shard = row(
            "userDocs_en_0123456789abcdef0123456789abcdef01234567.bin".into(),
            vec![4, 1, 8],
        );
        files.push(shard.clone());
        open_for_write(&scratch.0)
            .unwrap()
            .replace("CONFIG", &active)
            .unwrap();
        open_for_write(&scratch.0)
            .unwrap()
            .replace("FILES", &files)
            .unwrap();
        if change_help {
            let changed = active
                .iter_mut()
                .find(|row| row.file_name == help_name)
                .unwrap();
            // <html><body>new text</body></html>
            *changed = row(
                help_name.clone(),
                help_body("PGh0bWw+PGJvZHk+bmV3IHRleHQ8L2JvZHk+PC9odG1sPg=="),
            );
        }
        let versions = active
            .iter_mut()
            .find(|row| row.file_name == "versions")
            .unwrap();
        let changes = if change_help && !matches!(fingerprint, HelpFingerprint::Reused) {
            vec![help_name]
        } else {
            Vec::new()
        };
        *versions = row(
            "versions".into(),
            ibcmd_module_blob::patch_versions_blob_bytes(&versions.binary, &changes, false)
                .unwrap()
                .blob,
        );
        open_for_write(&scratch.0)
            .unwrap()
            .replace("CONFIGSAVE", &active)
            .unwrap();
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        let result =
            ibcmd_config_apply::file_apply::apply(&scratch.0, Some(BootstrapProfile::Platform85));
        if matches!(fingerprint, HelpFingerprint::Reused) {
            let error = result.unwrap_err();
            assert!(
                format!("{error:#}")
                    .contains("Help body changed without a fresh effective version"),
                "{error:#}"
            );
            assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
            return;
        }
        result.unwrap();
        let after = FileDb::open(&scratch.0)
            .unwrap()
            .config_rows("FILES")
            .unwrap();
        let payload = |name: &str| {
            inflate_complete_row(
                &after
                    .iter()
                    .find(|row| row.file_name == name)
                    .unwrap()
                    .binary,
            )
            .unwrap()
        };
        let index = HelpSearchIndex {
            documents: payload(&names[0]),
            postings: payload(&names[1]),
            vocabulary: payload(&names[2]),
        };
        let expected = if change_help || matches!(fingerprint, HelpFingerprint::Form) {
            Vec::new()
        } else {
            vec![document]
        };
        assert_eq!(help_search::decode(&index).unwrap(), expected);
        assert!(
            after.contains(&shard),
            "a per-SHA HelpSearch shard was rewritten"
        );
    }
}

#[test]
fn existing_file_synonym_publishes_the_registry_without_restructuring() {
    use ibcmd_config_apply::restructure::{
        bootstrap::BootstrapProfile,
        caches::registry::{REGISTRY_ROW, set_synonyms},
        names::deflate,
    };
    use ibcmd_restructure::{
        brace::{Brace, parse_row_strict, serialize_row},
        configuration_service::inflate_complete_row,
        service_cache::SI_VERSIONS,
    };

    fn update_header(node: &mut Brace, owner: &str) -> bool {
        let Some(items) = node.as_list_mut() else {
            return false;
        };
        if items.first().and_then(Brace::as_atom) == Some("3")
            && items
                .get(1)
                .and_then(Brace::as_list)
                .and_then(|identity| identity.get(2))
                .and_then(Brace::as_atom)
                == Some(owner)
        {
            items[3] = Brace::list(vec![
                Brace::num(1),
                Brace::str("en"),
                Brace::str("Updated synthetic synonym"),
            ]);
            return true;
        }
        items.iter_mut().any(|child| update_header(child, owner))
    }

    let scratch = fixture("default-button");
    let owner = "00dcfeab-7ba1-4a50-996e-4fd693dd0514";
    let mut db = FileDb::open(&scratch.0).unwrap();
    let mut active = db.config_rows("CONFIG").unwrap();
    let params = db.config_rows("PARAMS").unwrap();
    drop(db);
    let descriptor = active
        .iter_mut()
        .find(|row| row.file_name == owner)
        .unwrap();
    let mut native = parse_row_strict(&inflate_complete_row(&descriptor.binary).unwrap()).unwrap();
    assert!(update_header(&mut native, owner));
    descriptor.binary = deflate(&serialize_row(&native)).unwrap();
    descriptor.data_size = descriptor.binary.len() as u64;
    let versions = active
        .iter_mut()
        .find(|row| row.file_name == "versions")
        .unwrap();
    versions.binary =
        ibcmd_module_blob::patch_versions_blob_bytes(&versions.binary, &[owner.into()], false)
            .unwrap()
            .blob;
    versions.data_size = versions.binary.len() as u64;
    open_for_write(&scratch.0)
        .unwrap()
        .replace("CONFIGSAVE", &active)
        .unwrap();
    let previous = params
        .iter()
        .find(|row| row.file_name.eq_ignore_ascii_case(REGISTRY_ROW))
        .unwrap();
    let (expected, changed) = set_synonyms(
        &inflate_complete_row(&previous.binary).unwrap(),
        &[(
            owner.to_owned(),
            vec![("en".into(), "Updated synthetic synonym".into())],
        )],
    )
    .unwrap();
    assert_eq!(changed, 1);
    let result =
        ibcmd_config_apply::file_apply::apply(&scratch.0, Some(BootstrapProfile::Platform85))
            .unwrap();
    assert!(!result.nothing_to_apply);
    let mut published = FileDb::open(&scratch.0).unwrap();
    assert!(published.config_rows("CONFIGSAVE").unwrap().is_empty());
    let after = published.config_rows("PARAMS").unwrap();
    let registry = after
        .iter()
        .find(|row| row.file_name.eq_ignore_ascii_case(REGISTRY_ROW))
        .unwrap();
    assert_eq!(inflate_complete_row(&registry.binary).unwrap(), expected);
    let old_versions = params
        .iter()
        .find(|row| row.file_name.eq_ignore_ascii_case(SI_VERSIONS))
        .unwrap();
    let new_versions = after
        .iter()
        .find(|row| row.file_name.eq_ignore_ascii_case(SI_VERSIONS))
        .unwrap();
    assert_ne!(old_versions.binary, new_versions.binary);
    assert_service_epoch(&params, &after, &[REGISTRY_ROW]);
}

#[test]
fn existing_plain_module_requires_a_complete_deflate_stream() {
    use ibcmd_config_apply::restructure::bootstrap::{BootstrapProfile, validate_module_payload};
    let text = b"\xEF\xBB\xBFProcedure P()\r\nEndProcedure";
    let length = u16::try_from(text.len()).unwrap();
    let mut complete = vec![1]; // A final, uncompressed DEFLATE block.
    complete.extend_from_slice(&length.to_le_bytes());
    complete.extend_from_slice(&(!length).to_le_bytes());
    complete.extend_from_slice(text);
    validate_module_payload(&complete).unwrap();
    let mut incomplete = complete.clone();
    incomplete[0] = 0; // The promised next/final block is absent.
    let mut trailing = complete;
    trailing.extend_from_slice(b"trailing junk");
    for payload in [incomplete, trailing] {
        let scratch = fixture("tiny");
        let (mut stage, _, _) = stage_module_change(&scratch);
        let module = stage
            .iter_mut()
            .find(|row| row.file_name == "6d1c2a0e-1cd0-4f00-9a00-000000000001.0")
            .unwrap();
        module.binary = payload;
        module.data_size = module.binary.len() as u64;
        open_for_write(&scratch.0)
            .unwrap()
            .replace("CONFIGSAVE", &stage)
            .unwrap();
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        let backup = ibcmd_filedb::backup_file(&scratch.0);
        fs::write(&backup, b"earlier valid backup").unwrap();
        let result =
            ibcmd_config_apply::file_apply::apply(&scratch.0, Some(BootstrapProfile::Platform85));
        assert!(
            result.is_err(),
            "incomplete module was published: {result:?}"
        );
        assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
        assert_eq!(fs::read(backup).unwrap(), b"earlier valid backup");
    }
}

#[test]
fn existing_metadata_rows_require_complete_compression_before_publication() {
    use ibcmd_config_apply::restructure::bootstrap::BootstrapProfile;
    for name in ["root", "version", "6d1c2a0e-1cd0-4f00-9a00-000000000001"] {
        let scratch = fixture("tiny");
        let (mut stage, _, _) = stage_module_change(&scratch);
        let row = stage.iter_mut().find(|row| row.file_name == name).unwrap();
        let plain =
            ibcmd_restructure::configuration_service::inflate_complete_row(&row.binary).unwrap();
        let length = u16::try_from(plain.len()).unwrap();
        let mut incomplete = vec![0];
        incomplete.extend_from_slice(&length.to_le_bytes());
        incomplete.extend_from_slice(&(!length).to_le_bytes());
        incomplete.extend_from_slice(&plain);
        row.binary = incomplete;
        row.data_size = row.binary.len() as u64;
        open_for_write(&scratch.0)
            .unwrap()
            .replace("CONFIGSAVE", &stage)
            .unwrap();
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        let backup = ibcmd_filedb::backup_file(&scratch.0);
        fs::write(&backup, b"earlier valid backup").unwrap();
        let result =
            ibcmd_config_apply::file_apply::apply(&scratch.0, Some(BootstrapProfile::Platform85));
        assert!(
            result.is_err(),
            "incomplete {name} was published: {result:?}"
        );
        assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
        assert_eq!(fs::read(backup).unwrap(), b"earlier valid backup");
    }
}

fn add_configuration_body(scratch: &Scratch, suffix: &str, plain: &[u8]) -> (String, Vec<u8>) {
    use ibcmd_config_apply::restructure::plan::configuration_uuid;
    use ibcmd_metadata_model::metadata_model::{
        brace::parse_row, root::export::configuration_service_facts,
    };
    let mut db = FileDb::open(&scratch.0).unwrap();
    let mut rows = db.config_rows("CONFIG").unwrap();
    drop(db);
    let root = rows.iter().find(|row| row.file_name == "root").unwrap();
    let owner = configuration_uuid(&root.binary).unwrap();
    let descriptor = rows.iter().find(|row| row.file_name == owner).unwrap();
    let descriptor_plain =
        ibcmd_restructure::configuration_service::inflate_complete_row(&descriptor.binary).unwrap();
    let facts = configuration_service_facts(&parse_row(&descriptor_plain).unwrap()).unwrap();
    let name = format!("{}.{suffix}", facts.module_group_uuid);
    let mut asset = rows[0].clone();
    asset.file_name = name.clone();
    asset.binary = ibcmd_module_blob::deflate_raw(plain).unwrap();
    asset.data_size = asset.binary.len() as u64;
    let expected = asset.binary.clone();
    rows.push(asset);
    let versions = rows
        .iter_mut()
        .find(|row| row.file_name == "versions")
        .unwrap();
    versions.binary = ibcmd_module_blob::patch_versions_blob_bytes_allowing_additions(
        &versions.binary,
        std::slice::from_ref(&name),
        false,
    )
    .unwrap()
    .blob;
    versions.data_size = versions.binary.len() as u64;
    open_for_write(&scratch.0)
        .unwrap()
        .replace("CONFIG", &rows)
        .unwrap();
    (name, expected)
}

#[test]
fn an_existing_module_change_preserves_a_typed_main_section_command_interface() {
    use ibcmd_config_apply::restructure::bootstrap::BootstrapProfile;
    let scratch = fixture("tiny");
    let plain =
        ibcmd_compiler_families::compiler::bodies::command_interface::command_interface_plaintext(
            &Default::default(),
        )
        .unwrap();
    let (name, _) = add_configuration_body(&scratch, "9", &plain);
    let (mut stage, _, _) = stage_module_change(&scratch);
    let mut changed_plain = plain;
    changed_plain.push(b'\n');
    let expected = ibcmd_module_blob::deflate_raw(&changed_plain).unwrap();
    let body = stage.iter_mut().find(|row| row.file_name == name).unwrap();
    assert_ne!(body.binary, expected);
    body.binary = expected.clone();
    body.data_size = body.binary.len() as u64;
    open_for_write(&scratch.0)
        .unwrap()
        .replace("CONFIGSAVE", &stage)
        .unwrap();
    ibcmd_config_apply::file_apply::apply(&scratch.0, Some(BootstrapProfile::Platform85)).unwrap();
    let mut db = FileDb::open(&scratch.0).unwrap();
    let published = db.config_rows("CONFIG").unwrap();
    assert_eq!(
        published
            .iter()
            .find(|row| row.file_name == name)
            .unwrap()
            .binary,
        expected
    );
}

#[test]
fn known_opaque_bodies_require_an_identical_active_preimage() {
    use ibcmd_config_apply::restructure::bootstrap::BootstrapProfile;
    for change in ["same", "payload", "attributes"] {
        let scratch = fixture("tiny");
        let (name, expected) = add_configuration_body(&scratch, "4", b"retained opaque payload");
        let (mut stage, _, _) = stage_module_change(&scratch);
        if change != "same" {
            let body = stage.iter_mut().find(|row| row.file_name == name).unwrap();
            if change == "payload" {
                body.binary = ibcmd_module_blob::deflate_raw(b"different opaque payload").unwrap();
                body.data_size = body.binary.len() as u64;
            } else {
                body.attributes ^= 1;
            }
            open_for_write(&scratch.0)
                .unwrap()
                .replace("CONFIGSAVE", &stage)
                .unwrap();
        }
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        let backup = ibcmd_filedb::backup_file(&scratch.0);
        fs::write(&backup, b"earlier valid backup").unwrap();
        let result =
            ibcmd_config_apply::file_apply::apply(&scratch.0, Some(BootstrapProfile::Platform85));
        if change != "same" {
            assert!(result.is_err());
            assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
            assert_eq!(fs::read(backup).unwrap(), b"earlier valid backup");
        } else {
            result.unwrap();
            let mut db = FileDb::open(&scratch.0).unwrap();
            let published = db.config_rows("CONFIG").unwrap();
            assert_eq!(
                published
                    .iter()
                    .find(|row| row.file_name == name)
                    .unwrap()
                    .binary,
                expected
            );
            assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
        }
    }
}
