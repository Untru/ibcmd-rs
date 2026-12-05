//! Native selected-file semantics over the same effective image and compiler
//! used by File and PostgreSQL whole imports. No database-specific compilation.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::ConfigRow;

use super::{Stage, plan_stage_on_target, read_cf_entries, stage_rows_with_metadata};
use crate::{
    cli::{
        InfobaseConfigImportArgs, InfobaseConfigSourceVersion, InfobaseImportStageMode,
        InfobaseImportVerify,
    },
    file_import::ImportScratch,
    infobase::{ConnectionConfig, InfobaseConfigImportReport},
    mssql::files_stage::{is_owner_xml, relative_inside},
    mssql_source_change::HeldSourceRoot,
};

const ROOT: &str = "Configuration.xml";

fn relative_owner(path: &str) -> Option<String> {
    if is_owner_xml(path) {
        return Some(path.to_owned());
    }
    let mut parent = path;
    while let Some((folder, _)) = parent.rsplit_once('/') {
        parent = folder;
        let candidate = format!("{folder}.xml");
        if is_owner_xml(&candidate) {
            return Some(candidate);
        }
    }
    path.split_once('/')
        .filter(|(head, _)| head.eq_ignore_ascii_case("Ext"))
        .map(|_| ROOT.to_owned())
}

fn path_index(paths: impl IntoIterator<Item = String>) -> Result<BTreeMap<String, String>> {
    let mut index = BTreeMap::new();
    for path in paths {
        ensure!(
            index.insert(path.to_lowercase(), path.clone()).is_none(),
            "ambiguous source path {path}"
        );
    }
    Ok(index)
}

fn requested_paths(
    source: &HeldSourceRoot,
    source_paths: &BTreeMap<String, String>,
    args: &InfobaseConfigImportArgs,
) -> Result<BTreeSet<String>> {
    let mut requested = BTreeSet::new();
    for given in &args.files {
        let relative = relative_inside(&args.source_dir, source.canonical_root(), given)
            .with_context(|| format!("selected file {given} is outside the source directory"))?;
        let key = relative.to_lowercase();
        if source_paths.contains_key(&key) {
            requested.insert(key);
        } else {
            ensure!(
                !source.canonical_root().join(&relative).is_dir(),
                "selected path {relative} is not a file"
            );
            match args.native_files {
                Some(true) => {}
                Some(false) => {
                    requested.insert(key);
                }
                None => anyhow::bail!("selected source file {relative} is absent"),
            }
        }
    }
    Ok(requested)
}

#[derive(Default)]
struct Selection {
    update: BTreeSet<String>,
    remove: BTreeSet<String>,
}

/// Select by logical owner, not a prefix of another object's name. For a
/// descriptor, include its present owned tree; for a sparse body, the
/// descriptor is obtained from the effective export and not overwritten.
fn select(
    requested: &BTreeSet<String>,
    source: &BTreeMap<String, String>,
    target: &BTreeMap<String, String>,
    native: Option<bool>,
) -> Result<Selection> {
    let partial = native != Some(false);
    let mut result = Selection::default();
    let mut whole_owners = BTreeSet::new();
    for key in requested {
        let path = source
            .get(key)
            .or_else(|| target.get(key))
            .with_context(|| {
                format!("selected file {key} is absent from source and configuration")
            })?;
        let owner = relative_owner(path)
            .with_context(|| format!("selected file {path} has no metadata owner"))?;
        let owner_key = owner.to_lowercase();
        if source.contains_key(key) {
            result.update.insert(key.clone());
            if is_owner_xml(path) {
                // A newly selected top-level object needs its parent descriptor.
                // A declared child may be selected as part of an existing owner's tree.
                ensure!(
                    target.contains_key(&owner_key)
                        || requested.iter().any(|parent| parent
                            .strip_suffix(".xml")
                            .is_some_and(|prefix| owner_key.starts_with(&format!("{prefix}/"))
                                && target.contains_key(parent))),
                    "new metadata object {path} requires importing its parent descriptor"
                );
                if native.is_none() {
                    continue;
                }
                whole_owners.insert(owner_key.clone());
                let prefix = owner_key
                    .strip_suffix(".xml")
                    .context("metadata descriptor is not XML")?;
                let prefix = format!("{prefix}/");
                for (child, child_path) in source.range(prefix.clone()..) {
                    if !child.starts_with(&prefix) {
                        break;
                    }
                    result.update.insert(child.clone());
                    if is_owner_xml(child_path) {
                        whole_owners.insert(child.clone());
                    }
                }
            } else {
                ensure!(
                    target.contains_key(&owner_key),
                    "selected body {path} has no existing metadata descriptor {owner}"
                );
            }
        } else {
            ensure!(!partial, "unexpected absent partial file {path}");
            // The selected absent body is removed from the effective tree;
            // deleting a descriptor itself must also update its parent.
            ensure!(
                !is_owner_xml(path),
                "metadata deletion {path} requires importing its parent descriptor"
            );
            result.remove.insert(key.clone());
        }
    }
    if !partial {
        for (key, path) in target {
            if !is_owner_xml(path)
                && !source.contains_key(key)
                && relative_owner(path)
                    .is_some_and(|owner| whole_owners.contains(&owner.to_lowercase()))
            {
                result.remove.insert(key.clone());
            }
        }
    }
    Ok(result)
}

pub(crate) struct Plan {
    source: HeldSourceRoot,
    version: InfobaseConfigSourceVersion,
    pub(crate) stage: Stage,
    pub(crate) write: bool,
    files: Vec<String>,
}

impl Plan {
    pub(crate) fn require_unchanged(&self) -> Result<()> {
        Ok(self.source.require_unchanged()?)
    }
    pub(crate) fn report(
        self,
        config: &ConnectionConfig,
        source_root: PathBuf,
        backend: &'static str,
        rows: (usize, usize),
        backup: Option<PathBuf>,
    ) -> InfobaseConfigImportReport {
        let mut report = self.stage.report(
            config,
            source_root,
            Some(self.version),
            backend,
            rows,
            backup,
        );
        report.operation = "infobase config import files";
        report.files = self.files;
        report
    }
}

/// The held source—not a separately reread mutable file—declares the dialect.
/// For a descriptor-less sparse edit use the exact stored Configuration shape,
/// the same native layout distinction the unnamed export route uses.
fn select_version(
    source: &HeldSourceRoot,
    paths: &BTreeMap<String, String>,
    requested: &BTreeSet<String>,
    hint: InfobaseConfigSourceVersion,
    explicit: bool,
    effective: &crate::mssql_dump::FileInfobaseConfig,
) -> Result<InfobaseConfigSourceVersion> {
    let root_key = ROOT.to_lowercase();
    let descriptors = paths.iter().filter(|(key, path)| {
        (key.as_str() == root_key || requested.contains(*key)) && is_owner_xml(path)
    });
    let mut selected = explicit.then_some(hint);
    for (_, path) in descriptors {
        let bytes = source.source_bytes(path)?;
        if let Some(dialect) = crate::mssql::source_xml_version_from_bytes(&bytes)? {
            let version =
                <InfobaseConfigSourceVersion as clap::ValueEnum>::from_str(&dialect, true)
                    .map_err(|_| anyhow::anyhow!("unsupported selected XML dialect {dialect}"))?;
            ensure!(
                selected.is_none_or(|current| current == version),
                "selected source contains conflicting XML dialects at {path}"
            );
            selected = Some(version);
        }
    }
    if let Some(version) = selected {
        return Ok(version);
    }
    use crate::metadata_model::{
        brace::parse_row_strict,
        root::{ConfigurationShape, export::stored_shape},
    };
    use ibcmd_restructure::configuration_service::{inflate_complete_row, parse_root_plain};
    let root = parse_root_plain(&inflate_complete_row(
        effective
            .published
            .get("root")
            .context("selected import has no stored Configuration root or declared XML dialect")?,
    )?)?;
    let descriptor = effective
        .published
        .get(&root.configuration_uuid)
        .context("selected import has no stored Configuration descriptor")?;
    let shape = stored_shape(&parse_row_strict(&inflate_complete_row(descriptor)?)?)?;
    Ok(if shape == ConfigurationShape::V76 {
        InfobaseConfigSourceVersion::V2_21
    } else {
        InfobaseConfigSourceVersion::V2_20
    })
}

pub(crate) fn plan(
    config: Vec<ConfigRow>,
    saved: Vec<ConfigRow>,
    source_root: &Path,
    version: InfobaseConfigSourceVersion,
    version_explicit: bool,
    args: &InfobaseConfigImportArgs,
) -> Result<Plan> {
    ensure!(
        args.stage_mode != InfobaseImportStageMode::BaseFree,
        "selected import cannot request --base-free"
    );
    let source = HeldSourceRoot::open_compiler_operation(source_root)?;
    let paths = path_index(source.baseline().files().map(|f| f.path().to_owned()))?;
    let requested = requested_paths(&source, &paths, args)?;
    let target_rows = config.len();
    let noop = |reason: &str| Stage {
        rows: Vec::new(),
        base_free: false,
        reason: reason.into(),
        target_rows,
        verification: None,
    };
    if requested.is_empty() {
        source.require_unchanged()?;
        return Ok(Plan {
            source,
            version,
            stage: noop("all listed files skipped in partial mode"),
            write: false,
            files: Vec::new(),
        });
    }
    let scratch = ImportScratch::create()?;
    let tree = scratch.join("selected-tree");
    let root_key = ROOT.to_lowercase();
    // Whole selection is authoritative on source files but must not silently
    // discard an incomplete pending stage. Resolve its effective image first.
    let effective = crate::mssql_dump::file_infobase_effective_selected(config, saved)?;
    let version = select_version(
        &source,
        &paths,
        &requested,
        version,
        version_explicit,
        &effective,
    )?;
    if requested.contains(&root_key) {
        ensure!(
            args.native_files.is_some(),
            "select Configuration.xml through native import files or whole-tree import"
        );
        ensure!(
            paths.contains_key(&root_key),
            "whole configuration descriptor is absent"
        );
        // A listed Configuration.xml is the measured whole import route.
        fs::create_dir(&tree)?;
        for path in paths.values() {
            crate::cancel::check()?;
            let output = tree.join(path);
            fs::create_dir_all(output.parent().context("source file parent missing")?)?;
            fs::write(output, source.source_bytes(path)?.as_slice())?;
        }
        let mut full_args = args.clone();
        full_args.stage_mode = InfobaseImportStageMode::Auto;
        full_args.verify = InfobaseImportVerify::On;
        let stage = plan_stage_on_target(effective, &tree, version, &full_args)?;
        ensure!(
            stage.verification.is_some(),
            "selected whole import requires verified readback"
        );
        source.require_unchanged()?;
        return Ok(Plan {
            source,
            version,
            stage,
            write: true,
            files: vec![ROOT.into()],
        });
    }
    ensure!(
        !effective.published.is_empty(),
        "selected file import requires an existing configuration; select Configuration.xml to load one"
    );
    let base = scratch.join("target.cf");
    let output = scratch.join("staged.cf");
    let retained_preimage = match effective.retained_attribute_preimage {
        Some(preimage) => preimage,
        None => {
            crate::metadata_model::export::retained_attribute_source_rows(&effective.published)?
        }
    };
    crate::mssql_dump::config_save::write_rows_cf(effective.published, &base, false)?;
    crate::load::export_base(&base, &tree, version)?;
    let target = path_index(crate::load::relative_files(&tree)?.into_iter())?;
    let selected = select(&requested, &paths, &target, args.native_files)?;
    let mut changes = Vec::new();
    for key in &selected.remove {
        crate::cancel::check()?;
        let path = &target[key];
        fs::remove_file(tree.join(path))?;
        changes.push(path.clone());
    }
    for key in &selected.update {
        crate::cancel::check()?;
        let path = &paths[key];
        let output = tree.join(target.get(key).unwrap_or(path));
        let bytes = source.source_bytes(path)?;
        if output.is_file() && fs::read(&output)?.as_slice() == bytes.as_slice() {
            continue;
        }
        fs::create_dir_all(
            output
                .parent()
                .context("selected source file parent missing")?,
        )?;
        fs::write(output, bytes.as_slice())?;
        changes.push(path.clone());
    }
    if changes.is_empty() {
        source.require_unchanged()?;
        let files = requested
            .iter()
            .filter_map(|key| paths.get(key).or_else(|| target.get(key)))
            .cloned()
            .collect();
        return Ok(Plan {
            source,
            version,
            stage: noop("selected files are unchanged"),
            write: false,
            files,
        });
    }
    crate::load::load_onto_base(&tree, &base, &output, version)
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    let mut entries = read_cf_entries(&output)?;
    entries.remove("deleted");
    let staged = entries
        .iter()
        .map(|(file_name, bytes)| crate::mssql_dump::StagedRow { file_name, bytes })
        .collect::<Vec<_>>();
    // As in the confirmed editor partial importer, prove an entire effective
    // readback; a diagnostic environment setting may not disable this guard.
    let verification = crate::mssql::verify_staged_state(
        &crate::mssql::GuardRequest {
            kind: crate::mssql::StageKind::Patch,
            source_root: &tree,
            tree: crate::mssql::TreeFiles::Unlisted,
            removed: &[],
            path_prefix: &[],
            source_version: Some(version),
        },
        crate::mssql_dump::StateBase::Nothing,
        &staged,
    )?;
    let deleted = effective
        .stored_names
        .iter()
        .filter(|name| !entries.contains_key(*name))
        .cloned()
        .collect::<Vec<_>>();
    let metadata_deleted = crate::metadata_model::export::removed_retained_direct_attribute_ids(
        &retained_preimage,
        &entries,
    )?;
    let stage = Stage {
        rows: stage_rows_with_metadata(&entries, &deleted, &metadata_deleted)?,
        base_free: false,
        reason: "selected files over the effective configuration".into(),
        target_rows,
        verification: Some(verification),
    };
    source.require_unchanged()?;
    Ok(Plan {
        source,
        version,
        stage,
        write: true,
        files: changes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(values: &[&str]) -> BTreeMap<String, String> {
        path_index(values.iter().map(|value| value.to_string())).unwrap()
    }

    #[test]
    fn sparse_body_does_not_require_or_replace_source_descriptor() {
        let file = "Catalogs/Thing/Ext/ObjectModule.bsl";
        let source = paths(&[file]);
        let target = paths(&["Catalogs/Thing.xml", file, "Catalogs/Thing/Ext/Help.xml"]);
        let requested = BTreeSet::from([file.to_lowercase()]);
        let plan = select(&requested, &source, &target, Some(true)).unwrap();
        assert_eq!(plan.update, requested);
        assert!(plan.remove.is_empty());
    }

    #[test]
    fn whole_owner_changes_only_its_tree_and_preserves_missing_partial_bodies() {
        let root = "Catalogs/Thing.xml";
        let child = "Catalogs/Thing/Forms/View.xml";
        let body = "Catalogs/Thing/Ext/ObjectModule.bsl";
        let nested_body = "Catalogs/Thing/Forms/View/Ext/Form.xml";
        let other = "Catalogs/ThingElse/Ext/ObjectModule.bsl";
        let help = "Catalogs/Thing/Ext/Help.xml";
        let source = paths(&[root, child, nested_body, other]);
        let target = paths(&[root, child, body, nested_body, other, help]);
        let requested = BTreeSet::from([root.to_lowercase()]);
        let partial = select(&requested, &source, &target, Some(true)).unwrap();
        assert_eq!(
            partial.update,
            [root, child, nested_body]
                .into_iter()
                .map(str::to_lowercase)
                .collect()
        );
        assert!(partial.remove.is_empty());
        let complete = select(&requested, &source, &target, Some(false)).unwrap();
        assert_eq!(
            complete.remove,
            [body, help].into_iter().map(str::to_lowercase).collect()
        );
        assert!(!complete.update.contains(&other.to_lowercase()));
        let exact = select(&requested, &source, &target, None).unwrap();
        assert_eq!(exact.update, requested);
        assert!(exact.remove.is_empty());
    }

    #[test]
    fn deletion_and_unknown_owner_are_not_interpreted_as_unrelated_changes() {
        let body = "Catalogs/Thing/Ext/Help.xml";
        let target = paths(&["Catalogs/Thing.xml", body]);
        let requested = BTreeSet::from([body.to_lowercase()]);
        let plan = select(&requested, &BTreeMap::new(), &target, Some(false)).unwrap();
        assert_eq!(plan.remove, requested);
        assert!(select(&requested, &BTreeMap::new(), &target, None).is_err());
        let invalid = "CommonModules/Unknown/Ext/Module.bsl";
        assert!(
            select(
                &BTreeSet::from([invalid.to_lowercase()]),
                &paths(&[invalid]),
                &target,
                Some(true)
            )
            .is_err()
        );
    }
}
