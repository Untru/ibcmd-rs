//! Separate native-reopen probe preparation on a caller-owned disposable base.
use ibcmd_filedb::{
    Cell, Field, FieldKind, FileDb, IndexDefinition, IndexField, Mutation, TableDefinition,
    open_for_write,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or("expected a disposable infobase path")?;
    let mut db = FileDb::open(std::path::Path::new(&path))?;
    let config = db.config_rows("CONFIG")?;
    let schema = db.rows("SCHEMASTORAGE")?;
    let published = db.rows("DBSCHEMA")?;
    let definition = |name: &str| -> Result<TableDefinition, Box<dyn std::error::Error>> {
        let table = db.table(name).ok_or("missing source table")?;
        Ok(TableDefinition {
            name: table.name.clone(),
            fields: table.fields.clone(),
            indexes: table.indexes.clone(),
        })
    };
    let mut storage = definition("SCHEMASTORAGE")?;
    storage.indexes.push(IndexDefinition {
        name: "BY_STATUS_817".into(),
        unique: false,
        fields: vec![IndexField {
            name: "STATUS".into(),
            length: 0,
        }],
    });
    let published_definition = definition("DBSCHEMA")?;
    drop(db);
    let field = |name: &str, kind, length| Field {
        name: name.into(),
        kind,
        nullable: false,
        length,
        precision: 0,
        case_insensitive: false,
    };
    let control = TableDefinition {
        name: "IBCMD817CONTROL".into(),
        fields: vec![
            field("ID", FieldKind::Binary, 16),
            field("VALUE", FieldKind::Numeric, 10),
            field("PAYLOAD", FieldKind::Image, 0),
        ],
        indexes: vec![
            IndexDefinition {
                name: "BY_ID_817".into(),
                unique: true,
                fields: vec![IndexField {
                    name: "ID".into(),
                    length: 16,
                }],
            },
            IndexDefinition {
                name: "BY_VALUE_817".into(),
                unique: false,
                fields: vec![IndexField {
                    name: "VALUE".into(),
                    length: 0,
                }],
            },
        ],
    };
    let rows: Vec<_> = (0..256i32)
        .map(|n| {
            let mut id = vec![0; 16];
            id[..4].copy_from_slice(&n.to_be_bytes());
            vec![
                Cell::Binary(id),
                Cell::Number((n % 11 - 5).to_string()),
                Cell::Binary(vec![(n % 251) as u8; 400]),
            ]
        })
        .collect();
    let session = open_for_write(std::path::Path::new(&path))?;
    let identity = session.snapshot()?;
    let reports = session.mutate_at_snapshot(
        &identity,
        &[
            Mutation::Config {
                table: "CONFIG",
                rows: &config,
            },
            Mutation::Define {
                definition: &published_definition,
                rows: &published,
            },
            Mutation::Define {
                definition: &storage,
                rows: &schema,
            },
            Mutation::Define {
                definition: &control,
                rows: &rows,
            },
        ],
    )?;
    let mut db = FileDb::open(std::path::Path::new(&path))?;
    assert_eq!(db.config_rows("CONFIG")?, config);
    assert_eq!(db.rows("SCHEMASTORAGE")?, schema);
    assert_eq!(db.rows("DBSCHEMA")?, published);
    assert_eq!(db.rows("IBCMD817CONTROL")?, rows);
    assert_eq!(db.verify_table_indexes("IBCMD817CONTROL")?, rows.len() * 2);
    assert_eq!(db.verify_table_indexes("SCHEMASTORAGE")?, schema.len() * 2);
    println!(
        "{{\"mutations\":{},\"control_rows\":{},\"schema_rows\":{},\"source_identity\":\"{}\"}}",
        reports.len(),
        rows.len(),
        schema.len(),
        identity
    );
    Ok(())
}
