//! Whole-tree load of a configuration extension.
//!
//! The extension's active image is exported (the export equals the platform's
//! `config export --extension`, measured on the four БСП extensions), the tree
//! the user hands in is compared with that export file by file, and only the
//! objects a changed file belongs to are compiled -- against the active rows,
//! by the same offline staging compiler `cf load` uses for `.cfe` containers
//! (`crate::load::compiled::compile_edit`). The proposed image is exported
//! again and must equal the tree, `ConfigDumpInfo.xml` aside: an edit the
//! compiler does not write faithfully is refused by name and nothing is staged.
//!
//! The ordinary route admits nonstructural changes. The schema-planned route
//! can compile structural changes as a proposal, but its caller must prove the
//! physical transition before staging or publishing any row.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail, ensure};
use ibcmd_core::limits::ResourceLimits;
use ibcmd_core::storage::{StorageEntry, StorageImage};

use crate::legacy_version::InfobaseConfigSourceVersion;
use crate::load::compiled::{
    compile_edit_with_base_references, is_dropped, new_entry, with_payload,
};
use crate::load::{TreeDiff, keys_by_output, relative_files};
use crate::metadata_model::xml::{Element, MetadataXml};
use crate::mssql_extension_restructure::{
    boolean_register_update, encode_register, resource_defaults, verify_register_export,
};
use crate::mssql_extension_stage::ExtensionStageRow;
use crate::sql::SqlExec;

const CONFIG_DUMP_INFO: &str = "ConfigDumpInfo.xml";

/// Families whose objects own no database table -- (source directory, the tag
/// of the root's `<ChildObjects>` line) -- so a change of the descriptor
/// itself, or an object of the family coming or going, restructures nothing
/// (`Forms/` and `Templates/` of an object are nested and always allowed to
/// change in place).
const TABLELESS_FAMILIES: &[(&str, &str)] = &[
    ("CommonForms", "CommonForm"),
    ("DataProcessors", "DataProcessor"),
    ("Reports", "Report"),
    ("HTTPServices", "HTTPService"),
    ("Subsystems", "Subsystem"),
    ("CommonModules", "CommonModule"),
    ("CommonPictures", "CommonPicture"),
    ("CommonTemplates", "CommonTemplate"),
    ("Roles", "Role"),
];

/// What a whole-tree load proposes.
#[derive(Debug)]
pub(crate) struct TreeEdit {
    /// The complete content rows of the proposed image (no `configinfo`).
    pub rows: Vec<ExtensionStageRow>,
    /// The files of the tree that differ from the active image's export.
    pub changed_files: Vec<String>,
    /// The objects compiled, as source prefixes.
    pub compiled_objects: Vec<String>,
    /// The rows that replace or add an active row.
    pub replaced_rows: usize,
}

#[derive(Debug, Default)]
pub(crate) struct TreeCompilation {
    pub edit: Option<TreeEdit>,
    pub warnings: Vec<String>,
}

/// A directory removed when dropped, on a panic too.
struct Scratch(PathBuf, std::cell::Cell<bool>);

impl Scratch {
    fn new(tag: &str) -> Self {
        Self(
            std::env::temp_dir().join(format!(
                "ibcmd-extload-{tag}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or_default()
            )),
            std::cell::Cell::new(false),
        )
    }

    /// Lab aid: `IBCMD_RS_EXTLOAD_KEEP=1` leaves the directory for a look.
    fn keep_if_asked(&self) -> bool {
        let keep = std::env::var_os("IBCMD_RS_EXTLOAD_KEEP").is_some();
        self.1.set(keep);
        keep
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if !self.1.get() {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// Compiles the difference between `input_dir` and the export of `active`;
/// `None` when the tree is the export. With `prefixes` (source paths: an object
/// as `Catalogs/К`, a file) only the files under them are taken, and every
/// other file of the proposal stays the active image's.
///
/// One extension per process: the offline staging compiler reads its base rows
/// from a process-wide table.
///
/// Compiles a proposed schema update without authorising publication. The
/// caller must prove it nonstructural or validate its physical schema plan
/// before staging or activating any row.
pub(crate) fn compile_tree_edit_for_restructure(
    sql: &SqlExec,
    database: &str,
    source_version: InfobaseConfigSourceVersion,
    input_dir: &Path,
    active: &StorageImage,
    prefixes: &[String],
) -> Result<TreeCompilation> {
    let base_export = Scratch::new("base");
    let report = crate::mssql_dump::extension::export_extension_image_to_source(
        active,
        &base_export.0,
        source_version,
        Some(crate::mssql_dump::extension::base_index_provider(
            sql,
            database,
            source_version,
        )),
    )
    .context("failed to export the active extension image for comparison")?;
    if report.storage.failed > 0 || report.storage.opaque > 0 {
        bail!(
            "the export of the active image has {} failed and {} opaque rows, so the tree cannot \
             be compared with it; nothing can be loaded whole",
            report.storage.failed,
            report.storage.opaque
        );
    }
    let main = crate::mssql_dump::extension::base_index_provider(sql, database, source_version)();
    compile_tree_edit_from_export(
        input_dir,
        active,
        prefixes,
        &base_export.0,
        keys_by_output(&report),
        main.as_ref().map(|index| (index, source_version)),
        |image, expected| {
            verify_export(
                image,
                expected,
                source_version,
                Some(crate::mssql_dump::extension::base_index_provider(
                    sql,
                    database,
                    source_version,
                )),
                main.as_ref(),
            )
        },
    )
}

fn compile_tree_edit_from_export(
    input_dir: &Path,
    active: &StorageImage,
    prefixes: &[String],
    base_export: &Path,
    mut keys: BTreeMap<String, String>,
    context: Option<(
        &crate::mssql_dump::extension::ResolvedIndexes,
        InfobaseConfigSourceVersion,
    )>,
    verify: impl FnOnce(&StorageImage, &Expected<'_>) -> Result<Vec<String>>,
) -> Result<TreeCompilation> {
    let mut full_diff = diff_trees_normalized(base_export, input_dir)?;
    let compile_context = context.map(|(main, version)| {
        let mut ctx = crate::load::ExtensionCompileContext::new(main);
        full_diff.omit_restored_register_types(base_export, input_dir, &mut ctx, version);
        ctx
    });
    let (mut diff, prefixes) = select_diff_for_prefixes(full_diff, prefixes, input_dir);
    let hidden = crate::load::hidden_form_rows(
        &keys,
        active
            .entries()
            .iter()
            .map(|entry| (entry.logical_key().as_str(), entry.packed_payload())),
        true,
        |path| prefixes.is_empty() || under_prefixes(path, &prefixes),
    )?;
    let mut forms = crate::load::include_hidden_forms(input_dir, &mut diff, hidden)?;
    // Every proposal goes through verify_export with the extension's names.
    forms.staged_readback = Some(Default::default());
    add_side_file_keys(
        &mut keys,
        diff.changed.iter().chain(&diff.added).chain(&diff.removed),
    );
    if diff.changed.is_empty() && diff.added.is_empty() && diff.removed.is_empty() {
        return Ok(TreeCompilation::default());
    }
    let root_edit = compilation_root_edit(base_export, input_dir, &diff, &prefixes)?;
    let default_roles_uuids = match &root_edit.default_roles {
        Some(roles_edit) => Some(resolve_default_role_uuids(
            input_dir,
            &root_edit,
            roles_edit.new.as_deref(),
        )?),
        None => None,
    };
    let version_edit = root_edit.version.clone();
    let root_patched = root_edit.has_property_edits();
    let mut expected = Expected {
        tree: input_dir,
        active_export: base_export,
        prefixes: &prefixes,
        stored_forms: BTreeMap::new(),
        preserved_common_forms: BTreeMap::new(),
        register_updates: BTreeMap::new(),
    };
    expected.preserved_common_forms = expected.common_form_states_to_preserve(&diff);
    for path in &diff.changed {
        if let Some(update) = RegisterUpdate::read(base_export, input_dir, path)? {
            expected.register_updates.insert(path.clone(), update);
        }
    }

    let base_rows = active
        .entries()
        .iter()
        .map(|entry| {
            (
                entry.logical_key().as_str().to_owned(),
                entry.packed_payload().to_vec(),
            )
        })
        .collect::<HashMap<_, _>>();
    // The generic configuration patcher edits its header, not Version or
    // adopted DefaultRoles. Keep the root out of that compile and patch only
    // its evidenced fields.
    let compile_diff = TreeDiff {
        changed: diff
            .changed
            .iter()
            .filter(|path| {
                (!root_patched || path.as_str() != "Configuration.xml")
                    && !expected.preserved_common_forms.contains_key(*path)
                    && !expected.register_updates.contains_key(*path)
            })
            .cloned()
            .collect(),
        added: diff.added.clone(),
        removed: diff.removed.clone(),
    };
    let root_base = if root_patched {
        let key = keys
            .get("Configuration.xml")
            .context("the active export does not name the root row")?;
        let packed = base_rows
            .get(key)
            .context("the active image has no root row")?;
        // Keep the base only as a fallback. Added child descriptors cause
        // compile_edit to rewrite the root's collections; root property edits
        // must be applied to that result rather than replacing it with the old root.
        Some((key.clone(), packed.clone()))
    } else {
        None
    };
    let mut edit = compile_edit_with_base_references(
        input_dir,
        base_rows,
        &compile_diff,
        &keys,
        compile_context,
        &forms,
    )
    .map_err(|error| {
        let text = error.to_string();
        if text.contains("has already run in this process") {
            anyhow!(
                "the staging compiler reads its base rows from a process-wide table, so one \
                     process compiles one extension's tree; load each changed extension with its \
                     own --extension"
            )
        } else {
            anyhow!("{text}")
        }
    })
    .context("failed to compile the changed objects")?;
    if !expected.register_updates.is_empty() {
        let mut descriptors = crate::metadata_model::DescriptorContext::new(input_dir, "2.20")?;
        if let Some((main, _)) = context {
            crate::extension::base_context::install_descriptor(&mut descriptors, main)?;
        }
        for (path, update) in &expected.register_updates {
            let key = keys.get(path).context("register has no active row")?;
            ensure!(
                update.old.attr("uuid") == Some(key),
                "register identity differs from its active row"
            );
            let stored = active
                .entries()
                .iter()
                .find(|e| e.logical_key().as_str() == key)
                .context("missing active register row")?;
            // XML omits dormant settings on a nonperiodical register.
            // Refuse a rebuild that would silently replace their values.
            let old = encode_register(&base_export.join(path), &update.old, &descriptors)?;
            verify_register_preimage(stored.packed_payload(), &old)?;
            let row = encode_register(&input_dir.join(path), &update.new, &descriptors)?;
            edit.rows
                .insert(key.clone(), crate::module_blob::deflate_raw(&row)?);
            edit.prefixes
                .insert(path.trim_end_matches(".xml").to_owned());
        }
    }
    if let Some((key, base)) = root_base {
        let mut packed = edit.rows.get(&key).cloned().unwrap_or(base);
        if let Some((old, new)) = &version_edit {
            packed = patch_root_version(&packed, &key, old, new)?;
        }
        if let Some(new_roles) = &default_roles_uuids {
            packed = patch_root_default_roles(&packed, &key, new_roles.as_deref())?;
        }
        if root_edit.has_text_property_edits() {
            packed = patch_root_text_properties(&packed, &key, &root_edit)?;
        }
        edit.rows.insert(key, packed);
        edit.prefixes.insert("Configuration.xml".to_owned());
    }

    let image = proposed_image(active, &edit.rows, &edit.dropped)?;
    expected.stored_forms = forms.take_staged_readback();
    let mut warnings = verify(&image, &expected)?;
    crate::mssql::merge_form_warnings(&mut warnings, edit.warnings);
    if edit.rows.is_empty() && edit.dropped.is_empty() {
        return Ok(TreeCompilation {
            edit: None,
            warnings,
        });
    }

    let rows = image
        .entries()
        .iter()
        .map(|entry| {
            ExtensionStageRow::new(
                entry.logical_key().as_str(),
                entry.packed_payload().to_vec(),
            )
        })
        .collect::<Vec<_>>();
    let mut changed_files = diff
        .changed
        .iter()
        .chain(&diff.added)
        .chain(&diff.removed)
        .filter(|path| !edit.retained.contains(*path))
        .cloned()
        .collect::<Vec<_>>();
    changed_files.sort();
    Ok(TreeCompilation {
        edit: Some(TreeEdit {
            rows,
            changed_files,
            compiled_objects: edit.prefixes.into_iter().collect(),
            replaced_rows: edit.rows.len(),
        }),
        warnings,
    })
}

/// A module's text as the platform stores it: no byte order mark of its own
/// (the export writes one) and CRLF line ends. An editor may save either
/// differently, and the load stores what the platform stores.
fn module_text_normalized(bytes: &[u8]) -> Vec<u8> {
    let body = bytes.strip_prefix(&[0xef, 0xbb, 0xbf][..]).unwrap_or(bytes);
    let mut out = Vec::with_capacity(body.len() + body.len() / 32);
    for (index, &byte) in body.iter().enumerate() {
        if byte == b'\n' && (index == 0 || body[index - 1] != b'\r') {
            out.push(b'\r');
        }
        out.push(byte);
    }
    out
}

/// Judge a complete externally staged image as well: an activation must not
/// publish a native schema edit merely because its CAS graph hashes correctly.
pub(crate) fn require_nonstructural_stage(
    sql: &SqlExec,
    database: &str,
    version: InfobaseConfigSourceVersion,
    active: &StorageImage,
    stage: &crate::mssql_extension_stage::ExtensionStagePlan,
) -> Result<()> {
    let proposed = stage_image(active, stage)?;
    let base = Scratch::new("activation-base");
    let next = Scratch::new("activation-next");
    for (image, dir) in [(active, &base.0), (&proposed, &next.0)] {
        let report = crate::mssql_dump::extension::export_extension_image_to_source(
            image,
            dir,
            version,
            Some(crate::mssql_dump::extension::base_index_provider(
                sql, database, version,
            )),
        )?;
        if report.storage.failed > 0 || report.storage.opaque > 0 {
            bail!(
                "cannot prove extension stage schema safety: incomplete source export; nothing was published"
            );
        }
    }
    require_nonstructural_source_transition(&base.0, &next.0)
}

/// The same pure source proof used by activation after its complete exports.
pub(crate) fn require_nonstructural_source_transition(base: &Path, next: &Path) -> Result<()> {
    let diff = diff_trees_normalized(base, next)?;
    let old = std::fs::read_to_string(base.join("Configuration.xml"))?;
    let new = std::fs::read_to_string(next.join("Configuration.xml"))?;
    let root_edit = root_policy(&old, &new, false).map_err(|paths| anyhow!(
        "extension stage requires an unmodeled schema transition, nothing was published: Configuration.xml ({})", paths.join(", ")
    ))?;
    validate_root_membership(base, next, &diff, &root_edit)?;
    let refused = structural_refusals(&diff, true);
    if !refused.is_empty() {
        bail!(
            "extension stage requires an unmodeled schema transition, nothing was published: {}",
            list_paths(&refused)
        );
    }
    Ok(())
}

fn reference_path(reference: &ibcmd_xml::extension_root::RootChildReference) -> Option<String> {
    crate::mssql_dump::root_family_folder(&reference.kind)
        .map(|folder| format!("{folder}/{}.xml", reference.name))
}
fn descriptor_identity(
    root: &Path,
    path: &str,
    reference: &ibcmd_xml::extension_root::RootChildReference,
) -> Result<uuid::Uuid> {
    use ibcmd_xml::{AttributeKind, XmlNode, XmlReader};
    let xml = XmlReader::from_slice(&std::fs::read(root.join(path)).with_context(|| {
        format!(
            "root reference {}.{} lacks descriptor {path}",
            reference.kind, reference.name
        )
    })?)?;
    fn children(element: &ibcmd_xml::XmlElement) -> Vec<&ibcmd_xml::XmlElement> {
        element
            .children()
            .iter()
            .filter_map(|node| {
                if let XmlNode::Element(element) = node {
                    Some(element)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
    }
    let objects = children(xml.root());
    let [object] = objects.as_slice() else {
        bail!("descriptor {path} has no unique metadata object");
    };
    if xml.root().name().raw() != "MetaDataObject" || object.name().raw() != reference.kind {
        bail!(
            "descriptor {path} does not have root reference kind {}",
            reference.kind
        );
    }
    let properties = children(object)
        .into_iter()
        .filter(|e| e.name().raw() == "Properties")
        .collect::<Vec<_>>();
    let [properties] = properties.as_slice() else {
        bail!("descriptor {path} lacks unique Properties");
    };
    let names = children(properties)
        .into_iter()
        .filter(|e| e.name().raw() == "Name")
        .collect::<Vec<_>>();
    let [name] = names.as_slice() else {
        bail!("descriptor {path} lacks unique Name");
    };
    let value = name
        .children()
        .iter()
        .filter_map(|node| {
            if let XmlNode::Text(text) = node {
                Some(text.value())
            } else {
                None
            }
        })
        .collect::<String>();
    if value != reference.name
        || !name.attributes().is_empty()
        || name
            .children()
            .iter()
            .any(|n| !matches!(n, XmlNode::Text(_)))
    {
        bail!(
            "descriptor {path} does not have root reference name {}",
            reference.name
        );
    }
    let id = object
        .attributes()
        .iter()
        .find_map(|attribute| match attribute.kind() {
            AttributeKind::Ordinary(name) if name.raw() == "uuid" => Some(attribute.value()),
            _ => None,
        })
        .with_context(|| format!("descriptor {path} lacks uuid"))?;
    uuid::Uuid::parse_str(id).with_context(|| format!("descriptor {path} has invalid uuid"))
}
fn validate_root_membership(
    base: &Path,
    next: &Path,
    diff: &TreeDiff,
    edit: &ibcmd_xml::extension_root::ExtensionRootEdit,
) -> Result<()> {
    let selected = |path: &String| {
        diff.changed.contains(path) || diff.added.contains(path) || diff.removed.contains(path)
    };
    let mut retained = BTreeMap::new();
    let mut removed = BTreeMap::new();
    for child in &edit.removed_children {
        let path = reference_path(child).context("removed root reference has unknown family")?;
        if !diff.removed.contains(&path) || next.join(&path).exists() {
            bail!(
                "root removal {}.{} requires the selected removal of descriptor {path}",
                child.kind,
                child.name
            );
        }
        removed.insert(descriptor_identity(base, &path, child)?, child);
    }
    for child in &edit.retained_children {
        let Some(path) = reference_path(child) else {
            continue;
        };
        if !edit.added_children.is_empty() || selected(&path) {
            let before = descriptor_identity(base, &path, child)?;
            if selected(&path) && descriptor_identity(next, &path, child)? != before {
                bail!(
                    "retained root reference {}.{} changes descriptor uuid",
                    child.kind,
                    child.name
                );
            }
            if retained.insert(before, child).is_some() {
                bail!("retained root references share a descriptor uuid");
            }
        }
    }
    let mut added = BTreeSet::new();
    for child in &edit.added_children {
        let path = reference_path(child).context("added root reference has unknown family")?;
        if !(diff.added.contains(&path) || diff.changed.contains(&path)) {
            bail!(
                "root addition {}.{} requires descriptor {path} selected for compilation",
                child.kind,
                child.name
            );
        }
        let id = descriptor_identity(next, &path, child)?;
        if retained.contains_key(&id) || !added.insert(id) {
            bail!(
                "root addition {}.{} aliases another descriptor uuid",
                child.kind,
                child.name
            );
        }
        if removed
            .get(&id)
            .is_some_and(|before| before.kind != child.kind)
        {
            bail!(
                "root addition {}.{} reuses the identity of a different metadata kind",
                child.kind,
                child.name
            );
        }
    }
    Ok(())
}
/// A structural schema plan replaces a source refusal only after proving the
/// same root/descriptor identities as the whole-tree compiler. DATA additions
/// are admitted here; their physical effects are classified by the planner.
pub(crate) fn require_structural_root_correspondence(base: &Path, next: &Path) -> Result<()> {
    let diff = diff_trees_normalized(base, next)?;
    compilation_root_edit(base, next, &diff, &[]).map(|_| ())
}
fn compilation_root_edit(
    base: &Path,
    input: &Path,
    diff: &TreeDiff,
    prefixes: &[String],
) -> Result<ibcmd_xml::extension_root::ExtensionRootEdit> {
    let root_selected = prefixes.is_empty() || under_prefixes("Configuration.xml", prefixes);
    if !root_selected && diff.added.iter().chain(&diff.removed).any(|path| {
        let parts = path.split('/').collect::<Vec<_>>();
        matches!(parts.as_slice(), [family,file] if file.ends_with(".xml") && crate::metadata_model::index::kind_of_collection(family).is_some())
    }) {
        bail!("top-level descriptor additions/removals require selecting Configuration.xml with the descriptor");
    }
    let old = std::fs::read_to_string(base.join("Configuration.xml"))?;
    let new = std::fs::read_to_string(
        if root_selected { input } else { base }.join("Configuration.xml"),
    )?;
    let edit = root_policy(&old, &new, true).map_err(|changed| {
        anyhow!(
            "unsupported extension root transition, nothing was staged: Configuration.xml ({})",
            changed.join(", ")
        )
    })?;
    validate_root_membership(base, input, diff, &edit)?;
    Ok(edit)
}

/// Materialises the stage's content rows as an extension image. The caller
/// must first verify the stage's manifest/CAS graph; this helper intentionally
/// provides no schema-safety or publication authorisation.
pub(crate) fn stage_image(
    active: &StorageImage,
    stage: &crate::mssql_extension_stage::ExtensionStagePlan,
) -> Result<StorageImage> {
    let rows: BTreeMap<_, _> = stage
        .rows()
        .iter()
        .filter(|r| r.logical_name != "configinfo")
        .map(|r| (r.logical_name.clone(), r.binary_data.clone()))
        .collect();
    let dropped = active
        .entries()
        .iter()
        .map(|e| e.logical_key().as_str().to_owned())
        .filter(|key| !rows.contains_key(key))
        .collect();
    proposed_image(active, &rows, &dropped)
}

/// Two files of a tree are the same file: byte for byte, and a module
/// (`.bsl`) also when only its byte order mark or line ends differ.
fn same_content(path: &str, left: &[u8], right: &[u8]) -> bool {
    left == right
        || (path.ends_with(".bsl") && module_text_normalized(left) == module_text_normalized(right))
        || (path == "Configuration.xml" && ibcmd_xml::equal_ignoring_source_formatting(left, right))
        || (path.ends_with("/Ext/Form.xml")
            && ibcmd_xml::source_defaults::form_source_input_equal(left, right))
        || (path.ends_with("/Ext/Template.xml")
            && ibcmd_xml::dcs_template_source_equivalent(left, right))
        || (metadata_descriptor(path, left)
            && ibcmd_xml::source_defaults::metadata_source_input_equal(left, right))
}
fn metadata_descriptor(path: &str, bytes: &[u8]) -> bool {
    if !path.ends_with(".xml") || path.contains("/Ext/") || path.starts_with("Ext/") {
        return false;
    }
    let Ok(xml) = ibcmd_xml::XmlReader::from_slice(bytes) else {
        return false;
    };
    if xml.root().name().raw() != "MetaDataObject" {
        return false;
    }
    let objects = xml
        .root()
        .children()
        .iter()
        .filter_map(|n| {
            if let ibcmd_xml::XmlNode::Element(e) = n {
                Some(e)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    let [object] = objects.as_slice() else {
        return false;
    };
    let parts = path.split('/').collect::<Vec<_>>();
    match parts.as_slice() {
        [family, _] => crate::mssql_dump::root_family_folder(object.name().raw()) == Some(*family),
        [family, _, "Forms", _] => {
            crate::metadata_model::index::kind_of_collection(family).is_some()
                && object.name().raw() == "Form"
        }
        [family, _, "Templates", _] => {
            crate::metadata_model::index::kind_of_collection(family).is_some()
                && object.name().raw() == "Template"
        }
        _ => false,
    }
}

/// `diff_trees` for a tree an editor may have saved: `ConfigDumpInfo.xml` is
/// derived and left out, and a module counts as changed only by its text.
pub(crate) fn diff_trees_normalized(base: &Path, edited: &Path) -> Result<TreeDiff> {
    diff_trees_by(base, edited, |path, stored, input| {
        if path.ends_with("/Ext/Form.xml") {
            stored == input || ibcmd_xml::source_defaults::form_edit_equal(stored, input)
        } else {
            same_content(path, stored, input)
        }
    })
}

/// Only readback can project the changes import makes to table command bars.
pub(crate) fn diff_exported_tree(expected: &Path, actual: &Path) -> Result<TreeDiff> {
    diff_trees_by(expected, actual, same_content)
}

fn diff_trees_by(
    base: &Path,
    edited: &Path,
    equal: impl Fn(&str, &[u8], &[u8]) -> bool,
) -> Result<TreeDiff> {
    let (a, b) = (relative_files(base)?, relative_files(edited)?);
    let mut diff = TreeDiff::default();
    for path in a.intersection(&b) {
        if path == CONFIG_DUMP_INFO {
            continue;
        }
        let (x, y) = (
            std::fs::read(base.join(path))?,
            std::fs::read(edited.join(path))?,
        );
        if !equal(path, &x, &y) {
            diff.changed.push(path.clone());
        }
    }
    diff.added = b
        .difference(&a)
        .filter(|path| path.as_str() != CONFIG_DUMP_INFO)
        .cloned()
        .collect();
    diff.removed = a
        .difference(&b)
        .filter(|path| path.as_str() != CONFIG_DUMP_INFO)
        .cloned()
        .collect();
    Ok(diff)
}

/// The export report names the file an entry is written as, not the files it
/// is unpacked into: the pages of a help (`Ext/Help/ru.html`) and the picture
/// data (`Ext/Picture/Picture.png`) are written beside the `Ext/Help.xml` and
/// `Ext/Picture.xml` of the entry that holds them. A file `<dir>/Ext/<Name>/...`
/// with no entry of its own belongs to the entry of `<dir>/Ext/<Name>.xml`.
fn add_side_file_keys<'a>(
    keys: &mut BTreeMap<String, String>,
    paths: impl Iterator<Item = &'a String>,
) {
    for path in paths {
        if keys.contains_key(path) {
            continue;
        }
        let segments = path.split('/').collect::<Vec<_>>();
        // `<...>/Ext/<Name>/<file>`, at any depth of nested directories.
        let Some(ext_at) = segments.iter().rposition(|segment| *segment == "Ext") else {
            continue;
        };
        if segments.len() < ext_at + 3 {
            continue;
        }
        let owner = format!(
            "{}/{}.xml",
            segments[..=ext_at].join("/"),
            segments[ext_at + 1]
        );
        if let Some(key) = keys.get(&owner).cloned() {
            keys.insert(path.clone(), key);
        }
    }
}

/// The active entries in their order with `rows` put in (replaced where the
/// image has the key, appended where it has not) and the `dropped` keys and
/// their bodies left out.
fn proposed_image(
    active: &StorageImage,
    rows: &BTreeMap<String, Vec<u8>>,
    dropped: &BTreeSet<String>,
) -> Result<StorageImage> {
    let base = active.entries();
    let mut entries: Vec<StorageEntry> = Vec::with_capacity(base.len() + rows.len());
    let mut placed = BTreeSet::new();
    for entry in base {
        let key = entry.logical_key().as_str();
        if is_dropped(dropped, key) {
            continue;
        }
        match rows.get(key) {
            Some(packed) => {
                entries.push(with_payload(entry, packed)?);
                placed.insert(key.to_owned());
            }
            None => entries.push(entry.clone()),
        }
    }
    let template = base
        .first()
        .context("the active image has no entries to take an element header from")?;
    for (key, packed) in rows {
        if !placed.contains(key) && !is_dropped(dropped, key) {
            entries.push(new_entry(template, key, packed)?);
        }
    }
    let total = entries
        .iter()
        .map(|entry| entry.packed_payload().len() as u64)
        .sum::<u64>();
    StorageImage::with_retained_byte_limit(
        entries,
        ResourceLimits::for_input_bytes(total).max_retained_bytes_usize(),
    )
    .context("the proposed extension image is not valid")
}

/// What the proposed image must export to: the tree, and -- for a load
/// restricted to `prefixes` -- the active image's own export outside them.
struct Expected<'a> {
    tree: &'a Path,
    active_export: &'a Path,
    prefixes: &'a [String],
    stored_forms: BTreeMap<String, String>,
    preserved_common_forms: BTreeMap<String, String>,
    register_updates: BTreeMap<String, RegisterUpdate>,
}

// Only a proven single addition may use omitted field defaults. Native
// readback groups resources before dimensions and emits the full properties.
struct RegisterUpdate {
    old: Element,
    new: Element,
    resource: String,
}

fn verify_register_preimage(packed: &[u8], expected: &[u8]) -> Result<()> {
    use ibcmd_cf::payload::{PayloadDecoder, PayloadEncoding};
    use ibcmd_core::{limits::ResourceLimits, source_policy::SourceOperationPolicy};
    PayloadDecoder::with_policy(ResourceLimits::default(), SourceOperationPolicy::Source)
        .verify_exact_with_check(
            PayloadEncoding::RawDeflate,
            packed,
            expected,
            &mut || Ok(()),
        )
        .context("active register storage differs from its complete XML projection")
}

impl RegisterUpdate {
    fn read(base: &Path, edited: &Path, path: &str) -> Result<Option<Self>> {
        if !path
            .strip_prefix("InformationRegisters/")
            .is_some_and(|file| !file.contains('/') && file.ends_with(".xml"))
        {
            return Ok(None);
        }
        let before = MetadataXml::parse(&std::fs::read(base.join(path))?)?;
        let after = MetadataXml::parse(&std::fs::read(edited.join(path))?)?;
        if before.version() != Some("2.20") || after.version() != before.version() {
            return Ok(None);
        }
        let old = before.object()?;
        let mut new = after.object()?.clone();
        let Ok(resource) = boolean_register_update(old, &new) else {
            return Ok(None);
        };
        crate::mssql_extension_restructure::verify_register_envelope(&before, &after, path)?;
        resource_defaults(&mut new, &resource)?;
        Ok(Some(Self {
            old: old.clone(),
            new,
            resource,
        }))
    }
}

impl Expected<'_> {
    fn submitted(&self, path: &str) -> bool {
        self.prefixes.is_empty() || under_prefixes(path, self.prefixes)
    }

    /// The directory holding the expected file of `path`.
    fn root_of(&self, path: &str) -> &Path {
        if self.submitted(path) {
            self.tree
        } else {
            self.active_export
        }
    }

    fn common_form_states_to_preserve(&self, diff: &TreeDiff) -> BTreeMap<String, String> {
        // Keep the active descriptor row itself when the source supplies a
        // missing body and omits only the existing Form block state.
        diff.changed
            .iter()
            .filter_map(|path| {
                let object = path.strip_prefix("CommonForms/")?.strip_suffix(".xml")?;
                if object.contains('/') {
                    return None;
                }
                let form = format!("CommonForms/{object}/Ext/Form.xml");
                let ordinary = format!("CommonForms/{object}/Ext/Form.bin");
                if !diff.added.contains(&form)
                    || self.active_export.join(ordinary).try_exists().ok()?
                {
                    return None;
                }
                let source = std::fs::read(self.tree.join(path)).ok()?;
                let active = std::fs::read(self.active_export.join(path)).ok()?;
                crate::extension::build::source_equivalence::common_form_state_preserved(
                    &source, &active, &active,
                )
                .then(|| (path.clone(), form))
            })
            .collect()
    }

    fn preserves_common_form_state(
        &self,
        path: &str,
        source: &[u8],
        exported: &[u8],
        proposed_files: &BTreeSet<String>,
    ) -> bool {
        let Some(form) = self.preserved_common_forms.get(path) else {
            return false;
        };
        // The body participates in the same full readback proof.
        proposed_files.contains(form)
            && std::fs::read(self.active_export.join(path)).is_ok_and(|active| {
                crate::extension::build::source_equivalence::common_form_state_preserved(
                    source, exported, &active,
                )
            })
    }
}

fn nested_parent_descriptor(path: &str) -> Option<String> {
    if !path.ends_with(".xml")
        || path.starts_with("Ext/")
        || path.contains("/Ext/")
        || path == CONFIG_DUMP_INFO
        || path == "Configuration.xml"
    {
        return None;
    }
    let segments = path.split('/').collect::<Vec<_>>();
    if segments.len() <= 2 {
        return None;
    }
    Some(format!("{}.xml", segments[..segments.len() - 2].join("/")))
}

/// Filters `full_diff` to `prefixes`, automatically widening to include the
/// exact parent descriptor XML file whenever a nested descriptor (such as an
/// owned form or template) is added or removed under a narrower prefix.
/// Otherwise the parent's child-UUID list would remain stale and the child
/// would re-export as an unowned `CommonForms/...` entry.
fn select_diff_for_prefixes(
    full_diff: TreeDiff,
    prefixes: &[String],
    input_dir: &Path,
) -> (TreeDiff, Vec<String>) {
    let mut normalized = prefixes
        .iter()
        .map(|prefix| prefix.trim_matches('/').replace('\\', "/"))
        .collect::<Vec<_>>();
    if normalized.is_empty() {
        return (full_diff, normalized);
    }
    let mut selected = TreeDiff {
        changed: full_diff
            .changed
            .iter()
            .filter(|path| under_prefixes(path, &normalized))
            .cloned()
            .collect(),
        added: full_diff
            .added
            .iter()
            .filter(|path| under_prefixes(path, &normalized))
            .cloned()
            .collect(),
        removed: full_diff
            .removed
            .iter()
            .filter(|path| under_prefixes(path, &normalized))
            .cloned()
            .collect(),
    };
    let mut needed_owners = BTreeSet::new();
    for path in selected.added.iter().chain(&selected.removed) {
        let mut cursor = path.as_str();
        while let Some(parent) = nested_parent_descriptor(cursor) {
            let inserted = !under_prefixes(&parent, &normalized)
                && input_dir.join(&parent).is_file()
                && needed_owners.insert(parent.clone());
            if !inserted {
                break;
            }
            cursor = needed_owners.get(&parent).expect("just inserted").as_str();
        }
    }
    if !needed_owners.is_empty() {
        normalized.extend(needed_owners.iter().cloned());
        for path in &full_diff.changed {
            if needed_owners.contains(path) && !selected.changed.contains(path) {
                selected.changed.push(path.clone());
            }
        }
        for path in &full_diff.added {
            if needed_owners.contains(path) && !selected.added.contains(path) {
                selected.added.push(path.clone());
            }
        }
    }
    (selected, normalized)
}

/// `path` is one of the `prefixes`, or a file under it (`Catalogs/К` takes
/// `Catalogs/К.xml` and `Catalogs/К/...`).
fn under_prefixes(path: &str, prefixes: &[String]) -> bool {
    prefixes.iter().any(|prefix| {
        path == prefix
            || path == format!("{prefix}.xml")
            || path
                .strip_prefix(prefix.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

/// A synthesized block state requires a matching side file in both trees.
fn descriptor_readback(
    path: &str,
    source: &[u8],
    output: &[u8],
    expected: &Expected<'_>,
    back: &BTreeSet<String>,
) -> bool {
    if matches!(
        path.rsplit('/').next(),
        Some("Help.xml" | "Picture.xml" | "Schedule.xml" | "CommandInterface.xml")
    ) && path.contains("/Ext/")
    {
        return ibcmd_xml::equal_ignoring_source_formatting(source, output);
    }
    if path.starts_with("Subsystems/") && path.contains("/Subsystems/") && !path.contains("/Ext/") {
        return ibcmd_xml::equal_ignoring_source_formatting(source, output);
    }
    if path != "Configuration.xml" && !metadata_descriptor(path, source) {
        return false;
    }
    let stem = path.trim_end_matches(".xml");
    let block = if stem.contains("/Forms/") {
        Some(("Form", "Form.xml"))
    } else if stem.starts_with("Catalogs/") || stem.starts_with("Documents/") {
        Some(("ObjectModule", "ObjectModule.bsl"))
    } else {
        None
    };
    let verified = block.and_then(|(name, file)| {
        let side = format!("{stem}/Ext/{file}");
        (back.contains(&side) && expected.root_of(&side).join(&side).is_file()).then_some(name)
    });
    ibcmd_xml::source_defaults::extension_readback_equal(source, output, verified)
}

/// Whether the exported form is the source one: as it stands, or with the
/// handler lists projected onto the shape the platform writes back (the
/// primary slot and then `After`, each with its own call type). Only the
/// source side is projected, and only after the plain comparison failed.
fn exported_form_matches(
    source: &[u8],
    output: &[u8],
    files: &Expected<'_>,
    relative: &str,
    warnings: &mut Vec<String>,
) -> bool {
    let document = relative.starts_with("Documents/");
    let active = files.active_export.join(relative);
    let generated = if files.submitted(relative) && active.try_exists().is_ok_and(|exists| !exists)
    {
        crate::extension::build::project_owned_table_bars(files.tree, relative, source)
    } else {
        None
    };
    let source = generated.as_deref().unwrap_or(source);
    let equal = |expected: &[u8]| {
        ibcmd_xml::source_defaults::extension_form_equal(expected, output, document)
            || std::fs::read(&active).is_ok_and(|active| {
                ibcmd_xml::source_defaults::extension_form_with_active_equal(
                    expected, output, document, &active,
                )
            })
    };
    equal(source)
        || (files.submitted(relative)
            && crate::extension::build::project_extension_handler_slots(
                files.tree, relative, source,
            )
            .is_some_and(|projected| {
                if !equal(&projected.xml) {
                    return false;
                }
                warnings.extend(crate::mssql::handler_warning(relative, &projected.dropped));
                true
            }))
}

/// The proposed image exported back must be the tree, file for file.
fn verify_export(
    image: &StorageImage,
    expected: &Expected<'_>,
    source_version: InfobaseConfigSourceVersion,
    base_provider: Option<crate::mssql_dump::extension::BaseIndexProvider>,
    main: Option<&crate::mssql_dump::extension::ResolvedIndexes>,
) -> Result<Vec<String>> {
    let scratch = Scratch::new("proposed");
    crate::mssql_dump::extension::export_extension_image_to_source(
        image,
        &scratch.0,
        source_version,
        base_provider,
    )
    .with_context(|| {
        let mut message = String::from("failed to export the proposed extension image");
        for (path, reason) in &expected.stored_forms {
            message.push_str(&format!("\n{path}: {reason}"));
        }
        message
    })?;
    let back = relative_files(&scratch.0)?;
    let mut paths = back.clone();
    paths.extend(relative_files(expected.tree)?);
    if !expected.prefixes.is_empty() {
        paths.extend(relative_files(expected.active_export)?);
    }
    let mut differ = Vec::new();
    let mut warnings = Vec::new();
    let mut source_context = None;
    let mut rights_source = None;
    for path in &paths {
        if path == CONFIG_DUMP_INFO {
            continue;
        }
        let want = expected.root_of(path).join(path);
        let mut detail = None;
        let same = match (want.is_file(), back.contains(path)) {
            (true, true) => {
                let left = std::fs::read(&want).context("expected file")?;
                let right = std::fs::read(scratch.0.join(path)).context("exported file")?;
                let accepted = if let Some(update) = expected.register_updates.get(path) {
                    let exported = MetadataXml::parse(&right)?;
                    verify_register_export(
                        &update.old,
                        &update.new,
                        &update.resource,
                        exported.object()?,
                    )?;
                    true
                } else if same_content(path, &left, &right)
                    || (path.ends_with("/Ext/Template.xml")
                        && ibcmd_xml::source_defaults::spreadsheet_font_scale_equal(&left, &right))
                    || crate::extension::adopted_type_witness::matches_sparse_register(
                        path,
                        &left,
                        &right,
                        main,
                        source_version,
                    )
                    || (path.ends_with("/Ext/Form.xml")
                        && exported_form_matches(&left, &right, expected, path, &mut warnings))
                    || expected.preserves_common_form_state(path, &left, &right, &back)
                    || (path.ends_with(".xml")
                        && descriptor_readback(path, &left, &right, expected, &back))
                {
                    true
                } else if path
                    .strip_prefix("Roles/")
                    .and_then(|path| path.split_once('/'))
                    .is_some_and(|(_, body)| body == "Ext/Rights.xml")
                {
                    if rights_source.is_none() {
                        let mut source = crate::module_blob::MetadataSourceContext::new(
                            expected.tree.to_path_buf(),
                        );
                        if let Some(main) = main {
                            crate::extension::base_context::install_source(&mut source, main)?;
                        }
                        rights_source = Some(source);
                    }
                    crate::compiler::bodies::role_rights_writer::source_input_matches(
                        &left,
                        &right,
                        rights_source.as_ref().unwrap().role_rights_source(),
                    )
                    .unwrap_or(false)
                } else if main.is_some()
                    && path.ends_with(".xml")
                    && !path.ends_with("/Ext/Form.xml")
                {
                    if source_context.is_none() {
                        source_context = Some(crate::metadata_model::DescriptorContext::new(
                            expected.tree,
                            source_version.as_str(),
                        )?);
                    }
                    let context = source_context.as_ref().expect("source context initialized");
                    crate::extension::build::source_equivalence::staged_descriptor_matches(
                        &left,
                        &right,
                        main,
                        |name| context.index.generated_types.contains_key(name),
                        &|source, output| {
                            descriptor_readback(path, source, output, expected, &back)
                        },
                    )
                } else {
                    false
                };
                if !accepted {
                    detail = Some(difference_detail(path, &left, &right));
                }
                accepted
            }
            (false, false) => true,
            // An empty form module has no text in the form record. A
            // missing form or even one authored byte must still fail.
            (true, false)
                if path.contains("/Forms/")
                    && path
                        .strip_suffix("/Form/Module.bsl")
                        .is_some_and(|stem| back.contains(&format!("{stem}/Form.xml")))
                    && std::fs::read(&want)
                        .is_ok_and(|bytes| module_text_normalized(&bytes).is_empty()) =>
            {
                true
            }
            (exists, _) => {
                detail = Some(if exists { "missing-file" } else { "extra-file" }.to_owned());
                false
            }
        };
        if !same {
            let mut detail = detail.expect("rejection has a reason");
            if let Some(reason) = expected.stored_forms.get(path) {
                detail.push_str(&format!(" -- {reason}"));
            }
            differ.push(format!("{path} [{detail}]"));
        }
    }
    if differ.is_empty() {
        return Ok(warnings);
    }
    let kept = if scratch.keep_if_asked() {
        format!(" (the export is kept in {})", scratch.0.display())
    } else {
        String::new()
    };
    bail!(
        "the proposed extension does not export back to the tree -- the compiler does not write \
         these faithfully yet, so nothing was staged ({} files):\n{}{kept}",
        differ.len(),
        list_paths(&differ)
    );
}

fn difference_detail(path: &str, left: &[u8], right: &[u8]) -> String {
    let xml = path.ends_with(".xml");
    if xml && let Some(detail) = ibcmd_xml::readback_difference(left, right) {
        return detail;
    }
    let offset = left.iter().zip(right).take_while(|(a, b)| a == b).count();
    let kind = if xml {
        "xml-lexical-or-invalid node=/"
    } else {
        "bytes"
    };
    format!("{kind} source_byte={offset}")
}

fn list_paths(paths: &[String]) -> String {
    paths.join("\n")
}

/// The changed, added or removed files a stage cannot carry: activation
/// publishes rows and restructures nothing, so an edit that changes what an
/// object's table holds (a descriptor of a family that owns one, an object or
/// a body added or removed) belongs to the platform's own load. Each is named
/// with the reason. The root is accepted only after comparing it with the
/// active export: table-less child lists, its Version, or both together.
pub(crate) fn structural_refusals(diff: &TreeDiff, root_edit_supported: bool) -> Vec<String> {
    let mut refused = Vec::new();
    let mut check = |path: &str, moved: Option<&str>| {
        if let Some(reason) = refusal(path, moved, root_edit_supported) {
            refused.push(format!("{path} ({reason})"));
        }
    };
    for path in &diff.changed {
        check(path, None);
    }
    for path in &diff.added {
        check(path, Some("added"));
    }
    for path in &diff.removed {
        check(path, Some("removed"));
    }
    refused
}

pub(crate) fn is_tableless_family(family: &str) -> bool {
    TABLELESS_FAMILIES.iter().any(|(dir, _)| *dir == family)
}

pub(crate) fn is_tableless_root_child(tag: &str) -> bool {
    TABLELESS_FAMILIES.iter().any(|(_, child)| *child == tag)
}

fn subsystem_metadata_path(mut parts: &[&str]) -> bool {
    loop {
        match parts {
            ["Subsystems", file] => return file.ends_with(".xml"),
            ["Subsystems", _, "Ext", ..] => return true,
            ["Subsystems", _, rest @ ..] if rest.first() == Some(&"Subsystems") => parts = rest,
            _ => return false,
        }
    }
}

fn refusal(path: &str, moved: Option<&str>, root_edit_supported: bool) -> Option<&'static str> {
    if path == CONFIG_DUMP_INFO {
        return None;
    }
    let segments = path.split('/').collect::<Vec<_>>();
    if subsystem_metadata_path(&segments) {
        return None;
    }
    if let Some(moved) = moved {
        // An object of a table-less family comes or goes with its descriptor
        // and its bodies (the root's child list follows, see
        // `root_children_only_change`); the module of a form is a part of the form's
        // body row.
        match segments.as_slice() {
            [family, name] if is_tableless_family(family) && name.ends_with(".xml") => {
                return None;
            }
            [family, _, "Ext", ..] if is_tableless_family(family) => return None,
            [family, _, "Forms" | "Templates", file]
                if is_tableless_family(family) && file.ends_with(".xml") =>
            {
                return None;
            }
            [family, _, "Forms" | "Templates", _, "Ext", ..] if is_tableless_family(family) => {
                return None;
            }
            [_, _, "Forms", _, "Ext", "Form", "Module.bsl"] => return None,
            _ => {}
        }
        return Some(if moved == "added" {
            "a file added: the object's structure changes"
        } else {
            "a file removed: the object's structure changes"
        });
    }
    if path == "Configuration.xml" {
        return if root_edit_supported {
            None
        } else {
            Some("the root descriptor")
        };
    }
    if path.starts_with("Ext/") {
        return if path.ends_with(".bsl") {
            None
        } else {
            Some("an asset of the root")
        };
    }
    if path.contains("/Ext/") {
        return None;
    }
    if !path.ends_with(".xml") {
        return Some("a file outside every Ext directory");
    }
    match segments.as_slice() {
        [family, _] if is_tableless_family(family) => None,
        [_, _] => Some("the descriptor of an object that may own a table"),
        [_, _, "Forms" | "Templates", _] => None,
        _ => Some("a descriptor outside the known layout"),
    }
}

/// The root descriptors differ in the `<ChildObjects>` lines of table-less
/// families and nowhere else.
#[cfg(test)]
pub(crate) fn root_children_only_change(active: &str, tree: &str) -> bool {
    root_children_change(active, tree, false)
}

fn root_policy(
    active: &str,
    tree: &str,
    all_families: bool,
) -> std::result::Result<ibcmd_xml::extension_root::ExtensionRootEdit, Vec<String>> {
    ibcmd_xml::extension_root::extension_root_edit(active.as_bytes(), tree.as_bytes(), |tag| {
        if all_families {
            crate::mssql_dump::root_family_folder(tag).is_some()
        } else {
            is_tableless_root_child(tag)
        }
    })
}
#[cfg(test)]
fn root_children_change(active: &str, tree: &str, all_families: bool) -> bool {
    root_policy(active, tree, all_families).is_ok_and(|edit| !edit.has_property_edits())
}
#[cfg(test)]
fn root_version_edit(active: &str, tree: &str) -> Option<(String, String)> {
    root_version_edit_for_policy(active, tree, false)
}
#[cfg(test)]
fn root_version_edit_for_policy(
    active: &str,
    tree: &str,
    all_families: bool,
) -> Option<(String, String)> {
    root_policy(active, tree, all_families).ok()?.version
}

/// The native 8.3.27 extension properties tuple stores Version in member15.
/// Preserve the complete root envelope and adopted header verbatim.
/// Called only after a complete active-image export validates its class
/// sequence and adopted layout; the proposed image is exported again too.
fn patch_root_version(packed: &[u8], key: &str, old: &str, new: &str) -> Result<Vec<u8>> {
    if old == new
        || old.split('.').count() != new.split('.').count()
        || [old, new].iter().any(|value| {
            value.split('.').count() < 2
                || value
                    .split('.')
                    .any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
        })
    {
        bail!("unsupported extension Version format change");
    }
    let (mut text, version) = root_version_range(packed, key)?;
    if text[version.clone()] != format!("\"{old}\"") {
        bail!("extension root Version differs from the active source");
    }
    text.replace_range(version, &format!("\"{new}\""));
    crate::module_blob::deflate_raw(text.as_bytes())
}

fn root_properties_ranges(
    packed: &[u8],
    key: &str,
) -> Result<(String, Vec<std::ops::Range<usize>>)> {
    use crate::module_blob::{inflate_raw, scan_braced_fields};
    let text =
        String::from_utf8(inflate_raw(packed)?).context("the extension root is not UTF-8")?;
    let start = text
        .find('{')
        .context("the extension root has no envelope")?;
    if !text[..start].trim_matches('\u{feff}').trim().is_empty() {
        bail!("unsupported extension root prefix");
    }
    use ibcmd_schema::configuration_root::ExtensionRootVersionLayout as L;
    let root = scan_braced_fields(&text, start)?;
    if root.len() != L::ROOT_FIELDS
        || &text[root[L::ROOT_TAG].clone()]
            != ibcmd_format_schema::configuration_root::ROOT_ENVELOPE_TAG
        || &text[root[L::ROOT_SECTIONS].clone()] != "7"
    {
        bail!("unsupported extension root envelope");
    }
    let identity = scan_braced_fields(&text, root[L::ROOT_IDENTITY].start)?;
    if identity.len() != 1 || text[identity[0].clone()] != *key {
        bail!("extension root identity differs from its storage key");
    }
    let section = scan_braced_fields(&text, root[L::ROOT_PROPERTIES_SECTION].start)?;
    if section.len() != L::SECTION_FIELDS
        || uuid::Uuid::parse_str(&text[section[L::SECTION_CLASS].clone()]).is_err()
    {
        bail!("unsupported extension root properties section");
    }
    let payload = scan_braced_fields(&text, section[L::SECTION_PAYLOAD].start)?;
    if payload.len() <= L::PAYLOAD_MEMBERS || &text[payload[L::PAYLOAD_TAG].clone()] != "1" {
        bail!("unsupported extension root properties payload");
    }
    let properties = scan_braced_fields(&text, payload[L::PAYLOAD_PROPERTIES].start)?;
    if properties.is_empty()
        || !L::accepts(
            payload.len(),
            &text[payload[L::PAYLOAD_MEMBERS].clone()],
            properties.len(),
            &text[properties[L::PROPERTIES_TAG].clone()],
        )
    {
        bail!("unsupported extension root properties layout");
    }
    Ok((text, properties))
}

fn root_version_range(packed: &[u8], key: &str) -> Result<(String, std::ops::Range<usize>)> {
    use ibcmd_schema::configuration_root::ExtensionRootVersionLayout as L;
    let (text, properties) = root_properties_ranges(packed, key)?;
    let version = properties[L::VERSION].clone();
    Ok((text, version))
}

pub(crate) fn resolve_default_role_uuids(
    root: &Path,
    edit: &ibcmd_xml::extension_root::ExtensionRootEdit,
    roles: Option<&[String]>,
) -> Result<Option<Vec<uuid::Uuid>>> {
    let Some(roles) = roles else {
        return Ok(None);
    };
    let mut uuids = Vec::with_capacity(roles.len());
    for role in roles {
        let name = role
            .strip_prefix("Role.")
            .with_context(|| format!("DefaultRoles item {role:?} is not a Role reference"))?;
        let reference = ibcmd_xml::extension_root::RootChildReference {
            kind: "Role".to_owned(),
            name: name.to_owned(),
        };
        ensure!(
            edit.retained_children.contains(&reference) || edit.added_children.contains(&reference),
            "DefaultRoles references Role.{name}, which is not listed in Configuration.xml ChildObjects"
        );
        let path = format!("Roles/{name}.xml");
        uuids.push(descriptor_identity(root, &path, &reference)?);
    }
    Ok(Some(uuids))
}

/// Patch the extension root's adopted `DefaultRoles` control flag (in header
/// member 1) and role list (member 39) while preserving every other byte of
/// the native root tuple verbatim.
pub(crate) fn patch_root_default_roles(
    packed: &[u8],
    key: &str,
    new_roles: Option<&[uuid::Uuid]>,
) -> Result<Vec<u8>> {
    use crate::module_blob::scan_braced_fields;
    use ibcmd_schema::configuration_root::ExtensionRootVersionLayout as L;

    let (mut text, properties) = root_properties_ranges(packed, key)?;
    let default_roles_range = properties[L::DEFAULT_ROLES].clone();
    let existing_list = scan_braced_fields(&text, default_roles_range.start)
        .context("unsupported extension root DefaultRoles tuple")?;
    ensure!(
        existing_list.len() >= 2 && text[existing_list[0].clone()].trim() == "0",
        "unsupported extension root DefaultRoles format"
    );

    let header_wrapper = scan_braced_fields(&text, properties[L::HEADER].start)
        .context("unsupported extension root header wrapper")?;
    ensure!(
        header_wrapper.len() == 2 && text[header_wrapper[0].clone()].trim() == "0",
        "unsupported extension root header wrapper layout"
    );
    let header = scan_braced_fields(&text, header_wrapper[1].start)
        .context("unsupported extension root header tuple")?;
    let count = ibcmd_metadata_model::metadata_model::root::adopted_property_count(
        &text[header_wrapper[1].clone()],
    )?;
    let pairs_end_index = 7 + count * 2;
    ensure!(
        header.len() >= pairs_end_index,
        "truncated adopted property list in extension root header"
    );
    let property =
        ibcmd_format_schema::extension_properties::guid_for("Configuration", "DefaultRoles")
            .context("schema has no Configuration.DefaultRoles property ID")?;
    let existing_pair = (0..count).find(|&i| {
        text[header[7 + i * 2].clone()]
            .trim()
            .eq_ignore_ascii_case(property)
    });

    // Apply edits from highest byte offset to lowest so earlier ranges stay valid.
    let encoded_roles = match new_roles {
        None | Some([]) => "{0,0}".to_owned(),
        Some(uuids) => {
            let mut out = format!("{{0,{}", uuids.len());
            for id in uuids {
                out.push_str(&format!(
                    ",{{\"#\",{},{{1,{id}}}}}",
                    ibcmd_format_schema::DESIGN_TIME_REFERENCE_CLASS_ID
                ));
            }
            out.push('}');
            out
        }
    };
    text.replace_range(default_roles_range, &encoded_roles);

    match (new_roles.is_some(), existing_pair) {
        (true, Some(pair_index)) => {
            let state_range = header[8 + pair_index * 2].clone();
            if text[state_range.clone()].trim() == "0" {
                text.replace_range(state_range, "3");
            }
        }
        (true, None) => {
            let insert_at = header[pairs_end_index - 1].end;
            text.insert_str(insert_at, &format!(",{property},3"));
            text.replace_range(header[6].clone(), &(count + 1).to_string());
        }
        (false, Some(pair_index)) => {
            let guid_index = 7 + pair_index * 2;
            let state_index = 8 + pair_index * 2;
            let remove_start = header[guid_index - 1].end;
            let remove_end = header[state_index].end;
            text.replace_range(remove_start..remove_end, "");
            text.replace_range(header[6].clone(), &(count - 1).to_string());
        }
        (false, None) => {}
    }

    crate::module_blob::deflate_raw(text.as_bytes())
}

fn format_1c_quoted_string(value: &str) -> String {
    let mut normalized = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                normalized.push_str("\r\n");
            }
            '\n' => normalized.push_str("\r\n"),
            '"' => normalized.push_str("\"\""),
            other => normalized.push(other),
        }
    }
    format!("\"{normalized}\"")
}

fn format_1c_localized_string(items: &[ibcmd_xml::extension_root::LocalizedItem]) -> String {
    if items.is_empty() {
        return "{0}".to_owned();
    }
    let mut out = format!("{{{}", items.len());
    for item in items {
        out.push(',');
        out.push_str(&format_1c_quoted_string(&item.lang));
        out.push(',');
        out.push_str(&format_1c_quoted_string(&item.content));
    }
    out.push('}');
    out
}

/// Patches fixed string and multilingual root properties (`Synonym`, `Comment`,
/// `BriefInformation`, `DetailedInformation`) in an extension root descriptor
/// blob while preserving every other field and header entry byte-for-byte.
pub(crate) fn patch_root_text_properties(
    packed: &[u8],
    key: &str,
    edit: &ibcmd_xml::extension_root::ExtensionRootEdit,
) -> Result<Vec<u8>> {
    use crate::module_blob::scan_braced_fields;
    use ibcmd_schema::configuration_root::ExtensionRootVersionLayout as L;

    let (mut text, properties) = root_properties_ranges(packed, key)?;
    let header_wrapper = scan_braced_fields(&text, properties[L::HEADER].start)
        .context("unsupported extension root header wrapper")?;
    ensure!(
        header_wrapper.len() == 2 && text[header_wrapper[0].clone()].trim() == "0",
        "unsupported extension root header wrapper layout"
    );
    let header = scan_braced_fields(&text, header_wrapper[1].start)
        .context("unsupported extension root header tuple")?;
    ensure!(
        header.len() >= 7 && text[header[5].clone()].trim() == "1",
        "extension root header is not adopted"
    );

    let mut replacements: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    if let Some(synonym) = &edit.synonym {
        replacements.push((
            header[L::HEADER_SYNONYM].clone(),
            format_1c_localized_string(&synonym.new),
        ));
    }
    if let Some((_, new_comment)) = &edit.comment {
        replacements.push((
            header[L::HEADER_COMMENT].clone(),
            format_1c_quoted_string(new_comment),
        ));
    }
    if let Some(detailed) = &edit.detailed_information {
        replacements.push((
            properties[L::DETAILED_INFORMATION].clone(),
            format_1c_localized_string(&detailed.new),
        ));
    }
    if let Some(brief) = &edit.brief_information {
        replacements.push((
            properties[L::BRIEF_INFORMATION].clone(),
            format_1c_localized_string(&brief.new),
        ));
    }

    // Apply from highest byte offset to lowest so earlier ranges stay valid.
    replacements.sort_by(|left, right| right.0.start.cmp(&left.0.start));
    for (range, replacement) in replacements {
        text.replace_range(range, &replacement);
    }

    crate::module_blob::deflate_raw(text.as_bytes())
}

/// Complete verified first-stage source patch. The chosen root slot must
/// match the original rendered scalar; the caller must verify the complete
/// proposed export. The historic positional update stays unchanged.
pub(crate) fn patch_verified_root_scalar(
    packed: &[u8],
    key: &str,
    old: &str,
    new: &str,
) -> Result<Vec<u8>> {
    let valid = |value: &str| {
        value.is_empty()
            || (value.split('.').count() >= 2
                && value
                    .split('.')
                    .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit())))
    };
    ensure!(
        old != new && valid(old) && valid(new),
        "unmeasured extension scalar Version"
    );
    let (mut text, range) = root_version_range(packed, key)?;
    ensure!(
        &text[range.clone()] == format!("\"{old}\""),
        "captured root Version differs from complete source"
    );
    text.replace_range(range, &format!("\"{new}\""));
    crate::module_blob::deflate_raw(text.as_bytes())
}

pub(crate) fn stored_root_version(packed: &[u8], key: &str) -> Result<String> {
    let (text, span) = root_version_range(packed, key)?;
    crate::mssql_dump::parse_1c_quoted_string(&text[span])
        .context("extension Version is not a quoted string")
}

#[cfg(test)]
mod versioned;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_extension_form_defers_to_the_named_export() -> Result<()> {
        let _export = crate::test_scratch::extension_export_lock();
        let base = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/external/form_events/input.cfe");
        let version = InfobaseConfigSourceVersion::V2_20;
        let initial = Scratch::new("stored-initial");
        let report = crate::load::export_base(&base, &initial.0, version)?;
        let path = "CommonForms/ТестРасширение_ФормаСобытий/Ext/Form.xml";
        let key = keys_by_output(&report)[path].clone();
        let (original, edited) = crate::mssql::stored_form_edit();
        let stored = ibcmd_form_writer::pack_native_form_body_blob_through(
            original.as_bytes(),
            None,
            None,
            None,
        )?;
        let (archive, _) = crate::load::compiled::decode_base(&base)?;
        let active = proposed_image(
            archive.image(),
            &BTreeMap::from([(key, stored.blob)]),
            &BTreeSet::from(["configinfo".to_owned()]),
        )?;
        let export = Scratch::new("stored-base");
        let report = crate::mssql_dump::extension::export_extension_image_to_source(
            &active, &export.0, version, None,
        )?;
        let input = Scratch::new("stored-input");
        crate::mssql_dump::extension::export_extension_image_to_source(
            &active, &input.0, version, None,
        )?;
        std::fs::write(input.0.join(path), edited)?;
        let refusal = compile_tree_edit_from_export(
            &input.0,
            &active,
            &[path.to_owned()],
            &export.0,
            keys_by_output(&report),
            None,
            |image, expected| verify_export(image, expected, version, None, None),
        )
        .unwrap_err()
        .to_string();
        for detail in [
            path,
            "source_byte=",
            "retained stored layout",
            "Missing.xml",
        ] {
            assert!(refusal.contains(detail), "{refusal}");
        }
        for diagnostic in [
            "could not compare",
            "not checked, no names",
            "Form.xml differs on readback",
        ] {
            assert!(!refusal.contains(diagnostic), "{refusal}");
        }
        Ok(())
    }

    #[test]
    fn only_a_selected_own_form_resets_the_active_after_slot() -> Result<()> {
        let _export = crate::test_scratch::extension_export_lock();
        let base = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/external/form_events/input.cfe");
        let version = InfobaseConfigSourceVersion::V2_20;
        let tree = Scratch::new("own-after");
        let report = crate::load::export_base(&base, &tree.0, version)?;
        let path = "CommonForms/ТестРасширение_ФормаСобытий/Ext/Form.xml";
        let key = keys_by_output(&report)[path].clone();
        let xml = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><AutoCommandBar name="FormCommandBar" id="-1"/><Events><Event name="OnOpen" callType="After">Finish</Event></Events></Form>"#;
        let stored = ibcmd_form_writer::pack_native_form_body_blob_through(
            xml.as_bytes(),
            Some(b"// original\r\n"),
            None,
            None,
        )?;
        let (archive, limits) = crate::load::compiled::decode_base(&base)?;
        let unwritable = crate::load::with_unwritable_root(&stored.blob)?;
        let active = proposed_image(
            archive.image(),
            &BTreeMap::from([(key.clone(), stored.blob)]),
            &BTreeSet::from(["configinfo".to_owned()]),
        )?;
        let export = Scratch::new("active-after");
        let report = crate::mssql_dump::extension::export_extension_image_to_source(
            &active, &export.0, version, None,
        )?;
        let load = |prefix: &str| {
            compile_tree_edit_from_export(
                &export.0,
                &active,
                &[prefix.to_owned()],
                &export.0,
                keys_by_output(&report),
                None,
                |image, expected| {
                    let row = image
                        .entries()
                        .iter()
                        .find(|row| row.logical_key().as_str() == key)
                        .context("missing proposed form")?;
                    assert!(crate::mssql::default_handler_slots(row.packed_payload()));
                    verify_export(image, expected, version, None, None)
                },
            )
        };
        assert!(load("Configuration.xml")?.edit.is_none());
        let edit = load(path)?;
        let proposal = edit.edit.context("missing hidden slot edit")?;
        assert_eq!(proposal.replaced_rows, 1);
        assert_eq!(proposal.changed_files, [path]);
        assert_eq!(edit.warnings.len(), 1);
        assert!(
            edit.warnings[0].contains(path)
                && edit.warnings[0].contains("After")
                && edit.warnings[0].contains("Before")
        );

        let replacement = BTreeMap::from([(key, unwritable)]);
        let retained = proposed_image(&active, &replacement, &BTreeSet::new())?;
        let unchanged = Scratch::new("retained-after");
        let report = crate::mssql_dump::extension::export_extension_image_to_source(
            &retained,
            &unchanged.0,
            version,
            None,
        )?;
        let edit = compile_tree_edit_from_export(
            &unchanged.0,
            &retained,
            &[],
            &unchanged.0,
            keys_by_output(&report),
            None,
            |image, expected| verify_export(image, expected, version, None, None),
        )?;
        assert!(edit.edit.is_none());
        assert_eq!(edit.warnings.len(), 1);
        assert!(edit.warnings[0].starts_with(path));
        assert!(edit.warnings[0].contains("Сохранён тип вызова After"));

        // A module edit shares the retained layout's row.
        let changed = Scratch::new("retained-module");
        crate::mssql_dump::extension::export_extension_image_to_source(
            &retained, &changed.0, version, None,
        )?;
        let module = path.replace("/Ext/Form.xml", "/Ext/Form/Module.bsl");
        let file = changed.0.join(&module);
        let source = std::fs::read_to_string(&file)?;
        std::fs::write(file, format!("{source}// edited\r\n"))?;
        let mixed = compile_tree_edit_from_export(
            &changed.0,
            &retained,
            &[],
            &unchanged.0,
            keys_by_output(&report),
            None,
            |image, expected| verify_export(image, expected, version, None, None),
        )?;
        assert_eq!(mixed.warnings, edit.warnings);
        let proposal = mixed.edit.context("missing module edit")?;
        assert_eq!(proposal.changed_files, [module]);

        let dir = crate::test_scratch::TestScratch::new("retained-cfe");
        let input = dir.join("base.cfe");
        crate::load::compiled::write_edit(&archive, replacement, &BTreeSet::new(), &input, limits)?;
        let source_dir = dir.join("source");
        crate::load::export_base(&input, &source_dir, version)?;
        // An infobase export can include this derived file even when the CFE omits it.
        std::fs::write(source_dir.join(CONFIG_DUMP_INFO), "<ConfigDumpInfo/>")?;
        let output = dir.join("output.cfe");
        let error = crate::commands::cf::run(crate::cli::CfArgs {
            command: crate::cli::CfCommands::Load(crate::cli::CfLoadArgs {
                source_dir,
                output: output.clone(),
                base: input,
                base_source: None,
                platform: None,
                source_version: version,
            }),
        })
        .unwrap_err();
        let crate::commands::cf::CfCommandReport::Load(report) = error.report() else {
            panic!("expected a load report");
        };
        assert_eq!(report.errors[0].code, "no_changes");
        assert_eq!(report.warnings, edit.warnings);
        assert!(report.applied.is_empty());
        assert!(!output.exists());
        Ok(())
    }

    #[test]
    fn extension_diff_keeps_explicit_table_visibility_even_with_another_edit() -> Result<()> {
        let base = Scratch::new("bar-base");
        let input = Scratch::new("bar-input");
        let form = "CommonForms/F/Ext/Form.xml";
        let module = "CommonForms/F/Ext/Form/Module.bsl";
        let stored = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.21"><ChildItems><GanttChartField name="Graph" id="1"><Table name="Grid" id="2"></Table></GanttChartField></ChildItems></Form>"#;
        for root in [&base.0, &input.0] {
            std::fs::create_dir_all(root.join("CommonForms/F/Ext/Form"))?;
            std::fs::write(root.join(module), "// original")?;
        }
        std::fs::write(base.0.join(form), stored)?;
        let changed = || diff_trees_normalized(&base.0, &input.0).map(|diff| diff.changed);
        std::fs::write(
            input.0.join(form),
            stored.replace("<ChildItems>", "\n  <ChildItems>"),
        )?;
        assert!(changed()?.is_empty());
        let edited = stored.replace("</Table>", "<ShowCommandBar>auto</ShowCommandBar></Table>");
        std::fs::write(input.0.join(form), edited)?;
        assert_eq!(changed()?, [form]);
        assert!(diff_exported_tree(&base.0, &input.0)?.changed.is_empty());
        std::fs::write(input.0.join(module), "// edited")?;
        assert_eq!(changed()?, [form, module]);
        Ok(())
    }

    #[test]
    fn extension_comparisons_check_the_source_table_bar() {
        let scratch = Scratch::new("extension-table-bar");
        let path = "CommonForms/F/Ext/Form.xml";
        let files = Expected {
            tree: &scratch.0,
            active_export: &scratch.0,
            prefixes: &[],
            stored_forms: BTreeMap::new(),
            preserved_common_forms: BTreeMap::new(),
            register_updates: BTreeMap::new(),
        };
        let form = |properties: &str| {
            format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.22"><ChildItems><CalendarField name="Dates" id="1"><Table name="Grid" id="2">{properties}</Table></CalendarField></ChildItems></Form>"#
            )
        };
        let check = |source: &str, output: &str, matches| {
            let (a, b) = (source.as_bytes(), output.as_bytes());
            assert_eq!(same_content(path, a, b), matches);
            assert_eq!(
                exported_form_matches(a, b, &files, path, &mut Vec::new()),
                matches
            );
        };
        let auto = form("<ShowCommandBar>auto</ShowCommandBar>");
        let shown = form("<ShowCommandBar>true</ShowCommandBar>");
        let top = form(
            "<CommandBarLocation>Top</CommandBarLocation><ShowCommandBar>true</ShowCommandBar>",
        );
        check(&form(""), &auto, true);
        check(&shown, &top, true);
        check(&shown, &auto, false);
        check(&form(""), &top, false);
    }

    #[test]
    fn only_submitted_forms_can_collapse_untyped_actions() -> Result<()> {
        let scratch = Scratch::new("unselected-handlers");
        let root = &scratch.0;
        std::fs::create_dir_all(root.join("CommonForms"))?;
        std::fs::write(
            root.join("CommonForms/F.xml"),
            "<MetaDataObject><CommonForm><Properties/></CommonForm></MetaDataObject>",
        )?;
        let path = "CommonForms/F/Ext/Form.xml";
        let source = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><Commands><Command name="Run" id="1"><Action>First</Action><Action>Second</Action></Command></Commands></Form>"#;
        let lost = source.replace("<Action>First</Action>", "");
        for (prefix, submitted) in [("CommonForms/Other", false), ("CommonForms/F", true)] {
            let expected = Expected {
                tree: root,
                active_export: root,
                prefixes: &[prefix.to_owned()],
                stored_forms: BTreeMap::new(),
                preserved_common_forms: BTreeMap::new(),
                register_updates: BTreeMap::new(),
            };
            let mut warnings = Vec::new();
            assert_eq!(
                exported_form_matches(
                    source.as_bytes(),
                    lost.as_bytes(),
                    &expected,
                    path,
                    &mut warnings,
                ),
                submitted
            );
            assert_eq!(warnings.len(), usize::from(submitted));
            if submitted {
                assert!(warnings[0].contains(path));
                assert!(warnings[0].contains("First"));
            }
            let mut rejected = Vec::new();
            assert!(!exported_form_matches(
                source.as_bytes(),
                lost.replace("Second", "Other").as_bytes(),
                &expected,
                path,
                &mut rejected,
            ));
            assert!(rejected.is_empty());
        }
        Ok(())
    }

    #[test]
    fn active_form_comparison_checks_projected_handlers_and_service_ids() -> Result<()> {
        let scratch = Scratch::new("handler-slots");
        std::fs::create_dir_all(&scratch.0)?;
        let path = "Example/Ext/Form.xml";
        let active = scratch.0.join(path);
        std::fs::create_dir_all(active.parent().unwrap())?;
        let files = Expected {
            tree: &scratch.0,
            active_export: &scratch.0,
            prefixes: &[],
            stored_forms: BTreeMap::new(),
            preserved_common_forms: BTreeMap::new(),
            register_updates: BTreeMap::new(),
        };
        let descriptor = scratch.0.join("Example.xml");
        let form = |handlers: &str, tip: &str| {
            format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.21"><Events>{handlers}</Events><ChildItems><Table name="T" id="1">{tip}</Table></ChildItems></Form>"#
            )
        };
        let before = r#"<Event name="OnOpen" callType="Before">Start</Event>"#;
        let after = r#"<Event name="OnOpen" callType="After">Finish</Event>"#;
        let tip = r#"<ExtendedTooltip name="TExtendedTooltip" id="15"/>"#;
        let source = form(&format!("{after}{before}"), "");
        let actual = form(&format!("{before}{after}"), tip);
        std::fs::write(
            &descriptor,
            "<MetaDataObject><CommonForm><Properties><ObjectBelonging>Adopted</ObjectBelonging></Properties></CommonForm></MetaDataObject>",
        )?;
        let compare = |input: &str, output: &str| {
            let mut warnings = Vec::new();
            let same = exported_form_matches(
                input.as_bytes(),
                output.as_bytes(),
                &files,
                path,
                &mut warnings,
            );
            assert!(warnings.is_empty());
            same
        };
        assert!(!compare(&source, &actual));
        std::fs::write(
            &active,
            form(
                before,
                &tip.replace("TExtendedTooltip", "TРасширеннаяПодсказка"),
            ),
        )?;
        assert!(compare(&source, &actual));
        assert!(compare(&form(&format!("{before}{after}"), ""), &actual));
        for bad in [
            actual.replace("After", "Override"),
            actual.replace("Finish", "Other"),
            actual.replace("15", "16"),
        ] {
            assert!(!compare(&source, &bad));
        }
        Ok(())
    }

    #[test]
    fn readback_reports_every_rejected_file() {
        assert_eq!(
            difference_detail("x.bin", b"abc", b"abcde"),
            "bytes source_byte=3"
        );
        assert_eq!(
            difference_detail("x.xml", b"<a/>", b"<a></a>"),
            "xml-lexical-or-invalid node=/ source_byte=2"
        );
        let files: Vec<_> = (0..59).map(|i| format!("Forms/f{i}.xml")).collect();
        let report = list_paths(&files);
        for file in &files {
            assert!(report.contains(file), "missing {file}");
        }
    }

    #[test]
    fn native_root_version_patch_preserves_adoption_and_all_other_bytes() {
        use crate::module_blob::{deflate_raw, inflate_raw};
        const BASE: &str =
            include_str!("../tests/fixtures/native-evidence/extension-root-version/base.txt");
        const NATIVE: &str = include_str!(
            "../tests/fixtures/native-evidence/extension-root-version/native-version1.txt"
        );
        let key = "771688e2-4830-4129-94b9-8b18fb96ae8f";
        let packed = deflate_raw(BASE.as_bytes()).unwrap();
        let result = patch_root_version(&packed, key, "1.7.0.0", "1.7.0.1").unwrap();
        assert_eq!(
            inflate_raw(&result).unwrap(),
            BASE.replace("\"1.7.0.0\"", "\"1.7.0.1\"").as_bytes()
        );
        // Native's own import additionally reorders adoption pairs and
        // refreshes its footer; its Version uses this same member.
        let native = deflate_raw(NATIVE.as_bytes()).unwrap();
        assert!(patch_root_version(&native, key, "1.7.0.1", "1.7.0.2").is_ok());
        assert!(patch_root_version(&packed, key, "0.0.0.0", "1.7.0.1").is_err());
        assert!(patch_root_version(&packed, "wrong-key", "1.7.0.0", "1.7.0.1").is_err());
        assert!(patch_root_version(&packed, key, "1.7.0.0", "1.7.1").is_err());
        assert!(patch_root_version(&packed, key, "1.7.0.0", "1.7.0.\"1").is_err());
        for malformed in [
            BASE.replace("{68,", "{67,"),
            BASE[..BASE.len() / 2].to_owned(),
            format!("unknown{BASE}"),
        ] {
            assert!(
                patch_root_version(
                    &deflate_raw(malformed.as_bytes()).unwrap(),
                    key,
                    "1.7.0.0",
                    "1.7.0.1"
                )
                .is_err()
            );
        }
    }

    #[test]
    fn extension_root_edits_preserve_the_compiled_record_across_dialects() -> Result<()> {
        use crate::module_blob::{deflate_raw, inflate_raw};
        use ibcmd_metadata_model::metadata_model::{
            DescriptorContext, ObjectXml, brace::serialize, root, xml::MetadataXml,
        };

        let key = "11111111-1111-4111-8111-111111111111";
        for (dialect, compatibility, tag) in [
            ("2.20", "Version8_3_27", "68"),
            ("2.21", "Version8_5_1", "76"),
            ("2.22", "Version8_5_4", "79"),
        ] {
            let xml = format!(
                r#"<MetaDataObject><Configuration uuid="{key}"><Properties>
            <ObjectBelonging>Adopted</ObjectBelonging><Name>Probe</Name>
            <ConfigurationExtensionPurpose>AddOn</ConfigurationExtensionPurpose>
            <ConfigurationExtensionCompatibilityMode>{compatibility}</ConfigurationExtensionCompatibilityMode>
            <NamePrefix>Own_</NamePrefix><Version>1.0.0.0</Version>
            </Properties></Configuration></MetaDataObject>"#
            );
            let doc = MetadataXml::parse(xml.as_bytes())?;
            let object = ObjectXml {
                element: doc.object()?,
                kind: "Configuration",
                uuid: key.into(),
                name: "Probe".into(),
                path: Path::new("unused.xml"),
            };
            let row = root::compile(&object, &DescriptorContext::standalone(dialect))?;
            assert_eq!(row.at(&[3, 1, 1, 0]).unwrap().as_atom(), Some(tag));
            let original = serialize(&row);
            let packed = deflate_raw(original.as_bytes())?;
            let changed = patch_root_version(&packed, key, "1.0.0.0", "1.0.0.1")
                .with_context(|| format!("Version patch for {dialect}"))?;
            assert_eq!(
                inflate_raw(&changed)?,
                original.replace("\"1.0.0.0\"", "\"1.0.0.1\"").as_bytes()
            );
            let controlled = patch_root_default_roles(&packed, key, Some(&[]))?;
            let removed = patch_root_default_roles(&controlled, key, None)?;
            assert_eq!(inflate_raw(&removed)?, original.as_bytes(), "{dialect}");
        }
        Ok(())
    }

    #[test]
    fn native_root_default_roles_patch_round_trips_controlled_and_uncontrolled_states() {
        use crate::module_blob::{deflate_raw, inflate_raw};
        const BASE: &str =
            include_str!("../tests/fixtures/native-evidence/extension-root-version/base.txt");
        let key = "771688e2-4830-4129-94b9-8b18fb96ae8f";
        let packed = deflate_raw(BASE.as_bytes()).unwrap();
        let role_a = uuid::Uuid::parse_str("3a54bc9a-0ef6-4392-951a-941e9a29f8eb").unwrap();
        let role_b = uuid::Uuid::parse_str("11111111-2222-3333-4444-555555555555").unwrap();

        // 1. Replace existing single role with two roles (already controlled, count stays 6).
        let two = patch_root_default_roles(&packed, key, Some(&[role_a, role_b])).unwrap();
        let two_text = String::from_utf8(inflate_raw(&two).unwrap()).unwrap();
        assert!(two_text.contains(&format!(
            "{{0,2,{{\"#\",157fa490-4ce9-11d4-9415-008048da11f9,{{1,{role_a}}}}},{{\"#\",157fa490-4ce9-11d4-9415-008048da11f9,{{1,{role_b}}}}}}}"
        )));
        assert!(two_text.contains("1,6,"));
        assert!(two_text.contains("6a447e3f-d9d7-4c97-a239-87e3fe6d8055,3"));

        // 2. Clear to controlled empty <DefaultRoles/>.
        let empty = patch_root_default_roles(&two, key, Some(&[])).unwrap();
        let empty_text = String::from_utf8(inflate_raw(&empty).unwrap()).unwrap();
        assert!(empty_text.contains("{0,0}"));
        assert!(empty_text.contains("1,6,"));
        assert!(empty_text.contains("6a447e3f-d9d7-4c97-a239-87e3fe6d8055,3"));

        // 3. Remove DefaultRoles control entirely (count decrements 6 -> 5, GUID removed).
        let uncontrolled = patch_root_default_roles(&empty, key, None).unwrap();
        let uncontrolled_text = String::from_utf8(inflate_raw(&uncontrolled).unwrap()).unwrap();
        assert!(uncontrolled_text.contains("1,5,"));
        assert!(!uncontrolled_text.contains("6a447e3f-d9d7-4c97-a239-87e3fe6d8055"));

        // 4. Re-add DefaultRoles control from uncontrolled state (count increments 5 -> 6, GUID added with state 3).
        let recontrolled = patch_root_default_roles(&uncontrolled, key, Some(&[role_b])).unwrap();
        let recontrolled_text = String::from_utf8(inflate_raw(&recontrolled).unwrap()).unwrap();
        assert!(recontrolled_text.contains("1,6,"));
        assert!(recontrolled_text.contains("6a447e3f-d9d7-4c97-a239-87e3fe6d8055,3"));
        assert!(recontrolled_text.contains(&format!(
            "{{0,1,{{\"#\",157fa490-4ce9-11d4-9415-008048da11f9,{{1,{role_b}}}}}}}"
        )));
    }

    #[test]
    fn native_root_text_properties_patch_round_trips_multilingual_and_comment_fields() {
        use crate::module_blob::{deflate_raw, inflate_raw};
        use ibcmd_metadata_model::metadata_model::brace::{Brace, parse_row};
        use ibcmd_xml::extension_root::{ExtensionRootEdit, LocalizedItem, LocalizedStringEdit};

        const BASE: &str =
            include_str!("../tests/fixtures/native-evidence/extension-root-version/base.txt");
        let key = "771688e2-4830-4129-94b9-8b18fb96ae8f";
        let packed = deflate_raw(BASE.as_bytes()).unwrap();

        let edit = ExtensionRootEdit {
            version: None,
            default_roles: None,
            synonym: Some(LocalizedStringEdit {
                old: vec![LocalizedItem {
                    lang: "ru".into(),
                    content: "ServiceDesk".into(),
                }],
                new: vec![
                    LocalizedItem {
                        lang: "en".into(),
                        content: "Sample \"Ext\"".into(),
                    },
                    LocalizedItem {
                        lang: "ro".into(),
                        content: "Extensie exemplu".into(),
                    },
                    LocalizedItem {
                        lang: "ru".into(),
                        content: "Пример расширения".into(),
                    },
                ],
            }),
            comment: Some((String::new(), "Line 1\nLine \"2\"".into())),
            brief_information: Some(LocalizedStringEdit {
                old: Vec::new(),
                new: vec![
                    LocalizedItem {
                        lang: "en".into(),
                        content: "Brief EN".into(),
                    },
                    LocalizedItem {
                        lang: "ru".into(),
                        content: "Кратко RU".into(),
                    },
                ],
            }),
            detailed_information: Some(LocalizedStringEdit {
                old: Vec::new(),
                new: vec![
                    LocalizedItem {
                        lang: "en".into(),
                        content: "Detailed\nEN".into(),
                    },
                    LocalizedItem {
                        lang: "ro".into(),
                        content: "Detaliat RO".into(),
                    },
                ],
            }),
            retained_children: Vec::new(),
            added_children: Vec::new(),
            removed_children: Vec::new(),
        };

        let decode_loc = |node: &Brace, _name: &str| {
            let list = node.as_list().unwrap();
            let count: usize = list[0].as_atom().unwrap().parse().unwrap();
            assert_eq!(list.len(), 1 + count * 2);
            list[1..]
                .chunks_exact(2)
                .map(|pair| {
                    (
                        pair[0].as_str().unwrap().to_owned(),
                        pair[1].as_str().unwrap().to_owned(),
                    )
                })
                .collect::<Vec<_>>()
        };

        let patched = patch_root_text_properties(&packed, key, &edit).unwrap();
        let plain = inflate_raw(&patched).unwrap();
        let tree = parse_row(&plain).unwrap();
        let props = tree.at(&[3, 1, 1]).unwrap();
        let header = props.at(&[1, 1]).unwrap();

        assert_eq!(
            header.at(&[4]).and_then(Brace::as_str),
            Some("Line 1\r\nLine \"2\"")
        );
        assert_eq!(
            decode_loc(header.at(&[3]).unwrap(), "Synonym"),
            vec![
                ("en".into(), "Sample \"Ext\"".into()),
                ("ro".into(), "Extensie exemplu".into()),
                ("ru".into(), "Пример расширения".into()),
            ]
        );
        assert_eq!(
            decode_loc(props.at(&[4]).unwrap(), "DetailedInformation"),
            vec![
                ("en".into(), "Detailed\r\nEN".into()),
                ("ro".into(), "Detaliat RO".into()),
            ]
        );
        assert_eq!(
            decode_loc(props.at(&[5]).unwrap(), "BriefInformation"),
            vec![
                ("en".into(), "Brief EN".into()),
                ("ru".into(), "Кратко RU".into()),
            ]
        );
        // Untouched root fields (Version, DefaultRoles, adopted header) remain intact.
        assert_eq!(props.at(&[15]).and_then(Brace::as_str), Some("1.7.0.0"));
        assert_eq!(header.at(&[5]).and_then(Brace::as_atom), Some("1"));
        assert_eq!(header.at(&[6]).and_then(Brace::as_atom), Some("6"));

        // Clearing back to empty localized strings and empty comment works cleanly.
        let clear = ExtensionRootEdit {
            version: None,
            default_roles: None,
            synonym: Some(LocalizedStringEdit {
                old: edit.synonym.unwrap().new,
                new: Vec::new(),
            }),
            comment: Some(("Line 1\nLine \"2\"".into(), String::new())),
            brief_information: Some(LocalizedStringEdit {
                old: edit.brief_information.unwrap().new,
                new: Vec::new(),
            }),
            detailed_information: Some(LocalizedStringEdit {
                old: edit.detailed_information.unwrap().new,
                new: Vec::new(),
            }),
            retained_children: Vec::new(),
            added_children: Vec::new(),
            removed_children: Vec::new(),
        };
        let cleared = patch_root_text_properties(&patched, key, &clear).unwrap();
        let cleared_plain = inflate_raw(&cleared).unwrap();
        let cleared_tree = parse_row(&cleared_plain).unwrap();
        let cleared_props = cleared_tree.at(&[3, 1, 1]).unwrap();
        let cleared_header = cleared_props.at(&[1, 1]).unwrap();
        assert_eq!(cleared_header.at(&[4]).and_then(Brace::as_str), Some(""));
        assert!(decode_loc(cleared_header.at(&[3]).unwrap(), "Synonym").is_empty());
        assert!(decode_loc(cleared_props.at(&[4]).unwrap(), "DetailedInformation").is_empty());
        assert!(decode_loc(cleared_props.at(&[5]).unwrap(), "BriefInformation").is_empty());
    }

    fn diff(changed: &[&str], added: &[&str], removed: &[&str]) -> TreeDiff {
        let own = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect();
        TreeDiff {
            changed: own(changed),
            added: own(added),
            removed: own(removed),
        }
    }

    #[test]
    fn bodies_and_tableless_descriptors_change_in_place() {
        let refused = structural_refusals(
            &diff(
                &[
                    "Catalogs/К/Ext/ObjectModule.bsl",
                    "Catalogs/К/Forms/Ф/Ext/Form.xml",
                    "Catalogs/К/Forms/Ф.xml",
                    "Reports/О/Templates/М/Ext/Template.xml",
                    "CommonPictures/К.xml",
                    "CommonPictures/К/Ext/Picture/Picture.png",
                    "Roles/Р/Ext/Rights.xml",
                    "Ext/ManagedApplicationModule.bsl",
                    "ConfigDumpInfo.xml",
                ],
                &[],
                &[],
            ),
            false,
        );
        assert!(refused.is_empty(), "{refused:?}");
    }

    #[test]
    fn report_updates_keep_descriptor_and_storage_guards() {
        assert!(is_tableless_root_child("Report"));
        let changes = diff(
            &["Reports/Summary.xml", "Reports/Summary/Forms/Main.xml"],
            &[
                "Reports/Extra.xml",
                "Reports/Extra/Templates/Data/Ext/Template.xml",
            ],
            &[],
        );
        assert!(structural_refusals(&changes, true).is_empty());
        let unsupported = diff(
            &["InformationRegisters/Sales.xml"],
            &["Reports/Extra/Unknown/Unexpected.xml"],
            &[],
        );
        assert_eq!(structural_refusals(&unsupported, true).len(), 2);
    }

    #[test]
    fn a_side_file_belongs_to_the_entry_of_its_manifest() {
        let mut keys = BTreeMap::new();
        keys.insert("К/Ext/Help.xml".to_owned(), "u.1".to_owned());
        keys.insert("К/Ext/Picture.xml".to_owned(), "p.0".to_owned());
        keys.insert("К/Ext/Form.xml".to_owned(), "f.0".to_owned());
        let paths = [
            "К/Ext/Help/ru.html".to_owned(),
            "К/Ext/Picture/Picture.png".to_owned(),
            "К/Ext/Other/x.bin".to_owned(),
            "К/Ext/Form.xml".to_owned(),
            "К/Ext/Help.xml".to_owned(),
        ];
        add_side_file_keys(&mut keys, paths.iter());
        assert_eq!(keys["К/Ext/Help/ru.html"], "u.1");
        assert_eq!(keys["К/Ext/Picture/Picture.png"], "p.0");
        assert!(!keys.contains_key("К/Ext/Other/x.bin"));
        assert_eq!(keys["К/Ext/Form.xml"], "f.0");
    }

    #[test]
    fn a_module_saved_without_a_bom_or_with_lf_is_the_same_module() {
        let stored = "\u{feff}А = 1;\r\nБ = 2;\r\n".as_bytes();
        let lf = "А = 1;\nБ = 2;\n".as_bytes();
        assert!(same_content("М/Ext/Module.bsl", stored, lf));
        assert!(same_content("М/Ext/Module.bsl", stored, stored));
        let other = "А = 1;\r\nБ = 3;\r\n".as_bytes();
        assert!(!same_content("М/Ext/Module.bsl", stored, other));
        // Only a module is compared by its text.
        assert!(!same_content("М/Ext/Form.xml", stored, lf));
    }

    #[test]
    fn descriptors_that_may_own_a_table_are_refused() {
        let refused = structural_refusals(
            &diff(
                &["Catalogs/К.xml", "Configuration.xml", "Ext/Logo.png"],
                &[],
                &[],
            ),
            false,
        );
        assert_eq!(refused.len(), 3, "{refused:?}");
        assert!(refused[0].starts_with("Catalogs/К.xml"), "{refused:?}");
    }

    #[test]
    fn a_body_added_or_removed_changes_the_structure_of_its_object() {
        let refused = structural_refusals(
            &diff(
                &[],
                &["Catalogs/К/Ext/Help.xml", "Catalogs/К/Ext/ObjectModule.bsl"],
                &[
                    "Catalogs/К/Ext/ObjectModule.bin",
                    "Catalogs/К/Ext/Help/ru.html",
                ],
            ),
            false,
        );
        assert_eq!(refused.len(), 4, "{refused:?}");
    }

    #[test]
    fn the_module_of_a_form_and_an_object_of_a_tableless_family_come_and_go() {
        let refused = structural_refusals(
            &diff(
                &["Configuration.xml"],
                &[
                    "Catalogs/К/Forms/Ф/Ext/Form/Module.bsl",
                    "CommonPictures/Н.xml",
                    "CommonPictures/Н/Ext/Picture.xml",
                    "CommonPictures/Н/Ext/Picture/Picture.png",
                    "CommonModules/М.xml",
                    "CommonModules/М/Ext/Module.bsl",
                ],
                &["Roles/Р.xml", "Roles/Р/Ext/Rights.xml"],
            ),
            true,
        );
        assert!(refused.is_empty(), "{refused:?}");
        // The same without the root's child list explained: only it is refused.
        let refused = structural_refusals(
            &diff(&["Configuration.xml"], &["CommonPictures/Н.xml"], &[]),
            false,
        );
        assert_eq!(refused.len(), 1, "{refused:?}");
        // A new object of a family that may own a table is refused, and so is
        // a new form of an object (its owner's descriptor changes too).
        let refused = structural_refusals(
            &diff(&[], &["Catalogs/К.xml", "Catalogs/К/Forms/Ф.xml"], &[]),
            true,
        );
        assert_eq!(refused.len(), 2, "{refused:?}");
    }

    #[test]
    fn a_root_differing_in_tableless_children_only_is_recognised() {
        let root = |children: &[&str], comment: &str| {
            format!(
                "<Configuration>\r\n\t<Properties><Comment>{comment}</Comment></Properties>\r\n\t<ChildObjects>\r\n{}\t</ChildObjects>\r\n</Configuration>",
                children
                    .iter()
                    .map(|line| format!("\t\t{line}\r\n"))
                    .collect::<String>()
            )
        };
        let base = root(
            &[
                "<Language>Русский</Language>",
                "<CommonPicture>А</CommonPicture>",
            ],
            "c",
        );
        let with_picture = root(
            &[
                "<Language>Русский</Language>",
                "<CommonPicture>А</CommonPicture>",
                "<CommonPicture>Б</CommonPicture>",
            ],
            "c",
        );
        assert!(root_children_only_change(&base, &with_picture));
        // A catalog in the list, or another property, is more than that.
        let with_catalog = root(
            &[
                "<Language>Русский</Language>",
                "<CommonPicture>А</CommonPicture>",
                "<Catalog>К</Catalog>",
            ],
            "c",
        );
        assert!(!root_children_only_change(&base, &with_catalog));
        let with_comment = root(
            &[
                "<Language>Русский</Language>",
                "<CommonPicture>А</CommonPicture>",
            ],
            "другой",
        );
        assert!(!root_children_only_change(&base, &with_comment));
    }
    #[test]
    fn version_edits_preserve_every_other_root_property_and_the_existing_format() {
        let root = "<MetaDataObject><Configuration uuid=\"root\"><Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>ServiceDesk</Name><Version>1.7.0.0</Version><Unknown>keep</Unknown></Properties><ChildObjects><Catalog>C</Catalog></ChildObjects></Configuration></MetaDataObject>";
        let changed = root.replace("1.7.0.0", "1.7.0.1");
        assert!(root_version_edit(root, &changed).is_some());
        assert_eq!(
            structural_refusals(
                &diff(&["Configuration.xml", "Catalogs/C.xml"], &[], &[]),
                true
            )
            .len(),
            1
        );
        assert!(structural_refusals(&diff(&["Configuration.xml"], &[], &[]), true).is_empty());
        for edit in [
            changed.replace("<Name>ServiceDesk</Name>", "<Name>Other</Name>"),
            changed.replace("<Unknown>keep</Unknown>", "<Unknown>change</Unknown>"),
            changed.replace("<Catalog>C</Catalog>", "<Catalog>D</Catalog>"),
            changed.replace("Adopted", "Own"),
            changed.replace("uuid=\"root\"", "uuid=\"other\""),
            changed.replace(
                "<Version>1.7.0.1</Version>",
                "<Version>1.7.0.1</Version><Version>2.0.0.0</Version>",
            ),
            changed.replace("<Version>1.7.0.1</Version>", "<Version/>"),
            changed.replace("1.7.0.1", "1.7.1"),
            changed.replace("1.7.0.1", "1.7.0.x"),
            changed.replace("1.7.0.1", "1.7..1"),
            changed.replace("1.7.0.1", " 1.7.0.1"),
            changed.replace("<Version>", "<Version flag=\"x\">"),
            changed.replace("</Configuration>", ""),
        ] {
            assert!(root_version_edit(root, &edit).is_none(), "{edit}");
            assert_eq!(
                structural_refusals(
                    &diff(&["Configuration.xml"], &[], &[]),
                    root_version_edit(root, &edit).is_some()
                )
                .len(),
                1
            );
        }
        assert!(root_version_edit(root, root).is_none());
    }
    #[test]
    fn version_and_tableless_child_edits_compose() {
        let before = "<MetaDataObject><Configuration uuid=\"root\"><Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>Coverage</Name><Version>1.1.0.0</Version><Unknown>keep</Unknown></Properties><ChildObjects>\n<CommonModule>Existing</CommonModule>\n<Catalog>ExistingData</Catalog>\n</ChildObjects></Configuration></MetaDataObject>";
        let after = before.replace("1.1.0.0", "1.1.0.1").replace(
            "<CommonModule>Existing</CommonModule>",
            "<CommonModule>Existing</CommonModule>\n<CommonModule>Added</CommonModule>",
        );
        assert_eq!(
            root_version_edit(before, &after),
            Some(("1.1.0.0".to_owned(), "1.1.0.1".to_owned()))
        );
        assert!(
            root_version_edit(
                before,
                &after.replace("<Unknown>keep</Unknown>", "<Unknown>changed</Unknown>")
            )
            .is_none()
        );
        assert!(
            root_version_edit(
                before,
                &after.replace(
                    "<Catalog>ExistingData</Catalog>",
                    "<Catalog>OtherData</Catalog>"
                )
            )
            .is_none()
        );
    }
    #[test]
    fn restructure_root_policy_admits_collections_without_other_properties() {
        let before = "<MetaDataObject><Configuration uuid=\"root\"><Properties><Name>Coverage</Name><Version>1.1.0.1</Version><Unknown>keep</Unknown></Properties><ChildObjects>\n<Catalog>Existing</Catalog>\n</ChildObjects></Configuration></MetaDataObject>";
        let after = before.replace("1.1.0.1", "1.1.0.2").replace("<Catalog>Existing</Catalog>", "<Catalog>Existing</Catalog>\n<Catalog>Added</Catalog>\n<InformationRegister>AddedRegister</InformationRegister>\n<HTTPService>AddedService</HTTPService>");
        assert!(root_version_edit(before, &after).is_none());
        assert_eq!(
            root_version_edit_for_policy(before, &after, true),
            Some(("1.1.0.1".to_owned(), "1.1.0.2".to_owned()))
        );
        assert!(
            root_version_edit_for_policy(
                before,
                &after.replace("<Unknown>keep</Unknown>", "<Unknown>changed</Unknown>"),
                true
            )
            .is_none()
        );
        assert!(
            root_version_edit_for_policy(
                before,
                &after.replace("uuid=\"root\"", "uuid=\"other\""),
                true
            )
            .is_none()
        );
        assert!(
            root_version_edit_for_policy(
                before,
                &after.replace(
                    "<HTTPService>AddedService</HTTPService>",
                    "<Unmodeled>New</Unmodeled>"
                ),
                true
            )
            .is_none()
        );
        let children_only = after.replace("1.1.0.2", "1.1.0.1");
        assert!(!root_children_only_change(before, &children_only));
        assert!(root_children_change(before, &children_only, true));
    }
    #[test]
    fn formatted_root_version_and_new_common_form_are_semantic_edits() {
        let before = r#"<MetaDataObject xmlns="urn:metadata" version="2.21"><Configuration uuid="root"><Properties><Name>Coverage</Name><Version>1.2.0.0</Version><UsePurposes/></Properties><ChildObjects><Catalog>Existing</Catalog></ChildObjects></Configuration></MetaDataObject>"#;
        let after = "\u{feff}<?xml version=\"1.0\"?>\n<MetaDataObject version=\"2.21\" xmlns=\"urn:metadata\">\n  <Configuration uuid=\"root\">\n    <Properties><Name>Coverage</Name><Version>1.2.0.4</Version><UsePurposes></UsePurposes></Properties>\n    <ChildObjects><Catalog>Existing</Catalog><CommonForm>Dialog</CommonForm></ChildObjects>\n  </Configuration>\n</MetaDataObject>";
        assert_eq!(
            root_version_edit(before, after),
            Some(("1.2.0.0".into(), "1.2.0.4".into()))
        );
        assert!(root_children_only_change(
            before,
            &after.replace("1.2.0.4", "1.2.0.0")
        ));
        assert!(!root_children_only_change(
            before,
            &after.replace("<Name>Coverage</Name>", "<Name>Other</Name>")
        ));
    }
    #[test]
    fn root_roundtrip_allows_only_xml_formatting_not_property_values() {
        let before = b"<Configuration b=\"2\" a=\"1\"><Properties><Comment> keep </Comment><UsePurposes/></Properties></Configuration>";
        let formatted = b"<Configuration a=\"1\" b=\"2\">\n  <Properties><Comment> keep </Comment><UsePurposes></UsePurposes></Properties>\n</Configuration>";
        assert!(same_content("Configuration.xml", before, formatted));
        assert!(!same_content(
            "Configuration.xml",
            before,
            &String::from_utf8_lossy(formatted)
                .replace(" keep ", "keep")
                .into_bytes()
        ));
        assert!(!same_content("Other.xml", before, formatted));
    }

    #[test]
    fn data_processor_nested_dialog_has_no_persistent_schema_transition() {
        let refused = structural_refusals(
            &diff(
                &["DataProcessors/Tools.xml", "Configuration.xml"],
                &[
                    "DataProcessors/Tools/Forms/Import.xml",
                    "DataProcessors/Tools/Forms/Import/Ext/Form.xml",
                    "DataProcessors/Tools/Forms/Import/Ext/Form/Module.bsl",
                ],
                &[],
            ),
            true,
        );
        assert!(refused.is_empty(), "{refused:?}");
        assert!(!structural_refusals(&diff(&["Catalogs/Data.xml"], &[], &[]), true).is_empty());
    }
    #[test]
    fn register_edit_rejects_unprojected_native_state() -> Result<()> {
        let packed = crate::module_blob::deflate_raw(b"{1,1,0}")?;
        super::verify_register_preimage(&packed, b"{1,1,0}")?;
        assert!(super::verify_register_preimage(&packed, b"{1,0,0}").is_err());
        Ok(())
    }

    #[test]
    fn sparse_register_resource_round_trips_in_a_sql_tree_edit() -> Result<()> {
        const CHILD: &str = "IBCMD_RS_SPARSE_RESOURCE_TEST";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe()?)
                .args(["--exact", "mssql_extension_tree_load::tests::sparse_register_resource_round_trips_in_a_sql_tree_edit", "--nocapture"])
                .env(CHILD, "1").output()?;
            let stdout = String::from_utf8_lossy(&output.stdout);
            ensure!(
                output.status.success() && stdout.contains("test result: ok. 1 passed;"),
                "{stdout}\n{}",
                String::from_utf8_lossy(&output.stderr)
            );
            return Ok(());
        }
        let fixture = std::env::var_os("IBCMD_RS_EXTENSION_TEST_CORPUS")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/1c-fixtures")
            })
            .join("coverage/8.3.27.2214/extensions/restructuring");
        let packed = crate::module_blob::decode_base64_mime(&std::fs::read_to_string(
            fixture.join("variants/CovRestructureBaseline.cfe.b64"),
        )?)
        .context("invalid generated baseline")?;
        let limits = ResourceLimits::for_input_bytes(packed.len() as u64);
        let archive = ibcmd_cf::archive::decode_archive_uniform(
            std::io::Cursor::new(&packed),
            limits,
            ibcmd_core::artifact::StorageProfileId::parse("mssql-extension-8.3.27")?,
            ibcmd_core::storage::StorageProvenance::new("generated native register baseline")?,
            ibcmd_cf::payload::PayloadEncoding::RawDeflate,
        )?;
        let active = StorageImage::with_retained_byte_limit(
            archive
                .image()
                .entries()
                .iter()
                .filter(|e| e.logical_key().as_str() != "configinfo")
                .cloned()
                .collect(),
            ResourceLimits::for_input_bytes(packed.len() as u64).max_retained_bytes_usize(),
        )?;
        let version = InfobaseConfigSourceVersion::V2_20;
        let base = Scratch::new("retained-register");
        let report = crate::mssql_dump::extension::export_extension_image_to_source(
            &active, &base.0, version, None,
        )?;
        let input = Scratch::new("added-resource");
        let register = "InformationRegisters/Cov_Existing.xml";
        for path in relative_files(&base.0)? {
            let dest = input.0.join(&path);
            std::fs::create_dir_all(dest.parent().unwrap())?;
            let source = base.0.join(&path);
            std::fs::copy(source, dest)?;
        }
        let root = input.0.join("Configuration.xml");
        std::fs::write(
            &root,
            std::fs::read_to_string(&root)?.replace("1.2.0.0", "1.2.0.1"),
        )?;
        let file = input.0.join(register);
        let requested = std::fs::read_to_string(&file)?.replace("</ChildObjects>", r#"<Resource uuid="aaaaaaaa-0000-4000-8000-000000000004">
                    <Properties><Name>Bonus</Name><Type><v8:Type>xs:boolean</v8:Type></Type></Properties>
                </Resource></ChildObjects>"#);
        for invalid in [
            requested.replace("xs:boolean", "xs:string"),
            requested.replace("<Name>Value</Name>", "<Name>Replaced</Name>"),
        ] {
            assert_ne!(requested, invalid);
            std::fs::write(&file, invalid)?;
            assert!(RegisterUpdate::read(&base.0, &input.0, register)?.is_none());
        }
        std::fs::write(&file, requested)?;
        let main = crate::mssql_dump::extension::ResolvedIndexes::default();
        let edit = compile_tree_edit_from_export(
            &input.0,
            &active,
            &[],
            &base.0,
            keys_by_output(&report),
            Some((&main, version)),
            |image, expected| {
                let update = &expected.register_updates[register];
                assert_eq!(update.resource, "aaaaaaaa-0000-4000-8000-000000000004");
                verify_export(image, expected, version, None, Some(&main))
            },
        )?
        .edit
        .context("missing register edit")?;
        assert_eq!(edit.changed_files, ["Configuration.xml", register]);
        assert_eq!(edit.replaced_rows, 2);
        Ok(())
    }

    #[test]
    fn native_dialog_tree_compiles_and_verifies_in_an_isolated_process() {
        const CHILD: &str = "IBCMD_RS_DIALOG_TEST_PLATFORM";
        let platform = match std::env::var(CHILD) {
            Ok(platform) => platform,
            Err(_) => {
                for platform in ["8.5.1.1150", "8.3.27.2214"] {
                    for case in ["Update", "Defaults"] {
                        let output = std::process::Command::new(std::env::current_exe().unwrap())
                        .args(["--exact", "mssql_extension_tree_load::tests::native_dialog_tree_compiles_and_verifies_in_an_isolated_process", "--nocapture"])
                        .env(CHILD, platform).env("IBCMD_RS_DIALOG_TEST_CASE", case).output().unwrap();
                        assert!(
                            output.status.success(),
                            "{platform}: {}\n{}",
                            String::from_utf8_lossy(&output.stdout),
                            String::from_utf8_lossy(&output.stderr)
                        );
                        assert!(
                            String::from_utf8_lossy(&output.stdout)
                                .lines()
                                .any(|line| line.starts_with(
                                    "test result: ok. 1 passed; 0 failed; 0 ignored;"
                                )),
                            "{platform}/{case}: child did not run the exact native fixture test"
                        );
                    }
                }
                return;
            }
        };
        let fixture = std::env::var_os("IBCMD_RS_EXTENSION_TEST_CORPUS")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/1c-fixtures")
            })
            .join("coverage")
            .join(&platform)
            .join("extensions/restructuring");
        let case = std::env::var("IBCMD_RS_DIALOG_TEST_CASE").unwrap_or_else(|_| "Update".into());
        let canonical = fixture
            .join("native")
            .join(format!("CovRestructureDialog{case}"));
        let input_scratch = Scratch::new("dialog-test-input");
        let input = input_scratch.0.clone();
        let from = if case == "Defaults" {
            fixture.join("input/dialog-defaults")
        } else {
            canonical.clone()
        };
        for path in relative_files(&from).unwrap() {
            let destination = input.join(&path);
            std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
            std::fs::copy(from.join(&path), destination).unwrap();
        }
        if case == "Update" {
            let root = std::fs::read_to_string(input.join("Configuration.xml")).unwrap();
            let formatted = root
                .trim_start_matches('\u{feff}')
                .replace("\r\n", "\n")
                .replace('\t', "  ")
                .replace("<Comment/>", "<Comment></Comment>")
                .replace("<Vendor/>", "<Vendor></Vendor>");
            std::fs::write(input.join("Configuration.xml"), formatted).unwrap();
        }
        // The unused palette declaration belongs to the native XML 2.21 envelope.
        if case == "Defaults" && platform.starts_with("8.5.") {
            let descriptor = input.join("DataProcessors/Cov_ImportTools/Forms/ImportDialog.xml");
            let document =
                ibcmd_xml::XmlReader::from_slice(&std::fs::read(&descriptor).unwrap()).unwrap();
            let attributes = document.root().attributes().iter().filter(|attribute| {
                !matches!(attribute.kind(), ibcmd_xml::AttributeKind::Namespace(Some(prefix)) if prefix == "pal")
            }).cloned().collect::<Vec<_>>();
            assert_eq!(attributes.len() + 1, document.root().attributes().len());
            let root = ibcmd_xml::XmlElement::with_parts(
                document.root().name().clone(),
                attributes,
                document.root().children().to_vec(),
            );
            let bytes = ibcmd_xml::XmlWriter::to_vec(
                &document.with_root(root),
                ibcmd_xml::LexicalPolicy::Preserve,
            )
            .unwrap();
            std::fs::write(descriptor, bytes).unwrap();
        }
        let packed = crate::module_blob::decode_base64_mime(
            &std::fs::read_to_string(fixture.join("variants/CovRestructureDialogBaseline.cfe.b64"))
                .unwrap(),
        )
        .unwrap();
        let archive = ibcmd_cf::archive::decode_archive_uniform(
            std::io::Cursor::new(&packed),
            ResourceLimits::for_input_bytes(packed.len() as u64),
            ibcmd_core::artifact::StorageProfileId::parse("mssql-extension-8.3.27").unwrap(),
            ibcmd_core::storage::StorageProvenance::new("generated dialog extension baseline")
                .unwrap(),
            ibcmd_cf::payload::PayloadEncoding::RawDeflate,
        )
        .unwrap();
        let version = if platform.starts_with("8.5.") {
            InfobaseConfigSourceVersion::V2_21
        } else {
            InfobaseConfigSourceVersion::V2_20
        };
        let base = Scratch::new("dialog-test-base");
        let report = crate::mssql_dump::extension::export_extension_entries_to_source(
            "mssql-extension-8.3.27",
            archive
                .image()
                .entries()
                .iter()
                .map(|e| {
                    (
                        e.logical_key().as_str().to_owned(),
                        e.packed_payload().to_vec(),
                    )
                })
                .collect(),
            &base.0,
            false,
            version,
        )
        .unwrap();
        // A CFE manifest is validated above, whereas SQL active images retain
        // only its content rows. Compile exactly that production representation.
        let active = StorageImage::with_retained_byte_limit(
            archive
                .image()
                .entries()
                .iter()
                .filter(|e| e.logical_key().as_str() != "configinfo")
                .cloned()
                .collect(),
            ResourceLimits::for_input_bytes(packed.len() as u64).max_retained_bytes_usize(),
        )
        .unwrap();
        assert_eq!((report.storage.failed, report.storage.opaque), (0, 0));
        let before = std::fs::read_to_string(base.0.join("Configuration.xml")).unwrap();
        let after = std::fs::read_to_string(input.join("Configuration.xml")).unwrap();
        let policy = root_policy(&before, &after, false).unwrap();
        assert_eq!(
            policy.version,
            Some((
                "1.2.0.4".into(),
                if case == "Defaults" {
                    "1.2.0.6".into()
                } else {
                    "1.2.0.5".into()
                }
            ))
        );
        let diff = diff_trees_normalized(&base.0, &input).unwrap();
        let refused = structural_refusals(&diff, true);
        assert!(refused.is_empty(), "{platform}: {refused:?}");
        let edit = compile_tree_edit_from_export(
            &input,
            &active,
            &[],
            &base.0,
            keys_by_output(&report),
            None,
            |image, expected| {
                let warnings = verify_export(image, expected, version, None, None)?;
                let native_check = Scratch::new("dialog-native-compare");
                let report = crate::mssql_dump::extension::export_extension_image_to_source(
                    image,
                    &native_check.0,
                    version,
                    None,
                )?;
                assert_eq!((report.storage.failed, report.storage.opaque), (0, 0));
                let files = |root: &Path| {
                    relative_files(root)
                        .unwrap()
                        .into_iter()
                        .filter(|p| p != CONFIG_DUMP_INFO)
                        .map(|p| (p.clone(), std::fs::read(root.join(p)).unwrap()))
                        .collect::<BTreeMap<_, _>>()
                };
                let want = files(&canonical);
                let got = files(&native_check.0);
                let differ = want
                    .keys()
                    .chain(got.keys())
                    .filter(|p| want.get(*p) != got.get(*p))
                    .collect::<BTreeSet<_>>();
                assert!(
                    differ.is_empty(),
                    "{platform}/{case} native source differences: {differ:?}"
                );
                Ok(warnings)
            },
        )
        .unwrap()
        .edit
        .unwrap();
        assert!(
            edit.changed_files
                .iter()
                .any(|p| p.contains("/Forms/ImportDialog/Ext/Form.xml"))
        );
        assert!(
            edit.compiled_objects
                .iter()
                .any(|p| p.starts_with("DataProcessors/"))
        );
    }
    fn root_review_tree(children: &str, descriptors: &[(&str, &str, &str, &str)]) -> Scratch {
        let root = Scratch::new("root-review");
        std::fs::create_dir_all(&root.0).unwrap();
        std::fs::write(root.0.join("Configuration.xml"), format!("<Configuration><Properties><Version>1.2.0.0</Version></Properties><ChildObjects>{children}</ChildObjects></Configuration>")).unwrap();
        for (path, kind, name, uuid) in descriptors {
            let file = root.0.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file,format!("<MetaDataObject xmlns='http://v8.1c.ru/8.3/MDClasses' version='2.20'><{kind} uuid='{uuid}'><Properties><Name>{name}</Name></Properties></{kind}></MetaDataObject>")).unwrap();
        }
        root
    }
    #[test]
    fn root_review_rejects_unbacked_membership_and_identity_deltas() {
        let a = (
            "CommonModules/A.xml",
            "CommonModule",
            "A",
            "aaaaaaaa-0000-4000-8000-000000000001",
        );
        let b = (
            "CommonModules/B.xml",
            "CommonModule",
            "B",
            "aaaaaaaa-0000-4000-8000-000000000002",
        );
        let old = root_review_tree("<CommonModule>A</CommonModule>", &[a]);
        let mut accepted = Vec::new();
        for (label, children, files) in [
            ("root-only removal", "", vec![a]),
            (
                "root-only rename",
                "<CommonModule>B</CommonModule>",
                vec![a],
            ),
            (
                "missing addition descriptor",
                "<CommonModule>A</CommonModule><CommonModule>B</CommonModule>",
                vec![a],
            ),
            (
                "duplicate membership",
                "<CommonModule>A</CommonModule><CommonModule>A</CommonModule>",
                vec![a],
            ),
            (
                "retained UUID replacement",
                "<CommonModule>A</CommonModule>",
                vec![(a.0, a.1, a.2, b.3)],
            ),
            (
                "addition name mismatch",
                "<CommonModule>A</CommonModule><CommonModule>B</CommonModule>",
                vec![a, (b.0, b.1, "Other", b.3)],
            ),
            (
                "addition aliases retained UUID",
                "<CommonModule>A</CommonModule><CommonModule>B</CommonModule>",
                vec![a, (b.0, b.1, b.2, a.3)],
            ),
        ] {
            let next = root_review_tree(children, &files);
            if require_nonstructural_source_transition(&old.0, &next.0).is_ok() {
                accepted.push(label);
            }
        }
        assert!(
            accepted.is_empty(),
            "unsafe source transitions accepted: {accepted:?}"
        );
    }
    #[test]
    fn root_review_keeps_coordinated_tableless_edits_and_requested_order() {
        let a = (
            "CommonModules/A.xml",
            "CommonModule",
            "A",
            "aaaaaaaa-0000-4000-8000-000000000001",
        );
        let b = (
            "CommonModules/B.xml",
            "CommonModule",
            "B",
            "aaaaaaaa-0000-4000-8000-000000000002",
        );
        let old = root_review_tree("<CommonModule>A</CommonModule>", &[a]);
        for (children, files) in [
            ("", vec![]),
            ("<CommonModule>B</CommonModule>", vec![(b.0, b.1, b.2, a.3)]),
            (
                "<CommonModule>A</CommonModule><CommonModule>B</CommonModule>",
                vec![a, b],
            ),
        ] {
            let next = root_review_tree(children, &files);
            require_nonstructural_source_transition(&old.0, &next.0).unwrap();
        }
        let old = root_review_tree(
            "<CommonModule>A</CommonModule><CommonModule>B</CommonModule>",
            &[a, b],
        );
        let next = root_review_tree(
            "<CommonModule>B</CommonModule><CommonModule>A</CommonModule>",
            &[a, b],
        );
        require_nonstructural_source_transition(&old.0, &next.0).unwrap();
    }
    #[test]
    fn root_review_keeps_http_and_nested_subsystems_tableless() {
        let old = root_review_tree("", &[]);
        let next = root_review_tree(
            "<HTTPService>H</HTTPService><Subsystem>S</Subsystem>",
            &[
                (
                    "HTTPServices/H.xml",
                    "HTTPService",
                    "H",
                    "aaaaaaaa-0000-4000-8000-000000000001",
                ),
                (
                    "Subsystems/S.xml",
                    "Subsystem",
                    "S",
                    "aaaaaaaa-0000-4000-8000-000000000002",
                ),
                (
                    "Subsystems/S/Subsystems/Child.xml",
                    "Subsystem",
                    "Child",
                    "aaaaaaaa-0000-4000-8000-000000000003",
                ),
            ],
        );
        let asset = next
            .0
            .join("Subsystems/S/Subsystems/Child/Ext/CommandInterface.xml");
        std::fs::create_dir_all(asset.parent().unwrap()).unwrap();
        std::fs::write(asset, b"<CommandInterface/>").unwrap();
        require_nonstructural_source_transition(&old.0, &next.0).unwrap();
        std::fs::create_dir_all(next.0.join("Subsystems/S/Other")).unwrap();
        std::fs::write(next.0.join("Subsystems/S/Other/Unknown.xml"), b"unknown").unwrap();
        assert!(require_nonstructural_source_transition(&old.0, &next.0).is_err());
    }
    #[test]
    fn root_review_selected_imports_require_selected_counterparts() {
        let a = (
            "CommonModules/A.xml",
            "CommonModule",
            "A",
            "aaaaaaaa-0000-4000-8000-000000000001",
        );
        let b = (
            "CommonModules/B.xml",
            "CommonModule",
            "B",
            "aaaaaaaa-0000-4000-8000-000000000002",
        );
        let old = root_review_tree("<CommonModule>A</CommonModule>", &[a]);
        let next = root_review_tree(
            "<CommonModule>A</CommonModule><CommonModule>B</CommonModule>",
            &[a, b],
        );
        for (prefixes, valid) in [
            (vec![], true),
            (vec!["Configuration.xml".to_owned()], false),
            (vec!["CommonModules/B".to_owned()], false),
            (
                vec!["Configuration.xml".to_owned(), "CommonModules/B".to_owned()],
                true,
            ),
        ] {
            let mut diff = diff_trees_normalized(&old.0, &next.0).unwrap();
            if !prefixes.is_empty() {
                for files in [&mut diff.changed, &mut diff.added, &mut diff.removed] {
                    files.retain(|p| under_prefixes(p, &prefixes));
                }
            }
            assert_eq!(
                compilation_root_edit(&old.0, &next.0, &diff, &prefixes).is_ok(),
                valid,
                "{prefixes:?}"
            );
        }
        let next = root_review_tree("<CommonModule>B</CommonModule>", &[a]);
        for (root, text) in [(&old.0, "before"), (&next.0, "after")] {
            let file = root.join("CommonModules/A/Ext/Module.bsl");
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        let prefixes = vec!["CommonModules/A/Ext/Module.bsl".to_owned()];
        let mut diff = diff_trees_normalized(&old.0, &next.0).unwrap();
        for files in [&mut diff.changed, &mut diff.added, &mut diff.removed] {
            files.retain(|p| under_prefixes(p, &prefixes));
        }
        compilation_root_edit(&old.0, &next.0, &diff, &prefixes).unwrap();
    }

    #[test]
    fn narrow_form_prefix_pulls_in_owner_descriptor_without_sibling_forms() {
        let root = Scratch::new("nested-form-prefix");
        let owner_path = "InformationRegisters/SampleReg.xml";
        std::fs::create_dir_all(
            root.0
                .join("InformationRegisters/SampleReg/Forms/RecordForm"),
        )
        .unwrap();
        std::fs::write(root.0.join(owner_path), "<MetaDataObject/>").unwrap();
        let full = TreeDiff {
            changed: vec![
                owner_path.to_owned(),
                "InformationRegisters/SampleReg/Forms/OtherForm/Ext/Form.xml".to_owned(),
            ],
            added: vec![
                "InformationRegisters/SampleReg/Forms/RecordForm.xml".to_owned(),
                "InformationRegisters/SampleReg/Forms/RecordForm/Ext/Form.xml".to_owned(),
                "InformationRegisters/SampleReg/Forms/RecordForm/Ext/Form/Module.bsl".to_owned(),
            ],
            removed: Vec::new(),
        };
        let (selected, effective_prefixes) = select_diff_for_prefixes(
            full,
            &["InformationRegisters/SampleReg/Forms/RecordForm".to_owned()],
            &root.0,
        );
        assert_eq!(selected.changed, vec![owner_path.to_owned()]);
        assert_eq!(selected.added.len(), 3);
        assert!(under_prefixes(owner_path, &effective_prefixes));
        assert!(!under_prefixes(
            "InformationRegisters/SampleReg/Forms/OtherForm/Ext/Form.xml",
            &effective_prefixes
        ));
    }
}
