//! `--base` and `--sync` of a configuration export (Untru/ibcmd-rs#362): the
//! options of the platform's `config export` that write only what changed
//! since an earlier export and bring a folder in line with the configuration.
//! The native command takes its sync base from the output directory. Only
//! the custom exporter accepts an explicit base together with sync.
//!
//! What changed is read off the versions of the stored rows, as the issue
//! asks. The `versions` row of the Config table holds one version per row,
//! and the `ConfigDumpInfo.xml` an export writes lists them by row id
//! (`<Metadata name="…" id="…" configVersion="…">`, one top-level element per
//! row; a nested `<Metadata>` is a part of its owner's row, an attribute or a
//! command, and has no version of its own).
//!
//! - `--base=<ConfigDumpInfo.xml>`: a row whose entry the base lists with the
//!   same version and the same name is not converted at all, so none of its
//!   files is written. Every other row (changed, new, or not listed in a
//!   `ConfigDumpInfo.xml` at all) is exported exactly as a full export writes
//!   it, and `ConfigDumpInfo.xml` is written for the whole configuration.
//!   A rename converts every row (`renamed_since`): rows refer to an object
//!   by its id, so the rows whose files name a renamed object or attribute
//!   need not change their version while their files change
//!   (`Configuration.xml` lists every object by name).
//! - `--sync` removes only obsolete outputs attributable to the previous
//!   inventory. A custom sync without a base converts every row.
//!   Shared inputs are compared before looking for UUIDs. Rebuild users
//!   of changed indexes even when their rows contain no affected id.
//!   An unknown dependency requires a full conversion with a reason.
//!
//! Each row writes the files of its own entry only: the converter of a row
//! (`dump_table_row_bytes`) writes its module text, its metadata XML and its
//! source asset from its own bytes and the indexes every row shares, and
//! `tests/export_base_sync.rs` checks on the fixtures that the files written
//! by the rows of the entries of a `ConfigDumpInfo.xml`, one entry at a time,
//! make up a full export, each file written by exactly one entry.
//!
//! Predefined items have no individual entries in `ConfigDumpInfo.xml`.
//! Compare their names and generated type ids before withdrawing the old
//! inventory. Without it, sync needs an empty directory or a recovery copy.
//!
//! `--sync` touches only the export's own part of the folder:
//! `Configuration.xml`, `ConfigDumpInfo.xml`, `Ext/` and the metadata
//! collection folders (`Catalogs/`, ...), and never a dot directory, so a
//! `.git`, a README or a `manifest.json` beside the tree stays.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::legacy_version::InfobaseConfigSourceVersion;
use crate::mssql_dump::{
    BinaryConfigRow, ConfigRow, ConfigRowHeader, MetadataTextRow, SourceAsset, SourceAssetKind,
    build_dump_file_name_batches, inflate_raw_deflate,
};
use ibcmd_compiler_families::compiler::families::assets::{SourceAssetRegistry, SourceAssetRole};
use ibcmd_metadata_model::metadata_model::{
    bodies_predefined::predefined_path,
    brace::parse_row,
    export::{
        GeneratedTypeName, ObjectNames,
        names::{predefined_names_from_row, predefined_suffix},
        object_names, owned_object_names,
    },
    index::{NESTED_COLLECTIONS, ROOT_COLLECTIONS},
    xml::{Element, MetadataXml, parse_element_tree},
};
use ibcmd_schema::metadata_kind::CONFIGURATION_KIND;
use ibcmd_schema::metadata_storage_facts::{PREDEFINED_DATA_TAG, PREDEFINED_ITEM_TAG};
use rayon::prelude::*;
use uuid::Uuid;

pub use publication::SyncPublication;

#[cfg(test)]
mod publication_tests;
#[cfg(test)]
mod reference_tests;

/// The file the export writes for the whole configuration.
#[doc(hidden)]
pub const CONFIG_DUMP_INFO: &str = ibcmd_xml::config_dump_info::FILE_NAME;

/// Native incremental export cannot safely represent removed or renamed objects.
#[derive(Debug)]
#[doc(hidden)]
pub struct NativeFullExportRequired;

impl std::fmt::Display for NativeFullExportRequired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the configuration requires a full native export")
    }
}

impl std::error::Error for NativeFullExportRequired {}

/// The one layout this export writes (`format="Hierarchical"`).
const HIERARCHICAL: &str = ibcmd_xml::config_dump_info::HIERARCHICAL;

/// One top-level `<Metadata>` of a ConfigDumpInfo.xml: one stored row.
#[derive(Clone, Debug, PartialEq, Eq)]
#[doc(hidden)]
pub struct DumpInfoEntry {
    pub name: String,
    pub id: String,
    pub config_version: String,
}

/// A ConfigDumpInfo.xml as read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[doc(hidden)]
pub struct DumpInfo {
    /// `format` of the root element (`Hierarchical`).
    pub(crate) layout: Option<String>,
    /// `version` of the root element: the XML format (`2.20`, `2.21`).
    pub(crate) format_version: Option<String>,
    /// The rows: the top-level `<Metadata>` of `<ConfigVersions>`.
    pub entries: Vec<DumpInfoEntry>,
    /// The parts of the rows: the `<Metadata>` nested in them (attributes,
    /// tabular sections, commands, ...), (owner id, part id) -> name. They have no version.
    pub parts: BTreeMap<(String, String), String>,
}

impl DumpInfo {
    pub fn parse(xml: &[u8]) -> Result<Self> {
        let document = ibcmd_xml::config_dump_info::ConfigDumpInfo::parse(xml)?;
        let mut info = Self {
            layout: document.layout,
            format_version: document.format_version,
            ..Self::default()
        };
        for entry in document.entries {
            for part in entry.children {
                info.parts
                    .entry((entry.id.clone(), part.id))
                    .or_insert(part.name);
            }
            info.entries.push(DumpInfoEntry {
                name: entry.name,
                id: entry.id,
                config_version: entry.config_version,
            });
        }
        Ok(info)
    }

    pub fn read(path: &Path) -> Result<Self> {
        let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
        Self::parse(&bytes).with_context(|| format!("failed to read {}", path.display()))
    }

    fn by_id(&self) -> HashMap<&str, &DumpInfoEntry> {
        self.entries
            .iter()
            .map(|entry| (entry.id.as_str(), entry))
            .collect()
    }
}

/// What `--base` and `--sync` asked of an export, read before the export
/// writes anything (the base may be the folder's own ConfigDumpInfo.xml).
#[derive(Clone, Debug)]
pub(crate) struct IncrementalExport {
    base: Option<(PathBuf, DumpInfo)>,
    pub(super) sync: bool,
    native_versions: bool,
}

/// How an export with `--base` or `--sync` went, for the report.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct IncrementalExportSummary {
    /// `incremental`: the rows of unchanged entries were not converted;
    /// `full`: every row was.
    pub mode: String,
    /// Why every row was converted, when it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<PathBuf>,
    pub sync: bool,
    /// Entries converted, including retained rows affected by changed targets.
    pub changed_entries: usize,
    /// Entries left as they are: neither converted nor written.
    pub unchanged_entries: usize,
    /// Entries of the base the configuration no longer has.
    pub removed_entries: usize,
    /// Files written, `ConfigDumpInfo.xml` included.
    pub written_files: usize,
    /// Files `--sync` removed, relative to the output directory.
    #[serde(default)]
    pub removed_files: Vec<String>,
    /// Logical row reads after index preparation on the streamed export path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reads: Option<IncrementalReads>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncrementalReads {
    /// Retained rows fetched solely to search for changed UUIDs.
    pub reference_rows: usize,
    pub reference_batches: usize,
    /// Of those rows, how many also needed a conversion read.
    pub reference_rereads: usize,
    /// All rows fetched by the conversion batches, including those rereads.
    pub conversion_rows: usize,
}

/// The names ConfigDumpInfo.xml gives the configuration, read before any row
/// is converted.
#[derive(Clone, Debug, Default)]
pub(crate) struct ConfigurationNames {
    /// Rows named whole by the configuration's references, id -> name
    /// (`canonical_reference_names`); a row it lacks is its owner's name and
    /// a role.
    pub(crate) rows: BTreeMap<String, String>,
    /// The parts of the rows, (owner id, part id) -> name (`child_reference_names`).
    pub(crate) parts: BTreeMap<(String, String), String>,
}

/// Which rows an export converts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RowSelection {
    /// Rows with the same version and name that need no new projection.
    pub(crate) unchanged: BTreeSet<String>,
    /// The role of each unchanged row named by its owner and a role
    /// (`Catalog.X.ObjectModule`): the last segment of its name in the base.
    /// The new ConfigDumpInfo.xml names such a row from the file its
    /// conversion writes (`config_dump_top_name`); the row is the base's, so
    /// its role is the base's.
    pub(crate) role_hints: BTreeMap<String, String>,
    /// Versioned entries converted, including affected referrers.
    pub(crate) changed: BTreeSet<String>,
    /// Entries of the base the configuration does not list.
    pub(crate) removed: BTreeSet<String>,
    /// Why every row is converted, when it is.
    pub(crate) full_reason: Option<String>,
    pub(super) reads: IncrementalReads,
}

impl IncrementalExport {
    /// `None` when neither option is given.
    pub(crate) fn load(base: Option<&Path>, sync: bool, output_dir: &Path) -> Result<Option<Self>> {
        if base.is_none() && !sync {
            return Ok(None);
        }
        if sync {
            SyncPublication::recover_completed(output_dir)?;
            if output_dir.try_exists()? && !output_dir.join(CONFIG_DUMP_INFO).try_exists()? {
                SyncPublication::missing_inventory_reason(output_dir)?;
            }
        } else {
            SyncPublication::check_patch_target(output_dir)?;
        }
        let base = match base {
            // A failed publication deliberately leaves no local inventory.
            // A misspelled external --base remains an error.
            Some(path)
                if sync
                    && !path.try_exists()?
                    && std::path::absolute(path)?
                        == std::path::absolute(output_dir.join(CONFIG_DUMP_INFO))? =>
            {
                None
            }
            Some(path) => {
                let info = DumpInfo::read(path).with_context(|| {
                    format!("--base {} is not a ConfigDumpInfo.xml", path.display())
                })?;
                Some((path.to_path_buf(), info))
            }
            None => None,
        };
        Ok(Some(Self {
            base,
            sync,
            native_versions: false,
        }))
    }

    pub(crate) fn use_native_versions(mut self) -> Self {
        self.native_versions = true;
        self
    }

    pub(crate) fn base_row_ids(&self) -> impl Iterator<Item = &str> {
        self.base()
            .into_iter()
            .flat_map(|base| base.entries.iter().map(|entry| entry.id.as_str()))
    }

    pub(crate) fn is_native(&self) -> bool {
        self.native_versions
    }

    pub(super) fn native_sync(&self) -> bool {
        self.native_versions && self.sync
    }

    /// Validate the inventory used by this export, independently of CLI preflight.
    /// Custom exports retain their full-export fallback and deletion semantics.
    pub(crate) fn select_for_export(
        &self,
        current: &BTreeMap<String, String>,
        names: Option<&ConfigurationNames>,
        source_version: InfobaseConfigSourceVersion,
    ) -> Result<RowSelection> {
        if self.native_versions
            && let Some(base) = self.base()
        {
            let names = names.ok_or(NativeFullExportRequired)?;
            if base.entries.iter().any(|entry| {
                !current.contains_key(&entry.id) || names.rows.get(&entry.id) != Some(&entry.name)
            }) || !renamed_since(base, current, names).is_empty()
                || base
                    .parts
                    .iter()
                    .any(|(id, name)| names.parts.get(id) != Some(name))
            {
                return Err(NativeFullExportRequired.into());
            }
        }
        Ok(self.select(current, names, source_version))
    }

    pub(crate) fn base_path(&self) -> Option<&Path> {
        self.base.as_ref().map(|(path, _)| path.as_path())
    }

    fn base(&self) -> Option<&DumpInfo> {
        self.base.as_ref().map(|(_, info)| info)
    }

    /// The rows to convert. `current` is the configuration's `versions` (row
    /// id -> configVersion), `names` the names its ConfigDumpInfo.xml gives,
    /// `None` when they could not be read.
    pub(crate) fn select(
        &self,
        current: &BTreeMap<String, String>,
        names: Option<&ConfigurationNames>,
        source_version: InfobaseConfigSourceVersion,
    ) -> RowSelection {
        let full = |reason: String| RowSelection {
            changed: current.keys().cloned().collect(),
            removed: self
                .base()
                .map(|base| {
                    base.entries
                        .iter()
                        .filter(|entry| !current.contains_key(&entry.id))
                        .map(|entry| entry.id.clone())
                        .collect()
                })
                .unwrap_or_default(),
            full_reason: Some(reason),
            ..RowSelection::default()
        };
        let Some(base) = self.base() else {
            return full("no --base: every row is exported".to_owned());
        };
        // Another XML format rewrites every file.
        if !self.native_versions && base.format_version.as_deref() != Some(source_version.as_str())
        {
            return full(format!(
                "the base is of XML version {}, the export writes {}",
                base.format_version.as_deref().unwrap_or("(none)"),
                source_version.as_str()
            ));
        }
        if base
            .layout
            .as_deref()
            .is_some_and(|layout| layout != HIERARCHICAL)
        {
            return full(format!(
                "the base is of format {}, the export writes {HIERARCHICAL}",
                base.layout.as_deref().unwrap_or_default()
            ));
        }
        let Some(names) = names else {
            return full("the configuration's names could not be read".to_owned());
        };
        // A rename moves names in the files of other objects:
        // `Configuration.xml` lists every object by name, a subsystem its
        // content, a form the attributes it shows. Their rows refer to the
        // object by its id (the export names every reference through
        // `object_refs`), so their versions need not move with the name.
        // Only a full export renders those files as they are now.
        let renamed = renamed_since(base, current, names);
        if !renamed.is_empty() {
            let shown = renamed.iter().take(5).cloned().collect::<Vec<_>>();
            let more = renamed.len().saturating_sub(shown.len());
            return full(format!(
                "renamed since the base, which other objects' files name: {}{}",
                shown.join(", "),
                if more > 0 {
                    format!(" and {more} more")
                } else {
                    String::new()
                }
            ));
        }
        let listed = base.by_id();
        let mut selection = RowSelection::default();
        for (id, version) in current {
            let unchanged = listed
                .get(id.as_str())
                .filter(|entry| &entry.config_version == version)
                .and_then(|entry| same_name(id, &entry.name, &names.rows));
            match unchanged {
                Some(role) => {
                    selection.unchanged.insert(id.clone());
                    if let Some(role) = role {
                        selection.role_hints.insert(id.clone(), role);
                    }
                }
                None => {
                    selection.changed.insert(id.clone());
                }
            }
        }
        selection.removed = base
            .entries
            .iter()
            .filter(|entry| !current.contains_key(&entry.id))
            .map(|entry| entry.id.clone())
            .collect();
        selection
    }

    pub(super) fn check_previous(
        &self,
        output_dir: &Path,
        selection: &mut RowSelection,
    ) -> Result<()> {
        if self.sync {
            let path = output_dir.join(CONFIG_DUMP_INFO);
            if !path.try_exists()? {
                selection.require_full(SyncPublication::missing_inventory_reason(output_dir)?);
            } else if let Some(base) = self.base()
                && selection.full_reason.is_none()
                && DumpInfo::read(&path)? != *base
            {
                selection.require_full(format!("{CONFIG_DUMP_INFO} does not match --base"));
            }
        }
        Ok(())
    }

    pub(super) fn prepare_publication(
        &self,
        output_dir: &Path,
        selection: &RowSelection,
    ) -> Result<SyncPublication> {
        SyncPublication::prepare(output_dir, self.sync, &selection.unchanged)
    }

    pub(super) fn summary(
        &self,
        written_files: usize,
        removed_files: Vec<String>,
        selection: &RowSelection,
    ) -> IncrementalExportSummary {
        IncrementalExportSummary {
            mode: if selection.full_reason.is_some() {
                "full"
            } else {
                "incremental"
            }
            .to_owned(),
            reason: selection.full_reason.clone(),
            base: self.base_path().map(Path::to_path_buf),
            sync: self.sync,
            changed_entries: selection.changed.len(),
            unchanged_entries: selection.unchanged.len(),
            removed_entries: selection.removed.len(),
            written_files,
            reads: Some(selection.reads),
            removed_files,
        }
    }
}

// Referrers whose row versions did not move. Compare targets per owner:
// two owners can share a child id, and only one can lose it. Only after
// comparison do we need a single set of UUIDs for the text scan.

pub(super) struct ReferenceInputs<'a> {
    pub(super) render: &'a dyn Fn(&MetadataTextRow) -> Result<Vec<u8>>,
    pub(super) output_dir: &'a Path,
    pub(super) names: &'a ConfigurationNames,
    pub(super) descriptors: &'a BTreeMap<&'a str, &'a MetadataTextRow>,
    pub(super) predefined: &'a [ConfigRow],
    pub(super) assets: &'a BTreeMap<String, SourceAsset>,
    pub(super) headers: &'a [ConfigRowHeader],
}

impl IncrementalExport {
    pub(super) fn refresh_references(
        &self,
        selection: &mut RowSelection,
        inputs: ReferenceInputs<'_>,
        fetch: impl Fn(&BTreeSet<String>) -> Result<Vec<BinaryConfigRow>>,
    ) -> Result<()> {
        let Some(base) = self.base().filter(|_| self.sync) else {
            return Ok(());
        };
        if selection.unchanged.is_empty() {
            return Ok(());
        }
        let (targets, shared) = match inputs.changed_targets(base, selection) {
            Ok(changes) => changes,
            Err(error) => {
                selection.require_full(format!("cannot compare reference targets: {error:#}"));
                return Ok(());
            }
        };
        if targets.is_empty() && shared.is_empty() {
            return Ok(());
        }

        // Descriptors and predefined bodies are already in memory. Request
        // only other bodies that resolve names, in the usual bounded batches.
        let mut bodies = BTreeSet::new();
        let mut descriptors = Vec::new();
        for entry in &base.entries {
            let id = entry.id.as_str();
            if !selection.unchanged.contains(id) {
                continue;
            }
            if shared.refresh_body(entry, inputs.assets.get(id)) {
                selection.include(id);
                continue;
            }
            if targets.is_empty() {
                continue;
            }
            if let Some(&row) = inputs.descriptors.get(id) {
                descriptors.push(row);
            } else if !id.contains('.') || inputs.resolves_names(id, &entry.name) {
                bodies.insert(entry.id.clone());
            }
        }
        let affected = ibcmd_parallel::install_memory_bound_or_inline(|| {
            descriptors
                .into_par_iter()
                .filter(|row| mentions(row.text.as_bytes(), &targets))
                .collect::<Vec<_>>()
        });
        for row in affected {
            selection.include(&row.file_name);
        }
        for row in inputs.predefined {
            if bodies.remove(&row.file_name)
                && mentions(&inflate_raw_deflate(&row.binary_bytes()?)?, &targets)
            {
                selection.include(&row.file_name);
            }
        }
        if bodies.is_empty() {
            return Ok(());
        }
        for batch in build_dump_file_name_batches(inputs.headers, &bodies) {
            crate::cancel::check()?;
            let mut pending = batch.into_iter().collect::<BTreeSet<_>>();
            let rows = fetch(&pending)?;
            selection.reads.reference_batches += 1;
            selection.reads.reference_rows += rows.len();
            for row in &rows {
                ensure!(
                    pending.remove(&row.file_name) && row.part_no == 0,
                    "unexpected row in reference scan: {}",
                    row.file_name
                );
            }
            ensure!(
                pending.is_empty(),
                "missing rows in reference scan: {pending:?}"
            );
            // Even DCS and MOXCEL store the referenced UUID text directly
            // inside their raw-deflated frames. No XML rendering is needed.
            let affected = ibcmd_parallel::install_memory_bound_or_inline(|| {
                rows.into_par_iter()
                    .map(|row| {
                        let text = inflate_raw_deflate(&row.binary).with_context(|| {
                            format!("cannot inspect references in {}", row.file_name)
                        })?;
                        Ok(mentions(&text, &targets).then_some(row.file_name))
                    })
                    .collect::<Result<Vec<_>>>()
            })?;
            for id in affected.into_iter().flatten() {
                selection.reads.reference_rereads += 1;
                selection.include(&id);
            }
        }
        Ok(())
    }
}

impl RowSelection {
    pub(super) fn require_full(&mut self, reason: String) {
        self.full_reason = Some(reason);
        self.changed.append(&mut self.unchanged);
        self.role_hints.clear();
    }

    pub(super) fn include(&mut self, id: &str) {
        if let Some(id) = self.unchanged.take(id) {
            self.role_hints.remove(&id);
            self.changed.insert(id);
        }
    }
}

// Search canonical UUIDs anywhere, including quoted text and either half
// of a type.value pair. No allocation or case conversion per occurrence.
fn mentions(text: &[u8], targets: &HashSet<Uuid>) -> bool {
    text.windows(uuid::fmt::Hyphenated::LENGTH)
        .any(|candidate| Uuid::try_parse_ascii(candidate).is_ok_and(|id| targets.contains(&id)))
}

type TargetNames = HashMap<Uuid, String>;

fn compare_targets(old: &TargetNames, new: &TargetNames, changed: &mut HashSet<Uuid>) {
    for (id, name) in old {
        if new.get(id) != Some(name) {
            changed.insert(*id);
        }
    }
    changed.extend(new.keys().filter(|id| !old.contains_key(*id)));
}

impl ReferenceInputs<'_> {
    fn changed_targets(
        &self,
        base: &DumpInfo,
        selection: &RowSelection,
    ) -> Result<(HashSet<Uuid>, shared::Changes)> {
        let mut ids = HashSet::new();
        let mut shared = shared::Changes::default();
        let current = &self.names.parts;
        if !base.parts.keys().eq(current.keys()) {
            for (before, after) in [(&base.parts, current), (current, &base.parts)] {
                for key in before.keys().filter(|key| !after.contains_key(*key)) {
                    ensure!(
                        !selection.unchanged.contains(&key.0),
                        "inconsistent part inventory for an unchanged descriptor"
                    );
                    ids.insert(Uuid::parse_str(&key.1)?);
                }
            }
        }
        if selection.removed.is_empty() && selection.changed.is_empty() {
            return Ok((ids, shared));
        }
        let listed = base.by_id();
        let predefined = std::cell::LazyCell::new(|| {
            self.predefined
                .iter()
                .map(|row| (row.file_name.as_str(), row))
                .collect::<HashMap<_, _>>()
        });
        for id in selection.changed.iter().chain(&selection.removed) {
            let old = listed.get(id.as_str()).map(|entry| entry.name.as_str());
            let present = selection.changed.contains(id);
            if let Some((owner, suffix)) = id.split_once('.') {
                let owner_transition = selection.removed.contains(owner)
                    || (selection.changed.contains(owner) && !listed.contains_key(owner));
                shared.body(self.assets.get(id), id, old, present, owner_transition)?;
                let name = self
                    .names
                    .rows
                    .get(owner)
                    .map(String::as_str)
                    .or_else(|| old.and_then(|name| name.rsplit_once('.').map(|(owner, _)| owner)))
                    .context("missing body owner name")?;
                let kind = name.rsplit('.').nth(1).context("missing body owner kind")?;
                if predefined_suffix(kind) != Some(suffix) {
                    continue;
                }
                let before = if old.is_some() {
                    self.previous_items(name)
                        .context("previous predefined list unavailable or incomplete")?
                } else {
                    TargetNames::new()
                };
                let after = if present {
                    let row = predefined
                        .get(id.as_str())
                        .context("missing predefined body")?;
                    current_items(kind, row).context("current predefined list incomplete")?
                } else {
                    TargetNames::new()
                };
                // The user may have loaded the edited file into the base.
                // Equal projected names then hide the old UUID/name mapping.
                if old.is_some() && present && before == after {
                    let path = predefined_path(&self.descriptor_path(name)?);
                    bail!(
                        "{} already has the new predefined names, previous names unknown",
                        relative_string(path.strip_prefix(self.output_dir)?)
                    );
                }
                compare_targets(&before, &after, &mut ids);
                shared.predefined = true;
                continue;
            }
            if old.is_none() || !present {
                ids.insert(Uuid::parse_str(id)?);
            }
            // The configuration names the roster. Its own identity is
            // separate from the storage key and it produces no types.
            let name = old
                .or_else(|| self.names.rows.get(id).map(String::as_str))
                .context("missing descriptor name")?;
            let kind = name.rsplit('.').nth(1).context("missing descriptor kind")?;
            let path = self.descriptor_path(name)?;
            let relative = relative_string(path.strip_prefix(self.output_dir)?);
            let previous = old
                .map(|_| fs::read(&path))
                .transpose()
                .with_context(|| format!("previous {kind} descriptor {id} unavailable"))?;
            let xml = previous.as_deref().map(MetadataXml::parse).transpose()?;
            let object = xml.as_ref().map(MetadataXml::object).transpose()?;
            shared
                .descriptor(
                    self,
                    base,
                    selection,
                    id,
                    kind,
                    object.zip(previous.as_deref()),
                )
                .with_context(|| format!("cannot compare {relative}"))?;
            if kind == CONFIGURATION_KIND {
                continue;
            }
            let before = if let Some(object) = object {
                previous_types(base, id, kind, object)
                    .context("previous descriptor types or parts unavailable")?
            } else {
                TargetNames::new()
            };
            let after = if present {
                let row = self
                    .descriptors
                    .get(id.as_str())
                    .context("missing current descriptor")?;
                current_types(row, name).context("current generated types unavailable")?
            } else {
                TargetNames::new()
            };
            compare_targets(&before, &after, &mut ids);
        }
        Ok((ids, shared))
    }

    fn descriptor_path(&self, name: &str) -> Result<PathBuf> {
        let segments = name.split('.').collect::<Vec<_>>();
        ensure!(
            segments
                .iter()
                .all(|part| ibcmd_1c_text::is_source_path_segment(part)),
            "invalid descriptor path"
        );
        let dir = object_dir(&segments).context("unknown descriptor path")?;
        if dir.is_empty() {
            return Ok(self.output_dir.join("Configuration.xml"));
        }
        Ok(self.output_dir.join(format!("{dir}.xml")))
    }

    fn previous_items(&self, name: &str) -> Result<TargetNames> {
        let path = predefined_path(&self.descriptor_path(name)?);
        let root = parse_element_tree(&fs::read(path)?)?;
        ensure!(root.name == PREDEFINED_DATA_TAG, "invalid predefined list");
        let mut items = TargetNames::new();
        collect_items(&root, &mut items)?;
        Ok(items)
    }

    fn resolves_names(&self, id: &str, name: &str) -> bool {
        use SourceAssetKind::*;
        if let Some(asset) = self.assets.get(id) {
            return match &asset.kind {
                AccumulationRegisterAggregates { .. }
                | AdditionalIndexes { .. }
                | CommandInterface
                | ExchangePlanContent
                | BusinessProcessFlowchart
                | DataCompositionSchema
                | Form { .. }
                | HomePageWorkArea
                | MoxelSpreadsheet
                | PredefinedData { .. }
                | RoleRights
                | StandaloneContent
                | StyleBody
                | TemplateGraphicalScheme => true,
                ClientApplicationInterface
                | ExtPicture
                | Help
                | InflatedBase64OrBinary
                | InflatedBinary
                | ParentConfigurationFile
                | UnresolvedParentList(_)
                | Schedule
                | TemplateGeographicalSchema
                | UndeclaredFormType
                | WsDefinition => false,
            };
        }
        // Header-only discovery defers some routes to dynamic_source_asset.
        // A configuration body can have a storage owner with no bare row.
        matches!(
            shared::body_role(id, name),
            Some(
                SourceAssetRole::CommandInterface
                    | SourceAssetRole::MainSectionCommandInterface
                    | SourceAssetRole::Rights
                    | SourceAssetRole::Aggregates
                    | SourceAssetRole::Predefined
            )
        )
    }
}

mod shared {
    //! The version of a descriptor fingerprints *all* of its contributions to
    //! DumpRowContext. Only narrow a changed version when both projections expose
    //! the facts needed for that comparison. Only the live inventory can select rows.
    //!
    //! - ModelExport and EDS read names, type definitions (including aliases),
    //!   owner relationships and compatibility. A UUID scan cannot follow a
    //!   type set through another type set.
    //! - Paths, command availability, field types and declarations, register
    //!   dimensions, task addressing order and predefined formatting come from
    //!   descriptors. Forms can look up fields by position or implicit ownership.
    //! - The root supplies global modes, script, module groups and ordering.
    //! - Bodies supply predefined names, flowchart value owners and parent paths.
    //!   The inventory itself determines absence, preferred help and collisions.
    //!
    //! Unknown deltas go to full conversion. The narrow cases below keep local
    //! module edits, roster edits and catalog attribute churn off that path.

    use super::{
        BTreeSet, Context, DumpInfo, DumpInfoEntry, Element, MetadataXml, ReferenceInputs, Result,
        RowSelection, SourceAsset, SourceAssetKind, SourceAssetRegistry, SourceAssetRole, bail,
        ensure,
    };
    use ibcmd_format_schema::ObjectKind;
    use ibcmd_schema::information_register::KIND as INFORMATION_REGISTER_KIND;
    use ibcmd_schema::metadata_kind::{
        CATALOG_KIND, COMMON_MODULE_KIND, CONFIGURATION_KIND, ENUM_KIND, FORM_KIND, STYLE_KIND,
        SUBSYSTEM_KIND, TEMPLATE_KIND,
    };

    #[derive(Default)]
    pub(super) struct Changes {
        pub(super) predefined: bool,
        fields: bool,
        commands: bool,
        roster: bool,
        codes: BTreeSet<String>,
    }

    impl Changes {
        pub(super) fn is_empty(&self) -> bool {
            !self.predefined
                && !self.fields
                && !self.commands
                && !self.roster
                && self.codes.is_empty()
        }

        pub(super) fn body(
            &mut self,
            asset: Option<&SourceAsset>,
            id: &str,
            old: Option<&str>,
            present: bool,
            owner_transition: bool,
        ) -> Result<()> {
            if old.is_none() || !present {
                // The owner transition is checked independently. A new or lost
                // sibling on a retained owner can change a route without a UUID.
                ensure!(
                    owner_transition,
                    "body inventory changed for a retained owner: {id}"
                );
                self.roster = true;
            }
            let from_base = old.and_then(|name| body_role(id, name));
            let shared = matches!(
                from_base,
                Some(SourceAssetRole::ParentConfigurations | SourceAssetRole::Flowchart)
            ) || asset.is_some_and(|asset| {
                matches!(asset.kind, SourceAssetKind::BusinessProcessFlowchart)
                    || SourceAssetRegistry
                        .route(CONFIGURATION_KIND, SourceAssetRole::ParentConfigurations)
                        .is_some_and(|route| {
                            asset.primary_path == std::path::Path::new(route.relative_path())
                        })
            });
            ensure!(!shared, "body {id} supplies shared value or path indexes");
            Ok(())
        }

        pub(super) fn descriptor(
            &mut self,
            inputs: &ReferenceInputs<'_>,
            base: &DumpInfo,
            selection: &RowSelection,
            id: &str,
            kind: &str,
            previous: Option<(&Element, &[u8])>,
        ) -> Result<()> {
            let Some((previous, bytes)) = previous.filter(|_| !selection.removed.contains(id))
            else {
                if !matches!(kind, COMMON_MODULE_KIND | ENUM_KIND) {
                    bail!("{kind} membership changed shared metadata indexes");
                }
                self.roster = true;
                return Ok(());
            };
            // Only these families have a narrower comparison below. In
            // particular a changed DefinedType or characteristic pattern may
            // change a distant descriptor with no direct reference to it.
            if !matches!(
                kind,
                CONFIGURATION_KIND
                    | CATALOG_KIND
                    | SUBSYSTEM_KIND
                    | INFORMATION_REGISTER_KIND
                    | COMMON_MODULE_KIND
            ) {
                bail!("{kind} descriptor {id} changed shared metadata indexes");
            }
            let row = inputs
                .descriptors
                .get(id)
                .context("missing current descriptor")?;
            let rendered = (inputs.render)(row)?;
            ensure!(
                bytes != rendered.as_slice(),
                "descriptor already matches the new version, previous properties unknown"
            );
            let mut before = previous.clone();
            let mut after = MetadataXml::parse(&rendered)?.object()?.clone();
            ensure!(
                before.name == kind
                    && after.name == kind
                    && before.attr("uuid").is_some()
                    && before.attr("uuid") == after.attr("uuid"),
                "inconsistent {kind} descriptor identity"
            );
            let left = before
                .child_mut("Properties")
                .context("missing previous properties")?;
            let right = after
                .child_mut("Properties")
                .context("missing current properties")?;
            // The descriptor's own comment is never a lookup key.
            omit_property(left, "Comment");
            omit_property(right, "Comment");
            if matches!(kind, CATALOG_KIND | INFORMATION_REGISTER_KIND) {
                self.commands |= take_changed(left, right, "UseStandardCommands")?;
            }
            match kind {
                CATALOG_KIND => {
                    let length = take_changed(left, right, "CodeLength")?;
                    let code_type = take_changed(left, right, "CodeType")?;
                    if length || code_type {
                        self.codes.insert(id.to_owned());
                    }
                    // Added/removed attributes also change implicit form fields.
                    // Preserve the order and every property of retained children.
                    for object in [&mut before, &mut after] {
                        filter_children(object, |child| {
                            let Some(uuid) = child
                                .attr("uuid")
                                .filter(|_| child.name == ObjectKind::CatalogAttribute.xml_name())
                            else {
                                return true;
                            };
                            let key = (id.to_owned(), uuid.to_ascii_lowercase());
                            let changed = base.parts.contains_key(&key)
                                != inputs.names.parts.contains_key(&key);
                            self.fields |= changed;
                            !changed
                        });
                    }
                }
                INFORMATION_REGISTER_KIND => {
                    let old = masters(&mut before)?;
                    let new = masters(&mut after)?;
                    self.fields |= old != new;
                }
                CONFIGURATION_KIND => {
                    for key in [
                        "CompatibilityMode",
                        "ConfigurationExtensionCompatibilityMode",
                        "ScriptVariant",
                    ] {
                        ensure!(
                            !take_changed(left, right, key)?,
                            "configuration-wide {key} changed"
                        );
                    }
                    // Compare the ordered common roster. Only remove members
                    // whose added/removed row already accounts for that change.
                    let removed = base
                        .entries
                        .iter()
                        .filter(|e| selection.removed.contains(&e.id))
                        .map(|e| e.name.as_str())
                        .collect::<BTreeSet<_>>();
                    let listed = base.by_id();
                    let added = selection
                        .changed
                        .iter()
                        .filter(|id| !listed.contains_key(id.as_str()))
                        .filter_map(|id| inputs.names.rows.get(id).map(String::as_str))
                        .collect::<BTreeSet<_>>();
                    for (object, delta) in [(&mut before, removed), (&mut after, added)] {
                        filter_children(object, |child| {
                            !delta.contains(format!("{}.{}", child.name, child.text).as_str())
                        });
                    }
                    self.roster = true;
                }
                _ => {}
            }
            ensure!(
                before == after,
                "{kind} descriptor {id} changed properties or ordering with untracked consumers"
            );
            Ok(())
        }

        // Directly convert implicit consumers. This avoids a scan read followed
        // by a second read, and covers embedded or owner-relative references.
        pub(super) fn refresh_body(
            &self,
            entry: &DumpInfoEntry,
            asset: Option<&SourceAsset>,
        ) -> bool {
            let Some((owner, _)) = entry.id.split_once('.') else {
                return false;
            };
            match asset.map(|a| &a.kind) {
                Some(SourceAssetKind::Form { .. }) => !self.is_empty(),
                Some(SourceAssetKind::CommandInterface | SourceAssetKind::HomePageWorkArea) => {
                    self.commands
                }
                Some(SourceAssetKind::PredefinedData { .. }) => self.codes.contains(owner),
                Some(
                    SourceAssetKind::BusinessProcessFlowchart
                    | SourceAssetKind::TemplateGraphicalScheme,
                ) => self.predefined || self.fields,
                Some(
                    SourceAssetKind::Help
                    | SourceAssetKind::MoxelSpreadsheet
                    | SourceAssetKind::DataCompositionSchema,
                ) => self.fields || self.roster,
                Some(SourceAssetKind::StyleBody | SourceAssetKind::ExchangePlanContent) => {
                    self.roster
                }
                // Some routes are only discovered from the body itself.
                None => match body_role(&entry.id, &entry.name) {
                    Some(
                        SourceAssetRole::CommandInterface
                        | SourceAssetRole::MainSectionCommandInterface
                        | SourceAssetRole::HomePageWorkArea,
                    ) => self.commands,
                    Some(SourceAssetRole::Predefined) => self.codes.contains(owner),
                    Some(SourceAssetRole::Help) => self.fields || self.roster,
                    Some(SourceAssetRole::Flowchart) => self.fields || self.predefined,
                    _ => match entry.name.rsplit('.').next() {
                        Some(FORM_KIND) => !self.is_empty(),
                        Some(TEMPLATE_KIND) => self.fields || self.roster || self.predefined,
                        Some(STYLE_KIND) => self.roster,
                        _ => false,
                    },
                },
                _ => false,
            }
        }
    }

    pub(super) fn body_role(id: &str, name: &str) -> Option<SourceAssetRole> {
        let (_, suffix) = id.split_once('.')?;
        let kind = name.rsplit('.').nth(2)?;
        Some(SourceAssetRegistry.route_by_suffix(kind, suffix)?.role())
    }

    fn omit_property(properties: &mut Element, key: &str) {
        properties.children.retain(|child| child.name != key);
    }

    fn filter_children(object: &mut Element, keep: impl FnMut(&Element) -> bool) {
        if let Some(children) = object.child_mut("ChildObjects") {
            children.children.retain(keep);
            if children.text.trim().is_empty() {
                children.text.clear();
            }
        }
    }

    fn take_changed(before: &mut Element, after: &mut Element, key: &str) -> Result<bool> {
        let a = before
            .explicit_scalar(key)?
            .with_context(|| format!("missing previous {key}"))?;
        let b = after
            .explicit_scalar(key)?
            .with_context(|| format!("missing current {key}"))?;
        let changed = a != b;
        omit_property(before, key);
        omit_property(after, key);
        Ok(changed)
    }

    fn masters(object: &mut Element) -> Result<Vec<String>> {
        let mut values = Vec::new();
        if let Some(children) = object.child_mut("ChildObjects") {
            for dimension in children
                .children
                .iter_mut()
                .filter(|c| c.name == ObjectKind::InformationRegisterDimension.xml_name())
            {
                let props = dimension
                    .child_mut("Properties")
                    .context("missing dimension properties")?;
                let master = props
                    .explicit_scalar("Master")?
                    .context("missing dimension Master")?;
                values.push(master.to_owned());
                omit_property(props, "Master");
            }
        }
        Ok(values)
    }
}

fn insert_target(map: &mut TargetNames, id: &str, name: String) -> Result<()> {
    let id = Uuid::parse_str(id)?;
    ensure!(!id.is_nil() && !name.is_empty(), "invalid reference target");
    ensure!(map.insert(id, name).is_none(), "duplicate reference target");
    Ok(())
}

fn current_items(kind: &str, row: &ConfigRow) -> Result<TargetNames> {
    let text = inflate_raw_deflate(&row.binary_bytes()?)?;
    let names = predefined_names_from_row(kind, &text)?;
    ensure!(names.complete, "unverified list structure");
    let mut items = TargetNames::new();
    for (uuid, name) in names.items {
        insert_target(&mut items, &uuid, name)?;
    }
    Ok(items)
}

fn collect_items(parent: &Element, items: &mut TargetNames) -> Result<()> {
    for item in &parent.children {
        ensure!(
            item.name == PREDEFINED_ITEM_TAG,
            "unexpected predefined list element"
        );
        insert_target(
            items,
            item.attr("id").context("missing item id")?,
            item.child_text("Name")
                .context("missing item name")?
                .to_owned(),
        )?;
        for children in item.children_named("ChildItems") {
            collect_items(children, items)?;
        }
    }
    Ok(())
}

// ConfigDumpInfo includes inline objects (including enum values), but no
// generated types. They live in InternalInfo, also on nested objects.
fn collect_types(
    object: &Element,
    owner: &str,
    base: &DumpInfo,
    types: &mut Vec<GeneratedTypeName>,
) -> Result<()> {
    for info in object.children_named("InternalInfo") {
        for ty in info.children_named("GeneratedType") {
            types.push(GeneratedTypeName {
                name: ty.attr("name").context("missing type name")?.to_owned(),
                category: ty
                    .attr("category")
                    .context("missing type category")?
                    .to_owned(),
                type_id: ty
                    .child_text("TypeId")
                    .context("missing type id")?
                    .to_owned(),
                value_id: ty.child_text("ValueId").unwrap_or_default().to_owned(),
            });
        }
    }
    if let Some(children) = object.child("ChildObjects") {
        for child in &children.children {
            if let Some(id) = child.attr("uuid") {
                ensure!(
                    base.parts
                        .contains_key(&(owner.to_owned(), id.to_ascii_lowercase())),
                    "base has no entry for an inline child"
                );
                collect_types(child, owner, base, types)?;
            }
        }
    }
    Ok(())
}

fn previous_types(base: &DumpInfo, id: &str, kind: &str, object: &Element) -> Result<TargetNames> {
    ensure!(
        object.name == kind
            && object
                .attr("uuid")
                .is_some_and(|uuid| uuid.eq_ignore_ascii_case(id)),
        "previous descriptor identity mismatch"
    );
    let mut names = ObjectNames::default();
    collect_types(object, id, base, &mut names.types)?;
    generated_targets(&object.name, names)
}

fn current_types(row: &MetadataTextRow, name: &str) -> Result<TargetNames> {
    let (path, _) = name.rsplit_once('.').context("missing descriptor kind")?;
    let tree = parse_row(row.text.as_bytes())?;
    let (kind, names) = match path.rsplit_once('.') {
        Some((parent, kind)) => (kind, owned_object_names(kind, &tree, parent)?),
        None => (path, object_names(path, &tree)?),
    };
    ensure!(
        names.uuid.eq_ignore_ascii_case(&row.file_name),
        "current descriptor identity mismatch"
    );
    generated_targets(kind, names)
}

// NameIndex::add keys generated names by TypeId. ValueId is not a lookup key.
fn generated_targets(kind: &str, names: ObjectNames) -> Result<TargetNames> {
    ensure!(
        names.has_generated_types_for(kind),
        "incomplete generated type list"
    );
    let mut types = TargetNames::new();
    for ty in names.types {
        insert_target(&mut types, &ty.type_id, ty.name)?;
    }
    Ok(types)
}

/// `old -> new` for every row and part the base names otherwise than the
/// configuration does.
fn renamed_since(
    base: &DumpInfo,
    current: &BTreeMap<String, String>,
    names: &ConfigurationNames,
) -> Vec<String> {
    let mut renamed = Vec::new();
    for entry in &base.entries {
        if !current.contains_key(&entry.id) {
            continue;
        }
        let now = match names.rows.get(&entry.id) {
            Some(name) => Some(name.clone()),
            // `<owner>.<role>`: the owner's name now, the role the base's
            None => entry.id.rsplit_once('.').and_then(|(owner, _)| {
                let (_, role) = entry.name.rsplit_once('.')?;
                Some(format!("{}.{role}", names.rows.get(owner)?))
            }),
        };
        if let Some(now) = now
            && now != entry.name
        {
            renamed.push(format!("{} -> {now}", entry.name));
        }
    }
    // A part can move to another owner. Match stable owner/part pairs first,
    // then look only at newly added pairs when checking for moves.
    let added_parts = names
        .parts
        .iter()
        .filter(|(key, _)| !base.parts.contains_key(*key))
        .map(|((_, part), name)| (part, name))
        .collect::<BTreeMap<_, _>>();
    for (key, name) in &base.parts {
        let now = names
            .parts
            .get(key)
            .or_else(|| added_parts.get(&key.1).copied());
        if let Some(now) = now
            && now != name
        {
            renamed.push(format!("{name} -> {now}"));
        }
    }
    renamed
}

/// `Some(role)` when the configuration names the row `id` as the base did
/// (`base_name`): `Some(None)` for a row named whole by the configuration's
/// references, `Some(Some(role))` for one named by its owner and a role.
/// `None` when the name moved or cannot be told.
fn same_name(
    id: &str,
    base_name: &str,
    names: &BTreeMap<String, String>,
) -> Option<Option<String>> {
    if let Some(current) = names.get(id) {
        return (current == base_name).then_some(None);
    }
    // `config_dump_top_name`: a row the references do not name is its
    // owner's reference (`<owner id>.<n>`) and a role.
    let (owner_id, _) = id.rsplit_once('.')?;
    let owner = names.get(owner_id)?;
    let (base_owner, role) = base_name.rsplit_once('.')?;
    (base_owner == owner && !role.is_empty()).then(|| Some(role.to_owned()))
}

/// The folder of a metadata kind in the export (`Catalog` -> `Catalogs`,
/// `Form` -> `Forms`, `Command` -> `Commands`). A command has no file of its
/// own but its module lies in `<owner>/Commands/<name>/Ext/CommandModule.bsl`
/// (`mssql_dump` joins `Commands` for it).
fn collection_folder(kind: &str) -> Option<&'static str> {
    ROOT_COLLECTIONS
        .iter()
        .chain(NESTED_COLLECTIONS)
        .chain(&[("Commands", "Command")])
        .find_map(|(folder, of)| (*of == kind).then_some(*folder))
}

/// The folder of the object `Kind.Name[.Kind.Name]...` relative to the
/// export root: `Catalogs/X`, `Catalogs/X/Forms/F`, `Subsystems/A/Subsystems/B`;
/// empty for the configuration itself. `None` when a kind has no known folder.
fn object_dir(segments: &[&str]) -> Option<String> {
    if let ["Configuration", _] = segments {
        return Some(String::new());
    }
    if segments.is_empty() || !segments.len().is_multiple_of(2) {
        return None;
    }
    let mut parts = Vec::with_capacity(segments.len());
    for pair in segments.chunks(2) {
        let [kind, name] = pair else {
            return None;
        };
        if name.is_empty() {
            return None;
        }
        parts.push(collection_folder(kind)?);
        parts.push(*name);
    }
    Some(parts.join("/"))
}

/// Which entry of a ConfigDumpInfo.xml a file of the export belongs to,
/// by the entry's name:
///
/// - an object `Kind.Name` writes `<folder>.xml` (`Catalogs/X.xml`); the
///   configuration writes `Configuration.xml`;
/// - a role of an object, `<object>.<Role>`, writes `<folder>/Ext/<Role>.<ext>`
///   and anything under `<folder>/Ext/<Role>/` (`Ext/Form.xml` and
///   `Ext/Form/Module.bsl` of a form, `Ext/Help.xml` and `Ext/Help/ru.html`);
///   the configuration's roles lie in the root's `Ext/`.
///
/// The name of a role is the file name `ConfigDumpInfo.xml` takes it from
/// (`config_dump_top_name` names it by the stem of the file the row writes),
/// so the two directions agree by construction.
#[derive(Debug, Default)]
#[doc(hidden)]
pub struct Ownership<'a> {
    files: HashMap<String, &'a str>,
    role_stems: HashMap<String, &'a str>,
    folders: HashMap<String, &'a str>,
}

impl<'a> Ownership<'a> {
    pub fn new(entries: &'a [DumpInfoEntry]) -> Self {
        let mut ownership = Self::default();
        for entry in entries {
            let segments = entry.name.split('.').collect::<Vec<_>>();
            if segments.len() < 2 {
                continue;
            }
            let id = entry.id.as_str();
            if segments.len() % 2 == 0 {
                let Some(dir) = object_dir(&segments) else {
                    continue;
                };
                if dir.is_empty() {
                    ownership.files.insert("Configuration.xml".to_owned(), id);
                    ownership.folders.insert("Ext".to_owned(), id);
                } else {
                    ownership.files.insert(format!("{dir}.xml"), id);
                    ownership.folders.insert(dir, id);
                }
            } else {
                let (role, owner) = segments.split_last().expect("two segments at least");
                let Some(dir) = object_dir(owner) else {
                    continue;
                };
                let stem = if dir.is_empty() {
                    format!("Ext/{role}")
                } else {
                    format!("{dir}/Ext/{role}")
                };
                ownership.role_stems.insert(stem, id);
            }
        }
        ownership
    }

    /// The entry whose own file `relative` (`/`-separated) is: the object's
    /// XML, or a file of a role.
    pub fn exact(&self, relative: &str) -> Option<&'a str> {
        if let Some(id) = self.files.get(relative).copied() {
            return Some(id);
        }
        let (folder, file) = relative.rsplit_once('/').unwrap_or(("", relative));
        if let Some((stem, _)) = file.rsplit_once('.') {
            let stem = if folder.is_empty() {
                stem.to_owned()
            } else {
                format!("{folder}/{stem}")
            };
            if let Some(id) = self.role_stems.get(&stem).copied() {
                return Some(id);
            }
        }
        ancestors(relative).find_map(|ancestor| self.role_stems.get(ancestor).copied())
    }

    /// The innermost object whose folder holds `relative`.
    pub fn folder(&self, relative: &str) -> Option<&'a str> {
        ancestors(relative).find_map(|ancestor| self.folders.get(ancestor).copied())
    }
}

/// The folders above a relative path, the innermost first.
fn ancestors(relative: &str) -> impl Iterator<Item = &str> {
    let mut rest = relative;
    std::iter::from_fn(move || {
        let (parent, _) = rest.rsplit_once('/')?;
        rest = parent;
        Some(parent)
    })
}

/// Whether `relative` lies in the export's own part of a folder:
/// `Configuration.xml`, `ConfigDumpInfo.xml`, `Ext/` and the collection
/// folders of the configuration's root kinds; never under a dot entry.
pub(crate) fn in_export_territory(relative: &str) -> bool {
    if relative.split('/').any(|part| part.starts_with('.')) {
        return false;
    }
    match relative.split_once('/') {
        None => relative == "Configuration.xml" || relative == CONFIG_DUMP_INFO,
        Some((first, _)) => {
            first == "Ext" || ROOT_COLLECTIONS.iter().any(|(folder, _)| *folder == first)
        }
    }
}

mod publication {
    //! ConfigDumpInfo.xml is the commit point for a tree. The temporary copy
    //! records ownership and the final inventory digest. It must never supply
    //! versions for row selection.

    use super::{
        BTreeMap, BTreeSet, CONFIG_DUMP_INFO, Context, Deserialize, DumpInfo, HashSet, MetadataXml,
        Path, PathBuf, Result, Serialize, SourceAssetKind, SourceAssetRegistry, SourceAssetRole,
        ensure, fs, object_dir, obsolete_files, prune_folders,
    };
    use crate::mssql_dump::{
        output_writer::publish_inventory,
        source_assets::{
            multiple_parent_configurations, parent_configuration_entry, template_body_source_asset,
        },
    };
    use ibcmd_1c_text::is_source_path_segment;
    use ibcmd_compiler_families::compiler::families::assets::SourceAssetCodec;
    use ibcmd_format_schema::basic_form::{FORM_TYPE_VALUES, MANAGED_FORM, ORDINARY_FORM};
    use ibcmd_format_schema::exchange_plan::KIND as EXCHANGE_PLAN_KIND;
    use ibcmd_metadata_blob::{parse_ext_picture_file_name_from_xml, parse_help_pages_from_xml};
    use ibcmd_schema::metadata_kind::{
        BUSINESS_PROCESS_KIND, COMMON_TEMPLATE_KIND, FORM_KIND, SCHEDULED_JOB_KIND, STYLE_KIND,
        TEMPLATE_BODY_SUFFIX, TEMPLATE_KIND, WS_REFERENCE_KIND,
    };
    use sha2::{Digest, Sha256};

    const PENDING: &str = ".ibcmd-sync-pending.json";
    const RECOVERY: &str =
        "run a full export into an empty directory or retry --sync without --base";

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Previous {
        inventory: String,
        // Set only after all data writes and removals succeeded.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        next_sha256: Option<[u8; 32]>,
        // The role alone does not identify a template format or a picture
        // payload. Preserve those facts before their descriptors are replaced.
        variants: BTreeMap<String, Variant>,
    }

    #[derive(Serialize, Deserialize)]
    pub(super) enum Variant {
        Unknown,
        Form(String),
        Template { kind: String, pages: Vec<String> },
        Parent(String),
        Parents(Vec<String>),
        Picture(String),
        Pages(Vec<String>),
    }

    #[derive(Default)]
    pub(super) struct Candidates {
        files: HashSet<String>,
        pictures: HashSet<String>,
    }

    impl Candidates {
        pub(super) fn paths(&self) -> impl Iterator<Item = &String> {
            self.files.iter().chain(&self.pictures)
        }

        pub(super) fn owns(&self, root: &Path, relative: &str) -> bool {
            if self.files.contains(relative) {
                return true;
            }
            // A user-edited Picture.xml can name any file. Check only obsolete
            // payloads, against the same format detector that named them.
            self.pictures.contains(relative)
                && old_file(root, relative).is_some_and(|bytes| {
                    Path::new(relative)
                        .file_name()
                        .is_some_and(|name| name == ibcmd_1c_vocab::ext_picture_file_name(&bytes))
                })
        }
    }

    /// A publication in progress. Dropping it on error leaves the backup intact.
    #[doc(hidden)]
    pub struct SyncPublication {
        root: PathBuf,
        backup: Option<Previous>,
        pending: Option<PathBuf>,
        candidates: Candidates,
    }

    impl SyncPublication {
        /// Check both sides of the inventory rename before a possible no-op.
        /// With no live file the backup must survive for a full retry.
        pub fn recover_completed(root: &Path) -> Result<()> {
            ibcmd_xml::source_tree::check_overwrite(root)?;
            let pending = root.join(PENDING);
            let inventory = root.join(CONFIG_DUMP_INFO);
            if !regular_file(&pending)? || !regular_file(&inventory)? {
                return Ok(());
            }
            let saved = read_backup(&pending)?;
            let live = fs::read(&inventory)?;
            let matches = match saved.next_sha256 {
                Some(expected) => inventory_digest(&live) == expected,
                // Stopped before withdrawing the old inventory.
                None => live == saved.inventory.as_bytes(),
            };
            ensure!(
                matches,
                "conflicting {CONFIG_DUMP_INFO} and {PENDING}. Run a full export into an empty directory"
            );
            DumpInfo::parse(saved.inventory.as_bytes())
                .with_context(|| format!("invalid inventory in {PENDING}"))?;
            DumpInfo::parse(&live)?;
            fs::remove_file(pending).with_context(|| format!("cannot remove {PENDING}"))?;
            Ok(())
        }

        pub fn check_patch_target(root: &Path) -> Result<()> {
            Self::recover_completed(root)?;
            ensure!(
                !regular_file(&root.join(PENDING))?,
                "interrupted export in {}: {RECOVERY}",
                root.display()
            );
            Ok(())
        }

        /// A backup authorizes recovery only. Its versions cannot prove a
        /// file survived an interrupted publication.
        pub fn missing_inventory_reason(root: &Path) -> Result<String> {
            let pending = root.join(PENDING);
            if regular_file(&pending)? {
                let saved = read_backup(&pending)?;
                DumpInfo::parse(saved.inventory.as_bytes())
                    .with_context(|| format!("invalid inventory in {PENDING}"))?;
                return Ok(format!("interrupted export withdrew {CONFIG_DUMP_INFO}"));
            }
            ensure!(
                fs::read_dir(root)?.next().transpose()?.is_none(),
                "non-empty output directory has no {CONFIG_DUMP_INFO} or {PENDING}. Run a full export into an empty directory"
            );
            Ok(format!(
                "missing {CONFIG_DUMP_INFO} in the empty output directory"
            ))
        }

        /// Finish any committed publication before capturing descriptor evidence.
        pub fn prepare(root: &Path, sync: bool, unchanged: &BTreeSet<String>) -> Result<Self> {
            Self::recover_completed(root)?;
            let inventory = root.join(CONFIG_DUMP_INFO);
            let pending = root.join(PENDING);
            let mut publication = Self {
                root: root.to_owned(),
                backup: None,
                pending: None,
                candidates: Candidates::default(),
            };
            let live = regular_file(&inventory)?;
            let mut previous = if regular_file(&pending)? {
                ensure!(sync, "interrupted export: {RECOVERY}");
                ensure!(!live, "{PENDING} appeared during publication");
                let saved = read_backup(&pending)?;
                publication.pending = Some(pending);
                saved
            } else if live {
                Previous {
                    inventory: fs::read_to_string(&inventory)?,
                    next_sha256: None,
                    variants: BTreeMap::new(),
                }
            } else {
                if sync {
                    Self::missing_inventory_reason(root)?;
                }
                return Ok(publication);
            };
            let info = DumpInfo::parse(previous.inventory.as_bytes())?;
            // After interruption, files in the tree may already be new.
            // Only a live inventory lets us collect old descriptor evidence.
            let candidates = old_outputs(
                live.then_some(root),
                &info,
                unchanged,
                &mut previous.variants,
            );
            if sync {
                publication.candidates = candidates;
            }
            if live {
                publication.backup = Some(previous);
            }
            Ok(publication)
        }

        /// Rename and unlink leave their target intact on failure. If the
        /// first one fails, the old inventory is still valid.
        fn change(&mut self, apply: impl FnOnce() -> std::io::Result<()>) -> Result<()> {
            crate::cancel::check()?;
            let Some(previous) = &self.backup else {
                return apply().map_err(Into::into);
            };
            let pending = self.root.join(PENDING);
            let inventory = self.root.join(CONFIG_DUMP_INFO);
            ensure!(
                fs::read(&inventory)? == previous.inventory.as_bytes(),
                "{CONFIG_DUMP_INFO} changed during conversion. Run a full export into an empty directory"
            );
            publish_inventory(&pending, &serde_json::to_vec(previous)?)
                .with_context(|| format!("cannot save {CONFIG_DUMP_INFO} before publication"))?;
            fs::remove_file(&inventory)
                .with_context(|| format!("cannot withdraw {CONFIG_DUMP_INFO}"))?;
            if let Err(error) = apply() {
                publish_inventory(&inventory, previous.inventory.as_bytes())
                    .with_context(|| format!("cannot restore {CONFIG_DUMP_INFO} after {error}"))?;
                fs::remove_file(pending)?;
                return Err(error.into());
            }
            self.pending = Some(pending);
            self.backup = None;
            Ok(())
        }

        pub fn replace(&mut self, staged: &Path, path: &Path) -> Result<()> {
            let result = if path.strip_prefix(&self.root) == Ok(Path::new(CONFIG_DUMP_INFO)) {
                // A retry can publish a different generation. Record the actual
                // staged bytes atomically while the inventory is still absent.
                if let Some(pending) = &self.pending {
                    let mut saved = read_backup(pending)?;
                    saved.next_sha256 = Some(inventory_digest(&fs::read(staged)?));
                    publish_inventory(pending, &serde_json::to_vec(&saved)?)
                        .with_context(|| format!("cannot update {PENDING}"))?;
                }
                fs::rename(staged, path).map_err(anyhow::Error::from)
            } else {
                self.change(|| fs::rename(staged, path))
            };
            result.with_context(|| format!("failed to publish {}", path.display()))
        }

        /// Walk the old tree before replacing any files. Delete obsolete
        /// outputs only once all replacements have succeeded.
        pub fn publish_data(
            &mut self,
            written: &[PathBuf],
            write: impl FnOnce(&mut Self) -> Result<()>,
        ) -> Result<Vec<String>> {
            let removed = obsolete_files(&self.root, written, &self.candidates)?;
            write(self)?;
            for relative in &removed {
                let path = self.root.join(relative);
                self.change(|| fs::remove_file(&path))
                    .with_context(|| format!("failed to remove {}", path.display()))?;
            }
            prune_folders(&self.root, &removed);
            Ok(removed)
        }

        /// Keep the recovery evidence until the new inventory is in place.
        pub fn finish(self) -> Result<()> {
            if let Some(pending) = self.pending {
                fs::remove_file(pending)?;
            }
            Ok(())
        }
    }

    fn inventory_digest(bytes: &[u8]) -> [u8; 32] {
        Sha256::digest(bytes).into()
    }

    fn read_backup(path: &Path) -> Result<Previous> {
        serde_json::from_slice(&fs::read(path)?)
            .with_context(|| format!("invalid interrupted export backup {PENDING}"))
    }

    fn linked(meta: &fs::Metadata) -> bool {
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
            if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return true;
            }
        }
        meta.is_symlink()
    }

    pub(super) fn walk_entry(entry: &walkdir::DirEntry) -> bool {
        // A junction can otherwise look like a regular directory on Windows.
        #[cfg(windows)]
        if !entry.metadata().is_ok_and(|meta| !linked(&meta)) {
            return false;
        }
        !entry.file_name().to_string_lossy().starts_with('.')
    }

    fn regular_file(path: &Path) -> Result<bool> {
        match fs::symlink_metadata(path) {
            Ok(meta) => {
                ensure!(
                    meta.is_file() && !linked(&meta),
                    "expected a regular file: {}",
                    path.display()
                );
                Ok(true)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    // Missing or unrecognised evidence grants no permission to delete a file.
    fn old_file(root: &Path, relative: &str) -> Option<Vec<u8>> {
        let path = root.join(relative);
        for ancestor in path.ancestors().take_while(|p| *p != root) {
            if linked(&fs::symlink_metadata(ancestor).ok()?) {
                return None;
            }
        }
        if !path.is_file() {
            return None;
        }
        fs::read(path).ok()
    }

    fn descriptor_property(root: &Path, dir: &str, family: &str, key: &str) -> Option<String> {
        let xml = MetadataXml::parse(&old_file(root, &format!("{dir}.xml"))?).ok()?;
        let object = xml.object().ok()?;
        if object.name != family {
            return None;
        }
        let value = object.child("Properties")?.explicit_scalar(key).ok()??;
        Some(value.to_owned())
    }

    fn companion(root: &Path, primary: &str, codec: SourceAssetCodec) -> Option<Variant> {
        let bytes = old_file(root, primary)?;
        if codec == SourceAssetCodec::OpaqueSupport {
            let text = std::str::from_utf8(&bytes).ok()?;
            if let Some((_, name)) = parent_configuration_entry(text) {
                return Some(Variant::Parent(name));
            }
            let names = multiple_parent_configurations(text)?
                .into_iter()
                .map(|(_, name)| name)
                .collect();
            return Some(Variant::Parents(names));
        }
        match codec {
            SourceAssetCodec::Picture => parse_ext_picture_file_name_from_xml(&bytes)
                .ok()
                .map(Variant::Picture),
            SourceAssetCodec::Help => parse_help_pages_from_xml(&bytes).ok().map(Variant::Pages),
            _ => None,
        }
    }

    // Some roles are discovered by the asset writer outside the suffix
    // registry. Accept only their documented family and exact output name.
    fn xml_role(family: &str, role: &str, suffix: &str) -> bool {
        match (family, role) {
            (EXCHANGE_PLAN_KIND, "Content")
            | (SCHEDULED_JOB_KIND, "Schedule")
            | (STYLE_KIND, "Style")
            | (WS_REFERENCE_KIND, "WSDefinition") => true,
            (BUSINESS_PROCESS_KIND, "Flowchart") => {
                suffix == ibcmd_schema::business_task::FLOWCHART_SUFFIX
            }
            (_, "AdditionalIndexes") => {
                SourceAssetRegistry.additional_indexes_suffix(family) == Some(suffix)
            }
            _ => false,
        }
    }

    fn add_pages(paths: &mut Candidates, folder: &str, pages: &[String]) {
        for page in pages.iter().filter(|s| is_source_path_segment(s)) {
            paths.files.insert(format!("{folder}/{page}.html"));
        }
    }

    fn template(root: &Path, dir: &str, family: &str) -> Option<Variant> {
        let kind = descriptor_property(root, dir, family, "TemplateType")?;
        let (file, asset) = template_body_source_asset(&kind)?;
        let pages = if matches!(asset, SourceAssetKind::Help) {
            let bytes = old_file(root, &format!("{dir}/Ext/{file}"))?;
            parse_help_pages_from_xml(&bytes).ok()?
        } else {
            Vec::new()
        };
        Some(Variant::Template { kind, pages })
    }

    fn add_companion(
        paths: &mut Candidates,
        folder: &str,
        variant: &Variant,
        codec: SourceAssetCodec,
    ) {
        match (codec, variant) {
            (SourceAssetCodec::Picture, Variant::Picture(name)) if is_source_path_segment(name) => {
                paths.pictures.insert(format!("{folder}/{name}"));
            }
            (SourceAssetCodec::Help, Variant::Pages(pages)) => {
                add_pages(paths, folder, pages);
            }
            (SourceAssetCodec::OpaqueSupport, Variant::Parent(name))
                if is_source_path_segment(name) =>
            {
                paths.files.insert(format!("{folder}/{name}.cf"));
            }
            (SourceAssetCodec::OpaqueSupport, Variant::Parents(names)) => {
                // The recovery sidecar is also an input. Recheck each
                // component before it can identify a removal candidate.
                for name in names.iter().filter(|name| is_source_path_segment(name)) {
                    paths.files.insert(format!("{folder}/{name}.cf"));
                }
            }
            _ => {}
        }
    }

    /// Enumerate exact producer paths. Ownership::exact also recognises arbitrary
    /// descendants for import selection, which is too broad for deletion.
    fn old_outputs(
        root: Option<&Path>,
        info: &DumpInfo,
        unchanged: &BTreeSet<String>,
        variants: &mut BTreeMap<String, Variant>,
    ) -> Candidates {
        let mut paths = Candidates::default();
        if info.layout.as_deref() != Some(super::HIERARCHICAL) {
            return paths;
        }
        for entry in &info.entries {
            if unchanged.contains(&entry.id) {
                continue;
            }
            let mut segments = entry.name.split('.').collect::<Vec<_>>();
            if segments.len() < 2 || !segments.iter().all(|s| is_source_path_segment(s)) {
                continue;
            }
            let role = if segments.len().is_multiple_of(2) {
                None
            } else {
                segments.pop()
            };
            let Some(dir) = object_dir(&segments) else {
                continue;
            };
            let Some(role) = role else {
                if dir.is_empty() {
                    paths.files.insert("Configuration.xml".to_owned());
                } else {
                    paths.files.insert(format!("{dir}.xml"));
                }
                continue;
            };
            let Some((_, suffix)) = entry.id.rsplit_once('.') else {
                continue;
            };
            let &[.., family, _] = segments.as_slice() else {
                continue;
            };
            let prefix = if dir.is_empty() {
                String::new()
            } else {
                format!("{dir}/")
            };
            if role == TEMPLATE_KIND
                && suffix == TEMPLATE_BODY_SUFFIX
                && matches!(family, TEMPLATE_KIND | COMMON_TEMPLATE_KIND)
            {
                let variant = variants.entry(entry.id.clone()).or_insert_with(|| {
                    root.and_then(|root| template(root, &dir, family))
                        .unwrap_or(Variant::Unknown)
                });
                if let Variant::Template { kind, pages } = variant
                    && let Some((file, asset)) = template_body_source_asset(kind)
                {
                    paths.files.insert(format!("{prefix}Ext/{file}"));
                    if matches!(asset, SourceAssetKind::Help) {
                        add_pages(&mut paths, &format!("{prefix}Ext/{role}"), pages);
                    }
                }
                continue;
            }
            if xml_role(family, role, suffix) {
                paths.files.insert(format!("{prefix}Ext/{role}.xml"));
                continue;
            }
            let Some(route) = SourceAssetRegistry.route_by_suffix(family, suffix) else {
                continue;
            };
            if route.role() == SourceAssetRole::FormModule && role == FORM_KIND {
                let variant = variants.entry(entry.id.clone()).or_insert_with(|| {
                    root.and_then(|root| descriptor_property(root, &dir, family, "FormType"))
                        .map(Variant::Form)
                        .unwrap_or(Variant::Unknown)
                });
                let Variant::Form(kind) = variant else {
                    continue;
                };
                match FORM_TYPE_VALUES.from_xml(Some(kind.as_str())) {
                    Some(ORDINARY_FORM) => {
                        paths.files.insert(format!("{prefix}Ext/Form.bin"));
                    }
                    Some(MANAGED_FORM) => {
                        paths.files.insert(format!("{prefix}Ext/Form.xml"));
                        paths
                            .files
                            .insert(format!("{prefix}{}", route.relative_path()));
                    }
                    _ => {}
                }
                continue;
            }
            if Path::new(route.file_name())
                .file_stem()
                .and_then(|s| s.to_str())
                != Some(role)
            {
                continue;
            }
            let primary = format!("{prefix}{}", route.relative_path());
            let codec = route.codec();
            if matches!(codec, SourceAssetCodec::Picture | SourceAssetCodec::Help)
                || route.role() == SourceAssetRole::ParentConfigurations
            {
                let variant = variants.entry(entry.id.clone()).or_insert_with(|| {
                    root.and_then(|root| companion(root, &primary, codec))
                        .unwrap_or(Variant::Unknown)
                });
                add_companion(&mut paths, &format!("{prefix}Ext/{role}"), variant, codec);
            }
            paths.files.insert(primary);
        }
        paths
    }
}

/// Only a file reached by walking the output directory can be removed.
/// In particular, do not follow paths supplied by an inventory or sidecar.
fn obsolete_files(
    output_dir: &Path,
    written: &[PathBuf],
    candidates: &publication::Candidates,
) -> Result<Vec<String>> {
    if candidates.paths().next().is_none() {
        return Ok(Vec::new());
    }
    let written = written
        .iter()
        .map(|path| {
            let relative = path
                .strip_prefix(output_dir)
                .context("output outside the sync directory")?;
            Ok(written_key(&relative_string(relative)))
        })
        .collect::<Result<HashSet<_>>>()?;
    // A module edit normally replaces its one old output. No directory
    // walk is needed when every candidate is still part of the export.
    if candidates
        .paths()
        .all(|path| written.contains(&written_key(path)))
    {
        return Ok(Vec::new());
    }
    let mut removed = Vec::new();
    let walk = walkdir::WalkDir::new(output_dir)
        .min_depth(1)
        .into_iter()
        .filter_entry(publication::walk_entry);
    for entry in walk {
        let entry = entry.with_context(|| format!("failed to walk {}", output_dir.display()))?;
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path().strip_prefix(output_dir)?;
        let Some(name) = path.to_str() else {
            continue;
        };
        // On Unix a literal backslash in a foreign filename is not a separator.
        let relative = name.replace(std::path::MAIN_SEPARATOR, "/");
        if !in_export_territory(&relative)
            || written.contains(&written_key(&relative))
            || !candidates.owns(output_dir, &relative)
        {
            continue;
        }
        removed.push(relative);
    }
    removed.sort();
    Ok(removed)
}

fn prune_folders(output_dir: &Path, removed: &[String]) {
    // The folders the removed files leave empty, the innermost first; a
    // folder that still holds anything stays.
    let mut folders = removed
        .iter()
        .flat_map(|relative| ancestors(relative))
        .map(str::to_owned)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    folders.sort_by_key(|folder| std::cmp::Reverse(folder.matches('/').count()));
    for folder in folders {
        let _ = fs::remove_dir(output_dir.join(&folder));
    }
}

fn relative_string(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// On case-insensitive volumes the directory can retain the old spelling
/// even after a case-only rename. Protect either spelling of a new output.
fn written_key(relative: &str) -> String {
    if cfg!(any(windows, target_os = "macos")) {
        relative.to_lowercase()
    } else {
        relative.to_owned()
    }
}

/// The output directory of an export with `--base` or `--sync`: it may hold
/// an earlier export (the point of both), so it is created when missing and
/// otherwise left as it is.
#[doc(hidden)]
pub fn prepare_output_dir(path: &Path) -> Result<()> {
    if path.exists() {
        if !path.is_dir() {
            bail!(
                "output path exists and is not a directory: {}",
                path.display()
            );
        }
        return Ok(());
    }
    fs::create_dir_all(path).with_context(|| format!("failed to create {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const V1: &str = "11111111111111111111111111111111111111";
    const V2: &str = "22222222222222222222222222222222222222";

    #[test]
    fn native_selection_refuses_unreadable_names_but_custom_retains_fallback() {
        let plan = with_base(
            dump_info("2.21", vec![entry("CommonModule.X", "a", V1)]),
            false,
        );
        let current = BTreeMap::from([("a".to_owned(), V1.to_owned())]);
        assert!(
            plan.select_for_export(&current, None, InfobaseConfigSourceVersion::V2_21)
                .unwrap()
                .full_reason
                .is_some()
        );
        let error = plan
            .use_native_versions()
            .select_for_export(&current, None, InfobaseConfigSourceVersion::V2_21)
            .unwrap_err();
        assert!(error.downcast_ref::<NativeFullExportRequired>().is_some());
    }

    #[test]
    fn a_truncated_base_manifest_is_refused() {
        for xml in [
            "<ConfigDumpInfo format=\"Hierarchical\" version=\"2.20\"><ConfigVersions>",
            "<ConfigDumpInfo format=\"Hierarchical\" version=\"2.20\"><ConfigVersions><Metadata name=\"Catalog.X\" id=\"a\" configVersion=\"v1\"/>",
        ] {
            assert!(DumpInfo::parse(xml.as_bytes()).is_err(), "accepted {xml}");
        }
    }

    fn entry(name: &str, id: &str, version: &str) -> DumpInfoEntry {
        DumpInfoEntry {
            name: name.to_owned(),
            id: id.to_owned(),
            config_version: version.to_owned(),
        }
    }

    fn dump_info(version: &str, entries: Vec<DumpInfoEntry>) -> DumpInfo {
        DumpInfo {
            layout: Some(HIERARCHICAL.to_owned()),
            format_version: Some(version.to_owned()),
            entries,
            parts: BTreeMap::new(),
        }
    }

    fn with_base(base: DumpInfo, sync: bool) -> IncrementalExport {
        IncrementalExport {
            base: Some((PathBuf::from("ConfigDumpInfo.xml"), base)),
            sync,
            native_versions: false,
        }
    }

    #[test]
    fn only_the_top_level_entries_are_rows() {
        let xml = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<ConfigDumpInfo xmlns=\"http://v8.1c.ru/8.3/xcf/dumpinfo\" format=\"Hierarchical\" version=\"2.20\">\r\n\
\t<ConfigVersions>\r\n\
\t\t<Metadata name=\"Catalog.Товары\" id=\"a\" configVersion=\"v1\">\r\n\
\t\t\t<Metadata name=\"Catalog.Товары.Attribute.Цена\" id=\"b\"/>\r\n\
\t\t</Metadata>\r\n\
\t\t<Metadata name=\"Catalog.Товары.ObjectModule\" id=\"a.0\" configVersion=\"v2\"/>\r\n\
\t\t<Metadata name=\"Language.Р&amp;Д\" id=\"c\" configVersion=\"v3\"/>\r\n\
\t</ConfigVersions>\r\n\
</ConfigDumpInfo>";
        let info = DumpInfo::parse(xml.as_bytes()).unwrap();
        assert_eq!(info.layout.as_deref(), Some("Hierarchical"));
        assert_eq!(info.format_version.as_deref(), Some("2.20"));
        assert_eq!(
            info.entries,
            vec![
                entry("Catalog.Товары", "a", "v1"),
                entry("Catalog.Товары.ObjectModule", "a.0", "v2"),
                entry("Language.Р&Д", "c", "v3"),
            ]
        );
        assert_eq!(
            info.parts,
            BTreeMap::from([(
                ("a".to_owned(), "b".to_owned()),
                "Catalog.Товары.Attribute.Цена".to_owned()
            )])
        );
        // an empty configuration lists nothing
        let empty =
            DumpInfo::parse(b"<ConfigDumpInfo version=\"2.20\"><ConfigVersions/></ConfigDumpInfo>")
                .unwrap();
        assert!(empty.entries.is_empty());
    }

    #[test]
    fn a_file_that_is_no_config_dump_info_is_refused() {
        assert!(DumpInfo::parse(b"<MetaDataObject/>").is_err());
        assert!(DumpInfo::parse(b"not xml <").is_err());
        let twice = "<ConfigDumpInfo version=\"2.20\"><ConfigVersions>\
<Metadata name=\"Language.Р\" id=\"c\" configVersion=\"v\"/>\
<Metadata name=\"Language.Р\" id=\"c\" configVersion=\"v\"/>\
</ConfigVersions></ConfigDumpInfo>";
        assert!(DumpInfo::parse(twice.as_bytes()).is_err());
        let unversioned = "<ConfigDumpInfo version=\"2.20\"><ConfigVersions>\
<Metadata name=\"Language.Р\" id=\"c\"/></ConfigVersions></ConfigDumpInfo>";
        assert!(DumpInfo::parse(unversioned.as_bytes()).is_err());
    }

    fn names(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(id, name)| ((*id).to_owned(), (*name).to_owned()))
            .collect()
    }

    fn named(rows: &[(&str, &str)]) -> ConfigurationNames {
        ConfigurationNames {
            rows: names(rows),
            parts: BTreeMap::new(),
        }
    }

    fn versions(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        names(pairs)
    }

    #[test]
    fn a_row_is_left_out_when_its_version_and_name_are_the_bases() {
        let base = dump_info(
            "2.20",
            vec![
                entry("Catalog.Товары", "a", V1),
                entry("Catalog.Товары.ObjectModule", "a.0", V1),
                entry("Catalog.Товары.Form.Форма", "f", V1),
                entry("Catalog.Товары.Form.Форма.Form", "f.0", V1),
                entry("Catalog.Удалённый", "d", V1),
            ],
        );
        let current = versions(&[
            ("a", V1),
            ("a.0", V2),
            ("f", V1),
            ("f.0", V1),
            ("n", V1),
            ("n.0", V1),
        ]);
        let refs = named(&[
            ("a", "Catalog.Товары"),
            ("f", "Catalog.Товары.Form.Форма"),
            ("n", "Catalog.Новый"),
        ]);
        let selection = with_base(base, false).select(
            &current,
            Some(&refs),
            InfobaseConfigSourceVersion::V2_20,
        );
        assert_eq!(selection.full_reason, None);
        assert_eq!(
            selection.unchanged,
            BTreeSet::from(["a", "f", "f.0"].map(str::to_owned))
        );
        // the module changed; the new object and its module are not listed
        assert_eq!(
            selection.changed,
            BTreeSet::from(["a.0", "n", "n.0"].map(str::to_owned))
        );
        assert_eq!(selection.removed, BTreeSet::from(["d".to_owned()]));
        // the form body is named by its owner and the base's role
        assert_eq!(
            selection.role_hints,
            BTreeMap::from([("f.0".to_owned(), "Form".to_owned())])
        );
    }

    #[test]
    fn sync_reports_an_unavailable_previous_predefined_list() {
        let base = dump_info(
            "2.20",
            vec![
                entry("Catalog.Items", "a", V1),
                entry("Catalog.Items.Predefined", "a.1c", V1),
                entry("Catalog.Items.ObjectModule", "a.0", V1),
                entry("Constant.Flag", "c", V1),
            ],
        );
        let plan = with_base(base, true);
        let refs = named(&[("a", "Catalog.Items"), ("c", "Constant.Flag")]);
        let select = |list, module| {
            let current = versions(&[("a", V1), ("a.1c", list), ("a.0", module), ("c", V1)]);
            plan.select(&current, Some(&refs), InfobaseConfigSourceVersion::V2_20)
        };
        let module = select(V1, V2);
        assert_eq!(module.changed, BTreeSet::from(["a.0".to_owned()]));
        assert!(module.unchanged.contains("c"));
        let mut list = select(V2, V1);
        let dir = crate::test_scratch::TestScratch::new("sync-unavailable-predefined");
        plan.refresh_references(
            &mut list,
            ReferenceInputs {
                render: &|_| panic!("no descriptor edit"),
                output_dir: &dir,
                names: &refs,
                descriptors: &BTreeMap::new(),
                predefined: &[],
                assets: &BTreeMap::new(),
                headers: &[],
            },
            |_| panic!("no body scan when the old list is unavailable"),
        )
        .unwrap();
        assert!(list.full_reason.unwrap().contains("previous predefined"));
        assert!(list.changed.contains("c"));
        assert!(list.unchanged.is_empty());
    }

    #[test]
    fn a_rename_exports_every_row() {
        let base = dump_info(
            "2.20",
            vec![
                entry("Catalog.Старый", "a", V1),
                entry("Catalog.Старый.ObjectModule", "a.0", V1),
                entry("Catalog.Старый.Form.Форма", "f", V1),
                entry("Catalog.Старый.Form.Форма.Form", "f.0", V1),
                entry("Configuration.К", "c", V1),
            ],
        );
        // The catalog row is rewritten by the rename (its version moves); its
        // form and module rows keep theirs, and so does the configuration,
        // whose Configuration.xml names the catalog.
        let current = versions(&[("a", V2), ("a.0", V1), ("f", V1), ("f.0", V1), ("c", V1)]);
        let refs = named(&[
            ("a", "Catalog.Новый"),
            ("f", "Catalog.Новый.Form.Форма"),
            ("c", "Configuration.К"),
        ]);
        let selection =
            with_base(base, true).select(&current, Some(&refs), InfobaseConfigSourceVersion::V2_20);
        assert!(selection.unchanged.is_empty(), "{selection:?}");
        assert_eq!(selection.changed.len(), 5);
        let reason = selection.full_reason.unwrap();
        assert!(
            reason.contains("Catalog.Старый -> Catalog.Новый"),
            "{reason}"
        );
        assert!(
            reason.contains("Catalog.Старый.ObjectModule -> Catalog.Новый.ObjectModule"),
            "{reason}"
        );
    }

    #[test]
    fn shared_parts_distinguish_deletion_from_a_change_of_owner() {
        let parts = |entries: &[(&str, &str)]| {
            entries
                .iter()
                .map(|(owner, name)| ((owner.to_string(), "p".to_owned()), name.to_string()))
                .collect()
        };
        let mut base = DumpInfo {
            parts: parts(&[
                ("a", "Catalog.A.Attribute.X"),
                ("b", "Catalog.B.Attribute.X"),
            ]),
            ..DumpInfo::default()
        };
        let names = ConfigurationNames {
            rows: BTreeMap::new(),
            parts: parts(&[("b", "Catalog.B.Attribute.X")]),
        };
        assert!(renamed_since(&base, &BTreeMap::new(), &names).is_empty());
        base.parts.remove(&("b".to_owned(), "p".to_owned()));
        assert_eq!(
            renamed_since(&base, &BTreeMap::new(), &names),
            ["Catalog.A.Attribute.X -> Catalog.B.Attribute.X"]
        );
    }

    #[test]
    fn a_part_renamed_exports_every_row() {
        let mut base = dump_info(
            "2.20",
            vec![
                entry("Catalog.Товары", "a", V1),
                entry("Configuration.К", "c", V1),
            ],
        );
        base.parts.insert(
            ("a".to_owned(), "p".to_owned()),
            "Catalog.Товары.Attribute.Цена".to_owned(),
        );
        base.parts.insert(
            ("a".to_owned(), "q".to_owned()),
            "Catalog.Товары.Attribute.Удалённый".to_owned(),
        );
        let current = versions(&[("a", V2), ("c", V1)]);
        let mut refs = named(&[("a", "Catalog.Товары"), ("c", "Configuration.К")]);
        // a part removed is no rename
        refs.parts.insert(
            ("a".to_owned(), "p".to_owned()),
            "Catalog.Товары.Attribute.Цена".to_owned(),
        );
        let sync = with_base(base.clone(), true).select(
            &current,
            Some(&refs),
            InfobaseConfigSourceVersion::V2_20,
        );
        // Initial version selection precedes the scan of retained texts.
        assert_eq!(sync.full_reason, None);
        assert_eq!(sync.unchanged, BTreeSet::from(["c".to_owned()]));
        assert!(sync.removed.is_empty());
        let export = with_base(base, false);
        let kept = export.select(&current, Some(&refs), InfobaseConfigSourceVersion::V2_20);
        assert_eq!(kept.full_reason, None);
        assert_eq!(kept.unchanged, BTreeSet::from(["c".to_owned()]));
        refs.parts.insert(
            ("a".to_owned(), "p".to_owned()),
            "Catalog.Товары.Attribute.Стоимость".to_owned(),
        );
        let renamed = export.select(&current, Some(&refs), InfobaseConfigSourceVersion::V2_20);
        assert!(renamed.unchanged.is_empty());
        assert!(
            renamed
                .full_reason
                .unwrap()
                .contains("Catalog.Товары.Attribute.Цена -> Catalog.Товары.Attribute.Стоимость")
        );
    }

    #[test]
    fn another_format_or_no_names_exports_every_row() {
        let base = dump_info("2.20", vec![entry("Catalog.Товары", "a", V1)]);
        let current = versions(&[("a", V1)]);
        let refs = named(&[("a", "Catalog.Товары")]);
        let export = with_base(base.clone(), false);
        let other = export.select(&current, Some(&refs), InfobaseConfigSourceVersion::V2_21);
        assert!(other.unchanged.is_empty());
        assert!(other.full_reason.unwrap().contains("2.21"));
        let unnamed = export.select(&current, None, InfobaseConfigSourceVersion::V2_20);
        assert!(unnamed.unchanged.is_empty() && unnamed.full_reason.is_some());
        let plain = with_base(
            DumpInfo {
                layout: Some("Plain".to_owned()),
                ..base
            },
            false,
        )
        .select(&current, Some(&refs), InfobaseConfigSourceVersion::V2_20);
        assert!(plain.unchanged.is_empty() && plain.full_reason.is_some());
        let sync_only = IncrementalExport {
            base: None,
            sync: true,
            native_versions: false,
        }
        .select(&current, Some(&refs), InfobaseConfigSourceVersion::V2_20);
        assert_eq!(sync_only.changed.len(), 1);
        assert!(sync_only.unchanged.is_empty() && sync_only.full_reason.is_some());
    }

    #[test]
    fn the_files_of_an_entry_follow_its_name() {
        let entries = vec![
            entry("Configuration.Конф", "c", V1),
            entry("Configuration.Конф.ManagedApplicationModule", "c.6", V1),
            entry("Configuration.Конф.ParentConfigurations", "c.4", V1),
            entry("Catalog.Товары", "a", V1),
            entry("Catalog.Товары.ObjectModule", "a.0", V1),
            entry("Catalog.Товары.Help", "a.1", V1),
            entry("Catalog.Товары.Form.Форма", "f", V1),
            entry("Catalog.Товары.Form.Форма.Form", "f.0", V1),
            entry("Catalog.Товары.Command.Печать.CommandModule", "k.2", V1),
            entry("Catalog.Товары.Template.Макет", "t", V1),
            entry("Catalog.Товары.Template.Макет.Template", "t.0", V1),
            entry("CommonForm.Общая", "g", V1),
            entry("CommonForm.Общая.Form", "g.0", V1),
            entry("Subsystem.А", "s", V1),
            entry("Subsystem.А.Subsystem.Б", "s2", V1),
            entry("Subsystem.А.Subsystem.Б.CommandInterface", "s2.1", V1),
            entry("CalculationRegister.Р.Recalculation.П", "r", V1),
            entry("Language.Русский", "l", V1),
            // a kind without a known folder owns nothing
            entry("Unknown.X", "u", V1),
        ];
        let owners = Ownership::new(&entries);
        for (path, id) in [
            ("Configuration.xml", "c"),
            ("Ext/ManagedApplicationModule.bsl", "c.6"),
            ("Ext/ParentConfigurations.bin", "c.4"),
            ("Ext/ParentConfigurations/Поставщик.cf", "c.4"),
            ("Catalogs/Товары.xml", "a"),
            ("Catalogs/Товары/Ext/ObjectModule.bsl", "a.0"),
            ("Catalogs/Товары/Ext/Help.xml", "a.1"),
            ("Catalogs/Товары/Ext/Help/ru.html", "a.1"),
            ("Catalogs/Товары/Forms/Форма.xml", "f"),
            ("Catalogs/Товары/Forms/Форма/Ext/Form.xml", "f.0"),
            ("Catalogs/Товары/Forms/Форма/Ext/Form/Module.bsl", "f.0"),
            (
                "Catalogs/Товары/Commands/Печать/Ext/CommandModule.bsl",
                "k.2",
            ),
            ("Catalogs/Товары/Templates/Макет.xml", "t"),
            ("Catalogs/Товары/Templates/Макет/Ext/Template.xml", "t.0"),
            ("CommonForms/Общая.xml", "g"),
            ("CommonForms/Общая/Ext/Form.xml", "g.0"),
            ("CommonForms/Общая/Ext/Form/Module.bsl", "g.0"),
            ("Subsystems/А.xml", "s"),
            ("Subsystems/А/Subsystems/Б.xml", "s2"),
            ("Subsystems/А/Subsystems/Б/Ext/CommandInterface.xml", "s2.1"),
            ("CalculationRegisters/Р/Recalculations/П.xml", "r"),
            ("Languages/Русский.xml", "l"),
        ] {
            assert_eq!(owners.exact(path), Some(id), "{path}");
        }
        for path in [
            "Catalogs/Товары/Ext/Predefined.xml",
            "Catalogs/Другой.xml",
            "Ext/Splash.xml",
            "Unknowns/X.xml",
        ] {
            assert_eq!(owners.exact(path), None, "{path}");
        }
        // the folders a file lies in, the innermost object first
        assert_eq!(
            owners.folder("Catalogs/Товары/Ext/Predefined.xml"),
            Some("a")
        );
        assert_eq!(
            owners.folder("Catalogs/Товары/Forms/Форма/Ext/Other.xml"),
            Some("f")
        );
        assert_eq!(owners.folder("Ext/Splash.xml"), Some("c"));
        assert_eq!(owners.folder("Catalogs/Другой/Ext/ObjectModule.bsl"), None);
        assert_eq!(owners.folder("Configuration.xml"), None);
    }

    #[test]
    fn sync_keeps_to_the_exports_part_of_the_folder() {
        for path in [
            "Configuration.xml",
            "ConfigDumpInfo.xml",
            "Ext/ManagedApplicationModule.bsl",
            "Catalogs/Товары.xml",
            "Languages/Русский.xml",
            "CommonModules/М/Ext/Module.bsl",
        ] {
            assert!(in_export_territory(path), "{path}");
        }
        for path in [
            "README.md",
            "manifest.json",
            ".git/config",
            "Catalogs/.keep",
            "Catalogs/Товары/.idea/x.xml",
            "Docs/Catalogs/Товары.xml",
            "Config/row.bin",
        ] {
            assert!(!in_export_territory(path), "{path}");
        }
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "ibcmd-rs-incremental-{tag}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn put(&self, relative: &str) -> PathBuf {
            let path = self.0.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, relative).unwrap();
            path
        }

        fn files(&self) -> BTreeSet<String> {
            walkdir::WalkDir::new(&self.0)
                .into_iter()
                .filter_map(Result::ok)
                .filter(|entry| entry.file_type().is_file())
                .map(|entry| relative_string(entry.path().strip_prefix(&self.0).unwrap()))
                .collect()
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn sync_removes_what_a_fresh_export_would_not_hold() {
        let dir = Scratch::new("sync");
        let base = dump_info(
            "2.20",
            vec![
                entry("Configuration.К", "c", V1),
                entry("Catalog.Товары", "a", V1),
                entry("Catalog.Товары.ObjectModule", "a.0", V1),
                entry("Catalog.Товары.Form.Форма", "f", V1),
                entry("Catalog.Товары.Form.Форма.Form", "f.0", V1),
                entry("Catalog.Старый", "o", V1),
                entry("Catalog.Старый.ManagerModule", "o.3", V1),
                entry("Document.Д", "d", V1),
                entry("Document.Д.ObjectModule", "d.0", V1),
            ],
        );
        for path in [
            "ConfigDumpInfo.xml",
            "Configuration.xml",
            "Catalogs/Товары.xml",
            "Catalogs/Товары/Ext/ObjectModule.bsl",
            // a file in an unchanged object's folder no entry names: kept
            "Catalogs/Товары/Ext/Predefined.xml",
            "Catalogs/Товары/Forms/Форма.xml",
            // the changed form body no longer has a module
            "Catalogs/Товары/Forms/Форма/Ext/Form.xml",
            "Catalogs/Товары/Forms/Форма/Ext/Form/Module.bsl",
            // a removed catalog
            "Catalogs/Старый.xml",
            "Catalogs/Старый/Ext/ManagerModule.bsl",
            // the renamed document's files under the old name
            "Documents/Д.xml",
            "Documents/Д/Ext/ObjectModule.bsl",
            // a stray file in a collection folder
            "Catalogs/Лишний.xml",
            // outside the export's part
            "README.md",
            ".git/HEAD",
            "Catalogs/.gitkeep",
        ] {
            dir.put(path);
        }
        let written = [
            "ConfigDumpInfo.xml",
            "Catalogs/Товары/Forms/Форма/Ext/Form.xml",
            "Documents/Новый.xml",
            "Documents/Новый/Ext/ObjectModule.bsl",
        ]
        .map(|path| dir.put(path));
        let unchanged = BTreeSet::from(["c", "a", "a.0", "f"].map(str::to_owned));
        fs::write(
            dir.0.join("Catalogs/Товары/Forms/Форма.xml"),
            "<MetaDataObject><Form><Properties><FormType>Managed</FormType></Properties></Form></MetaDataObject>",
        )
        .unwrap();
        use ibcmd_xml::config_dump_info::{ConfigDumpInfo, Entry, NativeVersion};
        let entries = base
            .entries
            .iter()
            .map(|entry| Entry {
                name: entry.name.clone(),
                id: entry.id.clone(),
                config_version: entry.config_version.clone(),
                children: Vec::new(),
            })
            .collect();
        let inventory = ConfigDumpInfo::native(NativeVersion::V2_20, entries);
        let info = dir.0.join(CONFIG_DUMP_INFO);
        fs::write(&info, inventory.to_native_bytes().unwrap()).unwrap();
        assert_eq!(DumpInfo::read(&info).unwrap(), base);
        let mut publication = SyncPublication::prepare(&dir.0, true, &unchanged).unwrap();
        let removed = publication
            .publish_data(&written, |_| {
                assert!(info.is_file());
                Ok(())
            })
            .unwrap();
        assert!(!info.exists());
        let staged = dir.0.join("staged.xml");
        let empty = ConfigDumpInfo::native(NativeVersion::V2_20, Vec::new());
        fs::write(&staged, empty.to_native_bytes().unwrap()).unwrap();
        publication.replace(&staged, &info).unwrap();
        publication.finish().unwrap();
        assert_eq!(
            removed,
            vec![
                "Catalogs/Старый.xml",
                "Catalogs/Старый/Ext/ManagerModule.bsl",
                "Catalogs/Товары/Forms/Форма/Ext/Form/Module.bsl",
                "Documents/Д.xml",
                "Documents/Д/Ext/ObjectModule.bsl",
            ]
        );
        assert_eq!(
            dir.files(),
            BTreeSet::from(
                [
                    ".git/HEAD",
                    "Catalogs/.gitkeep",
                    "Catalogs/Лишний.xml",
                    "Catalogs/Товары.xml",
                    "Catalogs/Товары/Ext/ObjectModule.bsl",
                    "Catalogs/Товары/Ext/Predefined.xml",
                    "Catalogs/Товары/Forms/Форма.xml",
                    "Catalogs/Товары/Forms/Форма/Ext/Form.xml",
                    "ConfigDumpInfo.xml",
                    "Configuration.xml",
                    "Documents/Новый.xml",
                    "Documents/Новый/Ext/ObjectModule.bsl",
                    "README.md",
                ]
                .map(str::to_owned)
            )
        );
        // the folders the removed files left empty are gone
        assert!(!dir.0.join("Catalogs/Старый").exists());
        assert!(!dir.0.join("Documents/Д").exists());
        assert!(!dir.0.join("Catalogs/Товары/Forms/Форма/Ext/Form").exists());
        assert!(dir.0.join("Catalogs").is_dir());
    }

    #[test]
    fn sync_without_a_previous_inventory_cannot_prove_ownership() {
        let dir = Scratch::new("sync-full");
        for path in [
            "Catalogs/Товары/Ext/Predefined.xml",
            "Catalogs/Лишний.xml",
            "Ext/Splash.xml",
            "README.md",
        ] {
            dir.put(path);
        }
        let written = [
            "ConfigDumpInfo.xml",
            "Configuration.xml",
            "Catalogs/Товары.xml",
        ]
        .map(|path| dir.put(path));
        let before = dir.files();
        let removed =
            obsolete_files(&dir.0, &written, &publication::Candidates::default()).unwrap();
        assert!(removed.is_empty());
        assert_eq!(dir.files(), before);
    }

    #[test]
    fn the_output_directory_may_hold_an_earlier_export() {
        let dir = Scratch::new("prepare");
        dir.put("Catalogs/Товары.xml");
        prepare_output_dir(&dir.0).unwrap();
        assert!(dir.0.join("Catalogs/Товары.xml").exists());
        let missing = dir.0.join("new/out");
        prepare_output_dir(&missing).unwrap();
        assert!(missing.is_dir());
        assert!(prepare_output_dir(&dir.0.join("Catalogs/Товары.xml")).is_err());
    }
}
