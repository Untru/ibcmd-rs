use super::*;

fn with_native_values() -> (DbSchema, DbSchema) {
    let (old, new) = schemas();
    let build = |schema: DbSchema, added: bool| {
        let mut fields = schema.view(0).unwrap().fields().unwrap();
        fields.push(field("Version", false, "V", 0, 0));
        if added {
            fields.extend([
                field("AddedDate", false, "T", 0, 0),
                field("AddedItemDate", true, "T", 0, 0),
            ]);
        }
        let mut section_fields = vec![
            field("Fld912", false, "L", 0, 0),
            field("Fld913", false, "T", 0, 0),
        ];
        if added {
            section_fields.push(field("Fld914", false, "T", 0, 0));
        }
        DbSchema::from_tables(vec![table(
            "Reference901",
            fields,
            vec![subtable_entry(
                "VT910",
                "Reference901",
                "LineNo911",
                &section_fields,
                &[],
            )],
        )])
    };
    (build(old, false), build(new, true))
}

fn version(words: [u32; 4]) -> Cell {
    Cell::RowVersion(
        words
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect::<Vec<_>>()
            .try_into()
            .unwrap(),
    )
}

// Move the second live record into the free fourth slot, retaining valid tiny
// own-written leaf indexes. This creates an interior hole, not just a deleted tail.
fn interior_hole(scratch: &Scratch) {
    let mut db = FileDb::open(&scratch.0).unwrap();
    let table = db.table("_Reference901").unwrap().clone();
    let ps = db.page_size();
    let mut bytes = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    let le32 = |b: &[u8], at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize;
    let records = table.records_page as usize * ps;
    assert_eq!(&bytes[records + 2..records + 4], &[0, 0]);
    let data = le32(&bytes, records + 24) * ps;
    let width = table.record_size();
    assert!(width * 5 <= ps);
    assert_eq!(le32(&bytes, data + 1), 4);
    let live = bytes[data + width * 2..data + width * 3].to_vec();
    let free = bytes[data + width * 4..data + width * 5].to_vec();
    assert_eq!(live[0], 0);
    assert_eq!(free[0], 1);
    bytes[data + width * 2..data + width * 3].copy_from_slice(&free);
    bytes[data + width * 4..data + width * 5].copy_from_slice(&live);
    bytes[data + 1..data + 5].copy_from_slice(&2_u32.to_le_bytes());
    let index = table.index_page as usize * ps;
    assert_eq!(&bytes[index + 2..index + 4], &[0, 0]);
    let object_page = |b: &[u8], ordinal: usize| le32(b, index + 24 + ordinal * 4) * ps;
    let head = object_page(&bytes, 0);
    for ordinal in 0..table.indexes.len() {
        let descriptor = object_page(&bytes, le32(&bytes, head + (ordinal + 1) * 4));
        let leaf = object_page(&bytes, le32(&bytes, descriptor));
        assert_ne!(bytes[leaf] & 2, 0);
        assert_eq!(&bytes[leaf + 22..leaf + 24], &32_u16.to_le_bytes());
        assert_eq!(&bytes[leaf + 28..leaf + 30], &8_u16.to_le_bytes());
        let count = u16::from_le_bytes(bytes[leaf + 2..leaf + 4].try_into().unwrap());
        for n in 0..usize::from(count) {
            let at = leaf + 30 + n * 8;
            if le32(&bytes, at) == 2 {
                bytes[at..at + 4].copy_from_slice(&4_u32.to_le_bytes());
            }
        }
    }
    drop(db);
    fs::write(scratch.0.join("1Cv8.1CD"), bytes).unwrap();
    db = FileDb::open(&scratch.0).unwrap();
    db.verify_table_indexes(&table.name).unwrap();
}

#[test]
fn wire_version_ordinals_have_the_native_u32_bound() {
    assert_eq!(
        Cell::RowVersion(ibcmd_filedb::regenerated_row_version(u32::MAX as usize).unwrap()),
        version([1, u32::MAX, 1, u32::MAX])
    );
    if let Ok(overflow) = usize::try_from(u64::from(u32::MAX) + 1) {
        assert!(ibcmd_filedb::regenerated_row_version(overflow).is_err());
    }
}

#[test]
fn unresolved_cross_table_version_cursor_refuses_before_publication() {
    let scratch = fixture();
    let (base_old, base_new) = schemas();
    let make = |schema: &DbSchema, name: &str| {
        let mut fields = schema.view(0).unwrap().fields().unwrap();
        fields.push(field("Version", false, "V", 0, 0));
        DbSchema::from_tables(vec![table(name, fields, vec![])])
    };
    let a = (
        make(&base_old, "Reference901"),
        make(&base_new, "Reference901"),
    );
    let b = (
        make(&base_old, "Reference902"),
        make(&base_new, "Reference902"),
    );
    let old = DbSchema::from_tables(vec![a.0.tables()[0].clone(), b.0.tables()[0].clone()]);
    let new = DbSchema::from_tables(vec![a.1.tables()[0].clone(), b.1.tables()[0].clone()]);
    let mut plans = objects(&a.0, &a.1);
    plans.extend(objects(&b.0, &b.1));
    let mut records = rows(&base_old);
    for row in &mut records {
        row.push(version([1, 3, 2, 4]));
    }
    let defs = [&a.0, &b.0]
        .into_iter()
        .map(|s| {
            super::super::super::tables::definitions(
                &s.to_text(),
                &physical_tables(&s.view(0).unwrap()).unwrap(),
            )
            .unwrap()
            .remove(0)
        })
        .collect::<Vec<_>>();
    let mutations = defs
        .iter()
        .map(|definition| Mutation::Define {
            definition,
            rows: &records,
        })
        .collect::<Vec<_>>();
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&mutations)
        .unwrap();
    let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    fs::write(ibcmd_filedb::backup_file(&scratch.0), b"previous backup").unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    let error = prepare(&mut session, &old.to_text(), &new.to_text(), &plans)
        .err()
        .expect("unmeasured batch must refuse");
    assert!(
        error.to_string().contains("cross-table row-version"),
        "{error:#}"
    );
    drop(session);
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
        b"previous backup"
    );

    // An explicitly copied version does not request a generated batch cursor.
    let t = &mut plans[0].tables[0];
    t.insert_columns.push("_Version".into());
    t.copy_values.push(ColumnValue::Source {
        table: t.table.name.clone(),
        column: "_Version".into(),
    });
    let mut session = open_for_write(&scratch.0).unwrap();
    let prepared = prepare(&mut session, &old.to_text(), &new.to_text(), &plans).unwrap();
    session
        .mutate_at_snapshot(prepared.source_identity(), &prepared.mutations())
        .unwrap();
    let mut db = FileDb::open(&scratch.0).unwrap();
    let slot = db
        .table("_Reference901")
        .unwrap()
        .fields
        .iter()
        .position(|f| f.name == "_VERSION")
        .unwrap();
    assert_eq!(
        db.rows("_Reference901").unwrap()[0][slot],
        version([1, 3, 2, 4])
    );
}

#[test]
fn populated_native_versions_dates_sections_and_late_failure() {
    for (copy_version, fail) in [(false, false), (true, false), (false, true)] {
        let scratch = fixture();
        let (old, new) = with_native_values();
        let definitions = super::super::super::tables::definitions(
            &old.to_text(),
            &physical_tables(&old.view(0).unwrap()).unwrap(),
        )
        .unwrap();
        let mut main = rows(&schemas().0);
        main.push(main[0].clone());
        // Native deleted-slot reuse can leave physical identities out of index order.
        for ((row, id), rv) in
            main.iter_mut()
                .zip([1, 4, 3])
                .zip([[1, 0, 1, 0], [2, 0, 2, 0], [1, 2, 7, 9]])
        {
            row[0] = Cell::Binary(vec![id; 16]);
            row.push(version(rv));
        }
        let when = Cell::DateTime(Timestamp::new(2024, 2, 29, 12, 34, 56).unwrap());
        let sections: Vec<Row> = [4, 3]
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
                    .collect()
            })
            .collect();
        let mut extra = main[0].clone();
        extra[0] = Cell::Binary(vec![9; 16]);
        let mut initial = main.clone();
        initial.push(extra);
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[
                Mutation::Define {
                    definition: &definitions[0],
                    rows: &initial,
                },
                Mutation::Define {
                    definition: &definitions[1],
                    rows: &sections,
                },
            ])
            .unwrap();
        // Replacing four slots with three live records retains a deleted tail slot.
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Rows {
                table: "_Reference901",
                rows: &main,
            }])
            .unwrap();
        interior_hole(&scratch);
        main.swap(1, 2);
        let original_versions: Vec<_> = main.iter().map(|r| r.last().unwrap().clone()).collect();
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        fs::write(ibcmd_filedb::backup_file(&scratch.0), b"prior recovery").unwrap();
        let mut session = open_for_write(&scratch.0).unwrap();
        let mut plans = objects(&old, &new);
        if copy_version {
            let t = &mut plans[0].tables[0];
            t.insert_columns.push("_Version".into());
            t.copy_values.push(ColumnValue::Source {
                table: t.table.name.clone(),
                column: "_Version".into(),
            });
        }
        let prepared = prepare(&mut session, &old.to_text(), &new.to_text(), &plans).unwrap();
        let result = session.mutate_at_snapshot_guarded(
            prepared.source_identity(),
            &prepared.mutations(),
            {
                let mut calls = 0;
                move |_| {
                    calls += 1;
                    if fail && calls == 2 {
                        return Err(ibcmd_filedb::Error::Refused(
                            "late native-value refusal".into(),
                        ));
                    }
                    Ok(())
                }
            },
        );
        if fail {
            assert!(
                result
                    .unwrap_err()
                    .to_string()
                    .contains("late native-value")
            );
            assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
            assert_eq!(
                fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
                b"prior recovery"
            );
            continue;
        }
        result.unwrap();
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
            before
        );
        let mut db = FileDb::open(&scratch.0).unwrap();
        let table = db.table("_Reference901").unwrap().clone();
        let actual = db.rows(&table.name).unwrap();
        assert_eq!(actual.len(), 3);
        for (ordinal, row) in actual.iter().enumerate() {
            let cell = |name: &str| &row[table.fields.iter().position(|f| f.name == name).unwrap()];
            assert_eq!(cell("_IDRREF"), &main[ordinal][0]);
            assert_eq!(cell("_WHEN"), &main[ordinal][4]);
            assert_eq!(
                cell("_VERSION"),
                &if copy_version {
                    original_versions[ordinal].clone()
                } else {
                    version([1, ordinal as u32, 1, ordinal as u32])
                }
            );
            assert_eq!(cell("_ADDEDDATE"), &Cell::DateTime(Timestamp([0; 7])));
            assert_eq!(
                cell("_ADDEDITEMDATE"),
                &if main[ordinal][1] == Cell::Bool(false) {
                    Cell::Null
                } else {
                    Cell::DateTime(Timestamp([0; 7]))
                }
            );
        }
        let section = db.table("_Reference901_VT910").unwrap().clone();
        for row in db.rows(&section.name).unwrap() {
            let cell =
                |name: &str| &row[section.fields.iter().position(|f| f.name == name).unwrap()];
            assert_eq!(cell("_FLD913"), &when);
            assert_eq!(cell("_FLD914"), &Cell::DateTime(Timestamp([0; 7])));
        }
        for t in [&table, &section] {
            db.verify_table_indexes(&t.name).unwrap();
            let bytes = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
            let at = t.records_page as usize * db.page_size();
            assert_eq!(&bytes[at + 4..at + 12], &[1, 0, 0, 0, 1, 0, 0, 0]);
        }
    }
}
