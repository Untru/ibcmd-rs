//! Read-only physical snapshot for caller-owned disposable laboratory bases.
//! The full data belongs in the local laboratory only, never in a commit.
use std::{
    collections::BTreeMap,
    fs::OpenOptions,
    io::{BufWriter, Write},
    path::PathBuf,
};

use ibcmd_filedb::{Cell, ConfigRow, FileDb};
use serde_json::{Value, json};

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::new();
    for &byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    out
}

fn cell(value: Cell) -> Value {
    match value {
        Cell::Null => json!({"kind": "null"}),
        Cell::Binary(bytes) => json!({"kind": "binary", "hex": hex(&bytes)}),
        Cell::Bool(value) => json!({"kind": "bool", "value": value}),
        Cell::Number(value) => json!({"kind": "number", "value": value}),
        Cell::String(value) => json!({"kind": "string", "value": value}),
        Cell::DateTime(value) => {
            json!({"kind": "datetime", "digits": value.digits(), "hex": hex(&value.0)})
        }
        Cell::RowVersion(value) => json!({"kind": "rowversion", "hex": hex(&value)}),
    }
}

fn stored(row: ConfigRow) -> Value {
    json!({
        "name": row.file_name, "part": row.part_no,
        "created": format!("{:?}", row.creation), "modified": format!("{:?}", row.modified),
        "attributes": row.attributes, "size": row.data_size, "hex": hex(&row.binary),
    })
}

fn snapshot(db: &mut FileDb) -> Result<Value, Box<dyn std::error::Error>> {
    let mut services = BTreeMap::new();
    for name in ["CONFIG", "CONFIGSAVE", "FILES", "PARAMS"] {
        let mut parts = db.config_rows(name)?;
        // The logical service inventory is ordered by its physical part key;
        // the full table rows below retain their native record traversal.
        parts.sort_by(|left, right| {
            (left.file_name.as_str(), left.part_no).cmp(&(right.file_name.as_str(), right.part_no))
        });
        services.insert(name, parts.into_iter().map(stored).collect::<Vec<_>>());
    }
    let definitions = db
        .tables()
        .map(|table| {
            (
                table.name.clone(),
                format!("{table:?}"),
                table
                    .fields
                    .iter()
                    .map(|field| field.name.clone())
                    .collect::<Vec<_>>(),
            )
        })
        .collect::<Vec<_>>();
    let mut tables = Vec::new();
    for (name, definition, field_names) in definitions {
        let data = match db.rows(&name) {
            Ok(rows) => {
                json!({"rows": rows.into_iter().map(|row| row.into_iter().map(cell).collect::<Vec<_>>()).collect::<Vec<_>>()})
            }
            Err(error) => json!({"reader_error": error.to_string()}),
        };
        let keys = match db.verify_table_indexes(&name) {
            Ok(count) => json!({"verified": count}),
            Err(error) => json!({"error": error.to_string()}),
        };
        tables.push(json!({"name": name, "definition": definition, "field_names": field_names, "data": data, "keys": keys}));
    }
    Ok(
        json!({"page_count": db.page_count(), "page_size": db.page_size(), "services": services, "tables": tables}),
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = PathBuf::from(
        args.next()
            .ok_or("expected disposable .1CD input and new snapshot JSON output")?,
    );
    let output = PathBuf::from(args.next().ok_or("expected new snapshot JSON output")?);
    if args.next().is_some() {
        return Err("expected exactly two arguments".into());
    }
    let value = snapshot(&mut FileDb::open(&input)?)?;
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)?;
    let mut writer = BufWriter::new(file);
    serde_json::to_writer(&mut writer, &value)?;
    writer.write_all(b"\n")?;
    writer.flush()?;
    Ok(())
}
