use ibcmd_filedb::{
    Cell, Field, FieldKind, FileDb, IndexDefinition, IndexField, Mutation, TableDefinition,
    backup_file, open_for_write,
};
use std::{
    fs,
    io::Read,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn fixture() -> Scratch {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "ibcmd-general-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&root).unwrap();
    let scratch = Scratch(root);
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/file-infobase/tiny.1CD.gz");
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(source).unwrap())
        .read_to_end(&mut bytes)
        .unwrap();
    fs::write(scratch.0.join("1Cv8.1CD"), bytes).unwrap();
    scratch
}

#[test]
fn native_schema_rows_are_typed_and_publish_with_configuration() {
    let scratch = fixture();
    let original = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    let mut db = FileDb::open(&scratch.0).unwrap();
    let mut schema = db.rows("SCHEMASTORAGE").unwrap();
    let mut dbschema = db.rows("DBSCHEMA").unwrap();
    assert_eq!(schema.len(), 1);
    assert_eq!(
        &schema[0][..2],
        &[Cell::Number("0".into()), Cell::Number("100".into())]
    );
    assert_eq!(schema[0][2], dbschema[0][0]);
    let config = db.config_rows("CONFIG").unwrap();
    let params = db.config_rows("PARAMS").unwrap();
    drop(db);
    schema[0][2] = Cell::Binary(b"new schema".to_vec());
    dbschema[0][0] = schema[0][2].clone();
    let reports = open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[
            Mutation::Config {
                table: "CONFIGSAVE",
                rows: &config,
            },
            Mutation::Rows {
                table: "SCHEMASTORAGE",
                rows: &schema,
            },
            Mutation::Rows {
                table: "DBSCHEMA",
                rows: &dbschema,
            },
        ])
        .unwrap();
    assert_eq!(reports.len(), 3);
    assert_eq!(fs::read(backup_file(&scratch.0)).unwrap(), original);
    let mut db = FileDb::open(&scratch.0).unwrap();
    assert_eq!(db.rows("SCHEMASTORAGE").unwrap(), schema);
    assert_eq!(db.rows("DBSCHEMA").unwrap(), dbschema);
    assert_eq!(db.config_rows("CONFIGSAVE").unwrap(), config);
    assert_eq!(db.config_rows("PARAMS").unwrap(), params);
    assert_eq!(db.verify_table_indexes("SCHEMASTORAGE").unwrap(), 1);
}

fn sample_table() -> TableDefinition {
    let field = |name: &str, kind, length| Field {
        name: name.into(),
        kind,
        nullable: false,
        length,
        precision: 0,
        case_insensitive: false,
    };
    TableDefinition {
        name: "TESTDATA".into(),
        fields: vec![
            field("ID", FieldKind::Binary, 16),
            field("VALUE", FieldKind::Numeric, 10),
            field("PAYLOAD", FieldKind::Image, 0),
        ],
        indexes: vec![
            IndexDefinition {
                name: "BYID".into(),
                unique: true,
                fields: vec![IndexField {
                    name: "ID".into(),
                    length: 16,
                }],
            },
            IndexDefinition {
                name: "BYVALUE".into(),
                unique: false,
                fields: vec![IndexField {
                    name: "VALUE".into(),
                    length: 0,
                }],
            },
        ],
    }
}

#[test]
fn reserved_names_and_existing_name_aliases_cannot_be_redefined() {
    for name in ["config", "Params", "configsave", "dbschema"] {
        let scratch = fixture();
        let original = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        fs::write(backup_file(&scratch.0), b"prior backup").unwrap();
        let mut definition = sample_table();
        definition.name = name.into();
        let result = open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Define {
                definition: &definition,
                rows: &[],
            }]);
        assert!(result.is_err(), "accepted native name alias {name}");
        assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), original);
        assert_eq!(fs::read(backup_file(&scratch.0)).unwrap(), b"prior backup");
    }
}

#[test]
fn unsupported_index_prefix_lengths_do_not_publish_a_different_key() {
    for string in [false, true] {
        let scratch = fixture();
        let original = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        let mut definition = sample_table();
        definition.fields[0].kind = if string {
            FieldKind::VarString
        } else {
            FieldKind::Binary
        };
        definition.fields[0].length = 2;
        definition.fields[0].case_insensitive = string;
        definition.indexes[0].fields[0].length = if string { 3 } else { 1 };
        let result = open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Define {
                definition: &definition,
                rows: &[],
            }]);
        assert!(
            result.is_err(),
            "accepted unsupported prefix (string={string})"
        );
        assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), original);
    }
}

#[test]
fn create_grow_change_and_drop_tables_preserve_other_records() {
    let scratch = fixture();
    let definition = sample_table();
    let rows: Vec<_> = (0..1200u32)
        .map(|n| {
            let mut id = vec![0; 16];
            id[..4].copy_from_slice(&n.to_be_bytes());
            vec![
                Cell::Binary(id),
                Cell::Number((n % 10).to_string()),
                Cell::Binary(vec![(n % 251) as u8; 400]),
            ]
        })
        .collect();
    let config = FileDb::open(&scratch.0)
        .unwrap()
        .config_rows("CONFIG")
        .unwrap();
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Define {
            definition: &definition,
            rows: &rows,
        }])
        .unwrap();
    let mut db = FileDb::open(&scratch.0).unwrap();
    assert_eq!(db.rows("TESTDATA").unwrap(), rows);
    assert_eq!(db.verify_table_indexes("TESTDATA").unwrap(), rows.len() * 2);
    assert_eq!(db.config_rows("CONFIG").unwrap(), config);
    drop(db);
    let mut changed = definition.clone();
    changed.fields.push(Field {
        name: "FLAG".into(),
        kind: FieldKind::Bool,
        nullable: true,
        length: 0,
        precision: 0,
        case_insensitive: false,
    });
    let small = vec![vec![
        Cell::Binary(vec![1; 16]),
        Cell::Number("42".into()),
        Cell::Binary(b"value".to_vec()),
        Cell::Null,
    ]];
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Define {
            definition: &changed,
            rows: &small,
        }])
        .unwrap();
    assert_eq!(
        FileDb::open(&scratch.0).unwrap().rows("TESTDATA").unwrap(),
        small
    );
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Drop { table: "TESTDATA" }])
        .unwrap();
    let mut db = FileDb::open(&scratch.0).unwrap();
    assert!(db.table("TESTDATA").is_none());
    assert_eq!(db.config_rows("CONFIG").unwrap(), config);
}

#[test]
fn a_later_invalid_general_target_preserves_database_and_prior_backup() {
    let scratch = fixture();
    let original = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    fs::write(backup_file(&scratch.0), b"prior backup").unwrap();
    let definition = sample_table();
    let invalid = vec![vec![
        Cell::Binary(vec![0; 15]),
        Cell::Number("0".into()),
        Cell::Binary(vec![]),
    ]];
    let schema = vec![vec![Cell::Binary(b"changed".to_vec())]];
    let error = open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[
            Mutation::Rows {
                table: "DBSCHEMA",
                rows: &schema,
            },
            Mutation::Define {
                definition: &definition,
                rows: &invalid,
            },
        ])
        .unwrap_err();
    assert!(error.to_string().contains("ID"), "{error}");
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), original);
    assert_eq!(fs::read(backup_file(&scratch.0)).unwrap(), b"prior backup");
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 2);
}

#[test]
fn native_general_records_and_nonempty_indexes_decode_without_layout_guesses() {
    let scratch = fixture();
    let mut db = FileDb::open(&scratch.0).unwrap();
    let names: Vec<_> = db.tables().map(|table| table.name.clone()).collect();
    for name in names {
        db.rows(&name)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        db.verify_table_indexes(&name)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
    }
}

#[test]
fn case_insensitive_text_indexes_publish_and_reopen_with_empty_and_long_values() {
    let scratch = fixture();
    let definition = TableDefinition {
        name: "TESTTEXT".into(),
        fields: vec![
            Field {
                name: "VALUE".into(),
                kind: FieldKind::VarString,
                nullable: false,
                length: 130,
                precision: 0,
                case_insensitive: true,
            },
            Field {
                name: "ID".into(),
                kind: FieldKind::Binary,
                nullable: false,
                length: 16,
                precision: 0,
                case_insensitive: false,
            },
        ],
        indexes: vec![IndexDefinition {
            name: "BYVALUE".into(),
            unique: true,
            fields: vec![
                IndexField {
                    name: "VALUE".into(),
                    length: 130,
                },
                IndexField {
                    name: "ID".into(),
                    length: 16,
                },
            ],
        }],
    };
    let rows: Vec<_> = [
        "".to_owned(),
        "{ABC}".to_owned(),
        "A".repeat(65),
        "A".repeat(130),
    ]
    .into_iter()
    .enumerate()
    .map(|(n, value)| vec![Cell::String(value), Cell::Binary(vec![n as u8; 16])])
    .collect();
    let original = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Define {
            definition: &definition,
            rows: &rows,
        }])
        .unwrap();
    let mut db = FileDb::open(&scratch.0).unwrap();
    assert_eq!(db.rows("TESTTEXT").unwrap(), rows);
    assert_eq!(db.verify_table_indexes("TESTTEXT").unwrap(), rows.len());
    assert_eq!(fs::read(backup_file(&scratch.0)).unwrap(), original);
}

#[test]
fn scalar_types_preserve_nulls_signed_decimals_utf16_and_row_version() {
    use ibcmd_filedb::Timestamp;
    let scratch = fixture();
    let field = |name: &str, kind, length, precision, nullable| Field {
        name: name.into(),
        kind,
        length,
        precision,
        nullable,
        case_insensitive: false,
    };
    let definition = TableDefinition {
        name: "SCALARS".into(),
        fields: vec![
            field("AMOUNT", FieldKind::Numeric, 30, 5, false),
            field("FLAG", FieldKind::Bool, 0, 0, true),
            field("DATE", FieldKind::DateTime, 0, 0, false),
            field("TEXT", FieldKind::Text, 0, 0, true),
            field("NAME", FieldKind::VarString, 40, 0, false),
            field("CODE", FieldKind::FixedString, 8, 0, false),
            field("VERSION", FieldKind::RowVersion, 0, 0, false),
        ],
        indexes: vec![],
    };
    let timestamp = Timestamp::new(2026, 12, 1, 10, 5, 6).unwrap();
    let rows = vec![
        vec![
            Cell::Number("-12345678901234567890123.45678".into()),
            Cell::Null,
            Cell::DateTime(timestamp),
            Cell::String("Текст\n😀".into()),
            Cell::String("Имя😀".into()),
            Cell::String("ABC".into()),
            Cell::RowVersion([0x12; 16]),
        ],
        vec![
            Cell::Number("0".into()),
            Cell::Bool(true),
            Cell::DateTime(Timestamp([0; 7])),
            Cell::Null,
            Cell::String("".into()),
            Cell::String("".into()),
            Cell::RowVersion([0x34; 16]),
        ],
    ];
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Define {
            definition: &definition,
            rows: &rows,
        }])
        .unwrap();
    assert_eq!(
        FileDb::open(&scratch.0).unwrap().rows("SCALARS").unwrap(),
        rows
    );
}

#[test]
fn final_guard_rejects_new_root_and_preserves_previous_backup() {
    let scratch = fixture();
    let original = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    fs::write(backup_file(&scratch.0), b"previous backup").unwrap();
    let definition = sample_table();
    let mut calls = 0;
    let error = open_for_write(&scratch.0)
        .unwrap()
        .mutate_guarded(
            &[Mutation::Define {
                definition: &definition,
                rows: &[],
            }],
            |_| {
                calls += 1;
                if calls == 2 {
                    Err(ibcmd_filedb::Error::Refused("late rejection".into()))
                } else {
                    Ok(())
                }
            },
        )
        .unwrap_err();
    assert!(error.to_string().contains("late rejection"));
    assert_eq!(calls, 2);
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), original);
    assert_eq!(
        fs::read(backup_file(&scratch.0)).unwrap(),
        b"previous backup"
    );
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 2);
}

#[test]
fn unique_key_failure_and_duplicate_targets_do_not_publish() {
    let scratch = fixture();
    let original = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    let definition = sample_table();
    let duplicate = vec![
        Cell::Binary(vec![1; 16]),
        Cell::Number("0".into()),
        Cell::Binary(vec![]),
    ];
    let rows = vec![duplicate.clone(), duplicate];
    let error = open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Define {
            definition: &definition,
            rows: &rows,
        }])
        .unwrap_err();
    assert!(error.to_string().contains("ключ"), "{error}");
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), original);
    assert!(!backup_file(&scratch.0).exists());
    let error = open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[
            Mutation::Define {
                definition: &definition,
                rows: &[],
            },
            Mutation::Drop { table: "TESTDATA" },
        ])
        .unwrap_err();
    assert!(error.to_string().contains("повторно"), "{error}");
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 1);
}
