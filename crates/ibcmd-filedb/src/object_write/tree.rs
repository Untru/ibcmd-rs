//! Generation trees use Git byte order. Keeping the trailing slash in the
//! sort key also orders a directory correctly against a file with its prefix.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek, Write};

use ibcmd_restructure::configuration_service::{
    CompatibilityMode, inflate_complete_row_bounded, parse_native_database_versions_plain,
    parse_root_plain, parse_version_plain,
};
use uuid::Uuid;

use super::objects::{BATCH_BYTES, Kind, Store};
use super::{
    MAX_STORAGE_PAYLOAD_BYTES, ObjectConfigRow, ObjectConfigSource, Oid, refused, unpacked_limit,
};
use crate::config_storage;
use crate::pager::Pager;
use crate::{ConfigRow, ConfigStorage, Result, Timestamp};

type Tree = BTreeMap<String, Oid>;

fn tree(store: &mut Store<'_, '_>, entries: Tree) -> Result<Oid> {
    let mut body = Vec::new();
    for (key, id) in entries {
        let (mode, name) = match key.strip_suffix('/') {
            Some(name) => (b"40000 ".as_slice(), name),
            None => (b"100600 ".as_slice(), key.as_str()),
        };
        let added = mode.len() + name.len() + 1 + id.len();
        unpacked_limit(body.len() + added)?;
        store.pager.materialize_object(added as u64)?;
        body.extend_from_slice(mode);
        body.extend_from_slice(name.as_bytes());
        body.push(0);
        body.extend_from_slice(&id);
    }
    store.put(Kind::Tree, &body)
}

fn inflate(pager: &mut Pager<'_>, bytes: &[u8], maximum: usize) -> Result<Vec<u8>> {
    let limit = pager.object_limit(maximum)?;
    let body = inflate_complete_row_bounded(bytes, limit).map_err(|e| {
        refused(format!(
            "invalid configuration row (limit {limit} bytes): {e:#}"
        ))
    })?;
    pager.materialize_object(body.len() as u64)?;
    Ok(body)
}

pub(super) struct Input<I> {
    pub(super) incoming: CompatibilityMode,
    version: Vec<u8>,
    pub(super) rows: I,
}

// The producer is single-pass and version may be last. Keep only the
// compressed prefix in the spool. Never open a database copy to find it.
pub(super) fn preflight<I>(
    pager: &mut Pager<'_>,
    mut rows: I,
) -> Result<Input<impl Iterator<Item = Result<ObjectConfigRow>> + use<I>>>
where
    I: Iterator<Item = Result<ObjectConfigRow>>,
{
    let mut spool = tempfile::spooled_tempfile(BATCH_BYTES);
    let mut prefix = Vec::new();
    let version = loop {
        let row = rows.next().ok_or_else(|| refused("missing version"))??;
        if row.name == "version" {
            break inflate(
                pager,
                &row.binary,
                ConfigStorage::MAX_VERSION_BYTES as usize,
            )?;
        }
        if row.name.len() > crate::config::FILE_NAME_UNITS {
            return Err(refused("invalid configuration file name"));
        }
        spool.write_all(&row.binary)?;
        prefix.push((row.name, row.version, row.binary.len()));
    };
    let service = parse_version_plain(&version).map_err(|e| refused(format!("version: {e:#}")))?;
    let incoming = service
        .file_mode(false)
        .map_err(|e| refused(format!("config/version: {e}. Use native ibcmd 8.5.4.")))?;
    spool.rewind()?;
    let replay = prefix.into_iter().map(move |(name, version, len)| {
        let mut binary = Vec::new();
        binary
            .try_reserve_exact(len)
            .map_err(|_| refused("cannot allocate compressed configuration row"))?;
        binary.resize(len, 0);
        spool.read_exact(&mut binary)?;
        Ok(ObjectConfigRow {
            name,
            version,
            binary,
        })
    });
    Ok(Input {
        incoming,
        version,
        rows: replay.chain(rows),
    })
}

pub(super) fn version_marker(mode: CompatibilityMode) -> Result<ConfigRow> {
    let binary = ibcmd_restructure::names::deflate(&mode.file_version(true))
        .map_err(|e| refused(format!("CONFIGSAVE.version: {e:#}")))?;
    let now = Timestamp::now_local()?;
    Ok(ConfigRow {
        file_name: "version".into(),
        part_no: 0,
        creation: now,
        modified: now,
        attributes: 0,
        data_size: binary.len() as u64,
        binary,
    })
}

fn external(name: &str) -> Result<bool> {
    let (base, suffix) = match name.split_once('.') {
        Some((base, suffix)) => (base, Some(suffix)),
        None => (name, None),
    };
    if name.len() > crate::config::FILE_NAME_UNITS
        || !ibcmd_1c_text::is_uuid_like_ascii(base.as_bytes())
        || suffix.is_some_and(|s| s.is_empty() || !s.bytes().all(|b| b.is_ascii_alphanumeric()))
    {
        return Err(refused("invalid configuration file name"));
    }
    Ok(suffix.is_some())
}

pub(super) struct Configuration {
    pub(super) config: Oid,
    pub(super) root: Oid,
}

pub(super) fn build(
    store: &mut Store<'_, '_>,
    previous: Oid,
    source: ObjectConfigSource,
    input: Input<impl Iterator<Item = Result<ObjectConfigRow>>>,
) -> Result<Configuration> {
    let mut names = BTreeSet::from(["version".to_owned()]);
    let mut config = Tree::from([("version".into(), store.put(Kind::Blob, &input.version)?)]);
    let mut objects = Tree::new();
    let mut externals = Tree::new();
    let mut versions = BTreeMap::new();
    let mut inventory = None;
    let mut root = None;
    for row in input.rows {
        store.pager.check_read()?;
        let ObjectConfigRow {
            name,
            binary,
            version,
        } = row?;
        if !names.insert(name.to_ascii_lowercase()) {
            return Err(refused("duplicate configuration row"));
        }
        // Input rows are raw DEFLATE. PACKED measures the zlib object
        // after framing, so it only applies to the stored representation.
        let body = inflate(store.pager, &binary, MAX_STORAGE_PAYLOAD_BYTES)?;
        drop(binary);
        match name.as_str() {
            "root" => {
                let info = parse_root_plain(&body).map_err(|e| refused(format!("root: {e:#}")))?;
                root = Some(info.configuration_uuid);
                config.insert("info".into(), store.put(Kind::Blob, &body)?);
            }
            "versions" => {
                inventory = Some(
                    parse_native_database_versions_plain(&body)
                        .map_err(|e| refused(format!("versions: {e:#}")))?,
                );
            }
            "deleted" => {}
            _ => {
                let files = if external(&name)? {
                    &mut externals
                } else {
                    &mut objects
                };
                if source == ObjectConfigSource::CfLoad {
                    versions.insert(name.clone(), version);
                }
                files.insert(name, store.put(Kind::Blob, &body)?);
            }
        }
    }
    let root = root.ok_or_else(|| refused("missing root"))?;
    if root == ibcmd_restructure::brace::NIL_UUID || !objects.contains_key(&root) {
        return Err(refused("missing root descriptor"));
    }
    names.remove("deleted");
    let inventory = inventory.ok_or_else(|| refused("missing versions inventory"))?;
    inventory
        .validate_initial_inventory(&names)
        .map_err(|e| refused(format!("versions: {e:#}")))?;
    if source == ObjectConfigSource::Import {
        let body = store.body(&previous, Kind::Tree)?;
        if let Some(&(directory, id)) = config_storage::tree(&body)?.get(b"versions".as_slice()) {
            if !directory {
                return Err(refused("config/versions is not a tree"));
            }
            // Native XML import reuses the entire tree, including retired
            // names. No measured rule assigns UUIDs to additional files.
            let files = store.body(&id, Kind::Tree)?;
            let ids = config_storage::version_leaves(&files)?;
            if objects
                .keys()
                .chain(externals.keys())
                .any(|name| !ids.contains_key(name.as_str()))
            {
                return Err(refused(
                    "new file without a config/versions entry. Use native ibcmd 8.5.4.",
                ));
            }
            config.insert("versions/".into(), id);
        }
    }
    config.insert("objects/".into(), tree(store, objects)?);
    if !externals.is_empty() {
        config.insert("externals/".into(), tree(store, externals)?);
    }
    if !versions.is_empty() {
        let mut leaves = Tree::new();
        for (name, supplied) in versions {
            let value = inventory
                .entries
                .get(&name.to_ascii_lowercase())
                .ok_or_else(|| refused("missing CF version"))?;
            let version = Uuid::parse_str(value).map_err(|_| refused("invalid CF version"))?;
            if supplied.is_some_and(|id| id != version) {
                return Err(refused("conflicting CF versions"));
            }
            let mut id = [0; 20];
            id[..16].copy_from_slice(&version.to_bytes_le());
            leaves.insert(name, id);
        }
        config.insert("versions/".into(), tree(store, leaves)?);
    }
    let config = tree(store, config)?;
    let root = tree(store, Tree::from([("config/".into(), config)]))?;
    Ok(Configuration { config, root })
}
