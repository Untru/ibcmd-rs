//! `cf load`: overlay the edits of an exported source tree onto the file it
//! was exported from. The base is exported again, the trees are compared
//! file by file, and each changed module maps through the export report
//! (storage key → output files) onto one overlay request against the original
//! container; everything else -- `Form.xml` included -- is refused, never
//! guessed.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

use anyhow::{Context, Result};
use ibcmd_cf::{
    archive::{decode_archive_uniform, decode_packed_archive},
    overlay::{OverlayCodec, publish_overlay_new},
    payload::PayloadEncoding,
};
use ibcmd_core::{
    artifact::StorageProfileId,
    limits::ResourceLimits,
    storage::{MultipartIdentity, StorageEntry, StorageKey, StoragePatchTarget, StorageProvenance},
    version::XmlDialect,
};

pub(crate) mod compiled;
mod external;
pub(crate) mod index;
mod seed;
pub use seed::build_external;
pub(crate) use seed::build_external_in;

pub use index::{archive_versions, write_tree_index};

use crate::{
    compiler::{
        CompileAxes, CompileRequest, SourcePayload, overlay::compile_overlay_with_retained_budget,
    },
    external::export::export_if_external,
    legacy_version::InfobaseConfigSourceVersion,
    module_blob::{
        encode_base64, inflate_raw, pack_form_body_blob_from_module_text,
        patch_versions_blob_bytes_allowing_additions,
    },
    mssql_dump::StorageImageSourceExportReport,
};

/// Files of two trees by `/`-separated relative path, sorted.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TreeDiff {
    pub changed: Vec<String>,
    pub added: Vec<String>,
    pub removed: Vec<String>,
}

/// Other edits may depend on generated types omitted by a sparse register.
/// Keep the installed descriptor for type resolution without staging its row.
pub(crate) struct ExtensionCompileContext<'a> {
    pub(crate) main: &'a crate::mssql_dump::extension::ResolvedIndexes,
    pub(crate) restored: crate::extension::adopted_type_witness::DescriptorOverrides,
}

pub(crate) enum CompileContext<'a> {
    Main {
        changed: &'a [String],
        platform: Option<crate::platform::PlatformSpec>,
    },
    Extension(ExtensionCompileContext<'a>),
    External(&'a str),
}

impl<'a> ExtensionCompileContext<'a> {
    pub(crate) fn new(main: &'a crate::mssql_dump::extension::ResolvedIndexes) -> Self {
        Self {
            main,
            restored: Default::default(),
        }
    }
}

impl TreeDiff {
    /// A sparse adopted register may omit the types restored from its base.
    /// Ignore only that exact difference, for both CFE and live SQL edits.
    pub(crate) fn omit_restored_register_types(
        &mut self,
        base: &Path,
        edited: &Path,
        context: &mut ExtensionCompileContext<'_>,
        source_version: InfobaseConfigSourceVersion,
    ) {
        self.changed.retain(|path| {
            if !path.starts_with("InformationRegisters/") {
                return true;
            }
            let (Ok(mine), Ok(prior)) = (fs::read(edited.join(path)), fs::read(base.join(path)))
            else {
                return true;
            };
            if !crate::extension::adopted_type_witness::matches_sparse_register(
                path,
                &mine,
                &prior,
                Some(context.main),
                source_version,
            ) {
                return true;
            }
            context
                .restored
                .insert(edited.join(path), std::sync::Arc::new(prior));
            false
        });
    }
}

/// 1C never names a file or directory with a leading dot; such entries are
/// the editor's or the VCS's (`.git`, `.vscode`) and the export's own
/// `.complete` marker.
fn is_dot_entry(entry: &walkdir::DirEntry) -> bool {
    entry.depth() > 0 && entry.file_name().to_string_lossy().starts_with('.')
}

pub(crate) fn relative_files(root: &Path) -> Result<BTreeSet<String>> {
    let mut out = BTreeSet::new();
    for entry in walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(|entry| !is_dot_entry(entry))
    {
        let entry = entry.with_context(|| format!("failed to walk {}", root.display()))?;
        if entry.file_type().is_file() {
            let rel = entry
                .path()
                .strip_prefix(root)
                .expect("walked path is under its root")
                .to_string_lossy()
                .replace('\\', "/");
            out.insert(rel);
        }
    }
    Ok(out)
}

pub fn diff_trees(base: &Path, edited: &Path) -> Result<TreeDiff> {
    let (a, b) = (relative_files(base)?, relative_files(edited)?);
    let mut diff = TreeDiff::default();
    for rel in a.intersection(&b) {
        let (x, y) = (fs::read(base.join(rel))?, fs::read(edited.join(rel))?);
        if x != y {
            diff.changed.push(rel.clone());
        }
    }
    diff.added = b.difference(&a).cloned().collect();
    diff.removed = a.difference(&b).cloned().collect();
    Ok(diff)
}

/// One storage entry to rewrite. Paths are relative to the edited tree.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Edit {
    /// A module row (`<owner>.N` module container) from BSL text.
    Module { key: String, text_path: String },
    /// A managed form body row whose module is replaced; the rest of the body
    /// is kept from the base.
    FormBody { key: String, module: String },
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Plan {
    pub edits: Vec<Edit>,
    pub unsupported: Vec<String>,
}

/// The storage profile the legacy source compiler (module text, form bodies)
/// is defined for; `cf overlay` uses the same default.
const OVERLAY_PROFILE: &str = "storage:mssql-config-configsave";

const FORM_MODULE_SUFFIX: &str = "/Ext/Form/Module.bsl";
const FORM_XML_SUFFIX: &str = "/Ext/Form.xml";
const CONFIG_DUMP_INFO: &str = "ConfigDumpInfo.xml";

/// A module's text lives under an object's `Ext/` directory, or under the
/// root `Ext/` for the configuration's own modules.
fn under_ext(path: &str) -> bool {
    path.starts_with("Ext/") || path.contains("/Ext/")
}

/// Maps tree edits onto storage entries; anything v1 cannot rewrite from the
/// base is listed in `unsupported`. `Form.xml` is among those: the form body
/// packer patches only some properties and would drop the rest of an edit
/// without an error.
pub fn classify(diff: &TreeDiff, keys: &BTreeMap<String, String>) -> Plan {
    let mut plan = Plan::default();
    for path in &diff.changed {
        // Derived from versions/configinfo, which a load refreshes: a file
        // loaded from this tree exports a newer one, and that is no edit.
        if path == CONFIG_DUMP_INFO {
            continue;
        }
        if let Some(stem) = path.strip_suffix(FORM_MODULE_SUFFIX) {
            let form_xml = format!("{stem}{FORM_XML_SUFFIX}");
            match keys.get(path).or_else(|| keys.get(&form_xml)) {
                Some(key) => plan.edits.push(Edit::FormBody {
                    key: key.clone(),
                    module: path.clone(),
                }),
                None => plan.unsupported.push(path.clone()),
            }
        } else if path.ends_with(".bsl") && under_ext(path) {
            match keys.get(path) {
                Some(key) => plan.edits.push(Edit::Module {
                    key: key.clone(),
                    text_path: path.clone(),
                }),
                None => plan.unsupported.push(path.clone()),
            }
        } else {
            plan.unsupported.push(path.clone());
        }
    }
    // A closed module (`X.bin`) replaced by its source (`X.bsl`) — the
    // decompiler's round trip — is a module edit of the entry that owned X.bin.
    let mut paired = BTreeSet::new();
    for path in &diff.added {
        // A module written for a form that had none: the form body holds the
        // module text, empty until now.
        if let Some(stem) = path.strip_suffix(FORM_MODULE_SUFFIX)
            && let Some(key) = keys.get(&format!("{stem}{FORM_XML_SUFFIX}"))
        {
            plan.edits.push(Edit::FormBody {
                key: key.clone(),
                module: path.clone(),
            });
            continue;
        }
        // Only a module's `.bin` (`…Module.bin`); a binary template is not one.
        let bin = path
            .strip_suffix(".bsl")
            .filter(|stem| under_ext(path) && stem.ends_with("Module"))
            .map(|stem| format!("{stem}.bin"));
        match bin
            .filter(|bin| diff.removed.contains(bin))
            .and_then(|bin| keys.get(&bin).map(|key| (bin.clone(), key.clone())))
        {
            Some((bin, key)) => {
                paired.insert(bin);
                plan.edits.push(Edit::Module {
                    key,
                    text_path: path.clone(),
                });
            }
            None => plan.unsupported.push(path.clone()),
        }
    }
    for path in &diff.removed {
        if !paired.contains(path) {
            plan.unsupported.push(path.clone());
        }
    }
    plan
}

/// Module text line ends as the platform stores them (CRLF); an editor may
/// have saved LF.
fn crlf(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() + text.len() / 32);
    for (i, &byte) in text.iter().enumerate() {
        if byte == LF && (i == 0 || text[i - 1] != CR) {
            out.push(CR);
        }
        out.push(byte);
    }
    out
}

const CR: u8 = 0x0d;
const LF: u8 = 0x0a;

const UTF8_BOM: &[u8] = &[0xef, 0xbb, 0xbf];

/// The text of a module file of the edited tree, as the overlay stores it:
/// UTF-8 (an optional BOM kept) with CRLF line ends. Any other encoding is
/// refused -- the platform would read it as UTF-8 and garble it.
pub(crate) fn module_text(edited: &Path, rel: &str) -> std::result::Result<Vec<u8>, String> {
    let bytes =
        fs::read(edited.join(rel)).map_err(|error| format!("failed to read {rel}: {error}"))?;
    module_text_from_bytes(&bytes, rel)
}

/// Apply the same storage-text policy to bytes already held by a source guard.
/// The source path is only an error label; this function never reopens it.
pub(crate) fn module_text_from_bytes(
    bytes: &[u8],
    rel: &str,
) -> std::result::Result<Vec<u8>, String> {
    let body = bytes.strip_prefix(UTF8_BOM).unwrap_or(bytes);
    if std::str::from_utf8(body).is_err() {
        return Err(format!(
            "{rel}: module text must be UTF-8 (save the file as UTF-8)"
        ));
    }
    Ok(crlf(bytes))
}

/// How many refused paths a message names before it only counts the rest.
const LISTED_PATHS: usize = 20;

/// Refusals `cf load` reports with a stable code.
#[derive(Debug)]
pub enum LoadError {
    NoChanges,
    NoChangesWithWarnings(Vec<String>),
    Unsupported(Vec<String>),
    Failed(anyhow::Error),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoChanges | Self::NoChangesWithWarnings(_) => {
                write!(f, "the tree has no changes against the base")
            }
            Self::Unsupported(paths) => {
                write!(
                    f,
                    "these changes cannot be loaded (no object of the tree owns them, or \
                     the object cannot be compiled): {}",
                    paths
                        .iter()
                        .take(LISTED_PATHS)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                )?;
                if paths.len() > LISTED_PATHS {
                    write!(f, " and {} more", paths.len() - LISTED_PATHS)?;
                }
                Ok(())
            }
            Self::Failed(error) => write!(f, "{error:#}"),
        }
    }
}

impl LoadError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::NoChanges | Self::NoChangesWithWarnings(_) => "no_changes",
            Self::Unsupported(_) => "unsupported_changes",
            Self::Failed(_) => "load_failed",
        }
    }
}

impl From<anyhow::Error> for LoadError {
    fn from(error: anyhow::Error) -> Self {
        Self::Failed(error)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LoadReport {
    /// How the base's tree was known: `index` (the tree's own index, no
    /// re-export) or `full` (the base exported again).
    pub base_export: &'static str,
    pub modules: usize,
    pub forms: usize,
    /// The tree's files whose text was loaded, sorted.
    pub applied: Vec<String>,
    pub(crate) added_forms: Vec<String>,
    stored_forms: BTreeMap<String, String>,
    /// The objects compiled from the tree (edits a module overlay cannot
    /// carry), as source prefixes: `Catalogs/Товары`, `Configuration.xml`.
    pub compiled_objects: Vec<String>,
    /// The objects the tree lost whole, removed from the file.
    pub removed_objects: Vec<String>,
    /// Loaded, but worth a look: an edited object the base changed since the
    /// tree was exported (its configVersion in the tree's ConfigDumpInfo.xml
    /// is not the base's), or a form handler dropped, moved or retained.
    pub warnings: Vec<String>,
}

struct LoadCodec<'a> {
    edited: &'a Path,
    /// Ordinary module key -> its edited text source. Existing native info
    /// and element headers belong to the module and survive a text-only edit.
    modules: BTreeMap<String, String>,
    /// Form body key → the edited form module.
    forms: BTreeMap<String, String>,
    /// The base has a `versions` entry (configurations, external objects);
    /// an extension (.cfe) has none and keeps none.
    base_has_versions: bool,
}

impl OverlayCodec for LoadCodec<'_> {
    fn resolve_needs_base(
        &mut self,
        target: &StoragePatchTarget,
        _required: &StorageKey,
        base: &StorageEntry,
    ) -> Result<Vec<u8>, String> {
        let key = target.key().as_str();
        if let Some(path) = self.modules.get(key) {
            return crate::module_blob::pack_module_blob_bytes(
                &module_text(self.edited, path)?,
                Some(base.packed_payload()),
                None,
            )
            .map(|packed| packed.blob)
            .map_err(|error| format!("{error:#}"));
        }
        let module = self
            .forms
            .get(key)
            .ok_or_else(|| format!("no form edit was retained for `{key}`"))?;
        pack_form_body_blob_from_module_text(
            base.packed_payload(),
            &module_text(self.edited, module)?,
        )
        .map(|packed| packed.blob)
        .map_err(|error| format!("{error:#}"))
    }

    fn update_versions(
        &mut self,
        base: &StorageEntry,
        changed_keys: &[String],
    ) -> Result<Vec<u8>, String> {
        patch_versions_blob_bytes_allowing_additions(base.packed_payload(), changed_keys, true)
            .map(|patched| patched.blob)
            .map_err(|error| format!("{error:#}"))
    }

    fn requires_versions(&self) -> bool {
        self.base_has_versions
    }
}

/// Exports `base` the way `cf export` does (the external-object adapter
/// first), returning the report.
pub(crate) fn export_base(
    base: &Path,
    output_dir: &Path,
    source_version: InfobaseConfigSourceVersion,
) -> Result<StorageImageSourceExportReport> {
    export_base_with_reference_index(base, output_dir, source_version, None)
}

fn export_base_with_reference_index(
    base: &Path,
    output_dir: &Path,
    source_version: InfobaseConfigSourceVersion,
    main: Option<&crate::mssql_dump::extension::ResolvedIndexes>,
) -> Result<StorageImageSourceExportReport> {
    let archive = packed_base(base)?;
    if main.is_some() {
        return crate::extension::export_packed_cf_archive_with_reference_index(
            archive,
            output_dir,
            true,
            source_version,
            main,
        );
    }
    if let Some(report) =
        export_if_external(&archive, output_dir, true, source_version).context("external base")?
    {
        return Ok(report);
    }
    crate::extension::export_packed_cf_archive_to_source(archive, output_dir, true, source_version)
}

fn packed_base(base: &Path) -> Result<ibcmd_cf::archive::PackedCfArchive> {
    let limits = ResourceLimits::for_input_bytes(fs::metadata(base)?.len());
    let profile = StorageProfileId::parse("storage:cf-cli").expect("static profile id is valid");
    decode_packed_archive(fs::File::open(base)?, limits, profile)
        .map_err(|error| anyhow::anyhow!("failed to read base `{}`: {error}", base.display()))
}

/// Ordinary form XML hides call types. Use the export's exact ownership
/// map even when the tree index let us skip the export itself.
pub(crate) fn hidden_forms(
    base: &Path,
    keys: &BTreeMap<String, String>,
    selected: Option<&BTreeSet<String>>,
) -> Result<BTreeSet<String>> {
    if !keys.keys().any(|path| {
        path.ends_with(FORM_XML_SUFFIX) && selected.is_none_or(|files| files.contains(path))
    }) {
        return Ok(BTreeSet::new());
    }
    let archive = packed_base(base)?;
    let package = crate::extension::is_extension(&archive)
        || crate::external::export::detect_in_archive(&archive)?.is_some();
    hidden_form_rows(
        keys,
        archive
            .entries()
            .iter()
            .map(|entry| (entry.name(), entry.payload())),
        package,
        |path| selected.is_none_or(|files| files.contains(path)),
    )
}

pub(crate) fn hidden_form_rows<'a>(
    keys: &BTreeMap<String, String>,
    entries: impl Iterator<Item = (&'a str, &'a [u8])>,
    package: bool,
    selected: impl Fn(&str) -> bool,
) -> Result<BTreeSet<String>> {
    let rows = entries.collect::<std::collections::HashMap<_, _>>();
    let mut hidden = BTreeSet::new();
    for (path, key) in keys {
        if !path.ends_with(FORM_XML_SUFFIX) || !selected(path) {
            continue;
        }
        let blob = rows
            .get(key.as_str())
            .with_context(|| format!("missing form row for {path}"))?;
        // Only main configurations already required a rebuild on an
        // unknown layout. Packages need positive evidence of hidden slots.
        let rebuild = match crate::mssql::handler_slot_defaults(blob) {
            Some(defaults) => !defaults,
            None => !package,
        };
        if rebuild {
            hidden.insert(path.clone());
        }
    }
    Ok(hidden)
}

// Adopted forms already spell their call types in the export.
fn adopted_form(root: &Path, stem: &str) -> Result<bool> {
    let descriptor = fs::read(root.join(format!("{stem}.xml")))
        .with_context(|| format!("missing form descriptor for {stem}"))?;
    crate::extension::build::form_descriptor_adopted(&descriptor)
        .with_context(|| format!("{stem}.xml"))
}

pub(crate) fn include_hidden_forms(
    edited: &Path,
    diff: &mut TreeDiff,
    hidden: BTreeSet<String>,
) -> Result<crate::mssql::FormImports> {
    let mut forms = crate::mssql::FormImports::new(edited);
    for path in hidden {
        if diff.changed.contains(&path) || diff.removed.contains(&path) {
            continue;
        }
        let stem = path
            .strip_suffix(FORM_XML_SUFFIX)
            .context("invalid form path")?;
        if adopted_form(edited, stem)? {
            continue;
        }
        let module = format!("{stem}{FORM_MODULE_SUFFIX}");
        let assets = format!("{stem}/Ext/Form/Items/");
        let changed = || diff.changed.iter().chain(&diff.added).chain(&diff.removed);
        if !changed().any(|file| file.starts_with(&assets)) {
            forms.record_match(
                &path,
                index::file_sha256(&edited.join(&path))?,
                changed().any(|file| file == &module),
            );
        }
        diff.changed.push(path);
    }
    diff.changed.sort();
    Ok(forms)
}

/// Compare the exported representation against the edited source, without
/// changing source bytes or relaxing comparison of the produced file.
fn edited_source_matches_export(path: &str, edited: &[u8], exported: &[u8]) -> bool {
    edited == exported
        || path.ends_with(".bsl") && crate::mssql_dump::native_module_file_bytes(edited) == exported
        || path.ends_with(".xml")
            && ibcmd_xml::equal_ignoring_structural_line_endings(edited, exported)
        || path.ends_with("/Ext/Form.xml")
            && ibcmd_xml::source_defaults::managed_form_load_equal(edited, exported)
}

fn projected_form_matches(
    root: &Path,
    path: &str,
    edited: &[u8],
    exported: &[u8],
    warnings: &mut Vec<String>,
) -> bool {
    crate::extension::build::projected_handlers_match(
        root,
        path,
        edited,
        |projected| {
            ibcmd_xml::equal_ignoring_source_formatting(projected, exported)
                || ibcmd_xml::source_defaults::managed_form_load_equal(projected, exported)
        },
        warnings,
    )
}

fn added_form_bars(
    root: &Path,
    path: &str,
    source: &[u8],
    diff: &TreeDiff,
    configuration: bool,
    extension: bool,
) -> Option<Vec<u8>> {
    if !path.ends_with(FORM_XML_SUFFIX) || !diff.added.iter().any(|added| added == path) {
        return None;
    }
    if configuration {
        ibcmd_xml::source_defaults::project_generated_table_bars(source, || {
            fs::read(root.join("Configuration.xml")).ok()
        })
    } else if extension {
        crate::extension::build::project_owned_table_bars(root, path, source)
    } else {
        None
    }
}

impl LoadReport {
    fn stored_form_reasons(&self) -> String {
        let mut reasons = String::new();
        for (path, reason) in &self.stored_forms {
            reasons.push_str(&format!("\n{path}: {reason}"));
        }
        reasons
    }

    fn form_details(
        &self,
        path: &str,
        mine: &[u8],
        theirs: &[u8],
        package_root: Option<&Path>,
    ) -> Vec<String> {
        if self.stored_forms.contains_key(path) {
            let projected = ibcmd_xml::source_defaults::project_managed_form_load(mine, theirs);
            let details = crate::mssql::stored_form_details(
                path,
                theirs,
                projected.as_deref().unwrap_or(mine),
                package_root,
                ibcmd_xml::form_readback_differences,
            );
            if !details.is_empty() {
                return details;
            }
            // SQL import can omit an explicit default that file verification
            // requires. Explain the original pair if projection hid the refusal.
            let raw = ibcmd_xml::form_readback_differences(mine, theirs)
                .unwrap_or_else(|error| vec![format!("Form.xml: {error}")]);
            if raw.is_empty() && mine != theirs {
                let offset = mine.iter().zip(theirs).take_while(|(a, b)| a == b).count();
                return vec![format!("xml-lexical node=/ source_byte={offset}")];
            }
            raw
        } else {
            ibcmd_form_writer::form_readback_differences(mine, theirs)
                .unwrap_or_else(|error| vec![format!("{error:#}")])
        }
    }
}

/// The loaded file exported back: the files of every object the load
/// compiled (all of them for an external object) must be the tree's.
fn verify_loaded(
    edited: &Path,
    output: &Path,
    source_version: InfobaseConfigSourceVersion,
    diff: &TreeDiff,
    report: &mut LoadReport,
    external: bool,
    main: Option<&crate::mssql_dump::extension::ResolvedIndexes>,
    scratch_scope: ScratchScope<'_>,
) -> std::result::Result<BTreeMap<String, String>, LoadError> {
    let scratch = scratch_scope.allocate("ibcmd-load-verify", false)?;
    let exported = export_base_with_reference_index(output, &scratch.0, source_version, main)
        .with_context(|| {
            format!(
                "failed to export the loaded file{}",
                report.stored_form_reasons()
            )
        })?;
    if main.is_some() && (exported.storage.failed != 0 || exported.storage.opaque != 0) {
        return Err(anyhow::anyhow!(
            "contextual extension verification could not export the complete CFE{}",
            report.stored_form_reasons()
        )
        .into());
    }
    // Use the archive discriminator of extension::is_extension. The file
    // suffix is caller-selected, and a standalone CFE has no main context.
    let has = |name: &str| {
        exported
            .storage
            .entries
            .iter()
            .any(|e| e.logical_name == name)
    };
    let package = external || (has("configinfo") && !has("root"));
    let in_scope = |path: &str| {
        path != CONFIG_DUMP_INFO
            && (external
                || main.is_some()
                || diff
                    .changed
                    .iter()
                    .chain(&diff.added)
                    .any(|edited| edited == path)
                || report.compiled_objects.iter().any(|prefix| {
                    if prefix == "Configuration.xml" {
                        path == prefix || path.starts_with("Ext/")
                    } else {
                        path == format!("{prefix}.xml") || path.starts_with(&format!("{prefix}/"))
                    }
                }))
    };
    let (tree, back) = (relative_files(edited)?, relative_files(&scratch.0)?);
    let source_context = main
        .map(|_| crate::metadata_model::DescriptorContext::new(edited, source_version.as_str()))
        .transpose()?;
    let configuration = !external
        && main.is_none()
        && exported
            .storage
            .entries
            .iter()
            .any(|entry| entry.logical_key == "root");
    let mut warnings = Vec::new();
    let mut differ = Vec::new();
    let mut form_details = Vec::new();
    for path in tree.union(&back).filter(|path| in_scope(path)) {
        let mut warning = None;
        let same = match (tree.contains(path), back.contains(path)) {
            (true, true) => {
                let (mine, theirs) = (
                    fs::read(edited.join(path)).context("tree file")?,
                    fs::read(scratch.0.join(path)).context("exported file")?,
                );
                let mine = added_form_bars(
                    edited,
                    path,
                    &mine,
                    diff,
                    configuration,
                    package && !external,
                )
                .unwrap_or(mine);
                let matches = edited_source_matches_export(path, &mine, &theirs)
                    || (package
                        && path.ends_with(FORM_XML_SUFFIX)
                        && projected_form_matches(edited, path, &mine, &theirs, &mut warnings))
                    || (configuration
                        && path.ends_with(FORM_XML_SUFFIX)
                        && diff.changed.contains(path)
                        && crate::mssql::projected_form_matches(
                            path,
                            &theirs,
                            &mine,
                            &mut warning,
                        ))
                    || crate::extension::adopted_type_witness::matches_sparse_register(
                        path,
                        &mine,
                        &theirs,
                        main,
                        source_version,
                    )
                    || (path.ends_with(".xml")
                        && source_context.as_ref().is_some_and(|context| {
                            crate::extension::build::source_equivalence::native_normalization(
                                &mine,
                                &theirs,
                                main,
                                |name| context.index.generated_types.contains_key(name),
                            )
                        }));
                if !matches
                    && path.ends_with(FORM_XML_SUFFIX)
                    && (differ.len() < LISTED_PATHS || report.stored_forms.contains_key(path))
                {
                    let details =
                        report.form_details(path, &mine, &theirs, package.then_some(edited));
                    if !details.is_empty() {
                        form_details.push(format!("\n{path}: {}", details.join(", ")));
                    }
                }
                matches
            }
            _ => false,
        };
        warnings.extend(warning);
        if !same {
            if let Some(reason) = report.stored_forms.get(path) {
                form_details.push(format!("\n{path}: {reason}"));
            }
            differ.push(path.clone());
        }
    }
    if differ.is_empty() {
        crate::mssql::merge_form_warnings(&mut warnings, std::mem::take(&mut report.warnings));
        report.warnings = warnings;
        // The new file's entries by output: the tree index's keys from now
        // on (an added file has one the old index cannot name).
        return Ok(keys_by_output(&exported));
    }
    Err(anyhow::anyhow!(
        "the loaded file does not export back to the edited tree -- the compiler does not write these faithfully yet, so nothing was written: {}{}",
        differ.iter().enumerate()
            .filter(|(i, path)| *i < LISTED_PATHS || report.stored_forms.contains_key(*path))
            .map(|(_, path)| path.as_str()).collect::<Vec<_>>().join(", "),
        form_details.concat()
    )
    .into())
}

/// Keep the historical standalone load API's default temporary directory,
/// but admit an explicit private payload for a guarded external import. All
/// descendants of a private payload remain with its owner until the outer
/// custody check and fallible cleanup, instead of silently deleting each
/// intermediate tree here.
#[derive(Clone, Copy)]
enum ScratchScope<'a> {
    Default,
    Private(&'a Path),
}

impl ScratchScope<'_> {
    fn create(self, path: std::path::PathBuf) -> Result<Scratch> {
        if let Self::Private(parent) = self {
            anyhow::ensure!(
                path.parent() == Some(parent),
                "load scratch left its private parent"
            );
            crate::infobase::export_commands::validate_unlinked_path(parent)?;
        }
        fs::create_dir(&path)
            .with_context(|| format!("failed to create load scratch {}", path.display()))?;
        Ok(Scratch(path, matches!(self, Self::Default)))
    }

    fn allocate(self, prefix: &str, create_legacy: bool) -> Result<Scratch> {
        let parent = match self {
            Self::Default => std::env::temp_dir(),
            Self::Private(parent) => parent.to_path_buf(),
        };
        let path = parent.join(format!("{prefix}-{}", uuid::Uuid::new_v4()));
        if create_legacy || matches!(self, Self::Private(_)) {
            self.create(path)
        } else {
            // Legacy exports create their destination themselves.
            Ok(Scratch(path, true))
        }
    }

    fn nested<'next>(self, parent: &'next Path) -> ScratchScope<'next> {
        match self {
            Self::Default => ScratchScope::Default,
            Self::Private(_) => ScratchScope::Private(parent),
        }
    }
}

/// A legacy default scratch is removed on drop; a guarded private scratch
/// is cleaned as a unit by the owning caller, including on failure.
struct Scratch(std::path::PathBuf, bool);

impl std::ops::Deref for Scratch {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if self.1 {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

/// Top-level IDs and their stamps. Keep an unstamped row distinct from
/// a missing inventory so it cannot inherit a stale index stamp.
pub(crate) fn config_versions(path: &Path) -> BTreeMap<String, String> {
    fs::read(path)
        .ok()
        .and_then(|bytes| ibcmd_xml::config_dump_info::ConfigDumpInfo::parse(&bytes).ok())
        .unwrap_or_default()
        .entries
        .into_iter()
        .map(|entry| (entry.id, entry.config_version))
        .collect()
}

/// The dialect a tree was exported in: the `version` of its root XML file
/// (Configuration.xml, or an external object's `<Name>.xml`).
fn tree_dialect(tree: &Path) -> Option<String> {
    let mut roots = fs::read_dir(tree)
        .ok()?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "xml"))
        .collect::<Vec<_>>();
    roots.sort();
    let root = roots
        .iter()
        .find(|path| {
            path.file_name()
                .is_some_and(|name| name == "Configuration.xml")
        })
        .or_else(|| {
            roots.iter().find(|path| {
                path.file_name()
                    .is_some_and(|name| name != "ConfigDumpInfo.xml")
            })
        })?;
    let head = fs::read(root).ok()?;
    let head = String::from_utf8_lossy(&head[..head.len().min(4096)]).into_owned();
    let at = head.find("<MetaDataObject ")?;
    let tag_end = at + head[at..].find('>')?;
    let tag = &head[at..tag_end];
    let value = tag.find(" version=\"")? + " version=\"".len();
    let end = value + tag[value..].find('"')?;
    Some(tag[value..end].to_owned())
}

/// Overlays the module and form edits of `edited` (an export of `base`,
/// changed) onto `base` and writes `output` (never overwritten).
pub fn load_onto_base(
    edited: &Path,
    base: &Path,
    output: &Path,
    source_version: InfobaseConfigSourceVersion,
) -> std::result::Result<LoadReport, LoadError> {
    load_onto_base_with_main_source(edited, base, output, source_version, None)
}

/// Only File publication requires a retained text template owner's
/// generation to advance together with the body in this overlay.
pub(super) enum LoadTarget<T> {
    File(Option<crate::platform::PlatformSpec>),
    Archive(Option<T>),
}

pub(crate) fn load_file_edit(
    edited: &Path,
    base: &Path,
    output: &Path,
    source_version: InfobaseConfigSourceVersion,
    platform: Option<crate::platform::PlatformSpec>,
    selected_hidden: Option<BTreeSet<String>>,
) -> std::result::Result<LoadReport, LoadError> {
    load_onto_base_with_context(
        edited,
        base,
        output,
        source_version,
        LoadTarget::File(platform),
        ScratchScope::Default,
        selected_hidden,
    )
}

/// Context-aware extension load. The base reference index is read once and
/// reused for both exports and descriptor compilation, so the comparison
/// cannot silently switch its names between the input and output files.
pub(crate) fn load_onto_base_with_main_source(
    edited: &Path,
    base: &Path,
    output: &Path,
    source_version: InfobaseConfigSourceVersion,
    main_source: Option<&Path>,
) -> std::result::Result<LoadReport, LoadError> {
    load_onto_base_with_context(
        edited,
        base,
        output,
        source_version,
        LoadTarget::Archive(main_source),
        ScratchScope::Default,
        None,
    )
}

fn load_onto_base_with_context(
    edited: &Path,
    base: &Path,
    output: &Path,
    source_version: InfobaseConfigSourceVersion,
    target: LoadTarget<&Path>,
    scratch_scope: ScratchScope<'_>,
    selected_hidden: Option<BTreeSet<String>>,
) -> std::result::Result<LoadReport, LoadError> {
    let main = if let LoadTarget::Archive(Some(source)) = target {
        crate::extension::base_context::require_separate_destination(source, output)?;
        Some(crate::extension::base_context::read(
            source,
            source_version,
        )?)
    } else {
        None
    };
    let main = main.as_ref();
    let mut compile_context = main.map(ExtensionCompileContext::new);
    if index::update_interrupted(edited) {
        return Err(LoadError::Failed(anyhow::Error::msg(
            crate::update::interrupted(edited),
        )));
    }
    if let Some(dialect) = tree_dialect(edited)
        && dialect != source_version.as_str()
    {
        // The platform whose XML the dialect is: 8.3.x writes 2.20, 8.5.x 2.21.
        let platform = |dialect: &str| if dialect == "2.21" { "8.5.1" } else { "8.3.27" };
        return Err(LoadError::Failed(anyhow::anyhow!(
            "`{}` holds XML {dialect} (platform {}); load it with --platform {} (this load reads \
             XML {})",
            edited.display(),
            platform(&dialect),
            platform(&dialect),
            source_version.as_str()
        )));
    }
    // A tree exported with `--index` from this very file needs no re-export:
    // its index holds the export's digests and storage keys.
    let base_sha256 = index::file_sha256(base)?;
    // An index describes one standalone export; it cannot vouch for naming
    // with a different main configuration. Contextual loads re-export.
    let tree_index = main
        .is_none()
        .then(|| index::read_tree_index(edited))
        .flatten()
        .filter(|found| found.base == base_sha256 && found.dialect == source_version.as_str());
    let (mut diff, keys, base_versions, base_export) = if let Some(found) = &tree_index {
        (
            index::diff_against_index(edited, found)?,
            found.keys(),
            BTreeMap::new(),
            "index",
        )
    } else {
        let (diff, keys, base_versions) = export_and_diff(
            base,
            edited,
            source_version,
            compile_context.as_mut(),
            scratch_scope,
        )?;
        (diff, keys, base_versions, "full")
    };
    let hidden = match selected_hidden {
        Some(paths) => paths,
        None => hidden_forms(base, &keys, None)?,
    };
    let mut forms = include_hidden_forms(edited, &mut diff, hidden)?;
    let plan = classify(&diff, &keys);
    let mut report = LoadReport {
        added_forms: diff
            .added
            .iter()
            .filter(|path| path.ends_with(FORM_XML_SUFFIX))
            .cloned()
            .collect(),
        base_export,
        ..LoadReport::default()
    };
    report_module_edits(edited, source_version, &plan, &base_versions, &mut report);
    // Module text alone goes through the overlay, byte for byte; anything
    // else compiles the objects it touches.
    // A compiled load's new file keys (None: not verified, so not known).
    let mut compiled_keys = None;
    let compiled_load = !plan.unsupported.is_empty();
    if !compiled_load {
        load_plan(edited, base, output, source_version, plan)?;
        if main.is_some()
            && let Err(error) = verify_loaded(
                edited,
                output,
                source_version,
                &diff,
                &mut report,
                false,
                main,
                scratch_scope,
            )
        {
            let _ = fs::remove_file(output);
            return Err(error);
        }
    } else {
        // Validate the compiled candidate on the destination filesystem before
        // exposing it. Keep the original filename suffix for the exporter.
        // IBCMD_RS_LOAD_NO_VERIFY=1 still allows offline compiler diagnostics.
        let verify = main.is_some() || std::env::var_os("IBCMD_RS_LOAD_NO_VERIFY").is_none();
        forms.staged_readback = verify.then(Default::default);
        let staging = if verify {
            let directory = output.with_file_name(format!(".ibcmd-load-{}", uuid::Uuid::new_v4()));
            let staging = scratch_scope.create(directory).with_context(|| {
                format!(
                    "failed to create staging directory for `{}`",
                    output.display()
                )
            })?;
            Some(staging)
        } else {
            None
        };
        let candidate = match &staging {
            Some(directory) => {
                directory.join(output.file_name().context("missing output filename")?)
            }
            None => output.to_path_buf(),
        };

        let external = external::load_external(
            base,
            &candidate,
            source_version,
            &diff,
            &forms,
            &mut report,
            scratch_scope,
        )?
        .is_some();
        if !external {
            compiled::load_compiled(
                edited,
                base,
                &candidate,
                &diff,
                &keys,
                &mut report,
                &forms,
                match target {
                    LoadTarget::File(platform) => LoadTarget::File(platform),
                    LoadTarget::Archive(_) => LoadTarget::Archive(compile_context),
                },
            )?;
        }
        if verify {
            compiled_keys = Some(verify_loaded(
                edited,
                &candidate,
                source_version,
                &diff,
                &mut report,
                external,
                main,
                scratch_scope,
            )?);
            fs::hard_link(&candidate, output).with_context(|| {
                format!("failed to publish verified file `{}`", output.display())
            })?;
        }
    }
    // The index follows the file just written: the next edit of this tree
    // loads onto it the same way. An unverified compiled load leaves no
    // index: its keys for added files are unknown, and a stale key would
    // send the next edit of such a file down the wrong path.
    if let Some(found) = &tree_index {
        if compiled_load && compiled_keys.is_none() {
            let _ = fs::remove_file(index::index_path(edited));
        } else {
            index::refresh_tree_index(
                edited,
                output,
                found,
                &report.applied,
                &diff.removed,
                compiled_keys.as_ref(),
            )?;
        }
    }
    Ok(report)
}

/// The base exported to scratch and the tree compared with it: the diff, the
/// export's file -> entry keys, and the base's configVersions.
fn export_and_diff(
    base: &Path,
    edited: &Path,
    source_version: InfobaseConfigSourceVersion,
    context: Option<&mut ExtensionCompileContext<'_>>,
    scratch_scope: ScratchScope<'_>,
) -> std::result::Result<(TreeDiff, BTreeMap<String, String>, BTreeMap<String, String>), LoadError>
{
    let main = context.as_ref().map(|ctx| ctx.main);
    let scratch = scratch_scope.allocate("ibcmd-load", false)?;
    let result = (|| {
        let report = export_base_with_reference_index(base, &scratch, source_version, main)?;
        if main.is_some() && (report.storage.failed != 0 || report.storage.opaque != 0) {
            anyhow::bail!(
                "the supplied CFE cannot be exported completely with its main-configuration reference context"
            );
        }
        let mut diff = diff_trees(&scratch, edited)?;
        if let Some(context) = context {
            diff.omit_restored_register_types(&scratch, edited, context, source_version);
        }
        let mut base_versions = config_versions(&scratch.join(CONFIG_DUMP_INFO));
        // Native CFE file export has no ConfigDumpInfo. The archive still
        // records the same entry versions in its configinfo manifest.
        if base_versions.is_empty() {
            base_versions = index::file_versions(base);
        }
        Ok::<_, anyhow::Error>((diff, keys_by_output(&report), base_versions))
    })();
    drop(scratch);
    Ok(result?)
}

fn report_module_edits(
    edited: &Path,
    source_version: InfobaseConfigSourceVersion,
    plan: &Plan,
    base_versions: &BTreeMap<String, String>,
    report: &mut LoadReport,
) {
    if plan.edits.is_empty() {
        return;
    }
    let mut tree_versions = config_versions(&edited.join(CONFIG_DUMP_INFO));
    // For CFE, provenance is explicit (--index), rather than an extra XML
    // file absent from the native export contract. An older base's index
    // is useful here even though it cannot select the fast loading path.
    if tree_versions.is_empty() {
        if let Some(found) =
            index::read_tree_index(edited).filter(|found| found.dialect == source_version.as_str())
        {
            tree_versions = found.versions;
        }
    }
    for edit in &plan.edits {
        let (key, path) = match edit {
            Edit::Module { key, text_path } => {
                report.modules += 1;
                (key, text_path)
            }
            Edit::FormBody { key, module } => {
                report.forms += 1;
                (key, module)
            }
        };
        report.applied.push(path.clone());
        if let (Some(tree), Some(base)) = (tree_versions.get(key), base_versions.get(key))
            && !tree.is_empty()
            && !base.is_empty()
            && tree != base
        {
            report.warnings.push(format!(
                "{path}: the base changed this object since the tree was exported                  (configVersion {tree} in the tree, {base} in the base); the tree's text replaced it"
            ));
        }
    }
    report.applied.sort();
}

fn load_plan(
    edited: &Path,
    base: &Path,
    output: &Path,
    source_version: InfobaseConfigSourceVersion,
    plan: Plan,
) -> std::result::Result<(), LoadError> {
    if !plan.unsupported.is_empty() {
        return Err(LoadError::Unsupported(plan.unsupported));
    }
    if plan.edits.is_empty() {
        return Err(LoadError::NoChanges);
    }

    let mut texts = BTreeMap::new();
    let mut codec = LoadCodec {
        edited,
        modules: BTreeMap::new(),
        forms: BTreeMap::new(),
        base_has_versions: true,
    };
    for edit in &plan.edits {
        match edit {
            Edit::Module { key, text_path } => {
                codec.modules.insert(key.clone(), text_path.clone());
                texts.insert(
                    key.clone(),
                    module_text(edited, text_path).map_err(|error| anyhow::anyhow!(error))?,
                );
            }
            Edit::FormBody { key, module } => {
                // Refused here, before the overlay starts, not mid-write.
                module_text(edited, module).map_err(|error| anyhow::anyhow!(error))?;
                codec.forms.insert(key.clone(), module.clone());
            }
        }
    }
    let provenance =
        |key: &str| StorageProvenance::new(&format!("cf-load:{key}")).context("load provenance");
    let mut requests = Vec::new();
    for key in texts.keys() {
        let target = StoragePatchTarget::new(
            StorageKey::new(key).context("module storage key")?,
            MultipartIdentity::single(),
            provenance(key)?,
        );
        requests.push(CompileRequest::new(
            target,
            SourcePayload::NeedsBase {
                required: StorageKey::new(key).context("module storage key")?,
                reason: "module text is replaced inside its native frame",
            },
        ));
    }
    for key in codec.forms.keys() {
        let storage_key = StorageKey::new(key).context("form storage key")?;
        let target = StoragePatchTarget::new(
            storage_key.clone(),
            MultipartIdentity::single(),
            provenance(key)?,
        );
        requests.push(CompileRequest::new(
            target,
            SourcePayload::NeedsBase {
                required: storage_key,
                reason: "managed form module is replaced inside its base body",
            },
        ));
    }
    let axes = CompileAxes::new(
        XmlDialect::parse(source_version.as_str()).context("XML dialect")?,
        None,
        None,
        StorageProfileId::parse(OVERLAY_PROFILE).expect("static profile id is valid"),
        None,
    );
    let retained = texts.values().map(Vec::len).sum::<usize>();
    let patch = compile_overlay_with_retained_budget(
        &axes,
        requests,
        ResourceLimits::for_input_bytes(retained as u64).max_retained_bytes_usize(),
    )
    .map_err(|error| anyhow::anyhow!("failed to compile load patch: {error}"))?;

    let mut file = fs::File::open(base).context("base")?;
    let limits = ResourceLimits::for_input_bytes(file.metadata().context("base")?.len());
    let profile = StorageProfileId::parse(OVERLAY_PROFILE).expect("static profile id is valid");
    if codec.forms.is_empty() {
        if ibcmd_cf::writer::try_publish_streamed_overlay(
            &file,
            output,
            profile.clone(),
            &patch,
            &mut codec,
            limits,
        )
        .map_err(|error| {
            let preflight = error
                .downcast_ref::<ibcmd_cf::overlay::OverlayError>()
                .and_then(ibcmd_cf::overlay::OverlayError::preflight);
            publication_error(output, &error, preflight)
        })? {
            return Ok(());
        }
        std::io::Seek::rewind(&mut file).context("rewind base")?;
    }
    let archive = decode_archive_uniform(
        file,
        limits,
        profile,
        StorageProvenance::new("cf load base").expect("static provenance is valid"),
        PayloadEncoding::RawDeflate,
    )
    .map_err(|error| anyhow::anyhow!("failed to decode base `{}`: {error}", base.display()))?;
    let has = |key: &str| {
        archive
            .image()
            .entries()
            .iter()
            .any(|entry| entry.logical_key().as_str() == key)
    };
    codec.base_has_versions = has("versions");
    if codec.base_has_versions || !has("configinfo") {
        publish(&archive, &patch, &mut codec, output, limits)?;
        return Ok(());
    }
    // An extension: configinfo keeps the SHA-1 of every entry's packed bytes,
    // and 8.3.27.2214 updating an installed extension keeps each entry whose
    // digest did not change -- an edit under the old digest never reaches the
    // infobase. The edited entries are packed first, then their digests.
    let changed = texts
        .keys()
        .chain(codec.forms.keys())
        .cloned()
        .collect::<Vec<_>>();
    let staged = staging_path(output);
    let result = publish(&archive, &patch, &mut codec, &staged, limits)
        .and_then(|()| refresh_configinfo(&staged, output, &changed, &axes, edited));
    let _ = fs::remove_file(&staged);
    result?;
    Ok(())
}

fn publish(
    archive: &ibcmd_cf::archive::CfArchive,
    patch: &ibcmd_core::storage::StoragePatch,
    codec: &mut LoadCodec<'_>,
    output: &Path,
    limits: ResourceLimits,
) -> Result<()> {
    publish_overlay_new(archive, patch, codec, output, limits)
        .map_err(|error| publication_error(output, &error, error.preflight()))?;
    Ok(())
}

fn publication_error(
    output: &Path,
    error: &dyn std::fmt::Display,
    preflight: Option<&ibcmd_cf::overlay::OverlayPreflightError>,
) -> anyhow::Error {
    let blockers = preflight
        .map(|report| {
            report
                .blockers()
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("; ")
        })
        .unwrap_or_default();
    anyhow::anyhow!("failed to write `{}`: {error} {blockers}", output.display())
}

/// A sibling of `output` no run has used.
fn staging_path(output: &Path) -> std::path::PathBuf {
    let name = output
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    output.with_file_name(format!(
        ".{name}.{}-{}.configinfo",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default()
    ))
}

/// Writes `output`: `staged` with the configinfo digests of `changed`
/// recomputed from their packed bytes in `staged`.
fn refresh_configinfo(
    staged: &Path,
    output: &Path,
    changed: &[String],
    axes: &CompileAxes,
    edited: &Path,
) -> Result<()> {
    use sha1::{Digest, Sha1};
    let limits = ResourceLimits::for_input_bytes(fs::metadata(staged).context("staged")?.len());
    let archive = decode_archive_uniform(
        fs::File::open(staged).context("staged")?,
        limits,
        StorageProfileId::parse(OVERLAY_PROFILE).expect("static profile id is valid"),
        StorageProvenance::new("cf load staged").expect("static provenance is valid"),
        PayloadEncoding::RawDeflate,
    )
    .map_err(|error| anyhow::anyhow!("failed to decode `{}`: {error}", staged.display()))?;
    let packed = |key: &str| {
        archive
            .image()
            .entries()
            .iter()
            .find(|entry| entry.logical_key().as_str() == key)
            .map(StorageEntry::packed_payload)
            .with_context(|| format!("`{key}` is not in the written extension"))
    };
    let text = String::from_utf8(inflate_raw(packed("configinfo")?)?)
        .context("configinfo is not UTF-8")?;
    let mut digests = BTreeMap::new();
    for key in changed {
        digests.insert(key.clone(), encode_base64(&Sha1::digest(packed(key)?)));
    }
    let text = with_configinfo_digests(&text, &digests)?;
    let target = StoragePatchTarget::new(
        StorageKey::new("configinfo").context("configinfo storage key")?,
        MultipartIdentity::single(),
        StorageProvenance::new("cf-load:configinfo").context("load provenance")?,
    );
    let patch = compile_overlay_with_retained_budget(
        axes,
        [CompileRequest::new(
            target,
            SourcePayload::RawDeflated {
                bytes: text.as_bytes(),
            },
        )],
        ResourceLimits::for_input_bytes(text.len() as u64).max_retained_bytes_usize(),
    )
    .map_err(|error| anyhow::anyhow!("failed to compile configinfo: {error}"))?;
    let mut codec = LoadCodec {
        edited,
        modules: BTreeMap::new(),
        forms: BTreeMap::new(),
        base_has_versions: false,
    };
    publish(&archive, &patch, &mut codec, output, limits)
}

/// `text` (configinfo) with the digest after each `"<entry>"` mapping pair
/// replaced, accepting valid whitespace before or after the comma and
/// preserving all unchanged formatting; an entry not listed exactly once is
/// refused.
pub(crate) fn with_configinfo_digests(
    text: &str,
    digests: &BTreeMap<String, String>,
) -> Result<String> {
    let mut spans = BTreeMap::<String, Vec<(usize, usize)>>::new();
    let bytes = text.as_bytes();
    let mut pos = 0usize;
    let mut depth = 0usize;
    let mut top_record = 0usize;
    let mut in_string = false;
    let mut record3_start = None;
    let mut record3_end = None;

    while pos < bytes.len() {
        let b = bytes[pos];
        if in_string {
            if b == b'"' {
                if bytes.get(pos + 1) == Some(&b'"') {
                    pos += 2;
                    continue;
                }
                in_string = false;
            }
            pos += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'{' => {
                if depth == 0 {
                    top_record += 1;
                    if top_record == 3 {
                        record3_start = Some(pos + 1);
                    }
                }
                depth += 1;
            }
            b'}' => {
                if depth == 0 {
                    anyhow::bail!("configinfo holds an unbalanced list");
                }
                depth -= 1;
                if depth == 0 && top_record == 3 {
                    record3_end = Some(pos);
                }
            }
            _ => {}
        }
        pos += 1;
    }

    let (start, end) = record3_start
        .zip(record3_end)
        .context("configinfo does not contain an entry list record")?;
    // Split fields inside the third record: `{count, "name1", digest1, ...}`.
    let mut fields: Vec<(usize, usize)> = Vec::new();
    let mut field_start = start;
    let mut i = start;
    let mut sub_depth = 0usize;
    let mut sub_string = false;
    while i < end {
        let b = bytes[i];
        if sub_string {
            if b == b'"' {
                if bytes.get(i + 1) == Some(&b'"') {
                    i += 2;
                    continue;
                }
                sub_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => sub_string = true,
            b'{' => sub_depth += 1,
            b'}' => sub_depth = sub_depth.saturating_sub(1),
            b',' if sub_depth == 0 => {
                fields.push((field_start, i));
                field_start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    fields.push((field_start, end));

    if fields.is_empty() || (fields.len() - 1) % 2 != 0 {
        anyhow::bail!("configinfo entry list has malformed key/digest pairs");
    }
    for pair in fields[1..].chunks_exact(2) {
        let (name_s, name_e) = pair[0];
        let name_field = text[name_s..name_e].trim();
        let Some(unquoted) = name_field
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
        else {
            continue;
        };
        let key = unquoted.replace("\"\"", "\"");
        if !digests.contains_key(&key) {
            continue;
        }
        let (val_s, val_e) = pair[1];
        let val_slice = &text[val_s..val_e];
        let leading_ws = val_slice.len() - val_slice.trim_start().len();
        let trimmed = val_slice[leading_ws..].trim_end();
        let token_start = val_s + leading_ws;
        let token_end = token_start + trimmed.len();
        spans.entry(key).or_default().push((token_start, token_end));
    }

    let mut replacements: Vec<(usize, usize, &str)> = Vec::with_capacity(digests.len());
    for (entry, digest) in digests {
        let Some(found) = spans.get(entry) else {
            anyhow::bail!("configinfo does not list `{entry}` exactly once");
        };
        if found.len() != 1 {
            anyhow::bail!("configinfo does not list `{entry}` exactly once");
        }
        let (s, e) = found[0];
        replacements.push((s, e, digest.as_str()));
    }
    // Apply from right to left so earlier byte offsets stay valid.
    replacements.sort_by(|a, b| b.0.cmp(&a.0));
    let mut updated = text.to_owned();
    for (s, e, digest) in replacements {
        updated.replace_range(s..e, digest);
    }
    Ok(updated)
}

/// Refreshes the base64 SHA-1 digests of `changed_entries` in a CFE `configinfo`
/// entry, validating the resulting manifest and re-encoding it with the same
/// compression as `base`.
pub(crate) fn update_configinfo_entry(
    base: &StorageEntry,
    changed_entries: &[(String, Vec<u8>)],
) -> Result<Vec<u8>> {
    use sha1::{Digest, Sha1};

    let text = std::str::from_utf8(base.unpacked_payload()).context("configinfo is not UTF-8")?;
    let mut digests = BTreeMap::new();
    for (key, packed) in changed_entries {
        digests.insert(key.clone(), encode_base64(&Sha1::digest(packed)));
    }
    let updated = with_configinfo_digests(text, &digests)?;
    crate::mssql_extension_stage::validate_overlay_configinfo_manifest(updated.as_bytes())
        .context("updated configinfo manifest is invalid")?;
    match base.compression().as_str() {
        "stored" => Ok(updated.into_bytes()),
        "raw-deflate" => crate::module_blob::deflate_raw(updated.as_bytes()),
        other => anyhow::bail!("unsupported configinfo compression `{other}`"),
    }
}

/// Output path → storage key, from an export report.
pub fn keys_by_output(report: &StorageImageSourceExportReport) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for entry in &report.storage.entries {
        for output in &entry.outputs {
            out.insert(output.replace('\\', "/"), entry.logical_key.clone());
        }
    }
    out
}

/// Mix two individually valid storage properties that the patch writer
/// cannot preserve together. The handler slots remain readable.
#[cfg(test)]
pub(crate) fn with_unwritable_root(blob: &[u8]) -> Result<Vec<u8>> {
    use ibcmd_form_schema::{
        FormRootItemReferenceSchema as Item, FormRootPropertyBagSchema as Bag,
    };

    let plain = String::from_utf8(inflate_raw(blob)?)?;
    let layout = crate::module_blob::parse_form_body_blob(blob)?.layout;
    let mut fields = ibcmd_1c_text::split_1c_braced_fields(&layout, 0).context("root fields")?;
    let count = fields[Bag::COUNT_SLOT].trim().parse::<usize>()?;
    let additions = format!(
        r#"{},{},{{"N",0}},{},{{"U"}}"#,
        count + 2,
        Item::GROUP_LIST_KEY,
        Bag::CATALOG_STORAGE_UNDEFINED_KEY,
    );
    fields[Bag::COUNT_SLOT] = &additions;
    let updated = plain.replacen(&layout, &format!("{{{}}}", fields.join(",")), 1);
    assert_ne!(updated, plain);
    crate::module_blob::deflate_raw(updated.as_bytes())
}

#[cfg(test)]
mod tests {
    #[test]
    fn stored_file_refusal_keeps_the_cause_and_only_unexplained_changes() {
        let path = "CommonForms/Item/Ext/Form.xml";
        let reason = "retained stored layout: Roles/Missing.xml";
        let mut report = LoadReport {
            stored_forms: [(path.to_owned(), reason.to_owned())].into(),
            ..Default::default()
        };
        let source = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.21"><ChildItems><LabelDecoration name="Label" id="1"><Title>Requested</Title></LabelDecoration><Button name="Run" id="2"><BackColor>auto</BackColor></Button></ChildItems></Form>"#;
        let back = source
            .replace("<Title>Requested", r#"<Title formatted="false">Stored"#)
            .replace("<BackColor>auto</BackColor>", "");
        let details = report.form_details(path, source.as_bytes(), back.as_bytes(), None);
        assert_eq!(details.len(), 1, "{details:?}");
        assert!(details[0].ends_with("/Title"));

        let no_color = source.replace("<BackColor>auto</BackColor>", "");
        assert!(!edited_source_matches_export(
            path,
            source.as_bytes(),
            no_color.as_bytes(),
        ));
        let details = report.form_details(path, source.as_bytes(), no_color.as_bytes(), None);
        assert_eq!(details.len(), 1, "{details:?}");
        assert!(details[0].ends_with("/BackColor"));

        let lexical = no_color.replace(r#"id="1""#, "id='1'");
        let details = report.form_details(path, no_color.as_bytes(), lexical.as_bytes(), None);
        assert_eq!(details.len(), 1, "{details:?}");
        assert!(details[0].contains("source_byte="));

        let tree = crate::test_scratch::TestScratch::new("stored-file-refusal");
        let error = verify_loaded(
            &tree,
            &tree.join("missing.cf"),
            InfobaseConfigSourceVersion::V2_21,
            &TreeDiff::default(),
            &mut report,
            false,
            None,
            ScratchScope::Default,
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains(path) && error.contains(reason), "{error}");
    }

    #[test]
    fn unreadable_package_slots_are_skipped_and_replacements_are_reported() -> Result<()> {
        let path = "CommonForms/F/Ext/Form.xml";
        let keys = keys(&[(path, "form")]);
        let stored = crate::module_blob::deflate_raw(b"{unknown}")?;
        let rows = [("form", stored.as_slice())];
        assert!(hidden_form_rows(&keys, rows.into_iter(), true, |_| true)?.is_empty());
        assert!(hidden_form_rows(&keys, rows.into_iter(), false, |_| true)?.contains(path));
        let forms = crate::mssql::FormImports::new(Path::new("."));
        forms.record_reset(path, &stored, &stored);
        assert!(forms.warnings_for(|_| true).is_empty());
        let replacement = crate::module_blob::deflate_raw(b"{different}")?;
        forms.record_reset(path, &stored, &replacement);
        let warnings = forms.warnings_for(|_| true);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].starts_with(path) && warnings[0].contains("заменено"));
        Ok(())
    }

    #[test]
    fn package_form_projection_preserves_distinct_slots_and_unrelated_values() {
        let root = crate::test_scratch::TestScratch::new("load-handler-slots");
        let path = "Example/Ext/Form.xml";
        let form = |actions: &str| {
            format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><Commands><Command name="Run" id="1">{actions}</Command></Commands></Form>"#
            )
        };
        let compare = |input: &str, output: &str| {
            let mut warnings = Vec::new();
            let accepted =
                super::edited_source_matches_export(path, input.as_bytes(), output.as_bytes())
                    || super::projected_form_matches(
                        &root,
                        path,
                        input.as_bytes(),
                        output.as_bytes(),
                        &mut warnings,
                    );
            (accepted, warnings)
        };
        let before = r#"<Action callType="Before">Start</Action>"#;
        let after = r#"<Action callType="After">Finish</Action>"#;
        let duplicate = form(&format!("<Action>Old</Action>{before}{after}"));
        let separate = form(&format!("{after}{before}"));
        for status in ["Own", "Adopted"] {
            std::fs::write(
                root.join("Example.xml"),
                format!(
                    "<MetaDataObject><Form><Properties><ObjectBelonging>{status}</ObjectBelonging></Properties></Form></MetaDataObject>"
                ),
            )
            .unwrap();
            let kept = if status == "Own" {
                form("<Action>Start</Action><Action>Finish</Action>")
            } else {
                form(&format!("{before}{after}"))
            };
            let (accepted, warnings) = compare(&duplicate, &kept);
            assert!(accepted);
            assert_eq!(warnings.len(), 1);
            assert!(warnings[0].contains("Old") && warnings[0].contains(path));
            assert_eq!(compare(&separate, &kept), (true, vec![]));
            assert_eq!(
                compare(&duplicate, &kept.replace("Run", "Other")),
                (false, vec![])
            );
            assert_eq!(compare(&separate, &form(after)), (false, vec![]));
        }
    }

    #[test]
    fn load_verifies_a_generated_bar_only_on_an_added_form() {
        let root = tmp("added-table-bar");
        let path = "CommonForms/Example/Ext/Form.xml";
        let config = "<MetaDataObject><Configuration><Properties><ScriptVariant>English</ScriptVariant></Properties></Configuration></MetaDataObject>";
        write(&root, "Configuration.xml", config);
        let form = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.22"><ChildItems><Table name="Grid" id="0"><ContextMenu name="Menu" id="3"/></Table></ChildItems></Form>"#;
        let exported = form.replace(
            "</Table>",
            r#"<AutoCommandBar name="GridCommandBar" id="4"/></Table>"#,
        );
        let added = diff(&[], &[path], &[]);
        let changed = diff(&[path], &[], &[]);
        let project = |diff: &TreeDiff, ordinary| {
            added_form_bars(&root, path, form.as_bytes(), diff, ordinary, !ordinary)
        };
        let projected = project(&added, true).unwrap();
        assert!(edited_source_matches_export(
            path,
            &projected,
            exported.as_bytes()
        ));
        assert!(!edited_source_matches_export(
            path,
            &projected,
            exported.replace("GridCommandBar", "Other").as_bytes()
        ));
        assert!(project(&changed, true).is_none());

        write(&root, "Configuration.xml", &config.replace("<Properties>", "<Properties><ConfigurationExtensionPurpose>Customization</ConfigurationExtensionPurpose>"));
        let descriptor = r#"<MetaDataObject version="2.22"><CommonForm><Properties><ObjectBelonging>Own</ObjectBelonging></Properties></CommonForm></MetaDataObject>"#;
        write(&root, "CommonForms/Example.xml", descriptor);
        assert!(edited_source_matches_export(
            path,
            &project(&added, false).unwrap(),
            exported.as_bytes()
        ));
        assert!(project(&changed, false).is_none());
        write(
            &root,
            "CommonForms/Example.xml",
            &descriptor.replace("Own", "Adopted"),
        );
        assert!(project(&added, false).is_none());
    }

    #[test]
    fn form_readback_checks_nested_table_visibility_and_location() {
        let path = "CommonForms/Example/Ext/Form.xml";
        let same =
            |a: &str, b: &str| edited_source_matches_export(path, a.as_bytes(), b.as_bytes());
        for version in ["2.21", "2.22"] {
            let form = |properties: &str| {
                format!(
                    r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="{version}"><ChildItems><GanttChartField name="Chart" id="1"><Table name="Grid" id="2">{properties}</Table></GanttChartField></ChildItems></Form>"#
                )
            };
            let auto = form("<ShowCommandBar>auto</ShowCommandBar>");
            let hidden = form("<ShowCommandBar>false</ShowCommandBar>");
            let none = form(
                "<CommandBarLocation>None</CommandBarLocation><ShowCommandBar>false</ShowCommandBar>",
            );
            assert!(same(&form(""), &auto));
            assert!(same(&hidden, &none));
            assert!(!same(&form(""), &none));
            assert!(!same(&hidden, &auto));
            assert!(!same(&auto, &form("")));
        }
    }

    #[test]
    fn form_readback_accepts_only_measured_221_defaults() {
        let form = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xs="http://www.w3.org/2001/XMLSchema" version="2.21">
            <AutoCommandBar name="Bar" id="-1"><ChildItems><Button name="Dismiss" id="9"><CommandName>Form.StandardCommand.Close</CommandName></Button></ChildItems></AutoCommandBar>
            <ChildItems>
                <LabelDecoration name="Note" id="1"><Title>text</Title></LabelDecoration>
                <Table name="Rows" id="2"><ContextMenu name="Menu" id="3"/><AutoCommandBar name="Commands" id="4"/>
                    <ChildItems><InputField name="Cell" id="5"><Title>value</Title><ReadOnly>true</ReadOnly></InputField></ChildItems>
                </Table>
            </ChildItems>
            <Parameters><Parameter name="Text"><Type><v8:Type>xs:string</v8:Type></Type></Parameter></Parameters>
        </Form>"#;
        let native = form
            .replace("<Title>text", r#"<Title formatted="false">text"#)
            .replace("</Type>", "<v8:StringQualifiers><v8:Length>0</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers></Type>")
            .replace("<Title>value</Title><ReadOnly>true</ReadOnly>", "<ReadOnly>true</ReadOnly><Title>value</Title>")
            .replace(r#"id="4"/>"#, r#"id="4"/><ExtendedTooltip name="RowsExtendedTooltip" id="10"/>"#);
        let same = |a: &str, b: &str| {
            super::edited_source_matches_export(
                "CommonForms/Example/Ext/Form.xml",
                a.as_bytes(),
                b.as_bytes(),
            )
        };
        assert!(same(form, &native));
        assert!(!same(&native, form));
        for changed in [
            native.replace("formatted=\"false\"", "formatted=\"true\""),
            native.replace(">0<", ">42<"),
            native.replace("Variable", "Fixed"),
            native.replace(">true<", ">false<"),
            native.replace("StandardCommand.Close", "StandardCommand.Cancel"),
            native.replace("<CommandName>Form.StandardCommand.Close</CommandName>", ""),
            native.replace("RowsExtendedTooltip", "Wrong"),
            native.replace("id=\"10\"", "id=\"11\""),
        ] {
            assert!(!same(form, &changed), "{changed}");
        }
        assert!(!same(
            &form.replace("2.21", "2.20"),
            &native.replace("2.21", "2.20")
        ));
        assert!(!super::edited_source_matches_export(
            "Other.xml",
            form.as_bytes(),
            native.as_bytes()
        ));
    }

    #[test]
    fn filesystem_module_verification_projects_only_expected_source_bytes() {
        let raw = b"Procedure Smoke() Export\nEndProcedure\n";
        let native = b"\xef\xbb\xbfProcedure Smoke() Export\r\nEndProcedure\r\n";
        assert!(super::edited_source_matches_export(
            "Ext/Module.bsl",
            raw,
            raw
        ));
        assert!(super::edited_source_matches_export(
            "Ext/Module.bsl",
            raw,
            native
        ));
        assert!(!super::edited_source_matches_export(
            "Ext/Module.bin",
            raw,
            native
        ));
        assert!(!super::edited_source_matches_export(
            "Ext/Module.txt",
            raw,
            native
        ));
        // The projection branch compares exact native bytes, rather than
        // accepting a body obtained by normalizing both sides.
        assert!(!super::edited_source_matches_export(
            "Ext/Module.bsl",
            raw,
            b"\xef\xbb\xbfProcedure Smoke() Export\nEndProcedure\n",
        ));
        assert!(!super::edited_source_matches_export(
            "Ext/Module.bsl",
            raw,
            b"\xef\xbb\xbfProcedure Changed() Export\r\nEndProcedure\r\n",
        ));
    }

    use super::*;
    use std::fs;

    fn native_module_fixture() -> Vec<u8> {
        use crate::v8_container::{V8Element, build_v8_container, make_v8_element_header};
        let mut info_header = make_v8_element_header("info");
        info_header[..16].copy_from_slice(&[0x17; 16]);
        let mut text_header = make_v8_element_header("text");
        text_header[..16].copy_from_slice(&[0x29; 16]);
        crate::module_blob::deflate_raw(
            &build_v8_container(&[
                V8Element {
                    name: "info".into(),
                    header: info_header,
                    data: b"\xef\xbb\xbf{3,1,1,\"retained-context\",0}".to_vec(),
                },
                V8Element {
                    name: "text".into(),
                    header: text_header,
                    data: b"\xef\xbb\xbf// old\r\n".to_vec(),
                },
            ])
            .unwrap(),
        )
        .unwrap()
    }

    fn assert_module_context_preserved(base: &[u8], packed: &[u8], text: &[u8]) {
        let parse = |bytes: &[u8]| {
            crate::v8_container::parse_v8_container(&inflate_raw(bytes).unwrap()).unwrap()
        };
        let before = parse(base);
        let after = parse(packed);
        assert_eq!(after.len(), 2);
        for name in ["info", "text"] {
            let old = before.iter().find(|element| element.name == name).unwrap();
            let new = after.iter().find(|element| element.name == name).unwrap();
            assert_eq!(new.header, old.header, "{name} header");
            assert_eq!(
                new.data,
                if name == "info" {
                    old.data.as_slice()
                } else {
                    text
                }
            );
        }
    }

    #[test]
    fn compiled_module_edit_preserves_native_info_and_headers() {
        let root = tmp("compiled-module-context");
        let path = "CommonModules/Owned/Ext/Module.bsl";
        let key = "23eac911-1056-4e85-92d7-6467c511eb49.0";
        write(&root, path, "// edited\n");
        let base = native_module_fixture();
        let compiled = compiled::compile_edit(
            &root,
            [(key.to_owned(), base.clone())].into_iter().collect(),
            &diff(&[path], &[], &[]),
            &keys(&[(path, key)]),
            None,
            &crate::mssql::FormImports::new(&root),
        )
        .unwrap();
        assert_module_context_preserved(
            &base,
            &compiled.rows[key],
            &module_text(&root, path).unwrap(),
        );
    }

    #[test]
    fn overlay_module_edit_preserves_native_info_and_headers() {
        use ibcmd_core::storage::{
            CompressionKind, OpaqueStorageMetadata, StorageName, StorageOrigin, StoragePayloads,
        };
        let root = tmp("overlay-module-context");
        let path = "CommonModules/Owned/Ext/Module.bsl";
        let key = "23eac911-1056-4e85-92d7-6467c511eb49.0";
        write(&root, path, "// edited\n");
        let base = native_module_fixture();
        let entry = StorageEntry::new(
            StorageName::new(key).unwrap(),
            StorageKey::new(key).unwrap(),
            MultipartIdentity::single(),
            OpaqueStorageMetadata::empty(),
            StoragePayloads::new(base.clone(), inflate_raw(&base).unwrap()).unwrap(),
            CompressionKind::raw_deflate(),
            StorageOrigin::new(
                StorageProfileId::parse(OVERLAY_PROFILE).unwrap(),
                StorageProvenance::new("fixture:load-native-module").unwrap(),
            ),
        )
        .unwrap();
        let target = StoragePatchTarget::new(
            StorageKey::new(key).unwrap(),
            MultipartIdentity::single(),
            StorageProvenance::new("fixture:module-edit").unwrap(),
        );
        let mut codec = LoadCodec {
            edited: &root,
            modules: [(key.to_owned(), path.to_owned())].into_iter().collect(),
            forms: BTreeMap::new(),
            base_has_versions: false,
        };
        let packed = codec
            .resolve_needs_base(&target, entry.logical_key(), &entry)
            .unwrap();
        assert_module_context_preserved(&base, &packed, &module_text(&root, path).unwrap());
    }

    fn tmp(tag: &str) -> crate::test_scratch::TestScratch {
        let dir =
            std::env::temp_dir().join(format!("ibcmd-load-unit-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        crate::test_scratch::TestScratch::adopt(dir)
    }

    fn write(root: &std::path::Path, rel: &str, text: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn config_versions_keeps_unstamped_owners_without_their_children() {
        let tree = tmp("unstamped");
        write(
            &tree,
            CONFIG_DUMP_INFO,
            r#"<ConfigDumpInfo format="Hierarchical" version="2.20"><ConfigVersions>
<Metadata name="Catalog.A" id="a"><Metadata name="Catalog.A.Attribute.Help" id="b"/></Metadata>
</ConfigVersions></ConfigDumpInfo>"#,
        );
        assert_eq!(
            config_versions(&tree.join(CONFIG_DUMP_INFO)),
            BTreeMap::from([("a".to_owned(), String::new())])
        );
    }

    fn diff(changed: &[&str], added: &[&str], removed: &[&str]) -> TreeDiff {
        let own = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect();
        TreeDiff {
            changed: own(changed),
            added: own(added),
            removed: own(removed),
        }
    }

    fn keys(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(p, k)| ((*p).to_owned(), (*k).to_owned()))
            .collect()
    }

    #[test]
    fn changed_module_is_a_module_edit() {
        let plan = classify(
            &diff(&["О/Ext/ObjectModule.bsl"], &[], &[]),
            &keys(&[("О/Ext/ObjectModule.bsl", "o.0")]),
        );
        assert!(plan.unsupported.is_empty());
        assert_eq!(
            plan.edits,
            vec![Edit::Module {
                key: "o.0".into(),
                text_path: "О/Ext/ObjectModule.bsl".into()
            }]
        );
    }

    #[test]
    fn closed_module_bin_replaced_by_bsl_is_a_module_edit() {
        let plan = classify(
            &diff(
                &[],
                &["CommonModules/М/Ext/Module.bsl"],
                &["CommonModules/М/Ext/Module.bin"],
            ),
            &keys(&[("CommonModules/М/Ext/Module.bin", "u1.0")]),
        );
        assert!(plan.unsupported.is_empty());
        assert_eq!(
            plan.edits,
            vec![Edit::Module {
                key: "u1.0".into(),
                text_path: "CommonModules/М/Ext/Module.bsl".into()
            }]
        );
    }

    #[test]
    fn form_xml_change_is_unsupported_beside_a_form_module_edit() {
        let plan = classify(
            &diff(
                &["О/Forms/Ф/Ext/Form.xml", "О/Forms/Ф/Ext/Form/Module.bsl"],
                &[],
                &[],
            ),
            &keys(&[
                ("О/Forms/Ф/Ext/Form.xml", "f.0"),
                ("О/Forms/Ф/Ext/Form/Module.bsl", "f.0"),
            ]),
        );
        assert_eq!(plan.unsupported, vec!["О/Forms/Ф/Ext/Form.xml"]);
        assert_eq!(
            plan.edits,
            vec![Edit::FormBody {
                key: "f.0".into(),
                module: "О/Forms/Ф/Ext/Form/Module.bsl".into(),
            }]
        );
    }

    #[test]
    fn configuration_module_is_a_module_edit() {
        let plan = classify(
            &diff(&["Ext/SessionModule.bsl"], &[], &[]),
            &keys(&[("Ext/SessionModule.bsl", "c.7")]),
        );
        assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
        assert_eq!(
            plan.edits,
            vec![Edit::Module {
                key: "c.7".into(),
                text_path: "Ext/SessionModule.bsl".into()
            }]
        );
    }

    #[test]
    fn closed_configuration_module_replaced_by_source_is_a_module_edit() {
        let plan = classify(
            &diff(
                &[],
                &["Ext/ManagedApplicationModule.bsl"],
                &["Ext/ManagedApplicationModule.bin"],
            ),
            &keys(&[("Ext/ManagedApplicationModule.bin", "c.6")]),
        );
        assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
        assert_eq!(
            plan.edits,
            vec![Edit::Module {
                key: "c.6".into(),
                text_path: "Ext/ManagedApplicationModule.bsl".into()
            }]
        );
    }

    #[test]
    fn the_scratch_export_is_removed_even_when_the_load_panics() {
        let dir = std::env::temp_dir().join(format!("ibcmd-scratch-test-{}", std::process::id()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&dir);
        fs::create_dir_all(dir.join("a")).unwrap();
        let guarded = dir.clone();
        let outcome = std::panic::catch_unwind(move || {
            let _scratch = Scratch(guarded, true);
            panic!("mid-load");
        });
        assert!(outcome.is_err());
        assert!(!dir.exists());
    }

    #[test]
    fn only_a_module_bin_pairs_with_source_text() {
        // A binary template (`Template.bin`) is no closed module: its
        // replacement by a `.bsl` is no module edit.
        let plan = classify(
            &diff(
                &[],
                &["Catalogs/С/Templates/Т/Ext/Template.bsl"],
                &["Catalogs/С/Templates/Т/Ext/Template.bin"],
            ),
            &keys(&[("Catalogs/С/Templates/Т/Ext/Template.bin", "t.0")]),
        );
        assert!(plan.edits.is_empty(), "{:?}", plan.edits);
        assert_eq!(plan.unsupported.len(), 2, "{:?}", plan.unsupported);
    }

    #[test]
    fn held_module_text_uses_existing_storage_policy() {
        for (input, expected) in [
            (b"// line\n".as_slice(), b"// line\r\n".as_slice()),
            (
                b"\xef\xbb\xbf// line\n".as_slice(),
                b"\xef\xbb\xbf// line\r\n".as_slice(),
            ),
            (b"// line\r\n".as_slice(), b"// line\r\n".as_slice()),
            ("А\n".as_bytes(), "А\r\n".as_bytes()),
            (b"tail\r".as_slice(), b"tail\r".as_slice()),
        ] {
            assert_eq!(
                super::module_text_from_bytes(input, "Ext/Module.bsl").unwrap(),
                expected
            );
        }
        assert_eq!(
            super::module_text_from_bytes(&[0xff], "Ext/Module.bsl").unwrap_err(),
            "Ext/Module.bsl: module text must be UTF-8 (save the file as UTF-8)"
        );
    }

    #[test]
    fn module_text_is_utf8_with_crlf_line_ends() {
        let root = tmp("utf8");
        write(&root, "М/Ext/Module.bsl", "\u{feff}А = 1;\nБ = 2;\n");
        assert_eq!(
            module_text(&root, "М/Ext/Module.bsl").unwrap(),
            "\u{feff}А = 1;\r\nБ = 2;\r\n".as_bytes()
        );
        fs::write(
            root.join("М/Ext/Module.bsl"),
            [0xc0u8, b' ', b'=', b' ', b'1'],
        )
        .unwrap();
        let error = module_text(&root, "М/Ext/Module.bsl").unwrap_err();
        assert!(error.contains("М/Ext/Module.bsl"), "{error}");
        assert!(error.contains("UTF-8"), "{error}");
    }

    #[test]
    fn diff_skips_dot_entries_of_either_tree() {
        let (a, b) = (tmp("dot-a"), tmp("dot-b"));
        write(&a, "М/Ext/Module.bsl", "same");
        write(&b, "М/Ext/Module.bsl", "same");
        write(&b, ".git/config", "[core]");
        write(&b, ".vscode/settings.json", "{}");
        write(&a, ".complete", "");
        assert_eq!(diff_trees(&a, &b).unwrap(), TreeDiff::default());
    }

    #[test]
    fn unsupported_message_lists_at_most_twenty_paths() {
        let paths = (0..25).map(|i| format!("О{i}.xml")).collect::<Vec<_>>();
        let message = LoadError::Unsupported(paths).to_string();
        assert!(message.contains("О19.xml"), "{message}");
        assert!(!message.contains("О20.xml"), "{message}");
        assert!(message.contains("5 more"), "{message}");
    }

    #[test]
    fn form_module_alone_edits_the_form_body() {
        let plan = classify(
            &diff(&["О/Forms/Ф/Ext/Form/Module.bsl"], &[], &[]),
            &keys(&[
                ("О/Forms/Ф/Ext/Form.xml", "f.0"),
                ("О/Forms/Ф/Ext/Form/Module.bsl", "f.0"),
            ]),
        );
        assert_eq!(
            plan.edits,
            vec![Edit::FormBody {
                key: "f.0".into(),
                module: "О/Forms/Ф/Ext/Form/Module.bsl".into(),
            }]
        );
    }

    #[test]
    fn unmapped_change_is_refused() {
        let plan = classify(
            &diff(&["О/Ext/ObjectModule.bsl"], &[], &[]),
            &BTreeMap::new(),
        );
        assert!(plan.edits.is_empty());
        assert_eq!(plan.unsupported, vec!["О/Ext/ObjectModule.bsl"]);
    }

    #[test]
    fn metadata_xml_and_structural_changes_are_unsupported() {
        let plan = classify(
            &diff(&["О.xml"], &["О/Templates/Н.xml"], &["О/Ext/Help.xml"]),
            &keys(&[("О.xml", "main"), ("О/Ext/Help.xml", "o.1")]),
        );
        assert!(plan.edits.is_empty());
        assert_eq!(
            plan.unsupported,
            vec!["О.xml", "О/Templates/Н.xml", "О/Ext/Help.xml"]
        );
    }

    #[test]
    fn module_text_line_ends_become_crlf() {
        assert_eq!(crlf(b"a\nb\r\nc\n"), b"a\r\nb\r\nc\r\n".to_vec());
        assert_eq!(crlf(b"\xef\xbb\xbfx"), b"\xef\xbb\xbfx".to_vec());
    }

    #[test]
    fn diff_reports_changed_added_and_removed_files() {
        let (a, b) = (tmp("a"), tmp("b"));
        write(&a, "Обработка/Ext/ObjectModule.bsl", "old");
        write(&b, "Обработка/Ext/ObjectModule.bsl", "new");
        write(&a, "Обработка/Ext/Module.bin", "x");
        write(&b, "Обработка/Ext/Module.bsl", "y");
        write(&a, "Обработка.xml", "same");
        write(&b, "Обработка.xml", "same");
        let d = diff_trees(&a, &b).unwrap();
        assert_eq!(d.changed, vec!["Обработка/Ext/ObjectModule.bsl"]);
        assert_eq!(d.added, vec!["Обработка/Ext/Module.bsl"]);
        assert_eq!(d.removed, vec!["Обработка/Ext/Module.bin"]);
    }
}
