//! Generation trees use Git byte order. Keeping the trailing slash in the
//! sort key also orders a directory correctly against a file with its prefix.

use std::collections::{BTreeMap, BTreeSet};

use ibcmd_restructure::configuration_service::{
    inflate_complete_row_bounded, parse_native_database_versions_plain, parse_root_plain,
    parse_version_plain,
};
use uuid::Uuid;

use super::objects::{Kind, Store};
use super::{MAX_VALUE, OBJECT_FEATURE, ObjectConfigRow, ObjectConfigSource, Oid, limit, refused};
use crate::{ConfigRow, Result, Timestamp};

type Tree = BTreeMap<String, Oid>;

fn tree(store: &mut Store<'_, '_>, entries: Tree) -> Result<Oid> {
    let mut body = Vec::new();
    for (key, id) in entries {
        let (mode, name) = match key.strip_suffix('/') {
            Some(name) => (b"40000 ".as_slice(), name),
            None => (b"100600 ".as_slice(), key.as_str()),
        };
        limit(body.len() + mode.len() + name.len() + 1 + id.len())?;
        body.extend_from_slice(mode);
        body.extend_from_slice(name.as_bytes());
        body.push(0);
        body.extend_from_slice(&id);
    }
    store.put(Kind::Tree, &body)
}

pub(super) fn compatibility(body: &[u8]) -> Result<u32> {
    let version = parse_version_plain(body).map_err(|e| refused(format!("version: {e:#}")))?;
    if version.features.iter().any(|id| id == OBJECT_FEATURE)
        || !matches!(version.compatibility, 80327 | 80501)
    {
        return Err(refused(format!(
            "unsupported storage feature or compatibility {}",
            version.compatibility
        )));
    }
    Ok(version.compatibility)
}

fn version_marker(mode: u32) -> Result<ConfigRow> {
    let plain =
        format!("\u{feff}{{\r\n{{217,0,\r\n{{{mode},1,\r\n{{{OBJECT_FEATURE}}}\r\n}}\r\n}}\r\n}}");
    let binary = ibcmd_restructure::names::deflate(plain.as_bytes())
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
    pub(super) marker: ConfigRow,
}

pub(super) fn build(
    store: &mut Store<'_, '_>,
    source: ObjectConfigSource,
    rows: impl IntoIterator<Item = Result<ObjectConfigRow>>,
) -> Result<Configuration> {
    let mut names = BTreeSet::new();
    let mut config = Tree::new();
    let mut objects = Tree::new();
    let mut externals = Tree::new();
    let mut versions = BTreeMap::new();
    let mut inventory = None;
    let mut root = None;
    let mut mode = None;
    for row in rows {
        let ObjectConfigRow {
            name,
            binary,
            version,
        } = row?;
        if !names.insert(name.to_ascii_lowercase()) {
            return Err(refused("duplicate configuration row"));
        }
        limit(binary.len())?;
        let body = inflate_complete_row_bounded(&binary, MAX_VALUE)
            .map_err(|e| refused(format!("invalid configuration row: {e:#}")))?;
        drop(binary);
        match name.as_str() {
            "root" => {
                let info = parse_root_plain(&body).map_err(|e| refused(format!("root: {e:#}")))?;
                root = Some(info.configuration_uuid);
                config.insert("info".into(), store.put(Kind::Blob, &body)?);
            }
            "version" => {
                mode = Some(compatibility(&body)?);
                config.insert(name, store.put(Kind::Blob, &body)?);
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
    let mode = mode.ok_or_else(|| refused("missing version"))?;
    let root = root.ok_or_else(|| refused("missing root"))?;
    if root == ibcmd_restructure::brace::NIL_UUID || !objects.contains_key(&root) {
        return Err(refused("missing root descriptor"));
    }
    names.remove("deleted");
    if let Some(map) = &inventory {
        map.validate_initial_inventory(&names)
            .map_err(|e| refused(format!("versions: {e:#}")))?;
    }
    config.insert("objects/".into(), tree(store, objects)?);
    if !externals.is_empty() {
        config.insert("externals/".into(), tree(store, externals)?);
    }
    if !versions.is_empty() {
        let mut leaves = Tree::new();
        for (name, supplied) in versions {
            let listed = inventory
                .as_ref()
                .and_then(|map| map.entries.get(&name.to_ascii_lowercase()))
                .map(|value| Uuid::parse_str(value))
                .transpose()
                .map_err(|_| refused("invalid CF version"))?;
            if supplied.is_some() && listed.is_some() && supplied != listed {
                return Err(refused("conflicting CF versions"));
            }
            let version = supplied
                .or(listed)
                .ok_or_else(|| refused("missing CF version"))?;
            let mut id = [0; 20];
            id[..16].copy_from_slice(&version.to_bytes_le());
            leaves.insert(name, id);
        }
        config.insert("versions/".into(), tree(store, leaves)?);
    }
    let config = tree(store, config)?;
    let root = tree(store, Tree::from([("config/".into(), config)]))?;
    Ok(Configuration {
        config,
        root,
        marker: version_marker(mode)?,
    })
}
