//! Main configuration storage, independent of the requested XML dialect.
//! The 8.5.4.2145 experiments in #1649 changed CONFIG.version one field at
//! a time. CONFIGSAVE and leftover CONFIG rows never select the store.

use std::collections::BTreeMap;
use std::fmt::Write;

use flate2::{Decompress, FlushDecompress, Status};
use ibcmd_restructure::configuration_service::{inflate_complete_row_bounded, parse_version_plain};
use sha1::{Digest, Sha1};

use crate::error::corrupt;
use crate::pager::Pager;
use crate::{Cell, Error, FileDb, Result, Table, WriteSession, general, index};

const REFS: &str = "METADATAGENERATIONREFS";
const GENERATIONS: &str = "METADATAGENERATIONS";
const BLOBS: &str = "METADATABLOBSTORAGE";
const BLOCKS: &str = "METADATABLOCKSTORAGE";
const OBJECT_MODE: u32 = 80504;
const OBJECT_FEATURE: &str = "3b294bed-fed0-4338-ba85-4a9e4d03f4ed";
const REFUSAL: &str = "Конфигурация этой базы находится в хранилище платформы 8.5.4. ibcmd-rs пока не читает это хранилище. Используйте штатный ibcmd.";

// Only service records, a commit and two shallow trees. Never inflate the
// objects tree itself, let alone the configuration's module blobs.
const SERVICE_LIMIT: usize = 64 * 1024;
type Oid = [u8; 20];
type Tree<'a> = BTreeMap<&'a [u8], (bool, Oid)>;
type Fields<'a> = BTreeMap<&'a str, Cell>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigStorage {
    Classic,
    Objects,
    /// Higher modes have not been measured. Never allow the empty-base
    /// exception to authorize writes on an unknown platform.
    FutureObjects(u32),
}

impl FileDb {
    /// Select the authoritative store without following any generation.
    pub fn configuration_storage(&mut self) -> Result<ConfigStorage> {
        storage(&mut self.pager, &self.tables, &self.locale)
    }

    /// Admit ordinary main-configuration reads only on a classic or
    /// demonstrably empty object store. Extension-only reads stay independent.
    pub fn require_main_config(&mut self) -> Result<ConfigStorage> {
        require_main(&mut self.pager, &self.tables, &self.locale)
    }
}

impl WriteSession {
    /// Use the same locked descriptor as staging and publication.
    pub fn require_main_config(&self) -> Result<ConfigStorage> {
        require_main(&mut self.pager(&self.file)?, &self.tables, &self.locale)
    }
}

fn storage(
    pager: &mut Pager<'_>,
    tables: &BTreeMap<String, Table>,
    locale: &str,
) -> Result<ConfigStorage> {
    let names = [REFS, GENERATIONS, BLOBS, BLOCKS];
    let count = names
        .into_iter()
        .filter(|name| tables.contains_key(*name))
        .count();
    if count == 0 {
        return Ok(ConfigStorage::Classic);
    }
    if count != names.len() {
        return Err(corrupt(
            "Неполный набор таблиц хранилища 8.5.4. Используйте штатный ibcmd.",
        ));
    }

    // Select by the entire terminated filename, so even an orphaned nonzero
    // part is a malformed version, not a missing version.
    let table = crate::config_table(tables, "CONFIG")?;
    let key = index::collation_name_key(crate::known_collation(locale)?, "version")?;
    let Some(row) = general::indexed_record(
        pager,
        &table,
        &["FILENAME", "PARTNO"],
        &key,
        SERVICE_LIMIT as u64,
    )?
    else {
        return Ok(ConfigStorage::Objects);
    };
    let Some(Cell::Binary(bytes)) = row.get("BINARYDATA") else {
        return Err(corrupt("CONFIG.version: missing BINARYDATA"));
    };
    if !matches!(row.get("FILENAME"), Some(Cell::String(name)) if name.eq_ignore_ascii_case("version"))
        || number(&row, "PARTNO")? != 0
        || number(&row, "DATASIZE")? != bytes.len()
    {
        return Err(corrupt(
            "CONFIG.version: invalid indexed row or incomplete value",
        ));
    }
    let version = inflate_complete_row_bounded(bytes, SERVICE_LIMIT)
        .and_then(|plain| parse_version_plain(&plain))
        .map_err(|error| {
            corrupt(format!(
                "Не удалось прочитать CONFIG.version ({error:#}). Используйте штатный ibcmd."
            ))
        })?;
    Ok(if version.compatibility > OBJECT_MODE {
        ConfigStorage::FutureObjects(version.compatibility)
    } else if version.compatibility == OBJECT_MODE
        || version.features.iter().any(|id| id == OBJECT_FEATURE)
    {
        ConfigStorage::Objects
    } else {
        ConfigStorage::Classic
    })
}

fn require_main(
    pager: &mut Pager<'_>,
    tables: &BTreeMap<String, Table>,
    locale: &str,
) -> Result<ConfigStorage> {
    let selected = storage(pager, tables, locale)?;
    match selected {
        ConfigStorage::Classic => {}
        ConfigStorage::FutureObjects(mode) => {
            return Err(Error::Refused(format!(
                "Режим совместимости {mode} не проверен. {REFUSAL}"
            )));
        }
        ConfigStorage::Objects => match has_configuration(pager, tables, locale) {
            Ok(false) => {}
            Ok(true) => return Err(Error::Refused(REFUSAL.into())),
            Err(error) => return Err(Error::Refused(format!("{REFUSAL} ({error})"))),
        },
    }
    Ok(selected)
}

fn number(row: &Fields<'_>, field: &str) -> Result<usize> {
    match row.get(field) {
        Some(Cell::Number(value)) => value.parse().ok(),
        _ => None,
    }
    .ok_or_else(|| corrupt(format!("invalid {field}")))
}

fn oid(row: &Fields<'_>, field: &str) -> Result<Oid> {
    match row.get(field) {
        Some(Cell::Binary(bytes)) => bytes.as_slice().try_into().ok(),
        _ => None,
    }
    .ok_or_else(|| corrupt(format!("invalid {field}")))
}

fn by_oid<'a>(pager: &mut Pager<'_>, table: &'a Table, id: &Oid) -> Result<Fields<'a>> {
    let row = general::indexed_record(pager, table, &["OID"], id, SERVICE_LIMIT as u64)?
        .ok_or_else(|| corrupt(format!("{}: missing OID", table.name)))?;
    if oid(&row, "OID")? != *id {
        return Err(corrupt("OID differs from index key"));
    }
    Ok(row)
}

fn object(pager: &mut Pager<'_>, table: &Table, id: &Oid, kind: &str) -> Result<Vec<u8>> {
    let row = by_oid(pager, table, id)?;
    let Some(Cell::Binary(data)) = row.get("DATA") else {
        return Err(corrupt("missing object DATA"));
    };
    let len = number(&row, "UNPACKED")?;
    let header = format!("{kind} {len}\0");
    if number(&row, "TYPE")? != (if kind == "commit" { 1 } else { 2 })
        || number(&row, "PACKED")? != data.len()
        || len > SERVICE_LIMIT
    {
        return Err(corrupt("invalid object type or size"));
    }
    // Leave space for the decoder to consume the checksum, and require
    // StreamEnd even if a truncated stream produced all expected bytes.
    let size = header.len() + len;
    pager.materialize_object((size + 1) as u64)?;
    let mut raw = vec![0; size + 1];
    let mut decoder = Decompress::new(true);
    let status = decoder
        .decompress(data, &mut raw, FlushDecompress::Finish)
        .map_err(|_| corrupt("invalid zlib object"))?;
    raw.truncate(size);
    if status != Status::StreamEnd
        || decoder.total_in() != data.len() as u64
        || decoder.total_out() != size as u64
        || !raw.starts_with(header.as_bytes())
        || Sha1::digest(&raw)[..] != id[..]
    {
        return Err(corrupt("invalid object framing or SHA-1"));
    }
    Ok(raw.split_off(header.len()))
}

fn tree(mut bytes: &[u8]) -> Result<Tree<'_>> {
    let mut entries = BTreeMap::new();
    while !bytes.is_empty() {
        let end = bytes
            .iter()
            .position(|&b| b == 0)
            .ok_or_else(|| corrupt("unterminated tree entry"))?;
        let entry = &bytes[..end];
        let (directory, name) = if let Some(name) = entry.strip_prefix(b"40000 ") {
            (true, name)
        } else {
            (
                false,
                entry
                    .strip_prefix(b"100600 ")
                    .ok_or_else(|| corrupt("invalid tree mode"))?,
            )
        };
        let (id, rest) = bytes[end + 1..]
            .split_first_chunk::<20>()
            .ok_or_else(|| corrupt("short tree OID"))?;
        if name.is_empty()
            || name.contains(&b'/')
            || entries.insert(name, (directory, *id)).is_some()
        {
            return Err(corrupt("invalid or duplicate tree entry"));
        }
        bytes = rest;
    }
    Ok(entries)
}

fn has_configuration(
    pager: &mut Pager<'_>,
    tables: &BTreeMap<String, Table>,
    locale: &str,
) -> Result<bool> {
    let key = index::collation_text_key(crate::known_collation(locale)?, "main:head")?;
    let head = general::indexed_record(pager, &tables[REFS], &["REF"], &key, SERVICE_LIMIT as u64)?
        .ok_or_else(|| corrupt("missing main:head"))?;
    if !matches!(head.get("REF"), Some(Cell::String(name)) if name.eq_ignore_ascii_case("main:head"))
    {
        return Err(corrupt("main:head differs from index key"));
    }
    let commit_id = oid(&head, "OID")?;
    let generation = by_oid(pager, &tables[GENERATIONS], &commit_id)?;
    let root_id = oid(&generation, "GENID")?;
    let blobs = &tables[BLOBS];
    let commit = object(pager, blobs, &commit_id, "commit")?;
    let mut tree_line = String::from("tree ");
    for byte in root_id {
        write!(tree_line, "{byte:02x}").expect("writing to a String");
    }
    tree_line.push('\n');
    if !commit.starts_with(tree_line.as_bytes()) {
        return Err(corrupt("commit tree differs from GENID"));
    }
    let root = object(pager, blobs, &root_id, "tree")?;
    let root = tree(&root)?;
    let Some((true, config_id)) = root.get(b"config".as_slice()) else {
        return Err(corrupt("missing config tree"));
    };
    let config = object(pager, blobs, config_id, "tree")?;
    let entries = tree(&config)?;
    if matches!(entries.get(b"objects".as_slice()), Some((true, _))) {
        return Ok(true);
    }
    // The native empty templates have precisely these two entries. Do
    // not follow unrelated root links (dbschema can legitimately dangle).
    if entries.len() != 2
        || ![b"info".as_slice(), b"version"]
            .iter()
            .all(|name| matches!(entries.get(*name), Some((false, _))))
    {
        return Err(corrupt("unrecognized empty config tree"));
    }
    // Block-backed values have no measured layout. Only admit an empty
    // store if its block index is empty too, without fetching any blocks.
    if general::indexed_number(pager, &tables[BLOCKS], &["OID"], &[])?.is_some() {
        return Err(corrupt("unsupported block storage"));
    }
    Ok(false)
}
