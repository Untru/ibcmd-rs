//! The load of edits a module overlay cannot carry: every object the tree
//! changed, added or lost is compiled from the tree against the base's own
//! rows (`crate::mssql::compile_source_rows_offline`, the staging compiler
//! run offline), and the file is written as the base's entries with those
//! rows put in: replaced, added, or removed.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::Path,
};

use anyhow::{Context, Result};
use ibcmd_cf::{
    archive::{CfArchive, decode_archive_uniform, decode_archive_uniform_with_policy},
    payload::PayloadEncoding,
    writer::{publish_storage_image_new, publish_storage_image_new_with_policy},
};
use ibcmd_core::{
    artifact::StorageProfileId,
    limits::ResourceLimits,
    source_policy::SourceOperationPolicy,
    storage::{
        CompressionKind, MultipartIdentity, OpaqueStorageMetadata, StorageBuildError, StorageEntry,
        StorageImage, StorageKey, StorageName, StorageOrigin, StoragePayloads, StorageProvenance,
    },
};

use super::{CONFIG_DUMP_INFO, LoadError, LoadReport, OVERLAY_PROFILE, TreeDiff};
use crate::module_blob::inflate_raw;

/// The object a tree path belongs to, as a source prefix the compiler
/// selects by: `Catalogs/Товары` for `Catalogs/Товары.xml` and everything
/// under `Catalogs/Товары/`; `Configuration.xml` for the root's own files.
pub(crate) fn object_prefix(path: &str) -> Option<String> {
    if path == CONFIG_DUMP_INFO {
        return None;
    }
    let mut segments = path.split('/');
    let first = segments.next()?;
    if first == "Configuration.xml" || first == "Ext" {
        return Some("Configuration.xml".to_owned());
    }
    let second = segments.next()?;
    let name = second.strip_suffix(".xml").unwrap_or(second);
    Some(format!("{first}/{name}"))
}

/// A metadata (descriptor) XML: an `.xml` outside every `Ext/` directory,
/// other than the root's own files.
fn is_descriptor_xml(path: &str) -> bool {
    path.ends_with(".xml")
        && !path.starts_with("Ext/")
        && !path.contains("/Ext/")
        && path != CONFIG_DUMP_INFO
        && path != "Configuration.xml"
}

/// The descriptor XML whose child list names `path` (a descriptor XML):
/// `Catalogs/X.xml` for `Catalogs/X/Forms/F.xml`, `Configuration.xml` for a
/// top-level object.
fn parent_descriptor(path: &str) -> String {
    let segments = path.split('/').collect::<Vec<_>>();
    if segments.len() <= 2 {
        return "Configuration.xml".to_owned();
    }
    format!("{}.xml", segments[..segments.len() - 2].join("/"))
}

/// The parents (still in the tree) of the descriptors the tree added or
/// removed: their child lists changed, which a patch of the base row keeps.
fn parents_of_added_or_removed(diff: &TreeDiff, edited: &Path) -> Vec<String> {
    diff.added
        .iter()
        .chain(&diff.removed)
        .filter(|path| is_descriptor_xml(path))
        .map(|path| parent_descriptor(path))
        .filter(|parent| edited.join(parent).is_file())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// The objects the tree lost whole: their metadata file is gone.
fn removed_objects(diff: &TreeDiff) -> BTreeSet<String> {
    diff.removed
        .iter()
        .filter(|path| path.matches('/').count() == 1 && path.ends_with(".xml"))
        .filter_map(|path| object_prefix(path))
        .collect()
}

/// The compiled rows of an edit and the entries it removes.
pub(crate) struct CompiledEdit {
    /// Entry -> packed payload: the entries of the changed or added files,
    /// and new entries (the root row's families already following the tree).
    pub rows: BTreeMap<String, Vec<u8>>,
    /// Entries removed with their bodies (`<key>.<n>`).
    pub dropped: BTreeSet<String>,
    pub prefixes: BTreeSet<String>,
    pub removed: BTreeSet<String>,
}

/// Compiles the objects `diff` touches in `edited` (a tree in configuration
/// layout) against `base_rows` (the base's entries), `keys` mapping the base
/// export's files to their entries.
pub(crate) fn compile_edit(
    edited: &Path,
    base_rows: HashMap<String, Vec<u8>>,
    whole_diff: &TreeDiff,
    keys: &BTreeMap<String, String>,
) -> std::result::Result<CompiledEdit, LoadError> {
    compile_edit_with_policy(
        edited,
        base_rows,
        whole_diff,
        keys,
        SourceOperationPolicy::Bounded,
        false,
        None,
    )
}

pub(crate) fn compile_edit_with_base_references(
    edited: &Path,
    base_rows: HashMap<String, Vec<u8>>,
    whole_diff: &TreeDiff,
    keys: &BTreeMap<String, String>,
    base: Option<&crate::mssql_dump::extension::ResolvedIndexes>,
) -> std::result::Result<CompiledEdit, LoadError> {
    compile_edit_with_policy(
        edited,
        base_rows,
        whole_diff,
        keys,
        SourceOperationPolicy::Bounded,
        false,
        base,
    )
}

fn compile_edit_with_policy(
    edited: &Path,
    base_rows: HashMap<String, Vec<u8>>,
    whole_diff: &TreeDiff,
    keys: &BTreeMap<String, String>,
    policy: SourceOperationPolicy,
    rewrite_root_members: bool,
    base: Option<&crate::mssql_dump::extension::ResolvedIndexes>,
) -> std::result::Result<CompiledEdit, LoadError> {
    // Module text is overlaid on the base's body as `cf load` always did
    // (a form's module into its base body); only the other edits compile --
    // a form the compiler cannot write stays loadable for its module.
    let modules = super::classify(whole_diff, keys).edits;
    let mut module_paths = BTreeSet::new();
    for edit in &modules {
        let path = match edit {
            super::Edit::Module { text_path, .. } => text_path,
            super::Edit::FormBody { module, .. } => module,
        };
        module_paths.insert(path.clone());
        // A closed module replaced by its text: the `.bin` it replaces.
        if let Some(stem) = path.strip_suffix(".bsl") {
            module_paths.insert(format!("{stem}.bin"));
        }
    }
    let keep = |paths: &Vec<String>| {
        paths
            .iter()
            .filter(|path| !module_paths.contains(*path))
            .cloned()
            .collect::<Vec<_>>()
    };
    let compile_diff = TreeDiff {
        changed: keep(&whole_diff.changed),
        added: keep(&whole_diff.added),
        removed: keep(&whole_diff.removed),
    };
    let diff = &compile_diff;
    let module_bases = modules
        .iter()
        .filter_map(|edit| match edit {
            super::Edit::FormBody { key, .. } | super::Edit::Module { key, .. } => base_rows
                .get(key)
                .map(|packed| (key.clone(), packed.clone())),
        })
        .collect::<BTreeMap<_, _>>();
    // A path no object owns (an external object's layout, a stray root file)
    // would be dropped without a word; it is refused instead.
    let unowned = diff
        .changed
        .iter()
        .chain(&diff.added)
        .chain(&diff.removed)
        .filter(|path| path.as_str() != CONFIG_DUMP_INFO)
        .filter(|path| {
            object_prefix(path).is_none_or(|prefix| {
                let metadata = if prefix == "Configuration.xml" {
                    prefix
                } else {
                    format!("{prefix}.xml")
                };
                // Either tree has the object's metadata file: the edited one,
                // or (a removed object) the base export's keys.
                !edited.join(&metadata).is_file() && !keys.contains_key(&metadata)
            })
        })
        .cloned()
        .collect::<Vec<_>>();
    if !unowned.is_empty() {
        return Err(LoadError::Unsupported(unowned));
    }
    let removed = removed_objects(diff);
    let prefixes = diff
        .changed
        .iter()
        .chain(&diff.added)
        .chain(&diff.removed)
        .filter_map(|path| object_prefix(path))
        .filter(|prefix| !removed.contains(prefix))
        .collect::<BTreeSet<_>>();

    // Every entry of a removed object goes: its metadata row and its bodies.
    let mut dropped = BTreeSet::new();
    for object in &removed {
        let Some(uuid) = keys.get(&format!("{object}.xml")) else {
            return Err(anyhow::anyhow!(
                "`{object}.xml` was removed, but the base export does not name its entry"
            )
            .into());
        };
        dropped.insert(uuid.clone());
        // Its forms, templates and commands are entries of their own (their
        // own uuids): they go with it.
        for path in &diff.removed {
            if object_prefix(path).as_deref() == Some(object.as_str())
                && let Some(key) = keys.get(path)
            {
                dropped.insert(key.clone());
            }
        }
    }
    let base_keys = base_rows.keys().cloned().collect::<BTreeSet<_>>();
    let root_children_changed = rewrite_root_members
        || parents_of_added_or_removed(diff, edited)
            .iter()
            .any(|parent| parent == "Configuration.xml");
    let root_key = keys.get("Configuration.xml").cloned();
    let base_root = root_key
        .as_ref()
        .and_then(|key| base_rows.get(key).cloned());
    // An edited root can permute a whole existing FunctionalOption family
    // with no added or removed descriptor. Preserve that authored order
    // rather than carrying the base's stale order through a header patch.
    let root_children_changed = root_children_changed
        || (diff.changed.iter().any(|path| path == "Configuration.xml")
            && base_root
                .as_ref()
                .map(|root| functional_option_order_changed(edited, root))
                .transpose()?
                .unwrap_or(false));
    let base_version = base_rows
        .get(ibcmd_restructure::service_cache::configuration_rows::VERSION)
        .cloned();
    let compiled = if prefixes.is_empty() {
        crate::mssql::CompiledContainerRows::default()
    } else {
        let prefixes = prefixes.iter().cloned().collect::<Vec<_>>();
        let fresh = parents_of_added_or_removed(diff, edited)
            .into_iter()
            .filter(|parent| parent != "Configuration.xml")
            .collect::<Vec<_>>();
        let edits = diff
            .changed
            .iter()
            .chain(&diff.added)
            .chain(&diff.removed)
            .cloned()
            .collect::<BTreeSet<_>>();
        crate::mssql::compile_source_rows_offline_for_edits_with_policy(
            edited, base_rows, &prefixes, &fresh, &edits, policy, base,
        )
        .context("failed to compile the edited objects")?
    };
    // Only the entries of the files the tree changed or added are taken, and
    // new entries: an object's other bodies stay the base's byte for byte (a
    // recompile may lose what the compiler cannot read, as a type it does
    // not know).
    let edited_keys = diff
        .changed
        .iter()
        .chain(&diff.added)
        .filter_map(|path| keys.get(path).map(|key| (key.clone(), path.clone())))
        .collect::<BTreeMap<_, _>>();
    let mut rows = compiled
        .rows
        .into_iter()
        .filter(|(key, _)| edited_keys.contains_key(key) || !base_keys.contains(key))
        .collect::<BTreeMap<_, _>>();
    let lost = edited_keys
        .iter()
        .filter(|(key, _)| !rows.contains_key(*key))
        .map(|(_, path)| path.clone())
        .collect::<Vec<_>>();
    if !lost.is_empty() {
        let skipped = crate::mssql::skipped_bodies();
        return Err(anyhow::anyhow!(
            "the compiler wrote no entry for the edited files {}{}",
            lost.join(", "),
            if skipped.is_empty() {
                String::new()
            } else {
                format!(" (bodies it could not compile: {})", skipped.join("; "))
            }
        )
        .into());
    }
    // A body file the tree lost, of an object it kept: its entry goes when
    // the compile did not write it again.
    for path in &diff.removed {
        if let Some(key) = keys.get(path)
            && !rows.contains_key(key)
            && !prefixes.is_empty()
            && object_prefix(path).is_some_and(|prefix| prefixes.contains(&prefix))
        {
            dropped.insert(key.clone());
        }
    }
    // Objects came, went, or were reordered at the top: the root row's family lists follow
    // the tree's <ChildObjects> (a patch of the row keeps the base's lists).
    if root_children_changed {
        let key = root_key.context("the base export does not name the configuration's entry")?;
        let current = rows
            .get(&key)
            .cloned()
            .or_else(|| base_root.clone())
            .context("the base has no configuration entry")?;
        let plain = String::from_utf8(inflate_raw(&current)?)
            .context("the configuration row is not UTF-8")?;
        let patched = with_tree_families(&plain, &tree_root_children(edited)?)?;
        if let (Some(base_root), Some(base_version)) = (&base_root, &base_version) {
            use crate::metadata_model::root::{project_palette_version, render_version_row};
            use ibcmd_restructure::{brace::parse_row_strict, service_cache::configuration_rows};
            let before = parse_row_strict(&inflate_raw(base_root)?)?;
            let after = parse_row_strict(patched.as_bytes())?;
            if let Some(version) =
                project_palette_version(&before, &after, &inflate_raw(base_version)?)?
            {
                rows.insert(
                    configuration_rows::VERSION.into(),
                    crate::module_blob::deflate_raw(&render_version_row(&version))?,
                );
            }
        }
        rows.insert(key, crate::module_blob::deflate_raw(patched.as_bytes())?);
    }
    // The module edits, unless their entry was compiled (a form whose
    // Form.xml changed too compiles with its module).
    for edit in &modules {
        match edit {
            super::Edit::Module { key, text_path } if !rows.contains_key(key) => {
                let packed = if policy == SourceOperationPolicy::Source {
                    let text = super::source_overlay::read_module_text(
                        edited,
                        text_path,
                        &mut super::source_policy_check,
                    )?;
                    match module_bases.get(key) {
                        Some(base) => {
                            let plain = super::source_overlay::unpack(
                                base,
                                &mut super::source_policy_check,
                            )?;
                            super::source_overlay::pack_module_plain(
                                &plain,
                                text,
                                &mut super::source_policy_check,
                            )?
                        }
                        None => {
                            ibcmd_module_blob::pack_module_blob_from_frame_checked(
                                text,
                                None,
                                None,
                                &mut || super::source_policy_check().map_err(Into::into),
                            )?
                            .blob
                        }
                    }
                } else {
                    let text = super::module_text(edited, text_path)
                        .map_err(|error| anyhow::anyhow!(error))?;
                    match module_bases.get(key) {
                        Some(base) => {
                            crate::module_blob::pack_module_blob_bytes(&text, Some(base), None)?
                                .blob
                        }
                        None => crate::mssql::pack_module_text(key, &text)?,
                    }
                };
                rows.insert(key.clone(), packed);
            }
            super::Edit::FormBody { key, module } if !rows.contains_key(key) => {
                let base = module_bases
                    .get(key)
                    .with_context(|| format!("the base has no form body {key}"))?;
                let packed = if policy == SourceOperationPolicy::Source {
                    let text = super::source_overlay::read_module_text(
                        edited,
                        module,
                        &mut super::source_policy_check,
                    )?;
                    let plain =
                        super::source_overlay::unpack(base, &mut super::source_policy_check)?;
                    super::source_overlay::pack_form_plain(
                        &plain,
                        &text,
                        &mut super::source_policy_check,
                    )?
                } else {
                    let text = super::module_text(edited, module)
                        .map_err(|error| anyhow::anyhow!(error))?;
                    crate::module_blob::pack_form_body_blob_from_module_text(base, &text)?.blob
                };
                rows.insert(key.clone(), packed);
            }
            _ => {}
        }
    }
    Ok(CompiledEdit {
        rows,
        dropped,
        prefixes,
        removed,
    })
}

/// Writes `output`: `base` with the objects `diff` touches compiled from
/// `edited`. `keys` maps the base export's files to their entries.
pub(super) fn load_compiled(
    edited: &Path,
    base: &Path,
    output: &Path,
    diff: &TreeDiff,
    keys: &BTreeMap<String, String>,
    report: &mut LoadReport,
    policy: SourceOperationPolicy,
    moved: Option<&super::identity_moves::IdentityMoves>,
    main: Option<&crate::mssql_dump::extension::ResolvedIndexes>,
) -> std::result::Result<(), LoadError> {
    let (archive, limits) = decode_base_with_policy(base, policy)?;
    let mut base_rows = HashMap::new();
    if policy == SourceOperationPolicy::Source {
        base_rows
            .try_reserve(archive.image().entries().len())
            .map_err(|error| allocation("compiled base row index", error))?;
    }
    for entry in archive.image().entries() {
        let key = entry.logical_key().as_str().to_owned();
        let payload = if policy == SourceOperationPolicy::Source {
            copy_source_bytes(entry.packed_payload())?
        } else {
            entry.packed_payload().to_vec()
        };
        base_rows.insert(key, payload);
    }
    let (compile_diff, compile_keys) =
        moved.map_or((diff, keys), |moved| (&moved.diff, &moved.keys));
    let edit = compile_edit_with_policy(
        edited,
        base_rows,
        compile_diff,
        compile_keys,
        policy,
        moved.is_some(),
        main,
    )?;
    write_edit_with_policy(&archive, edit.rows, &edit.dropped, output, limits, policy)?;
    report.compiled_objects = edit.prefixes.into_iter().collect();
    report.removed_objects = edit.removed.into_iter().collect();
    report.applied = applied_paths(diff);
    Ok(())
}

/// The files of `diff` a load took, sorted.
pub(crate) fn applied_paths(diff: &TreeDiff) -> Vec<String> {
    let mut applied = diff
        .changed
        .iter()
        .chain(&diff.added)
        .filter(|path| path.as_str() != CONFIG_DUMP_INFO)
        .cloned()
        .collect::<Vec<_>>();
    applied.sort();
    applied
}

pub(crate) fn decode_base(base: &Path) -> Result<(CfArchive, ResourceLimits)> {
    decode_base_with_policy(base, SourceOperationPolicy::Bounded)
}

pub(super) fn decode_base_with_policy(
    base: &Path,
    policy: SourceOperationPolicy,
) -> Result<(CfArchive, ResourceLimits)> {
    let limits = ResourceLimits::for_input_bytes(fs::metadata(base).context("base")?.len());
    let file = fs::File::open(base).context("base")?;
    let profile = StorageProfileId::parse(OVERLAY_PROFILE).expect("static profile id is valid");
    let provenance = StorageProvenance::new("cf load base").expect("static provenance is valid");
    let archive = if policy == SourceOperationPolicy::Source {
        decode_archive_uniform_with_policy(
            file,
            limits,
            profile,
            provenance,
            PayloadEncoding::RawDeflate,
            policy,
            &mut super::source_policy_check,
        )
        .with_context(|| format!("failed to decode base `{}`", base.display()))?
    } else {
        decode_archive_uniform(
            file,
            limits,
            profile,
            provenance,
            PayloadEncoding::RawDeflate,
        )
        .map_err(|error| anyhow::anyhow!("failed to decode base `{}`: {error}", base.display()))?
    };
    Ok((archive, limits))
}

/// Writes `output`: `archive`'s entries with `rows` put in and `dropped`
/// left out, its `versions` (or an extension's `configinfo`) following.
pub(crate) fn write_edit(
    archive: &CfArchive,
    rows: BTreeMap<String, Vec<u8>>,
    dropped: &BTreeSet<String>,
    output: &Path,
    limits: ResourceLimits,
) -> Result<()> {
    write_edit_with_policy(
        archive,
        rows,
        dropped,
        output,
        limits,
        SourceOperationPolicy::Bounded,
    )
}

pub(super) fn write_edit_with_policy(
    archive: &CfArchive,
    mut rows: BTreeMap<String, Vec<u8>>,
    dropped: &BTreeSet<String>,
    output: &Path,
    limits: ResourceLimits,
    policy: SourceOperationPolicy,
) -> Result<()> {
    let source_cfe = policy == SourceOperationPolicy::Source
        && source_cfe_inventory(
            archive
                .image()
                .entries()
                .iter()
                .map(|entry| entry.logical_key().as_str()),
        )?;
    let base_payload = |key: &str| {
        archive
            .image()
            .entries()
            .iter()
            .find(|entry| entry.logical_key().as_str() == key)
            .map(|entry| entry.packed_payload().to_vec())
    };
    if let Some(base_versions) = base_payload("versions") {
        let changes = rows.keys().cloned().collect::<Vec<_>>();
        // Removing the last body of an otherwise unchanged descriptor is
        // still a new configuration generation. Never publish a changed
        // inventory under the active generation's identity.
        let mut versions = if changes.is_empty() && dropped.is_empty() {
            base_versions
        } else if policy == SourceOperationPolicy::Source {
            let plain =
                super::source_overlay::unpack(&base_versions, &mut super::source_policy_check)?;
            super::source_overlay::patch_versions(
                &plain,
                &changes,
                &mut super::source_policy_check,
            )?
        } else {
            crate::module_blob::patch_versions_blob_bytes_allowing_additions(
                &base_versions,
                &changes,
                true,
            )?
            .blob
        };
        // The versions row lists every entry: a removed one leaves it too.
        if !dropped.is_empty() {
            versions = without_versions_entries(&versions, |name| is_dropped(dropped, name))?;
        }
        rows.insert("versions".to_owned(), versions);
    } else if source_cfe {
        // The Source-policy CFE branch requires a complete captured preimage.
        // Retain its entire opaque identity record, not a reconstructed one.
        let configinfo = rewrite_source_configinfo(
            archive
                .image()
                .entries()
                .iter()
                .map(|entry| (entry.logical_key().as_str(), entry.packed_payload())),
            &rows,
            dropped,
        )?;
        rows.insert("configinfo".into(), configinfo);
    } else if let Some(configinfo) = base_payload("configinfo") {
        // An extension: configinfo keeps the SHA-1 of every entry's packed
        // bytes, and a platform updating an installed extension keeps each
        // entry whose digest did not change.
        use sha1::{Digest, Sha1};
        let digests = rows
            .iter()
            .map(|(key, packed)| {
                (
                    key.clone(),
                    crate::module_blob::encode_base64(&Sha1::digest(packed)),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let text =
            String::from_utf8(inflate_raw(&configinfo)?).context("configinfo is not UTF-8")?;
        let rewritten = with_configinfo(&text, &digests, |name| is_dropped(dropped, name))?;
        rows.insert(
            "configinfo".to_owned(),
            crate::module_blob::deflate_raw(rewritten.as_bytes())?,
        );
    }
    let image = rebuilt_image(archive, &rows, dropped, limits, policy)?;
    if policy == SourceOperationPolicy::Source {
        publish_storage_image_new_with_policy(
            archive.metadata(),
            &image,
            output,
            limits,
            policy,
            &mut super::source_policy_check,
        )
        .with_context(|| format!("failed to write `{}`", output.display()))?;
    } else {
        publish_storage_image_new(archive.metadata(), &image, output, limits)
            .map_err(|error| anyhow::anyhow!("failed to write `{}`: {error}", output.display()))?;
    }
    Ok(())
}

/// The base's entries in their order with `rows` put in (replaced where the
/// base has the key, appended where it has not) and `dropped` keys and their
/// bodies (`<key>.<n>`) left out.
fn rebuilt_image(
    archive: &CfArchive,
    rows: &BTreeMap<String, Vec<u8>>,
    dropped: &BTreeSet<String>,
    limits: ResourceLimits,
    policy: SourceOperationPolicy,
) -> Result<StorageImage> {
    let gone = |key: &str| is_dropped(dropped, key);
    let base_entries = archive.image().entries();
    let owned = policy == SourceOperationPolicy::Source;
    let count = base_entries
        .len()
        .checked_add(rows.len())
        .ok_or(StorageBuildError::RetainedByteCountOverflow)?;
    let mut entries = Vec::new();
    if owned {
        entries
            .try_reserve_exact(count)
            .map_err(|error| allocation("compiled image entries", error))?;
    } else {
        entries.reserve_exact(count);
    }
    let mut placed = BTreeSet::new();
    for entry in base_entries {
        let key = entry.logical_key().as_str();
        if gone(key) {
            continue;
        }
        match rows.get(key) {
            Some(packed) => {
                entries.push(if owned {
                    with_owned_payload(entry, packed)?
                } else {
                    with_payload(entry, packed)?
                });
                placed.insert(key);
            }
            None if owned => entries.push(entry.try_clone_owned(&mut super::source_policy_check)?),
            None => entries.push(entry.clone()),
        }
    }
    let template = base_entries
        .first()
        .context("the base has no entries to take an element header from")?;
    for (key, packed) in rows {
        if !placed.contains(key.as_str()) && !gone(key) {
            entries.push(if owned {
                new_owned_entry(template, key, packed)?
            } else {
                new_entry(template, key, packed)?
            });
        }
    }
    if owned {
        StorageImage::from_owned_entries(entries, &mut super::source_policy_check)
    } else {
        StorageImage::with_retained_byte_limit(entries, limits.max_retained_bytes_usize())
    }
    .context("the rebuilt image is not valid")
}

/// The root's child objects in the tree: family kind -> the objects' uuids
/// in `<ChildObjects>` order, read from their own XML files.
fn tree_root_children(edited: &Path) -> Result<BTreeMap<String, Vec<String>>> {
    let xml =
        fs::read(edited.join("Configuration.xml")).context("failed to read Configuration.xml")?;
    let doc = crate::metadata_model::xml::MetadataXml::parse(&xml)?;
    let root = doc.object()?;
    let entries = root
        .child("ChildObjects")
        .map_or(&[][..], |section| section.children.as_slice());
    let mut children = BTreeMap::<String, Vec<String>>::new();
    let mut identities = BTreeSet::new();
    for child in entries {
        let uuid = tree_child_identity(edited, child)?;
        anyhow::ensure!(
            identities.insert(uuid.clone()),
            "Configuration.xml duplicates a child identity"
        );
        children.entry(child.name.clone()).or_default().push(uuid);
    }
    Ok(children)
}

fn tree_child_identity(
    edited: &Path,
    child: &crate::metadata_model::xml::Element,
) -> Result<String> {
    let kind = &child.name;
    let name = child.text.trim();
    anyhow::ensure!(
        child.children.is_empty()
            && !name.is_empty()
            && !name.contains(['/', '\\', ':'])
            && name != "."
            && name != "..",
        "invalid Configuration child declaration"
    );
    let folder = crate::mssql_dump::root_family_folder(kind).with_context(|| {
        format!("Configuration.xml names a child kind `{kind}` no family holds")
    })?;
    let path = edited.join(folder).join(format!("{name}.xml"));
    let bytes = fs::read(&path).with_context(|| format!("failed to read {}", path.display()))?;
    let properties = crate::module_blob::parse_simple_metadata_xml_properties(&bytes)?;
    anyhow::ensure!(
        properties.kind == *kind && properties.name == name,
        "Configuration child does not match its declared source identity"
    );
    Ok(properties.uuid)
}

fn functional_option_order_changed(edited: &Path, base: &[u8]) -> Result<bool> {
    use ibcmd_restructure::service_cache::FUNCTIONAL_OPTION_KIND;
    // A pure permutation needs at least two declared members on both sides.
    // Inspect the edited declaration before opening the ordinary Configuration
    // layout: unrelated root edits (including CFE roots with their own header
    // envelope) must not pass through an inapplicable ordinary-root decoder.
    let xml = fs::read(edited.join("Configuration.xml"))?;
    let doc = crate::metadata_model::xml::MetadataXml::parse(&xml)?;
    let Some(section) = doc.object()?.child("ChildObjects") else {
        return Ok(false);
    };
    if section.children_named(FUNCTIONAL_OPTION_KIND).count() < 2 {
        return Ok(false);
    }
    let tree = ibcmd_restructure::brace::parse_row_strict(&inflate_raw(base)?)?;
    let prior = crate::metadata_model::root::export::configuration_service_facts(&tree)?
        .children
        .into_iter()
        .find_map(|(kind, ids)| (kind == FUNCTIONAL_OPTION_KIND).then_some(ids))
        .unwrap_or_default();
    if prior.len() < 2 {
        return Ok(false);
    }
    let next = section
        .children_named(FUNCTIONAL_OPTION_KIND)
        .map(|child| tree_child_identity(edited, child))
        .collect::<Result<Vec<_>>>()?;
    Ok(prior != next
        && prior.len() == next.len()
        && prior.iter().collect::<BTreeSet<_>>() == next.iter().collect::<BTreeSet<_>>())
}

/// The root row (`plain`, its text) with every family list
/// (`{<class>,<count>,<uuid>...}`) the tree names rewritten to the tree's
/// children, in the tree's order; a family the tree names none of is emptied.
fn with_tree_families(plain: &str, children: &BTreeMap<String, Vec<String>>) -> Result<String> {
    let bytes = plain.as_bytes();
    let mut out = String::with_capacity(plain.len());
    let mut copied = 0;
    let mut at = 0;
    let mut placed = BTreeSet::new();
    while let Some(offset) = plain[at..].find('{') {
        let start = at + offset;
        at = start + 1;
        // No class here: too near the end, or 36 bytes on is inside a
        // letter (a `{` before Cyrillic text). The families further on are
        // still looked for.
        let Some(class) = plain.get(start + 1..start + 37) else {
            continue;
        };
        let Some(kind) = crate::metadata_model::root::configuration_family_kind(class) else {
            continue;
        };
        // `{<class>,<count>` then `,<uuid>` * count then `}`.
        let rest = &plain[start + 37..];
        let Some(rest) = rest.strip_prefix(',') else {
            continue;
        };
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let Ok(count) = rest[..digits].parse::<usize>() else {
            continue;
        };
        let mut end = start + 38 + digits;
        let mut valid = true;
        for _ in 0..count {
            let item = plain.get(end..end + 37).unwrap_or_default();
            if !item.starts_with(',') || uuid::Uuid::parse_str(item[1..].trim()).is_err() {
                valid = false;
                break;
            }
            end += 37;
        }
        if !valid || bytes.get(end) != Some(&b'}') {
            continue;
        }
        let uuids = children.get(kind).cloned().unwrap_or_default();
        out.push_str(&plain[copied..start]);
        out.push_str(&format!("{{{class},{}", uuids.len()));
        for uuid in &uuids {
            out.push(',');
            out.push_str(uuid);
        }
        out.push('}');
        copied = end + 1;
        at = end + 1;
        placed.insert(kind.to_owned());
    }
    out.push_str(&plain[copied..]);
    if let Some(kind) = children.keys().find(|kind| !placed.contains(*kind)) {
        anyhow::bail!("the root row has no family for the tree's {kind} objects");
    }
    Ok(out)
}

/// `configinfo` (an extension's digest list, `{<count>,"<entry>",<sha1>,...}`
/// as its last block) with `digests` set -- replaced or added -- and the
/// entries `gone` names left out.
fn with_configinfo(
    text: &str,
    digests: &BTreeMap<String, String>,
    gone: impl Fn(&str) -> bool,
) -> Result<String> {
    let start = text
        .rfind("\n{")
        .context("configinfo has no digest block")?
        + 1;
    let block = text[start..].trim_end();
    let inner = block
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
        .context("configinfo digest block is not braced")?;
    let (_, pairs) = inner
        .split_once(',')
        .context("configinfo digest block has no count")?;
    let fields = pairs.split(',').collect::<Vec<_>>();
    if fields.len() % 2 != 0 {
        anyhow::bail!("configinfo digests are not entry/digest pairs");
    }
    let mut kept = Vec::new();
    let mut seen = BTreeSet::new();
    for pair in fields.chunks(2) {
        let name = pair[0].trim().trim_matches('"');
        if gone(name) {
            continue;
        }
        seen.insert(name.to_owned());
        let digest = digests.get(name).map_or(pair[1].trim(), String::as_str);
        kept.push(format!("\"{name}\",{digest}"));
    }
    for (name, digest) in digests {
        if !seen.contains(name) {
            kept.push(format!("\"{name}\",{digest}"));
        }
    }
    // Added keys can precede the original keys. The manifest contract
    // requires the complete mapping to remain unique and sorted.
    kept.sort_unstable();
    Ok(format!(
        "{}{{{},{}}}{}",
        &text[..start],
        kept.len(),
        kept.join(","),
        &text[start + block.len()..]
    ))
}

/// Main CF and CFE manifests have distinct identities. Inspect the entire
/// service-row inventory before the writer dispatches on the first hit.
fn reserved_cfe_service_row(name: &str) -> bool {
    ["configinfo", "root", "version", "versions"]
        .iter()
        .any(|key| key.eq_ignore_ascii_case(name.trim_end_matches(' ')))
}

pub(super) fn source_cfe_inventory<'a>(names: impl IntoIterator<Item = &'a str>) -> Result<bool> {
    use anyhow::{bail, ensure};
    let mut has_cfe = false;
    let mut has_main = false;
    for name in names {
        super::source_policy_check()?;
        match name {
            "configinfo" => has_cfe = true,
            "root" | "version" | "versions" => has_main = true,
            alias if reserved_cfe_service_row(alias) => {
                bail!("ambiguous Source service row {alias}")
            }
            _ => {}
        }
    }
    ensure!(
        !(has_cfe && has_main),
        "mixed main CF and extension CFE service rows"
    );
    Ok(has_cfe)
}

/// This is a span walk, not an independent manifest parser: the caller has
/// already admitted the fixed header, the UUID/base64 identity record and
/// the mapping through the shared typed grammar. Header/identity fields of
/// that grammar cannot contain quoted text or braces inside scalar values.
/// The mapping's quoted fields need not be rescanned to find its endpoint.
fn source_manifest_mapping_span(
    plain: &[u8],
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<std::ops::Range<usize>> {
    use anyhow::ensure;
    fn delimiter(byte: u8) -> bool {
        byte.is_ascii_whitespace() || byte == b','
    }
    fn skip_delimiters(
        plain: &[u8],
        offset: &mut usize,
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<()> {
        while plain.get(*offset).is_some_and(|byte| delimiter(*byte)) {
            if offset.is_multiple_of(8192) {
                check()?;
            }
            *offset += 1;
        }
        Ok(())
    }
    check()?;
    let mut start = 0;
    while plain[start..].starts_with(super::UTF8_BOM) {
        if start.is_multiple_of(8192) {
            check()?;
        }
        start += super::UTF8_BOM.len();
    }
    for _ in 0..2 {
        skip_delimiters(plain, &mut start, check)?;
        ensure!(
            plain.get(start) == Some(&b'{'),
            "CFE identity record boundary"
        );
        let mut depth = 0usize;
        loop {
            if start.is_multiple_of(8192) {
                check()?;
            }
            let byte = *plain.get(start).context("CFE identity record boundary")?;
            start += 1;
            match byte {
                b'{' => {
                    depth = depth
                        .checked_add(1)
                        .ok_or(StorageBuildError::RetainedByteCountOverflow)?
                }
                b'}' => {
                    depth = depth
                        .checked_sub(1)
                        .context("CFE identity record boundary")?;
                    if depth == 0 {
                        break;
                    }
                }
                b'"' => anyhow::bail!("unexpected quoted CFE identity field"),
                _ => {}
            }
        }
    }
    skip_delimiters(plain, &mut start, check)?;
    let mut end = plain.len();
    while end > start && delimiter(plain[end - 1]) {
        if end.is_multiple_of(8192) {
            check()?;
        }
        end -= 1;
    }
    check()?;
    ensure!(
        plain.get(start) == Some(&b'{') && end > start && plain[end - 1] == b'}',
        "CFE mapping record boundary"
    );
    Ok(start..end)
}

/// Update only the logical mapping of a complete, already decoded CFE
/// archive. A database caller must still validate the returned archive's
/// descriptor semantics, profile, and protected preimage before staging it.
/// The public compatibility route continues using its historical policy;
/// this primitive is the Source-policy compiled writer's CFE branch.
fn rewrite_source_configinfo<'a>(
    base_rows: impl IntoIterator<Item = (&'a str, &'a [u8])>,
    rows: &BTreeMap<String, Vec<u8>>,
    dropped: &BTreeSet<String>,
) -> Result<Vec<u8>> {
    use crate::mssql_extension_stage::validate_configinfo_manifest_for_admission;
    use anyhow::ensure;
    use ibcmd_cf::payload::PayloadDecoder;
    use sha1::{Digest, Sha1};
    use std::io::Write;

    fn packed_digest(bytes: &[u8]) -> Result<[u8; 20]> {
        let mut digest = Sha1::new();
        for chunk in bytes.chunks(8192) {
            super::source_policy_check()?;
            digest.update(chunk);
        }
        super::source_policy_check()?;
        Ok(digest.finalize().into())
    }

    let mut base = Vec::new();
    let mut packed_root = None;
    for (name, packed) in base_rows {
        super::source_policy_check()?;
        if name == "configinfo" {
            ensure!(
                packed_root.replace(packed).is_none(),
                "duplicate CFE configinfo"
            );
        } else {
            ensure!(
                !reserved_cfe_service_row(name),
                "reserved CFE content row {name}"
            );
            base.try_reserve(1)
                .map_err(|error| allocation("CFE manifest preimage", error))?;
            base.push((name, packed));
        }
    }
    let packed_root = packed_root.context("missing CFE configinfo")?;
    let plain = super::source_overlay::unpack(packed_root, &mut super::source_policy_check)?;
    let mut check_text = || super::source_policy_check().map_err(|error| error.to_string());
    let manifest = validate_configinfo_manifest_for_admission(&plain, &mut check_text)?;
    ensure!(
        !manifest.identity.configuration_id.is_nil(),
        "nil CFE configuration root"
    );
    base.sort_unstable_by_key(|(name, _)| *name);
    ensure!(
        base.len() == manifest.entries.len(),
        "CFE manifest does not cover the complete archive"
    );
    for key in dropped {
        ensure!(
            !reserved_cfe_service_row(key),
            "cannot remove CFE service row {key}"
        );
    }

    let capacity = base
        .len()
        .checked_add(rows.len())
        .ok_or(StorageBuildError::RetainedByteCountOverflow)?;
    let mut mapping = Vec::new();
    mapping
        .try_reserve_exact(capacity)
        .map_err(|error| allocation("CFE manifest candidate mapping", error))?;
    // Prove the entire base, even for entries the edit is about to replace
    // or delete. A damaged base cannot become valid by editing over it.
    for ((name, packed), declared) in base.iter().copied().zip(&manifest.entries) {
        ensure!(
            name == declared.logical_name,
            "CFE manifest coverage differs at {name}"
        );
        let digest = packed_digest(packed)?;
        ensure!(
            digest == declared.packed_sha1,
            "CFE manifest packed digest differs at {name}"
        );
        if !rows.contains_key(name) && !is_dropped(dropped, name) {
            mapping.push((name, digest));
        }
    }
    for (name, packed) in rows {
        ensure!(
            !reserved_cfe_service_row(name),
            "cannot replace CFE service row {name}"
        );
        ensure!(
            !is_dropped(dropped, name),
            "CFE row is both replaced and removed: {name}"
        );
        // Stream validation does not retain another complete plaintext. This
        // is Source, not the bounded research/legacy decoder.
        PayloadDecoder::with_policy(
            ResourceLimits::for_input_bytes(packed.len() as u64),
            SourceOperationPolicy::Source,
        )
        .verify_with_check(
            PayloadEncoding::RawDeflate,
            packed,
            &mut super::source_policy_check,
        )?;
        let digest = packed_digest(packed)?;
        if let Ok(index) = base.binary_search_by_key(&name.as_str(), |(key, _)| *key) {
            ensure!(
                digest != manifest.entries[index].packed_sha1 || packed.as_slice() == base[index].1,
                "CFE replacement changes packed bytes under the same digest at {name}"
            );
        }
        mapping.push((name.as_str(), digest));
    }
    mapping.sort_unstable_by_key(|(name, _)| *name);
    let same_mapping = |before: &[crate::mssql_extension_stage::ConfigInfoEntry]| {
        before.len() == mapping.len()
            && before.iter().zip(&mapping).all(|(entry, (name, digest))| {
                entry.logical_name == *name && entry.packed_sha1 == *digest
            })
    };
    if same_mapping(&manifest.entries) {
        // A genuine no-op does not recompress the independent identity row.
        return copy_source_bytes(packed_root);
    }

    // Retain the original bytes before and after the final mapping record,
    // including the opaque descriptor spelling and trailing whitespace.
    let span = source_manifest_mapping_span(&plain, &mut super::source_policy_check)?;

    fn append(out: &mut Vec<u8>, bytes: &[u8]) -> Result<()> {
        out.try_reserve(bytes.len())
            .map_err(|error| allocation("CFE manifest plaintext", error))?;
        for chunk in bytes.chunks(8192) {
            super::source_policy_check()?;
            out.extend_from_slice(chunk);
        }
        Ok(())
    }
    let mut rewritten = copy_source_bytes(&plain[..span.start])?;
    rewritten
        .try_reserve(64)
        .map_err(|error| allocation("CFE manifest count", error))?;
    write!(&mut rewritten, "{{{}", mapping.len())?;
    for (name, digest) in &mapping {
        super::source_policy_check()?;
        let required = name
            .len()
            .checked_mul(2)
            .and_then(|size| size.checked_add(64))
            .ok_or(StorageBuildError::RetainedByteCountOverflow)?;
        rewritten
            .try_reserve(required)
            .map_err(|error| allocation("CFE manifest logical mapping", error))?;
        rewritten.extend_from_slice(b",\"");
        for chunk in name.as_bytes().chunks(8192) {
            super::source_policy_check()?;
            for byte in chunk {
                rewritten.push(*byte);
                if *byte == b'"' {
                    rewritten.push(*byte);
                }
            }
        }
        write!(
            &mut rewritten,
            "\",{}",
            crate::module_blob::encode_base64(digest)
        )?;
    }
    append(&mut rewritten, b"}")?;
    append(&mut rewritten, &plain[span.end..])?;
    let verified = validate_configinfo_manifest_for_admission(&rewritten, &mut check_text)?;
    ensure!(
        verified.identity == manifest.identity && same_mapping(&verified.entries),
        "CFE manifest identity or mapping changed during rewrite"
    );
    ibcmd_module_blob::deflate_raw_checked(&rewritten, &mut || {
        super::source_policy_check().map_err(Into::into)
    })
}

/// `key` is a dropped entry or one of its bodies (`<key>.<n>`).
pub(crate) fn is_dropped(dropped: &BTreeSet<String>, key: &str) -> bool {
    dropped.contains(key)
        || key
            .split_once('.')
            .is_some_and(|(owner, _)| dropped.contains(owner))
}

/// The versions row (`{1,<count>,"<entry>",<generation>,...}`) without the
/// entries `gone` names; the count follows.
fn without_versions_entries(packed: &[u8], gone: impl Fn(&str) -> bool) -> Result<Vec<u8>> {
    let plain = String::from_utf8(inflate_raw(packed)?).context("versions is not UTF-8")?;
    let bom = plain.starts_with('\u{feff}');
    let text = plain.trim_start_matches('\u{feff}');
    let body = text
        .trim_end()
        .strip_prefix("{1,")
        .and_then(|rest| rest.strip_suffix('}'))
        .context("versions is not {1,<count>,...}")?;
    let (_, pairs) = body.split_once(',').context("versions has no count")?;
    let fields = pairs.split(',').collect::<Vec<_>>();
    if fields.len() % 2 != 0 {
        anyhow::bail!("versions pairs are not name/generation pairs");
    }
    let mut kept = Vec::new();
    for pair in fields.chunks(2) {
        if !gone(pair[0].trim().trim_matches('"')) {
            kept.push(format!("{},{}", pair[0], pair[1]));
        }
    }
    let rewritten = format!(
        "{}{{1,{},{}}}",
        if bom { "\u{feff}" } else { "" },
        kept.len(),
        kept.join(",")
    );
    crate::module_blob::deflate_raw(rewritten.as_bytes())
}

fn payloads(packed: &[u8], owned: bool) -> Result<StoragePayloads> {
    if !owned {
        let unpacked = inflate_raw(packed).context("a compiled row is not raw deflate")?;
        return StoragePayloads::new(packed.to_vec(), unpacked).context("compiled row payloads");
    }
    let limits = ResourceLimits::for_input_bytes(packed.len() as u64);
    let mut decoder =
        ibcmd_cf::payload::PayloadDecoder::with_policy(limits, SourceOperationPolicy::Source);
    let unpacked = decoder
        .decode_with_check(
            PayloadEncoding::RawDeflate,
            packed,
            &mut super::source_policy_check,
        )?
        .into_bytes();
    StoragePayloads::from_owned_bytes(
        copy_source_bytes(packed)?,
        unpacked,
        &mut super::source_policy_check,
    )
    .context("compiled owned row payloads")
}

fn allocation(resource: &'static str, error: impl std::fmt::Display) -> anyhow::Error {
    StorageBuildError::AllocationFailed {
        resource,
        reason: error.to_string(),
    }
    .into()
}

fn copy_source_bytes(source: &[u8]) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(source.len())
        .map_err(|error| allocation("compiled row bytes", error))?;
    for chunk in source.chunks(8192) {
        super::source_policy_check()?;
        bytes.extend_from_slice(chunk);
    }
    super::source_policy_check()?;
    Ok(bytes)
}

pub(crate) fn with_payload(entry: &StorageEntry, packed: &[u8]) -> Result<StorageEntry> {
    entry_with_payload(entry, packed, false)
}

pub(crate) fn with_owned_payload(entry: &StorageEntry, packed: &[u8]) -> Result<StorageEntry> {
    entry_with_payload(entry, packed, true)
}

fn entry_with_payload(entry: &StorageEntry, packed: &[u8], owned: bool) -> Result<StorageEntry> {
    if owned {
        let check = &mut super::source_policy_check;
        return StorageEntry::new(
            entry.logical_name().try_clone_owned(check)?,
            entry.logical_key().try_clone_owned(check)?,
            entry.multipart(),
            OpaqueStorageMetadata::from_owned_with_policy(
                copy_source_bytes(entry.attributes())?,
                copy_source_bytes(entry.raw_header())?,
                SourceOperationPolicy::Source,
                check,
            )?,
            payloads(packed, true)?,
            CompressionKind::raw_deflate(),
            StorageOrigin::new(
                entry.source_profile().clone(),
                entry.provenance().try_clone_owned(check)?,
            ),
        )
        .context("replaced source entry");
    }
    StorageEntry::new(
        entry.logical_name().clone(),
        entry.logical_key().clone(),
        entry.multipart(),
        entry.opaque_metadata().clone(),
        payloads(packed, owned)?,
        CompressionKind::raw_deflate(),
        entry.origin().clone(),
    )
    .context("replaced entry")
}

/// A new entry named `key`: the template's attributes and element-header
/// prefix (its timestamps) with the new name.
pub(crate) fn new_entry(template: &StorageEntry, key: &str, packed: &[u8]) -> Result<StorageEntry> {
    entry_new(template, key, packed, false)
}

pub(crate) fn new_owned_entry(
    template: &StorageEntry,
    key: &str,
    packed: &[u8],
) -> Result<StorageEntry> {
    entry_new(template, key, packed, true)
}

fn entry_new(
    template: &StorageEntry,
    key: &str,
    packed: &[u8],
    owned: bool,
) -> Result<StorageEntry> {
    let header = template.raw_header();
    let prefix = ibcmd_v8::format15::ELEMENT_HEADER_PREFIX_SIZE.min(header.len());
    if owned {
        let content = key
            .encode_utf16()
            .count()
            .checked_mul(2)
            .and_then(|size| size.checked_add(prefix))
            .and_then(|size| size.checked_add(4))
            .ok_or(StorageBuildError::RetainedByteCountOverflow)?;
        let mut raw_header = Vec::new();
        raw_header
            .try_reserve_exact(content)
            .map_err(|error| allocation("new compiled entry header", error))?;
        raw_header.extend_from_slice(&header[..prefix]);
        for unit in key.encode_utf16() {
            raw_header.extend_from_slice(&unit.to_le_bytes());
        }
        raw_header.extend_from_slice(&[0; 4]);
        let mut provenance = String::new();
        let origin_size = "cf-load:"
            .len()
            .checked_add(key.len())
            .ok_or(StorageBuildError::RetainedByteCountOverflow)?;
        provenance
            .try_reserve_exact(origin_size)
            .map_err(|error| allocation("new compiled entry provenance", error))?;
        provenance.push_str("cf-load:");
        provenance.push_str(key);
        let policy = SourceOperationPolicy::Source;
        let check = &mut super::source_policy_check;
        return StorageEntry::new(
            StorageName::new_with_policy(key, policy, check)?,
            StorageKey::new_with_policy(key, policy, check)?,
            MultipartIdentity::single(),
            OpaqueStorageMetadata::from_owned_with_policy(
                copy_source_bytes(template.attributes())?,
                raw_header,
                policy,
                check,
            )?,
            payloads(packed, true)?,
            CompressionKind::raw_deflate(),
            StorageOrigin::new(
                template.source_profile().clone(),
                StorageProvenance::from_owned_with_policy(provenance, policy, check)?,
            ),
        )
        .context("new source entry");
    }
    let mut raw_header = header[..prefix].to_vec();
    raw_header.extend(key.encode_utf16().flat_map(u16::to_le_bytes));
    raw_header.extend_from_slice(&[0; 4]);
    StorageEntry::new(
        StorageName::new(key).context("new entry name")?,
        StorageKey::new(key).context("new entry key")?,
        MultipartIdentity::single(),
        OpaqueStorageMetadata::new(template.attributes().to_vec(), raw_header)
            .context("new entry metadata")?,
        payloads(packed, owned)?,
        CompressionKind::raw_deflate(),
        StorageOrigin::new(
            template.source_profile().clone(),
            StorageProvenance::new(&format!("cf-load:{key}")).context("new entry provenance")?,
        ),
    )
    .context("new entry")
}

#[cfg(test)]
mod source_configinfo_tests {
    use super::*;
    use crate::mssql_extension_stage::{
        ConfigInfoIdentity, ExtensionStageRow, generate_container_configinfo_manifest,
        validate_configinfo_manifest_for_admission,
    };

    const ROOT: &str = "a1000000-0000-0000-0000-000000000001";
    const OBJECT: &str = "a1000000-0000-0000-0000-000000000002";
    const BODY: &str = "a1000000-0000-0000-0000-000000000002.0";
    const RETAINED: &str = "a1000000-0000-0000-0000-000000000003";
    const ADDED: &str = "a1000000-0000-0000-0000-000000000004";

    fn packed(bytes: &[u8]) -> Vec<u8> {
        crate::module_blob::deflate_raw(bytes).unwrap()
    }

    fn fixture(format: u32, root: &str) -> (String, BTreeMap<String, Vec<u8>>) {
        let mut rows = [root, OBJECT, BODY, RETAINED]
            .into_iter()
            .map(|key| (key.to_owned(), packed(key.as_bytes())))
            .collect::<BTreeMap<_, _>>();
        let identity = ConfigInfoIdentity {
            storage_format: format,
            configuration_id: uuid::Uuid::parse_str(root).unwrap(),
            // Larger than the old bounded 64 KiB descriptor limit.
            descriptor: vec![17; 64 * 1024 + 1],
        };
        let content = rows
            .iter()
            .map(|(key, blob)| ExtensionStageRow::new(key.clone(), blob.clone()))
            .collect::<Vec<_>>();
        let text =
            String::from_utf8(generate_container_configinfo_manifest(&identity, &content).unwrap())
                .unwrap();
        // The typed grammar admits whitespace; the non-mapping spelling is
        // not ours to regenerate, even when the manifest's digests change.
        let text = text.replace(",\r\n", ", \t ") + "\r\n";
        rows.insert("configinfo".into(), packed(text.as_bytes()));
        (text, rows)
    }

    fn rewrite(
        base: &BTreeMap<String, Vec<u8>>,
        edits: &BTreeMap<String, Vec<u8>>,
        dropped: &BTreeSet<String>,
    ) -> Result<Vec<u8>> {
        rewrite_source_configinfo(
            base.iter()
                .map(|(name, bytes)| (name.as_str(), bytes.as_slice())),
            edits,
            dropped,
        )
    }

    #[test]
    fn source_configinfo_preserves_opaque_spelling_and_exact_mapping_on_both_profiles() {
        use sha1::{Digest, Sha1};
        for format in [80_327, 80_501, 80_321] {
            let (text, base) = fixture(format, ROOT);
            let empty = BTreeSet::new();
            assert_eq!(
                rewrite(&base, &BTreeMap::new(), &empty).unwrap(),
                base["configinfo"]
            );
            let changed = packed(b"changed root");
            let added = packed(b"added object");
            let edits = BTreeMap::from([
                (ROOT.into(), changed.clone()),
                (ADDED.into(), added.clone()),
            ]);
            let dropped = BTreeSet::from([OBJECT.into()]);
            let result = rewrite(&base, &edits, &dropped).unwrap();
            let plain = super::super::source_overlay::unpack(&result, &mut || Ok(())).unwrap();
            let actual = String::from_utf8(plain.clone()).unwrap();
            let before_mapping = text.rfind("{4,").unwrap();
            assert!(actual.starts_with(&text[..before_mapping]));
            assert!(actual.ends_with("\r\n"));
            let previous =
                validate_configinfo_manifest_for_admission(text.as_bytes(), &mut || Ok(()))
                    .unwrap();
            let current =
                validate_configinfo_manifest_for_admission(&plain, &mut || Ok(())).unwrap();
            assert_eq!(current.identity, previous.identity);
            let expected = [
                (ROOT, changed.as_slice()),
                (RETAINED, &base[RETAINED]),
                (ADDED, added.as_slice()),
            ]
            .into_iter()
            .map(|(name, bytes)| (name.to_owned(), <[u8; 20]>::from(Sha1::digest(bytes))))
            .collect::<Vec<_>>();
            let actual = current
                .entries
                .into_iter()
                .map(|entry| (entry.logical_name, entry.packed_sha1))
                .collect::<Vec<_>>();
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn source_configinfo_refuses_incomplete_base_and_ambiguous_or_invalid_edits() {
        let (_, base) = fixture(80_501, ROOT);
        let empty = BTreeSet::new();
        let no_edits = BTreeMap::new();
        for key in ["configinfo", ROOT, BODY] {
            let mut missing = base.clone();
            missing.remove(key);
            assert!(rewrite(&missing, &no_edits, &empty).is_err());
        }
        let mut extra = base.clone();
        extra.insert(ADDED.into(), packed(b"unmapped row"));
        assert!(rewrite(&extra, &no_edits, &empty).is_err());
        let mut wrong = base.clone();
        wrong.insert(RETAINED.into(), packed(b"wrong digest"));
        assert!(rewrite(&wrong, &no_edits, &empty).is_err());
        let repeated = base
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
            .chain(std::iter::once((ROOT, base[ROOT].as_slice())));
        assert!(rewrite_source_configinfo(repeated, &no_edits, &empty).is_err());
        for key in ["configinfo", "root", "version", "versions"] {
            let edits = BTreeMap::from([(key.to_owned(), packed(b"forged service row"))]);
            assert!(rewrite(&base, &edits, &empty).is_err());
        }
        for gone in ["configinfo", ROOT] {
            assert!(rewrite(&base, &no_edits, &BTreeSet::from([gone.into()])).is_err());
        }
        let body_edit = BTreeMap::from([(BODY.into(), packed(b"body edit"))]);
        assert!(rewrite(&base, &body_edit, &BTreeSet::from([OBJECT.into()])).is_err());
        let invalid = BTreeMap::from([(ADDED.into(), Vec::new())]);
        assert!(rewrite(&base, &invalid, &empty).is_err());
        let (_, nil_root) = fixture(80_501, "00000000-0000-0000-0000-000000000000");
        assert!(rewrite(&nil_root, &no_edits, &empty).is_err());
    }

    #[test]
    fn source_manifest_dispatch_rejects_mixed_and_aliased_service_inventory() {
        assert!(source_cfe_inventory(["configinfo", ROOT, OBJECT]).unwrap());
        assert!(!source_cfe_inventory(["root", "version", "versions", ROOT]).unwrap());
        for service in ["root", "version", "versions"] {
            assert!(source_cfe_inventory(["configinfo", service, ROOT]).is_err());
            assert!(source_cfe_inventory(["configinfo", service, ROOT, "versions"]).is_err());
        }
        for alias in ["CONFIGINFO", "version ", "ROOT", "versions "] {
            assert!(source_cfe_inventory([alias, ROOT]).is_err());
        }
    }

    #[test]
    fn source_manifest_span_can_cancel_inside_large_identity_and_suffix() {
        use std::cell::Cell;
        let (text, _) = fixture(80_327, ROOT);
        let start = text.rfind("{4,").unwrap();
        let normal_polls = Cell::new(0usize);
        let span = source_manifest_mapping_span(text.as_bytes(), &mut || {
            normal_polls.set(normal_polls.get() + 1);
            Ok(())
        })
        .unwrap();
        assert_eq!(span, start..text.len() - 2);
        assert!(normal_polls.get() > 4);
        for (input, cancel_at) in [
            (text.clone(), 4),
            (text + &" ".repeat(128 * 1024), normal_polls.get() + 2),
        ] {
            let polls = Cell::new(0usize);
            let error = source_manifest_mapping_span(input.as_bytes(), &mut || {
                let count = polls.get() + 1;
                polls.set(count);
                if count == cancel_at {
                    Err(StorageBuildError::Interrupted(
                        "test scanner cancellation".into(),
                    ))
                } else {
                    Ok(())
                }
            })
            .unwrap_err();
            assert_eq!(polls.get(), cancel_at);
            assert!(error.to_string().contains("test scanner cancellation"));
        }
    }
}
