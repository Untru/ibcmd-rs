//! Native selected-file import: a sparse delta over a held ordinary Config.
//! This does not materialize an XML tree of the target or import unrelated assets.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, anyhow, ensure};
use ibcmd_filedb::{ConfigRow, Mutation};

use crate::cli::InfobaseConfigImportArgs;
use crate::compiler::families::assets::SourceAssetRegistry;
use crate::infobase::{ConnectionConfig, InfobaseConfigImportReport, absolute_path};
use crate::legacy_version::InfobaseConfigSourceVersion;
use crate::mssql::files_stage::{FilesRefused, FilesSelection, select_native};
use crate::mssql_source_change::HeldSourceRoot;
use crate::stored_objects::{ConfigSource, StoredConfiguration, object_of_path};

use super::Stage;

struct SelectedSource {
    held: HeldSourceRoot,
    selection: FilesSelection,
    version: InfobaseConfigSourceVersion,
    partial: bool,
}

impl SelectedSource {
    fn open(config: &ConnectionConfig, args: &InfobaseConfigImportArgs) -> Result<Self> {
        let partial = args.native_files.context("missing native selection mode")?;
        ensure!(
            args.path_prefix.is_empty(),
            "selected import must not mix file and prefix selection"
        );
        let root = absolute_path(&args.source_dir)?;
        let held = HeldSourceRoot::open_compiler_operation(&root)?;
        let selection = select_native(held.canonical_root(), &args.files, partial)?;
        // The public CLI has already returned success for an all-missing partial
        // selection. A later change to that selection must not turn it into a write.
        ensure!(
            !selection.files().is_empty(),
            "selected files changed before planning; repeat the import"
        );
        let mut version = None;
        for owner in selection.owners() {
            let xml = held.source_bytes(owner)?;
            let dialect = crate::mssql::source_xml_version_from_bytes(&xml)?
                .with_context(|| format!("{owner}: missing XML dialect"))?;
            let found = <InfobaseConfigSourceVersion as clap::ValueEnum>::from_str(&dialect, true)
                .map_err(|_| anyhow!("{owner}: unsupported XML dialect {dialect}"))?;
            ensure!(
                version.is_none_or(|previous| previous == found),
                "selected owner XML dialects differ"
            );
            version = Some(found);
        }
        let version = version.context("no selected metadata owner")?;
        if config.xml_version_given {
            ensure!(
                version == config.legacy_source_version()?,
                "selected XML dialect differs from the target source dialect"
            );
        }
        held.require_unchanged()?;
        Ok(Self {
            held,
            selection,
            version,
            partial,
        })
    }
}

fn refuse(message: impl Into<String>) -> anyhow::Error {
    FilesRefused {
        message: message.into(),
        unsupported: true,
    }
    .into()
}

/// Require each logical Config row's complete, consistently sized physical
/// parts, including entries unrelated to the selected module. The generation
/// map must never be patched over a truncated or ambiguous preimage.
fn require_complete_parts(rows: &[ConfigRow]) -> Result<()> {
    let mut groups = BTreeMap::<String, BTreeMap<u32, &ConfigRow>>::new();
    for row in rows {
        crate::cancel::check()?;
        ensure!(
            !row.file_name.is_empty() && !row.file_name.contains('\0'),
            "invalid Config row name"
        );
        ensure!(
            groups
                .entry(row.file_name.to_lowercase())
                .or_default()
                .insert(row.part_no, row)
                .is_none(),
            "duplicate Config row part"
        );
    }
    for (name, parts) in groups {
        let first = *parts
            .get(&0)
            .with_context(|| format!("Config {name}: missing first part"))?;
        let mut size = 0u64;
        for (expected, (part, row)) in parts.into_iter().enumerate() {
            ensure!(
                u32::try_from(expected)? == part
                    && row.data_size == first.data_size
                    && row.file_name == first.file_name,
                "Config {name}: inconsistent physical parts"
            );
            size = size
                .checked_add(u64::try_from(row.binary.len())?)
                .context("Config size overflow")?;
        }
        ensure!(
            size == first.data_size,
            "Config {name}: incomplete data ({size} / {})",
            first.data_size
        );
    }
    Ok(())
}

fn plan_stage(
    config: &ConnectionConfig,
    args: &InfobaseConfigImportArgs,
    source: &SelectedSource,
    active: Vec<ConfigRow>,
) -> Result<Stage> {
    require_complete_parts(&active)?;
    let target = crate::mssql_dump::file_infobase_config(active)?;
    let names = target.published.keys().cloned().collect::<BTreeSet<_>>();
    // This operation writes an ordinary generation delta. Dynamic aliases,
    // unlisted remnants and unfinished publication markers are not silently
    // flattened into a new ordinary stage.
    ensure!(
        names == target.stored_names,
        "selected import needs the complete ordinary Config inventory; no stage was written"
    );
    for service in ["root", "version", "versions"] {
        ensure!(
            names.contains(service),
            "Config has no {service}; selected import cannot introduce a configuration"
        );
    }
    crate::mssql_dump::validate_effective_inventory(&target.published["versions"], &names)?;
    let published = target
        .published
        .into_iter()
        .map(|(name, bytes)| (name, Arc::new(bytes)))
        .collect::<BTreeMap<_, _>>();
    let platform = match args.platform {
        Some(platform) => platform,
        None => match config.legacy_adapter.version_axes().platform_build() {
            Some(build) => crate::platform::parse(&build.to_string())?,
            None => crate::platform::for_xml_version(source.version)?,
        },
    };
    let mut stored = StoredConfiguration::from_rows_snapshot(
        ConfigSource::RowsDir(PathBuf::new()),
        platform,
        published.clone(),
    );
    let owner_names = source
        .selection
        .owners()
        .iter()
        .map(|path| {
            object_of_path(path).with_context(|| format!("cannot resolve metadata owner {path}"))
        })
        .collect::<Result<Vec<_>>>()?;
    let owners = stored.resolve(&owner_names)?;
    let mut delta = BTreeMap::<String, Vec<u8>>::new();
    let selected = source
        .selection
        .files()
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>();
    let mut originals = BTreeMap::new();
    for (path, owner) in source.selection.owners().iter().zip(owners) {
        crate::cancel::check()?;
        ensure!(
            owner.path == *path,
            "selected path {path} does not identify the exact stored owner {}",
            owner.path
        );
        let xml = source.held.source_bytes(path)?;
        let (id, kind, name) = if owner.kind == "CommonModule" {
            let props = crate::module_blob::parse_common_module_xml_properties(&xml)?;
            (props.uuid, owner.kind.clone(), props.name)
        } else {
            let props = crate::module_blob::parse_simple_metadata_xml_properties(&xml)?;
            (props.uuid, props.kind, props.name)
        };
        ensure!(
            id == owner.uuid && kind == owner.kind && name == owner.name,
            "selected descriptor {path} does not identify the existing stored owner"
        );
        let original = published
            .get(&id)
            .with_context(|| format!("Config has no stored descriptor {id}"))?;
        let descriptor_selected = selected.contains(path);
        let mut owner_delta = BTreeMap::<String, Vec<u8>>::new();
        if descriptor_selected {
            if owner.kind != "CommonModule" {
                return Err(refuse(format!(
                    "selected {kind} descriptor compilation is not yet supported on this backend; nothing written"
                )));
            }
            let compiled =
                crate::module_blob::pack_common_module_metadata_blob_from_xml(original, &xml)?;
            owner_delta.insert(id.clone(), compiled.blob);
            originals.insert(path.clone(), Arc::clone(&xml));
        } else {
            // A selected body re-saves its owner descriptor, without importing
            // any unselected changes to that descriptor in the source tree.
            owner_delta.insert(id.clone(), original.as_ref().clone());
        }
        for route in SourceAssetRegistry.module_routes(&owner.kind) {
            let relative = format!("{}/{}", owner.folder, route.relative_path());
            if !selected.contains(&relative) {
                continue;
            }
            let key = format!("{id}{}", route.suffix());
            ensure!(
                published.contains_key(&key),
                "selected {relative} does not identify an existing stored body; adding bodies is not supported"
            );
            let bytes = source.held.source_bytes(&relative)?;
            let blob =
                crate::mssql::pack_selected_module_body(Path::new(&relative), &key, &xml, &bytes)?;
            ensure!(
                owner_delta.insert(key, blob).is_none(),
                "duplicate selected storage role"
            );
            originals.insert(relative, bytes);
        }
        if descriptor_selected && !source.partial {
            let prefix = format!("{id}.");
            if names
                .iter()
                .any(|key| key.starts_with(&prefix) && !owner_delta.contains_key(key))
            {
                return Err(refuse(format!(
                    "without --partial, the selected descriptor {path} would remove stored bodies; deletion is not supported"
                )));
            }
        }
        for (name, bytes) in owner_delta {
            ensure!(
                delta.insert(name, bytes).is_none(),
                "selected owners have overlapping storage identities"
            );
        }
    }
    if originals.keys().cloned().collect::<BTreeSet<_>>() != selected {
        let unplaced = selected
            .iter()
            .filter(|path| !originals.contains_key(*path))
            .cloned()
            .collect::<Vec<_>>();
        return Err(refuse(format!(
            "selected files do not have supported storage roles: {}; nothing written",
            unplaced.join(", ")
        )));
    }
    let changed = delta.keys().cloned().collect::<Vec<_>>();
    let versions =
        crate::module_blob::patch_versions_blob_bytes(&published["versions"], &changed, true)?.blob;
    crate::mssql_dump::validate_effective_inventory(&versions, &names)?;
    delta.insert("versions".into(), versions);
    delta.insert("root".into(), published["root"].as_ref().clone());
    delta.insert("version".into(), published["version"].as_ref().clone());
    let rows = delta
        .iter()
        .map(|(name, bytes)| crate::mssql_dump::StagedRow {
            file_name: name,
            bytes,
        })
        .collect::<Vec<_>>();
    let verification = crate::mssql::verify_staged_state(
        &crate::mssql::GuardRequest {
            kind: crate::mssql::StageKind::SparsePatch,
            source_root: source.held.canonical_root(),
            tree: crate::mssql::TreeFiles::Held(&originals),
            removed: &[],
            path_prefix: source.selection.files(),
            source_version: Some(source.version),
        },
        crate::mssql_dump::StateBase::Memory(&published),
        &rows,
    )?;
    ensure!(
        verification.checked_files == originals.len(),
        "selected export did not verify every selected file"
    );
    source.held.require_unchanged()?;
    crate::cancel::check()?;
    // A body-only import has no deletion row, with or without --partial.
    // The descriptor case above rejects any deletion of a stored role.
    let mut rows = super::stage_rows(&delta, &[])?;
    rows.retain(|row| row.file_name != "deleted");
    Ok(Stage {
        rows,
        base_free: false,
        reason: "selected existing ordinary metadata roles".into(),
        target_rows: names.len(),
        verification: Some(verification),
    })
}

pub(super) fn import(
    config: &ConnectionConfig,
    args: &InfobaseConfigImportArgs,
) -> Result<InfobaseConfigImportReport> {
    let source = SelectedSource::open(config, args)?;
    let db = config
        .file_infobase
        .as_deref()
        .context("no file infobase")?;
    let mut session = ibcmd_filedb::open_for_write(db)?;
    let identity = session.snapshot()?;
    session.validate_table_layouts(&["CONFIG", "CONFIGSAVE"])?;
    let staged = session.config_rows("CONFIGSAVE")?;
    if !staged.is_empty() {
        return Err(FilesRefused::existing_stage(i64::try_from(staged.len())?).into());
    }
    let stage = plan_stage(config, args, &source, session.config_rows("CONFIG")?)?;
    let written = session
        .mutate_at_snapshot_guarded(
            &identity,
            &[Mutation::Config {
                table: "CONFIGSAVE",
                rows: &stage.rows,
            }],
            |_| {
                source
                    .held
                    .require_unchanged()
                    .map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))?;
                crate::cancel::check()
                    .map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))
            },
        )?
        .remove(0);
    let mut report = stage.report(
        config,
        source.held.canonical_root().to_path_buf(),
        Some(source.version),
        "file-infobase-configsave-files-stage",
        (written.rows_before, written.rows_after),
        Some(written.backup),
    );
    report.operation = "infobase config import files";
    report.files = source.selection.files().to_vec();
    Ok(report)
}
