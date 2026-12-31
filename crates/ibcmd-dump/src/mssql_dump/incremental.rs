//! `--base` and `--sync` of a configuration export (Untru/ibcmd-rs#362): the
//! options of the platform's `config export` that write only what changed
//! since an earlier export and bring a folder in line with the configuration.
//! The semantics are the issue's; no run of the platform's own export with
//! these options is captured in the repository yet, so nothing here is
//! measured against it.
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
//! - `--sync`: what a fresh full export would not leave in the folder is
//!   removed -- files of objects that are gone, files a changed object no
//!   longer produces, files left under an old name. Without `--base` every
//!   row is converted and every file the export did not write is removed.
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
//! Only a verified export supplies these and generated type ids. A missing
//! manifest or a file changed since publication requires full conversion.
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

pub(super) use checkpoint::Checkpoint;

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
    sync: bool,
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
    pub(crate) fn load(base: Option<&Path>, sync: bool) -> Result<Option<Self>> {
        if base.is_none() && !sync {
            return Ok(None);
        }
        let base = match base {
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

    /// The output paths include identical files kept by native sync.
    /// Only actual writes count towards the report.
    pub(crate) fn finish(
        &self,
        output_dir: &Path,
        written: &[PathBuf],
        written_files: usize,
        selection: &RowSelection,
    ) -> Result<IncrementalExportSummary> {
        let removed_files = if self.sync && (!self.native_versions || written_files != 0) {
            let current = DumpInfo::read(&output_dir.join(CONFIG_DUMP_INFO)).context(
                "the export wrote no readable ConfigDumpInfo.xml, which --sync needs to tell \
                 what belongs to the configuration",
            )?;
            sync_output_dir(
                output_dir,
                written,
                &current,
                self.base(),
                &selection.unchanged,
            )?
        } else {
            Vec::new()
        };
        Ok(IncrementalExportSummary {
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
        })
    }
}

mod checkpoint {
    //! The diagnostic manifest is written only after all writers succeeded.
    //! Bind the inventory and each output to the bytes handed to those writers.
    //! A patch-only export cannot certify a tree, even in an existing directory.

    use super::{CONFIG_DUMP_INFO, DumpInfo, in_export_territory, relative_string, written_key};
    use anyhow::{Context, Result, ensure};
    use rayon::prelude::*;
    use serde::{Deserialize, Serialize};
    use sha2::{Digest, Sha256};
    use std::{collections::BTreeMap, fs, path::Path};

    #[derive(Debug, Default, Serialize, Deserialize)]
    pub(in crate::mssql_dump) struct Checkpoint {
        files: BTreeMap<String, String>,
        pub(in crate::mssql_dump) tail: BTreeMap<String, String>,
        pub(in crate::mssql_dump) vendors: BTreeMap<String, String>,
    }

    impl Checkpoint {
        pub(in crate::mssql_dump) fn record(&mut self, relative: &Path, digest: String) {
            let name = relative_string(relative);
            if in_export_territory(&name) {
                self.files.insert(written_key(&name), digest);
            }
        }

        pub(in crate::mssql_dump) fn forget(&mut self, removed: &[String]) {
            for name in removed {
                self.files.remove(&written_key(name));
            }
        }

        pub(in crate::mssql_dump) fn contains(&self, relative: &Path) -> bool {
            self.files
                .contains_key(&written_key(&relative_string(relative)))
        }

        pub(in crate::mssql_dump) fn complete(&self) -> bool {
            self.contains(Path::new(CONFIG_DUMP_INFO))
        }

        pub(super) fn verify(root: &Path, base: &DumpInfo) -> Result<Self> {
            #[derive(Deserialize)]
            struct Manifest {
                sync_checkpoint: Checkpoint,
            }
            let manifest = fs::File::open(root.join("manifest.json"))
                .context("no previous export manifest")?;
            let Manifest { sync_checkpoint } =
                serde_json::from_reader(std::io::BufReader::new(manifest))
                    .context("missing or invalid export fingerprints")?;
            let bytes = sync_checkpoint.read(root, &root.join(CONFIG_DUMP_INFO))?;
            ensure!(
                DumpInfo::parse(&bytes)? == *base,
                "the export does not match --base"
            );

            // Walk the output directory, never paths supplied by the manifest.
            // A failed run may have published a dependent before its descriptor.
            let mut paths = BTreeMap::new();
            for entry in walkdir::WalkDir::new(root)
                .min_depth(1)
                .into_iter()
                .filter_entry(|e| !e.file_name().to_string_lossy().starts_with('.'))
            {
                let entry = entry?;
                if entry.file_type().is_file() {
                    let name = relative_string(entry.path().strip_prefix(root)?);
                    if in_export_territory(&name) {
                        let key = written_key(&name);
                        ensure!(
                            sync_checkpoint.files.contains_key(&key),
                            "no export fingerprint for {name}"
                        );
                        paths.insert(key, entry.into_path());
                    }
                }
            }
            ibcmd_parallel::install_io_bound(|| {
                sync_checkpoint
                    .files
                    .par_iter()
                    .try_for_each(|(name, expected)| {
                        let path = paths
                            .get(name)
                            .with_context(|| format!("missing export file {name}"))?;
                        let mut file = fs::File::open(path)?;
                        let mut hash = Sha256::new();
                        std::io::copy(&mut file, &mut hash)?;
                        ensure!(
                            format!("{:x}", hash.finalize()) == *expected,
                            "export file changed: {}",
                            relative_string(path.strip_prefix(root)?)
                        );
                        Ok::<_, anyhow::Error>(())
                    })
            })??;
            Ok(sync_checkpoint)
        }

        // Check the bytes actually parsed, even if the file changed after the walk.
        pub(super) fn read(&self, root: &Path, path: &Path) -> Result<Vec<u8>> {
            let name = relative_string(path.strip_prefix(root)?);
            let expected = self
                .files
                .get(&written_key(&name))
                .with_context(|| format!("no export fingerprint for {name}"))?;
            let bytes = fs::read(path)?;
            ensure!(
                format!("{:x}", Sha256::digest(&bytes)) == *expected,
                "export file changed: {name}"
            );
            Ok(bytes)
        }
    }
}

// Referrers whose row versions did not move. Compare targets per owner:
// two owners can share a child id, and only one can lose it. Only after
// comparison do we need a single set of UUIDs for the text scan.

pub(super) struct ReferenceInputs<'a> {
    pub(super) render: &'a dyn Fn(&MetadataTextRow) -> Result<Vec<u8>>,
    pub(super) output_dir: &'a Path,
    pub(super) checkpoint: &'a Checkpoint,
    pub(super) names: &'a ConfigurationNames,
    pub(super) descriptors: &'a BTreeMap<&'a str, &'a MetadataTextRow>,
    pub(super) predefined: &'a [ConfigRow],
    pub(super) assets: &'a BTreeMap<String, SourceAsset>,
    pub(super) headers: &'a [ConfigRowHeader],
}

impl IncrementalExport {
    pub(super) fn previous_export(
        &self,
        selection: &mut RowSelection,
        output_dir: &Path,
        current: &super::config_dump_info::CurrentVersions,
    ) -> Checkpoint {
        let Some(base) = self
            .base()
            .filter(|_| self.sync && selection.full_reason.is_none())
        else {
            return Checkpoint::default();
        };
        match Checkpoint::verify(output_dir, base) {
            Ok(previous) => {
                // A whole object may be outside the counted prefix. The
                // platform gives us no previous name or child inventory for it.
                if previous.tail != current.tail {
                    selection.require_full("uncounted inventory changed".to_owned());
                } else if !previous.vendors.keys().eq(current.vendors.keys()) {
                    selection.require_full("parent configuration inventory changed".to_owned());
                } else {
                    return previous;
                }
            }
            Err(error) => {
                selection.require_full(format!("cannot verify previous export: {error:#}"))
            }
        }
        Checkpoint::default()
    }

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
    fn require_full(&mut self, reason: String) {
        self.full_reason = Some(reason);
        self.changed.append(&mut self.unchanged);
        self.role_hints.clear();
    }

    fn include(&mut self, id: &str) {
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
            let previous = old
                .map(|_| self.previous_descriptor(name))
                .transpose()
                .with_context(|| format!("previous {kind} descriptor {id} unavailable"))?;
            let object = previous.as_ref().map(MetadataXml::object).transpose()?;
            shared.descriptor(self, base, selection, id, kind, object)?;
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

    fn previous_descriptor(&self, name: &str) -> Result<MetadataXml> {
        let path = self.descriptor_path(name)?;
        MetadataXml::parse(&self.checkpoint.read(self.output_dir, &path)?)
    }

    fn previous_items(&self, name: &str) -> Result<TargetNames> {
        let path = predefined_path(&self.descriptor_path(name)?);
        let root = parse_element_tree(&self.checkpoint.read(self.output_dir, &path)?)?;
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
    //! the facts needed for that comparison. No sidecar or native XML changes.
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
            previous: Option<&Element>,
        ) -> Result<()> {
            let Some(previous) = previous.filter(|_| !selection.removed.contains(id)) else {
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
            let mut before = previous.clone();
            let mut after = MetadataXml::parse(&(inputs.render)(row)?)?
                .object()?
                .clone();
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

/// Whether `--sync` removes the file `relative` that the export did not
/// write. `unchanged` are the rows the export did not convert.
fn stale(
    relative: &str,
    current: &Ownership<'_>,
    base: Option<&Ownership<'_>>,
    unchanged: &BTreeSet<String>,
) -> bool {
    // Every row was converted: what the export did not write, a fresh export
    // does not hold.
    if unchanged.is_empty() {
        return true;
    }
    // A file of an entry of the configuration: kept when the entry was left
    // as it is, stale when the entry was exported again and did not write it.
    if let Some(id) = current.exact(relative) {
        return !unchanged.contains(id);
    }
    // A file the base gives an entry at a path the configuration gives no
    // entry: the entry is gone or named otherwise now.
    if base.is_some_and(|base| base.exact(relative).is_some()) {
        return true;
    }
    // Anything else in an existing object's folder is kept (it cannot be
    // told from the versions); outside every object's folder it is stale.
    current.folder(relative).is_none()
}

/// `--sync`: removes the files of the export's part of `output_dir` that a
/// fresh export would not hold, and the folders that leaves empty. Returns
/// the files removed, `/`-separated and relative to `output_dir`.
pub(crate) fn sync_output_dir(
    output_dir: &Path,
    written: &[PathBuf],
    current: &DumpInfo,
    base: Option<&DumpInfo>,
    unchanged: &BTreeSet<String>,
) -> Result<Vec<String>> {
    let written = written
        .iter()
        .filter_map(|path| path.strip_prefix(output_dir).ok())
        .map(|path| written_key(&relative_string(path)))
        .collect::<HashSet<_>>();
    let current_owners = Ownership::new(&current.entries);
    let base_owners = base.map(|base| Ownership::new(&base.entries));
    let mut removed = Vec::new();
    let walk = walkdir::WalkDir::new(output_dir)
        .min_depth(1)
        .into_iter()
        .filter_entry(|entry| !entry.file_name().to_string_lossy().starts_with('.'));
    for entry in walk {
        let entry = entry.with_context(|| format!("failed to walk {}", output_dir.display()))?;
        if !entry.file_type().is_file() {
            continue;
        }
        let relative = relative_string(
            entry
                .path()
                .strip_prefix(output_dir)
                .context("a walked path left the output directory")?,
        );
        if relative == CONFIG_DUMP_INFO
            || !in_export_territory(&relative)
            || written.contains(&written_key(&relative))
            || !stale(&relative, &current_owners, base_owners.as_ref(), unchanged)
        {
            continue;
        }
        fs::remove_file(entry.path())
            .with_context(|| format!("failed to remove {}", entry.path().display()))?;
        removed.push(relative);
    }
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
    removed.sort();
    Ok(removed)
}

fn relative_string(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// How a written file is told from the folder's: on Windows a file written
/// over an existing one keeps the existing name's case (NTFS does not rename
/// it), so after an object renamed in case only the folder lists the old
/// spelling of the file just written.
fn written_key(relative: &str) -> String {
    if cfg!(windows) {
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
                checkpoint: &Checkpoint::default(),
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
        let current = dump_info(
            "2.20",
            vec![
                entry("Configuration.К", "c", V1),
                entry("Catalog.Товары", "a", V1),
                entry("Catalog.Товары.ObjectModule", "a.0", V1),
                entry("Catalog.Товары.Form.Форма", "f", V1),
                entry("Catalog.Товары.Form.Форма.Form", "f.0", V2),
                // the document is renamed
                entry("Document.Новый", "d", V2),
                entry("Document.Новый.ObjectModule", "d.0", V1),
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
        let removed = sync_output_dir(&dir.0, &written, &current, Some(&base), &unchanged).unwrap();
        assert_eq!(
            removed,
            vec![
                "Catalogs/Лишний.xml",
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
    fn sync_without_a_base_keeps_only_what_the_export_wrote() {
        let dir = Scratch::new("sync-full");
        let current = dump_info(
            "2.20",
            vec![
                entry("Configuration.К", "c", V1),
                entry("Catalog.Товары", "a", V1),
            ],
        );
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
        let removed = sync_output_dir(&dir.0, &written, &current, None, &BTreeSet::new()).unwrap();
        assert_eq!(
            removed,
            vec![
                "Catalogs/Лишний.xml",
                "Catalogs/Товары/Ext/Predefined.xml",
                "Ext/Splash.xml",
            ]
        );
        assert!(dir.0.join("README.md").exists());
        assert!(!dir.0.join("Ext").exists());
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
