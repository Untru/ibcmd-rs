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

use crate::cli::{InfobaseConfigSourceVersion, MssqlStageSourceObjectsArgs};
use crate::module_blob::MetadataSourceContext;
use crate::mssql_dump::{FileSink, StagedRow, StateBase, export_staged_state};
use crate::plan::{
    SourceDiffLeafDifference, SourceDiffLeafDifferenceKind, diff_indexed_xml_values,
    parse_indexed_xml_values,
};
use crate::source::{SourceManifest, is_metadata_collection};
use crate::source_listing;
use crate::sql::SqlExec;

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
    /// Initial XML load into an empty file infobase.
    FreshImport,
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
    /// Form slot changes and help attachments removed by a partial import.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// Rows of the staged state (stored and staged).
    pub state_rows: usize,
    pub read_seconds: f64,
    pub export_seconds: f64,
    pub total_seconds: f64,
}

pub(crate) fn merge_form_warnings(warnings: &mut Vec<String>, extra: Vec<String>) {
    for message in extra {
        if let Some((path, detail)) = message.split_once(": ")
            && let Some(existing) = warnings
                .iter_mut()
                .find(|line| line.split_once(": ").is_some_and(|(name, _)| name == path))
        {
            if message.contains(existing.as_str()) {
                *existing = message;
            } else if !existing.contains(detail) {
                existing.push_str(". ");
                existing.push_str(detail);
            }
        } else {
            warnings.push(message);
        }
    }
    warnings.sort();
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
    /// Immutable source bytes held by a sparse operation. A differing output
    /// is compared to those bytes, never to a reopened mutable path.
    Held(&'a BTreeMap<String, Arc<Vec<u8>>>),
    /// Full expected export and the subset rebuilt from the user's inputs.
    /// Everything outside that subset must survive byte for byte.
    Partial(
        &'a BTreeMap<String, Arc<Vec<u8>>>,
        &'a BTreeMap<String, Arc<Vec<u8>>>,
    ),
    /// The stage knows nothing: the guard lists the tree itself.
    Unlisted,
}

/// The guard's input beyond the rows.
pub(crate) struct GuardRequest<'a> {
    pub kind: StageKind,
    pub source_root: &'a Path,
    pub tree: TreeFiles<'a>,
    pub original: Option<&'a MetadataSourceContext>,
    /// The rows of the target the stage deletes (its `deleted` row): not in
    /// the state the apply leaves.
    pub removed: &'a [String],
    /// Form sources absent from the target before this patch.
    pub added_forms: &'a [String],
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
pub(super) fn state_base<'a>(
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
    base: StateBase<'_>,
    manifest: &SourceManifest,
    original: Option<&MetadataSourceContext>,
    rows: &[super::BulkStageRow<'_>],
    changes: (&[String], &[String], BTreeMap<String, String>),
) -> Result<StageVerification> {
    let (removed, added, stored_forms) = changes;
    let added_forms = added
        .iter()
        .filter_map(|descriptor| descriptor.strip_suffix(".xml"))
        .map(|stem| format!("{stem}/Ext/Form.xml"))
        .collect::<Vec<_>>();
    let _engine = ibcmd_cancel::engine();
    let comparison = Comparison::Patch {
        added: if kind == StageKind::SparsePatch {
            HashSet::new()
        } else {
            added_forms.iter().cloned().collect()
        },
        stored: Arc::new(stored_forms),
    };
    verify_comparison(
        &GuardRequest {
            kind,
            source_root: &args.source_root,
            tree: TreeFiles::Scanned(manifest),
            original,
            removed,
            added_forms: &added_forms,
            // A partial import of files (#363) is checked on those files:
            // the directory need not hold the rest of the objects' files.
            path_prefix: if args.files.is_empty() {
                &args.path_prefix
            } else {
                &args.files
            },
            source_version: args.source_version,
        },
        base,
        &staged_rows(rows),
        comparison,
    )
}

mod bindings;
pub(super) use bindings::Bindings;

enum Comparison {
    /// Find patch candidates without projecting the source through import.
    Select,
    /// Prove that the live export can be retained before a base-free write.
    Live(Arc<Bindings>),
    /// Verify the export of the finished stage, including native import rewrites.
    Verify,
    Patch {
        added: HashSet<String>,
        stored: Arc<BTreeMap<String, String>>,
    },
    BaseFree,
    FreshImport,
    Retained(Arc<Bindings>),
}

/// The guard for a base-free stage: its rows over what the target holds (an
/// empty infobase's few rows), or over nothing when the stage reaches no
/// database. `tree_files` is the list of files the stage walked.
pub(super) fn verify_base_free_stage(
    args: &MssqlStageSourceObjectsArgs,
    sql: Option<&SqlExec>,
    rows: &[super::BulkStageRow<'_>],
    tree_files: &[PathBuf],
    proof: Option<Arc<Bindings>>,
) -> Result<StageVerification> {
    let base_dir = std::env::var_os("IBCMD_RS_BASE_ROWS_DIR").map(PathBuf::from);
    let _engine = ibcmd_cancel::engine();
    verify_comparison(
        &GuardRequest {
            kind: StageKind::BaseFree,
            source_root: &args.source_root,
            tree: TreeFiles::Listed(tree_files),
            original: None,
            removed: &[],
            added_forms: &[],
            path_prefix: &args.path_prefix,
            source_version: args.source_version,
        },
        state_base(base_dir.as_deref(), sql, &args.database, None),
        &staged_rows(rows),
        proof.map_or(Comparison::BaseFree, Comparison::Retained),
    )
}

pub(super) fn live_tree_differences(
    root: &Path,
    version: Option<InfobaseConfigSourceVersion>,
    tree_files: &[PathBuf],
    rows: &BTreeMap<String, Arc<Vec<u8>>>,
    proof: Arc<Bindings>,
) -> Result<Vec<FileDifference>> {
    let _engine = ibcmd_cancel::engine();
    let request = GuardRequest {
        kind: StageKind::Patch,
        source_root: root,
        tree: TreeFiles::Listed(tree_files),
        original: None,
        removed: &[],
        added_forms: &[],
        path_prefix: &[],
        source_version: version,
    };
    Ok(compare_state(
        &request,
        StateBase::Memory(rows),
        &[],
        Comparison::Live(proof),
    )?
    .0
    .differences)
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
    let _engine = ibcmd_cancel::engine();
    verify_staged_state_locked(request, base, staged)
}

/// For editor partial import, whose whole preflight already owns the engine.
/// Do not reacquire the non-reentrant lock. In both entry points the staged
/// export's process-wide offline rows and storage views are exclusively owned
/// until the comparison completes.
pub(crate) fn verify_staged_state_locked(
    request: &GuardRequest<'_>,
    base: StateBase<'_>,
    staged: &[StagedRow<'_>],
) -> Result<StageVerification> {
    let comparison = match request.kind {
        StageKind::FreshImport => Comparison::FreshImport,
        StageKind::BaseFree => Comparison::BaseFree,
        StageKind::Patch => Comparison::Patch {
            added: request.added_forms.iter().cloned().collect(),
            stored: Arc::default(),
        },
        StageKind::SparsePatch => Comparison::Verify,
    };
    verify_comparison(request, base, staged, comparison)
}

fn verify_comparison(
    request: &GuardRequest<'_>,
    base: StateBase<'_>,
    staged: &[StagedRow<'_>],
    comparison: Comparison,
) -> Result<StageVerification> {
    let started = Instant::now();
    let stored = match &comparison {
        Comparison::Patch { stored, .. } => stored.clone(),
        _ => Arc::default(),
    };
    let (outcome, export) = compare_state(request, base, staged, comparison).map_err(|error| {
        let advice = if request.kind == StageKind::SparsePatch {
            SPARSE_PATCH_ADVICE
        } else {
            "Проверку можно отключить ключом --no-verify (тогда расхождения с деревом не обнаруживаются)."
        };
        let mut reasons = String::new();
        for (path, detail) in stored.iter() {
            reasons.push_str(&format!("\n  {path}: {detail}"));
        }
        anyhow!(
            "Не удалось проверить результат загрузки: {error:#}{reasons}\nЗагрузка не выполнена, в ConfigSave ничего не записано. {advice}"
        )
    })?;
    let total_seconds = started.elapsed().as_secs_f64();
    if !outcome.differences.is_empty() {
        let message = refusal_text(
            request.kind,
            request.source_root,
            &outcome.differences,
            outcome.compared,
            &stored,
        );
        return Err(anyhow::Error::new(
            StageRefused::new(message).with_differences(outcome.differences),
        ));
    }
    Ok(StageVerification {
        checked_files: outcome.compared,
        warnings: outcome.warnings,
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
    original: Option<&MetadataSourceContext>,
) -> Result<TargetComparison> {
    let _engine = ibcmd_cancel::engine();
    let started = Instant::now();
    let base_dir = std::env::var_os("IBCMD_RS_BASE_ROWS_DIR").map(PathBuf::from);
    let request = GuardRequest {
        kind: StageKind::Patch,
        source_root: &args.source_root,
        tree: TreeFiles::Scanned(manifest),
        original,
        removed: &[],
        added_forms: &[],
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
        Comparison::Select,
    )?;
    Ok(TargetComparison {
        differences: outcome.differences,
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
    comparison: Comparison,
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
        TreeFiles::Held(files) => TreeComparer::held(
            &output_root,
            request.source_root,
            files,
            request.path_prefix,
        ),
        TreeFiles::Partial(files, inputs) => {
            let mut comparer = TreeComparer::held(&output_root, request.source_root, files, &[]);
            comparer.partial_inputs = Some(inputs.keys().cloned().collect());
            comparer
        }
        TreeFiles::Unlisted => TreeComparer::hashing(
            &output_root,
            request.source_root,
            source_listing::walk(request.source_root)?.files,
            request.path_prefix,
        ),
    };
    if let Some(original) = request.original {
        original.require_original_unchanged()?;
        comparer.bind_original(original)?;
    }
    let version = match request.source_version {
        Some(version) => version,
        None => {
            let version = match request.original {
                Some(original) => {
                    let path = request.source_root.join("Configuration.xml");
                    let bytes = super::read_stage_source(Some(original), &path)
                        .with_context(|| format!("failed to read {}", path.display()))?;
                    super::source_xml_version_from_bytes(&bytes)?
                }
                None => crate::metadata_model::export::tree_version(request.source_root),
            };
            version
                .and_then(|text| {
                    <InfobaseConfigSourceVersion as clap::ValueEnum>::from_str(text.trim(), true)
                        .ok()
                })
                .unwrap_or(InfobaseConfigSourceVersion::V2_20)
        }
    };
    // Delta comparisons against an existing target must still see a mode change.
    comparer.comparison = comparison;
    comparer.allow_reader_edition =
        matches!(request.kind, StageKind::BaseFree | StageKind::FreshImport)
            && matches!(version, InfobaseConfigSourceVersion::V2_21);
    let comparer = Arc::new(comparer);
    let export = export_staged_state(
        base,
        staged,
        request.removed,
        version,
        &output_root,
        comparer.clone(),
    )?;
    let outcome = comparer.finish()?;
    if let Some(original) = request.original {
        original.require_original_unchanged()?;
    }
    Ok((outcome, export))
}

// ---------------------------------------------------------------------------
// The comparison.

/// What the tree holds of one file.
struct TreeFile {
    /// Its sha256, when the stage scanned it; else the comparer reads the file.
    sha256: Option<String>,
    held_bytes: Option<Arc<Vec<u8>>>,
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
        .map(|(relative, sha256)| {
            (
                relative,
                TreeFile {
                    sha256,
                    held_bytes: None,
                },
            )
        })
        .collect())
}

#[derive(Default)]
struct Outcome {
    /// Relative paths the export produced.
    seen: HashSet<String>,
    compared: usize,
    identical: usize,
    warnings: Vec<String>,
    differences: Vec<FileDifference>,
}

/// The sink of the verification export: each file the export would write is
/// compared with the tree's file of the same relative path.
struct TreeComparer {
    partial_inputs: Option<HashSet<String>>,
    allow_reader_edition: bool,
    comparison: Comparison,
    output_root: PathBuf,
    tree_root: PathBuf,
    scope: Vec<String>,
    original: Option<MetadataSourceContext>,
    /// The tree's files: known at once, or read by a thread that was started
    /// with the export (`pending`) and is waited for by the first file that
    /// needs it.
    tree: OnceLock<std::result::Result<HashMap<String, TreeFile>, String>>,
    pending: Mutex<Option<JoinHandle<std::result::Result<HashMap<String, TreeFile>, String>>>>,
    outcome: Mutex<Outcome>,
}

/// The result of a finished comparison.
struct Compared {
    compared: usize,
    identical: usize,
    warnings: Vec<String>,
    differences: Vec<FileDifference>,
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
            .map(|(path, sha256)| {
                (
                    path,
                    TreeFile {
                        sha256,
                        held_bytes: None,
                    },
                )
            })
            .collect();
        Self {
            output_root: output_root.to_path_buf(),
            tree_root: tree_root.to_path_buf(),
            scope,
            partial_inputs: None,
            allow_reader_edition: false,
            comparison: Comparison::Verify,
            original: None,
            tree: OnceLock::from(Ok(tree)),
            pending: Mutex::new(None),
            outcome: Mutex::new(Outcome::default()),
        }
    }

    fn held(
        output_root: &Path,
        tree_root: &Path,
        files: &BTreeMap<String, Arc<Vec<u8>>>,
        path_prefix: &[String],
    ) -> Self {
        let comparer = Self::new(output_root, tree_root, Vec::new(), path_prefix);
        let tree = files
            .iter()
            .filter(|(path, _)| in_scope(&comparer.scope, path))
            .map(|(path, bytes)| {
                (
                    path.clone(),
                    TreeFile {
                        sha256: Some(sha256_hex(bytes)),
                        held_bytes: Some(Arc::clone(bytes)),
                    },
                )
            })
            .collect();
        Self {
            tree: OnceLock::from(Ok(tree)),
            ..comparer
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
            partial_inputs: None,
            allow_reader_edition: false,
            comparison: Comparison::Verify,
            original: None,
            tree: OnceLock::new(),
            pending: Mutex::new(Some(handle)),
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

    fn read_tree_file(&self, relative: &str) -> Result<crate::module_blob::SourceBytes> {
        let path = relative
            .split('/')
            .fold(self.tree_root.clone(), |path, part| path.join(part));
        super::read_stage_source(self.original.as_ref(), &path)
            .with_context(|| format!("failed to read {}", path.display()))
    }

    fn configuration_for_form(&self) -> Option<Vec<u8>> {
        let path = "Configuration.xml";
        let file = self.tree().ok()?.get(path)?;
        if let Some(bytes) = &file.held_bytes {
            return Some(bytes.as_ref().clone());
        }
        let bytes = self.read_tree_file(path).ok()?.into_vec();
        if file
            .sha256
            .as_ref()
            .is_some_and(|hash| *hash != sha256_hex(&bytes))
        {
            return None;
        }
        Some(bytes)
    }

    fn bind_original(&mut self, original: &MetadataSourceContext) -> Result<()> {
        let held = original
            .original_source()
            .context("missing held source census")?;
        if !crate::mssql_source_change::held_root_paths_equal(
            &fs::canonicalize(&self.tree_root)?,
            held.canonical_root(),
        ) {
            anyhow::bail!("stage verification root differs from the held original");
        }
        let tree = self.tree()?;
        let in_comparison = |path: &str| is_configuration_file(path) && in_scope(&self.scope, path);
        let mut matched = 0;
        for (relative, digest) in held
            .original_digests()
            .context("stage verification requires an original filesystem census")?
            .filter(|(path, _)| in_comparison(path))
        {
            // A direct prefix can reach a file below a directory skipped by
            // the recursive walk. Every scanned file must match its original.
            if !tree.contains_key(relative) && !path_is_scanned(&self.scope, relative) {
                continue;
            }
            let scanned_digest = tree.get(relative).and_then(|file| file.sha256.as_deref());
            let held_digest = super::encode_hex(digest);
            if !scanned_digest.is_some_and(|scanned| scanned.eq_ignore_ascii_case(&held_digest)) {
                anyhow::bail!("scanned source differs from the held original: {relative}");
            }
            matched += 1;
        }
        if matched != tree.keys().filter(|path| in_comparison(path)).count() {
            anyhow::bail!("stage verification found extra files outside the held census");
        }
        self.original = Some(original.clone());
        Ok(())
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
        outcome.warnings.sort();
        outcome.warnings.dedup();
        Ok(Compared {
            warnings: std::mem::take(&mut outcome.warnings),
            compared: outcome.compared,
            identical: outcome.identical,
            differences,
        })
    }
}

fn path_is_scanned(scope: &[String], relative: &str) -> bool {
    let walks_path = |path: &str| {
        !Path::new(path)
            .components()
            .any(|part| crate::source::is_ignored(Path::new(part.as_os_str())))
    };
    if scope.is_empty() {
        return walks_path(relative);
    }
    let lower = relative.to_ascii_lowercase();
    scope.iter().any(|prefix| {
        let prefix = prefix.to_ascii_lowercase();
        lower == prefix
            || lower == format!("{prefix}.xml")
            || (lower.starts_with(&format!("{prefix}/"))
                && walks_path(&relative[prefix.rfind('/').map_or(0, |index| index + 1)..]))
    })
}

impl FileSink for TreeComparer {
    fn accept(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        let Some(relative) = self.relative(path) else {
            return Ok(());
        };
        if is_generation_file(&relative) || !in_scope(&self.scope, &relative) {
            return Ok(());
        }
        let mut warning = None;
        let mut compare = |source: &[u8]| {
            // The indexed comparison below is for diagnostics. It can erase
            // scalar whitespace or collapse elements in different namespaces.
            if self.partial_inputs.is_some() {
                let form = relative.ends_with("/Ext/Form.xml");
                let matches = if form {
                    self.stored_form_import_equal(&relative, bytes, source, &mut warning)
                } else {
                    strict_import_content_equal(&relative, bytes, source, &mut warning)
                };
                // Partial edits must carry every requested handler.
                if let Some(loss) = warning.take() {
                    return Some(Difference::Changed { leaves: vec![loss] });
                }
                if matches
                    || partial_help_doctype_matches(&relative, bytes, source)
                    || (relative.ends_with("/Ext/Template.xml")
                        && ibcmd_xml::dcs_template_source_equivalent(source, bytes))
                {
                    return None;
                }
                if form {
                    return Some(self.stored_form_difference(&relative, bytes, source));
                }
                return Some(Difference::Changed {
                    leaves: compare_content(&relative, bytes, source).unwrap_or_default(),
                });
            }
            let generated = if relative.ends_with("/Ext/Form.xml")
                && match &self.comparison {
                    Comparison::BaseFree | Comparison::FreshImport | Comparison::Retained(_) => {
                        true
                    }
                    Comparison::Patch { added, .. } => added.contains(&relative),
                    Comparison::Verify | Comparison::Select | Comparison::Live(_) => false,
                } {
                ibcmd_xml::source_defaults::project_generated_table_bars(source, || {
                    self.configuration_for_form()
                })
            } else {
                None
            };
            let source = generated.as_deref().unwrap_or(source);
            match &self.comparison {
                Comparison::Select => {
                    return (!plain_content_equal(&relative, bytes, source))
                        .then(|| Difference::Changed { leaves: Vec::new() });
                }
                Comparison::Live(proof) => {
                    if strict_source_content_equal(&relative, bytes, source) {
                        if relative.ends_with("/Ext/Form.xml") {
                            proof.record_form(
                                &relative,
                                sha256_hex(source),
                                plain_content_equal(&relative, bytes, source),
                            );
                        }
                        return None;
                    }
                    proof.record_owner(&relative, bytes, source);
                    return Some(Difference::Changed { leaves: Vec::new() });
                }
                Comparison::Retained(proof) => {
                    if strict_import_content_equal(&relative, bytes, source, &mut warning)
                        || proof.allows(&relative, bytes, source)
                    {
                        return None;
                    }
                    return Some(Difference::Changed {
                        leaves: compare_content(&relative, bytes, source).unwrap_or_default(),
                    });
                }
                Comparison::Verify
                | Comparison::Patch { .. }
                | Comparison::BaseFree
                | Comparison::FreshImport => {}
            }

            let fresh = matches!(self.comparison, Comparison::FreshImport);
            let descriptor = fresh && crate::metadata_model::audit::is_descriptor_xml(&relative);
            let normalized = if fresh
                && (descriptor
                    || (relative.starts_with("CommonForms/")
                        && relative.ends_with("/Ext/Form.xml")))
            {
                ibcmd_xml::import_synonyms::fresh::normalize(source).map(|(xml, _)| xml)
            } else {
                None
            };
            let source = normalized.as_deref().unwrap_or(source);
            if let Comparison::Patch { stored, .. } = &self.comparison
                && stored.contains_key(&relative)
            {
                return (!self.stored_form_import_equal(&relative, bytes, source, &mut warning))
                    .then(|| self.stored_form_difference(&relative, bytes, source));
            }
            // The patch comparison may omit an empty-language section synonym.
            // A fresh chart must retain it when the translation has content.
            let leaves = if descriptor && relative.starts_with("ChartsOfAccounts/") {
                if ibcmd_xml::equal_ignoring_source_formatting(bytes, source) {
                    return None;
                }
                compare_xml(&relative, bytes, source)?
            } else {
                compare_import_content(&relative, bytes, source, &mut warning)?
            };
            if self.allow_reader_edition
                && relative == "Configuration.xml"
                && ibcmd_xml::metadata::matches_configuration_reader_edition(source, bytes)
            {
                return None;
            }
            Some(Difference::Changed { leaves })
        };
        let difference = match self.tree()?.get(&relative) {
            None => Some(Difference::OnlyInState),
            Some(TreeFile {
                sha256: Some(known),
                ..
            }) if *known == sha256_hex(bytes) => {
                if let Comparison::Live(proof) = &self.comparison
                    && relative.ends_with("/Ext/Form.xml")
                {
                    proof.record_form(&relative, known.clone(), true);
                }
                None
            }
            Some(_)
                if self
                    .partial_inputs
                    .as_ref()
                    .is_some_and(|set| !set.contains(&relative)) =>
            {
                Some(Difference::Changed { leaves: Vec::new() })
            }
            Some(TreeFile {
                held_bytes: Some(original),
                ..
            }) => compare(original),
            Some(_) => compare(&self.read_tree_file(&relative)?),
        };
        let mut outcome = self
            .outcome
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(message) = warning {
            outcome.warnings.push(message);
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

fn partial_help_doctype_matches(relative: &str, state: &[u8], source: &[u8]) -> bool {
    let Some((_, page)) = relative.rsplit_once("/Ext/Help/") else {
        return false;
    };
    if page.contains('/') || !page.ends_with(".html") {
        return false;
    }
    let bare = source.strip_prefix(b"\xef\xbb\xbf").unwrap_or(source);
    bare.starts_with(b"<html")
        && state.ends_with(bare)
        && crate::mssql_dump::normalize_help_html(source.to_vec(), |_| false) == state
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

fn template_scale_matches(relative: &str, state: &[u8], tree: &[u8]) -> bool {
    (relative.ends_with("/Ext/Template.xml") || relative.ends_with(r"\Ext\Template.xml"))
        && ibcmd_xml::source_defaults::spreadsheet_font_scale_equal(tree, state)
}

/// `None` when the two contents are the same file; otherwise where they
/// differ (a few lines of text for a message).
fn compare_content(relative: &str, state: &[u8], tree: &[u8]) -> Option<Vec<String>> {
    compare_import_content(relative, state, tree, &mut None)
}

pub(crate) fn handler_warning(
    relative: &str,
    losses: &[ibcmd_xml::source_defaults::DroppedHandler],
) -> Option<String> {
    use ibcmd_xml::source_defaults::DroppedHandler;
    if losses.is_empty() {
        return None;
    }
    let dropped = losses
        .iter()
        .map(|loss| match loss {
            DroppedHandler::Command { command, handler } => {
                format!("команда {command:?}, обработчик {handler:?}")
            }
            DroppedHandler::Event { event, handler } => {
                format!("событие {event:?}, обработчик {handler:?}")
            }
        })
        .collect::<Vec<_>>();
    Some(format!(
        "{relative}: пропущены обработчики формы ({})",
        dropped.join("; ")
    ))
}

pub(crate) fn projected_form_matches(
    relative: &str,
    state: &[u8],
    source: &[u8],
    warning: &mut Option<String>,
) -> bool {
    projected_form_matches_with(
        relative,
        state,
        source,
        warning,
        ibcmd_xml::equal_ignoring_source_formatting,
    )
}

fn projected_form_matches_with(
    relative: &str,
    state: &[u8],
    source: &[u8],
    warning: &mut Option<String>,
    matches: impl Fn(&[u8], &[u8]) -> bool,
) -> bool {
    let mut parts = relative.rsplit(['/', '\\']);
    if !parts
        .next()
        .is_some_and(|file| file.eq_ignore_ascii_case("Form.xml"))
        || !parts
            .next()
            .is_some_and(|dir| dir.eq_ignore_ascii_case("Ext"))
        || parts.next().is_none()
    {
        return false;
    }
    // This guard compares main configurations. Extension imports use their descriptor-aware guard.
    let Some(projection) = ibcmd_form_writer::project_form_handler_slots_with_losses(source, false)
    else {
        return false;
    };
    if !matches(state, &projection.xml) {
        let normalized = normalize_import_xml(relative, &projection.xml, None);
        if matches!(normalized, std::borrow::Cow::Borrowed(_)) || !matches(state, &normalized) {
            return false;
        }
    }
    *warning = handler_warning(relative, &projection.dropped);
    true
}

impl TreeComparer {
    // Keep each route's ordering rules through style and handler projection.
    fn stored_form_import_equal(
        &self,
        relative: &str,
        state: &[u8],
        source: &[u8],
        warning: &mut Option<String>,
    ) -> bool {
        let equal = if self.partial_inputs.is_some() {
            ibcmd_xml::partial_form_equal
        } else {
            ibcmd_xml::stored_form_equal
        };
        let matches = |a: &[u8], b: &[u8]| {
            equal(a, b) || ibcmd_xml::appearance_styles::equivalent_with(a, b, equal)
        };
        matches(state, source) || import_xml_matches(relative, state, source, warning, matches)
    }

    fn stored_form_difference(&self, relative: &str, state: &[u8], source: &[u8]) -> Difference {
        let differences = if self.partial_inputs.is_some() {
            ibcmd_xml::partial_form_differences
        } else {
            ibcmd_xml::stored_form_differences
        };
        Difference::Changed {
            leaves: stored_form_details(relative, state, source, None, differences),
        }
    }
}

pub(crate) fn stored_form_details(
    relative: &str,
    state: &[u8],
    source: &[u8],
    package_root: Option<&Path>,
    differences: fn(&[u8], &[u8]) -> Result<Vec<String>, ibcmd_xml::XmlError>,
) -> Vec<String> {
    let projected = match package_root {
        Some(root) => {
            crate::extension::build::project_extension_handler_slots(root, relative, source)
        }
        None => ibcmd_form_writer::project_form_handler_slots_with_losses(source, false),
    };
    let request = projected.as_ref().map_or(source, |p| p.xml.as_slice());
    let normalized = normalize_import_xml(relative, request, None);
    // Keep scalar whitespace as the strict node comparison sees it.
    differences(&normalized, state).unwrap_or_else(|error| vec![format!("Form.xml: {error}")])
}

fn compare_import_content(
    relative: &str,
    state: &[u8],
    tree: &[u8],
    warning: &mut Option<String>,
) -> Option<Vec<String>> {
    if state == tree {
        return None;
    }
    match content_kind(relative) {
        ContentKind::Xml => {
            compare_xml(relative, state, tree)?;
            if projected_form_matches(relative, state, tree, warning)
                || template_scale_matches(relative, state, tree)
            {
                return None;
            }
            let mut losses = Vec::new();
            let normalized = normalize_import_xml(relative, tree, Some(&mut losses));
            let difference = if state == normalized.as_ref()
                || ibcmd_xml::equal_ignoring_source_formatting(state, &normalized)
            {
                None
            } else {
                compare_xml(relative, state, &normalized)
            };
            if difference.is_none() {
                *warning = handler_warning(relative, &losses);
            }
            difference
        }
        ContentKind::Text => compare_text(state, tree),
        ContentKind::Binary => Some(vec![format!(
            "содержимое отличается (в дереве {} байт, в собранной конфигурации {})",
            tree.len(),
            state.len()
        )]),
    }
}

/// Full source-publication proof. The indexed UI comparison below collapses
/// scalar whitespace and some XML structure for diagnostics; it is not an
/// equivalence contract for publishing a newly compiled artifact.
pub(crate) fn strict_source_content_equal(relative: &str, state: &[u8], tree: &[u8]) -> bool {
    strict_content_equal(relative, state, tree, None)
}

/// External forms have a separate descriptor-aware slot check. Never collapse
/// untyped events a second time after two distinct slots lost their call types.
pub(crate) fn external_form_equal(relative: &str, state: &[u8], source: &[u8]) -> bool {
    ibcmd_xml::equal_ignoring_source_formatting(state, source)
        || ibcmd_xml::equal_ignoring_source_formatting(
            state,
            &normalize_import_xml(relative, source, None),
        )
}

pub(crate) fn strict_import_content_equal(
    relative: &str,
    state: &[u8],
    tree: &[u8],
    warning: &mut Option<String>,
) -> bool {
    strict_content_equal(relative, state, tree, Some(warning))
}

fn strict_content_equal(
    relative: &str,
    state: &[u8],
    tree: &[u8],
    warning: Option<&mut Option<String>>,
) -> bool {
    if plain_content_equal(relative, state, tree) {
        return true;
    }
    if content_kind(relative) != ContentKind::Xml {
        return false;
    }
    let Some(out) = warning else {
        let normalized = normalize_native_import_tree_xml(relative, tree);
        return ibcmd_xml::equal_ignoring_source_formatting(state, &normalized);
    };
    import_xml_matches(
        relative,
        state,
        tree,
        out,
        ibcmd_xml::equal_ignoring_source_formatting,
    )
}

fn import_xml_matches(
    relative: &str,
    state: &[u8],
    tree: &[u8],
    out: &mut Option<String>,
    matches: impl Fn(&[u8], &[u8]) -> bool + Copy,
) -> bool {
    if projected_form_matches_with(relative, state, tree, out, matches) {
        return true;
    }
    let mut losses = Vec::new();
    let normalized = normalize_import_xml(relative, tree, Some(&mut losses));
    let equal = matches(state, &normalized);
    if equal {
        *out = handler_warning(relative, &losses);
    }
    equal
}

/// A target export can omit stored data such as a handler's callType.
/// Only formatting, and a template font scale that both spellings store alike,
/// may be ignored before compiling a differing source.
fn plain_content_equal(relative: &str, state: &[u8], tree: &[u8]) -> bool {
    if state == tree {
        return true;
    }
    match content_kind(relative) {
        ContentKind::Xml => {
            ibcmd_xml::equal_ignoring_source_formatting(state, tree)
                || template_scale_matches(relative, state, tree)
        }
        ContentKind::Text => {
            let normalize = |bytes: &[u8]| {
                let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
                std::str::from_utf8(bytes)
                    .ok()
                    .map(|text| text.replace("\r\n", "\n"))
            };
            matches!((normalize(state), normalize(tree)), (Some(a), Some(b)) if a == b)
        }
        ContentKind::Binary => false,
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
    normalize_import_xml(relative, tree, Some(&mut Vec::new()))
}

fn normalize_import_xml<'a>(
    relative: &str,
    tree: &'a [u8],
    losses: Option<&mut Vec<ibcmd_xml::source_defaults::DroppedHandler>>,
) -> std::borrow::Cow<'a, [u8]> {
    use ibcmd_xml::import_forms::{ImportDocument, normalize_with_handler_losses};
    let mut out = ibcmd_xml::import_synonyms::without_empty_standard_tabular_synonyms(tree)
        .map(std::borrow::Cow::Owned)
        .unwrap_or(std::borrow::Cow::Borrowed(tree));
    let lower = relative.replace('\\', "/").to_ascii_lowercase();
    let kind = if lower.ends_with("commandinterface.xml") {
        Some(ImportDocument::CommandInterface)
    } else if lower.ends_with("/ext/form.xml") {
        Some(ImportDocument::Form)
    } else {
        None
    };
    if let Some(kind) = kind
        && let Some(normalized) =
            normalize_with_handler_losses(out.as_ref(), kind, host_form_shortcut, losses)
    {
        out = std::borrow::Cow::Owned(normalized);
    }
    out
}

// Decode only known scalar shortcut slots. Require an exact native spelling
// so a malformed source cannot compare equal through a permissive parser.
fn host_form_shortcut(owner: &str, value: &str) -> Option<String> {
    use ibcmd_1c_vocab::{ShortcutModifierStyle, parse_common_command_shortcut_value_with_style};
    if !ibcmd_form_native::supports_portable_shortcut(owner) {
        return None;
    }
    let raw = ibcmd_form_native::format_item_shortcut(owner, value)?;
    let host = ShortcutModifierStyle::host();
    let foreign = match host {
        ShortcutModifierStyle::Windows => ShortcutModifierStyle::Macos,
        ShortcutModifierStyle::Macos => ShortcutModifierStyle::Windows,
    };
    if parse_common_command_shortcut_value_with_style(&raw, foreign)? != value {
        return None;
    }
    parse_common_command_shortcut_value_with_style(&raw, host)
}

fn compare_xml(relative: &str, state: &[u8], tree: &[u8]) -> Option<Vec<String>> {
    let mut tree_values = match parse_indexed_xml_values(tree) {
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
    // Native 8.5.4 exports canonical names for DontUse and Version8_2_14.
    // Only the main configuration's mode has this spelling rule.
    if relative == "Configuration.xml"
        && tree_values
            .get("MetaDataObject[1]/@version")
            .is_some_and(|v| v == "2.22")
        && let Some(name) = tree_values
            .get_mut("MetaDataObject[1]/Configuration[1]/Properties[1]/CompatibilityMode[1]")
        && let Some(mode) =
            ibcmd_restructure::configuration_service::CompatibilityMode::from_xml(name)
    {
        *name = mode.xml_name();
    }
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

/// Limit ordinary files to the first page. Always show a compatibility
/// edit, including the input the full writer needed.
fn refusal_text(
    kind: StageKind,
    tree: &Path,
    differences: &[FileDifference],
    compared: usize,
    stored: &BTreeMap<String, String>,
) -> String {
    let mut lines = vec![format!(
        "Загрузка отменена: конфигурация базы после неё не совпала бы с деревом {} (файлов с расхождениями: {} из {}). В ConfigSave ничего не записано.",
        display_path(tree),
        differences.len(),
        compared.max(differences.len())
    )];
    let mut omitted = 0;
    for (index, difference) in differences.iter().enumerate() {
        if index >= LISTED_FILES && !stored.contains_key(&difference.path) {
            omitted += 1;
            continue;
        }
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
        if let Some(reason) = stored.get(&difference.path) {
            lines.push(format!("    {reason}"));
        }
    }
    if omitted > 0 {
        lines.push(format!("  ... и ещё файлов: {omitted}"));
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
        StageKind::BaseFree | StageKind::FreshImport => lines.push(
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
    #[test]
    fn template_readback_allows_only_the_default_absolute_font_scale() {
        use super::{compare_content, strict_source_content_equal};

        let path = "CommonTemplates/Example/Ext/Template.xml";
        let source = r#"<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet"><font kind="Absolute"/></document>"#;
        let explicit = source.replace("/>", r#" scale="100"/>"#);
        for (left, right, equal) in [
            (explicit.clone(), source.to_owned(), true),
            (source.to_owned(), explicit.clone(), true),
            (explicit.replace("100", "110"), source.to_owned(), false),
            (
                explicit.replace("Absolute", "AutoFont"),
                source.replace("Absolute", "AutoFont"),
                false,
            ),
            (
                explicit.replace("font", "drawing"),
                source.replace("font", "drawing"),
                false,
            ),
        ] {
            let (state, tree) = (left.as_bytes(), right.as_bytes());
            assert_eq!(compare_content(path, state, tree).is_none(), equal);
            assert_eq!(strict_source_content_equal(path, state, tree), equal);
        }
    }

    #[test]
    fn strict_source_proof_preserves_significant_xml_and_utf8_data() {
        use super::{compare_content, strict_source_content_equal};
        let xml_cases: &[(&[u8], &[u8])] = &[
            (b"<r><x> keep </x></r>", b"<r><x>keep</x></r>"),
            (
                b"<r xmlns:a='urn:a' xmlns:b='urn:b'><a:v/></r>",
                b"<r xmlns:a='urn:a' xmlns:b='urn:b'><b:v/></r>",
            ),
            (b"<r><x/><y/></r>", b"<r><y/><x/></r>"),
            (b"<r><x></x><y/></r>", b"<r><y/></r>"),
        ];
        for (source, state) in xml_cases {
            assert!(
                compare_content("sample.xml", state, source).is_none(),
                "the diagnostic projection does not retain this distinction"
            );
            assert!(!strict_source_content_equal("sample.xml", state, source));
        }
        assert!(compare_content("sample.bsl", &[0xff], &[0xfe]).is_none());
        assert!(!strict_source_content_equal("sample.bsl", &[0xff], &[0xfe]));
        assert!(strict_source_content_equal(
            "sample.xml",
            b"<r a='1' b='2'><x/><y> keep </y></r>",
            b"\xef\xbb\xbf<r b='2' a='1'>\n <x></x><y> keep </y>\n</r>"
        ));
        assert!(strict_source_content_equal(
            "sample.bsl",
            b"\xef\xbb\xbfProcedure A()\r\nEndProcedure\r\n",
            b"Procedure A()\nEndProcedure\n"
        ));
    }
    use super::*;

    fn xml(body: &str) -> Vec<u8> {
        format!("\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n{body}").into_bytes()
    }

    #[test]
    fn file_854_aliases_only_normalize_the_main_mode() {
        let source = |name: &str| {
            format!(
                r#"<MetaDataObject version="2.22"><Configuration><Properties><CompatibilityMode>{name}</CompatibilityMode><Comment>DontUse</Comment></Properties></Configuration></MetaDataObject>"#
            )
        };
        for (input, native) in [
            ("DontUse", "Version8_3_8"),
            ("Version8_2_14", "Version8_2_16"),
        ] {
            let tree = source(input);
            let state = source(native);
            let compare = |state: &str| {
                compare_content("Configuration.xml", state.as_bytes(), tree.as_bytes())
            };
            assert_eq!(compare(&state), None);
            assert!(compare(&state.replace("DontUse", "changed")).is_some());
            assert!(compare(&source("Version8_3_24")).is_some());
        }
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
    ) -> (crate::test_scratch::TestScratch, TreeComparer) {
        let root = crate::test_scratch::TestScratch::new("ibcmd-rs-stage-guard");
        let mut files = Vec::new();
        for (relative, bytes) in tree_files {
            let path = relative
                .split('/')
                .fold(root.to_path_buf(), |path, part| path.join(part));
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
            root: root.to_path_buf(),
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
        // The comparer can hold a source handle that denies removing the directory.
        (root, comparer)
    }

    fn produce(comparer: &TreeComparer, relative: &str, bytes: &[u8]) {
        let path = relative
            .split('/')
            .fold(comparer.output_root.clone(), |path, part| path.join(part));
        comparer.accept(&path, bytes).unwrap();
    }

    fn compare_stored_form(source: &str, back: &str) -> Result<Compared> {
        let path = "CommonForms/Item/Ext/Form.xml";
        let (_root, mut target) = comparer(&[(path, source.as_bytes())], &[]);
        target.comparison = Comparison::Patch {
            added: HashSet::new(),
            stored: Arc::new([(path.to_owned(), "missing input".to_owned())].into()),
        };
        produce(&target, path, back.as_bytes());
        target.finish()
    }

    fn compare_partial_form(source: &str, back: &str) -> Result<Compared> {
        let path = "CommonForms/Item/Ext/Form.xml";
        let (_root, mut target) = comparer(&[(path, source.as_bytes())], &[]);
        target.partial_inputs = Some(HashSet::from([path.to_owned()]));
        produce(&target, path, back.as_bytes());
        target.finish()
    }

    #[test]
    fn stored_and_partial_forms_resolve_typed_style_aliases() -> Result<()> {
        let source = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"
            xmlns:dcscor="http://v8.1c.ru/8.1/data-composition-system/core"
            xmlns:dcsset="http://v8.1c.ru/8.1/data-composition-system/settings"
            xmlns:xs="http://www.w3.org/2001/XMLSchema"
            xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
            xmlns:v8ui="http://v8.1c.ru/8.1/data/ui"
            xmlns:p="http://v8.1c.ru/8.1/data/ui/style">
            <Attributes><ConditionalAppearance>
            <dcsset:filter><dcsset:right xsi:type="xs:string">Text</dcsset:right></dcsset:filter>
            <dcscor:value xsi:type="v8ui:Color">p:Accent</dcscor:value>
            <dcscor:value xsi:type="v8ui:Font" ref="p:Caption"/>
            </ConditionalAppearance></Attributes></Form>"#;
        let back = source
            .replace("xmlns:p=", "xmlns:style=")
            .replace(">p:", ">style:")
            .replace("ref=\"p:", "ref=\"style:");
        let crlf = source.replace(">Text<", ">A\r\nB<");
        let lf = back.replace(">Text<", ">A\nB<");
        assert!(ibcmd_xml::appearance_styles::equivalent(
            crlf.as_bytes(),
            lf.as_bytes()
        ));
        for compare in [compare_stored_form, compare_partial_form] {
            assert!(compare(source, &back)?.differences.is_empty());
            assert!(compare(&crlf, &lf)?.differences.is_empty());
            let explicit = crlf.replace("\r\n", "&#13;\n");
            assert_eq!(compare(&explicit, &lf)?.differences.len(), 1);
            for changed in ["Caption", "Accent", "/ui/style"] {
                let result = compare(source, &back.replace(changed, "Other"))?;
                assert_eq!(result.differences.len(), 1, "{changed}");
            }
        }
        let input = source.replace(
            "</Form>",
            "<Events><Event name='OnOpen'>Old</Event><Event name='OnOpen'>Open</Event></Events></Form>",
        );
        let output = back.replace(
            "</Form>",
            "<Events><Event name='OnOpen'>Open</Event></Events></Form>",
        );
        let stored = compare_stored_form(&input, &output)?;
        assert!(stored.differences.is_empty());
        assert!(stored.warnings.join("\n").contains("Old"));
        let partial = compare_partial_form(&input, &output)?;
        assert!(matches!(&partial.differences[0].difference,
            Difference::Changed { leaves } if leaves.iter().any(|leaf| leaf.contains("Old"))));
        Ok(())
    }

    #[test]
    fn partial_and_stored_forms_share_property_order_before_and_after_rewrites() -> Result<()> {
        let source = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><ChildItems><Button name="Run" id="1"><Title> Run </Title><Enabled>true</Enabled></Button><InputField name="Cell" id="2"/></ChildItems></Form>"#;
        let back = source.replace(
            "<Title> Run </Title><Enabled>true</Enabled>",
            "<Enabled>true</Enabled><Title> Run </Title>",
        );
        let automatic = source.replace("<Title>", "<BackColor>auto</BackColor><Title>");
        let duplicate = |xml: &str| xml.replace("</Title>", "</Title><Title> Run </Title>");
        let field = r#"<InputField name="Cell" id="2"/>"#;
        let moved = back
            .replace(field, "")
            .replace("<ChildItems>", &format!("<ChildItems>{field}"));
        for compare in [compare_stored_form, compare_partial_form] {
            assert!(compare(source, &back)?.differences.is_empty());
            assert!(compare(&automatic, &back)?.differences.is_empty());
            for changed in [
                moved.clone(),
                duplicate(&back),
                back.replace(" Run ", "Run"),
                back.replace("<Enabled>true</Enabled>", ""),
            ] {
                assert_eq!(compare(source, &changed)?.differences.len(), 1);
            }
            let refused = compare(&duplicate(source), &duplicate(&back))?;
            assert_eq!(refused.differences.len(), 1);
        }
        let events =
            "<Events><Event name='OnOpen'>Old</Event><Event name='OnOpen'>Open</Event></Events>";
        let input = source.replace("</Form>", &format!("{events}</Form>"));
        let output = back.replace(
            "</Form>",
            "<Events><Event name='OnOpen'>Open</Event></Events></Form>",
        );
        let stored = compare_stored_form(&input, &output)?;
        assert!(stored.differences.is_empty());
        assert!(stored.warnings.join("\n").contains("Old"));
        let refused = compare_partial_form(&input, &output)?;
        assert!(matches!(&refused.differences[0].difference,
            Difference::Changed { leaves } if leaves.iter().any(|leaf| leaf.contains("Old"))));
        Ok(())
    }

    #[test]
    fn stored_form_query_normalizes_physical_crlf_only() -> Result<()> {
        let source = "<Form version='2.20'><Attributes><Attribute name='Rows' id='1'><Settings><QueryText>A\r\nB</QueryText><DynamicDataRead>true</DynamicDataRead></Settings></Attribute></Attributes></Form>";
        let back = source.replace("\r\n", "\n");
        for (a, b) in [(source, back.as_str()), (back.as_str(), source)] {
            assert!(compare_stored_form(a, b)?.differences.is_empty());
        }
        let changed = compare_stored_form(source, &back.replace("true", "false"))?;
        let Difference::Changed { leaves } = &changed.differences[0].difference else {
            anyhow::bail!("changed setting must be refused");
        };
        assert_eq!(leaves.len(), 1, "{leaves:?}");
        assert!(leaves[0].ends_with("/DynamicDataRead"));
        for other in ["&#13;", "&#13;\n", "\n "] {
            let changed = compare_stored_form(&source.replace("\r\n", other), &back)?;
            let Difference::Changed { leaves } = &changed.differences[0].difference else {
                anyhow::bail!("changed query must be refused");
            };
            assert!(leaves.iter().any(|leaf| leaf.ends_with("/QueryText")));
        }
        Ok(())
    }

    #[test]
    fn stored_form_compares_properties_by_name_and_keeps_every_occurrence() -> Result<()> {
        let source = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.21">
            <ChildItems><Table name="Rows" id="1"><ChildItems><InputField name="Cell" id="2">
            <Title>value</Title><ReadOnly>true</ReadOnly>
            </InputField></ChildItems></Table></ChildItems></Form>"#;
        let back = source.replace(
            "<Title>value</Title><ReadOnly>true</ReadOnly>",
            "<ReadOnly>true</ReadOnly><Title>value</Title>",
        );
        assert!(compare_stored_form(source, &back)?.differences.is_empty());
        let duplicate = source.replace("</Title>", "</Title><Title>value</Title>");
        assert_eq!(compare_stored_form(&duplicate, &back)?.differences.len(), 1);
        let changed = compare_stored_form(source, &back.replace("value", "other"))?;
        let Difference::Changed { leaves } = &changed.differences[0].difference else {
            anyhow::bail!("changed title must be refused");
        };
        assert_eq!(leaves.len(), 1, "{leaves:?}");
        assert!(leaves[0].ends_with("/Title"));
        Ok(())
    }

    #[test]
    fn partial_forms_keep_unclassified_children_in_document_order() -> Result<()> {
        for tail in ["", "<X>2</X>"] {
            let source = format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform"
                xmlns:c="http://v8.1c.ru/8.1/data-composition-system/core"
                xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
                xmlns:ui="http://v8.1c.ru/8.1/data/ui"
                xmlns:p="http://v8.1c.ru/8.1/data/ui/style">
                <Unknown><X>1</X><Y/>{tail}</Unknown>
                <Attributes><ConditionalAppearance>
                <c:value xsi:type="ui:Color">p:Accent</c:value>
                </ConditionalAppearance></Attributes></Form>"#
            );
            let moved = source.replace("<X>1</X><Y/>", "<Y/><X>1</X>");
            for back in [
                moved.clone(),
                moved
                    .replace("xmlns:p=", "xmlns:style=")
                    .replace("p:Accent", "style:Accent"),
            ] {
                let compared = compare_partial_form(&source, &back)?;
                let Difference::Changed { leaves } = &compared.differences[0].difference else {
                    anyhow::bail!("unexpected difference");
                };
                assert!(
                    leaves
                        .iter()
                        .any(|leaf| leaf.starts_with("order Form/Unknown/"))
                );
            }
        }
        Ok(())
    }

    #[test]
    fn stored_form_preserves_list_order_and_per_tag_indices() -> Result<()> {
        for (parent, first, second) in [
            ("ChildItems", "<InputField name='A'/>", "<Button name='B'/>"),
            (
                "Attributes",
                "<Attribute name='A'/>",
                "<Attribute name='B'/>",
            ),
            ("Commands", "<Command name='A'/>", "<Command name='B'/>"),
            (
                "Columns",
                "<Column name='A'/>",
                "<AdditionalColumns table='B'/>",
            ),
            ("ChoiceList", "<Item>A</Item>", "<Item>B</Item>"),
            ("Unknown", "<Value>A</Value>", "<Value>B</Value>"),
        ] {
            let form = |a: &str, b: &str| {
                format!("<Form version='2.20'><{parent}>{a}{b}</{parent}></Form>")
            };
            let lost = compare_stored_form(&form(first, second), &form(second, first))?;
            assert_eq!(lost.differences.len(), 1, "{parent}");
        }
        let a = "<Form><Unknown><X>1</X><Y/><X>2</X></Unknown></Form>";
        let b = "<Form><Unknown><Y/><X>1</X><X>2</X></Unknown></Form>";
        assert!(compare_stored_form(a, b)?.differences.is_empty());
        Ok(())
    }

    #[test]
    fn stored_forms_accept_native_rewrites_and_list_only_remaining_losses() -> Result<()> {
        let field = r#"<InputField name="Editor" id="2"/>"#;
        let source = format!(
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><Events><Event name="OnOpen">Earlier</Event><Event name="OnOpen">Open</Event></Events><ChildItems>{field}<Button name="Run" id="1"><BackColor>auto</BackColor><TextColor>#112233</TextColor></Button></ChildItems></Form>"#
        );
        let native = source
            .replace(r#"<Event name="OnOpen">Earlier</Event>"#, "")
            .replace("<BackColor>auto</BackColor>", "");
        let accepted = compare_stored_form(&source, &native)?;
        assert!(accepted.differences.is_empty());
        assert!(accepted.warnings.join("\n").contains("Earlier"));
        let events = r#"<Events><Event name="OnOpen">Open</Event></Events>"#;
        let moved = native
            .replace(events, "")
            .replace("</Form>", &format!("{events}</Form>"));
        let projected = compare_stored_form(&source, &moved)?;
        assert!(projected.differences.is_empty());
        assert!(projected.warnings.join("\n").contains("Earlier"));
        let lost = compare_stored_form(
            &source,
            &native.replace("<TextColor>#112233</TextColor>", ""),
        )?;
        let Difference::Changed { leaves } = &lost.differences[0].difference else {
            anyhow::bail!("missing property must be a changed file");
        };
        assert_eq!(leaves.len(), 1, "{leaves:?}");
        assert!(leaves[0].contains("TextColor"));
        // Per-tag indices are unchanged when different controls trade places.
        let reordered = native
            .replace(field, "")
            .replace("</ChildItems>", &format!("{field}</ChildItems>"));
        let lost = compare_stored_form(&native, &reordered)?;
        let Difference::Changed { leaves } = &lost.differences[0].difference else {
            anyhow::bail!("reordered controls must be a changed file");
        };
        assert!(leaves.iter().any(|leaf| leaf.starts_with("order ")));
        let title = native.replace("<TextColor>#112233</TextColor>", "<Title> Run </Title>");
        let trimmed = compare_stored_form(&title, &title.replace("> Run <", ">Run<"))?;
        let Difference::Changed { leaves } = &trimmed.differences[0].difference else {
            anyhow::bail!("trimmed title must be a changed file");
        };
        assert!(leaves.iter().any(|leaf| leaf.ends_with("/Title")));
        Ok(())
    }

    #[test]
    fn stored_patch_guard_refuses_all_differences_with_the_existing_advice() -> Result<()> {
        let path = "CommonForms/Item/Ext/Form.xml";
        let source = br#"<Form><ChildItems><InputField name="Editor" id="1">
            <DataPath>Object.Code</DataPath><TextColor>#112233</TextColor><Font bold="true"/>
            </InputField><LabelDecoration name="Added" id="4"/></ChildItems></Form>"#;
        let back = br#"<Form><ChildItems><InputField name="Editor" id="1">
            <DataPath>Object</DataPath><BackColor>#334455</BackColor></InputField></ChildItems></Form>"#;
        let (root, mut target) = comparer(&[(path, source)], &[]);
        let mut forms = super::super::FormImports::new(&root);
        forms.staged_readback = Some(Default::default());
        forms.record_compatibility(
            &root.join(path),
            "retained stored layout: Roles/Missing.xml",
        );
        let stored = Arc::new(forms.staged_readback.unwrap().into_inner().unwrap());
        target.comparison = Comparison::Patch {
            added: HashSet::new(),
            stored: stored.clone(),
        };
        produce(&target, path, back);
        let result = target.finish()?;
        for kind in [StageKind::Patch, StageKind::SparsePatch] {
            let text = refusal_text(kind, &root, &result.differences, result.compared, &stored);
            for detail in [
                "Roles/Missing.xml",
                "Editor",
                "DataPath",
                "TextColor",
                "Font",
                "BackColor",
                "Added",
            ] {
                assert!(text.contains(detail), "missing {detail} in {text}");
            }
            assert_eq!(text.contains("--no-verify"), kind == StageKind::Patch);
        }
        Ok(())
    }

    #[test]
    fn fresh_verification_matches_an_emptied_section_synonym_and_omitted_form_title() {
        let item = "\n  <v8:item><v8:lang>ru</v8:lang><v8:content/></v8:item>\n";
        for (path, template, property, exported) in [
            (
                "ChartsOfAccounts/Probe.xml",
                r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:v8="http://v8.1c.ru/8.1/data/core"><ChartOfAccounts><Properties><StandardTabularSections><xr:StandardTabularSection name="ExtDimensionTypes">PROPERTY</xr:StandardTabularSection></StandardTabularSections></Properties></ChartOfAccounts></MetaDataObject>"#,
                "xr:Synonym",
                "<xr:Synonym/>",
            ),
            (
                "CommonForms/Probe/Ext/Form.xml",
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core">PROPERTY<Width>10</Width></Form>"#,
                "Title",
                "",
            ),
        ] {
            let input = template.replace("PROPERTY", &format!("<{property}>{item}</{property}>"));
            let (_root, mut target) = comparer(&[(path, input.as_bytes())], &[]);
            target.comparison = Comparison::FreshImport;
            produce(
                &target,
                path,
                template.replace("PROPERTY", exported).as_bytes(),
            );
            assert!(target.finish().unwrap().differences.is_empty(), "{path}");
        }
    }

    #[test]
    fn fresh_chart_verification_requires_the_text_without_a_language() {
        let path = "ChartsOfAccounts/Probe.xml";
        let empty = "<v8:item><v8:lang>ru</v8:lang><v8:content/></v8:item>";
        let keep = "<v8:item><v8:lang/><v8:content>Keep</v8:content></v8:item>";
        let xml = format!(
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:v8="http://v8.1c.ru/8.1/data/core"><ChartOfAccounts><Properties><Comment></Comment><StandardTabularSections><xr:StandardTabularSection name="ExtDimensionTypes"><xr:Synonym>{empty}{keep}</xr:Synonym></xr:StandardTabularSection></StandardTabularSections></Properties></ChartOfAccounts></MetaDataObject>"#
        );
        let expected = xml
            .replace(empty, "")
            .replace("<Comment></Comment>", "<Comment/>");
        for (output, accepted) in [
            (expected.clone(), true),
            (expected.replace(keep, ""), false),
            (
                expected.replace("<Comment/>", "<Comment>Edit</Comment>"),
                false,
            ),
        ] {
            let (_root, mut target) = comparer(&[(path, xml.as_bytes())], &[]);
            target.comparison = Comparison::FreshImport;
            produce(&target, path, output.as_bytes());
            assert_eq!(target.finish().unwrap().differences.is_empty(), accepted);
        }
    }

    #[test]
    fn target_selection_never_uses_import_rewrites() {
        const PATH: &str = "CommonForms/Test/Ext/Form.xml";
        for (tree, state) in [
            (
                r#"<Events><Event name="OnOpen">Old</Event><Event name="OnOpen">First</Event></Events>"#,
                r#"<Events><Event name="OnOpen">First</Event></Events>"#,
            ),
            ("<Button><BackColor>auto</BackColor></Button>", "<Button/>"),
            (
                "<UseAlways><Field>~L.F~L.G</Field><Field>L.F</Field></UseAlways>",
                "<UseAlways><Field>L.F</Field></UseAlways>",
            ),
            (
                r#"<Commands><Command name="Run"><Action callType="After">First</Action></Command></Commands>"#,
                r#"<Commands><Command name="Run"><Action>First</Action></Command></Commands>"#,
            ),
        ] {
            let form = |content: &str| {
                xml(&format!(
                    r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">{content}</Form>"#
                ))
            };
            let (tree, state) = (form(tree), form(state));
            assert_eq!(compare_content(PATH, &state, &tree), None);
            let (_root, mut comparer) = comparer(&[(PATH, &tree)], &[]);
            comparer.comparison = Comparison::Select;
            produce(&comparer, PATH, &state);
            let result = comparer.finish().unwrap();
            assert_eq!(result.differences.len(), 1);
            assert!(result.warnings.is_empty());
        }
    }

    #[test]
    fn unchanged_import_keeps_the_descriptor_interface_and_help() -> Result<()> {
        use super::super::{
            PreparedMetadataBodyStage, PreparedMetadataObjectStage, delta_stage, override_stage,
        };
        use crate::metadata_model::{DescriptorContext, compile_descriptor};
        use crate::module_blob::{
            InterfaceAssetSource, deflate_raw, pack_interface_asset_blob,
            parse_simple_metadata_xml_properties,
        };
        use ibcmd_metadata_model::metadata_model::compile_changed_descriptor;

        let chart = "ChartsOfAccounts/CorpusAccounts.xml";
        let interface = "Subsystems/S/Ext/CommandInterface.xml";
        let xml = include_str!(
            "../../tests/fixtures/native-evidence/8.3.27.2214/register-generated-types/native/ChartsOfAccounts/CorpusAccounts.xml"
        );
        let section = xml.find("<xr:StandardTabularSection ").unwrap();
        let start = section + xml[section..].find("<xr:Synonym>").unwrap();
        let end = start + xml[start..].find("</xr:Synonym>").unwrap() + "</xr:Synonym>".len();
        assert!(xml[start..end].contains("<v8:lang/>"));
        let mut exported = xml.to_string();
        exported.replace_range(start..end, "<xr:Synonym/>");
        let cmi = r#"<CommandInterface xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" version="2.20"><GroupsOrder><Group>00000000-0000-0000-0000-000000000000</Group><Group>NavigationPanelOrdinary</Group></GroupsOrder></CommandInterface>"#;
        let no_nil = cmi.replace("<Group>00000000-0000-0000-0000-000000000000</Group>", "");
        let (root, mut target) =
            comparer(&[(chart, xml.as_bytes()), (interface, cmi.as_bytes())], &[]);
        target.comparison = Comparison::Select;
        produce(&target, chart, exported.as_bytes());
        produce(&target, interface, no_nil.as_bytes());
        let result = target.finish()?;
        assert_eq!(result.differences.len(), 2);

        fs::write(
            root.join("Configuration.xml"),
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20"><Configuration uuid="11111111-1111-4111-8111-111111111111"><Properties><Name>Test</Name><CompatibilityMode>Version8_3_27</CompatibilityMode></Properties><ChildObjects><ChartOfAccounts>CorpusAccounts</ChartOfAccounts></ChildObjects></Configuration></MetaDataObject>"#,
        )?;
        let context = DescriptorContext::new(&root, "2.20")?;
        let descriptor = root.join(chart);
        let properties = parse_simple_metadata_xml_properties(xml.as_bytes())?;
        let id = properties.uuid.clone();
        let kind = &properties.kind;
        let base = compile_descriptor(kind, &descriptor, exported.as_bytes(), &context)?;
        let compiled = compile_changed_descriptor(kind, &descriptor, xml.as_bytes(), &context)?;
        assert_eq!(compiled, base);
        let localized = xml.replacen("<v8:lang/>", "<v8:lang>en</v8:lang>", 1);
        assert_ne!(
            compile_changed_descriptor(kind, &descriptor, localized.as_bytes(), &context)?,
            base
        );
        let unknown = xml.replacen("<v8:lang/>", r#"<v8:lang extra="keep"/>"#, 1);
        assert!(
            compile_changed_descriptor(kind, &descriptor, unknown.as_bytes(), &context).is_err()
        );
        let mut accounts = PreparedMetadataObjectStage {
            object_id: id.clone(),
            kind: properties.kind.clone(),
            xml: descriptor,
            properties,
            metadata_plain_bytes: compiled.len(),
            metadata_blob: deflate_raw(&compiled)?,
            metadata_blob_sha256: String::new(),
            body_rows: Vec::new(),
        };
        let pack = |xml: &str| {
            pack_interface_asset_blob(InterfaceAssetSource::CommandInterface, xml.as_bytes(), None)
        };
        let properties = parse_simple_metadata_xml_properties(
            br#"<MetaDataObject version="2.20"><Subsystem uuid="bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb"><Properties><Name>S</Name></Properties></Subsystem></MetaDataObject>"#,
        )?;
        let body = |suffix: &str, path: &str, blob: Vec<u8>| PreparedMetadataBodyStage {
            body_id: format!("{}.{suffix}", properties.uuid),
            path: root.join(path),
            blob,
            blob_sha256: String::new(),
        };
        let help = body(
            "0",
            "Subsystems/S/Ext/Help.xml",
            deflate_raw(b"unchanged help")?,
        );
        let commands = body("1", interface, pack(cmi)?.blob);
        let stored = HashMap::from([
            (id.clone(), Arc::new(deflate_raw(&base)?)),
            (commands.body_id.clone(), Arc::new(pack(&no_nil)?.blob)),
            (help.body_id.clone(), Arc::new(help.blob.clone())),
        ]);
        let mut subsystem = PreparedMetadataObjectStage {
            object_id: properties.uuid.clone(),
            kind: properties.kind.clone(),
            xml: root.join("Subsystems/S.xml"),
            properties,
            metadata_plain_bytes: 0,
            metadata_blob: Vec::new(),
            metadata_blob_sha256: String::new(),
            body_rows: vec![commands, help],
        };
        let mut overrides = override_stage::Plan::default();
        overrides.changed.push((id.clone(), chart.into()));
        // Exercise the override's own context. A regular patch descriptor
        // would keep the empty language, and a skipped compile would give no row.
        let ordinary = compile_descriptor(&accounts.kind, &accounts.xml, xml.as_bytes(), &context)?;
        assert_ne!(ordinary, base);
        let patched = deflate_raw(&ordinary)?;
        let built = override_stage::build(
            &override_stage::Tree {
                root: &root,
                platform: None,
                version: Some("2.20"),
                database: "",
            },
            &SqlExec::detached("no database"),
            &overrides,
            &[],
            &|_| Some(patched.clone()),
        )?;
        assert_eq!(built.descriptors[&id].blob, accounts.metadata_blob);
        let delta_stage::Outcome::Active(mut delta) = delta_stage::plan_for_comparison(
            &root,
            &[&accounts.xml, &subsystem.xml],
            &mut overrides,
            &BTreeMap::new(),
            TargetComparison {
                differences: result.differences,
                compared: result.compared,
                identical: result.identical,
                seconds: 0.0,
            },
        )?
        else {
            panic!("both XML files have owners");
        };
        let built = HashSet::from([id]);
        let no_update = |_: &str| delta_stage::Pending::No;
        let mut edited = subsystem.clone();
        let help_id = edited.body_rows[1].body_id.clone();
        edited.body_rows[1].blob = deflate_raw(b"edited help")?;
        assert!(!delta.trim_object(&root, &mut accounts, &built, &no_update, Some(&stored)));
        assert!(!delta.trim_object(&root, &mut subsystem, &built, &no_update, Some(&stored)));
        assert!(delta.trim_object(&root, &mut edited, &built, &no_update, Some(&stored)));
        assert_eq!(edited.body_rows.len(), 1);
        assert_eq!(edited.body_rows[0].body_id, help_id);
        Ok(())
    }

    const FORM_ID: &str = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";

    fn form_delta(
        version: &str,
        source: &str,
        export: &str,
        base: &[u8],
    ) -> Result<Option<Vec<u8>>> {
        form_delta_with_module(version, source, export, base, None)
    }

    fn form_delta_with_module(
        version: &str,
        source: &str,
        export: &str,
        base: &[u8],
        module: Option<&[u8]>,
    ) -> Result<Option<Vec<u8>>> {
        use super::super::{
            PreparedMetadataObjectStage, StageAdditions, bulk_stage_rows, delta_stage,
            mssql_compile_axes_from_metadata_xml, offline_compile,
            parse_simple_metadata_xml_properties, prepare_form_body_row,
        };
        const PATH: &str = "CommonForms/Test/Ext/Form.xml";
        let mut files = vec![(PATH, source.as_bytes())];
        if let Some(text) = module {
            files.push(("CommonForms/Test/Ext/Form/Module.bsl", text));
        }
        let (root, mut target) = comparer(&files, &[]);
        target.comparison = Comparison::Select;
        produce(&target, PATH, export.as_bytes());
        let result = target.finish()?;
        let metadata = root.join("CommonForms/Test.xml");
        let descriptor = format!(
            r#"<MetaDataObject version="{version}"><CommonForm uuid="{FORM_ID}"><Properties><Name>Test</Name><FormType>Managed</FormType></Properties></CommonForm></MetaDataObject>"#
        );
        fs::write(&metadata, &descriptor)?;
        let delta_stage::Outcome::Active(mut delta) = delta_stage::plan_for_comparison(
            &root,
            &[&metadata],
            &mut Default::default(),
            &BTreeMap::new(),
            TargetComparison {
                differences: result.differences,
                compared: result.compared,
                identical: result.identical,
                seconds: 0.0,
            },
        )?
        else {
            panic!("the form owns its layout");
        };
        let body_id = format!("{FORM_ID}.0");
        let folder = scratch("form-base-rows");
        fs::write(folder.join(format!("{body_id}__part0.bin")), base)?;
        let stored = super::super::folder_part0_rows(&folder)?
            .into_iter()
            .map(|(name, bytes)| (name, Arc::new(bytes)))
            .collect();
        delta.check_form_slots(&root, [PATH], None, &BTreeMap::new(), Some(&stored))?;
        let hidden = !delta_stage::default_handler_slots(base);
        let prepares = delta.prepares(&root, &metadata);
        assert_eq!(prepares, hidden || source != export || module.is_some());
        if !prepares {
            return Ok(None);
        }
        let properties = parse_simple_metadata_xml_properties(descriptor.as_bytes())?;
        let axes = mssql_compile_axes_from_metadata_xml(descriptor.as_bytes())?;
        let rows = HashMap::from([(body_id.clone(), base.to_vec())]);
        let forms = delta.form_imports(&root, &crate::source::scan_sources(&root)?);
        let body_rows = offline_compile::with_test_rows(&root, rows, |sql| {
            prepare_form_body_row(
                sql,
                "",
                &metadata,
                descriptor.as_bytes(),
                &properties,
                None,
                &axes,
                Some(super::super::FormWarnings::Patch(&forms)),
            )
        })?;
        assert_eq!(body_rows.len(), 1);
        let mut object = PreparedMetadataObjectStage {
            object_id: FORM_ID.into(),
            kind: properties.kind.clone(),
            xml: metadata,
            properties,
            metadata_plain_bytes: 1,
            metadata_blob: vec![1],
            metadata_blob_sha256: String::new(),
            body_rows,
        };
        let keep = delta.trim_object(
            &root,
            &mut object,
            &HashSet::new(),
            &|_| delta_stage::Pending::No,
            Some(&stored),
        );
        let objects = keep.then_some(object).into_iter().collect::<Vec<_>>();
        let additions = StageAdditions::default();
        let rows = bulk_stage_rows(&objects, &[], b"versions", &additions, false);
        assert_eq!(rows.len(), 1 + usize::from(keep));
        assert_eq!(rows.last().unwrap().file_name, "versions");
        if keep {
            assert_eq!(rows[0].file_name, body_id);
        }

        let mut warning = None;
        let diff = compare_import_content(PATH, export.as_bytes(), source.as_bytes(), &mut warning);
        assert_eq!(diff, None, "{source}");
        let mut warnings = forms.warnings_for(|_| true);
        merge_form_warnings(&mut warnings, warning.into_iter().collect());
        let reset = hidden && keep && delta_stage::default_handler_slots(rows[0].blob);
        let retained = hidden && !reset && source == export;
        assert_eq!(
            warnings.len(),
            usize::from(reset || retained || source.contains("Old"))
        );
        if reset || retained {
            assert!(warnings[0].contains(PATH) && warnings[0].contains("After"));
            assert_eq!(warnings[0].contains("Before"), reset);
        }
        assert_eq!(
            warnings.iter().any(|s| s.contains("Old")),
            source.contains("Old")
        );
        Ok(keep.then(|| rows[0].blob.to_vec()))
    }

    fn check_handler_slot(blob: &[u8], event: bool, after: bool) -> Result<()> {
        use ibcmd_1c_text::brace_list::fields;
        use ibcmd_form_schema::{FormCommandSchema as Command, FormRootPropertyBagSchema as Bag};
        let body = crate::module_blob::parse_form_body_blob(blob)?;
        if event {
            let (root, _) = fields(&body.layout, 0).unwrap();
            let at = Bag::FIRST_ENTRY_SLOT + 2 * root[Bag::COUNT_SLOT].parse::<usize>()?;
            let bindings = ibcmd_form_body::parse_form_event_block(root[at]).unwrap();
            assert_eq!(bindings.len(), 1);
            assert_eq!(bindings[0].handler, "First");
            assert_eq!(bindings[0].code, u8::from(after));
        } else {
            let (commands, _) = fields(&body.trailing[2], 0).unwrap();
            let (record, _) = fields(commands[2], 0).unwrap();
            let code = Command::PRIMARY_ACTION_CALL_TYPE_SLOT;
            let count = Command::ACTION_BINDING_COUNT_SLOT;
            assert_eq!(record[code], "0");
            if after {
                assert_eq!(record[8], r#""""#);
                assert_eq!(record[count], "2");
                assert_eq!(record[code + 1], r#""First""#);
                assert_eq!(record[code + 2], "1");
            } else {
                assert_eq!(record[8], r#""First""#);
                assert_eq!(record[count], "1");
            }
        }
        Ok(())
    }

    #[test]
    fn writer_refusal_keeps_only_a_proven_unchanged_form() -> Result<()> {
        let xml = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><AutoCommandBar name="FormCommandBar" id="-1"/><Events><Event name="OnOpen" callType="After">First</Event></Events></Form>"#;
        let stored = ibcmd_form_writer::pack_native_form_body_blob_through(
            xml.as_bytes(),
            None,
            None,
            None,
        )?;
        // Simulate a contextual export with a binding the source writer
        // cannot resolve. Only the matching layout may keep the stored row.
        let export = xml.replace(r#" callType="After""#, "").replace(
            "</Form>",
            r#"<ChildItems><InputField name="Field" id="1"><DataPath>Missing</DataPath></InputField></ChildItems></Form>"#,
        );
        assert!(form_delta("2.20", &export, &export, &stored.blob)?.is_none());
        let module = b"Procedure First()\r\nEndProcedure\r\n";
        let updated = form_delta_with_module("2.20", &export, &export, &stored.blob, Some(module))?
            .expect("the module edit must be staged");
        check_handler_slot(&updated, true, true)?;
        assert!(
            crate::module_blob::parse_form_body_blob(&updated)?
                .module_text
                .contains("Procedure First()")
        );
        let edited = export.replace("First", "Changed");
        let error = form_delta("2.20", &edited, &export, &stored.blob).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("cannot compile implicit handler slots")
        );
        Ok(())
    }

    #[test]
    fn delta_stages_changed_slots_and_keeps_identical_reimports() -> Result<()> {
        use super::super::delta_stage::default_handler_slots;

        for version in ["2.20", "2.21"] {
            for (event, holder, tag) in [
                (
                    true,
                    "<Events>{bindings}</Events>",
                    r#"Event name="OnOpen""#,
                ),
                (
                    false,
                    r#"<Commands><Command name="Run" id="1000001">{bindings}</Command></Commands>"#,
                    "Action",
                ),
            ] {
                let end = if event { "Event" } else { "Action" };
                let form = |bindings: &str| {
                    let content = holder.replace("{bindings}", bindings);
                    format!(
                        r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="{version}"><AutoCommandBar name="FormCommandBar" id="-1"/>{content}</Form>"#
                    )
                };
                // The native fixture exports both stored slots without callType.
                let export = form(&format!("<{tag}>First</{end}>"));
                let before = form(&format!(r#"<{tag} callType="Before">First</{end}>"#));
                let after = form(&format!(r#"<{tag} callType="After">First</{end}>"#));
                let duplicate = form(&format!("<{tag}>Old</{end}><{tag}>First</{end}>"));
                let initial = ibcmd_form_writer::pack_native_form_body_blob_through(
                    before.as_bytes(),
                    None,
                    None,
                    None,
                )?;
                check_handler_slot(&initial.blob, event, false)?;
                assert!(default_handler_slots(&initial.blob));
                let changed = form_delta(version, &after, &export, &initial.blob)?.unwrap();
                check_handler_slot(&changed, event, true)?;
                assert!(!default_handler_slots(&changed));
                // Removing callType makes the file byte-identical to the export.
                let implicit = form_delta(version, &export, &export, &changed)?.unwrap();
                check_handler_slot(&implicit, event, false)?;
                assert!(form_delta(version, &export, &export, &implicit)?.is_none());
                let both_after = form(&format!(
                    r#"<{tag} callType="After">Old</{end}><{tag} callType="After">First</{end}>"#
                ));
                assert!(form_delta(version, &both_after, &export, &changed)?.is_none());
                // Two implicit Before handlers must replace the old After even
                // though both projections say First. Only the repeat is a no-op.
                let reset = form_delta(version, &duplicate, &export, &changed)?.unwrap();
                check_handler_slot(&reset, event, false)?;
                assert!(form_delta(version, &duplicate, &export, &reset)?.is_none());

                let unknown = after.replace(r#"callType="After""#, "callType = 'Unknown'");
                let error = form_delta(version, &unknown, &export, &reset).unwrap_err();
                assert!(
                    error
                        .to_string()
                        .contains("cannot compile explicit handler slots")
                );
            }
        }
        Ok(())
    }

    #[test]
    fn fresh_import_derives_the_nested_bar_from_the_source_configuration() {
        const PATH: &str = "CommonForms/Test/Ext/Form.xml";
        let form = |version: &str, services: &str| {
            xml(&format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="{version}">
                <ChildItems><GanttChartField name="Graph" id="1"><Table name="Grid" id="2">
                {services}<ExtendedTooltip name="Tip" id="4"/></Table></GanttChartField>
                <LabelField name="Last" id="17"/></ChildItems>
                <Attributes><Attribute name="Rows" id="30"/></Attributes></Form>"#
            ))
        };
        let menu = r#"<ContextMenu name="Menu" id="3"/>"#;
        for (version, script, suffix) in [
            ("2.21", "English", "CommandBar"),
            ("2.22", "Russian", "КоманднаяПанель"),
        ] {
            let config = xml(&format!(
                "<MetaDataObject><Configuration><Properties><ScriptVariant>{script}</ScriptVariant></Properties></Configuration></MetaDataObject>"
            ));
            let source = form(version, menu);
            let services = format!(
                r#"<ShowCommandBar>auto</ShowCommandBar>{menu}<AutoCommandBar name="Grid{suffix}" id="18"/>"#
            );
            for (output, accepted) in [
                (services.clone(), true),
                (
                    services.replace(&format!("Grid{suffix}"), "WrongBar"),
                    false,
                ),
                (services.replace("18", "19"), false),
                (services.replace("auto", "true"), false),
                (services.replace("Menu\"", "Changed\""), false),
            ] {
                let (_root, mut target) =
                    comparer(&[("Configuration.xml", &config), (PATH, &source)], &[]);
                target.comparison = Comparison::FreshImport;
                produce(&target, "Configuration.xml", &config);
                produce(&target, PATH, &form(version, &output));
                assert_eq!(
                    target.finish().unwrap().differences.is_empty(),
                    accepted,
                    "{output}"
                );
            }
        }
    }

    #[test]
    fn only_fresh_forms_receive_an_ordinary_generated_bar() {
        const PATH: &str = "CommonForms/Test/Ext/Form.xml";
        let config = xml(
            "<MetaDataObject><Configuration><Properties><ScriptVariant>English</ScriptVariant></Properties></Configuration></MetaDataObject>",
        );
        let form = |bar: &str| {
            xml(&format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.21"><ChildItems><Table name="Grid" id="0"><ContextMenu name="Menu" id="3"/>{bar}</Table></ChildItems></Form>"#
            ))
        };
        let input = form("");
        let bar = r#"<AutoCommandBar name="GridCommandBar" id="4"/>"#;
        for (mode, accepted) in [
            (Comparison::BaseFree, true),
            (Comparison::Retained(Arc::new(Bindings::default())), true),
            (
                Comparison::Patch {
                    added: HashSet::from([PATH.to_owned()]),
                    stored: Arc::default(),
                },
                true,
            ),
            (
                Comparison::Patch {
                    added: HashSet::new(),
                    stored: Arc::default(),
                },
                false,
            ),
            (Comparison::Select, false),
            (Comparison::Verify, false),
        ] {
            let (_root, mut target) =
                comparer(&[("Configuration.xml", &config), (PATH, &input)], &[]);
            target.comparison = mode;
            produce(&target, "Configuration.xml", &config);
            produce(&target, PATH, &form(bar));
            assert_eq!(target.finish().unwrap().differences.is_empty(), accepted);
        }
    }

    #[test]
    fn fresh_form_import_checks_the_derived_table_bar_in_both_guards() {
        const PATH: &str = "CommonForms/Test/Ext/Form.xml";
        let form = |show: &str| {
            xml(&format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.22"><ChildItems><GanttChartField name="Chart" id="1"><Table name="Grid" id="2"><CommandBarLocation>Bottom</CommandBarLocation><DataPath>Rows</DataPath>{show}<ContextMenu name="Menu" id="3"/></Table></GanttChartField></ChildItems></Form>"#
            ))
        };
        let source = form("");
        for (value, matches) in [("true", true), ("false", false), ("auto", false)] {
            let state = form(&format!("<ShowCommandBar>{value}</ShowCommandBar>"));
            let (_root, comparer) = comparer(&[(PATH, &source)], &[]);
            produce(&comparer, PATH, &state);
            assert_eq!(comparer.finish().unwrap().differences.is_empty(), matches);
            assert_eq!(
                strict_import_content_equal(PATH, &state, &source, &mut None),
                matches
            );
        }
    }

    #[test]
    fn partial_form_compares_the_title_in_export_order_without_losing_data() {
        const PATH: &str = "Catalogs/Items/Forms/Edit/Ext/Form.xml";
        let scope = "<UseForFoldersAndItems>Items</UseForFoldersAndItems>";
        let title = "<Title><v8:item><v8:lang>ru</v8:lang><v8:content>Edited</v8:content></v8:item></Title>";
        for version in ["2.20", "2.21", "2.22"] {
            let form = |properties: &str| {
                format!(
                    r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="{version}">{properties}<AutoCommandBar name="Bar" id="-1"/></Form>"#
                )
            };
            let source = form(&format!("{scope}\r\n\t{title}"));
            let state = form(&format!("{title}{scope}"));
            let accepted = |input: &str, output: &str| {
                let (_root, mut partial) = comparer(&[(PATH, input.as_bytes())], &[]);
                partial.partial_inputs = Some(HashSet::from([PATH.to_owned()]));
                produce(&partial, PATH, output.as_bytes());
                partial.finish().unwrap().differences.is_empty()
            };
            assert!(accepted(&source, &state));
            assert!(!accepted(&source, &state.replace("Edited", "Edited ")));
            assert!(!accepted(&source, &state.replace(">Items<", ">Folders<")));
            assert!(!accepted(&source, &state.replace(title, "")));
            assert!(!accepted(
                &form(&format!("{scope}{title}{title}")),
                &form(&format!("{title}{scope}{title}")),
            ));
        }
    }

    #[test]
    fn managed_form_slots_only_project_the_source_and_report_each_loss_once() {
        const PATH: &str = "CommonForms/Test/Ext/Form.xml";
        let form = |actions: &str, events: &str| {
            xml(&format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">{events}<Commands><Command name="Run">{actions}</Command></Commands></Form>"#
            ))
        };
        let check = |source: &[u8], state: &[u8]| {
            let (_root, comparer) = comparer(&[(PATH, source)], &[]);
            produce(&comparer, PATH, state);
            let result = comparer.finish().unwrap();
            let mut warning = None;
            assert_eq!(
                strict_import_content_equal(PATH, state, source, &mut warning),
                result.differences.is_empty()
            );
            assert_eq!(warning.as_slice(), result.warnings.as_slice());
            result
        };
        let source = form("<Action>Old</Action><Action>New</Action>", "");
        let state = form("<Action>New</Action>", "");
        let (_root, mut partial) = comparer(&[(PATH, &source)], &[]);
        partial.partial_inputs = Some(HashSet::from([PATH.to_owned()]));
        produce(&partial, PATH, &state);
        let refused = partial.finish().unwrap();
        assert_eq!(refused.differences.len(), 1);
        assert!(matches!(&refused.differences[0].difference,
            Difference::Changed { leaves } if leaves.iter().any(|s| s.contains("Old"))));
        let result = check(&source, &state);
        assert!(result.differences.is_empty());
        assert_eq!(result.warnings.len(), 1);
        for part in [PATH, "Run", "Old"] {
            assert!(result.warnings[0].contains(part));
        }
        assert!(!result.warnings[0].contains("New"));
        let changed = form("<Action>New</Action>", "<AutoTitle>false</AutoTitle>");
        for (input, output) in [(&source, &changed), (&state, &source)] {
            let result = check(input, output);
            assert_eq!(result.differences.len(), 1);
            assert!(result.warnings.is_empty());
        }

        let both = form(
            r#"<Action callType="Before">First</Action><Action callType="After">Last</Action>"#,
            "",
        );
        let kept = form("<Action>First</Action><Action>Last</Action>", "");
        for (input, output) in [(&both, &kept), (&state, &state)] {
            let result = check(input, output);
            assert!(result.differences.is_empty());
            assert!(result.warnings.is_empty());
        }
        assert_eq!(
            check(&both, &form("<Action>Last</Action>", ""))
                .differences
                .len(),
            1
        );

        let events = r#"<Events><Event name="OnOpen">Earlier</Event><Event name="OnOpen">Open</Event></Events>"#;
        let last = r#"<Events><Event name="OnOpen">Open</Event></Events>"#;
        let button = "<ChildItems><Button><BackColor>auto</BackColor></Button></ChildItems>";
        let plain = "<ChildItems><Button/></ChildItems>";
        for (actions, kept, before, after, lost) in [
            (
                "<Action>Old</Action><Action>New</Action>",
                "<Action>New</Action>",
                "",
                "",
                "Old",
            ),
            ("", "", events, last, "Earlier"),
        ] {
            let input = form(actions, &format!("{before}{button}"));
            let output = form(kept, &format!("{after}{plain}"));
            let result = check(&input, &output);
            assert!(result.differences.is_empty());
            assert_eq!(result.warnings.len(), 1);
            assert!(result.warnings[0].contains(lost));
            let changed = form(kept, &format!("{after}{plain}<AutoTitle>false</AutoTitle>"));
            let refused = check(&input, &changed);
            assert_eq!(refused.differences.len(), 1);
            assert!(refused.warnings.is_empty());
        }
        let separate = r#"<Events><Event name="OnOpen" callType="Before">Earlier</Event><Event name="OnOpen" callType="After">Open</Event></Events>"#;
        let input = form("", &format!("{separate}{button}"));
        let kept = check(&input, &form("", &format!("{events}{plain}")));
        assert!(kept.differences.is_empty());
        assert!(kept.warnings.is_empty());
        let missing = check(&input, &form("", &format!("{last}{plain}")));
        assert_eq!(missing.differences.len(), 1);
        assert!(missing.warnings.is_empty());

        let versionless = check(
            &xml(&format!("<Form>{events}</Form>")),
            &xml(&format!("<Form>{last}</Form>")),
        );
        assert!(versionless.differences.is_empty());
        assert_eq!(versionless.warnings.len(), 1);
        assert!(versionless.warnings[0].contains("Earlier"));
        let event_only = check(&form("", events), &form("", last));
        assert!(event_only.differences.is_empty());
        assert_eq!(event_only.warnings.len(), 1);
        assert!(event_only.warnings[0].contains("Earlier"));
        let result = check(
            &form("<Action>Old</Action><Action>New</Action>", events),
            &form("<Action>New</Action>", last),
        );
        assert!(result.differences.is_empty());
        assert_eq!(result.warnings.len(), 1);
        for part in ["OnOpen", "Earlier", "Run", "Old"] {
            assert!(result.warnings[0].contains(part));
        }
    }

    #[test]
    fn stage_guard_checks_scanned_hashes_and_semantic_xml_against_the_held_original() {
        const FILE: &str = "Catalogs/A.xml";
        let contents = xml("<Root><Title>A</Title></Root>");
        let (_root, mut comparer) = comparer(&[(FILE, &contents)], &[]);
        let held = crate::mssql_source_change::HeldSourceRoot::open_compiler_operation(
            &comparer.tree_root,
        )
        .unwrap();
        let original = MetadataSourceContext::with_original_source(Arc::new(held));
        let mut wrong_hash = TreeComparer::new(
            &comparer.output_root,
            &comparer.tree_root,
            vec![(FILE.to_string(), Some(sha256_hex(b"different file")))],
            &[],
        );
        let error = wrong_hash.bind_original(&original).unwrap_err();
        assert!(error.to_string().contains(FILE));

        let mut missing =
            TreeComparer::new(&comparer.output_root, &comparer.tree_root, vec![], &[]);
        assert!(
            missing
                .bind_original(&original)
                .unwrap_err()
                .to_string()
                .contains(FILE)
        );

        let mut extra = TreeComparer::new(
            &comparer.output_root,
            &comparer.tree_root,
            vec![
                (FILE.to_string(), Some(sha256_hex(&contents))),
                ("Catalogs/B.xml".to_string(), Some(sha256_hex(&contents))),
            ],
            &[],
        );
        assert!(
            extra
                .bind_original(&original)
                .unwrap_err()
                .to_string()
                .contains("extra files")
        );

        comparer.bind_original(&original).unwrap();
        produce(&comparer, FILE, &xml("<Root>\n  <Title>A</Title>\n</Root>"));
        let result = comparer.finish().unwrap();
        assert_eq!(result.identical, 1);
        assert!(result.differences.is_empty());
        original.require_original_unchanged().unwrap();
    }

    #[test]
    fn stage_guard_keeps_matching_files_digest_only() {
        #[derive(Debug)]
        struct DigestOnlyOriginal {
            root: PathBuf,
            digest: [u8; 32],
        }

        impl crate::module_blob::OriginalSourceTree for DigestOnlyOriginal {
            fn canonical_root(&self) -> &Path {
                &self.root
            }

            fn original_digests(&self) -> Option<ibcmd_metadata_blob::OriginalSourceDigests<'_>> {
                Some(Box::new(std::iter::once(("Catalogs/A.xml", &self.digest))))
            }

            fn read_original_path(&self, path: &Path) -> Result<Arc<Vec<u8>>> {
                anyhow::bail!("comparison should not read the body of {}", path.display())
            }

            fn require_unchanged(&self) -> Result<()> {
                Ok(())
            }
        }

        let contents = xml("<Root/>");
        let (_root, mut comparer) = comparer(&[("Catalogs/A.xml", &contents)], &[]);
        let original = MetadataSourceContext::with_original_source(Arc::new(DigestOnlyOriginal {
            root: fs::canonicalize(&comparer.tree_root).unwrap(),
            digest: Sha256::digest(&contents).into(),
        }));
        comparer.bind_original(&original).unwrap();
        produce(&comparer, "Catalogs/A.xml", &contents);
        assert_eq!(comparer.finish().unwrap().identical, 1);
    }

    #[test]
    fn stage_guard_checks_an_explicit_file_under_a_directory_the_walk_skips() {
        const FILE: &str = "Catalogs/target/Ext/ObjectModule.bsl";
        let contents = b"original module";
        let (_root, comparer) = comparer(&[(FILE, contents)], &[]);
        let held = crate::mssql_source_change::HeldSourceRoot::open_compiler_operation(
            &comparer.tree_root,
        )
        .unwrap();
        let original = MetadataSourceContext::with_original_source(Arc::new(held));
        let mut walk = TreeComparer::new(&comparer.output_root, &comparer.tree_root, vec![], &[]);
        walk.bind_original(&original).unwrap();

        let mut explicit = TreeComparer::new(
            &comparer.output_root,
            &comparer.tree_root,
            vec![(FILE.to_string(), Some(sha256_hex(b"different module")))],
            &[FILE.to_string()],
        );
        assert!(
            explicit
                .bind_original(&original)
                .unwrap_err()
                .to_string()
                .contains(FILE)
        );
    }

    #[test]
    fn held_selection_compares_original_bytes_not_a_reopened_source_path() {
        let relative = "CommonModules/Owner/Ext/Module.bsl";
        let (_scratch, old) = comparer(&[(relative, b"old\n")], &[relative]);
        let held = BTreeMap::from([(relative.to_owned(), Arc::new(b"old\n".to_vec()))]);
        let checked = TreeComparer::held(
            &old.output_root,
            &old.tree_root,
            &held,
            &[relative.to_owned()],
        );
        fs::write(old.tree_root.join(relative), b"new\n").unwrap();
        produce(&checked, relative, b"new\n");
        let outcome = checked.finish().unwrap();
        assert_eq!(outcome.compared, 1);
        assert_eq!(outcome.differences.len(), 1);
        assert!(matches!(
            outcome.differences[0].difference,
            Difference::Changed { .. }
        ));
    }

    #[test]
    fn the_comparer_sorts_out_identical_changed_missing_and_extra_files() {
        let (_root, comparer) = comparer(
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
        let (root, _) = comparer(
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
        let (root, _) = comparer(
            &[
                ("Configuration.xml", b"<a/>"),
                ("Catalogs/A.xml", b"<a><x>1</x></a>"),
                ("Catalogs/Gone.xml", b"<gone/>"),
                ("README.md", b"not part of the configuration"),
            ],
            &[],
        );
        let walked = source_listing::walk(&root).unwrap();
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
        let (root, _) = comparer(files, &[]);
        let walked = source_listing::walk(&root).unwrap();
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
            let (root, _) = comparer(&[(&changed, b"<old/>"), (&missing, b"<missing/>")], &[]);
            let walked = source_listing::walk(&root).unwrap();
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
        let (_root, comparer) = comparer(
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
        let text = refusal_text(
            StageKind::Patch,
            Path::new("C:\\tree"),
            &differences,
            100,
            &BTreeMap::new(),
        );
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
    fn only_stored_forms_escape_the_refusal_limit() {
        let differences = (0..LISTED_FILES + 2)
            .map(|index| FileDifference {
                path: format!("CommonForms/F{index:03}/Ext/Form.xml"),
                difference: Difference::OnlyInTree,
            })
            .collect::<Vec<_>>();
        let stored = differences.last().unwrap().path.clone();
        let reasons = [(stored.clone(), "Roles/Missing.xml".to_owned())].into();
        let text = refusal_text(
            StageKind::Patch,
            Path::new("t"),
            &differences,
            100,
            &reasons,
        );
        assert!(text.contains(&stored) && text.contains("Roles/Missing.xml"));
        assert!(!text.contains(&differences[LISTED_FILES].path));
    }

    #[test]
    fn a_long_list_of_files_is_cut() {
        let differences = (0..LISTED_FILES + 7)
            .map(|index| FileDifference {
                path: format!("Catalogs/C{index:03}.xml"),
                difference: Difference::OnlyInTree,
            })
            .collect::<Vec<_>>();
        let text = refusal_text(
            StageKind::Patch,
            Path::new("t"),
            &differences,
            1000,
            &BTreeMap::new(),
        );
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
        let _engine = ibcmd_cancel::engine();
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
            original: None,
            removed: &[],
            added_forms: &[],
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

    fn fresh_charts_keep_separate_section_synonyms() {
        use super::super::empty_stage::{prepare_cf_bootstrap, prepare_fresh_import};

        let tree = scratch("fresh-charts");
        let mut root = fs::read_to_string(fixture().join("Configuration.xml")).unwrap();
        let start = root.find("<ChildObjects>").unwrap() + "<ChildObjects>".len();
        let end = root.find("</ChildObjects>").unwrap();
        root.replace_range(
            start..end,
            "<Language>Русский</Language><ChartOfAccounts>CorpusAccounts</ChartOfAccounts>\
             <ChartOfAccounts>OtherAccounts</ChartOfAccounts>",
        );
        fs::write(tree.join("Configuration.xml"), root).unwrap();
        copy_tree(&fixture().join("Languages"), &tree.join("Languages"));
        let charts = tree.join("ChartsOfAccounts");
        fs::create_dir(&charts).unwrap();
        let original = include_str!(
            "../../tests/fixtures/native-evidence/8.3.27.2214/register-generated-types/native/ChartsOfAccounts/CorpusAccounts.xml"
        );
        fs::write(charts.join("CorpusAccounts.xml"), original).unwrap();
        let mut other = original.replace("CorpusAccounts", "OtherAccounts");
        for (i, id) in original
            .split(['"', '<', '>'])
            .filter(|s| uuid::Uuid::try_parse(s).is_ok())
            .enumerate()
        {
            other = other.replace(id, &format!("10000000-0000-4000-8000-{i:012}"));
        }
        let second = charts.join("OtherAccounts.xml");
        // A translation omitted on fresh import makes no conflict.
        let empty = "<v8:item><v8:lang>ru</v8:lang><v8:content/></v8:item>";
        fs::write(
            &second,
            other.replacen("</xr:Synonym>", &format!("{empty}</xr:Synonym>"), 1),
        )
        .unwrap();
        let code = "chart_section_synonym_conflict";
        let equal = prepare_fresh_import(&tree, "2.20", None).unwrap();
        let failures = equal.failures().collect::<Vec<_>>();
        assert!(failures.is_empty(), "{failures:#?}");
        assert!(equal.warnings().all(|w| w.code != code));
        drop(equal);

        let start = other.find("<xr:Synonym>").unwrap();
        let end = other.find("</xr:Synonym>").unwrap() + "</xr:Synonym>".len();
        other.replace_range(start..end, "<xr:Synonym/>");
        fs::write(&second, &other).unwrap();
        for stage in [
            prepare_cf_bootstrap(&tree, "2.20", Some("2.20"), &BTreeMap::new()).unwrap(),
            prepare_fresh_import(&tree, "2.20", None).unwrap(),
        ] {
            assert_eq!(stage.warnings().filter(|w| w.code == code).count(), 1);
            for (name, expected) in [("CorpusAccounts.xml", true), ("OtherAccounts.xml", false)] {
                let owner = stage
                    .objects
                    .iter()
                    .find(|o| o.xml == charts.join(name))
                    .unwrap();
                assert!(owner.failures.is_empty(), "{:?}", owner.failures);
                let row = owner
                    .rows
                    .iter()
                    .find(|r| r.family == "descriptor")
                    .unwrap();
                let raw = crate::module_blob::inflate_raw(&row.blob).unwrap();
                let text = std::str::from_utf8(&raw).unwrap();
                assert_eq!(text.contains(r#"{1,"","Extra dimension types"}"#), expected);
            }
        }
    }

    fn fresh_import_omits_only_the_empty_translation() {
        use super::super::empty_stage::{prepare_cf_bootstrap, prepare_fresh_import};

        let tree = scratch("fresh-localized");
        copy_tree(&fixture(), &tree);
        let path = tree.join("Catalogs/CorpusList.xml");
        let source = fs::read_to_string(&path).unwrap();
        let keep = "<v8:item><v8:lang/><v8:content>Keep</v8:content></v8:item>";
        let empty = "<v8:item><v8:lang>ru</v8:lang><v8:content/></v8:item>";
        let presentation = |items: &str| {
            source.replace(
                "<ObjectPresentation/>",
                &format!("<ObjectPresentation>{items}</ObjectPresentation>"),
            )
        };
        let expected = presentation(keep);
        let input = presentation(&format!("{empty}{keep}"));
        assert_ne!(expected, input);
        fs::write(&path, &input).unwrap();
        for stage in [
            prepare_cf_bootstrap(&tree, "2.20", Some("2.20"), &BTreeMap::new()).unwrap(),
            prepare_fresh_import(&tree, "2.20", None).unwrap(),
        ] {
            let owner = stage.objects.iter().find(|o| o.xml == path).unwrap();
            assert!(owner.failures.is_empty(), "{:?}", owner.failures);
            assert_eq!(owner.warnings.len(), 1);
            assert_eq!(owner.warnings[0].code, "empty_localized_content");
            let compile = |xml: &str| {
                stage
                    .context
                    .compile_descriptor("Catalog", &path, xml.as_bytes())
                    .unwrap()
            };
            let row = owner
                .rows
                .iter()
                .find(|r| r.family == "descriptor")
                .unwrap();
            let actual = crate::module_blob::inflate_raw(&row.blob).unwrap();
            assert_eq!(actual, compile(&expected));
            assert_ne!(actual, compile(&input));
            assert_ne!(actual, compile(&source));
        }
    }

    fn fresh_stages_verify_a_formatted_empty_catalog_synonym() {
        use super::super::empty_stage::{prepare_cf_bootstrap, prepare_fresh_import};

        let tree = scratch("fresh-empty-synonym");
        exported_tree(&stage_rows(&fixture()), &tree);
        let path = tree.join("Catalogs/CorpusList.xml");
        let mut xml = fs::read_to_string(&path).unwrap();
        let start = xml.find("<Synonym>").unwrap() + "<Synonym>".len();
        let end = xml.find("</Synonym>").unwrap();
        xml.replace_range(
            start..end,
            "\n  <v8:item><v8:lang>ru</v8:lang><v8:content/></v8:item>\n",
        );
        fs::write(path, xml).unwrap();
        for stage in [
            prepare_cf_bootstrap(&tree, "2.20", Some("2.20"), &BTreeMap::new()).unwrap(),
            prepare_fresh_import(&tree, "2.20", None).unwrap(),
        ] {
            let failures = stage.failures().collect::<Vec<_>>();
            assert!(failures.is_empty(), "{failures:#?}");
            assert!(
                stage
                    .warnings()
                    .any(|w| w.code == "empty_localized_content")
            );
            let rows = stage
                .rows()
                .map(|row| (row.file_name.clone(), row.blob.clone()))
                .collect();
            verify_staged_state(
                &request(&tree, StageKind::FreshImport),
                StateBase::Nothing,
                &staged(&rows),
            )
            .unwrap();
        }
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

    fn check_stored_file_refusal(
        work: &Path,
        rows: &BTreeMap<String, Vec<u8>>,
        path: &str,
        edited: &str,
    ) -> Result<()> {
        let version = InfobaseConfigSourceVersion::V2_20;
        let base = work.join("base.cf");
        let tree = work.join("export");
        let output = work.join("rejected.cf");
        crate::mssql_dump::config_save::write_rows_cf(rows.clone(), &base, false)?;
        crate::load::export_base(&base, &tree, version)?;
        fs::write(tree.join(path), edited)?;

        // Only the verified loader can carry the writer's cause through
        // FormImports into the per-file refusal from the candidate export.
        let refusal = crate::load::load_onto_base(&tree, &base, &output, version)
            .unwrap_err()
            .to_string();
        for detail in [
            "the loaded file does not export back",
            path,
            "retained stored layout",
            "Missing.xml",
            "Editor",
            "DataPath",
        ] {
            assert!(refusal.contains(detail), "missing {detail} in {refusal}");
        }
        assert!(!refusal.contains("Form.xml differs on readback"));
        assert!(!output.exists());
        Ok(())
    }

    fn stored_form_readback_reaches_the_patch_refusal() -> Result<()> {
        use super::super::{
            BulkStageRow, FormImports, FormWarnings, mssql_compile_axes_from_metadata_xml,
            offline_compile, original_source_tests::stored_form_edit,
            parse_simple_metadata_xml_properties, prepare_form_body_row,
        };
        use crate::cli::{Cli, Commands};
        use clap::Parser;

        const PATH: &str = "Catalogs/CorpusList/Forms/ListForm/Ext/Form.xml";
        let work = scratch("stored-readback");
        let tree = work.join("tree");
        copy_tree(&fixture(), &tree);
        let (original, edited) = stored_form_edit();
        fs::write(at(&tree, PATH), original)?;
        let mut rows = stage_rows(&tree);
        check_stored_file_refusal(&work, &rows, PATH, &edited)?;
        fs::write(at(&tree, PATH), edited)?;
        let metadata = at(&tree, "Catalogs/CorpusList/Forms/ListForm.xml");
        let descriptor = fs::read(&metadata)?;
        let properties = parse_simple_metadata_xml_properties(&descriptor)?;
        let axes = mssql_compile_axes_from_metadata_xml(&descriptor)?;
        let key = format!("{}.0", properties.uuid);
        let base = HashMap::from([(key.clone(), rows[&key].clone())]);
        let mut forms = FormImports::new(&tree);
        forms.staged_readback = Some(Default::default());
        let prepared = offline_compile::with_test_rows(&tree, base, |sql| {
            prepare_form_body_row(
                sql,
                "",
                &metadata,
                &descriptor,
                &properties,
                Some(&MetadataSourceContext::new(tree.clone())),
                &axes,
                Some(FormWarnings::Patch(&forms)),
            )
        })?;
        assert_eq!(prepared.len(), 1);
        for body in prepared {
            rows.insert(body.body_id, body.blob);
        }
        let args = Cli::try_parse_from([
            "ibcmd-rs",
            "mssql-stage-source-objects",
            "--database",
            "TestDb",
            "--source-root",
            tree.to_str().unwrap(),
            "--file",
            PATH,
        ])?;
        let Commands::MssqlStageSourceObjects(args) = args.command else {
            unreachable!();
        };
        let manifest = crate::source::scan_sources(&tree)?;
        let staged = rows
            .iter()
            .map(|(file_name, blob)| BulkStageRow {
                file_name,
                blob,
                requires_config_row: false,
            })
            .collect::<Vec<_>>();
        let message = refusal(verify_patch_stage(
            StageKind::SparsePatch,
            &args,
            StateBase::Nothing,
            &manifest,
            None,
            &staged,
            (
                &[],
                &[],
                forms.staged_readback.unwrap().into_inner().unwrap(),
            ),
        ));
        for detail in [
            PATH,
            "Missing.xml",
            "Editor",
            "DataPath",
            "TextColor",
            "BackColor",
            "Font",
            "Added",
        ] {
            assert!(message.contains(detail), "missing {detail} in {message}");
        }
        assert!(!message.contains("--no-verify"));
        Ok(())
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

    fn live_retention_accepts_auto_colour_alongside_an_unbuildable_form(after: bool) -> Result<()> {
        use super::super::empty_stage::{EmptyStageFailure, existing};

        let work = scratch("live-auto");
        let seed = work.join("seed");
        copy_tree(&fixture(), &seed);
        let button = "Catalogs/CorpusList/Forms/ListForm/Ext/Form.xml";
        fs::write(
            at(&seed, button),
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><AutoCommandBar name="FormCommandBar" id="-1"/><ChildItems><Button name="RunButton" id="2"><Type>UsualButton</Type><CommandName>Form.Command.Run</CommandName><ExtendedTooltip name="ButtonTip" id="6"/></Button></ChildItems><Commands><Command name="Run" id="1"><Action>Run</Action></Command></Commands></Form>"#,
        )?;
        if after {
            let path = at(&seed, button);
            let xml = fs::read_to_string(&path)?;
            fs::write(
                path,
                xml.replace("<Action>", r#"<Action callType="After">"#),
            )?;
        }
        let rows = stage_rows(&seed);
        if after {
            check_file_slot_reset(&work, &rows, button)?;
        }
        let tree = work.join("tree");
        exported_tree(&rows, &tree);
        let layout = fs::read_to_string(at(&tree, button))?;
        assert!(layout.contains("</CommandName>"));
        assert!(!layout.contains("callType"));
        fs::write(
            at(&tree, button),
            layout.replacen(
                "</CommandName>",
                "</CommandName><BackColor>auto</BackColor>",
                1,
            ),
        )?;
        let mut stage = prepare_empty_stage(&tree, Some("2.20"))?;
        assert_eq!(stage.failures().count(), 0);
        // Simulate the one writer failure supported by live retention on
        // the other form. Its descriptor and stored body must both exist.
        let other = stage
            .objects
            .iter_mut()
            .find(|o| o.relative == "Catalogs/FilterProbe/Forms/ListForm.xml")
            .unwrap();
        let index = other
            .rows
            .iter()
            .position(|r| r.family == "kind body")
            .unwrap();
        let missing = other.rows.remove(index);
        other.failures.push(EmptyStageFailure {
            file_name: Some(missing.file_name),
            kind: other.kind.clone(),
            family: missing.family,
            source: other.relative.clone(),
            error: "<InputField> binds to an unavailable field".into(),
        });
        let proof = Arc::new(Bindings::default());
        let mut warnings = Vec::new();
        let changed = existing::retain(
            &mut stage,
            Some(InfobaseConfigSourceVersion::V2_20),
            proof.clone(),
            &mut warnings,
            || {
                Ok(rows
                    .iter()
                    .map(|(k, v)| (k.clone(), Arc::new(v.clone())))
                    .collect())
            },
        )?;
        let body = stage.rows().find(|r| r.source == button).unwrap();
        let expected = if after {
            assert_eq!(warnings.len(), 1);
            assert!(warnings[0].contains(button));
            assert!(warnings[0].contains("After") && warnings[0].contains("Before"));
            assert!(super::super::delta_stage::default_handler_slots(&body.blob));
            vec![body.file_name.clone(), "versions".into()]
        } else {
            assert!(warnings.is_empty());
            vec![]
        };
        assert_eq!(changed.as_ref(), Some(&expected));
        assert_eq!(stage.failures().count(), 0);
        let retained = stage
            .rows()
            .map(|r| (r.file_name.clone(), r.blob.clone()))
            .collect::<BTreeMap<_, _>>();
        for (key, blob) in &rows {
            assert_eq!(retained[key] != *blob, expected.contains(key), "{key}");
        }
        let _engine = ibcmd_cancel::engine();
        verify_comparison(
            &request(&tree, StageKind::BaseFree),
            StateBase::Nothing,
            &staged(&retained),
            Comparison::Retained(proof),
        )?;
        Ok(())
    }

    fn check_file_slot_reset(
        work: &Path,
        rows: &BTreeMap<String, Vec<u8>>,
        path: &str,
    ) -> Result<()> {
        let base = work.join("base.cf");
        crate::mssql_dump::config_save::write_rows_cf(rows.clone(), &base, false)?;
        let tree = work.join("export");
        let version = InfobaseConfigSourceVersion::V2_20;
        let export = crate::load::export_base(&base, &tree, version)?;
        let keys = crate::load::keys_by_output(&export);
        let key = &keys[path];
        assert!(crate::load::hidden_forms(&base, &keys, Some(&BTreeSet::new()))?.is_empty());
        assert!(!super::super::delta_stage::default_handler_slots(
            &rows[key]
        ));
        // Even a partial load must not try to compile an unselected sibling.
        let sibling = tree.join("Catalogs/CorpusList/Forms/Unselected.xml");
        fs::write(&sibling, b"invalid descriptor")?;
        let edit = crate::load::compiled::compile_edit(
            &tree,
            rows.clone().into_iter().collect(),
            &crate::load::TreeDiff {
                changed: vec![path.to_owned()],
                ..Default::default()
            },
            &keys,
            None,
            &super::super::FormImports::new(&tree),
        )
        .map_err(|error| anyhow!("{error}"))?;
        assert_eq!(edit.rows.len(), 1);
        assert!(super::super::default_handler_slots(&edit.rows[key]));
        let tree = work.join("clean-export");
        crate::load::export_base(&base, &tree, version)?;
        let module = tree.join(MODULE);
        let source = fs::read_to_string(&module)?;
        fs::write(&module, format!("{source}\r\n// edited\r\n"))?;
        let info = tree.join("ConfigDumpInfo.xml");
        let original = fs::read(&info)?;
        let mut stale = ibcmd_xml::config_dump_info::ConfigDumpInfo::parse(&original)?;
        let entry = stale
            .entries
            .iter_mut()
            .find(|entry| entry.id == keys[MODULE])
            .ok_or_else(|| anyhow!("missing inventory entry for {MODULE}"))?;
        entry.config_version = "stale".to_owned();
        fs::write(&info, stale.to_native_bytes()?)?;
        let report = crate::load::load_onto_base(&tree, &base, &work.join("module.cf"), version)
            .map_err(|error| anyhow!("{error}"))?;
        assert_eq!(report.modules, 1);
        assert!(report.warnings.iter().any(|line| line.contains(MODULE)
            && line.contains("base changed")
            && line.contains("stale")));
        fs::write(module, source)?;
        fs::write(info, original)?;
        for indexed in [false, true] {
            let output = work.join(format!("reset-{indexed}.cf"));
            let report = if indexed {
                crate::load::write_tree_index(&tree, &base, &export, version, &BTreeMap::new())?;
                crate::load::load_onto_base(&tree, &base, &output, version)
            } else {
                crate::load::load_file_edit(&tree, &base, &output, version, None, None)
            }
            .map_err(|error| anyhow!("{error}"))?;
            assert_eq!(report.base_export, if indexed { "index" } else { "full" });
            assert_eq!(report.warnings.len(), 1);
            assert!(report.warnings[0].contains(path));
            let entries = crate::file_infobase::read_cf_entries(&output)?;
            assert!(super::super::delta_stage::default_handler_slots(
                &entries[key]
            ));
            assert!(matches!(
                crate::load::load_onto_base(&tree, &output, &work.join("repeat.cf"), version),
                Err(crate::load::LoadError::NoChanges)
            ));
        }
        Ok(())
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
                .env_remove("IBCMD_RS_LOAD_NO_VERIFY")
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
        fresh_charts_keep_separate_section_synonyms();
        fresh_import_omits_only_the_empty_translation();
        fresh_stages_verify_a_formatted_empty_catalog_synonym();
        stored_form_readback_reaches_the_patch_refusal().unwrap();
        a_stage_that_exports_back_to_its_tree_passes();
        a_change_the_stage_does_not_carry_is_refused_and_named();
        a_change_the_stage_carries_passes();
        files_only_one_side_has_are_refused();
        a_tree_that_only_formats_differently_passes();
        for after in [false, true] {
            live_retention_accepts_auto_colour_alongside_an_unbuildable_form(after).unwrap();
        }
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
    fn portable_form_shortcuts_compare_only_the_host_spelling() {
        let path = "CommonForms/Probe/Ext/Form.xml";
        let form = |key: &str| {
            format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.21"><Commands><Command name="Probe" id="1"><Shortcut>{key}</Shortcut></Command></Commands></Form>"#
            )
        };
        for (windows, mac) in [
            ("Ctrl+S", "Cmd+S"),
            ("Alt+D", "Option+D"),
            ("Ctrl+Alt+Shift+Num +", "Cmd+Option+Shift+Num +"),
        ] {
            let (host, foreign) = if cfg!(target_os = "macos") {
                (mac, windows)
            } else {
                (windows, mac)
            };
            let state = form(host);
            let tree = form(foreign);
            let equal =
                |a: &str, b: &str| strict_source_content_equal(path, a.as_bytes(), b.as_bytes());
            assert!(equal(&state, &tree), "{foreign}");
            for (owner, accepted) in [
                ("Page", true),
                ("ContextMenu", false),
                ("CalendarField", false),
                ("Button", false),
            ] {
                let edit = |s: &str| {
                    s.replace("Commands", "ChildItems")
                        .replace("Command", owner)
                };
                assert_eq!(equal(&edit(&state), &edit(&tree)), accepted, "{owner}");
            }
            assert!(compare_content(path, state.as_bytes(), tree.as_bytes()).is_none());
            assert!(!strict_source_content_equal(
                "Other.xml",
                state.as_bytes(),
                tree.as_bytes()
            ));
            for bad in [
                "Cmd+T",
                "Option+T",
                "Cmd+Shift+S",
                "Ctrl+Option+S",
                "Cmd+Cmd+S",
                "Cmd+F13",
                "S",
            ] {
                assert!(!equal(&state, &form(bad)), "{bad}");
            }
            for tag in [
                "Title",
                "Shortcut xmlns=\"urn:other\"",
                "Shortcut extra=\"x\"",
            ] {
                let edit = |s: &str| {
                    s.replace("<Shortcut>", &format!("<{tag}>")).replace(
                        "</Shortcut>",
                        &format!("</{}>", tag.split_whitespace().next().unwrap()),
                    )
                };
                assert!(!equal(&edit(&state), &edit(&tree)));
            }
        }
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
}
