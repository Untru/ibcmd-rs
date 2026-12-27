//! Read the two configuration tables and an indexed catalog row in a disposable File test.
//! Seeding accepts a database image on stdin and only ever writes into a new directory.
use ibcmd_filedb::{Cell, DATA_FILE, FieldKind, FileDb, Mutation, Row, regenerated_row_version};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row, names::DbNames, service_cache::DB_NAMES,
};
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

// File and SQL use the same main configuration allocation, never the extension UUID.
fn reference_number(compressed: &[u8], uuid: &str) -> Result<u64> {
    let names = DbNames::parse_strict(&inflate_complete_row(compressed)?)?;
    // number_of alone returns the first match, including in a conflicting book.
    names.structural_allocation_ledger()?;
    names
        .number_of(uuid, "Reference")
        .ok_or_else(|| "missing base catalog allocation".into())
}

fn base_table(reader: &mut FileDb, uuid: &str) -> Result<String> {
    let params = reader.config_rows("PARAMS")?;
    let mut rows = params
        .iter()
        .filter(|r| r.file_name.eq_ignore_ascii_case(DB_NAMES));
    let row = rows.next().ok_or("missing main DBNames")?;
    if rows.next().is_some() || row.part_no != 0 || row.data_size != row.binary.len() as u64 {
        return Err("expected one complete main DBNames part".into());
    }
    Ok(format!(
        "_REFERENCE{}",
        reference_number(&row.binary, uuid)?
    ))
}

fn control(reader: &mut FileDb, marker: &str, uuid: Option<&str>) -> Result<(String, Row)> {
    let target = uuid.map(|id| base_table(reader, id)).transpose()?;
    let mut catalogs = reader.tables().filter(|t| {
        if let Some(name) = &target {
            return t.name.eq_ignore_ascii_case(name);
        }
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

fn seed(path: &Path, marker: &str, uuid: Option<&str>) -> Result<()> {
    fs::create_dir(path)?;
    let mut data = fs::File::create_new(path.join(DATA_FILE))?;
    io::copy(&mut io::stdin().lock(), &mut data)?;
    drop(data);
    let mut reader = FileDb::open(path)?;
    let (table, row) = control(&mut reader, marker, uuid)?;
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
    let (action, marker, uuid) = match args.as_slice() {
        [action, uuid] if action == "reference" => {
            let mut compressed = Vec::new();
            io::copy(&mut io::stdin().lock(), &mut compressed)?;
            println!("{}", reference_number(&compressed, uuid)?);
            return Ok(());
        }
        [action, marker] => (action, marker, None),
        [action, marker, uuid] => (action, marker, Some(uuid.as_str())),
        _ => return Err("expected seed|read MARKER [BASE_UUID] or reference BASE_UUID".into()),
    };
    if marker.len() != 32 || !marker.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("invalid File marker".into());
    }
    let path = env::current_dir()?.join(format!("file-{marker}"));
    match action.as_str() {
        "seed" => seed(&path, marker, uuid)?,
        "read" => (),
        _ => return Err("unsupported action".into()),
    }
    let mut reader = FileDb::open(&path)?;
    let (table, row) = control(&mut reader, marker, uuid)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "193974b9-daaa-5b64-9d7e-cf3491c0991d";

    fn bootstrap() -> Result<DbNames> {
        let mut names = DbNames::parse_strict(include_bytes!(
            "../../../docs/apply/evidence/native-create-8.3.27/DBNames.txt"
        ))?;
        for id in [
            "dcaebd80-d291-5781-b0b0-e7a4d97cdee7",
            BASE,
            "fb29b214-0485-5339-a1bf-fc6adf00ebab",
        ] {
            names.append(id, "Reference", names.max + 1)?;
        }
        Ok(names)
    }

    #[test]
    fn marker_follows_the_adopted_base_among_three_catalogs() -> Result<()> {
        let mut names = bootstrap()?;
        let expected = names.max - 1;
        names.append(BASE, "Fld", names.max + 1)?;
        let mut packed = names.to_row()?;
        assert_eq!(reference_number(&packed, BASE)?, expected);
        assert!(reference_number(&packed, "47735296-34a3-5246-a45b-69f19c61b48a").is_err());
        packed.pop();
        assert!(reference_number(&packed, BASE).is_err());
        Ok(())
    }

    #[test]
    fn marker_refuses_conflicting_owners_and_shared_numbers() -> Result<()> {
        let mut names = bootstrap()?;
        names.append(BASE, "reference", names.max + 1)?;
        assert!(reference_number(&names.to_row()?, BASE).is_err());
        let mut names = bootstrap()?;
        names.entries.last_mut().unwrap().number = names.max - 1;
        assert!(reference_number(&names.to_row()?, BASE).is_err());
        Ok(())
    }
}
