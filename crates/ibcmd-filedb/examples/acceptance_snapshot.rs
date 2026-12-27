//! Read the two configuration tables and an indexed catalog row in a disposable File test.
//! Seeding accepts a database image on stdin and only ever writes into a new directory.
use ibcmd_filedb::{Cell, DATA_FILE, FieldKind, FileDb, Mutation, Row, regenerated_row_version};
use sha2::{Digest, Sha256};
use std::{env, error::Error, fs, io, path::Path};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn fingerprint(reader: &mut FileDb, name: &str) -> Result<String> {
    let mut rows = reader.config_rows(name)?;
    rows.sort_by(|a, b| (&a.file_name, a.part_no).cmp(&(&b.file_name, b.part_no)));
    let mut hash = Sha256::new();
    for row in rows {
        hash.update((row.file_name.len() as u64).to_le_bytes());
        hash.update(row.file_name.as_bytes());
        hash.update(row.part_no.to_le_bytes());
        hash.update(row.attributes.to_le_bytes());
        hash.update(row.data_size.to_le_bytes());
        hash.update((row.binary.len() as u64).to_le_bytes());
        hash.update(row.binary);
    }
    Ok(format!("{:x}", hash.finalize()))
}

// The pilot contains exactly one catalog. A new physical table would itself
// change the schema inventory and make the real apply refuse the database.
fn control(reader: &FileDb, marker: &str) -> Result<(String, Row)> {
    let mut catalogs = reader.tables().filter(|t| {
        t.name
            .to_ascii_uppercase()
            .strip_prefix("_REFERENCE")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    });
    let catalog = catalogs.next().ok_or("missing synthetic catalog")?;
    if catalogs.next().is_some() || catalog.indexes.is_empty() {
        return Err("expected one indexed synthetic catalog".into());
    }
    let names: Vec<_> = catalog
        .fields
        .iter()
        .map(|field| field.name.as_str())
        .collect();
    let mut row = vec![
        Cell::Binary(u128::from_str_radix(marker, 16)?.to_be_bytes().to_vec()),
        Cell::RowVersion(regenerated_row_version(0)?),
        Cell::Bool(false),
        Cell::Binary(vec![0; 16]),
    ];
    match names.as_slice() {
        [
            "_IDRREF",
            "_VERSION",
            "_MARKED",
            "_PREDEFINEDID",
            "_CODE",
            "_DESCRIPTION",
        ] => row.push(match catalog.fields[4].kind {
            FieldKind::Numeric => Cell::Number("1".into()),
            FieldKind::VarString | FieldKind::FixedString => Cell::String("1".into()),
            _ => return Err("unexpected catalog code type".into()),
        }),
        [
            "_IDRREF",
            "_VERSION",
            "_MARKED",
            "_PREDEFINEDID",
            "_DESCRIPTION",
        ] => (),
        _ => return Err(format!("unexpected catalog layout {names:?}").into()),
    }
    row.push(Cell::String(format!("P0-{}", &marker[..12])));
    Ok((catalog.name.clone(), row))
}

fn seed(path: &Path, marker: &str) -> Result<()> {
    fs::create_dir(path)?;
    let mut data = fs::File::create_new(path.join(DATA_FILE))?;
    io::copy(&mut io::stdin().lock(), &mut data)?;
    drop(data);
    let mut reader = FileDb::open(path)?;
    let (table, row) = control(&reader, marker)?;
    if !reader.rows(&table)?.is_empty() {
        return Err("synthetic catalog already populated".into());
    }
    drop(reader);
    ibcmd_filedb::open_for_write(path)?.mutate(&[Mutation::Rows {
        table: &table,
        rows: &[row],
    }])?;
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [action, marker] = args.as_slice() else {
        return Err("expected seed|read and 32 hex digits".into());
    };
    if marker.len() != 32 || !marker.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("invalid File marker".into());
    }
    let path = env::current_dir()?.join(format!("file-{marker}"));
    match action.as_str() {
        "seed" => seed(&path, marker)?,
        "read" => (),
        _ => return Err("unsupported action".into()),
    }
    let mut reader = FileDb::open(&path)?;
    let (table, row) = control(&reader, marker)?;
    let index_count = reader.table(&table).ok_or("missing catalog")?.indexes.len();
    if reader.rows(&table)? != [row] || reader.verify_table_indexes(&table)? != index_count {
        return Err("unrelated File control row or its index changed".into());
    }
    println!(
        "{marker} {} {}",
        fingerprint(&mut reader, "CONFIG")?,
        fingerprint(&mut reader, "CONFIGSAVE")?
    );
    Ok(())
}
