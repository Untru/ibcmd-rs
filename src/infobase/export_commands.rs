//! Native export queries on the common SQL/filedb export pipeline.
use crate::{
    cli::InfobaseConfigExportArgs,
    mssql_dump::{DumpHooks, ExportLock, ExportLocks, FileSink, dump_config_with},
};
use anyhow::{Context, Result};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

/// Reads only the inventory, retaining the exact shared writer's bytes.
pub fn info(args: &InfobaseConfigExportArgs) -> Result<Vec<u8>> {
    if let Some(extension) = args.extension.as_deref() {
        return extension_info(args, extension);
    }
    let mut request = args.connection();
    request.need = super::PlatformNeed::Export {
        sqlcmd: args.sqlcmd.as_deref(),
        trust_server_certificate: args.trust_server_certificate,
        output_dir: &args.output_dir,
        overwrite: false,
        incremental: true,
        named_extension: false,
    };
    let config =
        super::resolve_export_query_connection(request, "infobase config export info/status")?;
    let postgres_snapshot = config.take_postgres_query_snapshot()?;
    let dump = super::dump_args(
        &config,
        postgres_snapshot,
        args.sqlcmd.as_deref(),
        args.trust_server_certificate,
        &args.db_pwd_env,
        PathBuf::from("ibcmd-rs-inventory"),
        Vec::new(),
        config.legacy_source_version()?,
    );
    // Inventory-only reads still install the shared offline storage view.
    ibcmd_cancel::exclusive(|| crate::mssql_dump::read_config_dump_info(&dump))
}

/// Version comparison intentionally differs from editor byte-diff status.
/// A caller can serialize this without knowing the storage backend.
pub fn status(current: &[u8], base: &[u8], short: bool) -> Result<String> {
    use crate::native_export_status::ConfigDumpInfoSnapshot;
    Ok(ConfigDumpInfoSnapshot::parse(current)?
        .compare(&ConfigDumpInfoSnapshot::parse(base)?)
        .text(short))
}

/// Refuse linked path components and publish through a new sibling file.
/// The final rename replaces a destination entry without following it.
pub(crate) fn guarded_write(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    guarded_write_with(path, |file| file.write_all(bytes))
}

fn guarded_write_with(
    path: &Path,
    write: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>,
) -> Result<()> {
    guarded_publish(path, write, None)
}

fn guarded_publish(
    path: &Path,
    write: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>,
    publication: Option<&mut crate::mssql_dump::incremental::SyncPublication>,
) -> Result<()> {
    use std::fs;
    let parent = path.parent().context("output file has no parent")?;
    validate_unlinked_path(path)?;
    fs::create_dir_all(parent)?;
    let staging = parent.join(format!(".ibcmd-export-{}.tmp", uuid::Uuid::new_v4()));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&staging)?;
    let written = write(&mut file);
    drop(file); // Windows must close the owned staging handle before cleanup.
    let result = written.map_err(anyhow::Error::from).and_then(|()| {
        if let Some(publication) = publication {
            return publication.replace(&staging, path);
        }
        fs::rename(&staging, path).with_context(|| format!("failed to publish {}", path.display()))
    });
    if result.is_err()
        && let Err(cleanup) = fs::remove_file(&staging)
    {
        return result.with_context(|| {
            format!(
                "could not remove staging file {}: {cleanup}",
                staging.display()
            )
        });
    }
    result
}

pub(crate) fn validate_unlinked_path(path: &Path) -> Result<()> {
    use std::fs;
    for component in path.ancestors() {
        match fs::symlink_metadata(component) {
            Ok(metadata) => {
                #[cfg(windows)]
                let linked = {
                    use std::os::windows::fs::MetadataExt;
                    metadata.file_attributes() & 0x400 != 0
                };
                #[cfg(not(windows))]
                let linked = false;
                if linked || metadata.file_type().is_symlink() {
                    anyhow::bail!("linked output path is not allowed: {}", component.display());
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

// Conversion may withhold an unsupported descriptor or resource, or fail
// after writing another file. Keep the whole selection private until its
// completeness reports have been checked; retain the writer's disk budget.
struct ObjectSink {
    root: PathBuf,
    staging: PathBuf,
    files: Mutex<BTreeSet<PathBuf>>,
}
impl ObjectSink {
    fn new(root: PathBuf) -> Result<Self> {
        let staging =
            std::env::temp_dir().join(format!("ibcmd-selected-export-{}", uuid::Uuid::new_v4()));
        let builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            use std::os::unix::fs::DirBuilderExt;
            let mut builder = builder;
            builder.mode(0o700);
            builder
        };
        builder.create(&staging)?;
        let mut sink = Self {
            root,
            staging,
            files: Mutex::new(BTreeSet::new()),
        };
        // Only our private scratch is canonicalized: system temp paths may
        // contain an alias. The caller's destination retains its link checks.
        sink.staging = std::fs::canonicalize(&sink.staging)?;
        Ok(sink)
    }

    fn publish_selection(&self, lock: Option<ExportLock>, locks: &ExportLocks) -> Result<()> {
        let _destination = match lock {
            Some(lock) => {
                lock.check(&self.root)?;
                lock
            }
            None => {
                let files = self.files.lock().unwrap_or_else(|e| e.into_inner());
                if files.is_empty() {
                    return Ok(());
                }
                validate_unlinked_path(&self.root)?;
                std::fs::create_dir_all(&self.root)?;
                locks.acquire(&self.root)?
            }
        };
        self.publish()
    }

    fn publish(&self) -> Result<()> {
        self.publish_files(None).map(|_| ())
    }

    // A complete extension lists even the files kept byte-for-byte. A patch
    // has no authority to prune, but must also publish its inventory last.
    fn publish_files(&self, complete: Option<&[PathBuf]>) -> Result<Vec<String>> {
        use crate::mssql_dump::incremental::{CONFIG_DUMP_INFO, SyncPublication};

        let files = self.files.lock().unwrap_or_else(|error| error.into_inner());
        // Object selections have no inventory to trigger the sync guard.
        ibcmd_xml::source_tree::check_overwrite(&self.root)?;
        // Check the complete set before replacing even its first file.
        for relative in files.iter() {
            let path = self.root.join(relative);
            validate_unlinked_path(&path)?;
            if path.is_dir() {
                anyhow::bail!("object output file is a directory: {}", path.display());
            }
            for parent in path.parent().into_iter().flat_map(Path::ancestors) {
                if parent.exists() && !parent.is_dir() {
                    anyhow::bail!(
                        "object output parent is not a directory: {}",
                        parent.display()
                    );
                }
            }
        }
        let info = Path::new(CONFIG_DUMP_INFO);
        let publish = |relative: &Path, publication: Option<&mut SyncPublication>| -> Result<()> {
            crate::cancel::check()?;
            let mut source = std::fs::File::open(self.staging.join(relative))?;
            guarded_publish(
                &self.root.join(relative),
                |file| std::io::copy(&mut source, file).map(|_| ()),
                publication,
            )
        };
        if files.contains(info) {
            let mut publication =
                SyncPublication::prepare(&self.root, complete.is_some(), &BTreeSet::new())?;
            let removed =
                publication.publish_data(complete.unwrap_or_default(), |publication| {
                    for relative in files.iter().filter(|path| path.as_path() != info) {
                        publish(relative, Some(&mut *publication))?;
                    }
                    Ok(())
                })?;
            publish(info, Some(&mut publication))?;
            publication.finish()?;
            return Ok(removed);
        }
        for relative in files.iter() {
            publish(relative, None)?;
        }
        Ok(Vec::new())
    }
}
impl Drop for ObjectSink {
    fn drop(&mut self) {
        // This path was created by this request, never supplied by the caller.
        let _ = std::fs::remove_dir_all(&self.staging);
    }
}
impl FileSink for ObjectSink {
    fn accept(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        let relative = path
            .strip_prefix(&self.root)
            .context("object output escaped its root")?;
        if relative.as_os_str().is_empty()
            || relative
                .components()
                .any(|part| !matches!(part, std::path::Component::Normal(_)))
        {
            anyhow::bail!("object output contains an unsafe path component");
        }
        guarded_write(&self.staging.join(relative), bytes)?;
        self.files
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(relative.to_path_buf());
        Ok(())
    }
}

pub fn objects(args: &InfobaseConfigExportArgs, names: &[String], recursive: bool) -> Result<()> {
    objects_with_locks(args, names, recursive, &ExportLocks::default())
}

pub(crate) fn objects_with_locks(
    args: &InfobaseConfigExportArgs,
    names: &[String],
    recursive: bool,
    locks: &ExportLocks,
) -> Result<()> {
    if names.is_empty() {
        anyhow::bail!("no metadata objects selected");
    }
    anyhow::ensure!(
        !args.output_dir.as_os_str().is_empty(),
        "object output directory must not be empty"
    );
    // Retain links in the caller's spelling so the strict object-output
    // contract can reject them before reading the database or publishing.
    let root = if args.output_dir.is_absolute() {
        args.output_dir.clone()
    } else {
        std::env::current_dir()?.join(&args.output_dir)
    };
    validate_unlinked_path(&root)?;
    let lock = locks.existing(&root)?;
    ibcmd_xml::source_tree::check_overwrite(&root)?;
    if let Some(extension) = args.extension.as_deref() {
        return extension_objects(args, extension, &root, names, recursive, lock, locks);
    }
    let mut request = args.connection();
    request.need = super::PlatformNeed::Export {
        sqlcmd: args.sqlcmd.as_deref(),
        trust_server_certificate: args.trust_server_certificate,
        output_dir: &args.output_dir,
        overwrite: false,
        incremental: true,
        named_extension: false,
    };
    let config = super::resolve_export_query_connection(request, "infobase config export objects")?;
    let postgres_snapshot = config.take_postgres_query_snapshot()?;
    let mut dump = super::dump_args(
        &config,
        postgres_snapshot,
        args.sqlcmd.as_deref(),
        args.trust_server_certificate,
        &args.db_pwd_env,
        root.clone(),
        Vec::new(),
        config.legacy_source_version()?,
    );
    dump.objects = names.to_vec();
    let sink = Arc::new(ObjectSink::new(root)?);
    let report = ibcmd_cancel::exclusive(|| {
        dump_config_with(
            &dump,
            DumpHooks {
                rows_snapshot: None,
                sql: None,
                sink: Some(sink.clone()),
                object_recursion: Some(recursive),
                select_objects: Some(crate::stored_objects::stored_rows_selected),
                native_versions: false,
            },
        )
    })?;
    report.ensure_selected_complete()?;
    sink.publish_selection(lock, locks)
}

struct PrivateStagingDir {
    path: PathBuf,
}

impl PrivateStagingDir {
    fn new(prefix: &str) -> Result<Self> {
        let path = std::env::temp_dir().join(format!("{prefix}-{}", uuid::Uuid::new_v4()));
        let builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            use std::os::unix::fs::DirBuilderExt;
            let mut builder = builder;
            builder.mode(0o700);
            builder
        };
        builder.create(&path)?;
        let path = std::fs::canonicalize(&path)?;
        Ok(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for PrivateStagingDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn resolve_extension_query_connection(
    args: &InfobaseConfigExportArgs,
) -> Result<super::ConnectionConfig> {
    let mut request = args.connection();
    request.need = super::PlatformNeed::Export {
        sqlcmd: args.sqlcmd.as_deref(),
        trust_server_certificate: args.trust_server_certificate,
        output_dir: &args.output_dir,
        overwrite: false,
        incremental: true,
        named_extension: true,
    };
    let config = super::resolve_connection(request)?;
    if config.postgres()?.is_none() && config.file_infobase.is_none() {
        super::ensure_mssql(&config.dbms)?;
    }
    Ok(config)
}

fn extension_info(args: &InfobaseConfigExportArgs, extension: &str) -> Result<Vec<u8>> {
    let config = resolve_extension_query_connection(args)?;
    let staging = PrivateStagingDir::new("ibcmd-ext-info")?;
    let payload = staging.path().join("payload");
    let _ = super::export_extension_with_storage(
        &config,
        args.sqlcmd.as_deref(),
        args.trust_server_certificate,
        &args.db_pwd_env,
        extension,
        &payload,
    )?;
    let path = payload.join(crate::mssql_dump::incremental::CONFIG_DUMP_INFO);
    std::fs::read(&path).with_context(|| {
        format!(
            "extension {extension:?} export did not emit {}",
            crate::mssql_dump::incremental::CONFIG_DUMP_INFO
        )
    })
}

fn extension_objects(
    args: &InfobaseConfigExportArgs,
    extension: &str,
    root: &Path,
    names: &[String],
    recursive: bool,
    lock: Option<ExportLock>,
    locks: &ExportLocks,
) -> Result<()> {
    use crate::native_export_status::ConfigDumpInfoSnapshot;

    let config = resolve_extension_query_connection(args)?;
    let staging = PrivateStagingDir::new("ibcmd-ext-objects")?;
    let payload = staging.path().join("payload");
    let (_, storage_report) = super::export_extension_with_storage(
        &config,
        args.sqlcmd.as_deref(),
        args.trust_server_certificate,
        &args.db_pwd_env,
        extension,
        &payload,
    )?;
    let info_bytes = std::fs::read(payload.join(crate::mssql_dump::incremental::CONFIG_DUMP_INFO))?;
    let snapshot = ConfigDumpInfoSnapshot::parse(&info_bytes)?;
    let owners = snapshot.owners();

    let mut normalized_requests = Vec::with_capacity(names.len());
    for requested in names {
        let matched = owners
            .by_id
            .values()
            .find(|owner| {
                owner.object == *requested
                    || owner.native_object == *requested
                    || (requested == "Configuration" && owner.object == "Configuration")
            })
            .map(|owner| owner.object.clone());
        let Some(canonical) = matched else {
            return Err(crate::stored_objects::UnknownObject(requested.clone()).into());
        };
        normalized_requests.push(canonical);
    }

    let mut selected_files = BTreeSet::<String>::new();
    for entry in &storage_report.storage.entries {
        let Some(owner) = owners.by_id.get(&entry.logical_name) else {
            continue;
        };
        let include = normalized_requests.iter().any(|selected| {
            if recursive && selected == "Configuration" {
                true
            } else if recursive {
                owner.object == *selected || owner.object.starts_with(&format!("{selected}."))
            } else {
                owner.object == *selected
            }
        });
        if include {
            for output in &entry.outputs {
                if output != crate::mssql_dump::incremental::CONFIG_DUMP_INFO {
                    selected_files.insert(output.clone());
                }
            }
        }
    }

    let sink = ObjectSink::new(root.to_path_buf())?;
    for relative in &selected_files {
        crate::cancel::check()?;
        let bytes = std::fs::read(payload.join(relative))
            .with_context(|| format!("missing staged extension output {relative}"))?;
        sink.accept(&root.join(relative), &bytes)?;
    }
    sink.publish_selection(lock, locks)
}

pub(crate) fn export_extension_incremental(
    config: &super::ConnectionConfig,
    args: &InfobaseConfigExportArgs,
    extension: &str,
    lock: Option<&ibcmd_dump::mssql_dump::ExportLock>,
) -> Result<super::InfobaseConfigExportReport> {
    use crate::mssql_dump::incremental::{
        CONFIG_DUMP_INFO, IncrementalExportSummary, NativeFullExportRequired, SyncPublication,
    };
    use crate::native_export_status::ConfigDumpInfoSnapshot;

    let root = if args.output_dir.is_absolute() {
        args.output_dir.clone()
    } else {
        std::env::current_dir()?.join(&args.output_dir)
    };
    validate_unlinked_path(&root)?;
    let acquired = if let Some(lock) = lock {
        lock.check(&root)?;
        None
    } else {
        ibcmd_dump::mssql_dump::ExportLock::existing(&root)?
    };
    let base_path = if args.sync {
        SyncPublication::recover_completed(&root)?;
        root.join(CONFIG_DUMP_INFO)
    } else {
        SyncPublication::check_patch_target(&root)?;
        args.base
            .clone()
            .context("incremental extension export requires --base or --sync")?
    };
    let (base_snapshot, reason) = match std::fs::read(&base_path) {
        Ok(bytes) => (Some(ConfigDumpInfoSnapshot::parse(&bytes)?), None),
        Err(error) if args.sync && error.kind() == std::io::ErrorKind::NotFound => (
            None,
            Some(SyncPublication::missing_inventory_reason(&root)?),
        ),
        Err(error) => {
            return Err(error).with_context(|| format!("failed to read {}", base_path.display()));
        }
    };

    let staging = PrivateStagingDir::new("ibcmd-ext-incremental")?;
    let payload = staging.path().join("payload");
    let (mut report, storage_report) = super::export_extension_with_storage(
        config,
        args.sqlcmd.as_deref(),
        args.trust_server_certificate,
        &args.db_pwd_env,
        extension,
        &payload,
    )?;
    let current_bytes = std::fs::read(payload.join(CONFIG_DUMP_INFO))?;
    let current_snapshot = ConfigDumpInfoSnapshot::parse(&current_bytes)?;
    let status = base_snapshot
        .as_ref()
        .map(|base| current_snapshot.compare(base));
    if status.as_ref().is_some_and(|status| status.full_required) {
        return Err(NativeFullExportRequired.into());
    }

    let mut changed_ids: BTreeSet<&str> = status
        .iter()
        .flat_map(|status| &status.changes)
        .map(|change| change.id.as_str())
        .collect();
    // Only an inventory change or a full retry can invalidate other rows.
    let sync_all = args.sync && (reason.is_some() || !changed_ids.is_empty());
    if args.sync && !root.join("Configuration.xml").is_file() {
        let descriptor = storage_report
            .storage
            .entries
            .iter()
            .find(|entry| entry.outputs.iter().any(|path| path == "Configuration.xml"))
            .context("Configuration.xml missing from staged extension")?;
        changed_ids.insert(&descriptor.logical_name);
    }
    let total_entries = current_snapshot.entries.len();
    let changed_entries = if reason.is_some() {
        total_entries
    } else {
        changed_ids.len()
    };
    let unchanged_entries = total_entries.saturating_sub(changed_entries);

    let (written_files, removed_files) = if reason.is_none() && changed_entries == 0 {
        // Version equality leaves local edits alone, including for extensions.
        (0, Vec::new())
    } else if sync_all {
        sync_extension_files(&root, &payload)?
    } else {
        // Both --base and a root-only repair publish just the selected outputs.
        let selected_files =
            extension_patch_files(&current_snapshot, &storage_report, &changed_ids);
        std::fs::create_dir_all(&root)?;
        let sink = ObjectSink::new(root.clone())?;
        for relative in &selected_files {
            crate::cancel::check()?;
            let bytes = std::fs::read(payload.join(relative))
                .with_context(|| format!("missing staged extension output {relative}"))?;
            sink.accept(&root.join(relative), &bytes)?;
        }
        sink.accept(&root.join(CONFIG_DUMP_INFO), &current_bytes)?;
        sink.publish()?;
        (selected_files.len() + 1, Vec::new())
    };
    if let Some(destination) = lock.or(acquired.as_ref()) {
        report.warnings = destination.warnings();
    }
    report.output_dir = root.clone();
    report.temp_dump_dir = root;
    report.exported_files = Some(written_files);
    report.incremental = Some(IncrementalExportSummary {
        reads: None,
        mode: if reason.is_some() {
            "full"
        } else {
            "incremental"
        }
        .into(),
        reason,
        base: base_snapshot.map(|_| base_path),
        sync: args.sync,
        changed_entries,
        unchanged_entries,
        removed_entries: 0,
        written_files,
        removed_files,
    });
    Ok(report)
}

/// A changed extension may project inherited names into retained rows.
fn sync_extension_files(root: &Path, payload: &Path) -> Result<(usize, Vec<String>)> {
    use crate::mssql_dump::incremental::CONFIG_DUMP_INFO;

    let sink = ObjectSink::new(root.to_owned())?;
    let mut complete = Vec::new();
    let mut count = 0;
    for relative in crate::load::relative_files(payload)? {
        crate::cancel::check()?;
        let path = root.join(&relative);
        validate_unlinked_path(&path)?;
        let bytes = std::fs::read(payload.join(&relative))?;
        complete.push(path.clone());
        if relative != CONFIG_DUMP_INFO {
            match std::fs::read(&path) {
                Ok(old) if old == bytes => continue,
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(error)
                        .with_context(|| format!("failed to read {}", path.display()));
                }
            }
        }
        sink.accept(&path, &bytes)?;
        count += 1;
    }
    let removed = sink.publish_files(Some(&complete))?;
    Ok((count, removed))
}

fn extension_patch_files(
    current_snapshot: &crate::native_export_status::ConfigDumpInfoSnapshot,
    storage_report: &crate::mssql_dump::StorageImageSourceExportReport,
    changed_ids: &BTreeSet<&str>,
) -> BTreeSet<String> {
    use crate::mssql_dump::incremental::CONFIG_DUMP_INFO;

    let owners = current_snapshot.owners();
    let mut selected_files = BTreeSet::<String>::new();
    let mut matched_ids = BTreeSet::<&str>::new();
    for entry in &storage_report.storage.entries {
        if changed_ids.contains(entry.logical_name.as_str()) {
            matched_ids.insert(entry.logical_name.as_str());
            for output in &entry.outputs {
                if output != CONFIG_DUMP_INFO {
                    selected_files.insert(output.clone());
                }
            }
        }
    }
    // If a changed ConfigDumpInfo entry had no direct row-level match in the
    // storage report, include all files of its owning object so nothing changed
    // can be omitted.
    let fallback_objects: BTreeSet<&str> = changed_ids
        .iter()
        .filter(|id| !matched_ids.contains(**id))
        .filter_map(|id| owners.by_id.get(*id).map(|owner| owner.object.as_str()))
        .collect();
    if !fallback_objects.is_empty() {
        for entry in &storage_report.storage.entries {
            if let Some(owner) = owners.by_id.get(&entry.logical_name)
                && fallback_objects.contains(owner.object.as_str())
            {
                for output in &entry.outputs {
                    if output != CONFIG_DUMP_INFO {
                        selected_files.insert(output.clone());
                    }
                }
            }
        }
    }
    selected_files
}

#[cfg(test)]
mod publication_tests {
    use super::*;
    use std::{
        fs,
        io::{self, Write},
    };

    fn root() -> crate::test_scratch::TestScratch {
        let root = std::env::temp_dir().join(format!("export-write-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        crate::test_scratch::TestScratch::adopt(fs::canonicalize(root).unwrap())
    }

    #[test]
    fn empty_object_output_is_refused_before_connection_resolution() {
        use std::ffi::OsString;
        let db = std::env::temp_dir().join(format!("missing-db-{}", uuid::Uuid::new_v4()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&db);
        let words = vec![
            "config".into(),
            "export".into(),
            "objects".into(),
            "--out=unused".into(),
            OsString::from(format!("--db-path={}", db.display())),
            "--platform=8.5.1".into(),
            "CommonModule.NoSuchObject".into(),
        ];
        let crate::dropin::Invocation::ExportQuery(request) =
            crate::dropin::parse::parse_infobase(&words).unwrap()
        else {
            panic!("expected query")
        };
        let mut args = crate::dropin::export_args(&request.export);
        args.output_dir.clear();
        let error = objects(&args, &request.objects, false).unwrap_err();
        assert_eq!(
            error.to_string(),
            "object output directory must not be empty"
        );
        assert!(!db.exists());
    }

    #[test]
    fn staged_objects_preflight_every_destination_before_replacing_any_file() {
        let root = root();
        let first = root.join("a.txt");
        fs::write(&first, b"original").unwrap();
        let blocked = root.join("z.txt");
        fs::create_dir(&blocked).unwrap();
        let sink = ObjectSink::new(root.to_path_buf()).unwrap();
        let staging = sink.staging.clone();
        sink.accept(&first, b"replacement").unwrap();
        sink.accept(&blocked, b"replacement").unwrap();
        assert_eq!(fs::read(&first).unwrap(), b"original");
        let error = sink.publish().unwrap_err();
        assert!(
            error
                .to_string()
                .contains("object output file is a directory")
        );
        assert_eq!(fs::read(&first).unwrap(), b"original");
        assert!(blocked.is_dir());
        drop(sink);
        assert!(!staging.exists());
    }

    #[test]
    fn extension_sync_removes_only_the_old_picture_even_after_interruption() -> Result<()> {
        use crate::mssql_dump::incremental::{CONFIG_DUMP_INFO, SyncPublication};

        for interrupted in [false, true] {
            let lab = root();
            let tree = lab.join("tree");
            let payload = lab.join("payload");
            let folder = "CommonPictures/Icon/Ext/Picture";
            for (destination, version, file, bytes) in [
                (&tree, "v1", "Picture.png", b"\x89PNG\r\n\x1a\n".as_slice()),
                (&payload, "v2", "Picture.gif", b"GIF89a".as_slice()),
            ] {
                fs::create_dir_all(destination.join(folder))?;
                fs::write(
                    destination.join(CONFIG_DUMP_INFO),
                    format!(
                        r#"<ConfigDumpInfo format="Hierarchical" version="2.20"><ConfigVersions>
                        <Metadata name="CommonPicture.Icon.Picture" id="p.0" configVersion="{version}"/>
                        </ConfigVersions></ConfigDumpInfo>"#
                    ),
                )?;
                fs::write(
                    destination.join(folder).with_extension("xml"),
                    format!("<ExtPicture><Picture><Abs>{file}</Abs></Picture></ExtPicture>"),
                )?;
                fs::write(destination.join(folder).join(file), bytes)?;
            }
            let notes = tree.join(folder).join("Picture.orig");
            fs::write(&notes, "keep")?;
            if interrupted {
                let mut publication = SyncPublication::prepare(&tree, true, &BTreeSet::new())?;
                let staged = lab.join("staged.xml");
                fs::copy(payload.join(folder).with_extension("xml"), &staged)?;
                publication.replace(&staged, &tree.join(folder).with_extension("xml"))?;
                // Stop after replacing the only XML naming the old payload.
                drop(publication);
                assert!(!tree.join(CONFIG_DUMP_INFO).exists());
            }
            let (_, removed) = sync_extension_files(&tree, &payload)?;
            assert_eq!(removed, [format!("{folder}/Picture.png")]);
            assert_eq!(fs::read(&notes)?, b"keep");
            for relative in crate::load::relative_files(&payload)? {
                assert_eq!(
                    fs::read(tree.join(&relative))?,
                    fs::read(payload.join(relative))?
                );
            }
        }
        Ok(())
    }

    #[test]
    fn partial_write_failure_removes_owned_staging_and_preserves_destination() {
        let root = root();
        let target = root.join("status.txt");
        fs::write(&target, b"original").unwrap();
        let error = guarded_write_with(&target, |file| {
            file.write_all(b"partial")?;
            Err(io::Error::other("injected write failure"))
        })
        .unwrap_err();
        assert!(format!("{error:#}").contains("injected write failure"));
        assert_eq!(fs::read(&target).unwrap(), b"original");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    }

    #[test]
    fn failed_rename_removes_owned_staging_and_preserves_directory() {
        let root = root();
        let target = root.join("directory");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("keep"), b"original").unwrap();
        let error = guarded_write(&target, b"replacement").unwrap_err();
        assert!(format!("{error:#}").contains("failed to publish"));
        assert_eq!(fs::read(target.join("keep")).unwrap(), b"original");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    }
}
