//! Bind top-level descriptor path moves to the existing physical UUID.
//!
//! The original tree diff remains the public verification/index contract.
//! Only the compiler-facing paths and key map are reconciled here.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use anyhow::{Context, Result, ensure};
use uuid::Uuid;

use super::{TreeDiff, compiled::object_prefix, index, source_policy_check};

pub(super) struct IdentityMoves {
    pub diff: TreeDiff,
    pub keys: BTreeMap<String, String>,
}

fn top_level_descriptor(path: &str) -> Option<(&str, &str)> {
    let (family, file) = path.split_once('/')?;
    let name = file.strip_suffix(".xml")?;
    (!name.is_empty()
        && !name.contains('/')
        && ibcmd_metadata_model::metadata_model::index::ROOT_COLLECTIONS
            .iter()
            .any(|(folder, _)| *folder == family))
    .then_some((family, name))
}

/// A matching UUID alone is not a move between unrelated owners/families.
/// The old descriptor must have left the original tree, the new descriptor
/// must name the same family and its own path, and the relation is one-to-one.
/// Hash only moved files, not every removed asset of a genuine deletion.
pub(super) fn reconcile(
    edited: &Path,
    diff: &TreeDiff,
    keys: &BTreeMap<String, String>,
    mut base_digest: impl FnMut(&str) -> Result<String>,
) -> Result<Option<IdentityMoves>> {
    if !diff
        .added
        .iter()
        .any(|path| top_level_descriptor(path).is_some())
    {
        return Ok(None);
    }
    let mut base_descriptors = BTreeMap::new();
    for (path, key) in keys {
        if top_level_descriptor(path).is_some()
            && let Ok(uuid) = Uuid::parse_str(key)
        {
            ensure!(
                base_descriptors.insert(uuid, path.as_str()).is_none(),
                "base export has ambiguous descriptor UUID {uuid}"
            );
        }
    }
    let removed_paths = diff
        .removed
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    let mut moved = BTreeMap::new();
    let mut new_ids = BTreeSet::new();
    for path in &diff.added {
        let Some((family, name)) = top_level_descriptor(path) else {
            continue;
        };
        let bytes = ibcmd_xml::source_tree::read_regular_source_bytes_checked(
            &edited.join(path),
            &mut source_policy_check,
        )?;
        let properties = crate::module_blob::parse_simple_metadata_xml_properties(&bytes)
            .with_context(|| format!("read added descriptor {path}"))?;
        let uuid = Uuid::parse_str(&properties.uuid)?;
        ensure!(
            !uuid.is_nil() && new_ids.insert(uuid),
            "ambiguous added descriptor UUID {uuid}"
        );
        let Some(&old) = base_descriptors.get(&uuid) else {
            continue;
        };
        let (old_family, _) = top_level_descriptor(old).expect("indexed top-level descriptor");
        ensure!(
            removed_paths.contains(old),
            "added descriptor {path} duplicates the retained identity at {old}"
        );
        ensure!(
            old_family == family
                && crate::mssql_dump::root_family_folder(&properties.kind) == Some(family)
                && properties.name == name,
            "descriptor {path} cannot move identity {uuid} across its native family or name"
        );
        ensure!(
            moved.insert(old, path.as_str()).is_none(),
            "ambiguous descriptor move from {old}"
        );
    }
    if moved.is_empty() {
        return Ok(None);
    }

    let mut changed: BTreeSet<_> = diff.changed.iter().cloned().collect();
    let mut added: BTreeSet<_> = diff.added.iter().cloned().collect();
    let mut removed: BTreeSet<_> = diff.removed.iter().cloned().collect();
    let mut keys = keys.clone();
    for old_path in &diff.removed {
        source_policy_check()?;
        let Some(old_stem) = object_prefix(old_path) else {
            continue;
        };
        let old_descriptor = format!("{old_stem}.xml");
        let Some(new_descriptor) = moved.get(old_descriptor.as_str()) else {
            continue;
        };
        let tail = old_path
            .strip_prefix(&old_stem)
            .expect("owner is a prefix of its file");
        let new_stem = new_descriptor
            .strip_suffix(".xml")
            .expect("top-level descriptor");
        let new_path = format!("{new_stem}{tail}");
        ensure!(
            removed.remove(old_path),
            "duplicate moved source path {old_path}"
        );
        let old_key = keys.remove(old_path);
        let has_key = old_key.is_some();
        if let Some(key) = old_key {
            ensure!(
                keys.insert(new_path.clone(), key).is_none(),
                "moved source path collides at {new_path}"
            );
        }
        if added.remove(&new_path) {
            let old_hash = base_digest(old_path)?;
            let new_hash = index::file_sha256(&edited.join(&new_path))?;
            source_policy_check()?;
            if old_hash != new_hash {
                if has_key {
                    changed.insert(new_path);
                } else {
                    added.insert(new_path);
                }
            }
        } else {
            // A body or child genuinely removed during an owner rename is
            // still removed, under the new prefix for the compiler's owner.
            ensure!(
                !edited.join(&new_path).try_exists()?,
                "moved source path is not an added file: {new_path}"
            );
            removed.insert(new_path);
        }
    }
    Ok(Some(IdentityMoves {
        diff: TreeDiff {
            changed: changed.into_iter().collect(),
            added: added.into_iter().collect(),
            removed: removed.into_iter().collect(),
        },
        keys,
    }))
}
