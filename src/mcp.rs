//! Local MCP adapter. Transport/lifecycle belongs to rmcp; configuration operations
//! belong to the shared stored_objects engine. No native platform process is run.
use crate::{
    server::infobases::{self, Entry},
    settings::{ENV_CONFIG, Settings, SettingsSources},
    stored_objects,
};
use anyhow::{Context, Result, bail, ensure};
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt, model::*, service::RequestContext};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

const MAX_RESULT: usize = 1024 * 1024;
const MAX_OBJECTS: usize = 32;
const TOOLS: &[(&str, &str)] = &[
    (
        "tree",
        "List children of the bound configuration tree. node is an optional engine tree id.",
    ),
    (
        "status",
        "Compare selected database objects with the fixed source root; reports changed, baseOnly and localOnly paths, including selected objects absent from the base.",
    ),
    (
        "export",
        "Export selected objects as bounded UTF-8/base64 files in memory; does not write disk files.",
    ),
    (
        "import",
        "Stage selected objects from the fixed source root into CONFIGSAVE, only with operator agent-write=true. Does not apply configuration; restart MCP after publication.",
    ),
    (
        "read",
        "Read one configuration-relative file from the bound database, in UTF-8 or base64.",
    ),
    (
        "compare",
        "Compare selected objects with the fixed source root, including local-only files and objects; same result schema as status.",
    ),
    (
        "translation_preview",
        "Preview the operator-bound translation profile for one configured target language without writing files or opening a database session.",
    ),
];

#[derive(Debug, clap::Args)]
pub struct McpArgs {
    /// Explicit common ibcmd-rs.toml; no settings discovery.
    #[arg(long)]
    pub settings: PathBuf,
    /// Optional separate policy TOML; defaults to [mcp] in --settings.
    #[arg(long)]
    pub policy: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
struct Policy {
    database: String,
    source_root: PathBuf,
    #[cfg_attr(not(any(unix, windows)), allow(dead_code))]
    translation_profile: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    mcp: Policy,
}

struct PinnedDir {
    #[cfg(unix)]
    handle: fs::File,
    #[cfg(windows)]
    path: PathBuf,
    #[cfg(windows)]
    id: (u32, u64),
    #[cfg(not(any(unix, windows)))]
    _handle: fs::File,
}

impl PinnedDir {
    fn open(path: &Path) -> Result<Self> {
        let canonical = fs::canonicalize(path)?;
        let handle = open_dir_nofollow(&canonical)?;
        #[cfg(unix)]
        {
            Ok(Self { handle })
        }
        #[cfg(windows)]
        {
            let id = win_file_id(&handle)?;
            Ok(Self {
                path: canonical,
                id,
            })
        }
        #[cfg(not(any(unix, windows)))]
        {
            Ok(Self { _handle: handle })
        }
    }

    #[cfg(any(unix, windows))]
    fn stamp(&self) -> Result<FileStamp> {
        #[cfg(unix)]
        {
            FileStamp::of_file(&self.handle)
        }
        #[cfg(windows)]
        {
            let handle = open_dir_nofollow(&self.path)?;
            ensure!(
                win_file_id(&handle)? == self.id,
                "pinned directory identity changed; restart required"
            );
            FileStamp::of_file(&handle)
        }
    }

    #[cfg(any(unix, windows))]
    fn verify_path(&self, path: &Path) -> Result<()> {
        ensure!(
            fs::canonicalize(path)? == path,
            "directory pathname alias changed"
        );
        let live = open_dir_nofollow(path)?;
        #[cfg(unix)]
        ensure!(
            same_file_identity(&self.handle, &live)?,
            "pinned directory identity changed; restart required"
        );
        #[cfg(windows)]
        ensure!(
            win_file_id(&live)? == self.id,
            "pinned directory identity changed; restart required"
        );
        Ok(())
    }
}

struct PinnedFile {
    #[cfg(unix)]
    handle: fs::File,
    #[cfg(windows)]
    id: (u32, u64),
    #[cfg(windows)]
    creation_time: u64,
    #[cfg(windows)]
    last_write_time: u64,
    #[cfg(windows)]
    file_size: u64,
    #[cfg(not(any(unix, windows)))]
    _handle: fs::File,
}

impl PinnedFile {
    fn open(path: &Path) -> Result<Self> {
        let handle = open_regular(path)?;
        #[cfg(unix)]
        {
            Ok(Self { handle })
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            let id = win_file_id(&handle)?;
            let meta = handle.metadata()?;
            Ok(Self {
                id,
                creation_time: meta.creation_time(),
                last_write_time: meta.last_write_time(),
                file_size: meta.file_size(),
            })
        }
        #[cfg(not(any(unix, windows)))]
        {
            Ok(Self { _handle: handle })
        }
    }

    #[cfg(any(unix, windows))]
    fn matches_handle(&self, live: &fs::File) -> Result<bool> {
        #[cfg(unix)]
        {
            same_file_identity(&self.handle, live)
        }
        #[cfg(windows)]
        {
            Ok(win_file_id(live)? == self.id)
        }
    }
}

struct Bound {
    agent_write: bool,
    invalidated: AtomicBool,
    settings_path: PathBuf,
    settings_bytes: Vec<u8>,
    policy_path: PathBuf,
    policy_bytes: Vec<u8>,
    rows_handle: Option<PinnedDir>,
    file_handle: Option<PinnedFile>,
    file_path: Option<PathBuf>,
    entry: Entry,
    root: PathBuf,
    root_handle: PinnedDir,
    #[cfg(any(unix, windows))]
    translation: Option<BoundTranslation>,
}

#[cfg(any(unix, windows))]
struct BoundTranslation {
    profile: crate::translation_preview::Profile,
    base: Option<PinnedTranslationInput>,
    dictionaries: Vec<PinnedTranslationInput>,
}

#[cfg(any(unix, windows))]
struct PinnedTranslationInput {
    path: PathBuf,
    handle: PinnedDir,
}

#[cfg(any(unix, windows))]
struct TranslationSnapshot<'a> {
    input: &'a PinnedTranslationInput,
    stamp: FileStamp,
    snapshot: SourceSnapshot,
}

#[cfg(any(unix, windows))]
impl PinnedTranslationInput {
    fn open(path: &Path) -> Result<Self> {
        let path = fs::canonicalize(path)?;
        let handle = PinnedDir::open(&path)?;
        Ok(Self { path, handle })
    }

    fn check_identity(&self, stamp: &FileStamp) -> Result<()> {
        ensure!(
            fs::canonicalize(&self.path)? == self.path,
            "MCP translation input changed, restart or retry"
        );
        let live = open_dir_nofollow(&self.path)?;
        ensure!(
            FileStamp::of_file(&live)? == *stamp,
            "MCP translation input changed, restart or retry"
        );
        Ok(())
    }

    fn capture(&self, scope: SnapshotScope) -> Result<TranslationSnapshot<'_>> {
        let stamp = self.handle.stamp()?;
        self.check_identity(&stamp)?;
        Ok(TranslationSnapshot {
            input: self,
            stamp,
            snapshot: SourceSnapshot::capture_scoped(&self.handle, scope)?,
        })
    }
}

#[cfg(any(unix, windows))]
impl TranslationSnapshot<'_> {
    fn validate(&self) -> Result<()> {
        self.snapshot.validate(&self.input.handle)?;
        self.input.check_identity(&self.stamp)
    }
}

#[cfg(any(unix, windows))]
impl BoundTranslation {
    fn open(id: &str, raw: &str, settings_path: &Path, source_root: &Path) -> Result<Self> {
        let mut profiles = crate::translation_preview::profiles(raw, settings_path)?;
        let profile = profiles
            .remove(id)
            .context("unknown MCP translation profile")?;
        ensure!(
            fs::canonicalize(&profile.source_root)? == source_root,
            "MCP translation profile must use the fixed source root"
        );
        let base = profile
            .base_root
            .as_deref()
            .map(PinnedTranslationInput::open)
            .transpose()?;
        let dictionaries = profile
            .dictionary_projects
            .iter()
            .map(|path| PinnedTranslationInput::open(path))
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            profile,
            base,
            dictionaries,
        })
    }

    fn preview(&self, source: &PinnedDir, language: &str) -> Result<Value> {
        use ibcmd_translation::{DictionaryProject, StoragePreferences};

        self.profile.target(language)?;
        let mut snapshot = SourceSnapshot::capture_scoped(source, SnapshotScope::Translation)?;
        let key = crate::translation_preview::STORAGE_SETTINGS;
        ensure!(
            !snapshot.files.contains_key(".settings") && !snapshot.listings.contains_key(key),
            "invalid translation settings path"
        );
        let preferences = snapshot
            .files
            .get(key)
            .map(|bytes| StoragePreferences::from_bytes(&self.profile.source_root.join(key), bytes))
            .transpose()?
            .flatten();
        let tree = snapshot.take_tree()?;
        self.profile.validate_base_source(&tree)?;
        let mut base_snapshot = self
            .base
            .as_ref()
            .map(|input| input.capture(SnapshotScope::Translation))
            .transpose()?;
        let base = base_snapshot
            .as_mut()
            .map(|evidence| evidence.snapshot.take_tree())
            .transpose()?;
        let (owner, base_owner) = self.profile.owners(&tree, base.as_ref())?;
        let mut evidence = Vec::with_capacity(self.dictionaries.len());
        let dictionaries = self
            .dictionaries
            .iter()
            .map(|input| {
                let mut captured = input.capture(SnapshotScope::Dictionary)?;
                let snapshot = &mut captured.snapshot;
                ensure!(
                    snapshot.listings.contains_key("src"),
                    "dictionary src directory required"
                );
                ensure!(
                    !snapshot.files.contains_key("DT-INF")
                        && !snapshot.listings.contains_key("DT-INF/DEPENDENT.PMF"),
                    "invalid dictionary manifest path"
                );
                let dictionary =
                    DictionaryProject::read_snapshot(&input.path, &snapshot.files, &owner)?;
                snapshot.files.clear();
                evidence.push(captured);
                Ok(dictionary)
            })
            .collect::<Result<Vec<_>>>()?;
        let inventory = self.profile.preview_tree(
            &tree,
            &owner,
            base_owner.as_deref().zip(base.as_ref()),
            &dictionaries,
            language,
            preferences.as_ref(),
        )?;
        snapshot.validate(source)?;
        for evidence in base_snapshot.into_iter().chain(evidence) {
            evidence.validate()?;
        }
        Ok(json!({"inventory": inventory}))
    }
}

impl Bound {
    fn open(path: &Path, policy: &Path) -> Result<Self> {
        let settings_path = fs::canonicalize(path).context("MCP settings file unavailable")?;
        let settings_bytes = bounded_file(&settings_path, MAX_RESULT)?;
        ensure!(
            settings_bytes.len() <= MAX_RESULT,
            "MCP settings exceeds limit"
        );
        let policy_path = fs::canonicalize(policy)?;
        let policy_bytes = bounded_file(&policy_path, MAX_RESULT)?;
        ensure!(policy_bytes.len() <= MAX_RESULT, "MCP policy exceeds limit");
        let document: Document = if policy_path == settings_path {
            let document: toml::Value = toml::from_str(std::str::from_utf8(&policy_bytes)?)?;
            Document {
                mcp: document
                    .get("mcp")
                    .context("[mcp] policy required")?
                    .clone()
                    .try_into()?,
            }
        } else {
            toml::from_str(std::str::from_utf8(&policy_bytes)?)?
        };
        let settings = Settings::from_sources(&SettingsSources {
            env: &|name| (name == ENV_CONFIG).then(|| settings_path.display().to_string()),
            executable: None,
            current_dir: None,
            app_data: None,
            native_config: None,
        })?;
        ensure!(
            fs::read(&settings_path)? == settings_bytes,
            "settings changed during startup"
        );
        let entry = infobases::entries(&settings, &[])?
            .into_iter()
            .find(|entry| entry.id == document.mcp.database)
            .context("MCP database must name a configured fixed entry")?;
        ensure!(!entry.mask, "MCP database masks are forbidden");
        ensure!(
            (entry.rows_dir.is_some() || entry.db_path.is_some()) && entry.server.is_none(),
            "only local rows or file databases supported"
        );
        // The common parser reads files itself. Bind its selected entry to the
        // exact initial bytes too, so a transient settings substitution cannot
        // redirect the session between the two reads.
        let raw: toml::Value = toml::from_str(std::str::from_utf8(&settings_bytes)?)?;
        let matches = raw
            .get("database")
            .and_then(toml::Value::as_array)
            .context("database table required")?
            .iter()
            .filter(|item| {
                item.get("name").and_then(toml::Value::as_str) == Some(entry.name.as_str())
            })
            .collect::<Vec<_>>();
        ensure!(matches.len() == 1, "database must have one exact binding");
        let original = matches[0];
        ensure!(original.get("server").is_none(), "offline target required");
        let key = if entry.db_path.is_some() {
            "db-path"
        } else {
            "rows-dir"
        };
        let original_path = original
            .get(key)
            .and_then(toml::Value::as_str)
            .context("local target path required")?;
        let original_path = settings_path.parent().unwrap().join(original_path);
        let selected_path = entry.db_path.as_deref().or(entry.rows_dir.as_deref());
        ensure!(
            selected_path == Some(original_path.as_path()),
            "settings identity changed during parse"
        );
        ensure!(
            original
                .get("platform")
                .and_then(toml::Value::as_str)
                .map(crate::platform::parse)
                .transpose()?
                .is_some_and(|platform| platform == entry.spec),
            "platform identity mismatch"
        );
        let requested = if document.mcp.source_root.is_absolute() {
            document.mcp.source_root
        } else {
            policy_path.parent().unwrap().join(document.mcp.source_root)
        };
        let root = fs::canonicalize(requested).context("MCP source root unavailable")?;
        ensure!(root.is_dir(), "MCP source root must be a directory");
        let root_handle = PinnedDir::open(&root)?;
        #[cfg(any(unix, windows))]
        let translation = document
            .mcp
            .translation_profile
            .as_deref()
            .map(|id| {
                BoundTranslation::open(
                    id,
                    std::str::from_utf8(&settings_bytes)?,
                    &settings_path,
                    &root,
                )
            })
            .transpose()?;
        let rows_handle = entry.rows_dir.as_deref().map(PinnedDir::open).transpose()?;
        let file_path = entry
            .db_path
            .as_ref()
            .map(|path| fs::canonicalize(ibcmd_filedb::data_file(path)))
            .transpose()?;
        let file_handle = file_path.as_deref().map(PinnedFile::open).transpose()?;
        let agent_write = original.get("agent-write").and_then(toml::Value::as_bool) == Some(true);
        Ok(Self {
            agent_write,
            invalidated: AtomicBool::new(false),
            settings_path,
            settings_bytes,
            policy_path,
            policy_bytes,
            rows_handle,
            file_handle,
            file_path,
            entry,
            root,
            root_handle,
            #[cfg(any(unix, windows))]
            translation,
        })
    }

    fn authorize(&self) -> Result<()> {
        ensure!(
            !self.invalidated.load(Ordering::SeqCst),
            "MCP stage published; restart required"
        );
        ensure!(
            bounded_file(&self.settings_path, MAX_RESULT)? == self.settings_bytes,
            "MCP settings changed; restart required"
        );
        ensure!(
            bounded_file(&self.policy_path, MAX_RESULT)? == self.policy_bytes,
            "MCP policy changed; restart required"
        );
        // Pin root identity for this process. A rename/replacement requires a new session.
        #[cfg(any(unix, windows))]
        {
            if let (Some(handle), Some(path)) = (&self.rows_handle, &self.entry.rows_dir) {
                handle.verify_path(path)?;
            }
            if let (Some(handle), Some(path)) = (&self.file_handle, &self.file_path) {
                ensure!(
                    fs::canonicalize(path)? == *path,
                    "file database pathname alias changed"
                );
                #[cfg(unix)]
                let live = open_regular(path)?;
                #[cfg(windows)]
                let live = open_metadata_nofollow(path)?;
                ensure!(
                    handle.matches_handle(&live)?,
                    "MCP file database identity changed; restart required"
                );
            }
            self.root_handle.verify_path(&self.root)?;
        }
        ensure!(!self.entry.mask, "fixed database required");
        Ok(())
    }

    fn execute(&self, name: &str, args: Args) -> Result<Value> {
        self.authorize()?;
        crate::cancel::check()?;
        if name == "translation_preview" {
            return self.translation_preview(
                args.target_language
                    .as_deref()
                    .context("targetLanguage is required")?,
            );
        }
        if name == "import" {
            let plan = self.prepare_import(&args.objects)?;
            return self.publish_import(plan);
        }
        let before = self.rows_fingerprint()?;
        let (source, rows) = if let Some(path) = &self.file_path {
            (
                stored_objects::ConfigSource::FileDb(path.clone()),
                self.snapshot_file_db()?,
            )
        } else {
            (
                stored_objects::ConfigSource::RowsDir(
                    self.entry
                        .rows_dir
                        .clone()
                        .context("rows source required")?,
                ),
                self.snapshot_rows()?,
            )
        };
        // Each request uses one immutable locked snapshot, never a cached view
        // or a fresh path-based database open after authorization.
        let mut config =
            stored_objects::StoredConfiguration::from_rows_snapshot(source, self.entry.spec, rows);
        let mut source_snapshot = None;
        let result = match name {
            "tree" => json!({"nodes": config.children(args.node.as_deref())?}),
            "read" => {
                let path = args.path.context("read requires path")?;
                validate_relative(&path)?;
                let (object, path) = config.read_file(&path)?;
                json!({"path":path, "version":object.version, "file": object.files.get(&path).map(|bytes| encoded(bytes)).transpose()?})
            }
            "status" | "compare" => {
                ensure!(
                    !args.objects.is_empty() && args.objects.len() <= MAX_OBJECTS,
                    "select 1..32 objects"
                );
                let source = self.snapshot_source()?;
                let statuses =
                    config.status_snapshot(&args.objects, &source.files, &|_, _, _| {})?;
                source_snapshot = Some(source);
                json!({"objects": statuses, "comparisonScope":"selected-objects"})
            }
            "export" => {
                ensure!(
                    !args.objects.is_empty() && args.objects.len() <= MAX_OBJECTS,
                    "select 1..32 objects"
                );
                export_payload(&mut config, &args.objects)?
            }
            _ => bail!("unknown tool"),
        };
        if let Some(snapshot) = source_snapshot {
            snapshot.validate(&self.root_handle)?;
        }
        self.authorize()?;
        ensure!(
            before == self.rows_fingerprint()?,
            "target_changed: restart or retry with a stable target"
        );
        crate::cancel::check()?;
        ensure!(
            serde_json::to_vec(&result)?.len() <= MAX_RESULT,
            "output_limit: select fewer objects"
        );
        Ok(result)
    }

    fn translation_enabled(&self) -> bool {
        #[cfg(any(unix, windows))]
        {
            self.translation.is_some()
        }
        #[cfg(not(any(unix, windows)))]
        {
            false
        }
    }

    fn translation_preview(&self, language: &str) -> Result<Value> {
        #[cfg(any(unix, windows))]
        {
            let translation = self
                .translation
                .as_ref()
                .context("MCP translation profile is not configured")?;
            let result = translation.preview(&self.root_handle, language)?;
            self.authorize()?;
            ensure!(
                serde_json::to_vec(&result)?.len() <= MAX_RESULT,
                "translation output_limit"
            );
            Ok(result)
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = language;
            bail!("secure source snapshots require Unix or Windows")
        }
    }

    fn authorize_write(&self, consumed: &fs::Metadata) -> Result<()> {
        self.authorize()?;
        ensure!(
            self.agent_write,
            "write_denied: explicit fixed database agent-write required"
        );
        let pinned_file = self
            .file_handle
            .as_ref()
            .context("write_denied: file database required")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let pinned = pinned_file.handle.metadata()?;
            ensure!(
                consumed.is_file()
                    && (consumed.dev(), consumed.ino()) == (pinned.dev(), pinned.ino()),
                "consumed write target identity mismatch"
            );
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
            ensure!(
                consumed.is_file()
                    && consumed.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
                    && consumed.creation_time() == pinned_file.creation_time
                    && consumed.last_write_time() == pinned_file.last_write_time
                    && consumed.file_size() == pinned_file.file_size,
                "consumed write target identity mismatch"
            );
        }
        #[cfg(not(any(unix, windows)))]
        bail!("secure file writes require Unix or Windows");
        ensure!(consumed.len() <= 128 * 1024 * 1024, "file input limit");
        crate::cancel::check()?;
        Ok(())
    }

    fn prepare_import(&self, objects: &[String]) -> Result<PreparedImport> {
        self.authorize()?;
        ensure!(
            self.agent_write && self.file_path.is_some(),
            "write_denied: fixed file database opt-in required"
        );
        ensure!(
            !objects.is_empty() && objects.len() <= MAX_OBJECTS,
            "select 1..32 objects"
        );
        // Apply the MCP source budget before the shared backend's own held
        // source inventory. Revalidate it again in the publication guard.
        let mut source = self.snapshot_source()?;
        let plan = crate::file_import::prepare_guarded_with_source_limits(
            self.file_path.as_ref().unwrap(),
            &self.root,
            &crate::file_import::Selection {
                objects: objects.to_vec(),
                ..Default::default()
            },
            self.entry.spec,
            &mut |metadata| self.authorize_write(metadata),
            crate::file_import::ReadControl {
                limits: file_read_limits(),
                check: Arc::new(|| {
                    crate::cancel::check()
                        .map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))
                }),
            },
            crate::mssql_source_change::SourceInventoryLimits {
                max_files: 100_000,
                max_file_bytes: 128 * 1024 * 1024,
                max_total_bytes: 128 * 1024 * 1024,
            },
        )?;
        source.validate(&self.root_handle)?;
        ensure!(plan.summary().ready, "import has unresolved dependencies");
        self.authorize()?;
        // Retain the descriptor census through publication, not a second copy of source bytes.
        source.files.clear();
        Ok(PreparedImport { plan, source })
    }

    fn publish_import(&self, prepared: PreparedImport) -> Result<Value> {
        let PreparedImport { plan, source } = prepared;
        let warning = plan.summary().warning;
        let warnings = plan.summary().warnings.clone();
        // The actual descriptor is checked before metadata parsing and again
        // INSIDE the atomic publication callback. Model parameters never enter
        // target, policy, settings, source root, or opt-in selection.
        let result = plan.publish_guarded(
            self.file_path.as_ref().context("file target required")?,
            &mut |metadata| {
                self.authorize_write(metadata)?;
                source.validate(&self.root_handle)?;
                // Recheck operator authorization after the potentially long census.
                self.authorize_write(metadata)
            },
        );
        let rows_staged = match result {
            Ok(report) => Some(report.rows_after),
            Err(error)
                if error
                    .downcast_ref::<ibcmd_filedb::Error>()
                    .is_some_and(|error| {
                        matches!(error, ibcmd_filedb::Error::Published { .. })
                    }) =>
            {
                // Publication happened. Never expose recovery filesystem paths.
                None
            }
            Err(error) => return Err(error),
        };
        self.invalidated.store(true, Ordering::SeqCst);
        Ok(import_response(rows_staged, warning, &warnings))
    }

    #[cfg(any(unix, windows))]
    fn snapshot_file_db(&self) -> Result<BTreeMap<String, Arc<Vec<u8>>>> {
        let path = self.file_path.as_ref().context("file target required")?;
        #[cfg(unix)]
        let file = open_regular(path)?;
        #[cfg(windows)]
        let file = open_regular_read_locked(path)?;
        let current = file.metadata()?;
        let pinned_file = self
            .file_handle
            .as_ref()
            .context("file identity required")?;
        ensure!(
            pinned_file.matches_handle(&file)?,
            "file target identity mismatch"
        );
        ensure!(current.len() <= 128 * 1024 * 1024, "file input limit");
        let mut db = ibcmd_filedb::FileDb::from_file_with_limits(file, file_read_limits(), || {
            crate::cancel::check().map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))
        })
        .map_err(|_| anyhow::anyhow!("file database unavailable"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let pinned = pinned_file.handle.metadata()?;
            ensure!(
                (db.metadata().dev(), db.metadata().ino()) == (pinned.dev(), pinned.ino()),
                "consumed target identity mismatch"
            );
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            ensure!(
                db.metadata().creation_time() == pinned_file.creation_time
                    && db.metadata().last_write_time() == pinned_file.last_write_time
                    && db.metadata().file_size() == pinned_file.file_size,
                "consumed target identity mismatch"
            );
        }
        crate::cancel::check()?;
        let rows = crate::mssql_dump::file_db_rows_from_reader(&mut db)?;
        ensure!(
            rows.len() <= 100_000
                && rows
                    .values()
                    .try_fold(0usize, |total, row| total.checked_add(row.len()))
                    .is_some_and(|total| total <= 128 * 1024 * 1024),
            "file rows limit"
        );
        crate::cancel::check()?;
        Ok(rows)
    }
    #[cfg(not(any(unix, windows)))]
    fn snapshot_file_db(&self) -> Result<BTreeMap<String, Arc<Vec<u8>>>> {
        bail!("secure file snapshots require Unix or Windows")
    }

    #[cfg(any(unix, windows))]
    fn snapshot_rows(&self) -> Result<BTreeMap<String, Arc<Vec<u8>>>> {
        let handle = self.rows_handle.as_ref().context("offline rows required")?;
        let root = self
            .entry
            .rows_dir
            .as_ref()
            .context("offline rows required")?;
        let mut parts = BTreeMap::<String, BTreeMap<usize, Vec<u8>>>::new();
        let mut total = 0usize;
        for (index, entry) in fs::read_dir(root)?.enumerate() {
            ensure!(index < 100_000, "snapshot part count limit");
            crate::cancel::check()?;
            let entry = entry?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| anyhow::anyhow!("invalid row name"))?;
            let stem = name.strip_suffix(".bin").context("invalid row file")?;
            let (row, part) = stem.rsplit_once("__part").context("invalid row part")?;
            ensure!(
                !row.is_empty() && part.bytes().all(|c| c.is_ascii_digit()),
                "invalid row part"
            );
            let part: usize = part.parse()?;
            ensure!(part < 100_000, "row part limit");
            let bytes =
                read_confined(handle, &name, 128 * 1024 * 1024)?.context("row disappeared")?;
            total = total.checked_add(bytes.len()).context("snapshot limit")?;
            ensure!(
                total <= 128 * 1024 * 1024 && parts.len() < 100_000,
                "snapshot input limit"
            );
            ensure!(
                parts
                    .entry(row.to_string())
                    .or_default()
                    .insert(part, bytes)
                    .is_none(),
                "duplicate row part"
            );
        }
        parts
            .into_iter()
            .map(|(name, parts)| {
                let mut bytes = Vec::new();
                for (expected, (part, payload)) in parts.into_iter().enumerate() {
                    ensure!(part == expected, "missing row part");
                    bytes.extend(payload);
                }
                Ok((name, Arc::new(bytes)))
            })
            .collect()
    }
    #[cfg(not(any(unix, windows)))]
    fn snapshot_rows(&self) -> Result<BTreeMap<String, Arc<Vec<u8>>>> {
        bail!("secure snapshot reads currently require Unix or Windows")
    }

    fn rows_fingerprint(&self) -> Result<Option<Vec<u8>>> {
        let Some(root) = &self.entry.rows_dir else {
            return Ok(None);
        };
        // Offline inputs must be ordinary files under a stable root. Refuse
        // symlinks (including ancestor symlinks) and suppress results on changes.
        ensure!(
            fs::canonicalize(root)? == *root,
            "rows root must be canonical and contain no symlink aliases"
        );
        let mut digest = Sha256::new();
        let mut entries = Vec::new();
        for entry in fs::read_dir(root)? {
            crate::cancel::check()?;
            ensure!(entries.len() < 100_000, "rows input limit");
            entries.push(entry?);
        }
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let metadata = fs::symlink_metadata(entry.path())?;
            ensure!(
                metadata.is_file() && !metadata.file_type().is_symlink(),
                "rows must contain ordinary files only"
            );
            digest.update(entry.file_name().to_string_lossy().as_bytes());
            digest.update(metadata.len().to_le_bytes());
            digest.update(format!("{:?}", metadata.modified()?));
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                digest.update(metadata.ino().to_le_bytes());
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
                ensure!(
                    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
                    "rows must contain ordinary files only"
                );
                let opened = open_regular(&entry.path())?;
                let (vol, idx) = win_file_id(&opened)?;
                digest.update(vol.to_le_bytes());
                digest.update(idx.to_le_bytes());
            }
        }
        Ok(Some(digest.finalize().to_vec()))
    }

    #[cfg(any(unix, windows))]
    fn snapshot_source(&self) -> Result<SourceSnapshot> {
        SourceSnapshot::capture(&self.root_handle)
    }
    #[cfg(not(any(unix, windows)))]
    fn snapshot_source(&self) -> Result<SourceSnapshot> {
        bail!("secure source snapshots require Unix or Windows")
    }
}

struct PreparedImport {
    plan: crate::file_import::Plan,
    source: SourceSnapshot,
}

struct SourceSnapshot {
    files: BTreeMap<String, Vec<u8>>,
    #[cfg(any(unix, windows))]
    stamps: BTreeMap<String, SourceWitness>,
    /// The entry names of every directory: a file added or renamed within one
    /// tick of the file system's coarse timestamp clock leaves the
    /// directory's stamp unchanged.
    #[cfg(any(unix, windows))]
    listings: BTreeMap<String, Vec<String>>,
}
#[cfg(any(unix, windows))]
#[derive(PartialEq, Eq)]
struct FileStamp {
    dev: u64,
    ino: u64,
    len: u64,
    modified: (i64, i64),
    changed: (i64, i64),
    directory: bool,
}
#[cfg(any(unix, windows))]
struct SourceWitness {
    stamp: FileStamp,
    // Prepared imports release snapshot payloads before the final census.
    // Keep the content fact when equal metadata can hide a same-tick rewrite.
    content_digest: Option<sha2::digest::Output<Sha256>>,
}
#[cfg(unix)]
impl FileStamp {
    fn of_file(file: &fs::File) -> Result<Self> {
        Ok(Self::of(&file.metadata()?))
    }
    fn of(metadata: &fs::Metadata) -> Self {
        use std::os::unix::fs::MetadataExt;
        Self {
            dev: metadata.dev(),
            ino: metadata.ino(),
            len: metadata.len(),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
            changed: (metadata.ctime(), metadata.ctime_nsec()),
            directory: metadata.is_dir(),
        }
    }
}
#[cfg(windows)]
impl FileStamp {
    fn of_file(file: &fs::File) -> Result<Self> {
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        };
        let info = win_file_info(file)?;
        ensure!(
            info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "reparse point is not allowed"
        );
        let len = (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow);
        let ino = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
        Ok(Self {
            dev: u64::from(info.dwVolumeSerialNumber),
            ino,
            len,
            modified: (
                i64::from(info.ftLastWriteTime.dwHighDateTime),
                i64::from(info.ftLastWriteTime.dwLowDateTime),
            ),
            changed: (
                i64::from(info.ftCreationTime.dwHighDateTime),
                i64::from(info.ftCreationTime.dwLowDateTime),
            ),
            directory: info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0,
        })
    }
}
#[cfg(any(unix, windows))]
#[derive(Clone, Copy)]
enum SnapshotScope {
    Designer,
    Translation,
    Dictionary,
}

#[cfg(any(unix, windows))]
impl SnapshotScope {
    fn includes(self, prefix: &str, path: &str, name: &str) -> Result<bool> {
        match self {
            Self::Designer => {
                ensure!(
                    !name.starts_with('.'),
                    "hidden source entries are not allowed"
                );
                Ok(true)
            }
            Self::Translation => Ok(
                if prefix == ".settings" || prefix.starts_with(".settings/") {
                    path == crate::translation_preview::STORAGE_SETTINGS
                } else {
                    !name.starts_with('.') || matches!(path, ".project" | ".settings")
                },
            ),
            Self::Dictionary => Ok(match prefix {
                "" => matches!(name, "src" | "DT-INF"),
                "DT-INF" => name == "DEPENDENT.PMF",
                _ => path.starts_with("src/"),
            }),
        }
    }
}

#[cfg(any(unix, windows))]
impl SourceSnapshot {
    fn take_tree(&mut self) -> Result<ibcmd_xml::source_tree::SourceTree> {
        use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree};

        let tree = SourceTree::new(
            std::mem::take(&mut self.files)
                .into_iter()
                .map(|(path, bytes)| SourceEntry::from_bytes(SourcePath::new(path)?, bytes))
                .collect::<Result<Vec<_>, _>>()?,
        )?;
        ibcmd_edt::validate_xml_source_tree(&tree)?;
        Ok(tree)
    }

    fn capture(root: &PinnedDir) -> Result<Self> {
        Self::capture_scoped(root, SnapshotScope::Designer)
    }
    fn capture_scoped(root: &PinnedDir, scope: SnapshotScope) -> Result<Self> {
        let mut snapshot = Self {
            files: BTreeMap::new(),
            stamps: BTreeMap::new(),
            listings: BTreeMap::new(),
        };
        walk_source(root, "", 0, &mut snapshot, &mut 0, &mut 0, scope)?;
        snapshot.validate(root)?;
        Ok(snapshot)
    }
    fn validate(&self, root: &PinnedDir) -> Result<()> {
        for (path, witness) in &self.stamps {
            crate::cancel::check()?;
            let stamp = &witness.stamp;
            let file = if path.is_empty() {
                #[cfg(unix)]
                {
                    root.handle.try_clone()?
                }
                #[cfg(windows)]
                {
                    root.verify_path(&root.path)?;
                    open_dir_nofollow(&root.path)?
                }
            } else {
                open_confined(root, path)?.context("source entry disappeared")?
            };
            ensure!(
                FileStamp::of_file(&file)? == *stamp,
                "source census changed; retry required"
            );
            if let Some(names) = self.listings.get(path) {
                ensure!(
                    directory_names(root, path, &file)? == *names,
                    "source census changed; retry required"
                );
            }
            if !stamp.directory {
                let expected = witness
                    .content_digest
                    .as_ref()
                    .context("source content witness missing")?;
                let limit = usize::try_from(stamp.len).context("source input limit")?;
                let bytes = read_bounded_data(&file, limit)?;
                ensure!(
                    &source_content_digest(&bytes)? == expected,
                    "source census changed; retry required"
                );
            }
        }
        Ok(())
    }
}
#[cfg(not(any(unix, windows)))]
impl SourceSnapshot {
    fn validate(&self, _: &PinnedDir) -> Result<()> {
        bail!("secure source snapshots require Unix or Windows")
    }
}

#[cfg(any(unix, windows))]
fn source_content_digest(bytes: &[u8]) -> Result<sha2::digest::Output<Sha256>> {
    let mut digest = Sha256::new();
    for chunk in bytes.chunks(64 * 1024) {
        crate::cancel::check()?;
        digest.update(chunk);
    }
    Ok(digest.finalize())
}

#[cfg(unix)]
fn walk_source(
    directory: &PinnedDir,
    prefix: &str,
    depth: usize,
    snapshot: &mut SourceSnapshot,
    entries: &mut usize,
    used: &mut usize,
    scope: SnapshotScope,
) -> Result<()> {
    walk_source_fd(
        &directory.handle,
        prefix,
        depth,
        snapshot,
        entries,
        used,
        scope,
    )
}

#[cfg(unix)]
fn walk_source_fd(
    directory: &fs::File,
    prefix: &str,
    depth: usize,
    snapshot: &mut SourceSnapshot,
    entries: &mut usize,
    used: &mut usize,
    scope: SnapshotScope,
) -> Result<()> {
    use rustix::fs::{Dir, Mode, OFlags, openat};
    ensure!(depth <= 64, "source directory depth limit");
    let before = FileStamp::of_file(directory)?;
    // Compare all names for race detection, including entries outside the read scope.
    let mut names = Vec::new();
    for entry in Dir::read_from(directory)? {
        crate::cancel::check()?;
        let entry = entry?;
        let name = entry.file_name().to_str()?;
        // Reject dot entries consistently before status/compare or shared import custody.
        // Only the directory iterator pseudo-entries are ignored.
        if name == "." || name == ".." {
            continue;
        }
        names.push(name.to_string());
        *entries += 1;
        ensure!(*entries <= 100_000, "source entry count limit");
        let path = if prefix.is_empty() {
            name.to_string()
        } else {
            format!("{prefix}/{name}")
        };
        if !scope.includes(prefix, &path, name)? {
            continue;
        }
        validate_relative(&path)?;
        let fd = openat(
            directory,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        let file = fs::File::from(fd);
        let metadata = file.metadata()?;
        if metadata.is_dir() {
            walk_source_fd(&file, &path, depth + 1, snapshot, entries, used, scope)?;
        } else {
            ensure!(
                metadata.is_file(),
                "source must contain ordinary files/directories only"
            );
            let remaining = (128usize * 1024 * 1024)
                .checked_sub(*used)
                .context("source input limit")?;
            let bytes = read_bounded_data(&file, remaining)?;
            *used = used
                .checked_add(bytes.len())
                .context("source input limit")?;
            snapshot.stamps.insert(
                path.clone(),
                SourceWitness {
                    stamp: FileStamp::of(&metadata),
                    content_digest: Some(source_content_digest(&bytes)?),
                },
            );
            snapshot.files.insert(path, bytes);
        }
    }
    ensure!(
        FileStamp::of_file(directory)? == before,
        "source directory changed during enumeration"
    );
    snapshot.stamps.insert(
        prefix.to_string(),
        SourceWitness {
            stamp: before,
            content_digest: None,
        },
    );
    names.sort();
    snapshot.listings.insert(prefix.to_string(), names);
    Ok(())
}

#[cfg(windows)]
fn walk_source(
    root: &PinnedDir,
    prefix: &str,
    depth: usize,
    snapshot: &mut SourceSnapshot,
    entries: &mut usize,
    used: &mut usize,
    scope: SnapshotScope,
) -> Result<()> {
    ensure!(depth <= 64, "source directory depth limit");
    let dir_path = if prefix.is_empty() {
        root.path.clone()
    } else {
        root.path.join(prefix)
    };
    let dir_handle = if prefix.is_empty() {
        root.verify_path(&root.path)?;
        open_dir_nofollow(&root.path)?
    } else {
        open_dir_nofollow(&dir_path)?
    };
    let before = FileStamp::of_file(&dir_handle)?;
    let mut names = Vec::new();
    for entry in fs::read_dir(&dir_path)? {
        crate::cancel::check()?;
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("non-UTF8 source entry name"))?;
        if name == "." || name == ".." {
            continue;
        }
        names.push(name.clone());
        *entries += 1;
        ensure!(*entries <= 100_000, "source entry count limit");
        let path = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if !scope.includes(prefix, &path, &name)? {
            continue;
        }
        validate_relative(&path)?;
        let child_path = dir_path.join(&name);
        let file = open_entry_nofollow(&child_path)?;
        let stamp = FileStamp::of_file(&file)?;
        if stamp.directory {
            walk_source(root, &path, depth + 1, snapshot, entries, used, scope)?;
        } else {
            ensure!(
                file.metadata()?.is_file(),
                "source must contain ordinary files/directories only"
            );
            let remaining = (128usize * 1024 * 1024)
                .checked_sub(*used)
                .context("source input limit")?;
            let bytes = read_bounded_data(&file, remaining)?;
            *used = used
                .checked_add(bytes.len())
                .context("source input limit")?;
            snapshot.stamps.insert(
                path.clone(),
                SourceWitness {
                    stamp,
                    content_digest: Some(source_content_digest(&bytes)?),
                },
            );
            snapshot.files.insert(path, bytes);
        }
    }
    let after_handle = open_dir_nofollow(&dir_path)?;
    ensure!(
        FileStamp::of_file(&after_handle)? == before,
        "source directory changed during enumeration"
    );
    snapshot.stamps.insert(
        prefix.to_string(),
        SourceWitness {
            stamp: before,
            content_digest: None,
        },
    );
    names.sort();
    snapshot.listings.insert(prefix.to_string(), names);
    Ok(())
}

/// The sorted entry names of `directory`, without `.` and `..`, as
/// `walk_source` lists them.
#[cfg(unix)]
fn directory_names(_root: &PinnedDir, _rel: &str, directory: &fs::File) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in rustix::fs::Dir::read_from(directory)? {
        crate::cancel::check()?;
        let entry = entry?;
        let name = entry.file_name().to_str()?;
        if name != "." && name != ".." {
            names.push(name.to_string());
        }
    }
    names.sort();
    Ok(names)
}

#[cfg(windows)]
fn directory_names(root: &PinnedDir, rel: &str, directory: &fs::File) -> Result<Vec<String>> {
    let dir_path = if rel.is_empty() {
        root.path.clone()
    } else {
        root.path.join(rel)
    };
    let live_before = open_dir_nofollow(&dir_path)?;
    ensure!(
        same_file_identity(directory, &live_before)?,
        "source directory identity changed during listing"
    );
    let mut names = Vec::new();
    for entry in fs::read_dir(&dir_path)? {
        crate::cancel::check()?;
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("non-UTF8 directory entry name"))?;
        if name != "." && name != ".." {
            names.push(name);
        }
    }
    let live_after = open_dir_nofollow(&dir_path)?;
    ensure!(
        same_file_identity(directory, &live_after)?,
        "source directory identity changed during listing"
    );
    names.sort();
    Ok(names)
}

fn read_bounded_data(mut file: &fs::File, limit: usize) -> Result<Vec<u8>> {
    let before = file.metadata()?;
    ensure!(
        before.is_file() && before.len() <= limit as u64,
        "input limit or special file"
    );
    #[cfg(any(unix, windows))]
    let stamp_before = FileStamp::of_file(file)?;
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        crate::cancel::check()?;
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        ensure!(count <= limit.saturating_sub(bytes.len()), "input limit");
        bytes.extend_from_slice(&buffer[..count]);
    }
    #[cfg(any(unix, windows))]
    ensure!(
        FileStamp::of_file(file)? == stamp_before,
        "source changed while reading"
    );
    #[cfg(not(any(unix, windows)))]
    {
        let after = file.metadata()?;
        ensure!(
            before.len() == after.len() && before.modified()? == after.modified()?,
            "source changed while reading"
        );
    }
    Ok(bytes)
}

#[cfg(any(unix, windows))]
fn read_confined(root: &PinnedDir, path: &str, limit: usize) -> Result<Option<Vec<u8>>> {
    Ok(open_confined(root, path)?
        .map(|file| read_bounded_data(&file, limit))
        .transpose()?)
}

#[cfg(unix)]
fn open_confined(root: &PinnedDir, path: &str) -> Result<Option<fs::File>> {
    use rustix::fs::{Mode, OFlags, openat};
    validate_relative(path)?;
    let mut directory = root.handle.try_clone()?;
    let components = Path::new(path).components().collect::<Vec<_>>();
    for (index, component) in components.iter().enumerate() {
        crate::cancel::check()?;
        let flags = OFlags::RDONLY
            | OFlags::NOFOLLOW
            | OFlags::CLOEXEC
            | OFlags::NONBLOCK
            | if index + 1 == components.len() {
                OFlags::empty()
            } else {
                OFlags::DIRECTORY
            };
        let fd = match openat(&directory, component.as_os_str(), flags, Mode::empty()) {
            Ok(fd) => fd,
            Err(rustix::io::Errno::NOENT) => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        directory = fs::File::from(fd);
    }
    Ok(Some(directory))
}

#[cfg(windows)]
fn open_confined(root: &PinnedDir, path: &str) -> Result<Option<fs::File>> {
    validate_relative(path)?;
    root.verify_path(&root.path)?;
    let components = Path::new(path).components().collect::<Vec<_>>();
    let mut current = root.path.clone();
    let mut last = None;
    for (index, component) in components.iter().enumerate() {
        crate::cancel::check()?;
        current.push(component.as_os_str());
        let is_final = index + 1 == components.len();
        let opened = if is_final {
            match open_entry_nofollow(&current) {
                Ok(file) => file,
                Err(error)
                    if error
                        .downcast_ref::<std::io::Error>()
                        .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound) =>
                {
                    return Ok(None);
                }
                Err(error) => return Err(error),
            }
        } else {
            match open_dir_nofollow(&current) {
                Ok(dir) => dir,
                Err(error)
                    if error
                        .downcast_ref::<std::io::Error>()
                        .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound) =>
                {
                    return Ok(None);
                }
                Err(error) => return Err(error),
            }
        };
        last = Some(opened);
    }
    root.verify_path(&root.path)?;
    Ok(last)
}

fn validate_relative(path: &str) -> Result<()> {
    ensure!(
        !path.is_empty() && !path.contains('\\') && !path.contains(':') && path.len() <= 4096,
        "invalid relative path"
    );
    ensure!(
        Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
            && !path
                .split('/')
                .any(|c| c.is_empty() || c == "." || c == ".."),
        "invalid relative path"
    );
    Ok(())
}
// Shared by the MCP export arm and portable semantic tests; authorization and
// immutable snapshots remain at the surrounding capability boundary.
fn export_payload(
    config: &mut stored_objects::StoredConfiguration,
    objects: &[String],
) -> Result<Value> {
    let objects = config.export_complete(objects, &|_, _, _| {})?;
    let mut used = 0usize;
    let mut output = Vec::new();
    for object in objects {
        let mut files = BTreeMap::new();
        for (path, bytes) in &object.files {
            crate::cancel::check()?;
            used = used.checked_add(bytes.len()).context("output limit")?;
            ensure!(used <= MAX_RESULT / 2, "output_limit: select fewer objects");
            let value = encoded(bytes)?;
            files.insert(path.clone(), value);
        }
        output
            .push(json!({"object":object.object.full_name,"version":object.version,"files":files}));
    }
    Ok(json!({"objects":output}))
}

fn encoded(bytes: &[u8]) -> Result<Value> {
    ensure!(
        bytes.len() <= MAX_RESULT / 2,
        "output_limit: file too large"
    );
    Ok(match std::str::from_utf8(bytes) {
        Ok(text) => json!({"encoding":"utf-8", "content":text}),
        Err(_) => json!({"encoding":"base64", "content":crate::server::rpc::base64(bytes)}),
    })
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    #[serde(default)]
    objects: Vec<String>,
    path: Option<String>,
    node: Option<String>,
    #[serde(rename = "targetLanguage")]
    target_language: Option<String>,
}

#[derive(Clone)]
struct Adapter(Arc<Bound>, Arc<Mutex<()>>, Arc<tokio::sync::Semaphore>);
struct CancelOnDrop(Arc<AtomicBool>);
impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}
fn definitions(translation_enabled: bool) -> Vec<Tool> {
    TOOLS.iter().filter(|(name, _)| *name != "translation_preview" || translation_enabled).map(|(name, description)| {
        let (properties, required) = match *name {
            "tree" => (json!({"node":{"type":"string", "maxLength":4096}}), json!([])),
            "read" => (json!({"path":{"type":"string", "maxLength":4096}}), json!(["path"])),
            "translation_preview" => (json!({"targetLanguage":{"type":"string","maxLength":24}}), json!(["targetLanguage"])),
            _ => (json!({"objects":{"type":"array","minItems":1,"maxItems":32,"items":{"type":"string","maxLength":512}}}), json!(["objects"])),
        };
        let mut tool = Tool::new(*name, *description, json!({"type":"object","properties":properties,"required":required,"additionalProperties":false}).as_object().unwrap().clone());
        tool.annotations = Some(ToolAnnotations::new().read_only(*name != "import").destructive(*name == "import").open_world(false));
        tool
    }).collect()
}
impl ServerHandler for Adapter {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("ibcmd-rs", env!("CARGO_PKG_VERSION")))
            .with_instructions("Fixed operator-bound database tools. Import stages fixed-root objects only with operator agent-write=true; it does not apply. After publication restart MCP. status/compare include local-only files. status/compare/import reject hidden source entries, including .git; use a dedicated XML source root.")
    }
    fn get_tool(&self, name: &str) -> Option<Tool> {
        definitions(self.0.translation_enabled())
            .into_iter()
            .find(|tool| tool.name == name)
    }
    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> std::result::Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult {
            tools: definitions(self.0.translation_enabled()),
            ..Default::default()
        })
    }
    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> std::result::Result<CallToolResponse, ErrorData> {
        if !TOOLS.iter().any(|(name, _)| {
            *name == request.name
                && (*name != "translation_preview" || self.0.translation_enabled())
        }) {
            return Err(ErrorData::new(
                ErrorCode::INVALID_PARAMS,
                "unknown tool",
                None,
            ));
        }
        let raw = Value::Object(request.arguments.unwrap_or_default());
        let permitted = match request.name.as_ref() {
            "tree" => "node",
            "read" => "path",
            "translation_preview" => "targetLanguage",
            _ => "objects",
        };
        if raw
            .as_object()
            .is_some_and(|map| map.keys().any(|key| key != permitted))
        {
            return Ok(CallToolResult::error(vec![ContentBlock::text(
                "invalid_arguments: parameter not allowed for this tool",
            )])
            .into());
        }
        if serde_json::to_vec(&raw).map_or(true, |b| b.len() > 32768) {
            return Ok(CallToolResult::error(vec![ContentBlock::text("input_limit")]).into());
        }
        let args: Args = match serde_json::from_value(raw) {
            Ok(args) => args,
            Err(_) => {
                return Ok(CallToolResult::error(vec![ContentBlock::text(
                    "invalid_arguments: unknown or malformed parameters",
                )])
                .into());
            }
        };
        let permit = match self.2.clone().try_acquire_owned() {
            Ok(permit) => permit,
            Err(_) => {
                return Ok(CallToolResult::error(vec![ContentBlock::text(
                    "busy: retry after current operation",
                )])
                .into());
            }
        };
        if args.node.as_ref().is_some_and(|s| s.len() > 4096)
            || args.path.as_ref().is_some_and(|s| s.len() > 4096)
            || args.target_language.as_ref().is_some_and(|s| s.len() > 24)
            || args.objects.len() > MAX_OBJECTS
            || args.objects.iter().any(|s| s.len() > 512)
        {
            return Ok(CallToolResult::error(vec![ContentBlock::text("input_limit")]).into());
        }
        let adapter = self.clone();
        let name = request.name.into_owned();
        let flag = Arc::new(AtomicBool::new(context.ct.is_cancelled()));
        let _guard = CancelOnDrop(flag.clone());
        let worker_flag = flag.clone();
        let mut work = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let _serial = adapter
                .1
                .lock()
                .map_err(|_| anyhow::anyhow!("worker unavailable"))?;
            let _scope = crate::cancel::scope(worker_flag);
            adapter.0.execute(&name, args)
        });
        let outcome = tokio::select! {
            outcome = &mut work => outcome,
            _ = context.ct.cancelled() => {
                flag.store(true, Ordering::SeqCst);
                work.await
            }
        };
        let published = matches!(&outcome, Ok(Ok(value)) if value.get("stagePublished") == Some(&Value::Bool(true)));
        if context.ct.is_cancelled() && !published {
            return Ok(CallToolResult::error(vec![ContentBlock::text(
                "cancelled: no result published",
            )])
            .into());
        }
        let result = match outcome {
            Ok(Ok(value)) => tool_result(value),
            Ok(Err(error)) if error.is::<crate::file_infobase::InvisibleStage>() => {
                CallToolResult::error(vec![ContentBlock::text(
                    crate::file_infobase::InvisibleStage.to_string(),
                )])
            }
            // Never forward backend diagnostics (SQL/user paths/secrets) to a model.
            Ok(Err(_)) => CallToolResult::error(vec![ContentBlock::text(
                "operation_denied_or_failed: policy, input, target stability or resource limit",
            )]),
            Err(_) => CallToolResult::error(vec![ContentBlock::text("worker_failed")]),
        };
        Ok(result.into())
    }
}

fn import_response(
    rows_staged: Option<usize>,
    warning: Option<&str>,
    warnings: &[String],
) -> Value {
    let mut response = match rows_staged {
        Some(rows) => {
            json!({"status":"staged", "stagePublished":true, "restartRequired":true, "applied":false, "rowsStaged":rows})
        }
        None => {
            json!({"status":"published_recovery_required", "stagePublished":true, "restartRequired":true, "applied":false})
        }
    };
    if let (Some(_), Some(warning)) = (rows_staged, warning) {
        response["warning"] = json!(warning);
    }
    if !warnings.is_empty() {
        response["warnings"] = json!(warnings);
    }
    response
}

fn tool_result(value: Value) -> CallToolResult {
    let content = vec![ContentBlock::text(value.to_string())];
    if value.get("status").and_then(Value::as_str) == Some("published_recovery_required") {
        // Partial success still needs operator recovery; preserve publication
        // information while setting the MCP execution-error bit.
        CallToolResult::error(content)
    } else {
        CallToolResult::success(content)
    }
}

fn file_read_limits() -> ibcmd_filedb::ReadLimits {
    ibcmd_filedb::ReadLimits {
        max_records: 100_000,
        max_binary_bytes: 128 * 1024 * 1024,
        max_object_bytes: 256 * 1024 * 1024,
    }
}

#[cfg(windows)]
fn win_file_info(
    file: &fs::File,
) -> Result<windows_sys::Win32::Storage::FileSystem::BY_HANDLE_FILE_INFORMATION> {
    use std::{mem::MaybeUninit, os::windows::io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    let mut info = MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::zeroed();
    // SAFETY: file owns a live OS handle and info points to valid writable storage.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    // SAFETY: GetFileInformationByHandle initialized info on non-zero return.
    Ok(unsafe { info.assume_init() })
}

#[cfg(windows)]
fn win_file_id(file: &fs::File) -> Result<(u32, u64)> {
    let info = win_file_info(file)?;
    let idx = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    Ok((info.dwVolumeSerialNumber, idx))
}

#[cfg(any(unix, windows))]
fn same_file_identity(left: &fs::File, right: &fs::File) -> Result<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let a = left.metadata()?;
        let b = right.metadata()?;
        Ok((a.dev(), a.ino()) == (b.dev(), b.ino()))
    }
    #[cfg(windows)]
    {
        Ok(win_file_id(left)? == win_file_id(right)?)
    }
}

#[cfg(windows)]
fn open_regular_read_locked(path: &Path) -> Result<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_SHARE_READ,
    };
    let file = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let info = win_file_info(&file)?;
    ensure!(
        info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0
            && info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0
            && file.metadata()?.is_file(),
        "input must be an ordinary file"
    );
    Ok(file)
}

#[cfg(windows)]
fn open_metadata_nofollow(path: &Path) -> Result<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    };
    let file = fs::OpenOptions::new()
        .access_mode(0)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let info = win_file_info(&file)?;
    ensure!(
        info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0
            && info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0,
        "input must be an ordinary file"
    );
    Ok(file)
}

#[cfg(windows)]
fn open_entry_nofollow(path: &Path) -> Result<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    };
    let file = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let info = win_file_info(&file)?;
    ensure!(
        info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0,
        "reparse point is not allowed"
    );
    Ok(file)
}

fn open_dir_nofollow(path: &Path) -> Result<fs::File> {
    #[cfg(unix)]
    let file = {
        let fd = rustix::fs::open(
            path,
            rustix::fs::OFlags::RDONLY
                | rustix::fs::OFlags::DIRECTORY
                | rustix::fs::OFlags::NOFOLLOW
                | rustix::fs::OFlags::CLOEXEC,
            rustix::fs::Mode::empty(),
        )?;
        fs::File::from(fd)
    };
    #[cfg(windows)]
    let file = {
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY;
        let file = open_entry_nofollow(path)?;
        ensure!(
            win_file_info(&file)?.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0,
            "input must be a directory"
        );
        file
    };
    #[cfg(not(any(unix, windows)))]
    let file = fs::File::open(path)?;
    Ok(file)
}

fn open_regular(path: &Path) -> Result<fs::File> {
    #[cfg(unix)]
    let file = {
        let fd = rustix::fs::open(
            path,
            rustix::fs::OFlags::RDONLY
                | rustix::fs::OFlags::NOFOLLOW
                | rustix::fs::OFlags::NONBLOCK
                | rustix::fs::OFlags::CLOEXEC,
            rustix::fs::Mode::empty(),
        )?;
        fs::File::from(fd)
    };
    #[cfg(windows)]
    let file = {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
            FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        };
        let file = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        let info = win_file_info(&file)?;
        ensure!(
            info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0
                && info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0,
            "input must be an ordinary file"
        );
        file
    };
    #[cfg(not(any(unix, windows)))]
    let file = fs::File::open(path)?;
    ensure!(file.metadata()?.is_file(), "input must be an ordinary file");
    Ok(file)
}
fn bounded_file(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    open_regular(path)?
        .take((limit + 1) as u64)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "file input limit");
    Ok(bytes)
}

pub fn run(args: McpArgs) -> Result<()> {
    // Research override paths are not part of the MCP capability boundary.
    for name in [
        "IBCMD_RS_ROW_OVERRIDE_DIR",
        "IBCMD_RS_FORM_BODY_OVERRIDE_DIR",
        "IBCMD_RS_EXTENSION_MODE",
        "IBCMD_RS_EXTENSION_NORMALIZED_ROWS_OUT",
    ] {
        ensure!(
            std::env::var_os(name).is_none(),
            "MCP refuses research environment overrides"
        );
    }
    #[cfg(not(any(unix, windows)))]
    bail!("secure MCP input snapshots currently require Unix or Windows");
    let adapter = Adapter(
        Arc::new(
            Bound::open(
                &args.settings,
                args.policy.as_deref().unwrap_or(&args.settings),
            )
            .map_err(|_| {
                anyhow::anyhow!("MCP startup rejected settings, policy, target or input capability")
            })?,
        ),
        Arc::default(),
        Arc::new(tokio::sync::Semaphore::new(1)),
    );
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_stack_size(256 * 1024 * 1024)
        .enable_all()
        .build()?;
    runtime.block_on(async move {
        let (input, output) = rmcp::transport::stdio();
        let transport = rmcp::transport::async_rw::AsyncRwTransport::new(input, output)
            .with_max_line_length(65536);
        let service = adapter.serve(transport).await?;
        service.waiting().await?;
        Ok(())
    })
}

#[cfg(all(test, any(unix, windows)))]
use crate::test_scratch::TestScratch;

#[cfg(all(test, any(unix, windows)))]
fn create_dir_link(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    {
        if std::os::windows::fs::symlink_dir(target, link).is_ok() {
            return;
        }
        let status = std::process::Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                link.to_str().unwrap(),
                target.to_str().unwrap(),
            ])
            .status()
            .unwrap();
        assert!(status.success(), "mklink /J failed");
    }
}

#[cfg(all(test, any(unix, windows)))]
mod source_snapshot_tests {
    use super::*;
    fn scratch_root() -> TestScratch {
        TestScratch::new("ibcmd-source-census")
    }
    #[test]
    fn scratch_guard_obeys_retention_contract_on_unwind() {
        let mut path = None;
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let root = scratch_root();
                path = Some(root.to_path_buf());
                fs::write(root.join("owned"), "fixture").unwrap();
                panic!("synthetic test failure");
            }))
            .is_err()
        );
        assert_eq!(path.unwrap().exists(), crate::test_scratch::keep_fixtures());
    }
    #[test]
    fn additions_and_renames_invalidate_the_snapshot() {
        let root = scratch_root();
        fs::create_dir(root.join("Ext")).unwrap();
        fs::write(root.join("Ext/Existing.bsl"), "same").unwrap();
        let handle = PinnedDir::open(&root).unwrap();
        let snapshot = SourceSnapshot::capture(&handle).unwrap();
        fs::write(root.join("Ext/New.bsl"), "new local-only module").unwrap();
        assert!(snapshot.validate(&handle).is_err());
        let snapshot = SourceSnapshot::capture(&handle).unwrap();
        fs::rename(root.join("Ext/Existing.bsl"), root.join("Ext/Renamed.bsl")).unwrap();
        assert!(snapshot.validate(&handle).is_err());
    }
    /// An addition within one tick of the file system's clock leaves the
    /// directory stamps as they were: only the listing tells.
    #[test]
    fn an_addition_with_unchanged_directory_stamps_invalidates_the_snapshot() {
        let root = scratch_root();
        fs::create_dir(root.join("Ext")).unwrap();
        fs::write(root.join("Ext/Existing.bsl"), "same").unwrap();
        let handle = PinnedDir::open(&root).unwrap();
        let mut snapshot = SourceSnapshot::capture(&handle).unwrap();
        fs::write(root.join("Ext/New.bsl"), "new local-only module").unwrap();
        for (path, directory) in [("", root.to_path_buf()), ("Ext", root.join("Ext"))] {
            let stamp = PinnedDir::open(&directory).unwrap().stamp().unwrap();
            snapshot.stamps.get_mut(path).unwrap().stamp = stamp;
        }
        assert!(snapshot.validate(&handle).is_err());
        assert_eq!(snapshot.listings["Ext"], ["Existing.bsl"]);
    }

    fn same_stamp_rewrite(
        release_payloads: bool,
        final_bytes: &[u8],
    ) -> (TestScratch, PinnedDir, SourceSnapshot) {
        let root = scratch_root();
        fs::create_dir(root.join("Ext")).unwrap();
        let path = root.join("Ext/Existing.bsl");
        fs::write(&path, b"AAAA").unwrap();
        let handle = PinnedDir::open(&root).unwrap();
        let mut snapshot = SourceSnapshot::capture(&handle).unwrap();
        assert_eq!(snapshot.files["Ext/Existing.bsl"], b"AAAA");
        if release_payloads {
            // prepare_import releases these payloads before retaining the census.
            snapshot.files.clear();
            assert!(snapshot.files.is_empty());
        }
        fs::write(&path, b"BBBB").unwrap();
        fs::write(&path, final_bytes).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().len(), 4);
        assert_eq!(snapshot.listings["Ext"], ["Existing.bsl"]);
        // Model aliased coarse-clock metadata without timing assumptions or
        // attempting to restore ctime. Keep the original content expectation.
        for (relative, witness) in &mut snapshot.stamps {
            let file = if relative.is_empty() {
                #[cfg(unix)]
                {
                    handle.handle.try_clone().unwrap()
                }
                #[cfg(windows)]
                {
                    open_dir_nofollow(&handle.path).unwrap()
                }
            } else {
                open_confined(&handle, relative).unwrap().unwrap()
            };
            witness.stamp = FileStamp::of_file(&file).unwrap();
        }
        (root, handle, snapshot)
    }

    #[test]
    fn same_stamp_content_drift_invalidates_snapshot() {
        let (_root, handle, snapshot) = same_stamp_rewrite(false, b"BBBB");
        assert!(snapshot.validate(&handle).is_err());
    }

    #[test]
    fn same_stamp_content_drift_after_payload_release_invalidates_snapshot() {
        let (_root, handle, snapshot) = same_stamp_rewrite(true, b"BBBB");
        assert!(snapshot.validate(&handle).is_err());
    }

    #[test]
    fn same_stamp_identical_final_bytes_validate() {
        for release_payloads in [false, true] {
            let (_root, handle, snapshot) = same_stamp_rewrite(release_payloads, b"AAAA");
            snapshot.validate(&handle).unwrap();
        }
    }

    #[test]
    fn outside_root_symlinks_are_refused() {
        let root = scratch_root();
        let outside = scratch_root();
        fs::write(outside.join("secret"), "outside sentinel").unwrap();
        create_dir_link(&outside, &root.join("Linked"));
        assert!(SourceSnapshot::capture(&PinnedDir::open(&root).unwrap()).is_err());
    }
}

#[cfg(all(test, any(unix, windows)))]
mod import_boundary_tests {
    use super::*;
    fn setup() -> (TestScratch, PathBuf, Bound) {
        let root = TestScratch::new("mcp-policy-boundary");
        let db = root.join("db");
        let source = root.join("source");
        fs::create_dir_all(&db).unwrap();
        fs::create_dir_all(&source).unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase");
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(fs::File::open(fixture.join("tiny.1CD.gz")).unwrap())
            .read_to_end(&mut bytes)
            .unwrap();
        fs::write(db.join("1Cv8.1CD"), bytes).unwrap();
        for entry in walkdir::WalkDir::new(fixture.join("tiny-xml"))
            .into_iter()
            .map(Result::unwrap)
            .filter(|e| e.file_type().is_file())
        {
            let relative = entry.path().strip_prefix(fixture.join("tiny-xml")).unwrap();
            let path = source.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::copy(entry.path(), path).unwrap();
        }
        let settings = root.join("ibcmd-rs.toml");
        fs::write(&settings,"[[database]]\nname='demo'\nplatform='8.5.1'\ndb-path='db'\nagent-write=true\n[mcp]\ndatabase='demo'\nsource-root='source'\n").unwrap();
        let bound = Bound::open(&settings, &settings).unwrap();
        (root, db, bound)
    }
    #[test]
    fn policy_descriptor_and_source_changes_between_prepare_and_publish_refuse() {
        // The shared engine activates process-global offline rows. Isolate this
        // end-to-end unit test from unrelated raw SQL-adapter library tests.
        // This environment switch exists only in the test binary.
        if std::env::var_os("IBCMD_MCP_BOUNDARY_TEST_CHILD").is_none() {
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "mcp::import_boundary_tests::policy_descriptor_and_source_changes_between_prepare_and_publish_refuse", "--nocapture"])
                .env("IBCMD_MCP_BOUNDARY_TEST_CHILD", "1")
                .output().unwrap();
            assert!(
                result.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
            return;
        }
        std::thread::Builder::new()
            .stack_size(256 * 1024 * 1024)
            .spawn(|| {
                let cases: &[&str] = if cfg!(windows) {
                    // On Windows, HeldSourceRoot pins the prepared source directory
                    // against renames at the OS level; root-alias is tested separately
                    // in root_alias_invalidates_bound_session.
                    &[
                        "policy",
                        "target",
                        "source",
                        "hidden-directory",
                        "nested-hidden-directory",
                    ]
                } else {
                    &[
                        "policy",
                        "target",
                        "source",
                        "root-alias",
                        "hidden-directory",
                        "nested-hidden-directory",
                    ]
                };
                for &change in cases {
                    let (root, db, bound) = setup();
                    let target = db.join("1Cv8.1CD");
                    let before = fs::read(&target).unwrap();
                    let module =
                        root.join("source/CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl");
                    fs::write(
                        &module,
                        fs::read_to_string(&module).unwrap() + "\r\n// prepare boundary edit\r\n",
                    )
                    .unwrap();
                    let plan = bound
                        .prepare_import(&["CommonModule.ФайловаяБазаПроверка".into()])
                        .unwrap();
                    match change {
                        "policy" => fs::write(
                            &bound.settings_path,
                            bound
                                .settings_bytes
                                .iter()
                                .copied()
                                .chain(b"\n# policy revoked".iter().copied())
                                .collect::<Vec<_>>(),
                        )
                        .unwrap(),
                        "target" => {
                            fs::rename(&target, root.join("old.1CD")).unwrap();
                            fs::write(&target, &before).unwrap();
                        }
                        "source" => fs::write(
                            root.join("source/CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl"),
                            "// changed after prepare",
                        )
                        .unwrap(),
                        "hidden-directory" => fs::create_dir(bound.root.join(".git")).unwrap(),
                        "nested-hidden-directory" => {
                            fs::create_dir(bound.root.join("CommonModules/.hidden")).unwrap()
                        }
                        "root-alias" => {
                            fs::rename(&bound.root, root.join("renamed-source")).unwrap();
                            create_dir_link(&root.join("renamed-source"), &bound.root);
                        }
                        _ => unreachable!(),
                    }
                    assert!(bound.publish_import(plan).is_err(), "accepted {change}");
                    assert_eq!(
                        fs::read(&target).unwrap(),
                        before,
                        "changed target for {change}"
                    );
                    assert!(!ibcmd_filedb::backup_file(&db).exists());
                    assert!(!db.join("1Cv8.1CD.ibcmd-rs.tmp").exists());
                    assert!(!db.join("1Cv8.1CD.ibcmd-rs.bak.new").exists());
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }
    #[test]
    fn staged_import_includes_only_nonempty_warnings() {
        let warnings = ["CommonForms/Item/Ext/Form.xml: Run, Old".to_owned()];
        for warning in [None, Some("apply")] {
            for messages in [warnings.as_slice(), &[]] {
                let result = tool_result(import_response(Some(3), warning, messages));
                let value: Value =
                    serde_json::from_str(&result.content[0].as_text().unwrap().text).unwrap();
                assert_eq!(value["status"], "staged");
                assert_eq!(value["rowsStaged"], 3);
                if let Some(warning) = warning {
                    assert_eq!(value["warning"], warning);
                } else {
                    assert!(value.get("warning").is_none());
                }
                if messages.is_empty() {
                    assert!(value.get("warnings").is_none());
                } else {
                    assert_eq!(value["warnings"], json!(warnings));
                }
            }
        }
    }
    #[test]
    fn published_recovery_is_an_execution_error_with_publication_information() {
        let warnings = ["CommonForms/Item/Ext/Form.xml: Run, Old".to_owned()];
        let result = tool_result(import_response(None, Some("apply"), &warnings));
        assert_eq!(result.is_error, Some(true));
        let value: Value =
            serde_json::from_str(&result.content[0].as_text().unwrap().text).unwrap();
        assert_eq!(value["warnings"], json!(warnings));
        assert!(value.get("warning").is_none());
        assert_eq!(value["stagePublished"], true);
        assert_eq!(value["restartRequired"], true);
        assert_eq!(value["applied"], false);
    }
    #[test]
    fn root_alias_invalidates_bound_session() {
        let (root, _db, bound) = setup();
        fs::rename(&bound.root, root.join("renamed-source")).unwrap();
        create_dir_link(&root.join("renamed-source"), &bound.root);
        assert!(bound.authorize().is_err());
    }
    #[test]
    fn same_bytes_on_different_consumed_descriptor_do_not_authorize_write() {
        let (root, db, bound) = setup();
        let other = root.join("other.1CD");
        fs::copy(db.join("1Cv8.1CD"), &other).unwrap();
        assert!(
            bound
                .authorize_write(&fs::metadata(other).unwrap())
                .is_err()
        );
    }
}

#[cfg(test)]
#[path = "mcp_export_tests.rs"]
mod export_completeness_tests;
