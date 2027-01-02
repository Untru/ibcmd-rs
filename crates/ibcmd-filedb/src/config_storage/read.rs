//! Read-only projection of an 8.5.4 generation. No old rows participate
//! in the projection. An empty store can still have a pending classic import.
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

use flate2::write::DeflateEncoder;
use flate2::{Compression, Decompress, FlushDecompress, Status};
use ibcmd_restructure::brace::{Brace, NIL_UUID, serialize_row};
use ibcmd_restructure::configuration_service::{parse_root_plain, parse_version_plain};
use sha1::{Digest, Sha1};
use uuid::Uuid;

use super::{
    BLOBS, BLOCKS, ConfigStorage, Fields, GENERATIONS, Oid, REFS, SERVICE_LIMIT, Tree, by_oid,
    number, oid, tree,
};
use crate::error::corrupt;
use crate::general::{self, images::Images};
use crate::object::Object;
use crate::pager::Pager;
use crate::{Cell, Error, FileDb, Result, Table, WriteSession};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigHead {
    Main,
    Database,
}

#[derive(Debug)]
pub struct ObjectConfiguration {
    /// The full config tree identity, independent of the commit.
    pub generation: String,
    pub pending: bool,
    /// Only a full projection verifies whether db:head is uninitialized.
    pub(crate) database_empty: bool,
    /// Physical CONFIGSAVE count only for a stage hidden by an empty store.
    pub classic_staged_rows: usize,
    /// Native XML stamps when no explicit versions tree exists.
    pub blob_versions: Option<BTreeMap<String, String>>,
    /// Complete logical inventory, including external files.
    pub names: BTreeSet<String>,
    /// Logical CONFIG values requested, in raw DEFLATE form.
    pub rows: BTreeMap<String, Vec<u8>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Payload<'a> {
    All,
    Descriptors,
    ZoneDescriptors(Option<&'a str>),
    Inventory,
    Pending,
}

impl FileDb {
    /// None selects the classic loader. A recognized empty object generation
    /// is Some with zero rows, even if old physical rows survived a migration.
    pub fn object_configuration(
        &mut self,
        head: ConfigHead,
    ) -> Result<Option<ObjectConfiguration>> {
        self.read_objects(head, Payload::All)
    }

    /// Read the applied reference graph. Verify external files without
    /// retaining their bodies in the extension loader.
    pub fn object_base_descriptors(&mut self) -> Result<Option<ObjectConfiguration>> {
        self.read_objects(ConfigHead::Database, Payload::Descriptors)
    }

    /// Only for extension export after verifying a settled SchemaStorage 1.
    /// Resolve the ordinary base and verify its additional zone references.
    pub fn object_zone_descriptors(&mut self) -> Result<Option<ObjectConfiguration>> {
        self.object_zone_descriptors_with_file(None)
    }

    /// A merged predefined service also needs one base body. Retain just
    /// that external file in the same verified pass over the applied tree.
    pub fn object_zone_descriptors_with_file(
        &mut self,
        external: Option<&str>,
    ) -> Result<Option<ObjectConfiguration>> {
        self.read_objects(ConfigHead::Database, Payload::ZoneDescriptors(external))
    }

    /// Read the applied main allocation book for a structural extension.
    /// PARAMS retains the initial book and the zone has its own empty one.
    pub fn object_zone_db_names(&mut self) -> Result<Vec<u8>> {
        if self.configuration_storage()? != ConfigStorage::Objects {
            return Err(corrupt("no object storage for extension zone"));
        }
        let (_, db) = refs(&mut self.pager, &self.tables, true)?;
        let row = by_oid(&mut self.pager, &self.tables[GENERATIONS], &db)?;
        if number(&row, "KIND")? != 3 {
            return Err(corrupt("DBNames requires an applied generation"));
        }
        let root = oid(&row, "GENID")?;
        let blobs = &self.tables[BLOBS];
        let bytes = super::object(&mut self.pager, blobs, &root, "tree")?;
        let folder = entry(&tree(&bytes)?, "dbnames", true)?;
        let bytes = super::object(&mut self.pager, blobs, &folder, "tree")?;
        let files = tree(&bytes)?;
        if files.len() != 1 {
            return Err(corrupt("unexpected applied DBNames tree"));
        }
        let book = entry(&files, "DBNames", false)?;
        // Like the config inventory, this grows with the application. Only
        // the enclosing trees are service objects. Charge the packed record
        // and the exact framed output to the normal pager budget.
        let row = super::indexed_oid(&mut self.pager, blobs, &book, u64::MAX)?;
        let mut body = Vec::new();
        decode(&mut self.pager, &row, &book, "blob", &mut body)?;
        Ok(body)
    }

    /// Compare heads and count only the main inventory when they differ.
    /// An empty store may hide a classic stage until the first apply.
    pub fn object_pending(&mut self) -> Result<Option<(bool, usize)>> {
        Ok(self
            .read_objects(ConfigHead::Main, Payload::Pending)?
            .map(|config| {
                let count = if config.pending {
                    config.names.len() + config.classic_staged_rows
                } else {
                    0
                };
                (config.pending, count)
            }))
    }

    fn read_objects(
        &mut self,
        head: ConfigHead,
        payload: Payload<'_>,
    ) -> Result<Option<ObjectConfiguration>> {
        let storage = self.configuration_storage()?;
        project(storage, &mut self.pager, &self.tables, head, payload)
    }
}

impl WriteSession {
    /// Resolve both heads and project one through the locked descriptor.
    pub fn object_configuration(&self, head: ConfigHead) -> Result<Option<ObjectConfiguration>> {
        let mut pager = self.pager(&self.file)?;
        let (storage, selector) = super::storage(&mut pager, &self.tables, &self.locale)?;
        let config = project(storage, &mut pager, &self.tables, head, Payload::All)?;
        if let Some(main) = &config {
            // CONFIG.version records entry into object storage. Both 80503
            // and 80504 remain valid across a later switch in either direction.
            let reason = match selector {
                Some(mode) if !mode.uses_objects() => {
                    "CONFIG.version задаёт прежний режим хранения"
                }
                Some(_) if main.database_empty => "в CONFIG есть version, но db:head пуст",
                None if !main.database_empty => {
                    "у db:head есть конфигурация, но в CONFIG нет version"
                }
                _ => return Ok(config),
            };
            return Err(Error::Refused(format!(
                "Хранилище 8.5.4: {reason}. Используйте штатный ibcmd."
            )));
        }
        Ok(config)
    }
}

fn project(
    storage: ConfigStorage,
    pager: &mut Pager<'_>,
    tables: &BTreeMap<String, Table>,
    head: ConfigHead,
    payload: Payload<'_>,
) -> Result<Option<ObjectConfiguration>> {
    match storage {
        ConfigStorage::Classic => Ok(None),
        ConfigStorage::FutureObjects(mode) => Err(Error::Refused(format!(
            "Режим совместимости {mode} новее 8.5.4. Используйте штатный ibcmd."
        ))),
        ConfigStorage::Objects => read(pager, tables, head, payload)
            .map(Some)
            .map_err(|e| Error::Refused(format!("8.5.4: {e}. Используйте штатный ibcmd."))),
    }
}

fn hex(id: &Oid) -> String {
    use std::fmt::Write;
    let mut value = String::with_capacity(40);
    for byte in id {
        write!(value, "{byte:02x}").expect("writing to a String");
    }
    value
}

/// Verify one complete RFC 1950 stream. Limit by actual output as well as
/// declared length. Never allocate UNPACKED bytes from the untrusted header.
pub(super) fn decode(
    pager: &mut Pager<'_>,
    row: &Fields<'_>,
    id: &Oid,
    kind: &str,
    out: &mut impl Write,
) -> Result<()> {
    let Some(Cell::Binary(data)) = row.get("DATA") else {
        return Err(corrupt("missing DATA"));
    };
    let code = match kind {
        "commit" => 1,
        "tree" => 2,
        "blob" => 3,
        _ => return Err(corrupt("unsupported object type")),
    };
    if number(row, "TYPE")? != code || number(row, "PACKED")? != data.len() {
        return Err(corrupt("incorrect TYPE or PACKED"));
    }
    let len = number(row, "UNPACKED")?;
    decode_framed(pager, data, id, kind, len, out)
}

pub(crate) fn decode_framed(
    pager: &mut Pager<'_>,
    data: &[u8],
    id: &Oid,
    kind: &str,
    len: usize,
    out: &mut impl Write,
) -> Result<()> {
    let header = format!("{kind} {len}\0");
    let size = len
        .checked_add(header.len())
        .ok_or_else(|| corrupt("UNPACKED overflow"))?;
    pager.materialize_object(size as u64)?;
    let mut decoder = Decompress::new(true);
    let mut hash = Sha1::new();
    let mut buffer = [0; 32 * 1024];
    let mut prefix = header.as_bytes();
    loop {
        pager.check_read()?;
        let start = decoder.total_in() as usize;
        let before = decoder.total_out();
        let status = decoder
            .decompress(&data[start..], &mut buffer, FlushDecompress::None)
            .map_err(|_| corrupt("invalid zlib stream"))?;
        let chunk = &buffer[..(decoder.total_out() - before) as usize];
        let common = prefix.len().min(chunk.len());
        if decoder.total_out() > size as u64 || chunk[..common] != prefix[..common] {
            return Err(corrupt("invalid object header or UNPACKED"));
        }
        prefix = &prefix[common..];
        hash.update(chunk);
        out.write_all(&chunk[common..])?;
        if status == Status::StreamEnd {
            break;
        }
        if decoder.total_in() as usize == start && chunk.is_empty() {
            return Err(corrupt("truncated zlib stream"));
        }
    }
    if decoder.total_in() != data.len() as u64 || decoder.total_out() != size as u64 {
        return Err(corrupt("trailing data or incorrect UNPACKED"));
    }
    if hash.finalize()[..] != id[..] {
        return Err(corrupt("incorrect SHA-1"));
    }
    Ok(())
}

struct Store<'a, 'p, 'f> {
    images: Option<Images<'a>>,
    tables: &'a BTreeMap<String, Table>,
    pager: &'p mut Pager<'f>,
    verified_files: BTreeSet<Oid>,
}

impl Store<'_, '_, '_> {
    fn unpack(&mut self, path: &str, id: &Oid, kind: &str, out: &mut impl Write) -> Result<()> {
        let row = match &self.images {
            Some(images) => images.read(self.pager, id),
            // A directory of file names can exceed the service row limit.
            None if matches!(path, "config/objects" | "config/externals") => {
                super::indexed_oid(self.pager, &self.tables[BLOBS], id, u64::MAX)
            }
            None => by_oid(self.pager, &self.tables[BLOBS], id),
        };
        row.and_then(|row| decode(self.pager, &row, id, kind, out))
            .map_err(|e| corrupt(format!("{BLOBS} {path} OID {}: {e}", hex(id))))
    }

    fn body(&mut self, path: &str, id: &Oid, kind: &str) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.unpack(path, id, kind, &mut bytes)?;
        Ok(bytes)
    }

    fn config_id(&mut self, generations: &Table, name: &str, id: &Oid) -> Result<Oid> {
        let generation = by_oid(self.pager, generations, id)
            .map_err(|e| corrupt(format!("{GENERATIONS} OID {}: {e}", hex(id))))?;
        let root = oid(&generation, "GENID")?;
        let parent = oid(&generation, "PARENTID")?;
        let kind = number(&generation, "KIND")?;
        let commit = self.body(name, id, "commit")?;
        validate_commit(&commit, &root, &parent, kind)
            .map_err(|e| corrupt(format!("{BLOBS} commit {}: {e}", hex(id))))?;
        if parent != [0; 20] {
            let prior = general::indexed_record(
                self.pager,
                generations,
                &["GENID", "KIND"],
                &parent,
                SERVICE_LIMIT as u64,
            )?
            .ok_or_else(|| {
                corrupt(format!(
                    "{GENERATIONS}: missing row for PARENTID {}",
                    hex(&parent)
                ))
            })?;
            if parent == root || oid(&prior, "GENID")? != parent {
                return Err(corrupt("invalid generation PARENTID"));
            }
        }
        let body = self.body(name, &root, "tree")?;
        let entries = tree(&body)?;
        let applied = match kind {
            1 if name == "main:head" => false,
            3 => true,
            _ => return Err(corrupt("invalid generation KIND")),
        };
        for (&entry, &(directory, _)) in &entries {
            let known = match entry {
                b"config" => true,
                b"dbnames" | b"dbschema" | b"secondary-info" => applied,
                _ => false,
            };
            if !directory || !known {
                return Err(corrupt("unexpected generation tree entry or KIND"));
            }
        }
        if applied && !entries.contains_key(b"dbnames".as_slice()) {
            return Err(corrupt("incomplete applied generation or incorrect KIND"));
        }
        // Empty databases either omit dbschema or have a dangling link.
        // Database-only trees do not supply configuration rows.
        entry(&entries, "config", true)
    }
}

fn validate_commit(bytes: &[u8], root: &Oid, parent: &Oid, kind: usize) -> Result<()> {
    let text = std::str::from_utf8(bytes).map_err(|_| corrupt("invalid UTF-8 commit"))?;
    let mut lines = text.split('\n').peekable();
    if lines
        .next()
        .and_then(|s| s.strip_prefix("tree "))
        .is_none_or(|s| s != hex(root))
    {
        return Err(corrupt("commit tree differs from GENID"));
    }
    if *parent == [0; 20] && lines.peek().is_some_and(|s| s.starts_with("parent ")) {
        return Err(corrupt("unverified commit parent with zero PARENTID"));
    }
    if *parent != [0; 20] || kind == 1 {
        let link = lines
            .next()
            .and_then(|s| s.strip_prefix("parent "))
            .filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(|| corrupt("invalid commit parent"))?;
        // Applied commits can refer to intermediate trees without a generation.
        if kind == 1 && (*parent == [0; 20] || link != hex(parent)) {
            return Err(corrupt("prepared commit differs from PARENTID"));
        }
    }
    for field in ["author  <> ", "committer  <> "] {
        let stamp = lines.next().and_then(|s| s.strip_prefix(field));
        let Some((seconds, offset)) = stamp.and_then(|s| s.split_once(' ')) else {
            return Err(corrupt("missing commit timestamp"));
        };
        if seconds.parse::<u64>().is_err()
            || offset.len() != 5
            || !offset.starts_with(['+', '-'])
            || !offset.bytes().skip(1).all(|b| b.is_ascii_digit())
        {
            return Err(corrupt("invalid commit timestamp"));
        }
    }
    if !lines.eq(["encoding utf-8", "", ""]) {
        return Err(corrupt("unknown commit trailer"));
    }
    Ok(())
}

fn entry(entries: &Tree<'_>, name: &str, directory: bool) -> Result<Oid> {
    match entries.get(name.as_bytes()) {
        Some(&(mode, id)) if mode == directory => Ok(id),
        _ => Err(corrupt(format!("missing or invalid {name}"))),
    }
}

fn zone_head(heads: &BTreeMap<String, Oid>, generation: &Oid) -> Result<Oid> {
    if heads.len() == 4
        && let Some(&id) = heads.get("zone:head:1")
        && heads.get(&format!("zone:tag:{}", hex(generation))) == Some(&id)
    {
        return Ok(id);
    }
    Err(corrupt("inconsistent extension zone references"))
}

// A first structural extension adds a KIND 5 snapshot bound to the applied
// GENID. Its empty schema is distinct from the live SchemaStorage 1.
fn verify_zone(
    pager: &mut Pager<'_>,
    tables: &BTreeMap<String, Table>,
    heads: &BTreeMap<String, Oid>,
    db: &Oid,
) -> Result<()> {
    let generations = &tables[GENERATIONS];
    let published = oid(&by_oid(pager, generations, db)?, "GENID")?;
    let zone = zone_head(heads, &published)?;
    let row = by_oid(pager, generations, &zone)?;
    let root = oid(&row, "GENID")?;
    let parent = oid(&row, "PARENTID")?;
    let kind = number(&row, "KIND")?;
    if kind != 5 || parent != [0; 20] {
        return Err(corrupt("unsupported extension zone generation"));
    }
    let blobs = &tables[BLOBS];
    let commit = super::object(pager, blobs, &zone, "commit")?;
    validate_commit(&commit, &root, &parent, kind)?;
    let bytes = super::object(pager, blobs, &root, "tree")?;
    let directories = tree(&bytes)?;
    let metadata = format!("\u{feff}{{1,\"{}\",\r\n{{0}}\r\n}}", hex(&published));
    if directories.len() != 3 {
        return Err(corrupt("unexpected extension zone tree"));
    }
    for (dir, file, expected) in [
        ("dbnames", "DBNames", "\u{feff}{0,\r\n{0}\r\n}"),
        ("dbschema", "data", "\u{feff}{0,\r\n{0},0}"),
        ("metadata", "data", metadata.as_str()),
    ] {
        let id = entry(&directories, dir, true)?;
        let bytes = super::object(pager, blobs, &id, "tree")?;
        let files = tree(&bytes)?;
        let blob = entry(&files, file, false)?;
        if files.len() != 1 || super::object(pager, blobs, &blob, "blob")? != expected.as_bytes() {
            return Err(corrupt("unsupported extension zone contents"));
        }
    }
    Ok(())
}

fn refs(pager: &mut Pager<'_>, tables: &BTreeMap<String, Table>, zone: bool) -> Result<(Oid, Oid)> {
    let table = &tables[REFS];
    let mut heads = BTreeMap::new();
    for row in general::read(pager, table)? {
        let fields: Fields<'_> = table
            .fields
            .iter()
            .map(|f| f.name.as_str())
            .zip(row)
            .collect();
        let Some(Cell::String(name)) = fields.get("REF") else {
            return Err(corrupt("invalid generation REF"));
        };
        let name = name.to_ascii_lowercase();
        if (!zone && !matches!(name.as_str(), "main:head" | "db:head"))
            || heads.len() >= 4
            || heads.insert(name, oid(&fields, "OID")?).is_some()
        {
            return Err(corrupt("unknown or duplicate generation REF"));
        }
    }
    let get = |name: &str| {
        heads
            .get(name)
            .copied()
            .ok_or_else(|| corrupt(format!("{REFS}: missing {name}")))
    };
    let main = get("main:head")?;
    let db = get("db:head")?;
    if zone {
        verify_zone(pager, tables, &heads, &db)?;
    }
    Ok((main, db))
}

fn read(
    pager: &mut Pager<'_>,
    tables: &BTreeMap<String, Table>,
    head: ConfigHead,
    payload: Payload<'_>,
) -> Result<ObjectConfiguration> {
    let blocks = &tables[BLOCKS];
    if let Some(row) = general::indexed_number(pager, blocks, &["OID"], &[])? {
        return Err(corrupt(format!(
            "{BLOCKS} row {row}: unsupported block storage"
        )));
    }
    general::count_checked(pager, blocks, |row| {
        Err(corrupt(format!(
            "{BLOCKS} row {row}: unindexed live record"
        )))
    })?;
    let zone = matches!(payload, Payload::ZoneDescriptors(_));
    let (main, db) = refs(pager, tables, zone)?;
    let blobs = &tables[BLOBS];
    let records;
    let images = if payload == Payload::Pending {
        None
    } else {
        records = Object::open(pager, blobs.records_page)?.read_all(pager)?;
        Some(Images::open(pager, blobs, &records, "OID", "DATA")?)
    };
    let mut store = Store {
        images,
        tables,
        pager,
        verified_files: BTreeSet::new(),
    };
    let mut resolve = |name, id: &Oid| {
        store
            .config_id(&tables[GENERATIONS], name, id)
            .map_err(|e| corrupt(format!("{name}: {e}")))
    };
    let (main, db) = if main == db {
        // db:head requires KIND 3, which is also valid for main:head.
        let id = resolve("db:head", &db)?;
        (id, id)
    } else {
        (resolve("main:head", &main)?, resolve("db:head", &db)?)
    };
    let (selected, other) = match head {
        ConfigHead::Main => (main, db),
        ConfigHead::Database => (db, main),
    };
    // Check both live configurations. Only one supplies rows. Shared file
    // blobs need no second decompression on this locked descriptor.
    let mut config = store.configuration(selected, main != db, selected == db, payload)?;
    if selected != other && payload != Payload::Pending {
        let peer = store.configuration(other, true, other == db, Payload::Inventory)?;
        if payload == Payload::All {
            config.database_empty = match head {
                ConfigHead::Main => peer.names.is_empty(),
                ConfigHead::Database => config.names.is_empty(),
            };
        }
    } else if payload == Payload::All {
        config.database_empty = config.names.is_empty();
    }
    Ok(config)
}

impl Store<'_, '_, '_> {
    fn configuration(
        &mut self,
        id: Oid,
        pending: bool,
        database: bool,
        payload: Payload<'_>,
    ) -> Result<ObjectConfiguration> {
        let body = self.body("config", &id, "tree")?;
        let entries = tree(&body)?;
        for (&name, &(directory, _)) in &entries {
            match (name, directory) {
                (b"info" | b"version", false) | (b"objects" | b"externals" | b"versions", true) => {
                }
                _ => return Err(corrupt("unrecognized config tree entry or mode")),
            }
        }
        let mut config = ObjectConfiguration {
            generation: hex(&id),
            pending,
            classic_staged_rows: 0,
            database_empty: false,
            blob_versions: None,
            rows: BTreeMap::new(),
            names: BTreeSet::new(),
        };
        if payload == Payload::Pending && !pending && entries.contains_key(b"objects".as_slice()) {
            entry(&entries, "info", false)?;
            entry(&entries, "version", false)?;
            return Ok(config);
        }
        let info = self.body("config/info", &entry(&entries, "info", false)?, "blob")?;
        let version = self.body(
            "config/version",
            &entry(&entries, "version", false)?,
            "blob",
        )?;
        let root = parse_root_plain(&info).map_err(|e| corrupt(format!("config/info: {e:#}")))?;
        let service =
            parse_version_plain(&version).map_err(|e| corrupt(format!("config/version: {e:#}")))?;
        let mode = service
            .file_mode(false)
            .map_err(|e| corrupt(format!("config/version: {e}")))?;
        // A newer mode can be prepared for a later platform, never applied
        // here. CONFIG.version can still carry the earlier object mode.
        if database && (!mode.uses_objects() || mode.is_future()) {
            return Err(corrupt(format!(
                "db:head/config/version: unsupported applied mode {}",
                mode.packed()
            )));
        }

        if root.configuration_uuid == NIL_UUID {
            if entries.len() != 2 || !root.is_unsigned() {
                return Err(corrupt("config/info: invalid empty configuration"));
            }
            if !pending {
                let headers = crate::read_rows(self.pager, self.tables, "CONFIGSAVE", false)?;
                if headers
                    .iter()
                    .any(|row| row.part_no == 0 && row.file_name.eq_ignore_ascii_case("versions"))
                {
                    config.pending = true;
                    config.classic_staged_rows = headers.len();
                }
            }
            return Ok(config);
        }

        if payload == Payload::All && !entries.contains_key(b"versions".as_slice()) {
            config.blob_versions = Some(BTreeMap::new());
        }
        let mut versions = BTreeMap::new();
        for directory in ["objects", "externals"] {
            if directory == "externals" && !entries.contains_key(directory.as_bytes()) {
                continue;
            }
            let path = format!("config/{directory}");
            let files = self.body(&path, &entry(&entries, directory, true)?, "tree")?;
            for (name, (subdir, blob)) in tree(&files)? {
                let name =
                    std::str::from_utf8(name).map_err(|_| corrupt("non-UTF-8 config name"))?;
                let external = name.contains('.');
                if subdir
                    || !valid_file_name(name)
                    || external != (directory == "externals")
                    || !config.names.insert(name.to_ascii_lowercase())
                {
                    return Err(corrupt(format!("{path}/{name}: invalid or aliased file")));
                }
                if payload == Payload::Pending {
                    continue;
                }
                if let Some(ids) = &mut config.blob_versions {
                    ids.insert(name.to_owned(), hex(&blob));
                }
                versions.insert(name.to_owned(), version_uuid(&blob));
                let discard = match payload {
                    Payload::Inventory => true,
                    Payload::Descriptors => external,
                    Payload::ZoneDescriptors(keep) => external && keep != Some(name),
                    Payload::All | Payload::Pending => false,
                };
                if discard {
                    if self.verified_files.insert(blob) {
                        self.unpack(
                            &format!("{path}/{name}"),
                            &blob,
                            "blob",
                            &mut std::io::sink(),
                        )?;
                    }
                    continue;
                }
                let mut packed = DeflateEncoder::new(Vec::new(), Compression::fast());
                self.unpack(&format!("{path}/{name}"), &blob, "blob", &mut packed)?;
                self.verified_files.insert(blob);
                let mut row = packed.finish()?;
                row.shrink_to_fit();
                config.rows.insert(name.to_owned(), row);
            }
        }
        if payload == Payload::Pending {
            if !config
                .names
                .contains(&root.configuration_uuid.to_ascii_lowercase())
            {
                return Err(corrupt("config/objects: missing root descriptor"));
            }
            config
                .names
                .extend(["root", "version", "versions"].map(str::to_owned));
            return Ok(config);
        }
        if !versions.contains_key(&root.configuration_uuid) {
            return Err(corrupt(format!(
                "config/objects: missing root descriptor {}",
                root.configuration_uuid
            )));
        }
        if let Some(&(_, version_tree)) = entries.get(b"versions".as_slice()) {
            let files = self.body("config/versions", &version_tree, "tree")?;
            // Retired leaves remain in storage, outside the live inventory.
            let ids = version_leaves(&files)?;
            for (name, version) in &mut versions {
                *version = *ids
                    .get(name.as_str())
                    .ok_or_else(|| corrupt(format!("config/versions/{name}: missing version")))?;
            }
        }
        // Preserve the authoritative spelling in the returned inventory.
        config.names = versions.keys().cloned().collect();
        config
            .names
            .extend(["root", "version", "versions"].map(str::to_owned));
        if payload == Payload::Inventory {
            return Ok(config);
        }
        let inventory = versions_row(&id, versions);
        for (name, data) in [
            ("root", info),
            ("version", version),
            ("versions", inventory),
        ] {
            let packed = ibcmd_restructure::names::deflate(&data)
                .map_err(|e| corrupt(format!("{name}: {e:#}")))?;
            config.rows.insert(name.to_owned(), packed);
        }
        Ok(config)
    }
}

pub(crate) fn version_leaves(files: &[u8]) -> Result<BTreeMap<&str, Uuid>> {
    let mut ids = BTreeMap::new();
    let mut names = BTreeSet::new();
    for (name, (directory, value)) in tree(files)? {
        let name = std::str::from_utf8(name).map_err(|_| corrupt("invalid version name"))?;
        let (uuid, padding) = value.split_first_chunk::<16>().expect("20 byte OID");
        if directory
            || padding != [0; 4]
            || !valid_file_name(name)
            || !names.insert(name.to_ascii_lowercase())
        {
            return Err(corrupt(format!("config/versions/{name}: invalid version")));
        }
        ids.insert(name, Uuid::from_bytes_le(*uuid));
    }
    Ok(ids)
}

fn valid_file_name(name: &str) -> bool {
    let (base, suffix) = name
        .split_once('.')
        .map_or((name, None), |(base, suffix)| (base, Some(suffix)));
    ibcmd_1c_text::is_uuid_like_ascii(base.as_bytes())
        && suffix.is_none_or(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric()))
}

// Native conversion to CONFIG in both 80327 and 80501 uses the first
// 16 bytes of each blob OID in bytes_le order when config/versions is absent.
fn version_uuid(id: &Oid) -> Uuid {
    Uuid::from_bytes_le(*id.first_chunk::<16>().expect("20 byte OID"))
}

fn versions_row(config: &Oid, versions: BTreeMap<String, Uuid>) -> Vec<u8> {
    // The classic row protocol needs a UUID for its unnamed inventory entry.
    // Use a stable local handle here. generation-id always uses all 20 bytes.
    let mut fields = vec![
        Brace::num(1),
        Brace::atom(versions.len() + 1),
        Brace::str(""),
        Brace::atom(version_uuid(config)),
    ];
    for (name, id) in versions {
        fields.extend([Brace::str(name), Brace::atom(id)]);
    }
    serialize_row(&Brace::list(fields))
}

#[test]
fn extension_zone_requires_one_matching_pair_for_the_published_generation() {
    let generation = [0x19; 20];
    let zone = [0x24; 20];
    let tag = format!("zone:tag:{}", hex(&generation));
    let mut heads = BTreeMap::from([
        ("main:head".to_owned(), [1; 20]),
        ("db:head".to_owned(), [2; 20]),
        ("zone:head:1".to_owned(), zone),
        (tag.clone(), zone),
    ]);
    assert_eq!(zone_head(&heads, &generation).unwrap(), zone);
    assert!(zone_head(&heads, &[0x20; 20]).is_err());
    heads.insert("zone:head:2".into(), zone);
    assert!(zone_head(&heads, &generation).is_err());
    heads.remove("zone:head:2");
    heads.insert(tag.clone(), [3; 20]);
    assert!(zone_head(&heads, &generation).is_err());
    heads.remove(&tag);
    assert!(zone_head(&heads, &generation).is_err());
}
