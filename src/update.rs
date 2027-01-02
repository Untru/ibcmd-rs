//! Incremental export (`cf export <file> <tree> --update`): a tree exported
//! with `--index` from an earlier version of a configuration or extension is
//! brought up to the new file. For a complete extension export every
//! staged file is compared, including dependents whose own versions did not move.
//!
//! Only changes to module, form, template and other body entries (`<uuid>.<n>`)
//! qualify for this path. A changed metadata row (`<uuid>`) may rename what other
//! objects' XML names, an added or removed entry changes the configuration's
//! child lists, and an external object keeps no versions at all: each of
//! those takes a full export. The rewritten entries come out of an export of
//! the new file's metadata rows and changed bodies. Retained predefined
//! lists supply names to the converters. A changed list or a descriptor
//! reference the subset cannot resolve requires the full archive.
//!
//! The tree is someone's working copy, so an update changes it only when
//! nothing can be lost: it needs the tree's index (without one the tree's
//! own edits cannot be told from the export), it refuses a tree with edits
//! not loaded yet, and it writes nothing until every file it will write is
//! exported. A full update exports aside and then replaces only the files
//! the index names, so a `.git` or anything else in a dot directory stays.
//! While files change the tree carries a mark (`index::begin_update`); a
//! tree still marked is refused by the next update and load.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

use anyhow::{Context, Result};
use ibcmd_xml::config_dump_info::FILE_NAME as CONFIG_DUMP_INFO;
use serde::Serialize;

use crate::{
    legacy_version::InfobaseConfigSourceVersion,
    load::{self, index},
    mssql_dump::{StorageImageSourceExportReport, stored_config_versions},
};

pub(crate) const KEPT_EXPORT: &str = "The previous export was kept. To inspect any partial result, \
    run cf export into a separate empty directory without --update, --overwrite or --fail-on-opaque";

/// How the tree was brought up to the new file.
#[derive(Clone, Debug, Default, Serialize)]
pub struct UpdateSummary {
    /// `incremental`, `unchanged` or `full`.
    pub mode: &'static str,
    /// Why a full export was needed, when it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Entries whose `configVersion` moved.
    pub changed_entries: Vec<String>,
    /// Files written again.
    pub rewritten: Vec<String>,
    /// Indexed files the new export no longer produces.
    pub removed: Vec<String>,
}

/// Whether `tree` may be updated: `Ok(true)` when it holds nothing yet (a
/// plain export into it), `Ok(false)` for an indexed tree without edits;
/// `Err` says why not. A missing derived inventory permits a full refresh.
pub fn preflight(tree: &Path) -> std::result::Result<bool, String> {
    if index::update_interrupted(tree) {
        return Err(interrupted(tree));
    }
    if !tree.exists() {
        return Ok(true);
    }
    let mut entries = fs::read_dir(tree)
        .map_err(|source| format!("failed to read {}: {source}", tree.display()))?;
    if entries.all(|entry| {
        entry.is_ok_and(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(ibcmd_xml::source_tree::is_export_scratch)
        })
    }) {
        return Ok(true);
    }
    let index = index::read_tree_index(tree).ok_or(
        "the tree has no index this version reads. Export with --index into a separate empty directory",
    )?;
    let diff = index::diff_against_index(tree, &index).map_err(|source| format!("{source:#}"))?;
    let mut edits = diff
        .changed
        .iter()
        .chain(&diff.added)
        .chain(&diff.removed)
        .filter(|path| path.as_str() != CONFIG_DUMP_INFO)
        .cloned()
        .collect::<Vec<_>>();
    if edits.is_empty() {
        return Ok(false);
    }
    edits.sort();
    let shown = edits
        .iter()
        .take(10)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    let more = if edits.len() > 10 {
        format!(" and {} more", edits.len() - 10)
    } else {
        String::new()
    };
    Err(format!(
        "the tree has edits not loaded yet ({shown}{more}). Load them with `cf load`, or export \
         into a separate empty directory"
    ))
}

pub fn interrupted(tree: &Path) -> String {
    if let Err(error) = ibcmd_xml::source_tree::check_overwrite(tree) {
        return error.to_string();
    }
    format!(
        "an earlier update of {} was interrupted. Preserve the tree and export again with \
         --index into a separate empty directory",
        tree.display()
    )
}

/// Replaces the files of `tree` that `index` names by the export in
/// `scratch`; nothing else in the tree is touched. The tree is marked until
/// the caller writes the new index and calls `index::finish_update`.
pub fn replace_tree(tree: &Path, scratch: &Path, index: &index::TreeIndex) -> Result<()> {
    index::begin_update(tree)?;
    for path in index.paths() {
        remove_if_present(&tree.join(path))?;
    }
    for path in load::relative_files(scratch)? {
        let target = tree.join(&path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
        fs::copy(scratch.join(&path), &target)
            .with_context(|| format!("failed to write {}", target.display()))?;
    }
    prune_empty_dirs(tree);
    Ok(())
}

fn remove_if_present(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(source) if source.kind() != std::io::ErrorKind::NotFound => {
            Err(source).with_context(|| format!("failed to remove {}", path.display()))
        }
        _ => Ok(()),
    }
}

/// Removes the directories the old export left empty (never a dot directory).
fn prune_empty_dirs(tree: &Path) {
    // Filter before descent so even empty directories inside skipped scratch
    // stay intact. Reverse the walk afterwards to remove children first.
    let dirs = walkdir::WalkDir::new(tree)
        .min_depth(1)
        .into_iter()
        .filter_entry(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .filter_map(std::result::Result::ok)
        .filter(|entry| entry.file_type().is_dir())
        .map(|entry| entry.into_path())
        .collect::<Vec<_>>();
    for dir in dirs.into_iter().rev() {
        // Fails on a directory that still has files: that one stays.
        let _ = fs::remove_dir(dir);
    }
}

// Old indexes recorded all raw stamps even when the XML omitted whole rows.
// An identical archive can reuse unstamped rows, but an incremental rewrite
// needs an actual configVersion attribute to replace.
fn inventory_covers_outputs(tree: &Path, index: &index::TreeIndex, identical: bool) -> bool {
    let path = tree.join(CONFIG_DUMP_INFO);
    if !path.is_file() {
        return false;
    }
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    let Ok(info) = ibcmd_xml::config_dump_info::ConfigDumpInfo::parse(&bytes) else {
        return false;
    };
    let mut listed = BTreeSet::new();
    for entry in info.entries {
        // A 2.22 blob stamp can differ from the raw indexed UUID. An
        // incremental rewrite needs the exact stamp it will replace.
        if entry.config_version.is_empty() && (!identical || index.dialect == "2.22") {
            return false;
        }
        if !identical
            && index
                .versions
                .get(&entry.id)
                .is_some_and(|stamp| stamp != &entry.config_version)
        {
            return false;
        }
        listed.insert(entry.id);
    }
    // Fileless parts such as emptied help have only a version record.
    // Only the inventory writer knows which rows it deliberately skipped.
    let keys = index.keys();
    keys.values().chain(index.versions.keys()).all(|id| {
        let owner = id.split_once('.').map_or(id.as_str(), |(owner, _)| owner);
        !ibcmd_1c_text::is_uuid_like_ascii(owner.as_bytes())
            || listed.contains(id)
            || index.inventory_omissions.contains(id)
    })
}

/// Even an unmarked tree may have lost files in an older overwrite. Check
/// their presence without rehashing the output or decoding the archive.
pub fn already_current(
    tree: &Path,
    input: &Path,
    source_version: InfobaseConfigSourceVersion,
) -> Option<UpdateSummary> {
    let index = index::read_tree_index(tree)?;
    if !index.accounted
        || index.dialect != source_version.as_str()
        || index::file_sha256(input).ok()? != index.base
    {
        return None;
    }
    let present = load::relative_files(tree).ok()?;
    if !index.paths().all(|path| present.contains(path))
        || (index.paths().any(|path| path == CONFIG_DUMP_INFO)
            && !inventory_covers_outputs(tree, &index, true))
        || index::update_interrupted(tree)
    {
        return None;
    }
    Some(UpdateSummary {
        mode: "unchanged",
        ..UpdateSummary::default()
    })
}

/// The update plan: `Ok(changed entries)` when an incremental export will do,
/// `Err(reason)` when only a full one will.
pub fn plan(
    tree: &Path,
    entries: &[(String, Vec<u8>)],
    source_version: InfobaseConfigSourceVersion,
) -> std::result::Result<BTreeSet<String>, String> {
    let index =
        index::read_tree_index(tree).ok_or("the tree has no index (export it with --index)")?;
    if !index.accounted {
        return Err("the index predates complete storage row accounting".to_owned());
    }
    if index.dialect != source_version.as_str() {
        return Err(format!("the tree is of dialect {}", index.dialect));
    }
    let old = indexed_versions(tree, &index);
    if old.is_empty() {
        return Err("the index records no versions".to_owned());
    }
    // An incremental export drops unchanged bodies and removes old files for
    // changed ones. Check the whole archive while all its rows are available.
    if let Some((_, blob)) = entries.iter().find(|(name, _)| name == "versions") {
        if !index.paths().any(|path| path == CONFIG_DUMP_INFO)
            || !inventory_covers_outputs(tree, &index, false)
        {
            return Err("the indexed tree lacks a fully stamped ConfigDumpInfo.xml".to_owned());
        }
        let names = entries.iter().map(|(name, _)| name.clone()).collect();
        if !crate::mssql_dump::validate_cf_inventory(blob, &names)
            .map_err(|error| format!("{error:#}"))?
        {
            return Err("the archive lists unstored nil-stamped objects".to_owned());
        }
    }
    let new = crate::mssql_dump::cf_update_versions(entries)
        .ok_or("the file lacks a complete set of version stamps")?;
    // Only stamped rows may rely on the previous render. In particular
    // dynamic update aliases are outside the live versions inventory.
    if entries.iter().any(|(name, _)| name == "versions")
        && entries.iter().any(|(name, payload)| {
            !new.contains_key(name)
                && !matches!(name.as_str(), "root" | "version" | "versions")
                && !(name == "deleted"
                    && ibcmd_restructure::configuration_service::inflate_complete_row(payload)
                        .and_then(|plain| ibcmd_module_blob::parse_deleted_plain(&plain))
                        .is_ok_and(|ids| ids.is_empty()))
        })
    {
        return Err("the archive has unversioned rows requiring a full export".to_owned());
    }
    let old_ids = old.keys().collect::<BTreeSet<_>>();
    let new_ids = new.keys().collect::<BTreeSet<_>>();
    if old_ids != new_ids {
        return Err("objects were added or removed".to_owned());
    }
    let changed = new
        .iter()
        .filter(|(id, version)| old.get(*id) != Some(version))
        .map(|(id, _)| id.clone())
        .collect::<BTreeSet<_>>();
    if let Some(metadata) = changed.iter().find(|id| !id.contains('.')) {
        return Err(format!("metadata row {metadata} changed"));
    }
    if !changed.is_disjoint(&index.inventory_omissions) {
        return Err("a row omitted from ConfigDumpInfo.xml changed".to_owned());
    }
    Ok(changed)
}

/// Export a CF subset or a complete CFE to `scratch` before updating `tree`.
pub fn update_incrementally(
    input: &Path,
    tree: &Path,
    profile: &str,
    entries: Vec<(String, Vec<u8>)>,
    changed: &BTreeSet<String>,
    source_version: InfobaseConfigSourceVersion,
    scratch: &Path,
) -> Result<(Option<StorageImageSourceExportReport>, UpdateSummary)> {
    let index = index::read_tree_index(tree).context("the tree index went away")?;
    let old_versions = indexed_versions(tree, &index);
    let new_versions = stored_config_versions(&entries).context("the file records no versions")?;
    let mut summary = UpdateSummary {
        mode: if changed.is_empty() {
            "unchanged"
        } else {
            "incremental"
        },
        changed_entries: changed.iter().cloned().collect(),
        ..UpdateSummary::default()
    };
    let is_extension = entries.iter().any(|(name, _)| name == "configinfo")
        && !entries.iter().any(|(name, _)| name == "root");
    if changed.is_empty() && !is_extension {
        // Another file with the same versions (resaved): only the index
        // moves on to it.
        index::update_tree_index(tree, input, &index, &new_versions, &[], &[])?;
        return Ok((None, summary));
    }
    // A CFE manifest binds every packed row. Retain the full extension while
    // decoding into scratch so its graph and digests can be validated; only
    // the changed outputs below are copied to the indexed source tree.
    let report = if is_extension {
        crate::extension::export_entries_to_source(profile, entries, scratch, false, source_version)
            .context(KEPT_EXPORT)?
    } else {
        crate::mssql_dump::export_cf_update_to_source(
            profile,
            entries,
            changed,
            scratch,
            source_version,
        )?
    };
    // Both subsets retain the root. A refused descriptor can be opaque,
    // so checking only failed rows would let the update advance its index.
    if let Some(reason) = report.missing_configuration_reason() {
        anyhow::bail!("Cannot update Configuration.xml: {reason}. {KEPT_EXPORT}");
    }
    let mut outputs = BTreeMap::new();
    let removed = if compare_complete_tree(&report.storage, changed, is_extension)? {
        // A predefined list can change a descriptor or form without moving
        // its version. Compare the complete image before marking the tree.
        let diff = load::diff_trees(tree, scratch)?;
        let mut keys = load::keys_by_output(&report);
        for path in diff.changed.into_iter().chain(diff.added) {
            // Companion files need a digest even without an individual key.
            let key = keys.remove(&path).unwrap_or_default();
            outputs.insert(path, key);
        }
        let indexed = index.paths().map(String::as_str).collect::<BTreeSet<_>>();
        diff.removed
            .into_iter()
            .filter(|path| indexed.contains(path.as_str()))
            .collect::<Vec<_>>()
    } else {
        let mut empty_help = BTreeSet::new();
        for entry in &report.storage.entries {
            if changed.contains(&entry.logical_key) {
                if entry.no_file_kind == Some("EmptyHelp") {
                    empty_help.insert(entry.logical_key.as_str());
                }
                for path in &entry.outputs {
                    outputs.insert(path.replace('\\', "/"), entry.logical_key.clone());
                }
            }
        }
        // Only Help.xml carries the row key. Its pages and attachments
        // have digests in the index but no keys of their own.
        let mut help_dirs = BTreeSet::new();
        let mut removed = Vec::new();
        for (path, key) in index.keys() {
            if changed.contains(&key) && !outputs.contains_key(&path) {
                if empty_help.contains(key.as_str()) && Path::new(&path).ends_with("Ext/Help.xml") {
                    help_dirs.insert(Path::new(&path).with_extension(""));
                }
                removed.push(path);
            }
        }
        if !help_dirs.is_empty() {
            for path in index.paths() {
                let file = Path::new(path);
                let Some(dir) = file.parent() else {
                    continue;
                };
                let page = file.extension().is_some_and(|ext| ext == "html");
                let attachment = dir.parent().filter(|_| dir.ends_with("_files"));
                if (page && help_dirs.contains(dir))
                    || attachment.is_some_and(|help| help_dirs.contains(help))
                {
                    removed.push(path.clone());
                }
            }
            removed.sort();
            removed.dedup();
        }
        removed
    };

    index::begin_update(tree)?;
    let mut rewritten = Vec::new();
    for (path, key) in outputs {
        let target = tree.join(&path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(scratch.join(&path), &target)
            .with_context(|| format!("failed to write {}", target.display()))?;
        rewritten.push((path, key));
    }
    for path in &removed {
        remove_if_present(&tree.join(path))?;
    }
    let dump_info = tree.join(CONFIG_DUMP_INFO);
    if !is_extension {
        rewrite_config_versions(&dump_info, changed, &old_versions, &new_versions)?;
        rewritten.push(("ConfigDumpInfo.xml".to_owned(), String::new()));
    }
    index::update_tree_index(tree, input, &index, &new_versions, &rewritten, &removed)?;
    index::finish_update(tree)?;
    summary.rewritten = rewritten.into_iter().map(|(path, _)| path).collect();
    summary.rewritten.sort();
    summary.rewritten.dedup();
    summary.removed = removed;
    if !summary.rewritten.is_empty() || !summary.removed.is_empty() {
        summary.mode = "incremental";
    }
    Ok((Some(report), summary))
}

/// A CF subset must account for every rendered row. If a retained
/// CFE entry failed, its absent files are not evidence of deletion. Apply
/// just the changed entries and their indexed removals as for a CF subset.
fn compare_complete_tree(
    storage: &ibcmd_cf::export::StorageExportReport,
    changed: &BTreeSet<String>,
    is_extension: bool,
) -> Result<bool> {
    let failed = storage
        .entries
        .iter()
        .filter(|entry| {
            entry.unaccounted()
                || ((!is_extension || changed.contains(&entry.logical_key))
                    && entry.disposition == ibcmd_cf::export::StorageExportDisposition::Failed)
        })
        .map(|entry| {
            format!(
                "{}{}",
                entry.logical_key,
                entry
                    .message
                    .as_deref()
                    .map(|message| format!(" ({message})"))
                    .unwrap_or_default()
            )
        })
        .collect::<Vec<_>>();
    if !failed.is_empty() {
        anyhow::bail!(
            "{} entries of the new file failed to export: {}. {KEPT_EXPORT}",
            failed.len(),
            failed.join("; ")
        );
    }
    Ok(is_extension && storage.failed == 0)
}

/// The versions the tree was exported at: the index's, or, for an index
/// written before it kept them, the tree's ConfigDumpInfo.xml.
fn indexed_versions(tree: &Path, index: &index::TreeIndex) -> BTreeMap<String, String> {
    if index.versions.is_empty() {
        load::config_versions(&tree.join("ConfigDumpInfo.xml"))
    } else {
        index.versions.clone()
    }
}

/// ConfigDumpInfo.xml with the changed entries' configVersion moved on; the
/// entries and names stay, as nothing was added, removed or renamed.
fn rewrite_config_versions(
    path: &Path,
    changed: &BTreeSet<String>,
    old: &BTreeMap<String, String>,
    new: &BTreeMap<String, String>,
) -> Result<()> {
    let text =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let id = line
            .find(" id=\"")
            .map(|at| &line[at + 5..])
            .and_then(|rest| rest.split('"').next());
        match id.filter(|id| changed.contains(*id)) {
            Some(id) => {
                let (Some(before), Some(after)) = (old.get(id), new.get(id)) else {
                    out.push_str(line);
                    continue;
                };
                out.push_str(&line.replace(
                    &format!("configVersion=\"{before}\""),
                    &format!("configVersion=\"{after}\""),
                ));
            }
            None => out.push_str(line),
        }
    }
    fs::write(path, out).with_context(|| format!("failed to write {}", path.display()))
}

#[test]
fn incremental_update_refuses_an_opaque_extension_root_before_marking_the_tree() -> Result<()> {
    use crate::metadata_model::brace::{Brace, parse_row, serialize_row};
    use crate::module_blob::{deflate_raw, encode_base64, inflate_raw};
    use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
    use ibcmd_format_schema::configuration as cfg;
    use sha1::{Digest, Sha1};

    let _lock = crate::test_scratch::extension_export_lock();
    let dir = crate::test_scratch::TestScratch::new("update-opaque-cfe");
    let tree = dir.join("tree");
    let input = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/external/test_extension/input.cfe");
    let profile = "storage:cf-cli";
    let version = InfobaseConfigSourceVersion::V2_20;
    let archive = ibcmd_cf::archive::decode_packed_archive(
        fs::File::open(&input)?,
        ResourceLimits::default(),
        StorageProfileId::parse(profile).unwrap(),
    )
    .unwrap();
    let entries = crate::external::export::entries_of(&archive);
    let export =
        crate::extension::export_packed_cf_archive_to_source(archive, &tree, false, version)?;
    let versions = stored_config_versions(&entries).unwrap();
    index::write_tree_index(&tree, &input, &export, version, &versions)?;
    let before = fs::read(index::index_path(&tree))?;
    let xml = fs::read(tree.join("Configuration.xml"))?;

    // Keep the manifest valid so only the XML reader refuses the root.
    let mut entries = entries.into_iter().collect::<BTreeMap<_, _>>();
    let id = load::keys_by_output(&export)["Configuration.xml"].clone();
    let mut row = parse_row(&inflate_raw(&entries[&id])?)?;
    let fields = row.as_list_mut().unwrap()[3].as_list_mut().unwrap()[1]
        .as_list_mut()
        .unwrap()[1]
        .as_list_mut()
        .unwrap();
    fields[cfg::property_slot(cfg::F_EXTENSION_PURPOSE).unwrap()] = Brace::num(999);
    entries.insert(id.clone(), deflate_raw(&serialize_row(&row))?);
    let digest = encode_base64(&Sha1::digest(&entries[&id]));
    let manifest = String::from_utf8(inflate_raw(&entries["configinfo"])?)?;
    let updated =
        load::with_configinfo_digests(&manifest, &BTreeMap::from([(id.clone(), digest)]))?;
    entries.insert("configinfo".into(), deflate_raw(updated.as_bytes())?);

    // The planner normally routes UUID changes to a full export. Exercise
    // the incremental writer directly with the root in the changed set.
    let error = update_incrementally(
        &input,
        &tree,
        profile,
        entries.into_iter().collect(),
        &BTreeSet::from([id.clone()]),
        version,
        &dir.join("scratch"),
    )
    .unwrap_err();
    assert!(error.to_string().contains("Configuration.xml"), "{error:#}");
    assert!(error.to_string().contains(&id), "{error:#}");
    assert!(
        error.to_string().contains("ConfigurationExtensionPurpose"),
        "{error:#}"
    );
    assert!(error.to_string().contains("999"), "{error:#}");
    assert!(!index::update_interrupted(&tree));
    assert_eq!(fs::read(index::index_path(&tree))?, before);
    assert_eq!(fs::read(tree.join("Configuration.xml"))?, xml);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_cf::export::{StorageExportEntryReport, StorageExportReport};

    #[test]
    fn extension_failure_only_blocks_a_changed_entry() -> Result<()> {
        let failed = StorageExportEntryReport::failed_packed("a.0", "a.0", 1, 10, "refused");
        let supported = StorageExportEntryReport::supported_packed(
            "b.0",
            "b.0",
            1,
            10,
            vec!["CommonModules/B/Ext/Module.bsl".to_owned()],
        );
        let changed = BTreeSet::from(["b.0".to_owned()]);
        let complete = StorageExportReport::from_parts(None, 1, 1, vec![supported.clone()]);
        assert!(compare_complete_tree(&complete, &changed, true)?);
        let partial = StorageExportReport::from_parts(None, 2, 2, vec![failed, supported]);
        assert!(!compare_complete_tree(&partial, &changed, true)?);
        let error =
            compare_complete_tree(&partial, &BTreeSet::from(["a.0".to_owned()]), true).unwrap_err();
        assert!(error.to_string().contains("a.0 (refused)"));
        assert!(error.to_string().contains("previous export was kept"));
        assert!(error.to_string().contains("empty directory"));
        assert!(compare_complete_tree(&partial, &changed, false).is_err());
        let opaque = StorageExportEntryReport::opaque_packed("c.0", "c.0", 1, 10, "unknown");
        let partial = StorageExportReport::from_parts(None, 1, 1, vec![opaque]);
        let error = compare_complete_tree(&partial, &changed, true).unwrap_err();
        assert!(error.to_string().contains("c.0 (unknown)"));
        Ok(())
    }
}
