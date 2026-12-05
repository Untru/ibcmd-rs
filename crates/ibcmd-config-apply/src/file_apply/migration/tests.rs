use std::{fs, io::Read, path::PathBuf};

use ibcmd_filedb::{Cell, ConfigRow, FileDb, Timestamp, open_for_write};

use super::*;
use crate::{
    brace_list,
    metadata_model::brace::Brace,
    restructure::{
        object::ObjectKind,
        plan::{
            TablePlan,
            value::{ColumnValue, FolderCondition, FolderMarker, NativeDefault},
        },
        schema::{
            DbSchema, FieldEntry, IndexEntry, SqlType, TypeEntry, physical_tables, subtable_entry,
        },
    },
};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture() -> Scratch {
    let path = std::env::temp_dir().join(format!("ibcmd-file-migrate-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&path).unwrap();
    let input = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/file-infobase/empty.1CD.gz");
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(input).unwrap())
        .read_to_end(&mut bytes)
        .unwrap();
    fs::write(path.join("1Cv8.1CD"), bytes).unwrap();
    Scratch(path)
}

fn field(name: &str, nullable: bool, tag: &str, a: u64, b: u64) -> FieldEntry {
    let reference = if tag == "R" { "Reference901" } else { "" };
    FieldEntry::new(
        name,
        nullable,
        vec![TypeEntry::new(
            tag,
            a,
            b,
            reference,
            if name == "ID" { 2 } else { 0 },
        )],
    )
}

fn table(name: &str, mut fields: Vec<FieldEntry>, sections: Vec<Brace>) -> Brace {
    if let Some(id) = fields.iter_mut().find(|field| field.name == "ID") {
        id.types[0].reference = name.into();
    }
    let mut field_nodes = vec![Brace::atom(fields.len())];
    field_nodes.extend(fields.iter().map(FieldEntry::to_brace));
    let mut sub_nodes = vec![Brace::atom(sections.len())];
    sub_nodes.extend(sections);
    let indexes = [IndexEntry {
        name: "ByAmount".into(),
        unique: false,
        fields: vec!["Amount".into(), "ID".into()],
        clustered: false,
    }];
    let mut index_nodes = vec![Brace::atom(indexes.len())];
    index_nodes.extend(indexes.iter().map(IndexEntry::to_brace));
    brace_list![
        Brace::str(name),
        Brace::str("N"),
        Brace::num(901),
        Brace::str(""),
        Brace::List(field_nodes),
        Brace::List(sub_nodes),
        Brace::List(index_nodes),
        Brace::num(1),
        Brace::str("R"),
        brace_list![Brace::num(0)],
        brace_list![Brace::num(0)],
        Brace::str(""),
        Brace::num(0),
        Brace::num(0)
    ]
}

fn schemas() -> (DbSchema, DbSchema) {
    let old = vec![
        field("ID", false, "R", 0, 0),
        field("Folder", false, "L", 0, 0),
        field("Text", false, "S", 0x8000_000c, 0),
        field("Amount", false, "N", 18, 4),
        field("When", false, "T", 0, 0),
        field("Link", false, "R", 0, 0),
        field("Optional", true, "S", 0x8000_0014, 0),
        field("Removed", false, "S", 0x8000_0008, 0),
    ];
    let mut new = old.clone();
    new.retain(|f| f.name != "Removed");
    new.iter_mut().find(|f| f.name == "Text").unwrap().types[0].a = 0x8000_0032;
    new.extend([
        field("AddedItem", true, "L", 0, 0),
        field("AddedFolder", true, "N", 12, 2),
        field("AddedString", false, "S", 0x8000_0014, 0),
        field("AddedRef", false, "R", 0, 0),
        field("AddedFixed", false, "S", 4, 0),
        field("AddedStorage", false, "B", 0x8000_0000, 0),
        field("AddedBinary", false, "B", 8, 0),
    ]);
    let new_section = subtable_entry(
        "VT910",
        "Reference901",
        "LineNo911",
        &[field("Fld912", false, "L", 0, 0)],
        &[],
    );
    (
        DbSchema::from_tables(vec![table("Reference901", old, vec![])]),
        DbSchema::from_tables(vec![table("Reference901", new, vec![new_section])]),
    )
}

fn objects(old: &DbSchema, new: &DbSchema) -> Vec<ObjectPlan> {
    let before_tables = physical_tables(&old.view(0).unwrap()).unwrap();
    let after = physical_tables(&new.view(0).unwrap()).unwrap();
    let tables = after
        .into_iter()
        .map(|table| {
            let Some(before) = before_tables.iter().find(|old| old.name == table.name) else {
                return TablePlan::created(table);
            };
            let mut columns = Vec::new();
            let mut values = Vec::new();
            for column in &table.columns {
                if column.sql_type == SqlType::Timestamp {
                    continue;
                }
                columns.push(column.name.clone());
                let value = if before.columns.iter().any(|old| old.name == column.name) {
                    ColumnValue::Source {
                        table: table.name.clone(),
                        column: column.name.clone(),
                    }
                } else {
                    let (value, when) = match column.name.as_str() {
                        "_AddedItem" => (NativeDefault::BooleanFalse, Some(FolderMarker::Item)),
                        "_AddedFolder" => (
                            NativeDefault::NumericZero {
                                precision: 12,
                                scale: 2,
                            },
                            Some(FolderMarker::Folder),
                        ),
                        "_AddedString" => (NativeDefault::EmptyString, None),
                        "_AddedRefRRef" => (NativeDefault::EmptyReference, None),
                        "_AddedFixed" => (NativeDefault::FixedBlankString(4), None),
                        "_AddedStorage" => (NativeDefault::UndefinedValueStorage, None),
                        "_AddedBinary" => (NativeDefault::ZeroBinary(8), None),
                        "_AddedDate" | "_Fld914" => (NativeDefault::EmptyDate, None),
                        "_AddedItemDate" => (NativeDefault::EmptyDate, Some(FolderMarker::Item)),
                        other => panic!("test default {other}"),
                    };
                    ColumnValue::Default {
                        value,
                        column_type: column.sql_type.clone(),
                        when: when.map(|marker| FolderCondition {
                            table: table.name.clone(),
                            marker,
                        }),
                    }
                };
                values.push(value);
            }
            TablePlan {
                old_columns: before.columns.clone(),
                insert_values: vec!["INVALID SQL MUST NEVER BE PARSED".into(); columns.len()],
                insert_columns: columns,
                copy_values: values,
                table,
                create: false,
            }
        })
        .collect();
    vec![ObjectPlan {
        kind: ObjectKind::Catalog,
        object: "Reference901".into(),
        object_uuid: uuid::Uuid::new_v4().to_string(),
        object_name: "CleanRoom".into(),
        additions: vec![],
        removals: vec![],
        widenings: vec![],
        switches: vec![],
        sections: vec![],
        tables,
        read_only_relations: vec![],
        alter: vec![],
        created: false,
    }]
}

mod native_values;

fn rows(schema: &DbSchema) -> Vec<Row> {
    let definition = super::super::tables::definitions(
        &schema.to_text(),
        &physical_tables(&schema.view(0).unwrap()).unwrap(),
    )
    .unwrap()
    .remove(0);
    [true, false]
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            definition
                .fields
                .iter()
                .map(|field| match field.name.as_str() {
                    "_IDRREF" => Cell::Binary(vec![index as u8 + 1; 16]),
                    "_FOLDER" => Cell::Bool(item),
                    "_TEXT" => Cell::String(
                        if item {
                            "Товар α😀"
                        } else {
                            "Папка ß"
                        }
                        .into(),
                    ),
                    "_AMOUNT" => {
                        Cell::Number(if item { "-1234567.1234" } else { "42.0000" }.into())
                    }
                    "_WHEN" => {
                        Cell::DateTime(Timestamp::new(2024, 2, 29, 12, 34, index as u32).unwrap())
                    }
                    "_LINKTREF" => Cell::Binary(vec![9; 4]),
                    "_LINKRREF" => Cell::Binary(vec![7; 16]),
                    "_IDTREF" => Cell::Binary(vec![0; 4]),
                    "_OPTIONAL" => {
                        if item {
                            Cell::Null
                        } else {
                            Cell::String("δ".into())
                        }
                    }
                    "_REMOVED" => Cell::String("remove".into()),
                    other => panic!("test field {other}"),
                })
                .collect()
        })
        .collect()
}

fn seed(scratch: &Scratch, schema: &DbSchema) -> Vec<Row> {
    let rows = rows(schema);
    let definition = super::super::tables::definitions(
        &schema.to_text(),
        &physical_tables(&schema.view(0).unwrap()).unwrap(),
    )
    .unwrap()
    .remove(0);
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Define {
            definition: &definition,
            rows: &rows,
        }])
        .unwrap();
    FileDb::open(&scratch.0)
        .unwrap()
        .rows("_Reference901")
        .unwrap()
}

#[test]
fn populated_typed_migration_joins_configuration_publication() {
    let scratch = fixture();
    let (old, new) = schemas();
    let before_rows = seed(&scratch, &old);
    let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    let prepared = prepare(
        &mut session,
        &old.to_text(),
        &new.to_text(),
        &objects(&old, &new),
    )
    .unwrap();
    let config = vec![ConfigRow {
        file_name: "MIGRATION-CONTROL".into(),
        part_no: 0,
        creation: Timestamp([0; 7]),
        modified: Timestamp([0; 7]),
        attributes: 0,
        data_size: 1,
        binary: vec![42],
    }];
    let mut mutations = prepared.mutations();
    mutations.push(Mutation::Config {
        table: "FILES",
        rows: &config,
    });
    session
        .mutate_at_snapshot(prepared.source_identity(), &mutations)
        .unwrap();
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
        before
    );
    let mut db = FileDb::open(&scratch.0).unwrap();
    assert_eq!(db.config_rows("FILES").unwrap(), config);
    let actual = db.rows("_Reference901").unwrap();
    let fields = db.table("_Reference901").unwrap().fields.clone();
    let old_fields = super::super::tables::definitions(
        &old.to_text(),
        &physical_tables(&old.view(0).unwrap()).unwrap(),
    )
    .unwrap()
    .remove(0)
    .fields;
    for (index, row) in actual.iter().enumerate() {
        let cell = |name: &str| &row[fields.iter().position(|f| f.name == name).unwrap()];
        assert_eq!(cell("_TEXT"), &before_rows[index][2]);
        assert_eq!(cell("_AMOUNT"), &before_rows[index][3]);
        assert_eq!(cell("_WHEN"), &before_rows[index][4]);
        for (slot, old_field) in old_fields
            .iter()
            .enumerate()
            .filter(|(_, field)| field.name != "_REMOVED")
        {
            assert_eq!(cell(&old_field.name), &before_rows[index][slot]);
        }
        assert_eq!(
            cell("_ADDEDITEM"),
            &if index == 0 {
                Cell::Bool(false)
            } else {
                Cell::Null
            }
        );
        assert_eq!(
            cell("_ADDEDFOLDER"),
            &if index == 1 {
                Cell::Number("0".into())
            } else {
                Cell::Null
            }
        );
        assert_eq!(cell("_ADDEDSTRING"), &Cell::String(String::new()));
        assert_eq!(cell("_ADDEDREFRREF"), &Cell::Binary(vec![0; 16]));
        assert_eq!(cell("_ADDEDFIXED"), &Cell::String(String::new()));
        assert_eq!(
            cell("_ADDEDSTORAGE"),
            &Cell::Binary(crate::restructure::plan::value::UNDEFINED_VALUE_STORAGE_BYTES.to_vec())
        );
        assert_eq!(cell("_ADDEDBINARY"), &Cell::Binary(vec![0; 8]));
    }
    assert_eq!(db.verify_table_indexes("_Reference901").unwrap(), 4);
    assert!(db.rows("_Reference901_VT910").unwrap().is_empty());
    db.verify_table_indexes("_Reference901_VT910").unwrap();
}

#[test]
fn migrated_records_and_the_previous_backup_survive_a_late_refusal() {
    let scratch = fixture();
    let (old, new) = schemas();
    seed(&scratch, &old);
    let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    fs::write(ibcmd_filedb::backup_file(&scratch.0), b"prior recovery").unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    let prepared = prepare(
        &mut session,
        &old.to_text(),
        &new.to_text(),
        &objects(&old, &new),
    )
    .unwrap();
    let mut calls = 0;
    let result = session.mutate_at_snapshot_guarded(
        prepared.source_identity(),
        &prepared.mutations(),
        |_| {
            calls += 1;
            if calls == 2 {
                return Err(ibcmd_filedb::Error::Refused("late injected refusal".into()));
            }
            Ok(())
        },
    );
    assert!(result.unwrap_err().to_string().contains("late injected"));
    assert_eq!(calls, 2);
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
        b"prior recovery"
    );
}

#[test]
fn a_corrupt_source_index_is_refused_instead_of_rebuilt() {
    let scratch = fixture();
    let (old, new) = schemas();
    seed(&scratch, &old);
    let mut db = FileDb::open(&scratch.0).unwrap();
    db.verify_table_indexes("_Reference901").unwrap();
    let index_page = db.table("_Reference901").unwrap().index_page;
    drop(db);
    let file = scratch.0.join("1Cv8.1CD");
    let mut bytes = fs::read(&file).unwrap();
    let page_size = u32::from_le_bytes(bytes[20..24].try_into().unwrap()) as usize;
    bytes[index_page as usize * page_size] = 0;
    fs::write(&file, &bytes).unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    let error = prepare(
        &mut session,
        &old.to_text(),
        &new.to_text(),
        &objects(&old, &new),
    )
    .err()
    .unwrap();
    assert!(format!("{error:#}").contains("сигнатура"), "{error:#}");
    drop(session);
    assert_eq!(fs::read(file).unwrap(), bytes);
}

#[test]
fn missing_mappings_and_source_shape_changes_fail_before_writes() {
    for case in ["missing", "duplicate", "join", "type", "target"] {
        let scratch = fixture();
        let (old, new) = schemas();
        seed(&scratch, &old);
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        let mut plans = objects(&old, &new);
        let plan = &mut plans[0].tables[0];
        match case {
            "missing" => {
                plan.copy_values.pop();
            }
            "duplicate" => {
                plan.insert_columns[1] = plan.insert_columns[0].clone();
            }
            "join" => {
                plan.copy_values[0] = ColumnValue::Source {
                    table: "_ReferenceOther".into(),
                    column: plan.insert_columns[0].clone(),
                };
            }
            "type" => {
                plan.old_columns[0].sql_type = SqlType::Binary(16);
            }
            "target" => {
                plan.table.columns[0].nullable = true;
            }
            _ => unreachable!(),
        }
        let mut session = open_for_write(&scratch.0).unwrap();
        assert!(
            prepare(&mut session, &old.to_text(), &new.to_text(), &plans).is_err(),
            "{case}"
        );
        drop(session);
        assert_eq!(
            fs::read(scratch.0.join("1Cv8.1CD")).unwrap(),
            before,
            "{case}"
        );
    }
}

#[test]
fn native_empty_date_is_zero_seven_without_the_sql_server_offset() {
    assert_eq!(
        default(&NativeDefault::EmptyDate, &SqlType::DateTime2).unwrap(),
        Cell::DateTime(Timestamp([0; 7]))
    );
    assert!(default(&NativeDefault::BooleanFalse, &SqlType::Binary(1)).is_err());
    assert!(default(&NativeDefault::ZeroBinary(16), &SqlType::Reference).is_err());
}

#[test]
fn a_defined_records_object_has_one_initial_native_generation() {
    let scratch = fixture();
    seed(&scratch, &schemas().0);
    let db = FileDb::open(&scratch.0).unwrap();
    let page = db.table("_Reference901").unwrap().records_page;
    let bytes = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    let at = page as usize * db.page_size();
    assert_eq!(&bytes[at + 4..at + 12], &[1, 0, 0, 0, 1, 0, 0, 0]);
}

#[test]
fn an_empty_defined_object_remains_unwritten_until_its_first_records() {
    let scratch = fixture();
    let schema = schemas().0;
    let definition = super::super::tables::definitions(
        &schema.to_text(),
        &physical_tables(&schema.view(0).unwrap()).unwrap(),
    )
    .unwrap()
    .remove(0);
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Define {
            definition: &definition,
            rows: &[],
        }])
        .unwrap();
    let mut db = FileDb::open(&scratch.0).unwrap();
    let table = db.table("_Reference901").unwrap().clone();
    let bytes = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    let at = table.records_page as usize * db.page_size();
    assert_eq!(&bytes[at + 4..at + 24], &[0; 20]);
    assert_eq!(db.verify_table_indexes(&table.name).unwrap(), 0);
    drop(db);
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Rows {
            table: "_Reference901",
            rows: &rows(&schema),
        }])
        .unwrap();
    let db = FileDb::open(&scratch.0).unwrap();
    let bytes = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    let at = db.table("_Reference901").unwrap().records_page as usize * db.page_size();
    assert_eq!(&bytes[at + 4..at + 12], &[1, 0, 0, 0, 1, 0, 0, 0]);
}

#[test]
fn new_application_tables_are_empty_and_never_replace_existing_tables() {
    for collision in [false, true] {
        let scratch = fixture();
        let (old, new) = schemas();
        seed(&scratch, &old);
        let mut entries = new.tables().to_vec();
        entries.push(table(
            "Reference902",
            vec![
                field("ID", false, "R", 0, 0),
                field("Amount", false, "N", 10, 0),
            ],
            vec![],
        ));
        let new = DbSchema::from_tables(entries);
        let mut plans = objects(&old, &new);
        let mut added = plans[0].clone();
        added.created = true;
        added.object = "Reference902".into();
        added.tables = physical_tables(&new.view(1).unwrap())
            .unwrap()
            .into_iter()
            .map(TablePlan::created)
            .collect();
        if collision {
            let definition = super::super::tables::definitions(
                &new.to_text(),
                &physical_tables(&new.view(1).unwrap()).unwrap(),
            )
            .unwrap()
            .remove(0);
            open_for_write(&scratch.0)
                .unwrap()
                .mutate(&[Mutation::Define {
                    definition: &definition,
                    rows: &[],
                }])
                .unwrap();
        }
        plans.push(added);
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        let mut session = open_for_write(&scratch.0).unwrap();
        let result = prepare(&mut session, &old.to_text(), &new.to_text(), &plans);
        if collision {
            assert!(result.err().unwrap().to_string().contains("already exists"));
            drop(session);
            assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
        } else {
            let prepared = result.unwrap();
            session
                .mutate_at_snapshot(prepared.source_identity(), &prepared.mutations())
                .unwrap();
            let mut db = FileDb::open(&scratch.0).unwrap();
            assert!(db.rows("_Reference902").unwrap().is_empty());
            db.verify_table_indexes("_Reference902").unwrap();
        }
    }
}

#[test]
fn record_and_index_growth_preserves_unrelated_tables() {
    let scratch = fixture();
    let (old, new) = schemas();
    let definition = super::super::tables::definitions(
        &old.to_text(),
        &physical_tables(&old.view(0).unwrap()).unwrap(),
    )
    .unwrap()
    .remove(0);
    let template = rows(&old).remove(0);
    let rows = (0u32..1024)
        .map(|id| {
            let mut row = template.clone();
            let mut key = vec![0; 16];
            key[..4].copy_from_slice(&id.to_le_bytes());
            row[0] = Cell::Binary(key);
            row[2] = Cell::String(format!("Δ😀{id}"));
            row[3] = Cell::Number(format!("-{id}.1250"));
            row
        })
        .collect::<Vec<_>>();
    let mut unrelated = definition.clone();
    unrelated.name = "UNRELATEDCONTROL".into();
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[
            Mutation::Define {
                definition: &definition,
                rows: &rows,
            },
            Mutation::Define {
                definition: &unrelated,
                rows: &rows[..1],
            },
        ])
        .unwrap();
    let expected = FileDb::open(&scratch.0)
        .unwrap()
        .rows("_Reference901")
        .unwrap();
    let control = FileDb::open(&scratch.0)
        .unwrap()
        .rows("UNRELATEDCONTROL")
        .unwrap();
    let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    let prepared = prepare(
        &mut session,
        &old.to_text(),
        &new.to_text(),
        &objects(&old, &new),
    )
    .unwrap();
    session
        .mutate_at_snapshot(prepared.source_identity(), &prepared.mutations())
        .unwrap();
    let mut db = FileDb::open(&scratch.0).unwrap();
    let actual = db.rows("_Reference901").unwrap();
    for (row, old) in actual.iter().zip(expected) {
        assert_eq!(&row[..old.len() - 1], &old[..old.len() - 1]);
    }
    assert_eq!(actual.len(), 1024);
    assert_eq!(db.rows("UNRELATEDCONTROL").unwrap(), control);
    assert_eq!(db.verify_table_indexes("_Reference901").unwrap(), 2048);
    drop(db);
    assert!(fs::metadata(scratch.0.join("1Cv8.1CD")).unwrap().len() > before.len() as u64);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
        before
    );
}

#[test]
fn generated_row_versions_follow_the_new_file_object() {
    for populated in [false, true] {
        let scratch = fixture();
        let (old, new) = schemas();
        let with_version = |schema: DbSchema| {
            let fields = schema.view(0).unwrap().fields().unwrap();
            let sections = if schema.view(0).unwrap().subtables().unwrap().is_empty() {
                vec![]
            } else {
                vec![subtable_entry(
                    "VT910",
                    "Reference901",
                    "LineNo911",
                    &[field("Fld912", false, "L", 0, 0)],
                    &[],
                )]
            };
            DbSchema::from_tables(vec![table(
                "Reference901",
                fields
                    .into_iter()
                    .chain([field("Version", false, "V", 0, 0)])
                    .collect(),
                sections,
            )])
        };
        let old = with_version(old);
        let new = with_version(new);
        let definition = super::super::tables::definitions(
            &old.to_text(),
            &physical_tables(&old.view(0).unwrap()).unwrap(),
        )
        .unwrap()
        .remove(0);
        let mut records = rows(&schemas().0);
        for (id, row) in records.iter_mut().enumerate() {
            row.push(Cell::RowVersion([id as u8 + 1; 16]));
        }
        if !populated {
            records.clear();
        }
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Define {
                definition: &definition,
                rows: &records,
            }])
            .unwrap();
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        let mut session = open_for_write(&scratch.0).unwrap();
        let result = prepare(
            &mut session,
            &old.to_text(),
            &new.to_text(),
            &objects(&old, &new),
        );
        if populated {
            let prepared = result.unwrap();
            session
                .mutate_at_snapshot(prepared.source_identity(), &prepared.mutations())
                .unwrap();
            let mut db = FileDb::open(&scratch.0).unwrap();
            let version = db
                .table("_Reference901")
                .unwrap()
                .fields
                .iter()
                .position(|field| field.name == "_VERSION")
                .unwrap();
            let actual = db.rows("_Reference901").unwrap();
            assert_eq!(
                actual[0][version],
                Cell::RowVersion([1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0])
            );
            assert_eq!(
                actual[1][version],
                Cell::RowVersion([1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0])
            );
            assert_eq!(
                fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
                before
            );
        } else {
            let prepared = result.unwrap();
            session
                .mutate_at_snapshot(prepared.source_identity(), &prepared.mutations())
                .unwrap();
            assert!(
                FileDb::open(&scratch.0)
                    .unwrap()
                    .rows("_Reference901")
                    .unwrap()
                    .is_empty()
            );
        }
    }
}

#[test]
fn native_indices_keep_more_than_sixteen_keys_through_record_migration() {
    let scratch = fixture();
    let mut fields = vec![
        field("ID", false, "R", 0, 0),
        field("Amount", false, "N", 10, 0),
    ];
    fields.extend((1..=18).map(|n| field(&format!("K{n}"), false, "L", 0, 0)));
    let index = IndexEntry {
        name: "AllFlags".into(),
        unique: true,
        fields: (1..=18).map(|n| format!("K{n}")).collect(),
        clustered: false,
    };
    let entry = |fields| {
        let mut node = table("Reference901", fields, vec![]);
        node.as_list_mut().unwrap()[6] = brace_list![Brace::num(1), index.to_brace()];
        node
    };
    let old = DbSchema::from_tables(vec![entry(fields.clone())]);
    fields.push(field("AddedString", false, "S", 0x8000_0014, 0));
    let new = DbSchema::from_tables(vec![entry(fields)]);
    let physical = physical_tables(&old.view(0).unwrap()).unwrap();
    assert_eq!(
        physical[0].indexes[0].columns.len(),
        16,
        "MSSQL lowering stays unchanged"
    );
    assert!(!physical[0].indexes[0].unique);
    let definition = super::super::tables::definitions(&old.to_text(), &physical)
        .unwrap()
        .remove(0);
    assert_eq!(
        definition.indexes[1].fields.len(),
        18,
        "File inherits the SQL Server key limit"
    );
    assert!(definition.indexes[1].unique, "File loses native uniqueness");
    let rows = [1u8, 2]
        .into_iter()
        .map(|id| {
            definition
                .fields
                .iter()
                .map(|field| match field.kind {
                    ibcmd_filedb::FieldKind::Binary => {
                        Cell::Binary(vec![id; field.length as usize])
                    }
                    ibcmd_filedb::FieldKind::Numeric => Cell::Number(id.to_string()),
                    ibcmd_filedb::FieldKind::Bool => Cell::Bool(id == 1),
                    _ => unreachable!(),
                })
                .collect::<Row>()
        })
        .collect::<Vec<_>>();
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Define {
            definition: &definition,
            rows: &rows,
        }])
        .unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    let prepared = prepare(
        &mut session,
        &old.to_text(),
        &new.to_text(),
        &objects(&old, &new),
    )
    .unwrap();
    session
        .mutate_at_snapshot(prepared.source_identity(), &prepared.mutations())
        .unwrap();
    let mut db = FileDb::open(&scratch.0).unwrap();
    let table = db.table("_Reference901").unwrap();
    assert_eq!(
        table.indexes[1],
        ibcmd_filedb::IndexDefinition {
            name: "_REFERENCE901_1".into(),
            unique: true,
            fields: (1..=18)
                .map(|n| ibcmd_filedb::IndexField {
                    name: format!("_K{n}"),
                    length: 0
                })
                .collect(),
        }
    );
    assert_eq!(db.verify_table_indexes("_Reference901").unwrap(), 4);
}
