//! #395: a patch stage against a database stages the rows that change, and no others.
//!
//! Until now a patch stage compiled every object of the tree and staged all its rows
//! (9 521 for the БСП, 116 717 for ERP УХ), most of them the very rows the target already
//! holds, written again by another deflate stream and, for forms and modules, by another
//! writer. The platform's own partial import stages what changed and nothing else; the
//! rows that stay are the target's own, to the byte.
//!
//! The target's export narrows the set of rows to compile. A matching Form.xml
//! still needs compilation if the stored handler slots can be lost in export.
//! Compare each candidate with the complete inflated target row, including
//! descriptors compiled by the override and siblings in a shared Ext folder.
//! Only the guard checks the projected import result.
//!
//! Left in whatever the comparison says:
//! * the rows an online update the target has pending publishes under another name
//!   (`BASE_ROW_ALIASES`): the apply replaces them with the plain rows, so they are staged
//!   from the published ones as before;
//! * new objects and objects the guard requires us to stage whole.
//!
//! When a file that differs belongs to no object the stage prepares, nothing is left out
//! (the reason is in the report) and the stage stages everything, as it did.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use rayon::prelude::*;

use super::override_stage::{Plan, RetainedTemplateBodyRemoval};
use super::stage_guard::{Difference, FileDifference, TargetComparison, compare_tree_with_target};
use super::{PreparedCommonModuleObjectStage, PreparedMetadataObjectStage};
use crate::cli::MssqlStageSourceObjectsArgs;
use crate::module_blob::{hex_sha256, inflate_raw};
use crate::source::SourceManifest;
use crate::sql::SqlExec;

/// Environment switch: `1` stages every row of the tree, as a patch stage did before #395.
pub(super) const ALL_ROWS_ENV: &str = "IBCMD_RS_STAGE_ALL_ROWS";

/// What a row of the target's pending online update stands for.
pub(super) enum Pending {
    /// Not a row that update replaces (or it cannot be told).
    No,
    /// The update publishes the very bytes the plain row holds.
    Same,
    /// The update publishes these bytes in place of the plain row's.
    Replaces(Vec<u8>),
}

/// What a prepared row becomes.
enum Fate {
    /// The target's row stays; nothing is staged.
    Stays,
    /// The prepared row is staged.
    Staged,
    /// These bytes are staged, as they are.
    Verbatim(Vec<u8>),
}

/// How much of an object's metadata file the search for its uuid reads.
const HEAD_BYTES: usize = 8192;

/// What the comparison of the tree with the target's export decided.
pub(super) enum Outcome {
    Active(Box<Delta>),
    /// Every row is staged: why.
    Off(String),
}

/// The files of the tree the target's export does not reproduce, and what follows from it.
pub(super) struct Delta {
    /// The tree's paths (relative, `/`, lower case) that differ, sorted.
    differing: Vec<String>,
    differing_set: HashSet<String>,
    /// Layouts that match the export but whose stored bindings need compilation.
    check_layouts: HashSet<String>,
    /// Metadata files (same spelling) whose own files differ.
    dirty_units: HashSet<String>,
    /// Metadata files of the objects the override compiles.
    forced_units: HashSet<String>,
    /// Ids (lower case) of the descriptors the override compiles.
    forced_ids: HashSet<String>,
    /// Every metadata file the stage prepares, and the ones the guard said to stage whole.
    units: HashSet<String>,
    widened_units: HashSet<String>,
    /// Row names (lower case) an online update of the target replaces.
    aliased_rows: HashSet<String>,
    /// Metadata files of the objects with a row in `aliased_rows`.
    aliased_units: HashSet<String>,
    pub stats: DeltaStats,
}

/// What the report says of it.
#[derive(Debug, Clone, Default)]
pub(super) struct DeltaStats {
    /// Files of the tree the target's export compared with, and of them the ones it reproduces.
    pub compared: usize,
    pub identical: usize,
    /// Files of the tree that differ.
    pub differing: usize,
    pub seconds: f64,
    /// Objects the stage does not prepare, and rows it leaves out of the ones it prepares.
    pub objects_left_out: usize,
    pub rows_left_out: usize,
}

fn lower(path: &str) -> String {
    path.replace('\\', "/").to_lowercase()
}

fn relative(root: &Path, path: &Path) -> String {
    lower(&path.strip_prefix(root).unwrap_or(path).to_string_lossy())
}

/// The row names' leading id: `<uuid>` of `<uuid>.0`.
fn row_id(name: &str) -> &str {
    name.split('.').next().unwrap_or(name)
}

/// The uuid of the object a metadata file holds, read from its head:
/// `<MetaDataObject ...><Catalog uuid="...">`.
fn object_uuid(path: &Path) -> Option<String> {
    let mut head = vec![0u8; HEAD_BYTES];
    let mut file = fs::File::open(path).ok()?;
    let mut filled = 0;
    while filled < head.len() {
        let read = file.read(&mut head[filled..]).ok()?;
        if read == 0 {
            break;
        }
        filled += read;
    }
    head.truncate(filled);
    let text = String::from_utf8_lossy(&head);
    let start = text.find("<MetaDataObject")?;
    let after = &text[start..];
    let tag_end = after.find('>')?;
    let object = &after[tag_end + 1..];
    let open = object.find('<')?;
    let tag = &object[open + 1..];
    let close = tag.find('>')?;
    let tag = &tag[..close];
    let at = tag.find("uuid=\"")? + "uuid=\"".len();
    let value = &tag[at..];
    let end = value.find('"')?;
    Some(value[..end].to_lowercase())
}

/// Resolve missing text modules through the surviving descriptor. A binary replacement
/// still supplies the same row. Descriptors of new objects are excluded by the caller.
fn removed_object_modules(
    root: &Path,
    xmls: &[&Path],
    differences: &[FileDifference],
    original: Option<&super::MetadataSourceContext>,
) -> Result<HashSet<String>> {
    let missing = differences
        .iter()
        .filter(|entry| entry.difference == Difference::OnlyInState)
        .map(|entry| lower(&entry.path))
        .filter(|path| path.ends_with("/ext/objectmodule.bsl"))
        .collect::<HashSet<_>>();
    let mut rows = HashSet::new();
    if missing.is_empty() {
        return Ok(rows);
    }
    for xml in xmls {
        let module = xml.with_extension("").join("Ext").join("ObjectModule.bsl");
        if !missing.contains(&relative(root, &module))
            || super::source_module_body_path(module).is_some()
        {
            continue;
        }
        let owner =
            super::parse_simple_metadata_xml_properties(&super::read_stage_source(original, xml)?)?;
        if let Some((suffix, _)) = super::object_module_body_suffixes(&owner.kind)
            .into_iter()
            .find(|(_, file)| *file == "ObjectModule.bsl")
        {
            rows.insert(format!("{}.{suffix}", owner.uuid.to_ascii_lowercase()));
        }
    }
    Ok(rows)
}

/// The complete tree differs only by one body. Its owner and template XML
/// must have been reproduced by the stored-state exporter.
fn removed_catalog_template_body(
    root: &Path,
    manifest: &SourceManifest,
    differences: &[FileDifference],
    original: Option<&super::MetadataSourceContext>,
) -> Result<Option<RetainedTemplateBodyRemoval>> {
    use crate::metadata_model::xml::MetadataXml;

    let [missing] = differences else {
        return Ok(None);
    };
    if missing.difference != Difference::OnlyInState {
        return Ok(None);
    }
    let relative = lower(&missing.path);
    let components = relative.split('/').collect::<Vec<_>>();
    let [
        "catalogs",
        owner,
        "templates",
        template,
        "ext",
        "template.txt",
    ] = components.as_slice()
    else {
        return Ok(None);
    };
    if [*owner, *template]
        .iter()
        .any(|part| part.is_empty() || [".", ".."].contains(part))
    {
        return Ok(None);
    }
    let ext = format!("catalogs/{owner}/templates/{template}/ext/");
    if manifest
        .files
        .iter()
        .any(|file| lower(&file.path).starts_with(&ext))
    {
        return Ok(None);
    }
    let descriptor = |relative: &str| -> Result<MetadataXml> {
        let mut matches = manifest
            .files
            .iter()
            .filter(|file| lower(&file.path) == relative);
        let file = matches
            .next()
            .context("missing retained Template or Catalog descriptor")?;
        ensure!(
            matches.next().is_none(),
            "ambiguous retained Template or Catalog descriptor"
        );
        let bytes = super::read_stage_source(original, &root.join(&file.path))?;
        ensure!(
            hex_sha256(&bytes).eq_ignore_ascii_case(&file.sha256),
            "retained template source changed during import"
        );
        MetadataXml::parse(&bytes)
    };
    let owner_xml = descriptor(&format!("catalogs/{owner}.xml"))?;
    let template_xml = descriptor(&format!("catalogs/{owner}/templates/{template}.xml"))?;
    let catalog = owner_xml.object()?;
    let member = template_xml.object()?;
    let Some(catalog_props) = catalog.child("Properties") else {
        return Ok(None);
    };
    let Some(template_props) = member.child("Properties") else {
        return Ok(None);
    };
    let Some(catalog_name) = catalog_props.child("Name") else {
        return Ok(None);
    };
    let Some(template_name) = template_props.child("Name") else {
        return Ok(None);
    };
    let mut kinds = template_props.children_named("TemplateType");
    if catalog.name != "Catalog"
        || member.name != "Template"
        || lower(catalog_name.text.trim()) != *owner
        || lower(template_name.text.trim()) != *template
        || !kinds
            .next()
            .is_some_and(|kind| kind.text.trim() == "TextDocument")
        || kinds.next().is_some()
        || owner_xml.root.children.len() != 1
        || template_xml.root.children.len() != 1
        || catalog
            .child("ChildObjects")
            .into_iter()
            .flat_map(|children| children.children_named("Template"))
            .filter(|entry| entry.text.trim().to_lowercase() == *template)
            .count()
            != 1
    {
        return Ok(None);
    }
    let id = |node: &crate::metadata_model::xml::Element| -> Result<uuid::Uuid> {
        let id = uuid::Uuid::parse_str(
            node.attr("uuid")
                .context("retained descriptor lacks UUID")?,
        )?;
        ensure!(!id.is_nil(), "retained template identity is nil");
        Ok(id)
    };
    let owner = id(catalog)?;
    let descriptor = id(member)?;
    ensure!(
        owner != descriptor,
        "template descriptor aliases its Catalog owner"
    );
    Ok(Some(RetainedTemplateBodyRemoval { owner, descriptor }))
}

/// Compares the tree with the target's export and decides what the stage leaves out.
///
/// `xmls` are the metadata files the stage would prepare (the patch loop's, after the
/// override took the objects it builds); `aliases` are the rows an online update of the
/// target publishes under another name.
pub(super) fn plan(
    args: &MssqlStageSourceObjectsArgs,
    sql: &SqlExec,
    manifest: &SourceManifest,
    original: Option<&super::MetadataSourceContext>,
    xmls: &[&Path],
    overrides: &mut Plan,
    aliases: &BTreeMap<String, String>,
) -> Result<Outcome> {
    let comparison = compare_tree_with_target(args, sql, manifest, original)?;
    if args.path_prefix.is_empty() {
        overrides.removed_modules =
            removed_object_modules(&args.source_root, xmls, &comparison.differences, original)?;
        overrides.removed_template_body = removed_catalog_template_body(
            &args.source_root,
            manifest,
            &comparison.differences,
            original,
        )?;
    }
    if std::env::var(ALL_ROWS_ENV).is_ok_and(|value| value.trim() == "1") {
        return Ok(Outcome::Off(format!("{ALL_ROWS_ENV}=1")));
    }
    let mut outcome = plan_for_comparison(&args.source_root, xmls, overrides, aliases, comparison)?;
    if let Outcome::Active(delta) = &mut outcome {
        delta.check_form_slots(
            &args.source_root,
            manifest.files.iter().map(|file| file.path.as_str()),
            original,
            aliases,
            super::prefetched_base_rows(&args.database),
        )?;
    }
    Ok(outcome)
}

pub(super) fn plan_for_comparison(
    root: &Path,
    xmls: &[&Path],
    overrides: &mut Plan,
    aliases: &BTreeMap<String, String>,
    comparison: TargetComparison,
) -> Result<Outcome> {
    let mut units = xmls
        .iter()
        .map(|xml| relative(root, xml))
        .collect::<HashSet<_>>();
    units.extend(overrides.added.iter().map(|file| lower(file)));
    units.extend(overrides.changed.iter().map(|(_, file)| lower(file)));

    let mut differing = comparison
        .differences
        .iter()
        // A file the tree lacks belongs to what the plan removes or the guard refuses.
        .filter(|difference| difference.difference != Difference::OnlyInState)
        .map(|difference| lower(&difference.path))
        .collect::<Vec<_>>();
    differing.sort();
    differing.dedup();

    let mut dirty_units = HashSet::new();
    for path in &differing {
        // The nearest object that owns the file: itself, else the metadata file named as the
        // deepest folder above it; the configuration's own files are those of `Ext`.
        let mut owner = units.contains(path).then(|| path.clone());
        let mut folder = path.as_str();
        while owner.is_none() {
            let Some(cut) = folder.rfind('/') else { break };
            folder = &folder[..cut];
            let candidate = format!("{folder}.xml");
            if units.contains(&candidate) {
                owner = Some(candidate);
            }
        }
        if owner.is_none() && path.starts_with("ext/") && units.contains("configuration.xml") {
            owner = Some("configuration.xml".to_string());
        }
        match owner {
            Some(owner) => {
                dirty_units.insert(owner);
            }
            None => {
                return Ok(Outcome::Off(format!(
                    "no object of the stage owns the file {path}"
                )));
            }
        }
    }

    let aliased_rows = aliases
        .keys()
        .map(|name| name.to_lowercase())
        .collect::<HashSet<_>>();
    let aliased_ids = aliased_rows
        .iter()
        .map(|name| row_id(name).to_string())
        .collect::<HashSet<_>>();
    let aliased_units = if aliased_ids.is_empty() {
        HashSet::new()
    } else {
        let owned = xmls
            .iter()
            .map(|xml| (relative(root, xml), xml.to_path_buf()))
            .collect::<Vec<_>>();
        crate::parallel::install_io_bound(|| {
            owned
                .par_iter()
                .filter(|(_, xml)| object_uuid(xml).is_some_and(|uuid| aliased_ids.contains(&uuid)))
                .map(|(unit, _)| unit.clone())
                .collect::<HashSet<_>>()
        })?
    };

    let differing_set = differing.iter().cloned().collect::<HashSet<_>>();
    // The descriptor-only comparison can report differences that disappear in
    // the full export, which resolves cross-object references in context.
    // Keep the stored descriptor bytes whenever that export reproduces its XML.
    overrides
        .changed
        .retain(|(_, file)| differing_set.contains(&lower(file)));
    let forced_units = overrides
        .changed
        .iter()
        .map(|(_, file)| lower(file))
        .collect();
    let forced_ids = overrides
        .changed
        .iter()
        .map(|(id, _)| id.to_lowercase())
        .collect();
    Ok(Outcome::Active(Box::new(Delta {
        stats: DeltaStats {
            compared: comparison.compared,
            identical: comparison.identical,
            differing: differing.len(),
            seconds: comparison.seconds,
            ..DeltaStats::default()
        },
        differing,
        differing_set,
        check_layouts: HashSet::new(),
        dirty_units,
        forced_units,
        forced_ids,
        units,
        widened_units: HashSet::new(),
        aliased_rows,
        aliased_units,
    })))
}

/// The nearest folder named `Ext` above a tree path (`a/b/ext/c/d.xml` -> `a/b/ext`).
fn ext_folder(path: &str) -> Option<&str> {
    let mut end = path.len();
    while let Some(cut) = path[..end].rfind('/') {
        end = cut;
        if path[..end].rsplit('/').next() == Some("ext") {
            return Some(&path[..end]);
        }
    }
    None
}

/// Compare complete records, including slots omitted in XML. Deflate streams
/// can differ. A truncated stream or trailing data cannot prove a match.
pub(crate) fn same_body(stored: &[u8], compiled: &[u8]) -> bool {
    use ibcmd_restructure::configuration_service::{
        inflate_complete_row, inflate_complete_row_bounded,
    };
    let Ok(plain) = inflate_complete_row(compiled) else {
        return false;
    };
    inflate_complete_row_bounded(stored, plain.len()).is_ok_and(|base| base == plain)
}

/// Ordinary XML omits the call type. Its implicit Before is unambiguous
/// only for single default bindings, including those on nested controls.
/// An unrecognized envelope or command cannot establish that shortcut.
pub(crate) fn default_handler_slots(blob: &[u8]) -> bool {
    handler_slot_defaults(blob) == Some(true)
}

pub(crate) fn handler_slot_defaults(blob: &[u8]) -> Option<bool> {
    visit_bindings(blob, |_, _, _| {})
}

/// Return whether all slots are default. Never infer a slot from a failed parse.
fn visit_bindings(blob: &[u8], mut visit: impl FnMut(&str, &str, &'static str)) -> Option<bool> {
    use ibcmd_1c_text::{
        register_brace_jumps, scan_1c_braced_value, split_1c_braced_fields as fields,
    };
    use ibcmd_form_schema::{
        FormBodyEnvelopeSchema, FormBodyFieldRole, FormCommandActionCallType, FormCommandSchema,
        FormEventCollectionSchema, form_body_section_records,
    };
    let bytes = ibcmd_restructure::configuration_service::inflate_complete_row(blob).ok()?;
    let plain = std::str::from_utf8(&bytes)
        .ok()?
        .trim_start_matches('\u{feff}')
        .trim();
    let _jumps = register_brace_jumps([plain]);
    if scan_1c_braced_value(plain, 0)? != plain.len() {
        return None;
    }
    let envelope = fields(plain, 0)?;
    let schema = FormBodyEnvelopeSchema::from_raw(envelope.first()?, envelope.len())?;
    let section = |role| {
        let index = schema.roles().iter().position(|&r| r == role)?;
        envelope.get(index).copied()
    };
    let mut defaults = true;
    let mut binding = |owner: &str, handler: &str, code: &str, first: bool| {
        let mode = FormCommandActionCallType::from_slot_code(code.trim())?;
        defaults &= first && mode == FormCommandActionCallType::Before;
        if handler.trim() != r#""""# {
            visit(owner.trim(), handler.trim(), mode.xml_name());
        }
        Some(())
    };
    let commands = fields(section(FormBodyFieldRole::Commands)?, 0)?;
    let span = form_body_section_records(FormBodyFieldRole::Commands, &commands)?;
    for command in &commands[span] {
        let record = fields(command, 0)?;
        for (index, (handler, code)) in FormCommandSchema::initial_bindings(&record)?.enumerate() {
            binding(
                record[FormCommandSchema::NAME_SLOT],
                handler,
                code,
                index == 0,
            )?;
        }
    }
    let root = fields(section(FormBodyFieldRole::Layout)?, 0)?;
    schema.root_kind(root.first()?)?;
    let mut layouts = vec![root];
    while let Some(members) = layouts.pop() {
        if let Some(events) =
            FormEventCollectionSchema::stored(&members, ibcmd_form_body::CALL_TYPES.len())
        {
            for slot in events.bindings() {
                binding(
                    members[slot.event],
                    members[slot.handler],
                    members[slot.code],
                    slot.first,
                )?;
            }
        }
        for member in members.into_iter().filter(|s| s.starts_with('{')) {
            layouts.push(fields(member, 0)?);
        }
    }
    Some(defaults)
}

/// Count by command name or event identifier and handler. A single handler
/// can serve multiple commands, or the same event on multiple controls.
type SlotCounts = BTreeMap<(String, String, &'static str), usize>;

fn named_slots(blob: &[u8]) -> Option<SlotCounts> {
    let mut slots = BTreeMap::new();
    visit_bindings(blob, |owner, handler, mode| {
        *slots
            .entry((owner.to_owned(), handler.to_owned(), mode))
            .or_default() += 1;
    })?;
    Some(slots)
}

pub(super) fn slot_warning(path: &str, stored: &[u8], compiled: Option<&[u8]>) -> Option<String> {
    let Some(old) = named_slots(stored) else {
        return compiled.filter(|blob| !same_body(stored, blob)).map(|_| {
            format!("{path}: тело формы заменено. Не удалось определить прежние типы вызова обработчиков")
        });
    };
    let new = match compiled {
        Some(blob) => Some(named_slots(blob)?),
        None => None,
    };
    let mut modes = std::collections::BTreeSet::new();
    for (key, count) in &old {
        let (owner, name, mode) = key;
        if *mode == "Before" {
            continue;
        }
        if let Some(new) = &new {
            let before = (owner.clone(), name.clone(), "Before");
            if new.get(key) >= Some(count) || new.get(&before) <= old.get(&before) {
                continue;
            }
        }
        modes.insert(*mode);
    }
    if modes.is_empty() {
        return None;
    }
    let modes = modes.into_iter().collect::<Vec<_>>().join(", ");
    Some(if compiled.is_some() {
        format!("{path}: тип вызова обработчиков изменён с {modes} на Before")
    } else {
        format!("{path}: не удалось собрать форму. Сохранён тип вызова {modes}")
    })
}

struct FormWarning {
    message: String,
    retained: bool,
}

/// Evidence from the export comparison, scoped to one compilation attempt.
/// A rejected writer may retain a known binding only for this exact source.
pub(crate) struct FormImports {
    root: std::path::PathBuf,
    matching: HashMap<String, (String, bool)>,
    warnings: std::sync::Mutex<BTreeMap<String, FormWarning>>,
}

impl FormImports {
    pub(crate) fn new(root: &Path) -> Self {
        Self {
            root: root.into(),
            matching: HashMap::new(),
            warnings: Default::default(),
        }
    }

    pub(crate) fn record_match(&mut self, path: &str, digest: String, module_changed: bool) {
        self.matching.insert(path.into(), (digest, module_changed));
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// Check the matched external source before translating its references.
    pub(crate) fn matched_module_change(&self, path: &str, xml: &[u8]) -> Result<Option<bool>> {
        let Some((digest, module_changed)) = self.matching.get(path) else {
            return Ok(None);
        };
        ensure!(
            digest.eq_ignore_ascii_case(&hex_sha256(xml)),
            "{path} changed after comparison with the base"
        );
        Ok(Some(*module_changed))
    }

    pub(super) fn finish(
        &self,
        path: &Path,
        xml: &[u8],
        stored: &[u8],
        module: Option<&[u8]>,
        compiled: Result<Vec<u8>>,
    ) -> Result<Vec<u8>> {
        let path = super::source_relative_path(&self.root, path);
        match compiled {
            Ok(blob) => {
                self.record_reset(&path, stored, &blob);
                Ok(blob)
            }
            Err(error) => {
                let Some((digest, module_changed)) = self.matching.get(&path) else {
                    return Err(error);
                };
                if !digest.eq_ignore_ascii_case(&hex_sha256(xml))
                    || super::explicit_handler_slots(xml)?
                {
                    return Err(error);
                }
                let Some(message) = slot_warning(&path, stored, None) else {
                    return Err(error);
                };
                let blob = if *module_changed {
                    let text = module.context("missing changed form module")?;
                    let text = crate::load::module_text_from_bytes(text, &path)
                        .map_err(anyhow::Error::msg)?;
                    crate::module_blob::pack_form_body_blob_from_module_text(stored, &text)?.blob
                } else {
                    stored.to_vec()
                };
                self.warnings.lock().unwrap().insert(
                    path,
                    FormWarning {
                        message,
                        retained: true,
                    },
                );
                Ok(blob)
            }
        }
    }

    pub(crate) fn record_reset(&self, path: &str, stored: &[u8], compiled: &[u8]) {
        if self.warnings.lock().unwrap().contains_key(path) {
            return;
        }
        if let Some(message) = slot_warning(path, stored, Some(compiled)) {
            self.warnings.lock().unwrap().insert(
                path.to_owned(),
                FormWarning {
                    message,
                    retained: false,
                },
            );
        }
    }

    pub(crate) fn retained_layouts(&self) -> std::collections::BTreeSet<String> {
        self.warnings
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, warning)| warning.retained)
            .map(|(path, _)| path.clone())
            .collect()
    }

    pub(crate) fn warnings_for(&self, include: impl Fn(&str) -> bool) -> Vec<String> {
        self.warnings
            .lock()
            .unwrap()
            .iter()
            .filter(|(path, _)| include(path))
            .map(|(_, warning)| warning.message.clone())
            .collect()
    }
}

impl Delta {
    pub(super) fn form_imports(&self, root: &Path, manifest: &SourceManifest) -> FormImports {
        let mut forms = FormImports::new(root);
        if !self.check_layouts.is_empty() {
            for file in &manifest.files {
                let Some(folder) = file.path.strip_suffix("/Ext/Form.xml") else {
                    continue;
                };
                let ext = format!("{}/ext/form", lower(folder));
                if self.check_layouts.contains(&lower(&file.path))
                    && !self.differs_under(&format!("{ext}/items"))
                {
                    forms.record_match(
                        &file.path,
                        file.sha256.clone(),
                        self.differing_set.contains(&format!("{ext}/module.bsl")),
                    );
                }
            }
        }
        forms
    }

    /// Check matching layouts independently of the XML digest shortcut. A
    /// hidden slot concerns only the layout row, not the rest of its Ext.
    pub(super) fn check_form_slots<'a>(
        &mut self,
        root: &Path,
        paths: impl IntoIterator<Item = &'a str>,
        original: Option<&super::MetadataSourceContext>,
        aliases: &BTreeMap<String, String>,
        stored: Option<&HashMap<String, Arc<Vec<u8>>>>,
    ) -> Result<()> {
        let layouts = paths
            .into_iter()
            .filter_map(|path| {
                let folder = path.strip_suffix("/Ext/Form.xml")?;
                let descriptor = format!("{folder}.xml");
                let unit = lower(&descriptor);
                let file = lower(path);
                (self.units.contains(&unit) && !self.differing_set.contains(&file))
                    .then_some((descriptor, unit, file))
            })
            .collect::<Vec<_>>();
        if layouts.is_empty() {
            return Ok(());
        }
        let check = crate::parallel::install(|| {
            layouts
                .into_par_iter()
                .map(|(descriptor, unit, file)| {
                    let xml = super::read_stage_source(original, &root.join(descriptor))?;
                    let owner = super::parse_simple_metadata_xml_properties(&xml)?;
                    let name = format!("{}.0", owner.uuid);
                    let published = aliases.get(&name).unwrap_or(&name);
                    let defaults =
                        stored
                            .and_then(|rows| rows.get(published))
                            .is_some_and(|blob| {
                                blob.len() < super::CONFIG_ROW_PART_BYTES
                                    && default_handler_slots(blob)
                            });
                    Ok((!defaults).then_some((unit, file)))
                })
                .collect::<Result<Vec<_>>>()
        })??;
        for (unit, file) in check.into_iter().flatten() {
            self.dirty_units.insert(unit);
            self.check_layouts.insert(file);
        }
        Ok(())
    }

    /// The bulk prefetch only has part zero. Never infer equality across a
    /// part boundary or compare against the plain row of a pending update.
    fn matches_stored(
        &self,
        id: &str,
        compiled: &[u8],
        stored: Option<&HashMap<String, Arc<Vec<u8>>>>,
    ) -> bool {
        !self.aliased_rows.contains(&id.to_lowercase())
            && stored.and_then(|rows| rows.get(id)).is_some_and(|base| {
                base.len() < super::CONFIG_ROW_PART_BYTES && same_body(base, compiled)
            })
    }

    /// Whether the stage has to prepare the object whose metadata file this is.
    pub(super) fn prepares(&self, root: &Path, xml: &Path) -> bool {
        let unit = relative(root, xml);
        self.dirty_units.contains(&unit)
            || self.forced_units.contains(&unit)
            || self.aliased_units.contains(&unit)
            || self.widened_units.contains(&unit)
    }

    /// The metadata file of the object that owns a file of the tree: the file itself, else the
    /// one named as the deepest folder above it; the configuration owns the files of the root
    /// `Ext`.
    fn owner_of(&self, path: &str) -> Option<String> {
        if self.units.contains(path) {
            return Some(path.to_string());
        }
        let mut folder = path;
        while let Some(cut) = folder.rfind('/') {
            folder = &folder[..cut];
            let candidate = format!("{folder}.xml");
            if self.units.contains(&candidate) {
                return Some(candidate);
            }
        }
        (path.starts_with("ext/") && self.units.contains("configuration.xml"))
            .then(|| "configuration.xml".to_string())
    }

    /// The guard found files of the staged state that differ from the tree: the objects that
    /// own them are staged whole from the tree from now on. `false` when that adds nothing.
    pub(super) fn widen(&mut self, differences: &[FileDifference]) -> bool {
        let before = self.widened_units.len();
        for difference in differences {
            if let Some(owner) = self.owner_of(&lower(&difference.path)) {
                self.widened_units.insert(owner);
            }
        }
        self.widened_units.len() > before
    }

    /// Whether a file of the tree under `folder` differs.
    fn differs_under(&self, folder: &str) -> bool {
        let prefix = format!("{folder}/");
        let at = self
            .differing
            .partition_point(|path| path.as_str() < prefix.as_str());
        self.differing
            .get(at)
            .is_some_and(|path| path.starts_with(&prefix))
    }

    /// What becomes of the descriptor row of the object with this metadata file and id.
    fn descriptor_fate(
        &self,
        root: &Path,
        xml: &Path,
        id: &str,
        built: &HashSet<String>,
        pending: &dyn Fn(&str) -> Pending,
    ) -> Fate {
        let unit = relative(root, xml);
        let lower = id.to_lowercase();
        if self.differing_set.contains(&unit)
            || self.forced_units.contains(&unit)
            || self.forced_ids.contains(&lower)
            || built.contains(&lower)
        {
            return Fate::Staged;
        }
        self.pending_fate(&lower, id, pending)
    }

    /// What becomes of a body row read from this file: it stays the target's while nothing in
    /// the `Ext` folder it comes from differs. A row of no `Ext` folder, or of a file outside
    /// the tree, is staged.
    fn body_fate(
        &self,
        root: &Path,
        body_id: &str,
        path: &Path,
        pending: &dyn Fn(&str) -> Pending,
    ) -> Fate {
        self.body_fate_in_scope(root, body_id, path, None, pending)
    }

    /// A module-only object edit does not rebuild unchanged sibling bodies. All other
    /// routes retain the existing Ext grouping, including combined form/help assets.
    fn body_fate_in_scope(
        &self,
        root: &Path,
        body_id: &str,
        path: &Path,
        module_only_ext: Option<&str>,
        pending: &dyn Fn(&str) -> Pending,
    ) -> Fate {
        if !path.starts_with(root) {
            return Fate::Staged;
        }
        let file = relative(root, path);
        let Some(ext) = ext_folder(&file) else {
            return Fate::Staged;
        };
        if self.differing_set.contains(&file)
            || self.check_layouts.contains(&file)
            || (module_only_ext != Some(ext) && self.differs_under(ext))
        {
            return Fate::Staged;
        }
        self.pending_fate(&body_id.to_lowercase(), body_id, pending)
    }

    /// Keep siblings when every edit in the owner is to an independently
    /// published module. An override or a widened owner keeps the old route.
    fn module_only_ext(
        &self,
        root: &Path,
        object: &PreparedMetadataObjectStage,
        built: &HashSet<String>,
    ) -> Option<String> {
        if !object.xml.starts_with(root) {
            return None;
        }
        let unit = relative(root, &object.xml);
        let id = object.object_id.to_lowercase();
        if self.differing_set.contains(&unit)
            || self.forced_units.contains(&unit)
            || self.forced_ids.contains(&id)
            || built.contains(&id)
            || self.widened_units.contains(&unit)
            || self.aliased_rows.contains(&id)
        {
            return None;
        }
        let (prefix, ext, modules) = if unit == "configuration.xml" {
            use crate::compiler::families::assets::{SourceAssetRegistry, SourceAssetRole};
            let modules = [
                SourceAssetRole::OrdinaryApplicationModule,
                SourceAssetRole::ExternalConnectionModule,
                SourceAssetRole::ManagedApplicationModule,
                SourceAssetRole::SessionModule,
            ]
            .into_iter()
            .map(|role| {
                SourceAssetRegistry
                    .route("Configuration", role)
                    .expect("registered application module")
                    .relative_path()
                    .to_ascii_lowercase()
            })
            .collect::<Vec<_>>();
            ("ext/".to_owned(), "ext".to_owned(), modules)
        } else {
            let folder = unit.strip_suffix(".xml")?;
            let ext = format!("{folder}/ext");
            let modules = ["objectmodule.bsl", "managermodule.bsl"]
                .into_iter()
                .map(|file| format!("{ext}/{file}"))
                .collect();
            (format!("{folder}/"), ext, modules)
        };
        let mut found = false;
        for file in self
            .differing
            .iter()
            .filter(|file| file.starts_with(&prefix))
        {
            if !modules.contains(file) {
                return None;
            }
            found = true;
        }
        found.then_some(ext)
    }

    /// A row the tree does not change: the target's own, unless an online update of the target
    /// is pending on it -- the apply then leaves the plain row in place of the published one, so
    /// the published bytes are staged (the platform's own apply publishes them the same way).
    fn pending_fate(&self, lower: &str, id: &str, pending: &dyn Fn(&str) -> Pending) -> Fate {
        if !self.aliased_rows.contains(lower) {
            return Fate::Stays;
        }
        match pending(id) {
            Pending::Same => Fate::Stays,
            Pending::Replaces(bytes) => Fate::Verbatim(bytes),
            Pending::No => Fate::Staged,
        }
    }

    /// Takes out of a prepared object the rows the target keeps; `false` when none is left.
    /// `built` are the ids (lower case) whose descriptors the override compiled.
    pub(super) fn trim_object(
        &mut self,
        root: &Path,
        object: &mut PreparedMetadataObjectStage,
        built: &HashSet<String>,
        pending: &dyn Fn(&str) -> Pending,
        stored: Option<&HashMap<String, Arc<Vec<u8>>>>,
    ) -> bool {
        if self.widened_units.contains(&relative(root, &object.xml)) {
            return true;
        }
        let before = usize::from(!object.metadata_blob.is_empty()) + object.body_rows.len();
        let module_only_ext = self.module_only_ext(root, object, built);
        match self.descriptor_fate(root, &object.xml, &object.object_id, built, pending) {
            Fate::Stays => {
                object.metadata_blob = Vec::new();
                object.metadata_blob_sha256.clear();
                object.metadata_plain_bytes = 0;
            }
            Fate::Staged => {}
            Fate::Verbatim(bytes) => {
                object.metadata_plain_bytes = inflate_raw(&bytes).map_or(0, |plain| plain.len());
                object.metadata_blob_sha256 = hex_sha256(&bytes);
                object.metadata_blob = bytes;
            }
        }
        let bodies = std::mem::take(&mut object.body_rows);
        for mut body in bodies {
            match self.body_fate_in_scope(
                root,
                &body.body_id,
                &body.path,
                module_only_ext.as_deref(),
                pending,
            ) {
                Fate::Stays => {}
                Fate::Staged => object.body_rows.push(body),
                Fate::Verbatim(bytes) => {
                    body.blob_sha256 = hex_sha256(&bytes);
                    body.blob = bytes;
                    object.body_rows.push(body);
                }
            }
        }
        self.trim_matching_rows(object, before, stored)
    }

    /// A rebuilt existing object bypasses the XML filter. It still has the
    /// same row-level equality rule as an ordinary patch.
    pub(super) fn trim_rebuilt(
        &mut self,
        root: &Path,
        object: &mut PreparedMetadataObjectStage,
        stored: Option<&HashMap<String, Arc<Vec<u8>>>>,
    ) -> bool {
        if self.widened_units.contains(&relative(root, &object.xml)) {
            return true;
        }
        let before = usize::from(!object.metadata_blob.is_empty()) + object.body_rows.len();
        self.trim_matching_rows(object, before, stored)
    }

    fn trim_matching_rows(
        &mut self,
        object: &mut PreparedMetadataObjectStage,
        before: usize,
        stored: Option<&HashMap<String, Arc<Vec<u8>>>>,
    ) -> bool {
        if !object.metadata_blob.is_empty()
            && self.matches_stored(&object.object_id, &object.metadata_blob, stored)
        {
            object.metadata_blob.clear();
            object.metadata_blob_sha256.clear();
            object.metadata_plain_bytes = 0;
        }
        object
            .body_rows
            .retain(|body| !self.matches_stored(&body.body_id, &body.blob, stored));
        let left = usize::from(!object.metadata_blob.is_empty()) + object.body_rows.len();
        self.stats.rows_left_out += before - left;
        left > 0
    }

    /// As [`Delta::trim_object`], for a common module.
    pub(super) fn trim_module(
        &mut self,
        root: &Path,
        module: &mut PreparedCommonModuleObjectStage,
        built: &HashSet<String>,
        pending: &dyn Fn(&str) -> Pending,
        stored: Option<&HashMap<String, Arc<Vec<u8>>>>,
    ) -> bool {
        if self.widened_units.contains(&relative(root, &module.xml)) {
            return true;
        }
        let before = module.row_count();
        match self.descriptor_fate(root, &module.xml, &module.module_id, built, pending) {
            Fate::Stays => {
                module.metadata_blob = Vec::new();
                module.metadata_blob_sha256.clear();
                module.metadata_plain_bytes = 0;
            }
            Fate::Staged => {}
            Fate::Verbatim(bytes) => {
                module.metadata_plain_bytes = inflate_raw(&bytes).map_or(0, |plain| plain.len());
                module.metadata_blob_sha256 = hex_sha256(&bytes);
                module.metadata_blob = bytes;
            }
        }
        if module.has_module_body {
            match self.body_fate(root, &module.module_body_id, &module.text, pending) {
                Fate::Stays => module.has_module_body = false,
                Fate::Staged => {}
                Fate::Verbatim(bytes) => {
                    module.module_blob_sha256 = hex_sha256(&bytes);
                    module.module_blob = bytes;
                }
            }
        }
        if module.stages_metadata_row()
            && self.matches_stored(&module.module_id, &module.metadata_blob, stored)
        {
            module.metadata_blob.clear();
            module.metadata_blob_sha256.clear();
            module.metadata_plain_bytes = 0;
        }
        if module.has_module_body
            && self.matches_stored(&module.module_body_id, &module.module_blob, stored)
        {
            module.has_module_body = false;
        }
        let left = module.row_count();
        self.stats.rows_left_out += before - left;
        left > 0
    }

    /// Counts the objects the stage did not prepare.
    pub(super) fn count_left_out(&mut self, objects: usize) {
        self.stats.objects_left_out += objects;
    }

    /// Starts the counts of an attempt over.
    pub(super) fn reset_left_out(&mut self) {
        self.stats.objects_left_out = 0;
        self.stats.rows_left_out = 0;
    }
}

#[cfg(test)]
impl Delta {
    /// A comparison that found these files (lower case, `/`) different, these metadata
    /// files carried by the override and these rows replaced by a pending update.
    pub(super) fn for_test(differing: &[&str], forced: &[&str], aliased: &[&str]) -> Self {
        let mut differing = differing.iter().map(|p| p.to_string()).collect::<Vec<_>>();
        differing.sort();
        Self {
            differing_set: differing.iter().cloned().collect(),
            check_layouts: HashSet::new(),
            differing,
            dirty_units: HashSet::new(),
            forced_units: forced.iter().map(|p| p.to_string()).collect(),
            forced_ids: HashSet::new(),
            units: HashSet::new(),
            widened_units: HashSet::new(),
            aliased_rows: aliased.iter().map(|p| p.to_string()).collect(),
            aliased_units: HashSet::new(),
            stats: DeltaStats::default(),
        }
    }

    /// The metadata files (lower case, `/`) the stage prepares.
    pub(super) fn with_units(mut self, units: &[&str]) -> Self {
        self.units = units.iter().map(|unit| unit.to_string()).collect();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn delta(differing: &[&str], forced: &[&str], aliased: &[&str]) -> Delta {
        Delta::for_test(differing, forced, aliased)
    }

    #[test]
    fn retaining_a_form_requires_a_complete_matching_record() {
        use flate2::{Compression, write::DeflateEncoder};
        use std::io::Write;

        let compiled = crate::module_blob::deflate_raw(b"record").unwrap();
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::none());
        encoder.write_all(b"record").unwrap();
        let stored = encoder.finish().unwrap();
        assert_ne!(stored, compiled);
        assert!(same_body(&stored, &compiled));
        let different = crate::module_blob::deflate_raw(b"record+").unwrap();
        assert!(same_body(&compiled, &compiled));
        assert!(!same_body(&different, &compiled));
        assert!(!same_body(&compiled[..compiled.len() - 1], &compiled));
        let mut trailing = compiled.clone();
        trailing.push(0);
        assert!(!same_body(&trailing, &compiled));
        assert!(!same_body(&compiled, &trailing));
    }

    #[test]
    fn rebuilt_rows_still_respect_aliases_and_widening() {
        let root = Path::new("R");
        let mut object = module_object();
        object.metadata_blob = crate::module_blob::deflate_raw(b"descriptor").unwrap();
        object.body_rows.truncate(1);
        object.body_rows[0].blob = crate::module_blob::deflate_raw(b"module").unwrap();
        let stored = HashMap::from([
            ("owner".into(), Arc::new(object.metadata_blob.clone())),
            ("owner.0".into(), Arc::new(object.body_rows[0].blob.clone())),
        ]);
        let mut ordinary = delta(&[], &[], &[]).with_units(&["catalogs/x.xml"]);
        assert!(!ordinary.trim_rebuilt(root, &mut object.clone(), Some(&stored)));
        let mut pending = delta(&[], &[], &["owner.0"]);
        let mut aliased = object.clone();
        assert!(pending.trim_rebuilt(root, &mut aliased, Some(&stored)));
        assert!(aliased.metadata_blob.is_empty());
        assert_eq!(aliased.body_rows.len(), 1);
        assert!(ordinary.widen(&[FileDifference {
            path: "Catalogs/X.xml".into(),
            difference: Difference::OnlyInTree,
        }]));
        assert!(ordinary.trim_rebuilt(root, &mut object, Some(&stored)));
        assert!(!object.metadata_blob.is_empty());
        assert_eq!(object.body_rows.len(), 1);
    }

    #[test]
    fn delta_only_compiles_descriptors_the_target_did_not_reproduce() {
        let root = Path::new("tree");
        let edited = root.join("Catalogs/Edited.xml");
        let unchanged = root.join("Reports/Unchanged.xml");
        let mut overrides = Plan::default();
        overrides.changed = vec![
            ("edited".into(), "Catalogs/Edited.xml".into()),
            ("unchanged".into(), "Reports/Unchanged.xml".into()),
        ];
        let comparison = TargetComparison {
            differences: vec![FileDifference {
                path: "Catalogs/Edited.xml".into(),
                difference: Difference::Changed { leaves: vec![] },
            }],
            compared: 2,
            identical: 1,
            seconds: 0.0,
        };
        let Outcome::Active(delta) = plan_for_comparison(
            root,
            &[&edited, &unchanged],
            &mut overrides,
            &BTreeMap::new(),
            comparison,
        )
        .unwrap() else {
            panic!("the edited file is owned by a staged object");
        };

        assert!(delta.prepares(root, &edited));
        assert!(!delta.prepares(root, &unchanged));
        assert_eq!(overrides.changed.len(), 1);
        assert_eq!(overrides.changed[0].0, "edited");
    }

    #[test]
    fn missing_object_module_removes_only_the_retained_owners_body() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/eds-matrix");
        let xml = root.join("Catalogs/Справочник1.xml");
        let differences = [
            "Catalogs/Справочник1/Ext/ObjectModule.bsl",
            "Catalogs/Справочник1/Ext/ManagerModule.bsl",
            "Catalogs/Other/Ext/ObjectModule.bsl",
        ]
        .map(|path| FileDifference {
            path: path.into(),
            difference: Difference::OnlyInState,
        });
        let rows = removed_object_modules(&root, &[&xml], &differences, None).unwrap();
        assert_eq!(
            rows,
            HashSet::from(["f9c81679-fe0f-428b-a0d5-5137e68c2913.0".into()])
        );
    }

    #[test]
    fn retained_catalog_text_template_can_only_omit_its_own_body() {
        let root =
            std::env::temp_dir().join(format!("ibcmd-template-omission-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join("Catalogs/Owner/Templates/Print/Ext")).unwrap();
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let owner_id = uuid::Uuid::from_u128(1);
        let template_id = uuid::Uuid::from_u128(2);
        let owner_xml = |children: &str| {
            format!(
                "<MetaDataObject><Catalog uuid=\"{owner_id}\"><Properties><Name>Owner</Name></Properties><ChildObjects>{children}</ChildObjects></Catalog></MetaDataObject>"
            )
        };
        let template_xml = |kind: &str| {
            format!(
                "<MetaDataObject><Template uuid=\"{template_id}\"><Properties><Name>Print</Name><TemplateType>{kind}</TemplateType></Properties></Template></MetaDataObject>"
            )
        };
        let owner = root.join("Catalogs/Owner.xml");
        let template = root.join("Catalogs/Owner/Templates/Print.xml");
        fs::write(&owner, owner_xml("<Template>Print</Template>")).unwrap();
        fs::write(&template, template_xml("TextDocument")).unwrap();
        let difference = [FileDifference {
            path: "Catalogs/Owner/Templates/Print/Ext/Template.txt".to_owned(),
            difference: Difference::OnlyInState,
        }];
        let detect = || {
            let manifest = crate::source::scan_sources(&root).unwrap();
            removed_catalog_template_body(&root, &manifest, &difference, None).unwrap()
        };
        assert_eq!(
            detect(),
            Some(RetainedTemplateBodyRemoval {
                owner: owner_id,
                descriptor: template_id
            })
        );
        let old_manifest = crate::source::scan_sources(&root).unwrap();
        fs::write(&template, template_xml("BinaryData")).unwrap();
        let changed = removed_catalog_template_body(&root, &old_manifest, &difference, None);
        assert!(
            changed
                .unwrap_err()
                .to_string()
                .contains("retained template source changed during import")
        );
        assert!(detect().is_none());
        fs::write(&template, template_xml("TextDocument")).unwrap();
        fs::write(
            &owner,
            owner_xml("<Template>Print</Template><Template>Print</Template>"),
        )
        .unwrap();
        assert!(detect().is_none());
        fs::write(&owner, owner_xml("<Template>Print</Template>")).unwrap();
        fs::write(
            root.join("Catalogs/Owner/Templates/Print/Ext/Template.bin"),
            b"alternate asset",
        )
        .unwrap();
        assert!(detect().is_none());
    }

    #[test]
    fn the_ext_folder_of_a_file_is_the_nearest_one() {
        assert_eq!(
            ext_folder("catalogs/x/ext/objectmodule.bsl"),
            Some("catalogs/x/ext")
        );
        assert_eq!(
            ext_folder("catalogs/x/commands/c/ext/commandmodule.bsl"),
            Some("catalogs/x/commands/c/ext")
        );
        assert_eq!(
            ext_folder("catalogs/x/forms/f/ext/form/module.bsl"),
            Some("catalogs/x/forms/f/ext")
        );
        assert_eq!(ext_folder("ext/homepageworkarea.xml"), Some("ext"));
        assert_eq!(ext_folder("catalogs/x.xml"), None);
        assert_eq!(ext_folder("catalogs/extra/x.xml"), None);
    }

    fn no_update(_: &str) -> Pending {
        Pending::No
    }

    fn stays(fate: Fate) -> bool {
        matches!(fate, Fate::Stays)
    }

    fn module_object() -> PreparedMetadataObjectStage {
        let root = Path::new("R");
        PreparedMetadataObjectStage {
            object_id: "owner".into(),
            kind: "Catalog".into(),
            xml: root.join("Catalogs/X.xml"),
            properties: crate::module_blob::SimpleMetadataXmlProperties {
                kind: "Catalog".into(),
                uuid: "owner".into(),
                name: "X".into(),
                synonyms: Vec::new(),
                comment: String::new(),
            },
            metadata_plain_bytes: 1,
            metadata_blob: vec![99],
            metadata_blob_sha256: "descriptor".into(),
            body_rows: [
                "ObjectModule.bsl",
                "ManagerModule.bsl",
                "Help/ru.html",
                "RecordSetModule.bsl",
            ]
            .iter()
            .enumerate()
            .map(|(i, file)| super::super::PreparedMetadataBodyStage {
                body_id: format!("owner.{i}"),
                path: root.join(format!("Catalogs/X/Ext/{file}")),
                blob: vec![i as u8],
                blob_sha256: format!("body-{i}"),
            })
            .collect(),
        }
    }

    #[test]
    fn module_only_edit_keeps_unchanged_siblings_byte_exact() {
        for file in ["objectmodule.bsl", "managermodule.bsl"] {
            let mut delta = delta(&[&format!("catalogs/x/ext/{file}")], &[], &[]);
            let mut object = module_object();
            let root = Path::new("R");
            assert!(delta.trim_object(root, &mut object, &HashSet::new(), &no_update, None));
            assert!(object.metadata_blob.is_empty());
            assert_eq!(object.body_rows.len(), 1);
            assert_eq!(
                object.body_rows[0]
                    .path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .to_lowercase(),
                file
            );
            assert_eq!(delta.stats.rows_left_out, 4);
        }
    }

    #[test]
    fn application_module_edit_leaves_other_configuration_bodies_in_place() {
        let root = Path::new("R");
        let mut object = module_object();
        object.kind = "Configuration".to_owned();
        object.xml = root.join("Configuration.xml");
        for (row, file) in object.body_rows.iter_mut().zip([
            "OrdinaryApplicationModule.bsl",
            "ManagedApplicationModule.bsl",
            "Help.xml",
            "ExternalConnectionModule.bsl",
        ]) {
            row.path = root.join("Ext").join(file);
        }
        let mut delta = delta(
            &[
                "ext/managedapplicationmodule.bsl",
                "ext/externalconnectionmodule.bsl",
                "catalogs/other/ext/managermodule.bsl",
            ],
            &[],
            &[],
        );
        assert!(delta.trim_object(root, &mut object, &HashSet::new(), &no_update, None));
        assert!(object.metadata_blob.is_empty());
        assert_eq!(
            object
                .body_rows
                .iter()
                .map(|row| row.body_id.as_str())
                .collect::<Vec<_>>(),
            ["owner.1", "owner.3"]
        );
    }

    #[test]
    fn ordinary_and_session_module_edits_leave_other_configuration_bodies_in_place() {
        let root = Path::new("R");
        let mut object = module_object();
        object.kind = "Configuration".to_owned();
        object.xml = root.join("Configuration.xml");
        for (row, file) in object.body_rows.iter_mut().zip([
            "OrdinaryApplicationModule.bsl",
            "ManagedApplicationModule.bsl",
            "Help.xml",
            "SessionModule.bsl",
        ]) {
            row.path = root.join("Ext").join(file);
        }
        let mut delta = delta(
            &[
                "ext/ordinaryapplicationmodule.bsl",
                "ext/sessionmodule.bsl",
                "catalogs/other/ext/managermodule.bsl",
            ],
            &[],
            &[],
        );
        assert!(delta.trim_object(root, &mut object, &HashSet::new(), &no_update, None));
        assert!(object.metadata_blob.is_empty());
        assert_eq!(
            object
                .body_rows
                .iter()
                .map(|row| row.body_id.as_str())
                .collect::<Vec<_>>(),
            ["owner.0", "owner.3"]
        );
    }

    #[test]
    fn module_only_edit_preserves_pending_sibling_preimages() {
        let mut delta = delta(
            &["catalogs/x/ext/objectmodule.bsl"],
            &[],
            &["owner.1", "owner.2", "owner.3"],
        );
        let mut object = module_object();
        let pending = |id: &str| match id {
            "owner.1" => Pending::Replaces(vec![44, 55]),
            "owner.2" => Pending::Same,
            _ => Pending::No,
        };
        assert!(delta.trim_object(Path::new("R"), &mut object, &HashSet::new(), &pending, None));
        assert_eq!(
            object
                .body_rows
                .iter()
                .map(|body| body.body_id.as_str())
                .collect::<Vec<_>>(),
            ["owner.0", "owner.1", "owner.3"]
        );
        assert_eq!(object.body_rows[1].blob, [44, 55]);
        assert_eq!(object.body_rows[1].blob_sha256, hex_sha256(&[44, 55]));
    }

    #[test]
    fn mixed_or_forced_module_edits_keep_ext_grouping() {
        for extra in [
            "catalogs/x.xml",
            "catalogs/x/ext/help/ru.html",
            "catalogs/x/ext/predefined.xml",
            "catalogs/x/forms/f/ext/form/module.bsl",
            "catalogs/x/templates/t/ext/template.txt",
        ] {
            let mut delta = delta(&["catalogs/x/ext/objectmodule.bsl", extra], &[], &[]);
            let mut object = module_object();
            let root = Path::new("R");
            assert!(delta.trim_object(root, &mut object, &HashSet::new(), &no_update, None));
            assert_eq!(object.body_rows.len(), 4, "{extra}");
        }
        for route in [
            "forced-unit",
            "forced-id",
            "built",
            "widened",
            "pending-descriptor",
        ] {
            let mut delta = delta(&["catalogs/x/ext/objectmodule.bsl"], &[], &[]);
            let mut built = HashSet::new();
            match route {
                "forced-unit" => {
                    delta.forced_units.insert("catalogs/x.xml".into());
                }
                "forced-id" => {
                    delta.forced_ids.insert("owner".into());
                }
                "built" => {
                    built.insert("owner".into());
                }
                "widened" => {
                    delta.widened_units.insert("catalogs/x.xml".into());
                }
                _ => {
                    delta.aliased_rows.insert("owner".into());
                }
            }
            let mut object = module_object();
            assert!(delta.trim_object(Path::new("R"), &mut object, &built, &no_update, None));
            assert_eq!(object.body_rows.len(), 4, "{route}");
        }
    }

    #[test]
    fn a_body_stays_the_targets_while_nothing_in_its_ext_folder_differs() {
        let root = Path::new("R");
        let delta = delta(
            &["catalogs/x.xml", "catalogs/y/ext/managermodule.bsl"],
            &[],
            &[],
        );
        // The descriptor of x differs; its module does not.
        assert!(stays(delta.body_fate(
            root,
            "id.0",
            &root.join("Catalogs/X/Ext/ObjectModule.bsl"),
            &no_update
        )));
        // y's manager module differs, and so does every body of its Ext folder.
        assert!(!stays(delta.body_fate(
            root,
            "id.1",
            &root.join("Catalogs/Y/Ext/ObjectModule.bsl"),
            &no_update
        )));
        assert!(!stays(delta.body_fate(
            root,
            "id.2",
            &root.join("Catalogs/Y/Ext/ManagerModule.bsl"),
            &no_update
        )));
        // A file with no Ext folder, or outside the tree, is staged.
        assert!(!stays(delta.body_fate(
            root,
            "id.3",
            &root.join("Catalogs/X.xml"),
            &no_update
        )));
        assert!(!stays(delta.body_fate(
            root,
            "id.4",
            Path::new("Elsewhere/Ext/A.bsl"),
            &no_update
        )));
    }

    #[test]
    fn a_descriptor_stays_the_targets_unless_its_file_differs_or_the_override_carries_it() {
        let root = Path::new("R");
        let delta = delta(&["catalogs/x.xml"], &["catalogs/z.xml"], &[]);
        let none = HashSet::new();
        let fate = |xml: &str, id: &str, built: &HashSet<String>| {
            delta.descriptor_fate(root, &root.join(xml), id, built, &no_update)
        };
        assert!(!stays(fate("Catalogs/X.xml", "1", &none)));
        assert!(stays(fate("Catalogs/Y.xml", "2", &none)));
        assert!(!stays(fate("Catalogs/Z.xml", "3", &none)));
        let built = ["4".to_string()].into_iter().collect();
        assert!(!stays(fate("Catalogs/Y.xml", "4", &built)));
    }

    #[test]
    fn a_row_a_pending_update_replaces_is_staged_as_the_update_publishes_it() {
        let root = Path::new("R");
        let delta = delta(&[], &[], &["aaaa.0", "bbbb"]);
        let update = |id: &str| match id.to_lowercase().as_str() {
            "aaaa.0" => Pending::Replaces(vec![1, 2, 3]),
            "bbbb" => Pending::Same,
            _ => Pending::No,
        };
        let path = root.join("Catalogs/X/Ext/ObjectModule.bsl");
        // Unchanged in the tree, and the update replaces it: the published bytes.
        assert!(matches!(
            delta.body_fate(root, "AAAA.0", &path, &update),
            Fate::Verbatim(bytes) if bytes == [1, 2, 3]
        ));
        // The update publishes what the plain row holds: nothing to stage.
        assert!(stays(delta.descriptor_fate(
            root,
            &root.join("Catalogs/X.xml"),
            "BBBB",
            &HashSet::new(),
            &update
        )));
        // An update row nobody can read is staged as prepared.
        let unreadable = |_: &str| Pending::No;
        assert!(matches!(
            delta.body_fate(root, "aaaa.0", &path, &unreadable),
            Fate::Staged
        ));
    }

    #[test]
    fn a_file_of_the_tree_belongs_to_the_nearest_object_and_the_guard_widens_it_once() {
        let mut delta = delta(&[], &[], &[]);
        delta.units = [
            "catalogs/x.xml",
            "catalogs/x/forms/f.xml",
            "configuration.xml",
        ]
        .iter()
        .map(|unit| unit.to_string())
        .collect();
        assert_eq!(
            delta
                .owner_of("catalogs/x/forms/f/ext/help/ru.html")
                .as_deref(),
            Some("catalogs/x/forms/f.xml")
        );
        assert_eq!(
            delta.owner_of("catalogs/x/ext/help/ru.html").as_deref(),
            Some("catalogs/x.xml")
        );
        assert_eq!(
            delta.owner_of("catalogs/x.xml").as_deref(),
            Some("catalogs/x.xml")
        );
        assert_eq!(
            delta.owner_of("ext/homepageworkarea.xml").as_deref(),
            Some("configuration.xml")
        );
        assert_eq!(delta.owner_of("catalogs/y/ext/a.bsl"), None);

        let difference = |path: &str| FileDifference {
            path: path.to_string(),
            difference: Difference::OnlyInTree,
        };
        // A file nobody owns widens nothing; one that an object owns widens that object, once.
        assert!(!delta.widen(&[difference("catalogs/y/ext/a.bsl")]));
        assert!(delta.widen(&[difference("Catalogs/X/Ext/Help/ru.html")]));
        assert!(!delta.widen(&[difference("Catalogs/X/Ext/Help/ru.html")]));
        assert!(delta.widened_units.contains("catalogs/x.xml"));
        assert!(delta.prepares(Path::new("R"), &Path::new("R").join("Catalogs/X.xml")));
    }

    #[test]
    fn the_uuid_of_an_object_is_read_from_the_head_of_its_file() {
        let dir = std::env::temp_dir().join(format!("ibcmd-delta-head-{}", std::process::id()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("X.xml");
        fs::write(
            &file,
            "\u{feff}<?xml version=\"1.0\"?>\r\n<MetaDataObject xmlns=\"a\" version=\"2.20\">\r\n\t<Catalog uuid=\"ABCDEF01-0000-4000-8000-000000000000\">\r\n</Catalog></MetaDataObject>",
        )
        .unwrap();
        assert_eq!(
            object_uuid(&file).as_deref(),
            Some("abcdef01-0000-4000-8000-000000000000")
        );
        fs::write(&file, "<Other/>").unwrap();
        assert_eq!(object_uuid(&file), None);
    }

    #[test]
    fn a_row_name_leads_with_its_id() {
        assert_eq!(row_id("abc.0"), "abc");
        assert_eq!(row_id("abc"), "abc");
        assert_eq!(row_id("abc_dynupdate_def.0"), "abc_dynupdate_def");
    }
}
