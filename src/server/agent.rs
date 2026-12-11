//! An authenticated operator's persistent stdio session. Reuse the editor
//! engine and its serial worker, but never accept settings, credentials,
//! infobase selections or filesystem roots from protocol requests.
use super::{
    Output, State, failure, infobases,
    rpc::{RpcError, codes},
    serve_session,
};
use crate::settings::{ENV_CONFIG, Settings, SettingsSources};
use anyhow::{Context, Result, ensure};
use serde_json::{Map, Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const VERSION: &str = "1.0";
const METHODS: &[&str] = &[
    "initialize",
    "shutdown",
    "infobases/list",
    "infobases/connect",
    "tree/children",
    "objects/status",
    "objects/export",
    "objects/exportPlan",
    "objects/import/prepare",
    "objects/import",
    "source/read",
    "config/pending",
    "config/apply/prepare",
    "config/apply",
    "extensions/list",
    "extensions/export",
    "extensions/import/prepare",
    "extensions/import",
    "extensions/apply/prepare",
    "extensions/apply",
];

#[derive(Debug, clap::Args)]
pub struct AgentArgs {
    /// Framed JSON-RPC over stdin/stdout; no network listener.
    #[arg(long, required = true)]
    pub stdio: bool,
    /// Explicit operator-owned ibcmd-rs.toml (no settings discovery).
    #[arg(long)]
    pub settings: PathBuf,
    /// One fixed database id from settings (server/name for MSSQL).
    #[arg(long)]
    pub database: String,
    /// Existing absolute source directory, not writable by agent exports.
    #[arg(long)]
    pub source_root: PathBuf,
    /// Existing absolute destination for selected object exports.
    #[arg(long)]
    pub export_root: PathBuf,
    /// Existing absolute root for recovery artifacts of confirmed own apply.
    #[arg(long)]
    pub recovery_root: Option<PathBuf>,
}

pub fn run_agent(args: AgentArgs) -> Result<i32> {
    let bound = Bound::open(args)?;
    let stdin = std::io::stdin();
    Ok(serve_session(
        &mut stdin.lock(),
        Output::new(Box::new(std::io::stdout())),
        Some(bound),
    ))
}

pub(super) struct Bound {
    settings: Settings,
    entry: infobases::Entry,
    agent_write: bool,
    source: PathBuf,
    export: PathBuf,
    recovery: Option<PathBuf>,
}

pub(super) struct Mapped {
    pub params: Value,
    pub publication: bool,
    pub stage: Option<Stage>,
}

/// A failed/cancelled export plan never leaves a partial staging directory.
pub(super) struct Stage(Option<PathBuf>);
impl Stage {
    fn new(root: &Path) -> Result<Self> {
        let path = root.join(format!(".agent-export-plan-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&path)?;
        Ok(Self(Some(path)))
    }
    fn path(&self) -> &Path {
        self.0.as_deref().expect("live stage")
    }
    pub(super) fn keep(mut self) -> PathBuf {
        self.0.take().expect("live stage")
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        if let Some(path) = &self.0
            && let Err(error) = fs::remove_dir_all(path)
        {
            eprintln!(
                "ibcmd-rs agent: failed to remove incomplete export plan {}: {error}",
                path.display()
            );
        }
    }
}

fn reject_link(path: &Path) -> Result<fs::Metadata> {
    let metadata =
        fs::symlink_metadata(path).with_context(|| format!("inspect {}", path.display()))?;
    ensure!(
        !metadata.file_type().is_symlink(),
        "agent path is a link: {}",
        path.display()
    );
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        ensure!(
            metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "agent path is a Windows reparse point: {}",
            path.display()
        );
    }
    Ok(metadata)
}

fn absolute(path: &Path) -> Result<PathBuf> {
    ensure!(
        path.is_absolute(),
        "agent path must be absolute: {}",
        path.display()
    );
    for parent in path.ancestors().filter(|p| p.is_absolute()) {
        reject_link(parent)?;
    }
    Ok(fs::canonicalize(path)?)
}

fn directory(path: &Path) -> Result<PathBuf> {
    let path = absolute(path)?;
    ensure!(
        path.is_dir(),
        "agent root must be an existing directory: {}",
        path.display()
    );
    Ok(path)
}

fn regular_without_alias(path: &Path, metadata: &fs::Metadata) -> Result<()> {
    ensure!(
        metadata.is_file(),
        "agent path is not a regular file: {}",
        path.display()
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(
            metadata.nlink() == 1,
            "agent file has hard-link aliases: {}",
            path.display()
        );
    }
    #[cfg(windows)]
    {
        use std::{mem::MaybeUninit, os::windows::io::AsRawHandle};
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT, GetFileInformationByHandle,
        };
        let file = fs::File::open(path)?;
        let mut info = MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::zeroed();
        // SAFETY: file owns a live handle and info is writable storage.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) } == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        // SAFETY: the successful call initialized the structure.
        let info = unsafe { info.assume_init() };
        ensure!(
            info.nNumberOfLinks == 1 && info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "agent file is aliased: {}",
            path.display()
        );
    }
    #[cfg(not(any(unix, windows)))]
    anyhow::bail!("agent file identity is not supported on this platform");
    Ok(())
}

fn tree(path: &Path) -> Result<()> {
    ensure!(directory(path)? == path, "agent root identity changed");
    let mut dirs = vec![path.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        crate::cancel::check()?;
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            let metadata = reject_link(&path)?;
            if metadata.is_dir() {
                dirs.push(path);
            } else {
                regular_without_alias(&path, &metadata)?;
            }
        }
    }
    Ok(())
}

fn overlaps(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        let components = |path: &Path| {
            path.components()
                .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
                .collect::<Vec<_>>()
        };
        let (a, b) = (components(a), components(b));
        a.starts_with(&b) || b.starts_with(&a)
    }
    #[cfg(not(windows))]
    {
        a.starts_with(b) || b.starts_with(a)
    }
}

impl Bound {
    fn open(args: AgentArgs) -> Result<Self> {
        let settings_path = absolute(&args.settings)?;
        regular_without_alias(&settings_path, &reject_link(&settings_path)?)?;
        let source = directory(&args.source_root)?;
        let export = directory(&args.export_root)?;
        let recovery = args.recovery_root.as_deref().map(directory).transpose()?;
        let roots: Vec<&Path> = [
            Some(source.as_path()),
            Some(export.as_path()),
            recovery.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect();
        for (i, root) in roots.iter().enumerate() {
            ensure!(
                !overlaps(root, &settings_path),
                "agent roots must not contain settings"
            );
            for other in &roots[..i] {
                ensure!(!overlaps(root, other), "agent roots must be disjoint");
            }
        }
        let env = |name: &str| {
            if name == ENV_CONFIG {
                Some(settings_path.to_string_lossy().into_owned())
            } else {
                std::env::var(name).ok()
            }
        };
        let settings = Settings::from_sources(&SettingsSources {
            env: &env,
            executable: None,
            current_dir: None,
            app_data: None,
            native_config: None,
        })?;
        let mut entries = infobases::entries(&settings, &[])?;
        let position = entries
            .iter()
            .position(|entry| entry.id == args.database)
            .context("agent database id is not present in the explicit settings")?;
        let mut entry = entries.swap_remove(position);
        ensure!(!entry.mask, "agent requires a fixed database, not a mask");
        ensure!(
            entry.source != "mssql" || entry.server.is_some(),
            "agent MSSQL entry must specify a server"
        );
        let bindings: Vec<_> = settings
            .files()
            .iter()
            .flat_map(|file| file.databases())
            .filter(|binding| binding.name == entry.name && binding.server == entry.server)
            .collect();
        ensure!(bindings.len() == 1, "agent database binding must be unique");
        let agent_write = bindings[0].agent_write && entry.source != "rows-dir";
        if let Some(path) = &mut entry.rows_dir {
            *path = directory(path)?;
            for root in &roots {
                ensure!(
                    !overlaps(root, path),
                    "agent roots must not overlap offline rows"
                );
            }
        }
        if let Some(path) = &mut entry.db_path {
            *path = absolute(&ibcmd_filedb::data_file(path))?;
            regular_without_alias(path, &reject_link(path)?)?;
            for root in &roots {
                let parent = path.parent().context("file database directory missing")?;
                ensure!(
                    !overlaps(root, parent),
                    "agent roots must not overlap database directory"
                );
            }
        }
        Ok(Self {
            settings,
            entry,
            agent_write,
            source,
            export,
            recovery,
        })
    }

    fn check_target(&self) -> Result<()> {
        if let Some(path) = &self.entry.rows_dir {
            tree(path)?;
        }
        if let Some(path) = &self.entry.db_path {
            ensure!(
                absolute(path)? == *path && path.is_file(),
                "agent file database path changed"
            );
            regular_without_alias(path, &reject_link(path)?)?;
        }
        Ok(())
    }

    /// Validate the small agent-specific parameter surface, then inject the
    /// trusted values expected by the existing editor handlers.
    pub(super) fn map(&self, method: &str, params: Value) -> Result<Mapped, RpcError> {
        let allowed: &[&str] = match method {
            "shutdown"
            | "infobases/list"
            | "infobases/connect"
            | "config/apply/prepare"
            | "extensions/list" => &[],
            "tree/children" => &["node", "mainConfiguration"],
            "objects/status" => &["objects"],
            "objects/export" => &["objects"],
            "objects/exportPlan" => &["objects", "changed"],
            "objects/import/prepare" => &["objects", "files", "changed"],
            "objects/import" => &["objects", "plan", "confirm"],
            "source/read" => &["path", "objectId"],
            "config/pending" => &["presenceOnly"],
            "config/apply" => &[
                "mode",
                "confirm",
                "allowRestructure",
                "iHaveABackup",
                "exclusivity",
            ],
            "extensions/export" => &["extension", "overwrite"],
            "extensions/import/prepare" => &["extension", "path"],
            "extensions/import" => &["plan", "confirm"],
            "extensions/apply/prepare" => &["extension"],
            "extensions/apply" => &["extension", "confirm"],
            _ => {
                return Err(RpcError::new(
                    codes::METHOD_NOT_FOUND,
                    "unsupported agent method",
                ));
            }
        };
        let mut fields = parameters(params, allowed)?;
        validate_selectors(method, &fields)?;
        if matches!(method, "shutdown" | "infobases/list") {
            return Ok(Mapped {
                params: Value::Object(fields),
                publication: false,
                stage: None,
            });
        }
        let publication = matches!(
            method,
            "objects/import" | "config/apply" | "extensions/import" | "extensions/apply"
        );
        if publication
            || matches!(
                method,
                "objects/import/prepare" | "extensions/import/prepare"
            )
        {
            if !self.agent_write {
                return Err(RpcError::new(
                    codes::CONFIRMATION_REQUIRED,
                    "agent database writes are not enabled in operator settings",
                ));
            }
            if publication && fields.get("confirm") != Some(&Value::Bool(true)) {
                return Err(RpcError::new(
                    codes::CONFIRMATION_REQUIRED,
                    "explicit database publication consent is required",
                ));
            }
        }
        if method.starts_with("config/apply") && self.entry.source != "mssql" {
            return Err(RpcError::new(
                codes::NOT_SUPPORTED_OFFLINE,
                "agent apply requires the existing own MSSQL backend; native fallback is not supported",
            ));
        }
        self.check_target().map_err(failure)?;
        fields.insert("infobase".into(), json!(self.entry.id));
        if matches!(
            method,
            "objects/status" | "objects/exportPlan" | "objects/import/prepare" | "objects/import"
        ) {
            tree(&self.source).map_err(failure)?;
            fields.insert("sourceDir".into(), json!(self.source));
        }
        let mut stage = None;
        if matches!(method, "objects/export" | "objects/exportPlan") {
            tree(&self.export).map_err(failure)?;
            if method == "objects/exportPlan" {
                let staging = Stage::new(&self.export).map_err(failure)?;
                fields.insert("targetDir".into(), json!(staging.path()));
                stage = Some(staging);
            } else {
                fields.insert("targetDir".into(), json!(self.export));
            }
        }
        if matches!(method, "objects/import" | "objects/import/prepare") {
            fields.insert("verify".into(), json!(true));
        }
        if method == "extensions/export" {
            let extension = fields
                .get("extension")
                .and_then(Value::as_str)
                .ok_or_else(|| RpcError::invalid_params("extension is required"))?;
            crate::dropin::extension_bundle::validate_name(extension)
                .map_err(|error| RpcError::invalid_params(format!("{error:#}")))?;
            tree(&self.export).map_err(failure)?;
            let target = self.export.join("extensions").join(extension);
            fields.insert("targetDir".into(), json!(target));
        }
        if method == "extensions/import/prepare" {
            tree(&self.source).map_err(failure)?;
            if let Some(relative) = fields.remove("path") {
                let relative = relative
                    .as_str()
                    .ok_or_else(|| RpcError::invalid_params("path must be a relative string"))?;
                if !crate::stored_objects::safe_relative_export_path(relative) {
                    return Err(RpcError::invalid_params("invalid relative extension path"));
                }
                let resolved = self.source.join(relative);
                let meta = reject_link(&resolved).map_err(failure)?;
                if relative.to_ascii_lowercase().ends_with(".cfe") || meta.is_file() {
                    regular_without_alias(&resolved, &meta).map_err(failure)?;
                    fields.insert("cfePath".into(), json!(resolved));
                } else {
                    fields.insert("sourceDir".into(), json!(resolved));
                }
            } else {
                fields.insert("sourceDir".into(), json!(self.source));
            }
        }
        if method == "config/apply" {
            let recovery = self.recovery.as_ref().ok_or_else(|| {
                RpcError::invalid_params("operator must configure --recovery-root for apply")
            })?;
            tree(recovery).map_err(failure)?;
            fields.insert("recoveryDir".into(), json!(recovery));
        }
        Ok(Mapped {
            params: Value::Object(fields),
            publication,
            stage,
        })
    }
}

fn valid_group_selector(name: &str) -> bool {
    let Some((owner, collection)) = name.split_once('/') else {
        return false;
    };
    !collection.contains('/')
        && crate::stored_objects::safe_relative_export_path(collection)
        && owner.trim() == owner
        && crate::stored_objects::source_prefixes(owner).is_some()
}

fn validate_selectors(method: &str, fields: &Map<String, Value>) -> Result<(), RpcError> {
    let invalid = || RpcError::invalid_params("invalid canonical object or relative file selector");
    if let Some(objects) = fields.get("objects")
        && !objects.is_null()
    {
        for object in objects.as_array().ok_or_else(invalid)? {
            let name = object.as_str().ok_or_else(invalid)?;
            if name.trim() != name
                || (crate::stored_objects::source_prefixes(name).is_none()
                    && !(method == "objects/exportPlan" && valid_group_selector(name)))
            {
                return Err(invalid());
            }
        }
    }
    if let Some(files) = fields.get("files") {
        for file in files.as_array().ok_or_else(invalid)? {
            if !file
                .as_str()
                .is_some_and(crate::stored_objects::safe_relative_export_path)
            {
                return Err(invalid());
            }
        }
    }
    if let Some(path) = fields.get("path")
        && !path
            .as_str()
            .is_some_and(crate::stored_objects::safe_relative_export_path)
    {
        return Err(invalid());
    }
    Ok(())
}

fn parameters(params: Value, allowed: &[&str]) -> Result<Map<String, Value>, RpcError> {
    let fields = match params {
        Value::Object(fields) => fields,
        Value::Null => Map::new(),
        _ => {
            return Err(RpcError::invalid_params(
                "agent parameters must be an object",
            ));
        }
    };
    if fields.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(RpcError::invalid_params(
            "unknown or operator-bound agent parameter",
        ));
    }
    Ok(fields)
}

impl State {
    pub(super) fn initialize_agent(&mut self, params: Value) -> Result<Value, RpcError> {
        if self.initialized {
            return Err(RpcError::new(
                codes::INVALID_REQUEST,
                "initialize was already called",
            ));
        }
        let params = parameters(params, &["protocolVersion"])?;
        if params.get("protocolVersion").and_then(Value::as_str) != Some(VERSION) {
            return Err(RpcError::new(
                codes::INCOMPATIBLE_PROTOCOL,
                "unsupported agent protocol version",
            )
            .with_data(json!({"serverProtocolVersion":VERSION})));
        }
        let bound = self.agent.as_ref().expect("agent mode");
        self.settings = bound.settings.clone();
        self.entries = vec![bound.entry.clone()];
        self.initialized = true;
        Ok(json!({
            "protocolVersion": VERSION, "serverInfo":{"name":"ibcmd-rs agent","version":env!("CARGO_PKG_VERSION")},
            "infobase":bound.entry.id, "databaseWriteEnabled":bound.agent_write,
            "capabilities":{"methods":METHODS,"notifications":["progress","log"],"cancelRequest":true},
        }))
    }
}
