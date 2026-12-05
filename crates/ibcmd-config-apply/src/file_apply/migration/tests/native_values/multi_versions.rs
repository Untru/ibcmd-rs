use super::*;

struct Batch {
    scratch: Scratch,
    old: DbSchema,
    new: DbSchema,
    plans: Vec<ObjectPlan>,
    definitions: Vec<TableDefinition>,
    source_rows: Vec<Vec<Row>>,
}

fn with_text_index(schema: DbSchema) -> DbSchema {
    let entries = schema
        .tables()
        .iter()
        .cloned()
        .map(|mut entry| {
            let indexes = entry.as_list_mut().unwrap()[6].as_list_mut().unwrap();
            indexes.push(
                IndexEntry {
                    name: "ByText".into(),
                    unique: false,
                    fields: vec!["Text".into(), "ID".into()],
                    clustered: false,
                }
                .to_brace(),
            );
            indexes[0] = Brace::atom(indexes.len() - 1);
            entry
        })
        .collect();
    DbSchema::from_tables(entries)
}

fn batch() -> Batch {
    let scratch = fixture();
    let (a_old, a_new) = with_native_values();
    let (a_old, a_new) = (with_text_index(a_old), with_text_index(a_new));
    let mut fields = schemas().0.view(0).unwrap().fields().unwrap();
    fields.push(field("Version", false, "V", 0, 0));
    let b_old = DbSchema::from_tables(vec![table("Reference902", fields.clone(), vec![])]);
    fields.iter_mut().find(|f| f.name == "Text").unwrap().types[0].a = 0x8000_0032;
    let b_new = DbSchema::from_tables(vec![table("Reference902", fields, vec![])]);
    let old = DbSchema::from_tables(vec![a_old.tables()[0].clone(), b_old.tables()[0].clone()]);
    let new = DbSchema::from_tables(vec![a_new.tables()[0].clone(), b_new.tables()[0].clone()]);
    let mut plans = objects(&a_old, &a_new);
    plans.extend(objects(&b_old, &b_new));
    let definitions = [&a_old, &b_old]
        .into_iter()
        .flat_map(|s| {
            crate::file_apply::tables::definitions(
                &s.to_text(),
                &physical_tables(&s.view(0).unwrap()).unwrap(),
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
    let mut main = rows(&schemas().0);
    main.push(main[0].clone());
    for (((row, id), text), rv) in main.iter_mut().zip([3, 1, 2]).zip(["Z", "A", "M"]).zip([
        [1, 0, 1, 0],
        [2, 0, 2, 0],
        [1, 2, 7, 9],
    ]) {
        row[0] = Cell::Binary(vec![id; 16]);
        row[2] = Cell::String(text.into());
        row.push(version(rv));
    }
    let when = Cell::DateTime(Timestamp::new(2024, 2, 29, 12, 34, 56).unwrap());
    let sections = [3, 2]
        .into_iter()
        .map(|id| {
            definitions[1]
                .fields
                .iter()
                .map(|f| match f.name.as_str() {
                    "_REFERENCE901_IDRREF" => Cell::Binary(vec![id; 16]),
                    "_KEYFIELD" => Cell::Binary(vec![0; 4]),
                    "_LINENO911" => Cell::Number("1".into()),
                    "_FLD912" => Cell::Bool(false),
                    "_FLD913" => when.clone(),
                    other => panic!("section field {other}"),
                })
                .collect::<Row>()
        })
        .collect::<Vec<_>>();
    let mut control = main[0].clone();
    control[0] = Cell::Binary(vec![7; 16]);
    *control.last_mut().unwrap() = version([1, 3, 1, 3]);
    let mut initial = main.clone();
    let mut extra = main[0].clone();
    extra[0] = Cell::Binary(vec![9; 16]);
    initial.push(extra);
    let initial_rows = [initial, sections.clone(), vec![control.clone()]];
    let mutations = definitions
        .iter()
        .zip(&initial_rows)
        .map(|(definition, rows)| Mutation::Define { definition, rows })
        .collect::<Vec<_>>();
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&mutations)
        .unwrap();
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Rows {
            table: "_Reference901",
            rows: &main,
        }])
        .unwrap();
    interior_hole(&scratch);
    main.swap(1, 2);
    assert_eq!(
        main.iter().map(|r| r[0].clone()).collect::<Vec<_>>(),
        [3, 2, 1].map(|id| Cell::Binary(vec![id; 16]))
    );
    assert_eq!(
        main.iter().map(|r| r[2].clone()).collect::<Vec<_>>(),
        ["Z", "M", "A"].map(|s| Cell::String(s.into()))
    );
    let mut db = FileDb::open(&scratch.0).unwrap();
    let source_rows = definitions
        .iter()
        .map(|d| db.rows(&d.name).unwrap())
        .collect();
    drop(db);
    Batch {
        scratch,
        old,
        new,
        plans,
        definitions,
        source_rows,
    }
}

fn expected_rows(
    source: &[Row],
    old: &TableDefinition,
    target: &TableDefinition,
    copied: bool,
) -> Vec<Row> {
    source
        .iter()
        .enumerate()
        .map(|(ordinal, row)| {
            let item = row.get(
                old.fields
                    .iter()
                    .position(|f| f.name == "_FOLDER")
                    .unwrap_or(0),
            ) == Some(&Cell::Bool(true));
            target
                .fields
                .iter()
                .map(|f| {
                    if f.name == "_VERSION" && !copied {
                        return version([1, ordinal as u32, 1, ordinal as u32]);
                    }
                    if let Some(slot) = old.fields.iter().position(|old| old.name == f.name) {
                        return row[slot].clone();
                    }
                    match f.name.as_str() {
                        "_ADDEDITEM" => {
                            if item {
                                Cell::Bool(false)
                            } else {
                                Cell::Null
                            }
                        }
                        "_ADDEDFOLDER" => {
                            if item {
                                Cell::Null
                            } else {
                                Cell::Number("0".into())
                            }
                        }
                        "_ADDEDSTRING" | "_ADDEDFIXED" => Cell::String(String::new()),
                        "_ADDEDREFRREF" => Cell::Binary(vec![0; 16]),
                        "_ADDEDSTORAGE" => Cell::Binary(UNDEFINED_VALUE_STORAGE_BYTES.to_vec()),
                        "_ADDEDBINARY" => Cell::Binary(vec![0; 8]),
                        "_ADDEDDATE" | "_FLD914" => Cell::DateTime(Timestamp([0; 7])),
                        "_ADDEDITEMDATE" => {
                            if item {
                                Cell::DateTime(Timestamp([0; 7]))
                            } else {
                                Cell::Null
                            }
                        }
                        other => panic!("unexpected new field {other}"),
                    }
                })
                .collect()
        })
        .collect()
}

#[test]
fn populated_roots_start_independent_generated_version_sequences() {
    for copy_main in [false, true] {
        let mut b = batch();
        if copy_main {
            let t = &mut b.plans[0].tables[0];
            t.insert_columns.push("_Version".into());
            t.copy_values.push(ColumnValue::Source {
                table: t.table.name.clone(),
                column: "_Version".into(),
            });
        }
        let before = fs::read(b.scratch.0.join("1Cv8.1CD")).unwrap();
        let mut session = open_for_write(&b.scratch.0).unwrap();
        let prepared = prepare(&mut session, &b.old.to_text(), &b.new.to_text(), &b.plans)
            .expect("native27/85 independently restart the ordinal in each rebuilt table");
        session
            .mutate_at_snapshot(prepared.source_identity(), &prepared.mutations())
            .unwrap();
        let mut db = FileDb::open(&b.scratch.0).unwrap();
        for (n, source) in b.source_rows.iter().enumerate() {
            let old = &b.definitions[n];
            let actual_table = db.table(&old.name).unwrap().clone();
            let expected_definition = prepared
                .tables
                .iter()
                .find(|t| t.definition.name == old.name)
                .unwrap();
            assert_eq!(actual_table.fields, expected_definition.definition.fields);
            assert_eq!(actual_table.indexes, expected_definition.definition.indexes);
            if n == 0 {
                assert!(
                    actual_table
                        .indexes
                        .iter()
                        .any(|ix| ix.fields[0].name == "_TEXT")
                );
            }
            let actual = db.rows(&old.name).unwrap();
            assert_eq!(
                actual,
                expected_rows(
                    source,
                    old,
                    &expected_definition.definition,
                    copy_main && n == 0
                ),
                "{}",
                old.name
            );
            db.verify_table_indexes(&old.name).unwrap();
            let bytes = fs::read(b.scratch.0.join("1Cv8.1CD")).unwrap();
            let at = actual_table.records_page as usize * db.page_size();
            assert_eq!(&bytes[at + 4..at + 12], &[1, 0, 0, 0, 1, 0, 0, 0]);
        }
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&b.scratch.0)).unwrap(),
            before
        );
        drop(db);
        let after = fs::read(b.scratch.0.join("1Cv8.1CD")).unwrap();
        let mut session = open_for_write(&b.scratch.0).unwrap();
        let repeat = prepare(&mut session, &b.new.to_text(), &b.new.to_text(), &[]).unwrap();
        assert!(repeat.mutations().is_empty());
        drop(session);
        assert_eq!(fs::read(b.scratch.0.join("1Cv8.1CD")).unwrap(), after);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&b.scratch.0)).unwrap(),
            before
        );
    }
}

#[test]
fn multi_table_late_observer_refusal_and_cancellation_leave_no_publication() {
    for message in ["late multi-table refusal", "observer cancellation"] {
        let b = batch();
        let before = fs::read(b.scratch.0.join("1Cv8.1CD")).unwrap();
        fs::write(ibcmd_filedb::backup_file(&b.scratch.0), b"prior recovery").unwrap();
        let mut session = open_for_write(&b.scratch.0).unwrap();
        let prepared = prepare(&mut session, &b.old.to_text(), &b.new.to_text(), &b.plans).unwrap();
        let mut calls = 0;
        let error = session
            .mutate_at_snapshot_guarded(prepared.source_identity(), &prepared.mutations(), |_| {
                calls += 1;
                if calls == 2 {
                    return Err(ibcmd_filedb::Error::Refused(message.into()));
                }
                Ok(())
            })
            .unwrap_err();
        assert_eq!(calls, 2);
        assert!(error.to_string().contains(message));
        assert_eq!(fs::read(b.scratch.0.join("1Cv8.1CD")).unwrap(), before);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&b.scratch.0)).unwrap(),
            b"prior recovery"
        );
    }
}

#[test]
fn multi_table_stale_source_after_an_independent_write_preserves_current_generation() {
    let b = batch();
    let mut session = open_for_write(&b.scratch.0).unwrap();
    let prepared = prepare(&mut session, &b.old.to_text(), &b.new.to_text(), &b.plans).unwrap();
    drop(session);
    let mut changed = b.source_rows[2].clone();
    changed[0][2] = Cell::String("Changed".into());
    open_for_write(&b.scratch.0)
        .unwrap()
        .mutate(&[Mutation::Rows {
            table: "_Reference902",
            rows: &changed,
        }])
        .unwrap();
    let before = fs::read(b.scratch.0.join("1Cv8.1CD")).unwrap();
    let backup = fs::read(ibcmd_filedb::backup_file(&b.scratch.0)).unwrap();
    let error = open_for_write(&b.scratch.0)
        .unwrap()
        .mutate_at_snapshot(prepared.source_identity(), &prepared.mutations())
        .unwrap_err();
    assert!(error.to_string().contains("source snapshot"));
    assert_eq!(fs::read(b.scratch.0.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&b.scratch.0)).unwrap(),
        backup
    );
}

#[test]
fn a_corrupt_second_root_index_is_refused_before_any_table_is_changed() {
    let b = batch();
    let db = FileDb::open(&b.scratch.0).unwrap();
    let index_page = db.table("_Reference902").unwrap().index_page as usize;
    let page_size = db.page_size();
    drop(db);
    let file = b.scratch.0.join("1Cv8.1CD");
    let mut before = fs::read(&file).unwrap();
    before[index_page * page_size] = 0;
    fs::write(&file, &before).unwrap();
    fs::write(ibcmd_filedb::backup_file(&b.scratch.0), b"prior recovery").unwrap();
    let mut session = open_for_write(&b.scratch.0).unwrap();
    let error = prepare(&mut session, &b.old.to_text(), &b.new.to_text(), &b.plans)
        .err()
        .unwrap();
    assert!(format!("{error:#}").contains("сигнатура"), "{error:#}");
    drop(session);
    assert_eq!(fs::read(file).unwrap(), before);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&b.scratch.0)).unwrap(),
        b"prior recovery"
    );
}
