//! The guard of `infobase config import`.
//!
//! A stage builds the rows it would write into ConfigSave from the tree. In
//! patch mode most of them are the database's own rows with the tree's name,
//! synonym and comment patched in, so a change the patch does not carry (an
//! added attribute, a tabular section, a subsystem's content, a property) used
//! to end in a successful import that had dropped it. The guard closes that
//! hole with the one check that does not depend on what the stage knows:
//! before anything is written, the configuration the stage would leave -- the
//! stored rows with the staged ones in place of theirs -- is exported with the
//! model, in memory, and every file of the export is compared with the tree.
//! A file that differs is a change the stage does not carry; a file the tree
//! lacks is something the tree removed that the stage leaves in. Any
//! difference refuses the import ([`StageRefused`], exit -1) with the files
//! listed, and ConfigSave is exactly what it was.
//!
//! The comparison is by content, not by formatting: identical bytes pass at
//! once; an XML file that differs is compared leaf by leaf (element path,
//! attributes and trimmed text, as `source-diff-explain` does), and a module
//! or another text file after its line ends and byte order mark are
//! normalized. `ConfigDumpInfo.xml` is not compared: it holds generation ids
//! no stage keeps.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::Instant;

use anyhow::{Context, Result, anyhow};
use rayon::prelude::*;
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::retained_form_omission::DescriptorIdentity;
use crate::cli::{InfobaseConfigSourceVersion, MssqlStageSourceObjectsArgs};
use crate::mssql_dump::{FileSink, StagedRow, StateBase, export_staged_state};
use crate::plan::{
    SourceDiffLeafDifference, SourceDiffLeafDifferenceKind, diff_indexed_xml_values,
    parse_indexed_xml_values,
};
use crate::source::{SourceManifest, is_metadata_collection};
use crate::source_listing;
use crate::sql::SqlExec;

mod role_rights;

/// Environment switch for scripts: `0`/`off` skips the guard, `1`/`on` runs
/// it whatever the command line and the stage mode say.
pub(super) const VERIFY_ENV: &str = "IBCMD_RS_STAGE_VERIFY";

/// Files listed in a refusal, at most; the rest are counted.
const LISTED_FILES: usize = 25;
/// Leaves listed for one XML file, at most.
const LISTED_LEAVES: usize = 3;
/// Characters of a value shown in a message.
const SHOWN_VALUE_CHARS: usize = 70;

/// Which stage a guard checks, for the wording of its refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StageKind {
    /// The target holds the configuration: its rows patched from the tree.
    Patch,
    /// A sparse descriptor must round-trip before the patch can replace compilation.
    SparsePatch,
    /// Every row compiled from the tree.
    BaseFree,
}

/// How a file of the staged state differs from the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Difference {
    /// Both have the file; `leaves` say where the content differs.
    Changed { leaves: Vec<String> },
    /// Only the staged state has the file: something the tree lacks would
    /// stay in the configuration.
    OnlyInState,
    /// Only the tree has the file: something the stage does not carry.
    OnlyInTree,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileDifference {
    pub path: String,
    pub difference: Difference,
}

/// What the guard did, for the import's report.
#[derive(Debug, Clone, Default, Serialize)]
pub struct StageVerification {
    /// Files of the staged state compared with the tree.
    pub checked_files: usize,
    /// Of them, identical to the byte.
    pub identical_files: usize,
    /// Rows of the staged state (stored and staged).
    pub state_rows: usize,
    pub read_seconds: f64,
    pub export_seconds: f64,
    pub total_seconds: f64,
}

/// The import was refused because the staged state differs from the tree.
/// The text is the message, in Russian, one line per `[ERROR]`.
#[derive(Debug)]
pub struct StageRefused {
    message: String,
    /// The files of the staged state that differ from the tree, when the guard found them.
    differences: Vec<FileDifference>,
}

impl StageRefused {
    /// A refusal with this message: one `[ERROR]` line per line of it.
    pub(super) fn new(message: String) -> Self {
        Self {
            message,
            differences: Vec::new(),
        }
    }

    fn with_differences(mut self, differences: Vec<FileDifference>) -> Self {
        self.differences = differences;
        self
    }

    /// The files that differ (empty for a refusal that is not the guard's comparison).
    pub(super) fn differences(&self) -> &[FileDifference] {
        &self.differences
    }
}

impl fmt::Display for StageRefused {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for StageRefused {}

/// What the stage already knows of the tree's files.
pub(crate) enum TreeFiles<'a> {
    /// The stage scanned the tree: every file with its sha256, so a file the
    /// export reproduces to the byte is not read again.
    Scanned(&'a SourceManifest),
    /// The stage only listed the tree (a base-free stage reads what its rows
    /// need): the files are hashed beside the export, which needs the model
    /// and not the disk for most of its time.
    Listed(&'a [PathBuf]),
    /// The stage knows nothing: the guard lists the tree itself.
    Unlisted,
}

/// The guard's input beyond the rows.
pub(crate) struct GuardRequest<'a> {
    pub kind: StageKind,
    pub source_root: &'a Path,
    pub tree: TreeFiles<'a>,
    /// The rows of the target the stage deletes (its `deleted` row): not in
    /// the state the apply leaves.
    pub removed: &'a [String],
    /// The path prefixes the stage was asked to import (empty: all).
    pub path_prefix: &'a [String],
    /// The XML version asked for; the tree's own when absent.
    pub source_version: Option<InfobaseConfigSourceVersion>,
}

/// Whether the guard runs: as `verify` says, unless `IBCMD_RS_STAGE_VERIFY`
/// forces it off (`0`, `off`, `no`) or on (`1`, `on`, `yes`) for a script.
pub(crate) fn wanted(verify: bool) -> bool {
    wanted_with(std::env::var(VERIFY_ENV).ok().as_deref(), verify)
}

fn wanted_with(environment: Option<&str>, verify: bool) -> bool {
    match environment.map(str::trim) {
        Some("0" | "off" | "no") => false,
        Some("1" | "on" | "yes") => true,
        _ => verify,
    }
}

/// The rows a stage would leave over: the lab's row folder when the stage
/// reads its base rows from one (`IBCMD_RS_BASE_ROWS_DIR`), else the
/// database's Config table when there is one to read -- from the rows the
/// stage has already read, when it has -- else nothing.
fn state_base<'a>(
    base_dir: Option<&'a Path>,
    sql: Option<&'a SqlExec>,
    database: &'a str,
    prefetched: Option<&'a HashMap<String, Arc<Vec<u8>>>>,
) -> StateBase<'a> {
    match (base_dir, sql, prefetched) {
        (Some(dir), _, _) => StateBase::Folder(dir),
        (None, Some(sql), Some(part0)) => StateBase::Prefetched {
            part0,
            sql,
            database,
        },
        (None, Some(sql), None) => StateBase::Database { sql, database },
        (None, None, _) => StateBase::Nothing,
    }
}

/// The guard for a patch stage: its rows over the target's Config.
pub(super) fn verify_patch_stage(
    kind: StageKind,
    args: &MssqlStageSourceObjectsArgs,
    sql: &SqlExec,
    manifest: &SourceManifest,
    rows: &[super::BulkStageRow<'_>],
    removed: &[String],
) -> Result<StageVerification> {
    let base_dir = std::env::var_os("IBCMD_RS_BASE_ROWS_DIR").map(PathBuf::from);
    verify_staged_state(
        &GuardRequest {
            kind,
            source_root: &args.source_root,
            tree: TreeFiles::Scanned(manifest),
            removed,
            // A partial import of files (#363) is checked on those files:
            // the directory need not hold the rest of the objects' files.
            path_prefix: if args.files.is_empty() {
                &args.path_prefix
            } else {
                &args.files
            },
            source_version: args.source_version,
        },
        state_base(
            base_dir.as_deref(),
            Some(sql),
            &args.database,
            super::prefetched_base_rows(&args.database),
        ),
        &staged_rows(rows),
    )
}

/// The guard for a base-free stage: its rows over what the target holds (an
/// empty infobase's few rows), or over nothing when the stage reaches no
/// database. `tree_files` is the list of files the stage walked.
pub(super) fn verify_base_free_stage(
    args: &MssqlStageSourceObjectsArgs,
    sql: Option<&SqlExec>,
    rows: &[super::BulkStageRow<'_>],
    tree_files: &[PathBuf],
) -> Result<StageVerification> {
    let base_dir = std::env::var_os("IBCMD_RS_BASE_ROWS_DIR").map(PathBuf::from);
    verify_staged_state(
        &GuardRequest {
            kind: StageKind::BaseFree,
            source_root: &args.source_root,
            tree: TreeFiles::Listed(tree_files),
            removed: &[],
            path_prefix: &args.path_prefix,
            source_version: args.source_version,
        },
        state_base(base_dir.as_deref(), sql, &args.database, None),
        &staged_rows(rows),
    )
}

fn staged_rows<'a>(rows: &'a [super::BulkStageRow<'a>]) -> Vec<StagedRow<'a>> {
    rows.iter()
        .map(|row| StagedRow {
            file_name: row.file_name,
            bytes: row.blob,
        })
        .collect()
}

/// Checks the state `staged` would leave over `base` against the tree.
///
/// `Ok` carries what was checked; a state that differs from the tree is
/// `Err(`[`StageRefused`]`)`; any other error is a check that could not run
/// (the refusal says so and how to skip it).
pub(crate) fn verify_staged_state(
    request: &GuardRequest<'_>,
    base: StateBase<'_>,
    staged: &[StagedRow<'_>],
) -> Result<StageVerification> {
    let started = Instant::now();
    let (outcome, export) = compare_state(request, base, staged, &HashSet::new()).map_err(|error| {
        let advice = if request.kind == StageKind::SparsePatch {
            SPARSE_PATCH_ADVICE
        } else {
            "Проверку можно отключить ключом --no-verify (тогда расхождения с деревом не обнаруживаются)."
        };
        anyhow!(
            "Не удалось проверить результат загрузки: {error:#}\nЗагрузка не выполнена, в ConfigSave ничего не записано. {advice}"
        )
    })?;
    let total_seconds = started.elapsed().as_secs_f64();
    if !outcome.differences.is_empty() {
        let message = refusal_text(
            request.kind,
            request.source_root,
            &outcome.differences,
            outcome.compared,
        );
        return Err(anyhow::Error::new(
            StageRefused::new(message).with_differences(outcome.differences),
        ));
    }
    Ok(StageVerification {
        checked_files: outcome.compared,
        identical_files: outcome.identical,
        state_rows: export.state_rows,
        read_seconds: export.read_ms as f64 / 1000.0,
        export_seconds: export.export_ms as f64 / 1000.0,
        total_seconds,
    })
}

/// How the tree stands against the target's own state: the stored rows as the
/// storage publishes them, nothing staged, exported with the model.
pub(super) struct TargetComparison {
    /// Files of the tree the target's export does not reproduce (by content),
    /// files the export has and the tree lacks, and files the tree has and the
    /// export lacks.
    pub differences: Vec<FileDifference>,
    /// Actual target descriptor identities requested by a retained body
    /// omission census; the same export and state as the differences.
    pub target_descriptors: BTreeMap<String, DescriptorIdentity>,
    pub compared: usize,
    pub identical: usize,
    pub seconds: f64,
}

/// Compares the tree with the export of the target's own state (#395): what
/// the target already holds as the tree has it needs no row in a stage.
pub(super) fn compare_tree_with_target(
    args: &MssqlStageSourceObjectsArgs,
    sql: &SqlExec,
    manifest: &SourceManifest,
    capture_descriptors: &HashSet<String>,
) -> Result<TargetComparison> {
    let started = Instant::now();
    let base_dir = std::env::var_os("IBCMD_RS_BASE_ROWS_DIR").map(PathBuf::from);
    let request = GuardRequest {
        kind: StageKind::Patch,
        source_root: &args.source_root,
        tree: TreeFiles::Scanned(manifest),
        removed: &[],
        path_prefix: &args.path_prefix,
        source_version: args.source_version,
    };
    let (outcome, _) = compare_state(
        &request,
        state_base(
            base_dir.as_deref(),
            Some(sql),
            &args.database,
            super::prefetched_base_rows(&args.database),
        ),
        &[],
        capture_descriptors,
    )?;
    Ok(TargetComparison {
        differences: outcome.differences,
        target_descriptors: outcome.target_descriptors,
        compared: outcome.compared,
        identical: outcome.identical,
        seconds: started.elapsed().as_secs_f64(),
    })
}

/// Exports the state `staged` would leave over `base` and compares each file
/// with the tree.
fn compare_state(
    request: &GuardRequest<'_>,
    base: StateBase<'_>,
    staged: &[StagedRow<'_>],
    capture_descriptors: &HashSet<String>,
) -> Result<(Compared, crate::mssql_dump::StateExportReport)> {
    let output_root = std::env::temp_dir().join("ibcmd-rs-verified-state");
    let mut comparer = match &request.tree {
        TreeFiles::Scanned(manifest) => TreeComparer::new(
            &output_root,
            request.source_root,
            manifest
                .files
                .iter()
                .map(|file| (file.path.clone(), Some(file.sha256.clone())))
                .collect(),
            request.path_prefix,
        ),
        TreeFiles::Listed(paths) => TreeComparer::hashing(
            &output_root,
            request.source_root,
            paths.to_vec(),
            request.path_prefix,
        ),
        TreeFiles::Unlisted => TreeComparer::hashing(
            &output_root,
            request.source_root,
            source_listing::walk(request.source_root).files,
            request.path_prefix,
        ),
    };
    comparer.capture_descriptors = capture_descriptors.clone();
    let comparer = Arc::new(comparer);
    let version = request.source_version.unwrap_or_else(|| {
        crate::metadata_model::export::tree_version(request.source_root)
            .and_then(|text| {
                <InfobaseConfigSourceVersion as clap::ValueEnum>::from_str(text.trim(), true).ok()
            })
            .unwrap_or(InfobaseConfigSourceVersion::V2_20)
    });
    let export = export_staged_state(
        base,
        staged,
        request.removed,
        version,
        &output_root,
        comparer.clone(),
    )?;
    let outcome = comparer.finish()?;
    Ok((outcome, export))
}

// ---------------------------------------------------------------------------
// The comparison.

/// What the tree holds of one file.
struct TreeFile {
    /// Its sha256, when the stage scanned it; else the comparer reads the file.
    sha256: Option<String>,
}

/// The configuration files of a walk, in scope, keyed as the comparer keys
/// them (relative to the root, `/`-separated), each with its sha256 -- read on
/// the file-bound pool, which is where a tree of 140 thousand files spends
/// its time. A file that cannot be read has no hash, and is read again (with
/// the error) when the export produces it.
fn hash_tree(
    root: &Path,
    paths: Vec<PathBuf>,
    scope: &[String],
) -> std::result::Result<HashMap<String, TreeFile>, String> {
    let entries = paths
        .into_iter()
        .filter_map(|path| {
            let relative = path
                .strip_prefix(root)
                .ok()?
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            (is_configuration_file(&relative) && in_scope(scope, &relative))
                .then_some((relative, path))
        })
        .collect::<Vec<_>>();
    let hashed = crate::parallel::install_io_bound(|| {
        entries
            .par_iter()
            .map(|(relative, path)| {
                (
                    relative.clone(),
                    fs::read(path).ok().map(|bytes| sha256_hex(&bytes)),
                )
            })
            .collect::<Vec<_>>()
    })
    .map_err(|error| format!("{error:#}"))?;
    Ok(hashed
        .into_iter()
        .map(|(relative, sha256)| (relative, TreeFile { sha256 }))
        .collect())
}

#[derive(Default)]
struct Outcome {
    /// Relative paths the export produced.
    seen: HashSet<String>,
    compared: usize,
    identical: usize,
    differences: Vec<FileDifference>,
    target_descriptors: BTreeMap<String, DescriptorIdentity>,
}

/// The sink of the verification export: each file the export would write is
/// compared with the tree's file of the same relative path.
struct TreeComparer {
    output_root: PathBuf,
    tree_root: PathBuf,
    scope: Vec<String>,
    capture_descriptors: HashSet<String>,
    /// The tree's files: known at once, or read by a thread that was started
    /// with the export (`pending`) and is waited for by the first file that
    /// needs it.
    tree: OnceLock<std::result::Result<HashMap<String, TreeFile>, String>>,
    pending: Mutex<Option<JoinHandle<std::result::Result<HashMap<String, TreeFile>, String>>>>,
    dcs_import_context: OnceLock<Option<ibcmd_xml::dcs_parameters::ImportSourceContext>>,
    configuration_reference_context:
        OnceLock<Option<ibcmd_xml::metadata::ConfigurationReferenceContext>>,
    outcome: Mutex<Outcome>,
}

/// The result of a finished comparison.
struct Compared {
    compared: usize,
    identical: usize,
    differences: Vec<FileDifference>,
    target_descriptors: BTreeMap<String, DescriptorIdentity>,
}

impl TreeComparer {
    fn new(
        output_root: &Path,
        tree_root: &Path,
        files: Vec<(String, Option<String>)>,
        path_prefix: &[String],
    ) -> Self {
        let scope = path_prefix
            .iter()
            .map(|prefix| normalize_prefix(prefix))
            .filter(|prefix| !prefix.is_empty())
            .collect::<Vec<_>>();
        let tree = files
            .into_iter()
            .filter(|(path, _)| in_scope(&scope, path))
            .map(|(path, sha256)| (path, TreeFile { sha256 }))
            .collect();
        Self {
            output_root: output_root.to_path_buf(),
            tree_root: tree_root.to_path_buf(),
            scope,
            capture_descriptors: HashSet::new(),
            tree: OnceLock::from(Ok(tree)),
            pending: Mutex::new(None),
            dcs_import_context: OnceLock::new(),
            configuration_reference_context: OnceLock::new(),
            outcome: Mutex::new(Outcome::default()),
        }
    }

    /// As [`TreeComparer::new`], for the files of a walk: their hashes are
    /// read on a thread of their own, beside whatever the caller does next.
    fn hashing(
        output_root: &Path,
        tree_root: &Path,
        paths: Vec<PathBuf>,
        path_prefix: &[String],
    ) -> Self {
        let scope = path_prefix
            .iter()
            .map(|prefix| normalize_prefix(prefix))
            .filter(|prefix| !prefix.is_empty())
            .collect::<Vec<_>>();
        let handle = {
            let root = tree_root.to_path_buf();
            let scope = scope.clone();
            std::thread::spawn(move || hash_tree(&root, paths, &scope))
        };
        Self {
            output_root: output_root.to_path_buf(),
            tree_root: tree_root.to_path_buf(),
            scope,
            capture_descriptors: HashSet::new(),
            tree: OnceLock::new(),
            pending: Mutex::new(Some(handle)),
            dcs_import_context: OnceLock::new(),
            configuration_reference_context: OnceLock::new(),
            outcome: Mutex::new(Outcome::default()),
        }
    }

    /// The tree's files, once they are known.
    fn tree(&self) -> Result<&HashMap<String, TreeFile>> {
        self.tree
            .get_or_init(|| {
                let handle = self
                    .pending
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .take();
                match handle {
                    Some(handle) => handle.join().unwrap_or_else(|_| {
                        Err("the thread that reads the tree panicked".to_string())
                    }),
                    None => Err("the tree's files were not read".to_string()),
                }
            })
            .as_ref()
            .map_err(|error| anyhow!("не удалось прочитать дерево файлов для проверки: {error}"))
    }

    /// The configuration ScriptVariant must come from the same hashed source
    /// census that the guard compares. A partial tree without Configuration.xml
    /// or a changed root cannot authorize a localized-key equivalence.
    fn dcs_import_context(&self) -> Option<ibcmd_xml::dcs_parameters::ImportSourceContext> {
        *self.dcs_import_context.get_or_init(|| {
            let hash = self
                .tree()
                .ok()?
                .get("Configuration.xml")?
                .sha256
                .as_ref()?;
            let bytes = fs::read(self.tree_root.join("Configuration.xml")).ok()?;
            if sha256_hex(&bytes) != *hash {
                return None;
            }
            ibcmd_xml::dcs_parameters::configuration_import_context(&bytes)
        })
    }

    fn native_dcs_expected(&self, relative: &str, source: &[u8]) -> Option<Vec<u8>> {
        if !relative.to_ascii_lowercase().ends_with("/ext/template.xml") {
            return None;
        }
        let context = self.dcs_import_context()?;
        ibcmd_xml::dcs_parameters::normalize_native_schema_import(
            source,
            context,
            ibcmd_platform_spec::platform::export_writes_readable_empty_dcs_picture(),
        )
        .ok()
    }

    fn native_expected(&self, relative: &str, source: &[u8]) -> Option<Vec<u8>> {
        self.native_dcs_expected(relative, source)
            .or_else(|| {
                ibcmd_xml::external_data_source_import::normalize_eds_child_import(relative, source)
            })
            .or_else(|| self.native_functional_option_expected(relative, source))
    }

    fn native_functional_option_expected(&self, relative: &str, source: &[u8]) -> Option<Vec<u8>> {
        if !relative
            .split('/')
            .next()?
            .eq_ignore_ascii_case("FunctionalOptions")
        {
            return None;
        }
        let context = self
            .configuration_reference_context
            .get_or_init(|| {
                let hash = self
                    .tree()
                    .ok()?
                    .get("Configuration.xml")?
                    .sha256
                    .as_ref()?;
                let bytes = fs::read(self.tree_root.join("Configuration.xml")).ok()?;
                if sha256_hex(&bytes) != *hash {
                    return None;
                }
                ibcmd_xml::metadata::configuration_reference_context(&bytes)
            })
            .as_ref()?;
        ibcmd_xml::metadata::normalize_functional_option_root_reference(relative, source, context)
    }

    /// The path of a produced file relative to the output root, `/`-separated.
    fn relative(&self, path: &Path) -> Option<String> {
        let relative = path.strip_prefix(&self.output_root).ok()?;
        Some(
            relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/"),
        )
    }

    /// The differences, sorted by path, once the export is over: what the
    /// export produced and compared, and what the tree holds that it did not
    /// produce.
    fn finish(&self) -> Result<Compared> {
        let tree = self.tree()?;
        let mut outcome = self
            .outcome
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut only_in_tree = tree
            .keys()
            .filter(|path| !outcome.seen.contains(*path) && is_configuration_file(path))
            .cloned()
            .collect::<Vec<_>>();
        only_in_tree.sort();
        for path in only_in_tree {
            outcome.differences.push(FileDifference {
                path,
                difference: Difference::OnlyInTree,
            });
        }
        let mut differences = std::mem::take(&mut outcome.differences);
        differences.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(Compared {
            compared: outcome.compared,
            identical: outcome.identical,
            differences,
            target_descriptors: std::mem::take(&mut outcome.target_descriptors),
        })
    }
}

impl FileSink for TreeComparer {
    fn accept(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        let Some(relative) = self.relative(path) else {
            return Ok(());
        };
        if is_generation_file(&relative) || !in_scope(&self.scope, &relative) {
            return Ok(());
        }
        let difference = match self.tree()?.get(&relative) {
            None => Some(Difference::OnlyInState),
            Some(TreeFile {
                sha256: Some(known),
            }) if *known == sha256_hex(bytes) => {
                // Even byte-identical results must not carry a known
                // noncanonical native spelling into the staged export. The
                // digest already binds `bytes` to the source, so no reopen.
                if let Some(result) = role_rights::compare(self, &relative, bytes, bytes, true) {
                    result.err().map(role_rights_difference)
                } else {
                    self.native_expected(&relative, bytes)
                        .and_then(|expected| compare_content(&relative, bytes, &expected))
                        .map(|leaves| Difference::Changed { leaves })
                }
            }
            Some(file) => {
                let tree_path = relative
                    .split('/')
                    .fold(self.tree_root.clone(), |path, part| path.join(part));
                let tree_bytes = fs::read(&tree_path)
                    .with_context(|| format!("failed to read {}", tree_path.display()))?;
                if let Some(known) = &file.sha256 {
                    anyhow::ensure!(
                        *known == sha256_hex(&tree_bytes),
                        "source changed during staged verification: {relative}"
                    );
                }
                // Only inputs bound to the source census may be rewritten by
                // a measured native rule. Never rewrite the actual export.
                if let Some(result) =
                    role_rights::compare(self, &relative, bytes, &tree_bytes, file.sha256.is_some())
                {
                    result.err().map(role_rights_difference)
                } else {
                    let canonical = file
                        .sha256
                        .as_ref()
                        .and_then(|_| self.native_expected(&relative, &tree_bytes));
                    compare_content(
                        &relative,
                        bytes,
                        canonical.as_deref().unwrap_or(&tree_bytes),
                    )
                    .map(|leaves| Difference::Changed { leaves })
                }
            }
        };
        let descriptor = if self.capture_descriptors.is_empty() {
            None
        } else {
            let spelling = relative.to_lowercase();
            if self.capture_descriptors.contains(&spelling) {
                DescriptorIdentity::read(bytes)
                    .ok()
                    .map(|identity| (spelling, identity))
            } else {
                None
            }
        };
        let mut outcome = self
            .outcome
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((spelling, identity)) = descriptor {
            anyhow::ensure!(
                outcome
                    .target_descriptors
                    .insert(spelling, identity)
                    .is_none(),
                "duplicate target descriptor in retained Form omission proof"
            );
        }
        outcome.seen.insert(relative.clone());
        outcome.compared += 1;
        match difference {
            Some(difference) => outcome.differences.push(FileDifference {
                path: relative,
                difference,
            }),
            None => outcome.identical += 1,
        }
        Ok(())
    }
}

fn role_rights_difference(error: anyhow::Error) -> Difference {
    Difference::Changed {
        leaves: vec![format!(
            "права роли отличаются от подтверждённой штатной проекции исходника: {error:#}"
        )],
    }
}

/// A path as a person writes it: without the `\\?\` of a canonical Windows path.
pub(super) fn display_path(path: &Path) -> String {
    let text = path.display().to_string();
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_string()
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// `ConfigDumpInfo.xml` holds the generation ids of a configuration: no stage
/// keeps them, so it is never compared.
fn is_generation_file(relative: &str) -> bool {
    relative.eq_ignore_ascii_case("ConfigDumpInfo.xml")
}

/// Whether a file of the tree is part of the configuration -- the export
/// would write it -- rather than something else that lives beside it (a
/// readme, a version control folder's leftovers): `Configuration.xml`, a
/// metadata collection's folder, the configuration's own `Ext`.
fn is_configuration_file(relative: &str) -> bool {
    if is_generation_file(relative) {
        return false;
    }
    if relative.eq_ignore_ascii_case("Configuration.xml") {
        return true;
    }
    let Some((first, _)) = relative.split_once('/') else {
        return false;
    };
    first.eq_ignore_ascii_case("Ext") || is_metadata_collection(first)
}

pub(super) fn normalize_prefix(prefix: &str) -> String {
    prefix.replace('\\', "/").trim_matches('/').to_string()
}

/// Whether a relative path is inside the paths the stage was asked for
/// (`scan_sources_with_prefixes` semantics: the folder, or the object's XML
/// beside it). No prefix: everything.
pub(super) fn in_scope(scope: &[String], relative: &str) -> bool {
    if scope.is_empty() {
        return true;
    }
    let lower = relative.to_ascii_lowercase();
    scope.iter().any(|prefix| {
        let prefix = prefix.to_ascii_lowercase();
        lower == prefix
            || lower == format!("{prefix}.xml")
            || lower.starts_with(&format!("{prefix}/"))
    })
}

/// How the content of a file is compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContentKind {
    Xml,
    Text,
    Binary,
}

fn content_kind(relative: &str) -> ContentKind {
    let extension = relative
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "xml" | "xsd" | "wsdl" => ContentKind::Xml,
        "bsl" | "txt" | "html" | "htm" | "css" | "js" => ContentKind::Text,
        _ => ContentKind::Binary,
    }
}

/// `None` when the two contents are the same file; otherwise where they
/// differ (a few lines of text for a message).
fn compare_content(relative: &str, state: &[u8], tree: &[u8]) -> Option<Vec<String>> {
    if state == tree {
        return None;
    }
    match content_kind(relative) {
        ContentKind::Xml => {
            // Native import/export turns the exact sparse empty Form root
            // into its canonical empty Attributes container. No other Form
            // property or value is exempted from strict comparison.
            if relative
                .replace('\\', "/")
                .to_ascii_lowercase()
                .ends_with("/ext/form.xml")
                && ibcmd_xml::source_defaults::sparse_empty_form_input_equal(tree, state)
            {
                return None;
            }
            let normalized = normalize_native_import_tree_xml(relative, tree);
            if state == normalized.as_ref() {
                return None;
            }
            compare_xml(state, normalized.as_ref())
        }
        ContentKind::Text => compare_text(state, tree),
        ContentKind::Binary => Some(vec![format!(
            "содержимое отличается (в дереве {} байт, в собранной конфигурации {})",
            tree.len(),
            state.len()
        )]),
    }
}

/// Applies the exact canonicalizations that native `ibcmd config import`
/// performs when importing legacy XML exported from a `.cf` database:
/// 1. Dropping nil UUID `<Group>00000000-0000-0000-0000-000000000000</Group>`
///    from `<GroupsOrder>` in `CommandInterface.xml`.
/// 2. Dropping `<v8:item>` entries with empty `<v8:lang/>` inside
///    `<xr:StandardTabularSection>` `<xr:Synonym>`.
/// 3. Deduplicating duplicate `<Event name="...">` on a single form item
///    (keeping the last handler).
/// 4. Dropping shadowed `~List.Field~...` `<Field>` entries in `<UseAlways>`
///    when plain `List.Field` is also present in the same `<UseAlways>`.
/// 5. Resolving `<ReportResult xsi:type="xs:decimal">N</ReportResult>` and
///    `<DetailsData xsi:type="xs:decimal">N</DetailsData>` to the referenced
///    attribute name (or bare numeric id) and omitting `<BackColor>auto</BackColor>`
///    on `<Button>`.
fn normalize_native_import_tree_xml<'a>(
    relative: &str,
    tree: &'a [u8],
) -> std::borrow::Cow<'a, [u8]> {
    use ibcmd_xml::import_forms::{ImportDocument, normalize};
    let mut out = ibcmd_xml::import_synonyms::without_empty_standard_tabular_synonyms(tree)
        .map(std::borrow::Cow::Owned)
        .unwrap_or(std::borrow::Cow::Borrowed(tree));
    let lower = relative.replace('\\', "/").to_ascii_lowercase();
    // Complete the same measured compact root properties as the descriptor
    // compiler. Actual state is still compared in full; unknown omissions
    // and explicit malformed values never become inferred defaults.
    if let [dir, file] = lower.split('/').collect::<Vec<_>>().as_slice()
        && matches!(*dir, "commonmodules" | "documents")
        && file.ends_with(".xml")
        && let Some(completed) =
            ibcmd_xml::source_defaults::normalize_compact_metadata(out.as_ref())
    {
        out = std::borrow::Cow::Owned(completed);
    }
    let kind = if lower.ends_with("commandinterface.xml") {
        Some(ImportDocument::CommandInterface)
    } else if lower.ends_with("/ext/form.xml") {
        Some(ImportDocument::Form)
    } else {
        None
    };
    if let Some(kind) = kind
        && let Some(normalized) = normalize(out.as_ref(), kind)
    {
        out = std::borrow::Cow::Owned(normalized);
    }
    out
}

fn compare_xml(state: &[u8], tree: &[u8]) -> Option<Vec<String>> {
    let tree_values = match parse_indexed_xml_values(tree) {
        Ok(values) => values,
        Err(error) => return Some(vec![format!("XML дерева не разбирается: {error}")]),
    };
    let state_values = match parse_indexed_xml_values(state) {
        Ok(values) => values,
        Err(error) => {
            return Some(vec![format!(
                "XML собранной конфигурации не разбирается: {error}"
            )]);
        }
    };
    let differences = diff_indexed_xml_values(&tree_values, &state_values, &[]);
    if differences.is_empty() {
        return None;
    }
    let described = describe_differences(&tree_values, &state_values, &differences);
    let mut leaves = described
        .iter()
        .take(LISTED_LEAVES)
        .cloned()
        .collect::<Vec<_>>();
    if described.len() > LISTED_LEAVES {
        leaves.push(format!(
            "и ещё различий: {}",
            described.len() - LISTED_LEAVES
        ));
    }
    Some(leaves)
}

/// The differences as a reader counts them:
///
/// - an element only one side has is one difference, named by its `Name` when
///   it has one, not one per value inside it;
/// - a list of names (`ChildObjects/Form`) that differs is one difference per
///   name only one side has, not one per position the others shifted to.
fn describe_differences(
    tree: &BTreeMap<String, String>,
    state: &BTreeMap<String, String>,
    differences: &[SourceDiffLeafDifference],
) -> Vec<String> {
    let mut described = Vec::new();
    let mut elements = BTreeSet::new();
    let mut lists = BTreeSet::new();
    for difference in differences {
        let (only_here, other, here_is_tree) = match difference.kind {
            SourceDiffLeafDifferenceKind::LeftOnly => (tree, state, true),
            SourceDiffLeafDifferenceKind::RightOnly => (state, tree, false),
            SourceDiffLeafDifferenceKind::ValueOrAttrDiff => {
                describe_leaf_or_list(tree, state, difference, &mut lists, &mut described);
                continue;
            }
        };
        match missing_element(&difference.path, other) {
            Some(element) if element != difference.path => {
                // An entry of a list of names (`.../Item[5]`, and the
                // attributes on it) is said with its list, by name.
                if only_here.contains_key(&element) {
                    if let Some(list) = list_of_entry(tree, state, &element) {
                        describe_list(tree, state, list, &mut lists, &mut described);
                        continue;
                    }
                }
                if elements.insert((here_is_tree, element.clone())) {
                    let (has, hasnt) = if here_is_tree {
                        ("в дереве", "в собранной конфигурации")
                    } else {
                        ("в собранной конфигурации", "в дереве")
                    };
                    described.push(format!(
                        "{has} есть элемент {}{}, {hasnt} его нет",
                        readable_path(&element),
                        name_hint(only_here, &element)
                    ));
                }
            }
            _ => describe_leaf_or_list(tree, state, difference, &mut lists, &mut described),
        }
    }
    described
}

/// A leaf that is one entry of a list of names is described with its list,
/// once; any other leaf on its own.
fn describe_leaf_or_list(
    tree: &BTreeMap<String, String>,
    state: &BTreeMap<String, String>,
    difference: &SourceDiffLeafDifference,
    lists: &mut BTreeSet<String>,
    described: &mut Vec<String>,
) {
    match list_of_entry(tree, state, &difference.path) {
        Some(list) => describe_list(tree, state, list, lists, described),
        None => described.push(describe_leaf(difference)),
    }
}

/// The list of names `entry` is an entry of (`.../Item` for `.../Item[5]`),
/// when one of the two sides has at least two such entries: a lone element is
/// not a list.
fn list_of_entry<'a>(
    tree: &BTreeMap<String, String>,
    state: &BTreeMap<String, String>,
    entry: &'a str,
) -> Option<&'a str> {
    let list = list_of(entry)?;
    (list_entries(tree, list)
        .len()
        .max(list_entries(state, list).len())
        >= 2)
        .then_some(list)
}

/// The names a list has on one side only, said once per list.
fn describe_list(
    tree: &BTreeMap<String, String>,
    state: &BTreeMap<String, String>,
    list: &str,
    lists: &mut BTreeSet<String>,
    described: &mut Vec<String>,
) {
    if !lists.insert(list.to_string()) {
        return;
    }
    let (in_tree, in_state) = (list_entries(tree, list), list_entries(state, list));
    let (only_tree, only_state) = (
        multiset_minus(&in_tree, &in_state),
        multiset_minus(&in_state, &in_tree),
    );
    let name = readable_path(list);
    if only_tree.is_empty() && only_state.is_empty() {
        described.push(format!("порядок {name} другой"));
        return;
    }
    for entry in only_tree {
        described.push(format!(
            "в дереве есть {name} «{}», в собранной конфигурации его нет",
            shorten(&entry)
        ));
    }
    for entry in only_state {
        described.push(format!(
            "в собранной конфигурации есть {name} «{}», в дереве его нет",
            shorten(&entry)
        ));
    }
}

/// `A[1]/ChildObjects[1]/Form[2]` -> `A[1]/ChildObjects[1]/Form`: the list a
/// text entry belongs to (not an attribute, not the only entry of its kind
/// with children below it).
fn list_of(path: &str) -> Option<&str> {
    let (list, index) = path.rsplit_once('[')?;
    let index = index.strip_suffix(']')?;
    (!index.is_empty()
        && index.bytes().all(|byte| byte.is_ascii_digit())
        && !list
            .rsplit('/')
            .next()
            .is_some_and(|last| last.starts_with('@')))
    .then_some(list)
}

/// The texts of `list[1]`, `list[2]`, ... in order.
fn list_entries(values: &BTreeMap<String, String>, list: &str) -> Vec<String> {
    let prefix = format!("{list}[");
    let mut entries = values
        .range(prefix.clone()..)
        .take_while(|(key, _)| key.starts_with(&prefix))
        .filter_map(|(key, value)| {
            let index = key[prefix.len()..].strip_suffix(']')?;
            Some((index.parse::<usize>().ok()?, value.clone()))
        })
        .collect::<Vec<_>>();
    entries.sort();
    entries.into_iter().map(|(_, value)| value).collect()
}

/// The entries of `left` that `right` does not account for, each name as many
/// times as `left` has it beyond `right`.
fn multiset_minus(left: &[String], right: &[String]) -> Vec<String> {
    let mut remaining = right.to_vec();
    let mut only = Vec::new();
    for entry in left {
        match remaining.iter().position(|other| other == entry) {
            Some(at) => {
                remaining.swap_remove(at);
            }
            None => only.push(entry.clone()),
        }
    }
    only
}

/// The shortest ancestor of `path` (segment by segment, `path` itself last)
/// that `other` has nothing at or below: the root of the missing subtree.
fn missing_element(path: &str, other: &BTreeMap<String, String>) -> Option<String> {
    let mut end = 0;
    for segment in path.split('/') {
        end += segment.len();
        let prefix = &path[..end];
        let below = format!("{prefix}/");
        let present = other.contains_key(prefix)
            || other
                .range(below.clone()..)
                .next()
                .is_some_and(|(key, _)| key.starts_with(&below));
        if !present {
            return Some(prefix.to_string());
        }
        end += 1;
    }
    None
}

/// ` («Name»)` for the element that has a name of its own.
fn name_hint(values: &BTreeMap<String, String>, element: &str) -> String {
    ["/Properties[1]/Name[1]", "/Name[1]"]
        .iter()
        .find_map(|suffix| values.get(&format!("{element}{suffix}")))
        .map(|name| format!(" («{}»)", shorten(name)))
        .unwrap_or_default()
}

fn describe_leaf(difference: &SourceDiffLeafDifference) -> String {
    let path = readable_path(&difference.path);
    let shown = |value: &Option<String>| {
        value
            .as_deref()
            .map(shorten)
            .map(|value| format!("«{value}»"))
            .unwrap_or_default()
    };
    match difference.kind {
        SourceDiffLeafDifferenceKind::LeftOnly => format!(
            "в дереве есть {path} = {}, в собранной конфигурации его нет",
            shown(&difference.left)
        ),
        SourceDiffLeafDifferenceKind::RightOnly => format!(
            "в собранной конфигурации есть {path} = {}, в дереве его нет",
            shown(&difference.right)
        ),
        SourceDiffLeafDifferenceKind::ValueOrAttrDiff => format!(
            "{path}: в дереве {}, в собранной конфигурации {}",
            shown(&difference.left),
            shown(&difference.right)
        ),
    }
}

/// `MetaDataObject[1]/Catalog[1]/ChildObjects[1]/Attribute[3]/@uuid` ->
/// `MetaDataObject/Catalog/ChildObjects/Attribute[3]/@uuid`: the first
/// sibling needs no number.
fn readable_path(indexed: &str) -> String {
    indexed.replace("[1]", "")
}

fn shorten(value: &str) -> String {
    let single_line = value.replace(['\r', '\n'], " ");
    if single_line.chars().count() <= SHOWN_VALUE_CHARS {
        return single_line;
    }
    let mut cut = single_line
        .chars()
        .take(SHOWN_VALUE_CHARS - 1)
        .collect::<String>();
    cut.push('…');
    cut
}

/// A module or another text file with its byte order mark dropped and its
/// line ends unified.
fn normalize_text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

fn compare_text(state: &[u8], tree: &[u8]) -> Option<Vec<String>> {
    let state_text = normalize_text(state);
    let tree_text = normalize_text(tree);
    if state_text == tree_text {
        return None;
    }
    let mut state_lines = state_text.lines();
    let mut tree_lines = tree_text.lines();
    let mut number = 0usize;
    loop {
        number += 1;
        match (tree_lines.next(), state_lines.next()) {
            (Some(tree_line), Some(state_line)) if tree_line == state_line => {}
            (Some(tree_line), Some(state_line)) => {
                return Some(vec![format!(
                    "строка {number}: в дереве «{}», в собранной конфигурации «{}»",
                    shorten(tree_line),
                    shorten(state_line)
                )]);
            }
            (Some(tree_line), None) => {
                return Some(vec![format!(
                    "строка {number}: в дереве «{}», в собранной конфигурации текст кончился",
                    shorten(tree_line)
                )]);
            }
            (None, Some(state_line)) => {
                return Some(vec![format!(
                    "строка {number}: в дереве текст кончился, в собранной конфигурации «{}»",
                    shorten(state_line)
                )]);
            }
            (None, None) => {
                // Same lines, other trailing line ends.
                return Some(vec!["различаются пробелы или концы строк".to_string()]);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The refusal.

const SPARSE_PATCH_ADVICE: &str = "Для сборки изменённых описаний укажите в --base-dir полное дерево конфигурации и повторите загрузку тех же файлов.";

/// The message of a refused import: a headline, the files (at most
/// [`LISTED_FILES`]), what the stage can carry and what to do.
fn refusal_text(
    kind: StageKind,
    tree: &Path,
    differences: &[FileDifference],
    compared: usize,
) -> String {
    let mut lines = vec![format!(
        "Загрузка отменена: конфигурация базы после неё не совпала бы с деревом {} (файлов с расхождениями: {} из {}). В ConfigSave ничего не записано.",
        display_path(tree),
        differences.len(),
        compared.max(differences.len())
    )];
    for difference in differences.iter().take(LISTED_FILES) {
        match &difference.difference {
            Difference::Changed { leaves } => {
                if leaves.len() == 1 {
                    lines.push(format!("  {}: {}", difference.path, leaves[0]));
                } else {
                    lines.push(format!("  {}:", difference.path));
                    for leaf in leaves {
                        lines.push(format!("    - {leaf}"));
                    }
                }
            }
            Difference::OnlyInState => lines.push(format!(
                "  {}: файла нет в дереве, а в базе он остался бы (удаление отдельных файлов объекта пока не переносится)",
                difference.path
            )),
            Difference::OnlyInTree => lines.push(format!(
                "  {}: файл есть в дереве, но в собранной конфигурации его нет",
                difference.path
            )),
        }
    }
    if differences.len() > LISTED_FILES {
        lines.push(format!(
            "  ... и ещё файлов: {}",
            differences.len() - LISTED_FILES
        ));
    }
    match kind {
        StageKind::SparsePatch => {
            lines.push(SPARSE_PATCH_ADVICE.to_string());
            return lines.join("\n");
        }
        StageKind::Patch => {
            lines.push(
                "Загрузка в базу, где конфигурация уже есть, собирает из дерева то, что в нём отличается от базы (описания объектов, новые и удалённые объекты, модули, формы, макеты, права ролей, командные интерфейсы), а остальные строки оставляет как в базе; перечисленное выше так не переносится."
                    .to_string(),
            );
            lines.push(
                "Что делать: загрузите эту конфигурацию штатным ibcmd (или Конфигуратором), либо в пустую базу. Ключ --base-free в базу с конфигурацией собирает все строки из дерева заново и теряет то, чего в XML нет (счётчики схем бизнес-процессов, признак «использовать всегда» у констант): применяйте его только к базе, где это допустимо."
                    .to_string(),
            );
        }
        StageKind::BaseFree => lines.push(
            "Собранные из дерева строки не выгружаются обратно в то же дерево: сообщите об этом с перечисленными файлами."
                .to_string(),
        ),
    }
    lines.push(
        "Чтобы всё равно загрузить остальное, добавьте --no-verify (перечисленное выше в базу не попадёт)."
            .to_string(),
    );
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xml(body: &str) -> Vec<u8> {
        format!("\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n{body}").into_bytes()
    }

    #[test]
    fn identical_content_is_the_same_file() {
        assert_eq!(compare_content("Catalogs/A.xml", b"<a/>", b"<a/>"), None);
    }

    #[test]
    fn xml_that_differs_only_in_formatting_is_the_same_file() {
        let state = xml("<Root>\r\n\t<Name>Имя</Name>\r\n\t<Item id=\"1\" kind=\"a\"/>\r\n</Root>");
        let tree = xml("<Root><Name>Имя</Name><Item kind=\"a\" id=\"1\"/></Root>");
        assert_eq!(compare_content("Catalogs/A.xml", &state, &tree), None);
    }

    #[test]
    fn a_lost_element_is_named_by_its_path() {
        let state = xml(
            "<Root><ChildObjects><Attribute><Name>Один</Name></Attribute></ChildObjects></Root>",
        );
        let tree = xml(
            "<Root><ChildObjects><Attribute><Name>Один</Name></Attribute>\
             <Attribute><Name>Два</Name></Attribute></ChildObjects></Root>",
        );
        let leaves = compare_content("Catalogs/A.xml", &state, &tree).unwrap();
        assert_eq!(
            leaves,
            [
                "в дереве есть элемент Root/ChildObjects/Attribute[2] («Два»), в собранной конфигурации его нет"
            ]
        );
    }

    #[test]
    fn an_element_only_one_side_has_is_one_difference_not_one_per_value() {
        let state = xml("<Root><Item id=\"1\"><Name>Один</Name></Item></Root>");
        let tree = xml("<Root><Item id=\"1\"><Name>Один</Name></Item>\
             <Item id=\"2\"><Properties><Name>Два</Name><Kind>k</Kind><Flag>true</Flag></Properties></Item></Root>");
        let leaves = compare_content("x.xml", &state, &tree).unwrap();
        assert_eq!(
            leaves,
            ["в дереве есть элемент Root/Item[2] («Два»), в собранной конфигурации его нет"]
        );
        // The other way round it is the state that has more.
        let leaves = compare_content("x.xml", &tree, &state).unwrap();
        assert_eq!(
            leaves,
            ["в собранной конфигурации есть элемент Root/Item[2] («Два»), в дереве его нет"]
        );
    }

    #[test]
    fn a_removed_list_entry_is_named_not_every_position_that_shifted() {
        let state = xml(
            "<Root><ChildObjects><Form>Первая</Form><Form>Вторая</Form><Form>Третья</Form></ChildObjects></Root>",
        );
        let tree =
            xml("<Root><ChildObjects><Form>Вторая</Form><Form>Третья</Form></ChildObjects></Root>");
        let leaves = compare_content("Catalogs/A.xml", &state, &tree).unwrap();
        assert_eq!(
            leaves,
            ["в собранной конфигурации есть Root/ChildObjects/Form «Первая», в дереве его нет"]
        );
        // The other way, and a replaced name.
        let leaves = compare_content("Catalogs/A.xml", &tree, &state).unwrap();
        assert_eq!(
            leaves,
            ["в дереве есть Root/ChildObjects/Form «Первая», в собранной конфигурации его нет"]
        );
        let renamed =
            xml("<Root><ChildObjects><Form>Вторая</Form><Form>Новая</Form></ChildObjects></Root>");
        let leaves = compare_content("Catalogs/A.xml", &tree, &renamed).unwrap();
        assert_eq!(
            leaves,
            [
                "в дереве есть Root/ChildObjects/Form «Новая», в собранной конфигурации его нет",
                "в собранной конфигурации есть Root/ChildObjects/Form «Третья», в дереве его нет",
            ]
        );
    }

    #[test]
    fn a_list_entry_with_an_attribute_is_named_once() {
        let state = xml(
            "<Root><Content><Item kind=\"ref\">Первая</Item><Item kind=\"ref\">Вторая</Item></Content></Root>",
        );
        let tree = xml(
            "<Root><Content><Item kind=\"ref\">Первая</Item><Item kind=\"ref\">Вторая</Item>\
             <Item kind=\"ref\">Третья</Item></Content></Root>",
        );
        let leaves = compare_content("Subsystems/A.xml", &state, &tree).unwrap();
        assert_eq!(
            leaves,
            ["в дереве есть Root/Content/Item «Третья», в собранной конфигурации его нет"]
        );
        let leaves = compare_content("Subsystems/A.xml", &tree, &state).unwrap();
        assert_eq!(
            leaves,
            ["в собранной конфигурации есть Root/Content/Item «Третья», в дереве его нет"]
        );
    }

    #[test]
    fn a_reordered_list_says_so() {
        let state = xml("<Root><ChildObjects><Form>А</Form><Form>Б</Form></ChildObjects></Root>");
        let tree = xml("<Root><ChildObjects><Form>Б</Form><Form>А</Form></ChildObjects></Root>");
        let leaves = compare_content("Catalogs/A.xml", &state, &tree).unwrap();
        assert_eq!(leaves, ["порядок Root/ChildObjects/Form другой"]);
    }

    #[test]
    fn a_single_missing_value_is_named_with_its_value() {
        let state = xml("<Root><Properties><Name>A</Name></Properties></Root>");
        let tree =
            xml("<Root><Properties><Name>A</Name><Comment>note</Comment></Properties></Root>");
        let leaves = compare_content("x.xml", &state, &tree).unwrap();
        assert_eq!(
            leaves,
            ["в дереве есть Root/Properties/Comment = «note», в собранной конфигурации его нет"]
        );
    }

    #[test]
    fn the_verbatim_prefix_of_a_windows_path_is_not_shown() {
        assert_eq!(display_path(Path::new(r"\\?\F:\tree")), r"F:\tree");
        assert_eq!(display_path(Path::new(r"F:\tree")), r"F:\tree");
    }

    #[test]
    fn a_changed_value_shows_both_values() {
        let state = xml("<Root><Version>3.1.11.466</Version></Root>");
        let tree = xml("<Root><Version>3.1.11.467</Version></Root>");
        let leaves = compare_content("Configuration.xml", &state, &tree).unwrap();
        assert_eq!(
            leaves,
            ["Root/Version: в дереве «3.1.11.467», в собранной конфигурации «3.1.11.466»"]
        );
    }

    #[test]
    fn many_differences_are_counted_beyond_the_listed_ones() {
        let state = xml("<Root><A>1</A><B>1</B><C>1</C><D>1</D><E>1</E></Root>");
        let tree = xml("<Root><A>2</A><B>2</B><C>2</C><D>2</D><E>2</E></Root>");
        let leaves = compare_content("x.xml", &state, &tree).unwrap();
        assert_eq!(leaves.len(), LISTED_LEAVES + 1);
        assert_eq!(leaves[LISTED_LEAVES], "и ещё различий: 2");
    }

    #[test]
    fn an_xml_that_does_not_parse_is_a_difference() {
        let leaves = compare_content("x.xml", b"<a><b></a>", b"<a/>").unwrap();
        assert!(leaves[0].contains("не разбирается"), "{leaves:?}");
    }

    #[test]
    fn a_module_is_compared_without_its_line_ends_and_byte_order_mark() {
        let state = "\u{feff}Процедура А()\r\nКонецПроцедуры\r\n".as_bytes();
        let tree = "Процедура А()\nКонецПроцедуры\n".as_bytes();
        assert_eq!(compare_content("Ext/Module.bsl", state, tree), None);
    }

    #[test]
    fn a_module_that_differs_names_the_first_line() {
        let state = "Процедура А()\r\nКонецПроцедуры\r\n".as_bytes();
        let tree = "Процедура А()\r\n// новая строка\r\nКонецПроцедуры\r\n".as_bytes();
        let leaves = compare_content("Ext/Module.bsl", state, tree).unwrap();
        assert_eq!(
            leaves,
            ["строка 2: в дереве «// новая строка», в собранной конфигурации «КонецПроцедуры»"]
        );
    }

    #[test]
    fn a_binary_file_is_compared_to_the_byte() {
        let leaves = compare_content("Ext/Picture/Picture.png", b"\x89PNG1", b"\x89PNG22").unwrap();
        assert!(leaves[0].contains("в дереве 6 байт"), "{leaves:?}");
    }

    #[test]
    fn only_a_configurations_own_files_count_when_the_tree_has_more() {
        for (path, configuration) in [
            ("Configuration.xml", true),
            ("Catalogs/A.xml", true),
            ("Catalogs/A/Ext/ObjectModule.bsl", true),
            ("Ext/HomePageWorkArea.xml", true),
            ("Languages/Русский.xml", true),
            ("Interfaces/OwnInterface.xml", true),
            ("ConfigDumpInfo.xml", false),
            ("README.md", false),
            ("notes/todo.txt", false),
        ] {
            assert_eq!(is_configuration_file(path), configuration, "{path}");
        }
    }

    #[test]
    fn the_scope_is_the_prefix_folder_and_the_objects_xml_beside_it() {
        let scope = vec![normalize_prefix("Catalogs\\Products/")];
        assert!(in_scope(&scope, "Catalogs/Products.xml"));
        assert!(in_scope(&scope, "Catalogs/Products/Ext/ObjectModule.bsl"));
        assert!(in_scope(&scope, "catalogs/products/Forms/F.xml"));
        assert!(!in_scope(&scope, "Catalogs/ProductsOld.xml"));
        assert!(!in_scope(&scope, "Documents/Sale.xml"));
        assert!(in_scope(&[], "Documents/Sale.xml"));
    }

    fn comparer(
        tree_files: &[(&str, &[u8])],
        scope: &[&str],
    ) -> (TreeComparer, crate::test_scratch::TestScratch) {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-stage-guard-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        let mut files = Vec::new();
        for (relative, bytes) in tree_files {
            let path = relative
                .split('/')
                .fold(root.clone(), |path, part| path.join(part));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, bytes).unwrap();
            files.push(crate::source::SourceFile {
                path: relative.to_string(),
                size_bytes: bytes.len() as u64,
                sha256: sha256_hex(bytes),
                kind: crate::source::SourceKind::Other,
                xml_root: None,
                object_hint: None,
            });
        }
        let manifest = SourceManifest {
            root: root.clone(),
            generated_at_unix: 0,
            files,
        };
        let scope = scope
            .iter()
            .map(|prefix| prefix.to_string())
            .collect::<Vec<_>>();
        let listed = manifest
            .files
            .iter()
            .map(|file| (file.path.clone(), Some(file.sha256.clone())))
            .collect();
        let comparer = TreeComparer::new(&root.join("virtual"), &root, listed, &scope);
        (comparer, crate::test_scratch::TestScratch::adopt(root))
    }

    fn produce(comparer: &TreeComparer, relative: &str, bytes: &[u8]) {
        let path = relative
            .split('/')
            .fold(comparer.output_root.clone(), |path, part| path.join(part));
        comparer.accept(&path, bytes).unwrap();
    }

    #[test]
    fn retained_form_omission_captures_actual_prior_descriptors_only() {
        const PARENT: &str = "Catalogs/Retained.xml";
        const FORM: &str = "Catalogs/Retained/Forms/Owned.xml";
        const BODY: &str = "Catalogs/Retained/Forms/Owned/Ext/Form.xml";
        let owner = br#"<MetaDataObject version="2.20"><Catalog uuid="817af800-0000-4000-8000-000000000002"><Properties><Name>Retained</Name></Properties><ChildObjects><Form>Owned</Form></ChildObjects></Catalog></MetaDataObject>"#;
        let actual = br#"<MetaDataObject version="2.20"><Form uuid="817af800-0000-4000-8000-000000000001"><Properties><Name>Owned</Name><FormType>Managed</FormType></Properties></Form></MetaDataObject>"#;
        let desired = br#"<MetaDataObject version="2.20"><Form uuid="817af800-0000-4000-8000-000000000003"><Properties><Name>Owned</Name><FormType>Managed</FormType></Properties></Form></MetaDataObject>"#;
        let (mut comparer, root) = comparer(&[(PARENT, owner), (FORM, desired)], &[]);
        let manifest = crate::source::scan_sources(&root).unwrap();
        let parent_path = root.join(PARENT);
        let form_path = root.join(FORM);
        let census = super::super::retained_form_omission::Census::new(
            &root,
            &[&parent_path, &form_path],
            &manifest,
        )
        .unwrap();
        comparer.capture_descriptors = census.target_paths();
        produce(&comparer, FORM, actual);
        produce(&comparer, BODY, b"<Form/>");
        produce(&comparer, PARENT, owner);
        let compared = comparer.finish().unwrap();
        assert_eq!(
            compared.target_descriptors[&FORM.to_lowercase()],
            DescriptorIdentity::read(actual).unwrap()
        );
        assert_eq!(
            compared
                .differences
                .iter()
                .filter(|entry| entry.difference == Difference::OnlyInState)
                .map(|entry| entry.path.as_str())
                .collect::<Vec<_>>(),
            [BODY]
        );
        assert!(
            census
                .removed_rows(
                    &root,
                    &compared.differences,
                    &compared.target_descriptors,
                    |path| Ok(fs::read(path)?)
                )
                .unwrap()
                .is_empty(),
            "do not delete old body by the new descriptor's different UUID"
        );
    }

    #[test]
    fn retained_eds_form_omission_binds_the_root_and_declared_child() {
        const SOURCE: &str = "ExternalDataSources/External.xml";
        let root_id = "817af800-0000-4000-8000-000000000081";
        let owner_id = "817af800-0000-4000-8000-000000000082";
        let form_id = "817af800-0000-4000-8000-000000000083";
        for (folder, kind) in [("Tables", "Table"), ("Cubes", "Cube")] {
            let owner_path = format!("ExternalDataSources/External/{folder}/Retained.xml");
            let form_path =
                format!("ExternalDataSources/External/{folder}/Retained/Forms/Managed.xml");
            let body_path = format!(
                "ExternalDataSources/External/{folder}/Retained/Forms/Managed/Ext/Form.xml"
            );
            let source = format!(
                r#"<MetaDataObject version="2.20"><ExternalDataSource uuid="{root_id}"><Properties><Name>External</Name></Properties><ChildObjects><{kind}>Retained</{kind}></ChildObjects></ExternalDataSource></MetaDataObject>"#
            );
            let owner = format!(
                r#"<MetaDataObject version="2.20"><{kind} uuid="{owner_id}"><Properties><Name>Retained</Name></Properties><ChildObjects><Form>Managed</Form></ChildObjects></{kind}></MetaDataObject>"#
            );
            let form = format!(
                r#"<MetaDataObject version="2.20"><Form uuid="{form_id}"><Properties><Name>Managed</Name><FormType>Managed</FormType></Properties></Form></MetaDataObject>"#
            );
            for (actual, allowed) in [
                (source.clone(), true),
                (source.replace("Retained<", "Foreign<"), false),
                (
                    source.replace(root_id, "817af800-0000-4000-8000-000000000084"),
                    false,
                ),
            ] {
                let (mut comparer, root) = comparer(
                    &[
                        (SOURCE, source.as_bytes()),
                        (&owner_path, owner.as_bytes()),
                        (&form_path, form.as_bytes()),
                    ],
                    &[],
                );
                let manifest = crate::source::scan_sources(&root).unwrap();
                let paths = [
                    root.join(SOURCE),
                    root.join(&owner_path),
                    root.join(&form_path),
                ];
                let census = super::super::retained_form_omission::Census::new(
                    &root,
                    &paths.iter().map(|path| path.as_path()).collect::<Vec<_>>(),
                    &manifest,
                )
                .unwrap();
                comparer.capture_descriptors = census.target_paths();
                produce(&comparer, SOURCE, actual.as_bytes());
                produce(&comparer, &owner_path, owner.as_bytes());
                produce(&comparer, &form_path, form.as_bytes());
                produce(&comparer, &body_path, b"<Form/>");
                let compared = comparer.finish().unwrap();
                let removed = census
                    .removed_rows(
                        &root,
                        &compared.differences,
                        &compared.target_descriptors,
                        |path| Ok(fs::read(path)?),
                    )
                    .unwrap();
                let expected = if allowed {
                    BTreeMap::from([(format!("{form_id}.0"), owner_id.to_owned())])
                } else {
                    BTreeMap::new()
                };
                assert_eq!(removed, expected, "{kind}/{allowed}");
            }
        }
    }

    #[test]
    fn retained_resource_omission_requires_actual_body_and_exact_descriptor() {
        use super::super::retained_form_omission::{Census, ResourceFamily};
        let id = "817af800-0000-4000-8000-000000000091";
        for (folder, kind, family, property, body, companion) in [
            (
                "Styles",
                "Style",
                ResourceFamily::Style,
                "",
                "Style.xml",
                "Style.bin",
            ),
            (
                "CommonPictures",
                "CommonPicture",
                ResourceFamily::Picture,
                "",
                "Picture.xml",
                "Picture/Picture.png",
            ),
            (
                "CommonModules",
                "CommonModule",
                ResourceFamily::Module,
                "",
                "Module.bsl",
                "Module.bin",
            ),
            (
                "CommonModules",
                "CommonModule",
                ResourceFamily::Module,
                "",
                "Module.bin",
                "Module.bsl",
            ),
            (
                "CommonTemplates",
                "CommonTemplate",
                ResourceFamily::CommonTemplate,
                "<TemplateType>GraphicalSchema</TemplateType>",
                "Template.xml",
                "Template/Items/asset.bin",
            ),
            (
                "CommonTemplates",
                "CommonTemplate",
                ResourceFamily::CommonTemplate,
                "<TemplateType>TextDocument</TemplateType>",
                "Template.txt",
                "Template.bin",
            ),
        ] {
            let path = format!("{folder}/Retained.xml");
            let asset = format!("{folder}/Retained/Ext/{body}");
            let alternative = format!("{folder}/Retained/Ext/{companion}");
            let xml = format!(
                r#"<MetaDataObject version="2.20"><{kind} uuid="{id}"><Properties><Name>Retained</Name>{property}</Properties></{kind}></MetaDataObject>"#
            );
            for (actual, allowed) in [
                (xml.clone(), true),
                (
                    xml.replace(id, "817af800-0000-4000-8000-000000000092"),
                    false,
                ),
            ] {
                let (mut comparer, root) = comparer(&[(&path, xml.as_bytes())], &[]);
                let manifest = crate::source::scan_sources(&root).unwrap();
                let census = Census::new(&root, &[&root.join(&path)], &manifest).unwrap();
                comparer.capture_descriptors = census.target_paths();
                produce(&comparer, &path, actual.as_bytes());
                produce(&comparer, &asset, b"retained body");
                let compared = comparer.finish().unwrap();
                let removed = census
                    .removed_resource_rows(
                        &root,
                        &compared.differences,
                        &compared.target_descriptors,
                        |path| Ok(fs::read(path)?),
                    )
                    .unwrap();
                if allowed {
                    let body = format!("{id}.{}", family.body_suffix().unwrap());
                    assert_eq!(removed.len(), 1);
                    let row = &removed[&body];
                    assert_eq!(row.family, family);
                    assert_eq!(row.descriptor, id);
                    assert_eq!(row.owner, id);
                    let plan = super::super::override_stage::Plan {
                        removed_resource_bodies: removed,
                        ..Default::default()
                    };
                    let versions = vec![id.to_owned(), body.clone(), "unrelated.0".into()];
                    let removal =
                        super::super::override_stage::removal(&versions, &plan, Vec::new())
                            .unwrap();
                    assert_eq!(removal.object_rows, [body.clone()]);
                    assert_eq!(removal.deleted, [body]);
                    assert!(
                        super::super::override_stage::removal(&versions[1..], &plan, Vec::new())
                            .is_err()
                    );
                } else {
                    assert!(removed.is_empty());
                }
            }
            let (mut comparer, root) = comparer(
                &[(&path, xml.as_bytes()), (&alternative, b"remaining asset")],
                &[],
            );
            let manifest = crate::source::scan_sources(&root).unwrap();
            let census = Census::new(&root, &[&root.join(&path)], &manifest).unwrap();
            comparer.capture_descriptors = census.target_paths();
            assert!(
                comparer.capture_descriptors.is_empty(),
                "incomplete or replacement asset cannot authorize omission"
            );
        }
    }

    #[test]
    fn retained_owned_template_omission_binds_declared_owner_and_template_kind() {
        use super::super::retained_form_omission::{Census, ResourceFamily};
        let owner_id = "817af800-0000-4000-8000-000000000093";
        let id = "817af800-0000-4000-8000-000000000094";
        let owner_path = "Catalogs/Retained.xml";
        let path = "Catalogs/Retained/Templates/Owned.xml";
        let body = "Catalogs/Retained/Templates/Owned/Ext/Template.txt";
        let owner = format!(
            r#"<MetaDataObject version="2.20"><Catalog uuid="{owner_id}"><Properties><Name>Retained</Name></Properties><ChildObjects><Template>Owned</Template></ChildObjects></Catalog></MetaDataObject>"#
        );
        let template = format!(
            r#"<MetaDataObject version="2.20"><Template uuid="{id}"><Properties><Name>Owned</Name><TemplateType>TextDocument</TemplateType></Properties></Template></MetaDataObject>"#
        );
        for (old_owner, old_template, allowed) in [
            (owner.clone(), template.clone(), true),
            (
                owner.replace("<Template>Owned</Template>", "<Template>Other</Template>"),
                template.clone(),
                false,
            ),
            (
                owner.replace(owner_id, "817af800-0000-4000-8000-000000000095"),
                template.clone(),
                false,
            ),
            (
                owner.clone(),
                template.replace("TextDocument", "BinaryData"),
                false,
            ),
            (
                owner.clone(),
                template.replace(id, "817af800-0000-4000-8000-000000000096"),
                false,
            ),
        ] {
            let (mut comparer, root) = comparer(
                &[(owner_path, owner.as_bytes()), (path, template.as_bytes())],
                &[],
            );
            let manifest = crate::source::scan_sources(&root).unwrap();
            let census = Census::new(
                &root,
                &[&root.join(owner_path), &root.join(path)],
                &manifest,
            )
            .unwrap();
            comparer.capture_descriptors = census.target_paths();
            produce(&comparer, owner_path, old_owner.as_bytes());
            produce(&comparer, path, old_template.as_bytes());
            produce(&comparer, body, b"template text");
            let compared = comparer.finish().unwrap();
            let removed = census
                .removed_resource_rows(
                    &root,
                    &compared.differences,
                    &compared.target_descriptors,
                    |path| Ok(fs::read(path)?),
                )
                .unwrap();
            if allowed {
                assert_eq!(removed.len(), 1);
                let row = &removed[&format!("{id}.0")];
                assert_eq!(row.family, ResourceFamily::OwnedTemplate);
                assert_eq!(row.descriptor, id);
                assert_eq!(row.owner, owner_id);
                let plan = super::super::override_stage::Plan {
                    removed_resource_bodies: removed,
                    ..Default::default()
                };
                let versions = vec![owner_id.to_owned(), id.to_owned(), format!("{id}.0")];
                assert_eq!(
                    super::super::override_stage::removal(&versions, &plan, Vec::new())
                        .unwrap()
                        .object_rows,
                    [format!("{id}.0")]
                );
                assert!(
                    super::super::override_stage::removal(&versions[1..], &plan, Vec::new())
                        .is_err()
                );
            } else {
                assert!(removed.is_empty());
            }
        }
    }

    #[test]
    fn retained_rights_omission_captures_actual_prior_role_descriptor() {
        const ROLE: &str = "Roles/Retained.xml";
        const BODY: &str = "Roles/Retained/Ext/Rights.xml";
        let owner = "817af800-0000-4000-8000-000000000081";
        let source = format!(
            r#"<MetaDataObject version="2.21"><Role uuid="{owner}"><Properties><Name>Retained</Name></Properties></Role></MetaDataObject>"#
        );
        for actual in [
            source.clone(),
            source.replace(owner, "817af800-0000-4000-8000-000000000082"),
        ] {
            let (mut comparer, root) = comparer(&[(ROLE, source.as_bytes())], &[]);
            let manifest = crate::source::scan_sources(&root).unwrap();
            let descriptor = root.join(ROLE);
            let census =
                super::super::retained_form_omission::Census::new(&root, &[&descriptor], &manifest)
                    .unwrap();
            comparer.capture_descriptors = census.target_paths();
            produce(&comparer, ROLE, actual.as_bytes());
            produce(&comparer, BODY, b"<Rights/>");
            let compared = comparer.finish().unwrap();
            assert_eq!(
                compared.target_descriptors[&ROLE.to_lowercase()],
                DescriptorIdentity::read(actual.as_bytes()).unwrap()
            );
            assert_eq!(
                compared
                    .differences
                    .iter()
                    .filter(|entry| entry.difference == Difference::OnlyInState)
                    .map(|entry| entry.path.as_str())
                    .collect::<Vec<_>>(),
                [BODY]
            );
            let removed = census
                .removed_role_rows(
                    &root,
                    &compared.differences,
                    &compared.target_descriptors,
                    |path| Ok(fs::read(path)?),
                )
                .unwrap();
            let expected = if actual == source {
                BTreeMap::from([(format!("{owner}.0"), owner.into())])
            } else {
                BTreeMap::new()
            };
            assert_eq!(removed, expected);
        }
    }

    #[test]
    fn retained_schedule_omission_captures_actual_prior_job_descriptor() {
        const JOB: &str = "ScheduledJobs/Retained.xml";
        const BODY: &str = "ScheduledJobs/Retained/Ext/Schedule.xml";
        let owner = "817af800-0000-4000-8000-000000000071";
        let source = format!(
            r#"<MetaDataObject version="2.21"><ScheduledJob uuid="{owner}"><Properties><Name>Retained</Name></Properties></ScheduledJob></MetaDataObject>"#
        );
        for actual in [
            source.clone(),
            source.replace(owner, "817af800-0000-4000-8000-000000000072"),
        ] {
            let (mut comparer, root) = comparer(&[(JOB, source.as_bytes())], &[]);
            let manifest = crate::source::scan_sources(&root).unwrap();
            let descriptor = root.join(JOB);
            let census =
                super::super::retained_form_omission::Census::new(&root, &[&descriptor], &manifest)
                    .unwrap();
            comparer.capture_descriptors = census.target_paths();
            produce(&comparer, JOB, actual.as_bytes());
            produce(&comparer, BODY, b"<JobSchedule/>");
            let compared = comparer.finish().unwrap();
            assert_eq!(
                compared.target_descriptors[&JOB.to_lowercase()],
                DescriptorIdentity::read(actual.as_bytes()).unwrap()
            );
            assert_eq!(
                compared
                    .differences
                    .iter()
                    .filter(|entry| entry.difference == Difference::OnlyInState)
                    .map(|entry| entry.path.as_str())
                    .collect::<Vec<_>>(),
                [BODY]
            );
            let removed = census
                .removed_schedule_rows(
                    &root,
                    &compared.differences,
                    &compared.target_descriptors,
                    |path| Ok(fs::read(path)?),
                )
                .unwrap();
            let expected = if actual == source {
                BTreeMap::from([(format!("{owner}.0"), owner.into())])
            } else {
                BTreeMap::new()
            };
            assert_eq!(removed, expected);
        }
    }

    #[test]
    fn functional_option_legacy_root_reference_requires_exact_hashed_configuration_name() {
        const PATH: &str = "FunctionalOptions/CovRootReference.xml";
        for (dialect, name) in [("2.20", "Конфигурация"), ("2.21", "Configuration")] {
            let configuration = format!(
                r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="{dialect}"><Configuration uuid="11111111-1111-4111-8111-111111111111"><Properties><Name>{name}</Name></Properties></Configuration></MetaDataObject>"#
            );
            let source = format!(
                r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="{dialect}"><FunctionalOption uuid="22222222-2222-4222-8222-222222222222"><Properties><Name>CovRootReference</Name><Synonym/><Comment/><Location>Constant.CovFlag</Location><PrivilegedGetMode>true</PrivilegedGetMode><Content><xr:Object>Configuration</xr:Object><xr:Object>Constant.CovFlag</xr:Object></Content></Properties></FunctionalOption></MetaDataObject>"#
            );
            let canonical = source.replace(
                "<xr:Object>Configuration</xr:Object>",
                &format!("<xr:Object>Configuration.{name}</xr:Object>"),
            );
            assert!(compare_content(PATH, canonical.as_bytes(), source.as_bytes()).is_some());
            let all = [
                ("Configuration.xml", configuration.as_bytes()),
                (PATH, source.as_bytes()),
            ];
            let (verified, _root) = comparer(&all, &[]);
            produce(&verified, "Configuration.xml", configuration.as_bytes());
            produce(&verified, PATH, canonical.as_bytes());
            assert!(verified.finish().unwrap().differences.is_empty());
            for bad in [
                source.clone(),
                canonical.replace(&format!("Configuration.{name}"), "Configuration.WrongRoot"),
            ] {
                let (refused, _root) = comparer(&all, &[]);
                produce(&refused, "Configuration.xml", configuration.as_bytes());
                produce(&refused, PATH, bad.as_bytes());
                assert_eq!(refused.finish().unwrap().differences.len(), 1);
            }
            let (unbound, _root) = comparer(&[(PATH, source.as_bytes())], &[]);
            produce(&unbound, PATH, canonical.as_bytes());
            assert_eq!(unbound.finish().unwrap().differences.len(), 1);
            let (drifted, scratch) = comparer(&all, &[]);
            produce(&drifted, "Configuration.xml", configuration.as_bytes());
            fs::write(
                scratch.join("Configuration.xml"),
                configuration.replace(&format!("<Name>{name}</Name>"), "<Name>WrongRoot</Name>"),
            )
            .unwrap();
            produce(&drifted, PATH, canonical.as_bytes());
            assert_eq!(drifted.finish().unwrap().differences.len(), 1);
        }
    }

    #[test]
    fn native_role_dependency_uses_only_bound_source_metadata() {
        const PATH: &str = "Roles/CovObjectRights/Ext/Rights.xml";
        for (profile, dialect, empty) in [
            ("8.3.27.2214", "2.20", "empty-xml-8.3.27"),
            ("8.5.1.1529", "2.21", "empty-xml-8.5.1"),
        ] {
            let fixture =
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
            let configuration = fs::read_to_string(
                fixture
                    .join("file-infobase")
                    .join(empty)
                    .join("Configuration.xml"),
            )
            .unwrap()
            .replace(
                "</ChildObjects>",
                "<Catalog>CovOwnedUnits</Catalog><Catalog>CovOwnedProducts</Catalog><Role>CovObjectRights</Role></ChildObjects>",
            );
            let source_root =
                fixture.join(format!("1c-fixtures/coverage/{profile}/combined/native"));
            let catalog = fs::read(source_root.join("Catalogs/CovOwnedProducts.xml")).unwrap();
            let units = fs::read(source_root.join("Catalogs/CovOwnedUnits.xml")).unwrap();
            let role = fs::read(source_root.join("Roles/CovObjectRights.xml")).unwrap();
            let envelope = |objects: &str| {
                format!(
                    r#"<?xml version="1.0" encoding="UTF-8"?><Rights xmlns="http://v8.1c.ru/8.2/roles" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:type="Rights" version="{dialect}"><setForNewObjects>false</setForNewObjects><setForAttributesByDefault>true</setForAttributesByDefault><independentRightsOfChildObjects>false</independentRightsOfChildObjects>{objects}</Rights>"#
                )
            };
            let original = envelope(
                "<object><name>Catalog.CovOwnedProducts.StandardAttribute.Ref</name><right><name>View</name><value>false</value></right></object><object><name>Catalog.CovOwnedProducts.Attribute.UnitOfMeasure</name><right><name>View</name><value>false</value></right></object>",
            );
            let canonical = envelope(
                "\n<object><name>Catalog.CovOwnedProducts.Attribute.UnitOfMeasure</name><right><name>View</name><value>false</value></right><right><name>Edit</name><value>false</value></right></object>\n<object><name>Catalog.CovOwnedProducts.StandardAttribute.Ref</name><right><name>View</name><value>false</value></right><right><name>Edit</name><value>false</value></right></object>",
            );
            let all = [
                ("Configuration.xml", configuration.as_bytes()),
                ("Catalogs/CovOwnedProducts.xml", catalog.as_slice()),
                ("Catalogs/CovOwnedUnits.xml", units.as_slice()),
                ("Roles/CovObjectRights.xml", role.as_slice()),
                (PATH, original.as_bytes()),
            ];
            assert!(
                compare_content(PATH, canonical.as_bytes(), original.as_bytes()).is_some(),
                "the generic pre-fix comparator must reject the native Role projection"
            );
            let (verified, _root) = comparer(&all, &[]);
            for (path, bytes) in all.iter().take(all.len() - 1) {
                produce(&verified, path, bytes);
            }
            produce(&verified, PATH, canonical.as_bytes());
            let differences = verified.finish().unwrap().differences;
            assert!(
                differences.is_empty(),
                "{profile}: native dependent denial/order differs from original source: {differences:#?}"
            );
            for bad in [
                original.clone(),
                canonical.replace(
                    "<name>Edit</name><value>false",
                    "<name>Edit</name><value>true",
                ),
                canonical.replace("<name>Edit", "<name extra=\"1\">Edit"),
            ] {
                let (refused, _root) = comparer(&all, &[]);
                for (path, bytes) in all.iter().take(all.len() - 1) {
                    produce(&refused, path, bytes);
                }
                produce(&refused, PATH, bad.as_bytes());
                assert_eq!(
                    refused.finish().unwrap().differences.len(),
                    1,
                    "{profile}: missing/changed native denial admitted"
                );
            }
            let (unbound, _root) = comparer(&[(PATH, original.as_bytes())], &[]);
            produce(&unbound, PATH, canonical.as_bytes());
            assert_eq!(
                unbound.finish().unwrap().differences.len(),
                1,
                "unbound root admitted"
            );

            for drift_path in [
                "Configuration.xml",
                "Catalogs/CovOwnedProducts.xml",
                "Roles/CovObjectRights.xml",
            ] {
                let (drifted, scratch) = comparer(&all, &[]);
                for (path, bytes) in all.iter().take(all.len() - 1) {
                    produce(&drifted, path, bytes);
                }
                let mut changed = fs::read(scratch.join(drift_path)).unwrap();
                changed.extend_from_slice(b"\r\n");
                fs::write(scratch.join(drift_path), changed).unwrap();
                produce(&drifted, PATH, canonical.as_bytes());
                assert_eq!(
                    drifted.finish().unwrap().differences.len(),
                    1,
                    "context drift at {drift_path} admitted"
                );
            }
        }
    }

    #[test]
    fn native_role_default_projection_requires_bound_top_level_target() {
        const PATH: &str = "Roles/CovObjectRights/Ext/Rights.xml";
        const CATALOG: &str = "Catalogs/CovRightsCatalog.xml";
        for profile in ["8.3.27.2214", "8.5.1.1150"] {
            let fixture = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
                "tests/fixtures/1c-fixtures/coverage/{profile}/corpus-role-object-rights/native"
            ));
            let configuration = fs::read(fixture.join("Configuration.xml")).unwrap();
            let catalog = fs::read(fixture.join(CATALOG)).unwrap();
            let role = fs::read(fixture.join("Roles/CovObjectRights.xml")).unwrap();
            let rights = fs::read_to_string(fixture.join(PATH)).unwrap();
            let original = rights.replace(
                "<setForNewObjects>false</setForNewObjects>",
                "<setForNewObjects>true</setForNewObjects>",
            );
            assert_ne!(original, rights);
            let (prefix, _) = original.split_once("\t<object>").unwrap();
            let canonical = format!("{prefix}</Rights>");
            let all = [
                ("Configuration.xml", configuration.as_slice()),
                ("Roles/CovObjectRights.xml", role.as_slice()),
                (CATALOG, catalog.as_slice()),
                (PATH, original.as_bytes()),
            ];
            let (verified, _root) = comparer(&all, &[]);
            for (path, bytes) in &all[..3] {
                produce(&verified, path, bytes);
            }
            produce(&verified, PATH, canonical.as_bytes());
            assert!(
                verified.finish().unwrap().differences.is_empty(),
                "{profile}: bound default-equal grant projection refused"
            );

            let missing = [all[0], all[1], all[3]];
            let (unbound, _root) = comparer(&missing, &[]);
            for (path, bytes) in &missing[..2] {
                produce(&unbound, path, bytes);
            }
            produce(&unbound, PATH, canonical.as_bytes());
            assert_eq!(unbound.finish().unwrap().differences.len(), 1);

            for drift_path in ["Configuration.xml", CATALOG] {
                let (drifted, scratch) = comparer(&all, &[]);
                for (path, bytes) in &all[..3] {
                    produce(&drifted, path, bytes);
                }
                let mut changed = fs::read(scratch.join(drift_path)).unwrap();
                changed.extend_from_slice(b"\r\n");
                fs::write(scratch.join(drift_path), changed).unwrap();
                produce(&drifted, PATH, canonical.as_bytes());
                assert_eq!(
                    drifted.finish().unwrap().differences.len(),
                    1,
                    "{profile}: source drift at {drift_path} admitted"
                );
            }
        }
    }

    #[test]
    fn external_table_canonicalization_is_bound_to_its_key_cardinality() {
        let path = "ExternalDataSources/Fixture/Tables/Entry.xml";
        let source = r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.20"><Table><Properties><Name>Entry</Name><TableDataType>ObjectData</TableDataType><KeyFields><xr:Field>ExternalDataSource.Fixture.Table.Entry.Field.A</xr:Field><xr:Field>ExternalDataSource.Fixture.Table.Entry.Field.B</xr:Field></KeyFields></Properties></Table></MetaDataObject>"#;
        let canonical = source.replace(
            "<TableDataType>ObjectData</TableDataType>",
            "<TableDataType>NonobjectData</TableDataType>",
        );
        let (verified, _root) = comparer(&[(path, source.as_bytes())], &[]);
        produce(&verified, path, canonical.as_bytes());
        assert!(verified.finish().unwrap().differences.is_empty());
        for actual in [source.to_owned(), canonical.replace(".Field.B", ".Field.C")] {
            let (refused, _root) = comparer(&[(path, source.as_bytes())], &[]);
            produce(&refused, path, actual.as_bytes());
            assert_eq!(refused.finish().unwrap().differences.len(), 1);
        }
        let single = source.replace(
            "<xr:Field>ExternalDataSource.Fixture.Table.Entry.Field.B</xr:Field>",
            "",
        );
        let (refused, _root) = comparer(&[(path, single.as_bytes())], &[]);
        produce(
            &refused,
            path,
            single.replace("ObjectData", "NonobjectData").as_bytes(),
        );
        assert_eq!(refused.finish().unwrap().differences.len(), 1);
        let wrong_path = "Catalogs/Entry.xml";
        let (refused, _root) = comparer(&[(wrong_path, source.as_bytes())], &[]);
        produce(&refused, wrong_path, canonical.as_bytes());
        assert_eq!(refused.finish().unwrap().differences.len(), 1);
    }

    #[test]
    fn dcs_canonicalization_uses_hashed_source_script_variant_only() {
        let configuration = br#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20"><Configuration><Properties><ScriptVariant>Russian</ScriptVariant></Properties></Configuration></MetaDataObject>"#;
        let source = r#"<DataCompositionSchema xmlns="http://v8.1c.ru/8.1/data-composition-system/schema" xmlns:dcscor="http://v8.1c.ru/8.1/data-composition-system/core" xmlns:dcsset="http://v8.1c.ru/8.1/data-composition-system/settings"><dcsset:outputParameters><dcscor:item><dcscor:parameter>Title</dcscor:parameter><dcscor:value>Title</dcscor:value></dcscor:item></dcsset:outputParameters><dcsset:dataParameters><dcscor:item><dcscor:parameter>Title</dcscor:parameter></dcscor:item></dcsset:dataParameters></DataCompositionSchema>"#;
        let canonical = source.replacen(
            "<dcscor:parameter>Title</dcscor:parameter>",
            "<dcscor:parameter>Заголовок</dcscor:parameter>",
            1,
        );
        let path = "CommonTemplates/Fixture/Ext/Template.xml";
        let (verified, _root) = comparer(
            &[
                ("Configuration.xml", configuration),
                (path, source.as_bytes()),
            ],
            &[],
        );
        produce(&verified, "Configuration.xml", configuration);
        produce(&verified, path, canonical.as_bytes());
        assert!(verified.finish().unwrap().differences.is_empty());

        // Changing the standard's value or a user data parameter is not a
        // spelling change. An incorrect actual export must not pass.
        for actual in [
            source.to_owned(),
            canonical.replace(
                "<dcscor:value>Title</dcscor:value>",
                "<dcscor:value>Wrong</dcscor:value>",
            ),
            canonical.replace(
                "<dcscor:parameter>Title</dcscor:parameter>",
                "<dcscor:parameter>Заголовок</dcscor:parameter>",
            ),
        ] {
            let (refused, _root) = comparer(
                &[
                    ("Configuration.xml", configuration),
                    (path, source.as_bytes()),
                ],
                &[],
            );
            produce(&refused, "Configuration.xml", configuration);
            produce(&refused, path, actual.as_bytes());
            assert_eq!(refused.finish().unwrap().differences.len(), 1);
        }
        let (unbound, _root) = comparer(
            &[
                ("Configuration.xml", configuration),
                (path, source.as_bytes()),
            ],
            &["CommonTemplates/Fixture"],
        );
        produce(&unbound, path, canonical.as_bytes());
        assert_eq!(
            unbound.finish().unwrap().differences.len(),
            1,
            "uncaptured script variant cannot authorize a rewrite"
        );
    }

    #[test]
    fn the_comparer_sorts_out_identical_changed_missing_and_extra_files() {
        let (comparer, _root) = comparer(
            &[
                ("Configuration.xml", b"<a/>"),
                ("Catalogs/A.xml", b"<a><x>1</x></a>"),
                ("Catalogs/B.xml", b"<b/>"),
                ("Catalogs/Gone.xml", b"<gone/>"),
                ("ConfigDumpInfo.xml", b"<ids old/>"),
                ("README.md", b"not part of the configuration"),
            ],
            &[],
        );
        produce(&comparer, "Configuration.xml", b"<a/>");
        produce(&comparer, "Catalogs/A.xml", b"<a><x>2</x></a>");
        produce(&comparer, "Catalogs/B.xml", b"<b/>");
        produce(&comparer, "Catalogs/New.xml", b"<new/>");
        produce(&comparer, "ConfigDumpInfo.xml", b"<ids new/>");
        let result = comparer.finish().unwrap();
        assert_eq!(result.compared, 4);
        assert_eq!(result.identical, 2);
        let listed = result
            .differences
            .iter()
            .map(|difference| {
                let what = match &difference.difference {
                    Difference::Changed { .. } => "changed",
                    Difference::OnlyInState => "only in state",
                    Difference::OnlyInTree => "only in tree",
                };
                format!("{} {}", what, difference.path)
            })
            .collect::<Vec<_>>();
        assert_eq!(
            listed,
            [
                "changed Catalogs/A.xml",
                "only in tree Catalogs/Gone.xml",
                "only in state Catalogs/New.xml",
            ]
        );
    }

    #[test]
    fn a_file_without_a_known_hash_is_read_and_compared() {
        let (_, root) = comparer(
            &[
                ("Catalogs/A.xml", b"<a><x>1</x></a>"),
                ("Catalogs/B.xml", b"<b/>"),
            ],
            &[],
        );
        // The stage only listed the tree: no hashes.
        let listed = ["Catalogs/A.xml", "Catalogs/B.xml"]
            .iter()
            .map(|relative| (relative.to_string(), None))
            .collect();
        let comparer = TreeComparer::new(&root.join("virtual"), &root, listed, &[]);
        produce(&comparer, "Catalogs/A.xml", b"<a><x>2</x></a>");
        produce(&comparer, "Catalogs/B.xml", b"<b/>");
        let result = comparer.finish().unwrap();
        assert_eq!(result.compared, 2);
        assert_eq!(result.identical, 1);
        assert_eq!(result.differences.len(), 1);
        assert_eq!(result.differences[0].path, "Catalogs/A.xml");
    }

    #[test]
    fn a_walked_tree_is_hashed_beside_the_export_and_compared() {
        let (_, root) = comparer(
            &[
                ("Configuration.xml", b"<a/>"),
                ("Catalogs/A.xml", b"<a><x>1</x></a>"),
                ("Catalogs/Gone.xml", b"<gone/>"),
                ("README.md", b"not part of the configuration"),
            ],
            &[],
        );
        let walked = source_listing::walk(&root);
        let comparer = TreeComparer::hashing(&root.join("virtual"), &root, walked.files, &[]);
        produce(&comparer, "Configuration.xml", b"<a/>");
        produce(&comparer, "Catalogs/A.xml", b"<a><x>2</x></a>");
        let result = comparer.finish().unwrap();
        assert_eq!(result.compared, 2);
        assert_eq!(result.identical, 1);
        let listed = result
            .differences
            .iter()
            .map(|difference| difference.path.as_str())
            .collect::<Vec<_>>();
        // The readme is not a file of the configuration, the missing one is.
        assert_eq!(listed, ["Catalogs/A.xml", "Catalogs/Gone.xml"]);
    }

    #[test]
    fn the_folders_of_all_admitted_root_kinds_are_configuration_files_too() {
        // PaletteColors is a top-level folder of a 2.21 tree; a base-free stage lists the walk of the
        // tree, and a folder the listing does not know left the export's files "in the database".
        let files: &[(&str, &[u8])] = &[
            ("Configuration.xml", b"<a/>"),
            ("PaletteColors/ВниманиеБИПЦветФона.xml", b"<p1/>"),
            ("PaletteColors/НеверноеЗначениеЦветФона.xml", b"<p2/>"),
            ("ExternalDataSources/Source.xml", b"<s/>"),
            ("Bots/Bot.xml", b"<b/>"),
            ("IntegrationServices/Service.xml", b"<i/>"),
            ("Interfaces/OwnInterface.xml", b"<interface/>"),
        ];
        let (_, root) = comparer(files, &[]);
        let walked = source_listing::walk(&root);
        let comparer = TreeComparer::hashing(&root.join("virtual"), &root, walked.files, &[]);
        for (relative, bytes) in files {
            produce(&comparer, relative, bytes);
        }
        let result = comparer.finish().unwrap();
        assert_eq!(result.compared, 7);
        assert_eq!(result.identical, 7);
        assert!(result.differences.is_empty(), "{:?}", result.differences);
    }

    #[test]
    fn new_root_kinds_cannot_bypass_the_guard_when_missing_or_changed() {
        for folder in [
            "Interfaces",
            "PaletteColors",
            "Bots",
            "IntegrationServices",
            "ExternalDataSources",
        ] {
            let changed = format!("{folder}/Changed.xml");
            let missing = format!("{folder}/Missing.xml");
            let extra = format!("{folder}/Extra.xml");
            let (_, root) = comparer(&[(&changed, b"<old/>"), (&missing, b"<missing/>")], &[]);
            let walked = source_listing::walk(&root);
            let comparer = TreeComparer::hashing(&root.join("virtual"), &root, walked.files, &[]);
            produce(&comparer, &changed, b"<new/>");
            produce(&comparer, &extra, b"<extra/>");
            let result = comparer.finish().unwrap();
            assert_eq!(result.compared, 2, "{folder}");
            assert_eq!(result.identical, 0, "{folder}");
            assert_eq!(result.differences.len(), 3, "{folder}");
            assert!(
                result.differences.iter().any(
                    |d| d.path == changed && matches!(d.difference, Difference::Changed { .. })
                ),
                "{folder}"
            );
            assert!(
                result
                    .differences
                    .iter()
                    .any(|d| d.path == missing && matches!(d.difference, Difference::OnlyInTree)),
                "{folder}"
            );
            assert!(
                result
                    .differences
                    .iter()
                    .any(|d| d.path == extra && matches!(d.difference, Difference::OnlyInState)),
                "{folder}"
            );
        }
    }

    #[test]
    fn a_path_prefix_limits_the_comparison() {
        let (comparer, _root) = comparer(
            &[
                ("Catalogs/A.xml", b"<a/>"),
                ("Catalogs/A/Ext/ObjectModule.bsl", b"old"),
                ("Documents/D.xml", b"<d/>"),
            ],
            &["Catalogs/A"],
        );
        produce(&comparer, "Catalogs/A.xml", b"<a/>");
        produce(&comparer, "Catalogs/A/Ext/ObjectModule.bsl", b"new");
        // Outside the prefix: neither compared nor missed.
        produce(&comparer, "Documents/D.xml", b"<other/>");
        let result = comparer.finish().unwrap();
        assert_eq!(result.compared, 2);
        assert_eq!(result.differences.len(), 1);
        assert_eq!(
            result.differences[0].path,
            "Catalogs/A/Ext/ObjectModule.bsl"
        );
    }

    #[test]
    fn the_refusal_lists_the_files_and_says_what_to_do() {
        let differences = vec![
            FileDifference {
                path: "Catalogs/A.xml".to_string(),
                difference: Difference::Changed {
                    leaves: vec![
                        "Root/Version: в дереве «2», в собранной конфигурации «1»".to_string(),
                    ],
                },
            },
            FileDifference {
                path: "Catalogs/Gone.xml".to_string(),
                difference: Difference::OnlyInState,
            },
        ];
        let text = refusal_text(StageKind::Patch, Path::new("C:\\tree"), &differences, 100);
        let lines = text.lines().collect::<Vec<_>>();
        assert!(lines[0].starts_with("Загрузка отменена:"), "{text}");
        assert!(
            lines[0].contains("файлов с расхождениями: 2 из 100"),
            "{text}"
        );
        assert!(
            lines[0].ends_with("В ConfigSave ничего не записано."),
            "{text}"
        );
        assert!(
            lines[1].starts_with("  Catalogs/A.xml: Root/Version"),
            "{text}"
        );
        assert!(
            lines[2].starts_with("  Catalogs/Gone.xml: файла нет в дереве"),
            "{text}"
        );
        assert!(text.contains("штатным ibcmd"), "{text}");
        assert!(text.contains("--no-verify"), "{text}");
    }

    #[test]
    fn a_long_list_of_files_is_cut() {
        let differences = (0..LISTED_FILES + 7)
            .map(|index| FileDifference {
                path: format!("Catalogs/C{index:03}.xml"),
                difference: Difference::OnlyInTree,
            })
            .collect::<Vec<_>>();
        let text = refusal_text(StageKind::Patch, Path::new("t"), &differences, 1000);
        assert!(text.contains("  Catalogs/C024.xml"), "{text}");
        assert!(!text.contains("Catalogs/C025.xml"), "{text}");
        assert!(text.contains("... и ещё файлов: 7"), "{text}");
    }

    // -----------------------------------------------------------------
    // The guard end to end on a small native configuration of the repository's
    // evidence (two catalogs with forms and modules, a report with a schema):
    // the rows its base-free stage builds are exported by the model into the
    // comparer, with and without changes the stage does not carry.

    use std::collections::BTreeMap;

    use super::super::empty_stage::prepare_empty_stage;

    fn scratch(label: &str) -> crate::test_scratch::TestScratch {
        let path = std::env::temp_dir().join(format!(
            "ibcmd-rs-stage-guard-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        fs::create_dir_all(&path).unwrap();
        crate::test_scratch::TestScratch::adopt(path)
    }

    fn fixture() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/native-evidence/8.3.27.2214/form-usual-group-options/seed-plain")
    }

    /// The object module of a catalog of the fixture.
    const MODULE: &str = "Catalogs/CorpusList/Ext/ObjectModule.bsl";

    fn at(root: &Path, relative: &str) -> PathBuf {
        relative
            .split('/')
            .fold(root.to_path_buf(), |path, part| path.join(part))
    }

    fn copy_tree(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy_tree(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), target).unwrap();
            }
        }
    }

    /// The rows the base-free stage of a tree builds: file name -> stored bytes.
    fn stage_rows(tree: &Path) -> BTreeMap<String, Vec<u8>> {
        let stage = prepare_empty_stage(tree, Some("2.20")).unwrap();
        let failures = stage.failures().collect::<Vec<_>>();
        assert!(failures.is_empty(), "{failures:#?}");
        stage
            .rows()
            .map(|row| (row.file_name.clone(), row.blob.clone()))
            .collect()
    }

    fn staged(rows: &BTreeMap<String, Vec<u8>>) -> Vec<StagedRow<'_>> {
        rows.iter()
            .map(|(file_name, bytes)| StagedRow { file_name, bytes })
            .collect()
    }

    /// Writes the files the export hands it into a folder: the platform's
    /// export of the staged state, as a tree to compare with.
    struct WriteTo {
        output_root: PathBuf,
        folder: PathBuf,
    }

    impl FileSink for WriteTo {
        fn accept(&self, path: &Path, bytes: &[u8]) -> Result<()> {
            let target = self.folder.join(path.strip_prefix(&self.output_root)?);
            fs::create_dir_all(target.parent().unwrap())?;
            fs::write(target, bytes)?;
            Ok(())
        }
    }

    /// The tree the model exports for `rows` alone.
    fn exported_tree(rows: &BTreeMap<String, Vec<u8>>, folder: &Path) {
        let output_root = std::env::temp_dir().join("ibcmd-rs-verified-state");
        let sink = Arc::new(WriteTo {
            output_root: output_root.clone(),
            folder: folder.to_path_buf(),
        });
        export_staged_state(
            StateBase::Nothing,
            &staged(rows),
            &[],
            InfobaseConfigSourceVersion::V2_20,
            &output_root,
            sink,
        )
        .unwrap();
    }

    fn request(tree: &Path, kind: StageKind) -> GuardRequest<'_> {
        GuardRequest {
            kind,
            source_root: tree,
            tree: TreeFiles::Unlisted,
            removed: &[],
            path_prefix: &[],
            source_version: Some(InfobaseConfigSourceVersion::V2_20),
        }
    }

    fn refusal(result: Result<StageVerification>) -> String {
        let error = result.expect_err("the stage should be refused");
        error
            .downcast_ref::<StageRefused>()
            .unwrap_or_else(|| panic!("not a refusal: {error:#}"))
            .to_string()
    }

    fn a_stage_that_exports_back_to_its_tree_passes() {
        let work = scratch("passes");
        let rows = stage_rows(&fixture());
        let tree = work.join("tree");
        exported_tree(&rows, &tree);
        assert!(tree.join("Configuration.xml").is_file());
        assert!(at(&tree, MODULE).is_file());
        let checked = verify_staged_state(
            &request(&tree, StageKind::BaseFree),
            StateBase::Nothing,
            &staged(&rows),
        )
        .unwrap();
        assert!(checked.checked_files >= 15, "{checked:?}");
        assert_eq!(checked.checked_files, checked.identical_files);
        assert_eq!(checked.state_rows, rows.len());
    }

    fn a_change_the_stage_does_not_carry_is_refused_and_named() {
        let work = scratch("lost");
        let rows = stage_rows(&fixture());
        let tree = work.join("tree");
        exported_tree(&rows, &tree);
        // The tree changes a property of the configuration and a module; the
        // stage still holds the old rows (a patch stage that left both out).
        let configuration = tree.join("Configuration.xml");
        let text = fs::read_to_string(&configuration).unwrap();
        assert!(text.contains("<Comment/>"));
        fs::write(
            &configuration,
            text.replacen("<Comment/>", "<Comment>A changed comment</Comment>", 1),
        )
        .unwrap();
        let module = at(&tree, MODULE);
        let mut source = fs::read_to_string(&module).unwrap();
        source.push_str("\r\n// added\r\n");
        fs::write(&module, source).unwrap();

        let message = refusal(verify_staged_state(
            &request(&tree, StageKind::Patch),
            StateBase::Nothing,
            &staged(&rows),
        ));
        assert!(message.starts_with("Загрузка отменена:"), "{message}");
        assert!(message.contains("файлов с расхождениями: 2"), "{message}");
        assert!(message.contains("  Configuration.xml:"), "{message}");
        assert!(message.contains("A changed comment"), "{message}");
        assert!(
            message.contains("  Catalogs/CorpusList/Ext/ObjectModule.bsl: строка"),
            "{message}"
        );
        assert!(
            message.contains("В ConfigSave ничего не записано."),
            "{message}"
        );
    }

    fn a_change_the_stage_carries_passes() {
        let work = scratch("carried");
        // The database holds the fixture; the tree changes a module and the
        // stage stages the rows rebuilt from the changed tree.
        let stored = stage_rows(&fixture());
        let stored_folder = work.join("stored");
        fs::create_dir_all(&stored_folder).unwrap();
        for (file_name, bytes) in &stored {
            fs::write(stored_folder.join(format!("{file_name}__part0.bin")), bytes).unwrap();
        }
        let changed = work.join("changed");
        copy_tree(&fixture(), &changed);
        fs::write(
            at(&changed, MODULE),
            "Procedure Changed() Export\r\n\tReturn;\r\nEndProcedure",
        )
        .unwrap();
        let rebuilt = stage_rows(&changed);
        let only_changed = rebuilt
            .iter()
            .filter(|(name, bytes)| stored.get(*name) != Some(bytes))
            .map(|(name, bytes)| (name.clone(), bytes.clone()))
            .collect::<BTreeMap<_, _>>();
        assert!(!only_changed.is_empty(), "the module edit changes a row");
        assert!(only_changed.len() < rebuilt.len() / 2, "and only a few");

        let tree = work.join("tree");
        exported_tree(&rebuilt, &tree);
        // With the changed rows staged over the stored ones the state is the
        // changed tree.
        verify_staged_state(
            &request(&tree, StageKind::Patch),
            StateBase::Folder(&stored_folder),
            &staged(&only_changed),
        )
        .unwrap();
        // Without them the stored module shows.
        let message = refusal(verify_staged_state(
            &request(&tree, StageKind::Patch),
            StateBase::Folder(&stored_folder),
            &[],
        ));
        assert!(message.contains("ObjectModule.bsl"), "{message}");
    }

    fn files_only_one_side_has_are_refused() {
        let work = scratch("sides");
        let rows = stage_rows(&fixture());
        let tree = work.join("tree");
        exported_tree(&rows, &tree);
        // A file the state lacks (a new object the stage does not carry) and a
        // file only the state has (an object the tree dropped).
        fs::write(at(&tree, "Catalogs/Extra.xml"), "<MetaDataObject/>").unwrap();
        fs::remove_file(at(&tree, "Languages/Русский.xml")).unwrap();
        let message = refusal(verify_staged_state(
            &request(&tree, StageKind::Patch),
            StateBase::Nothing,
            &staged(&rows),
        ));
        assert!(
            message.contains(
                "  Catalogs/Extra.xml: файл есть в дереве, но в собранной конфигурации его нет"
            ),
            "{message}"
        );
        assert!(
            message.contains("  Languages/Русский.xml: файла нет в дереве, а в базе он остался бы"),
            "{message}"
        );
    }

    fn a_tree_that_only_formats_differently_passes() {
        let work = scratch("format");
        let rows = stage_rows(&fixture());
        let tree = work.join("tree");
        exported_tree(&rows, &tree);
        // Line ends, indentation and the byte order mark are the tree's own.
        for relative in ["Configuration.xml", "Catalogs/CorpusList.xml"] {
            let path = at(&tree, relative);
            let text = fs::read_to_string(&path).unwrap();
            let text = text
                .trim_start_matches('\u{feff}')
                .replace("\r\n", "\n")
                .replace('\t', "  ");
            fs::write(&path, text).unwrap();
        }
        let module = at(&tree, MODULE);
        let text = fs::read_to_string(&module).unwrap();
        fs::write(
            &module,
            text.trim_start_matches('\u{feff}').replace("\r\n", "\n"),
        )
        .unwrap();
        verify_staged_state(
            &request(&tree, StageKind::Patch),
            StateBase::Nothing,
            &staged(&rows),
        )
        .unwrap();
    }

    /// The base-free stage switches process-wide writers into base-free mode
    /// and never back, which other tests of this binary would notice: the
    /// scenarios run in a process of their own.
    #[test]
    fn end_to_end_on_a_small_native_configuration() {
        const INNER: &str = "IBCMD_RS_STAGE_GUARD_E2E";
        if std::env::var_os(INNER).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "mssql::stage_guard::tests::end_to_end_on_a_small_native_configuration",
                    "--test-threads=1",
                    "--nocapture",
                ])
                .env(INNER, "1")
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }
        a_stage_that_exports_back_to_its_tree_passes();
        a_change_the_stage_does_not_carry_is_refused_and_named();
        a_change_the_stage_carries_passes();
        files_only_one_side_has_are_refused();
        a_tree_that_only_formats_differently_passes();
    }

    #[test]
    fn the_environment_overrides_the_command_line() {
        assert!(wanted_with(None, true));
        assert!(!wanted_with(None, false));
        assert!(!wanted_with(Some("0"), true));
        assert!(!wanted_with(Some(" off "), true));
        assert!(wanted_with(Some("1"), false));
        assert!(wanted_with(Some("on"), false));
        assert!(wanted_with(Some("perhaps"), true));
        assert!(!wanted_with(Some("perhaps"), false));
    }

    #[test]
    fn release_070_empty_synonym_languages_are_removed_in_every_position() {
        let good = "<v8:item><v8:lang>ru</v8:lang><v8:content>Good</v8:content></v8:item>";
        for empty_lang in ["<v8:lang/>", "<v8:lang></v8:lang>", "<v8:lang> </v8:lang>"] {
            let empty = format!("<v8:item>{empty_lang}<v8:content>Drop</v8:content></v8:item>");
            let wrap = |items: &str| {
                format!(
                    "<StandardTabularSections xmlns=\"http://v8.1c.ru/8.3/MDClasses\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\"><xr:StandardTabularSection name=\"ExtDimensionTypes\"><xr:Synonym>{items}</xr:Synonym></xr:StandardTabularSection></StandardTabularSections>"
                )
            };
            for items in [
                format!("{good}{empty}"),
                format!("{empty}{good}"),
                format!("{empty}{good}{empty}"),
            ] {
                let state = wrap(good);
                let tree = wrap(&items);
                assert_eq!(
                    compare_content(
                        "ChartsOfAccounts/Test.xml",
                        state.as_bytes(),
                        tree.as_bytes()
                    ),
                    None,
                    "{items}"
                );
            }
        }
    }

    #[test]
    fn review_strict_import_is_structural_and_preserves_unknown_data() {
        let path = "CommonForms/Test/Ext/Form.xml";
        let form = |body: &str| format!("<Form>{body}</Form>");
        let shadow = "<Field>~List.Owner~List.OwnerRu</Field>";
        let comment = form(&format!(
            "<Attributes><Attribute><UseAlways><!-- <Field>List.Owner</Field> -->\n{shadow}\n</UseAlways></Attribute></Attributes>"
        ));
        let lost = comment.replace(shadow, "");
        assert!(compare_content(path, lost.as_bytes(), comment.as_bytes()).is_some());
        let events = form(
            "<Events><Event name=\"OnChange\">First\n</Event><Event name=\"OnChange\">Second</Event></Events>",
        );
        let expected = form("<Events><Event name=\"OnChange\">Second</Event></Events>");
        assert_eq!(
            compare_content(path, expected.as_bytes(), events.as_bytes()),
            None
        );
        let button = form(
            "<Button name=\"B\" id=\"2\"><BackColor>auto</BackColor><ChildItems><InputField><BackColor>auto</BackColor></InputField></ChildItems></Button>",
        );
        let expected = button.replacen("<BackColor>auto</BackColor>", "", 1);
        assert_eq!(
            compare_content(path, expected.as_bytes(), button.as_bytes()),
            None
        );
        let refs = form(
            "<ReportResult xsi:type=\"xs:decimal\">17</ReportResult><Attributes><Attribute id=\"17\" name=\"Result\"/></Attributes>",
        );
        let expected = refs.replace(
            "<ReportResult xsi:type=\"xs:decimal\">17</ReportResult>",
            "<ReportResult>Result</ReportResult>",
        );
        assert_eq!(
            compare_content(path, expected.as_bytes(), refs.as_bytes()),
            None
        );
        let cmi = b"<CommandInterface><GroupsOrder><Group> 00000000-0000-0000-0000-000000000000 </Group><Group>NavigationPanelOrdinary</Group></GroupsOrder></CommandInterface>";
        let expected = b"<CommandInterface><GroupsOrder><Group>NavigationPanelOrdinary</Group></GroupsOrder></CommandInterface>";
        assert_eq!(compare_content("CommandInterface.xml", expected, cmi), None);
    }

    #[test]
    fn review_standard_synonyms_preserve_unknown_attributes_and_empty_shape() {
        let source = "<StandardTabularSections xmlns=\"http://v8.1c.ru/8.3/MDClasses\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\"><xr:StandardTabularSection><xr:Synonym><v8:item extra=\"keep\"><v8:lang/><v8:content>Drop</v8:content></v8:item></xr:Synonym></xr:StandardTabularSection></StandardTabularSections>";
        let normalized =
            normalize_native_import_tree_xml("ChartsOfAccounts/Test.xml", source.as_bytes());
        assert_eq!(normalized.as_ref(), source.as_bytes());
        let modeled = source.replace(" extra=\"keep\"", "");
        let expected = modeled.replace(
            "<xr:Synonym><v8:item><v8:lang/><v8:content>Drop</v8:content></v8:item></xr:Synonym>",
            "<xr:Synonym/>",
        );
        assert_eq!(
            compare_content(
                "ChartsOfAccounts/Test.xml",
                expected.as_bytes(),
                modeled.as_bytes()
            ),
            None
        );
    }

    #[test]
    fn normalizes_native_import_canonicalizations_for_strict_verify() {
        let cmi = br#"<CommandInterface><GroupsOrder><Group>00000000-0000-0000-0000-000000000000</Group><Group>NavigationPanelOrdinary</Group></GroupsOrder></CommandInterface>"#;
        let normalized_cmi = String::from_utf8(
            normalize_native_import_tree_xml("Subsystems/Test/Ext/CommandInterface.xml", cmi)
                .into_owned(),
        )
        .unwrap();
        assert!(!normalized_cmi.contains("00000000-0000-0000-0000-000000000000"));
        assert!(normalized_cmi.contains("NavigationPanelOrdinary"));

        let coa = br#"<StandardTabularSections xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:v8="http://v8.1c.ru/8.1/data/core"><xr:StandardTabularSection name="ExtDimensionTypes"><xr:Synonym><v8:item><v8:lang/><v8:content>Title</v8:content></v8:item></xr:Synonym></xr:StandardTabularSection></StandardTabularSections>"#;
        let normalized_coa = String::from_utf8(
            normalize_native_import_tree_xml("ChartsOfAccounts/Test.xml", coa).into_owned(),
        )
        .unwrap();
        assert!(!normalized_coa.contains("<v8:item>"));
        assert!(!normalized_coa.contains("<v8:lang/>"));

        let form = concat!(
            "<Form>\r\n<ChildItems>\r\n",
            "<InputField name=\"A\" id=\"1\">\r\n\t<Events>\r\n",
            "\t\t<Event name=\"OnChange\">First</Event>\r\n",
            "\t\t<Event name=\"OnChange\">Second</Event>\r\n",
            "\t</Events>\r\n</InputField>\r\n",
            "<Button name=\"B\" id=\"2\">\r\n\t<BackColor>auto</BackColor>\r\n</Button>\r\n",
            "</ChildItems>\r\n<Attributes>\r\n<Attribute name=\"List\" id=\"1\">\r\n\t<UseAlways>\r\n",
            "\t\t<Field>~List.DeletionMark~List.Mark</Field>\r\n",
            "\t\t<Field>List.DeletionMark</Field>\r\n",
            "\t\t<Field>~List.Owner~List.OwnerRu</Field>\r\n",
            "\t</UseAlways>\r\n</Attribute>\r\n</Attributes>\r\n</Form>"
        )
        .as_bytes();
        let normalized_form = String::from_utf8(
            normalize_native_import_tree_xml("Reports/Test/Forms/Main/Ext/Form.xml", form)
                .into_owned(),
        )
        .unwrap();
        assert!(!normalized_form.contains(">First<"));
        assert!(normalized_form.contains(">Second<"));
        assert!(!normalized_form.contains("<BackColor>auto</BackColor>"));
        assert!(!normalized_form.contains("~List.DeletionMark~List.Mark"));
        assert!(normalized_form.contains("<Field>List.DeletionMark</Field>"));
        assert!(normalized_form.contains("<Field>~List.Owner~List.OwnerRu</Field>"));
    }

    #[test]
    fn compact_module_verification_requires_measured_default_values() {
        let compact = b"<MetaDataObject xmlns='http://v8.1c.ru/8.3/MDClasses' version='2.20'><CommonModule uuid='33333333-3333-3333-3333-333333333333'><Properties><Name>M</Name><Synonym/><Comment/><Server>true</Server></Properties></CommonModule></MetaDataObject>";
        let canonical = ibcmd_xml::source_defaults::normalize_compact_metadata(compact).unwrap();
        assert!(compare_content("CommonModules/M.xml", &canonical, compact).is_none());
        let wrong = String::from_utf8(canonical).unwrap().replace(
            "<ReturnValuesReuse>DontUse</ReturnValuesReuse>",
            "<ReturnValuesReuse>DuringRequest</ReturnValuesReuse>",
        );
        assert!(compare_content("CommonModules/M.xml", wrong.as_bytes(), compact).is_some());
    }
}
