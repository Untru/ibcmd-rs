//! Local extension archives and backend-specific publication adapters.
pub(crate) mod activation;
mod file;
mod file_register;
mod mssql;
pub(crate) use mssql::{apply_first, stage_xml_first};
mod physical_census;
mod postgres;
pub(super) mod source;
mod sql;
#[cfg(test)]
mod tests;

use super::{
    extension_bundle::validate_name,
    extension_output::{certify_report, with_private_payload},
    extension_save::{ActiveArchive, cas_digest},
    parse::{Common, ImportAllExtensionsRequest, LoadRequest},
};
use crate::{
    infobase::{ConnectionConfig, ConnectionRequest, PlatformNeed, resolve_connection},
    legacy_version::InfobaseConfigSourceVersion as Version,
    mssql_dump::{StorageImageSourceExportReport, cas::CasManifest, extension::BaseIndexProvider},
};
use anyhow::{Context, Result, ensure};
use ibcmd_cf::payload::{PayloadDecoder, PayloadEncoding};
use ibcmd_core::{
    limits::ResourceLimits, source_policy::SourceOperationPolicy, storage::StorageBuildError,
};
use ibcmd_mssql_extensions::mssql_extension_stage::{
    ExtensionStageRow, extension_namespace_prefix, generate_source_configinfo_manifest,
};
use ibcmd_schema::extension_registry::SqlExtensionStorageLayout as Layout;
use serde::Serialize;
use source::{SourceBundle, SourceCfe};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

fn check() -> Result<(), StorageBuildError> {
    crate::cancel::check().map_err(|error| StorageBuildError::Interrupted(error.to_string()))
}

fn copy(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut result = Vec::new();
    result.try_reserve_exact(bytes.len())?;
    for chunk in bytes.chunks(8192) {
        crate::cancel::check()?;
        result.extend_from_slice(chunk);
    }
    Ok(result)
}

fn copy_rows(rows: &BTreeMap<String, Vec<u8>>) -> Result<BTreeMap<String, Vec<u8>>> {
    rows.iter()
        .map(|(name, bytes)| Ok((name.clone(), copy(bytes)?)))
        .collect()
}

#[derive(Debug)]
pub(super) struct Archive {
    pub(super) warnings: Vec<String>,
    register: Option<Box<file_register::Update>>,
    pub(super) rows: BTreeMap<String, Vec<u8>>,
    pub(super) manifest: CasManifest,
    pub(super) version: Version,
}

impl Archive {
    fn admit(entries: impl IntoIterator<Item = (String, Vec<u8>)>) -> Result<Self> {
        Self::admit_requested(entries, None)
    }

    /// A standalone diagnostic may use a specified XML dialect with an
    /// older readable container compatibility. This is graph validation,
    /// not extension staging; active persistence still uses the exact
    /// manifest-to-dialect mapping in `admit`.
    pub(super) fn admit_requested(
        entries: impl IntoIterator<Item = (String, Vec<u8>)>,
        requested: Option<Version>,
    ) -> Result<Self> {
        let mut rows = BTreeMap::new();
        let mut folded = BTreeSet::new();
        for (name, packed) in entries {
            crate::cancel::check()?;
            let key = name.to_lowercase();
            ensure!(
                !name.is_empty()
                    && name.trim_end_matches(' ') == name
                    && !name.chars().any(char::is_control)
                    && Layout::source_logical_name(&key)
                    && folded.insert(key)
                    && rows.insert(name, packed).is_none(),
                "unclassified or ambiguous CFE logical row name"
            );
        }
        let root = rows.get("configinfo").context("missing CFE configinfo")?;
        let manifest = CasManifest::decode_source(root)?;
        let version = match requested {
            Some(version @ Version::V2_20) => {
                ensure!(
                    manifest.identity().storage_format != Layout::SOURCE_851529_FORMAT,
                    "CFE compatibility exceeds the requested XML profile"
                );
                version
            }
            Some(version @ Version::V2_21) => version,
            Some(Version::V2_22) => anyhow::bail!("no measured CFE storage for XML 2.22"),
            None => match manifest.identity().storage_format {
                Layout::SOURCE_8327_FORMAT => Version::V2_20,
                Layout::SOURCE_851529_FORMAT => Version::V2_21,
                _ => anyhow::bail!("unclassified CFE storage profile"),
            },
        };
        ensure!(
            !manifest.identity().configuration_id.is_nil(),
            "nil CFE configuration identity"
        );
        ensure!(
            manifest.entries().len().checked_add(1) == Some(rows.len()),
            "CFE logical census differs from configinfo"
        );
        let mut root_digest = sha1::Sha1::new();
        for chunk in root.chunks(8192) {
            crate::cancel::check()?;
            root_digest.update(chunk);
        }
        let root_hash = root_digest.finalize();
        let mut decoder =
            PayloadDecoder::with_policy(ResourceLimits::default(), SourceOperationPolicy::Source);
        let mut seen = BTreeMap::new();
        for entry in manifest.entries() {
            crate::cancel::check()?;
            ensure!(
                Layout::source_content_name(&entry.logical_name.to_lowercase())
                    && entry.content_hash.as_bytes().as_slice() != root_hash.as_slice(),
                "self-referencing CFE manifest"
            );
            let bytes = rows
                .get(&entry.logical_name)
                .context("CFE mapped content missing")?;
            if let Some(previous) = seen.insert(entry.content_hash, bytes.as_slice()) {
                ensure!(previous == bytes.as_slice(), "ambiguous CFE content hash");
            }
            entry.content_hash.verify_source_bytes(bytes)?;
            decoder.verify_with_check(PayloadEncoding::RawDeflate, bytes, &mut check)?;
        }
        Ok(Self {
            register: None,
            warnings: Vec::new(),
            rows,
            manifest,
            version,
        })
    }

    fn from_active(active: ActiveArchive) -> Result<Self> {
        let archive = Self::admit(active.rows)?;
        ensure!(
            archive.version == active.version,
            "active archive profile differs"
        );
        Ok(archive)
    }

    fn render(
        &self,
        path: &Path,
        base: BaseIndexProvider,
        backend: &'static str,
    ) -> Result<StorageImageSourceExportReport> {
        fs::create_dir(path)?;
        let report = crate::mssql_dump::extension::export_active_extension_rows_to_source(
            copy_rows(&self.rows)?,
            path,
            self.version,
            base,
            backend,
        )?;
        certify_report(&report, path)?;
        Ok(report)
    }
}
use sha1::Digest;

struct Member {
    name: String,
    physical_id: [u8; 16],
    active: Archive,
}

/// The only write intent admitted by the adapters: one complete physical
/// ConfigCASSave postimage, with exact namespace/census and no deletes.
#[derive(Debug, Default)]
pub(super) struct StagePlan {
    warnings: Vec<String>,
    rows: BTreeMap<String, Vec<u8>>,
    changed: Vec<String>,
    unchanged: Vec<String>,
}

impl StagePlan {
    fn add(&mut self, member: Member, candidate: Option<Archive>) -> Result<()> {
        let Some(candidate) = candidate else {
            self.unchanged.push(member.name);
            return Ok(());
        };
        ensure!(
            member.active.manifest.identity() == candidate.manifest.identity(),
            "candidate changed captured manifest identity"
        );
        ensure!(
            member.active.rows.keys().eq(candidate.rows.keys()),
            "unmodeled extension logical census change"
        );
        self.stage_archive(member.name, member.physical_id, candidate)
    }

    fn stage_archive(&mut self, name: String, id: [u8; 16], candidate: Archive) -> Result<()> {
        let prefix = extension_namespace_prefix(id);
        for (name, data) in candidate.rows {
            crate::cancel::check()?;
            let physical = format!("{prefix}__{name}");
            ensure!(
                physical.encode_utf16().count() <= Layout::FILE_NAME_UTF16_UNITS
                    && !self.rows.contains_key(&physical),
                "unclassified physical stage name"
            );
            self.rows.insert(physical, data);
        }
        self.warnings.extend(candidate.warnings);
        self.changed.push(name);
        Ok(())
    }
}

/// Only the named File route may prepare a register migration. SQL and
/// ordinary bundle overlays must never authorize structural publication.
fn overlay(
    active: &Archive,
    old: &Path,
    edited: &Path,
    report: &StorageImageSourceExportReport,
    file_register: bool,
) -> Result<Option<Archive>> {
    let diff = crate::load::diff_trees(old, edited)?;
    let normalized = crate::mssql_extension_tree_load::diff_trees_normalized(old, edited)?;
    ensure!(
        diff.added.is_empty() && diff.removed.is_empty(),
        "extension source census differs; structural or protected-module changes are not admitted"
    );
    let keys = crate::load::keys_by_output(report);
    let mut rows = copy_rows(&active.rows)?;
    let mut touched = BTreeSet::new();
    let mut register = None;
    for path in diff.changed {
        crate::cancel::check()?;
        match path.as_str() {
            "ConfigDumpInfo.xml" => continue, // derived from the complete validated graph
            _ if file_register
                && path.starts_with("InformationRegisters/")
                && path.ends_with(".xml")
                && path.matches('/').count() == 1 =>
            {
                let key = keys
                    .get(&path)
                    .context("register storage identity missing")?;
                ensure!(
                    register.is_none() && touched.insert(key.clone()),
                    "only one File register can be updated"
                );
                let (update, packed) = file_register::compile(
                    old,
                    edited,
                    &path,
                    key,
                    rows.get(key).context("missing active register")?,
                )?;
                rows.insert(key.clone(), packed);
                register = Some(Box::new(update));
            }
            "Configuration.xml" => {
                let before = fs::read(old.join(&path))?;
                let after = fs::read(edited.join(&path))?;
                let change = ibcmd_xml::extension_root::compiled_extension_root_edit(
                    &before,
                    &after,
                    |_| false,
                )
                .map_err(|errors| {
                    anyhow::anyhow!("unmeasured extension root edit: {}", errors.join(", "))
                })?;
                ensure!(
                    change.added_children.is_empty() && change.removed_children.is_empty(),
                    "extension root membership change is not admitted"
                );
                if change.has_property_edits() {
                    let key = active.manifest.identity().configuration_id.to_string();
                    ensure!(
                        keys.get(&path) == Some(&key) && touched.insert(key.clone()),
                        "ambiguous extension root storage identity"
                    );
                    let mut packed = rows[&key].clone();
                    if let Some((old, new)) = &change.version {
                        packed = crate::mssql_extension_tree_load::patch_verified_root_scalar(
                            &packed, &key, old, new,
                        )?;
                    }
                    if let Some(roles_edit) = &change.default_roles {
                        let uuids = crate::mssql_extension_tree_load::resolve_default_role_uuids(
                            edited,
                            &change,
                            roles_edit.new.as_deref(),
                        )?;
                        packed = crate::mssql_extension_tree_load::patch_root_default_roles(
                            &packed,
                            &key,
                            uuids.as_deref(),
                        )?;
                    }
                    if change.has_text_property_edits() {
                        packed = crate::mssql_extension_tree_load::patch_root_text_properties(
                            &packed, &key, &change,
                        )?;
                    }
                    rows.insert(key, packed);
                }
            }
            _ if path.ends_with(".bsl") => {
                if !normalized.changed.contains(&path) {
                    continue;
                }
                let plan = crate::load::classify(
                    &crate::load::TreeDiff {
                        changed: vec![path.clone()],
                        ..Default::default()
                    },
                    &keys,
                );
                let [crate::load::Edit::Module { key, text_path }] = plan.edits.as_slice() else {
                    anyhow::bail!("unmeasured extension module edit {path}")
                };
                ensure!(
                    plan.unsupported.is_empty() && touched.insert(key.clone()),
                    "ambiguous extension module storage identity"
                );
                let base = rows
                    .get(key)
                    .context("existing ordinary module body missing")?;
                let text =
                    crate::load::module_text(edited, text_path).map_err(anyhow::Error::msg)?;
                let packed =
                    crate::module_blob::pack_module_blob_bytes(&text, Some(base), None)?.blob;
                rows.insert(key.clone(), packed);
            }
            _ => anyhow::bail!("unmeasured extension source edit {path}"),
        }
    }
    if touched.is_empty() || rows == active.rows {
        return Ok(None);
    }
    let mut candidate = rebuild_manifest(active, rows)?;
    candidate.register = register;
    Ok(Some(candidate))
}

fn rebuild_manifest(active: &Archive, mut rows: BTreeMap<String, Vec<u8>>) -> Result<Archive> {
    rows.remove("configinfo");
    let mut content = Vec::new();
    content.try_reserve_exact(rows.len())?;
    for (name, bytes) in rows {
        content.push(ExtensionStageRow::new(name, bytes));
    }
    let manifest = generate_source_configinfo_manifest(
        active.manifest.identity(),
        &content,
        Layout::source_content_name,
        &mut || crate::cancel::check().map_err(|error| error.to_string()),
    )?;
    let packed = crate::module_blob::deflate_raw(&manifest)?;
    Archive::admit(
        content
            .into_iter()
            .map(|row| (row.logical_name, row.binary_data))
            .chain(std::iter::once(("configinfo".to_owned(), packed))),
    )
}

fn prove_tree(expected: &Path, actual: &Path) -> Result<()> {
    let diff = crate::mssql_extension_tree_load::diff_exported_tree(expected, actual)?;
    ensure!(
        diff.changed.is_empty() && diff.added.is_empty() && diff.removed.is_empty(),
        "compiled extension differs from its complete expected source tree: {diff:?}"
    );
    Ok(())
}

enum Input {
    Bundle(SourceBundle),
    Named {
        name: String,
        source: SourceCfe,
        archive: Archive,
    },
}

impl Input {
    fn version(&self) -> Option<Version> {
        match self {
            Self::Bundle(source) => source.version,
            Self::Named { archive, .. } => Some(archive.version),
        }
    }
    fn verify(&mut self) -> Result<()> {
        match self {
            Self::Bundle(source) => source.verify(),
            Self::Named { source, .. } => source.verify(),
        }
    }

    fn require_inventory(&self, members: &[(String, [u8; 16], [u8; 20])]) -> Result<()> {
        let mut exact = BTreeSet::new();
        let mut folded = BTreeSet::new();
        for (name, _, _) in members {
            validate_name(name)?;
            ensure!(
                exact.insert(name.clone()) && folded.insert(name.to_lowercase()),
                "ambiguous complete extension registry"
            );
        }
        match self {
            Self::Bundle(source) if source.selected.is_some() => ensure!(
                source.names.is_subset(&exact),
                "named extension is not in the existing registry"
            ),
            Self::Bundle(source) => ensure!(
                exact == source.names,
                "extension bundle must name the complete existing registry"
            ),
            Self::Named { name, .. } => ensure!(
                exact.contains(name),
                "named extension is not in the existing registry"
            ),
        }
        Ok(())
    }

    fn plan_member(
        &self,
        member: &Member,
        base: BaseIndexProvider,
        backend: &'static str,
        temporary: Option<&Path>,
    ) -> Result<Option<Archive>> {
        let Some(version) = self.version() else {
            anyhow::bail!("extension source profile missing")
        };
        ensure!(
            member.active.version == version,
            "existing extension CAS profile differs from source profile"
        );
        if matches!(self, Self::Named{name,..} if *name != member.name) {
            return Ok(None);
        }
        if let Self::Bundle(source) = self
            && source
                .selected
                .as_ref()
                .is_some_and(|name| name != &member.name)
        {
            return Ok(None);
        }
        with_private_payload(temporary, |scratch| {
            let old = scratch.join("active");
            let next = scratch.join("edited");
            let output = scratch.join("verified");
            let report = member.active.render(&old, base.clone(), backend)?;
            match self {
                Self::Bundle(source) => {
                    source.copy_child(&member.name, &next)?;
                    let candidate = overlay(
                        &member.active,
                        &old,
                        &next,
                        &report,
                        source.selected.is_some() && version == Version::V2_20,
                    )?;
                    if let Some(candidate) = &candidate {
                        candidate.render(&output, base, backend)?;
                        if let Some(update) = &candidate.register {
                            update.verify_export(&next, &output)?;
                        } else {
                            prove_tree(&next, &output)?;
                        }
                    } else {
                        prove_tree(&next, &old)?;
                    }
                    Ok(candidate)
                }
                Self::Named { archive, .. } => {
                    ensure!(
                        archive.manifest.identity() == member.active.manifest.identity()
                            && archive.rows.keys().eq(member.active.rows.keys()),
                        "CFE identity or complete logical census differs from selected extension"
                    );
                    archive.render(&next, base.clone(), backend)?;
                    let expected = overlay(&member.active, &old, &next, &report, false)?;
                    let reference = expected.as_ref().unwrap_or(&member.active);
                    // Every imported logical body must equal the independently
                    // built allowed overlay, including unseen stored headers.
                    // Different deflate representations are not state changes.
                    let mut decoder = PayloadDecoder::with_policy(
                        ResourceLimits::default(),
                        SourceOperationPolicy::Source,
                    );
                    for (name, packed) in &archive.rows {
                        if name == "configinfo" {
                            continue;
                        }
                        let expected = &reference.rows[name];
                        if packed != expected {
                            let plain = decoder
                                .decode_with_check(
                                    PayloadEncoding::RawDeflate,
                                    expected,
                                    &mut check,
                                )?
                                .into_bytes();
                            decoder
                                .verify_exact_with_check(
                                    PayloadEncoding::RawDeflate,
                                    packed,
                                    &plain,
                                    &mut check,
                                )
                                .with_context(|| {
                                    format!("CFE changed unmeasured stored state in {name}")
                                })?;
                        }
                    }
                    if expected.is_some() {
                        // Stage the admitted exact candidate graph, whose full
                        // contents were bound to the independently allowed edits.
                        Ok(Some(Archive::admit(copy_rows(&archive.rows)?)?))
                    } else {
                        Ok(None)
                    }
                }
            }
        })
        .with_context(|| format!("extension {}", member.name))
    }
}

fn resolve(common: &Common) -> Result<ConnectionConfig> {
    resolve_connection(ConnectionRequest {
        settings: common.settings.as_deref(),
        native_config: common.native_config.as_deref(),
        format: None,
        platform: common.platform,
        source_version: common.source_version,
        db_path: common.db_path.as_deref(),
        dbms: common.dbms.as_deref(),
        db_server: common.db_server.as_deref(),
        db_name: common.db_name.as_deref(),
        db_user: common.db_user.as_deref(),
        db_pwd: common.db_pwd.as_deref(),
        db_pwd_env: common.db_pwd_env.as_deref().unwrap_or("IBCMD_DB_PSW"),
        need: PlatformNeed::HeldExtensionExport,
    })
}

#[derive(Serialize)]
pub(crate) struct Report {
    source_version: String,
    changed: Vec<String>,
    unchanged: Vec<String>,
    staged_rows: usize,
    backup: Option<PathBuf>,
}

fn run(common: &Common, mut input: Input) -> Result<Report> {
    ensure!(
        std::env::var_os("IBCMD_RS_ROW_OVERRIDE_DIR").is_none(),
        "extension staging cannot use research row overrides"
    );
    let config = resolve(common)?;
    let requested = config
        .xml_version_given
        .then(|| config.legacy_source_version())
        .transpose()?;
    let version = input
        .version()
        .or(requested)
        .context("empty extension bundle requires explicit measured profile")?;
    ensure!(
        requested.is_none_or(|v| v == version),
        "requested target/source profile differs from the complete extension input"
    );
    if let Some(platform) = super::first_profile::existing_platform(common, &config)?
        && platform.is_exact_build()
    {
        ensure!(
            matches!(
                (platform.display(), version),
                ("8.3.27.2214", Version::V2_20) | ("8.5.1.1529", Version::V2_21)
            ),
            "unmeasured exact extension staging build"
        );
    }
    // macOS commonly supplies TMPDIR under /var -> /private/var.
    // Resolve only the implicit parent and carry that exact path through
    // both the source containment check and private payload creation.
    let parent = match common.temp.as_deref() {
        Some(path) => std::path::absolute(path)?,
        None => std::env::temp_dir().canonicalize()?,
    };
    crate::infobase::export_commands::validate_unlinked_path(&parent)?;
    let temporary = Some(parent.as_path());
    {
        let temp = parent.canonicalize()?;
        let path = match &input {
            Input::Bundle(source) => &source.root,
            Input::Named { source, .. } => &source.path,
        };
        ensure!(
            !temp.starts_with(path.canonicalize()?),
            "extension scratch may not be within its source"
        );
    }
    input.verify()?;
    let (plan, backup) = if let Some(path) = &config.file_infobase {
        file::stage(path, &mut input, temporary)?
    } else if let Some(target) = config.postgres()? {
        (sql::stage_postgres(&target, &mut input, temporary)?, None)
    } else {
        crate::infobase::ensure_mssql(&config.dbms)?;
        (
            sql::stage_mssql(common, &config, &mut input, temporary)?,
            None,
        )
    };
    Ok(Report {
        source_version: version.as_str().to_owned(),
        changed: plan.changed,
        unchanged: plan.unchanged,
        staged_rows: plan.rows.len(),
        backup,
    })
}

pub(crate) fn import(request: &ImportAllExtensionsRequest) -> Result<Report> {
    let _engine = ibcmd_cancel::engine();
    let input = Input::Bundle(SourceBundle::open(&request.path)?);
    run(&request.common, input)
}

pub(super) fn import_file(request: &super::parse::ImportRequest) -> Result<Report> {
    let _engine = ibcmd_cancel::engine();
    let common = &request.common;
    ensure!(
        !request.base_free
            && !request.no_verify
            && request.source_format == super::parse::ImportSourceFormat::Xml,
        "named File extension import requires a verified XML overlay"
    );
    ensure!(
        common.cluster_id.is_none() && common.infobase_id.is_none(),
        "named File extension import requires a direct database path"
    );
    let config = resolve(common)?;
    ensure!(
        config.file_infobase.is_some()
            && super::first_profile::existing_platform(common, &config)?
                .is_some_and(|p| p.display() == "8.3.27.2214"),
        "named File extension import requires 8.3.27.2214"
    );
    let name = common
        .extension
        .as_deref()
        .context("missing extension name")?;
    validate_name(name)?;
    let source = SourceBundle::open_xml(Path::new(&request.path), Some(name.to_owned()))?;
    run(common, Input::Bundle(source))
}

pub(super) fn run_all(mut request: ImportAllExtensionsRequest) -> i32 {
    let operation = super::Operation {
        command: "infobase config import all-extensions",
        title: "Импорт всех расширений конфигурации из XML",
        ended: "завершен",
    };
    operation.start();
    if let Err(message) = super::read_requested_password(&mut request.common) {
        return operation.fail_with(&message, None);
    }
    match import(&request) {
        Ok(report) => operation.succeed(None, &report),
        Err(error) => operation.fail_with(&format!("{error:#}"), None),
    }
}

pub(crate) fn load(request: &LoadRequest) -> Result<Report> {
    let _engine = ibcmd_cancel::engine();
    let name = request
        .common
        .extension
        .clone()
        .context("missing extension name")?;
    validate_name(&name)?;
    let mut source = SourceCfe::open(Path::new(&request.path))?;
    let archive = source.decode()?;
    run(
        &request.common,
        Input::Named {
            name,
            source,
            archive,
        },
    )
}
