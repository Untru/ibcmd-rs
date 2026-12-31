//! Main configuration storage, independent of the requested XML dialect.
//! The 8.5.4.2145 experiments in #1649 changed CONFIG.version one field at
//! a time. CONFIGSAVE and leftover CONFIG rows never select the store.

mod read;

pub use read::{ConfigHead, ObjectConfiguration};
pub(crate) use read::{decode_framed, version_leaves};

use std::collections::BTreeMap;
use std::fmt::Write;

use ibcmd_restructure::configuration_service::{
    CompatibilityMode, ConfigurationVersion, inflate_complete_row_bounded, parse_version_plain,
};

use crate::error::corrupt;
use crate::pager::Pager;
use crate::{
    Cell, Collation, ConfigRow, Error, FileDb, Result, Table, WriteSession, config, general, index,
};

pub(crate) const REFS: &str = "METADATAGENERATIONREFS";
pub(crate) const GENERATIONS: &str = "METADATAGENERATIONS";
pub(crate) const BLOBS: &str = "METADATABLOBSTORAGE";
pub(crate) const BLOCKS: &str = "METADATABLOCKSTORAGE";
const REFUSAL: &str = "Конфигурация этой базы находится в хранилище платформы 8.5.4. Эта операция пока не поддерживается. Используйте штатный ibcmd.";

// The write guard reads only service records, a commit and two shallow trees.
// It never inflates the objects tree or the configuration's module blobs.
const SERVICE_LIMIT: usize = 64 * 1024;
type Oid = [u8; 20];
pub(crate) type Tree<'a> = BTreeMap<&'a [u8], (bool, Oid)>;
type Fields<'a> = BTreeMap<&'a str, Cell>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigStorage {
    Classic,
    Objects,
    /// Higher modes have not been measured. Never allow the empty-base
    /// exception to authorize writes on an unknown platform.
    FutureObjects(u32),
}

impl ConfigStorage {
    /// Operations that cannot use an object generation must also refuse
    /// empty and reset stores. CONFIGSAVE alone cannot tell them apart.
    pub fn require_classic_operation(self, operation: &str) -> Result<()> {
        match self {
            Self::Classic => Ok(()),
            Self::Objects => Err(Error::Refused(format!(
                "{operation} в хранилище 8.5.4 пока не поддерживается. Используйте штатный ibcmd."
            ))),
            Self::FutureObjects(mode) => Err(Error::Refused(format!(
                "Режим совместимости {mode} новее 8.5.4. Используйте штатный ibcmd."
            ))),
        }
    }

    /// Bound the CF service element before allocating its compressed data.
    pub const MAX_VERSION_BYTES: u64 = SERVICE_LIMIT as u64;

    fn for_version<'a>(
        mode: CompatibilityMode,
        features: impl IntoIterator<Item = &'a str>,
    ) -> Self {
        if mode.is_future() {
            Self::FutureObjects(mode.packed())
        } else if mode.uses_objects()
            || features
                .into_iter()
                .any(|id| id == CompatibilityMode::OBJECT_FEATURE)
        {
            Self::Objects
        } else {
            Self::Classic
        }
    }

    /// Check the prospective main configuration on a template with METADATA*.
    /// A classic CONFIG write cannot publish into the object store.
    pub fn require_classic_mode<'a>(
        mode: u32,
        features: impl IntoIterator<Item = &'a str>,
    ) -> Result<()> {
        let compatibility = checked_mode(mode)?;
        let reason = match Self::for_version(compatibility, features) {
            Self::Classic => return Ok(()),
            Self::FutureObjects(_) => format!("непроверенный режим совместимости {mode}"),
            Self::Objects if compatibility.uses_objects() => format!("режим совместимости {mode}"),
            Self::Objects => "режим объектного хранения".to_owned(),
        };
        Err(Error::Refused(format!(
            "ibcmd-rs пока не поддерживает {reason} в файловой базе 8.5.4. Используйте штатный ibcmd."
        )))
    }

    /// The preflight for combined create/apply and the locked classic
    /// stage must enforce the same schema boundary as object publication.
    pub fn require_measured_apply(mode: u32) -> Result<()> {
        if mode == CompatibilityMode::ORDINARY_ONLY.packed() {
            return Err(Error::Refused(
                "Несоответствие режима совместимости. Платформа 8.5.4 не применяет конфигурации в режиме Version8_1.".into(),
            ));
        }
        if !checked_mode(mode)?.can_apply_classic() {
            return Err(Error::Refused(format!(
                "Для применения конфигурации в режиме {mode} используйте штатный ibcmd 8.5.4 (infobase config apply)."
            )));
        }
        Ok(())
    }

    /// A Version8_1 import can be prepared, but 8.5.4 refuses its apply.
    pub fn require_classic_apply(bytes: &[u8]) -> Result<()> {
        Self::require_measured_apply(Self::classic_version_mode(bytes)?.packed())
    }

    /// The same check for a raw-DEFLATE version row from a CF or a stage.
    pub fn require_classic_version(bytes: &[u8]) -> Result<()> {
        Self::classic_version_mode(bytes).map(|_| ())
    }

    fn classic_version_mode(bytes: &[u8]) -> Result<CompatibilityMode> {
        let version = decode_version(bytes)?;
        Self::require_classic_mode(
            version.compatibility,
            version.features.iter().map(String::as_str),
        )?;
        version
            .file_mode(false)
            .map_err(|e| Error::Refused(format!("version: {e}. Используйте штатный ibcmd 8.5.4.")))
    }
}

impl FileDb {
    /// Select the authoritative store without following any generation.
    pub fn configuration_storage(&mut self) -> Result<ConfigStorage> {
        storage(&mut self.pager, &self.tables, &self.locale).map(|(selected, _)| selected)
    }

    /// Preflight for operations that still require writable classic tables.
    pub fn require_main_config(&mut self) -> Result<ConfigStorage> {
        require_main(&mut self.pager, &self.tables, &self.locale)
    }
}

impl WriteSession {
    /// Select the authoritative store without opening another file descriptor.
    pub fn configuration_storage(&self) -> Result<ConfigStorage> {
        storage(&mut self.pager(&self.file)?, &self.tables, &self.locale).map(|(store, _)| store)
    }

    /// Use the same locked descriptor as staging and publication.
    pub fn require_main_config(&self) -> Result<ConfigStorage> {
        require_main(&mut self.pager(&self.file)?, &self.tables, &self.locale)
    }

    /// A classic active configuration can still have all four tables after
    /// its first apply. Check the tables, independently of the active mode.
    pub fn has_object_tables(&self) -> Result<bool> {
        has_object_tables(&self.tables)
    }

    /// A selected delta can omit version and inherit the admitted active row.
    pub fn require_config_write(&self, rows: &[ConfigRow]) -> Result<()> {
        if self.has_object_tables()? {
            for row in rows
                .iter()
                .filter(|row| row.file_name.eq_ignore_ascii_case("version"))
            {
                if row.part_no != 0 || row.data_size != row.binary.len() as u64 {
                    return Err(corrupt("incomplete configuration version"));
                }
                ConfigStorage::require_classic_version(&row.binary)?;
            }
        }
        Ok(())
    }
}

fn has_object_tables(tables: &BTreeMap<String, Table>) -> Result<bool> {
    let names = [REFS, GENERATIONS, BLOBS, BLOCKS];
    let count = names
        .into_iter()
        .filter(|name| tables.contains_key(*name))
        .count();
    if count == 0 {
        return Ok(false);
    }
    if count != names.len() {
        return Err(corrupt(
            "Неполный набор таблиц хранилища 8.5.4. Используйте штатный ibcmd.",
        ));
    }
    Ok(true)
}

fn version_number(pager: &mut Pager<'_>, table: &Table, locale: &str) -> Result<Option<u32>> {
    if let Some(collation) = Collation::for_locale(locale) {
        // The terminated filename also finds an orphaned nonzero part.
        let key = index::collation_name_key(collation, "version")?;
        if let Some(number) = general::indexed_number(pager, table, &["FILENAME", "PARTNO"], &key)?
        {
            return Ok(Some(number));
        }
    }
    // An unknown collation cannot locate the key. Even a measured index can
    // miss the last leaf under a stale branch bound. Never infer absence from
    // either case. No CONFIG blob is fetched during this scan.
    let mut found = None;
    for header in config::read_records(pager, table, false)? {
        if header.row.file_name.eq_ignore_ascii_case("version") {
            if header.row.part_no != 0 || found.is_some() {
                return Err(corrupt(format!(
                    "{}.version: orphan or duplicate part",
                    table.name
                )));
            }
            found = Some(header.number);
        }
    }
    Ok(found)
}

fn checked_mode(mode: u32) -> Result<CompatibilityMode> {
    CompatibilityMode::from_packed(mode).map_err(|e| Error::Refused(e.to_string()))
}

/// CONFIG.version records the mode on entry into object storage.
/// Only db:head has the current applied mode after an object-to-object switch.
pub(crate) fn storage(
    pager: &mut Pager<'_>,
    tables: &BTreeMap<String, Table>,
    locale: &str,
) -> Result<(ConfigStorage, Option<CompatibilityMode>)> {
    if !has_object_tables(tables)? {
        return Ok((ConfigStorage::Classic, None));
    }
    let table = crate::config_table(tables, "CONFIG")?;
    let Some(version) = table_version(pager, &table, locale)? else {
        return Ok((ConfigStorage::Objects, None));
    };
    version
        .validate_file_features()
        .map_err(|e| Error::Refused(format!("CONFIG.version: {e}")))?;
    let mode = checked_mode(version.compatibility)?;
    let selected = ConfigStorage::for_version(mode, version.features.iter().map(String::as_str));
    Ok((selected, Some(mode)))
}

pub(crate) fn table_version(
    pager: &mut Pager<'_>,
    table: &Table,
    locale: &str,
) -> Result<Option<ConfigurationVersion>> {
    let Some(record) = version_number(pager, table, locale)? else {
        return Ok(None);
    };
    let row = general::record_at(pager, table, record, SERVICE_LIMIT as u64)?;
    let Some(Cell::Binary(bytes)) = row.get("BINARYDATA") else {
        return Err(corrupt(format!(
            "{}.version: missing BINARYDATA",
            table.name
        )));
    };
    if !matches!(row.get("FILENAME"), Some(Cell::String(name)) if name.eq_ignore_ascii_case("version"))
        || number(&row, "PARTNO")? != 0
        || number(&row, "ATTRIBUTES")? != 0
        || number(&row, "DATASIZE")? != bytes.len()
    {
        return Err(corrupt(format!(
            "{}.version: invalid indexed row or incomplete value",
            table.name
        )));
    }
    decode_version(bytes).map(Some)
}

pub(crate) fn decode_version(bytes: &[u8]) -> Result<ConfigurationVersion> {
    inflate_complete_row_bounded(bytes, SERVICE_LIMIT)
        .and_then(|plain| parse_version_plain(&plain))
        .map_err(|error| {
            corrupt(format!(
                "Не удалось прочитать строку version ({error:#}). Используйте штатный ibcmd."
            ))
        })
}

fn require_main(
    pager: &mut Pager<'_>,
    tables: &BTreeMap<String, Table>,
    locale: &str,
) -> Result<ConfigStorage> {
    let (selected, _) = storage(pager, tables, locale)?;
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
    indexed_oid(pager, table, id, SERVICE_LIMIT as u64)
}

fn indexed_oid<'a>(
    pager: &mut Pager<'_>,
    table: &'a Table,
    id: &Oid,
    max_bytes: u64,
) -> Result<Fields<'a>> {
    let row = general::indexed_record(pager, table, &["OID"], id, max_bytes)?
        .ok_or_else(|| corrupt(format!("{}: missing OID", table.name)))?;
    if oid(&row, "OID")? != *id {
        return Err(corrupt("OID differs from index key"));
    }
    Ok(row)
}

fn object(pager: &mut Pager<'_>, table: &Table, id: &Oid, kind: &str) -> Result<Vec<u8>> {
    let row = by_oid(pager, table, id)?;
    if number(&row, "UNPACKED")? > SERVICE_LIMIT {
        return Err(corrupt("oversized service object"));
    }
    let mut body = Vec::new();
    read::decode(pager, &row, id, kind, &mut body)?;
    Ok(body)
}

pub(crate) fn tree(mut bytes: &[u8]) -> Result<Tree<'_>> {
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

fn main_head(pager: &mut Pager<'_>, table: &Table, locale: &str) -> Result<Oid> {
    fn is_head(row: &Fields<'_>) -> bool {
        matches!(row.get("REF"), Some(Cell::String(name)) if name.eq_ignore_ascii_case("main:head"))
    }
    if let Some(collation) = Collation::for_locale(locale) {
        let key = index::collation_text_key(collation, "main:head")?;
        let head = general::indexed_record(pager, table, &["REF"], &key, SERVICE_LIMIT as u64)?
            .ok_or_else(|| corrupt("missing main:head"))?;
        if !is_head(&head) {
            return Err(corrupt("main:head differs from index key"));
        }
        return oid(&head, "OID");
    }
    // Only the small refs table has a locale-dependent key. Generations
    // and objects remain point reads through their binary OID indexes.
    let mut head = None;
    for row in general::read(pager, table)? {
        let fields: Fields<'_> = table
            .fields
            .iter()
            .map(|field| field.name.as_str())
            .zip(row)
            .collect();
        if is_head(&fields) && head.replace(oid(&fields, "OID")?).is_some() {
            return Err(corrupt("duplicate main:head"));
        }
    }
    head.ok_or_else(|| corrupt("missing main:head"))
}

fn has_configuration(
    pager: &mut Pager<'_>,
    tables: &BTreeMap<String, Table>,
    locale: &str,
) -> Result<bool> {
    let commit_id = main_head(pager, &tables[REFS], locale)?;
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
