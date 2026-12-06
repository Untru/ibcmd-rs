use std::{
    fs,
    io::Read,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use ibcmd_config_apply::{
    restructure::bootstrap::BootstrapProfile,
    snapshot::{ActiveConfiguration, StoredTimestamp, file},
};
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
