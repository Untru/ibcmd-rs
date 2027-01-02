//! Own read-only save of a settled named extension's exact active CAS graph.

pub(super) mod file;
pub(super) mod sql;

#[cfg(test)]
mod tests;

use crate::{
    legacy_version::InfobaseConfigSourceVersion as Version,
    mssql_dump::{
        cas::{CasHash, CasManifest},
        config_save::write_rows_cfe_with_policy,
    },
    mssql_extensions::inventory::{
        NativeRegistryEntry, all_local_active_digests, named_local_active_digest,
    },
    source_oracle::{FileIdentity, file_identity, open_parent_guard},
};
use anyhow::{Context, Result, bail, ensure};
use ibcmd_cf::bootstrap::BootstrapPublicationCustody;
use ibcmd_core::storage::StorageBuildError;
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    path::{Path, PathBuf},
};

pub(crate) struct ActiveArchive {
    pub(crate) rows: BTreeMap<String, Vec<u8>>,
    pub(crate) version: Version,
}

pub(crate) fn capture_file_export(
    db: &mut ibcmd_filedb::FileDb,
    name: &str,
    requested: Option<Version>,
) -> Result<(
    ActiveArchive,
    crate::mssql_dump::extension::BaseIndexProvider,
)> {
    let storage = db.configuration_storage()?;
    if storage == ibcmd_filedb::ConfigStorage::Objects {
        return file::capture_object_export(db, name, requested);
    }
    storage.require_classic_operation("Экспорт расширения")?;
    let archive = file::capture_classic_export(db, name, requested)?;
    let base = crate::mssql_dump::extension::file_active_extension_base_provider(db)?;
    Ok((archive, base))
}

pub(crate) fn capture_file_bundle(
    db: &mut ibcmd_filedb::FileDb,
    requested: Option<Version>,
    writer: &mut super::extension_bundle::BundleWriter,
) -> Result<()> {
    file::capture_bundle(db, requested, writer)
}

pub(super) fn export_all_pg(
    target: &crate::sql::postgres::PgTarget,
    output: &Path,
    requested: Option<Version>,
) -> Result<super::extension_bundle::ExtensionBundleReport> {
    super::extension_bundle::write_bundle(output, |writer| {
        sql::capture_pg_bundle(target, requested, writer)
    })
}

pub(super) fn export_all_mssql(
    common: &super::parse::Common,
    config: &crate::infobase::ConnectionConfig,
    output: &Path,
    requested: Option<Version>,
) -> Result<super::extension_bundle::ExtensionBundleReport> {
    super::extension_bundle::write_bundle(output, |writer| {
        sql::capture_mssql_bundle(common, config, requested, writer)
    })
}

pub(super) fn capture_pg_export(
    target: &crate::sql::postgres::PgTarget,
    name: &str,
    requested: Option<Version>,
) -> Result<(
    ActiveArchive,
    crate::mssql_dump::extension::BaseIndexProvider,
)> {
    sql::capture_pg_export(target, name, requested)
}

#[derive(Debug)]
pub(super) struct CasPart {
    pub(super) name: String,
    pub(super) part: u32,
    pub(super) total: u64,
    pub(super) attributes: u32,
    pub(super) bytes: Vec<u8>,
}

fn selected_digest(entries: &[NativeRegistryEntry], name: &str) -> Result<CasHash> {
    let digest = named_local_active_digest(entries, name)?
        .ok_or_else(|| crate::file_extension_export::MissingExtension(name.into()))?;
    cas_digest(digest)
}

pub(super) fn cas_digest(digest: [u8; 20]) -> Result<CasHash> {
    let hex = digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    Ok(CasHash::parse_hex(&hex)?)
}

fn all_digests(entries: &[NativeRegistryEntry]) -> Result<Vec<(String, CasHash)>> {
    all_local_active_digests(entries)?
        .into_iter()
        .map(|(name, digest)| Ok((name, cas_digest(digest)?)))
        .collect()
}

fn assemble(hash: CasHash, mut physical: Vec<CasPart>) -> Result<Vec<u8>> {
    physical.sort_unstable_by_key(|part| part.part);
    let size = physical
        .first()
        .context("active CAS body is missing")?
        .total;
    let expected = hash.to_hex();
    let mut packed = Vec::new();
    for (index, part) in physical.into_iter().enumerate() {
        crate::cancel::check()?;
        ensure!(
            part.name == expected
                && part.part == u32::try_from(index)?
                && part.total == size
                && part.attributes == 0,
            "unclassified active CAS part framing"
        );
        let end = u64::try_from(packed.len())?
            .checked_add(u64::try_from(part.bytes.len())?)
            .context("CAS length overflow")?;
        ensure!(end <= size, "active CAS parts exceed declared total length");
        packed.try_reserve(part.bytes.len())?;
        packed.extend(part.bytes);
    }
    ensure!(
        u64::try_from(packed.len())? == size,
        "active CAS payload is truncated"
    );
    hash.verify_source_bytes(&packed)?;
    Ok(packed)
}

pub(super) fn read_archive(
    root: CasHash,
    requested: Option<Version>,
    fetch: impl FnMut(&BTreeSet<CasHash>) -> Result<BTreeMap<CasHash, Vec<CasPart>>>,
) -> Result<ActiveArchive> {
    read_archive_for(root, requested, false, fetch)
}

fn read_archive_for(
    root: CasHash,
    requested: Option<Version>,
    object_export: bool,
    mut fetch: impl FnMut(&BTreeSet<CasHash>) -> Result<BTreeMap<CasHash, Vec<CasPart>>>,
) -> Result<ActiveArchive> {
    let roots = BTreeSet::from([root]);
    let mut found = fetch(&roots)?;
    ensure!(
        found.keys().copied().eq(roots.iter().copied()),
        "incomplete active CAS root census"
    );
    let packed = assemble(root, found.remove(&root).context("missing manifest")?)?;
    let manifest = CasManifest::decode_source(&packed)?;
    ensure!(
        !manifest.identity().configuration_id.is_nil(),
        "active CAS manifest has no configuration identity"
    );
    let version = match (manifest.identity().storage_format, object_export) {
        (80327, false) => Version::V2_20,
        (80501, false) => Version::V2_21,
        (80504, true) => Version::V2_22,
        _ => bail!("unclassified active extension CAS storage profile"),
    };
    ensure!(
        requested.is_none_or(|v| v == version),
        "requested source dialect differs from the active extension CAS storage profile"
    );
    let hashes = manifest.referenced_hashes();
    ensure!(
        !hashes.contains(&root),
        "self-referencing active CAS manifest"
    );
    let physical = fetch(&hashes)?;
    ensure!(
        physical.keys().copied().eq(hashes.iter().copied()),
        "incomplete or unexpected active CAS graph"
    );
    let mut bodies = BTreeMap::new();
    for (hash, parts) in physical {
        bodies.insert(hash, assemble(hash, parts)?);
    }
    let mut uses = BTreeMap::<CasHash, usize>::new();
    for item in manifest.entries() {
        let count = uses.entry(item.content_hash).or_default();
        *count = count.checked_add(1).context("CAS alias count overflow")?;
    }
    let mut result = BTreeMap::from([("configinfo".to_owned(), packed)]);
    for item in manifest.entries() {
        crate::cancel::check()?;
        let count = uses
            .get_mut(&item.content_hash)
            .context("missing CAS use count")?;
        *count = count.checked_sub(1).context("invalid CAS use count")?;
        let bytes = if *count == 0 {
            bodies
                .remove(&item.content_hash)
                .context("missing CAS content")?
        } else {
            let source = bodies
                .get(&item.content_hash)
                .context("missing aliased CAS body")?;
            let mut bytes = Vec::new();
            bytes.try_reserve_exact(source.len())?;
            for chunk in source.chunks(8192) {
                crate::cancel::check()?;
                bytes.extend_from_slice(chunk);
            }
            bytes
        };
        ensure!(
            result.insert(item.logical_name.clone(), bytes).is_none(),
            "duplicate logical CFE element"
        );
    }
    ensure!(bodies.is_empty(), "unconsumed active CAS body");
    Ok(ActiveArchive {
        rows: result,
        version,
    })
}

pub(super) fn require_no_dynamic(name: &str) -> Result<()> {
    use ibcmd_restructure::service_cache::configuration_rows::{
        DYNAMIC_ALIAS_INFIX, DYNAMIC_MARKER, STAGE_NEW_SUFFIX,
    };
    let folded = name.to_ascii_lowercase();
    ensure!(
        folded != DYNAMIC_MARKER
            && !folded.contains(DYNAMIC_ALIAS_INFIX)
            && !folded.ends_with(STAGE_NEW_SUFFIX)
            && !ibcmd_config_apply::mssql_config_apply::sqlgen::UNFINISHED_NAMES
                .iter()
                .any(|unfinished| name.eq_ignore_ascii_case(unfinished)),
        "unclassified active dynamic or unfinished generation"
    );
    Ok(())
}

pub(super) fn require_settled_schema(
    id: i64,
    status: i64,
    current: &[u8],
    created: &[u8],
    dropped: &[u8],
    published: &[u8],
) -> Result<()> {
    use crate::restructure::{
        schema::DbSchema,
        storage::{EMPTY_GENERATION, STATUS_IDLE},
    };
    ensure!(
        id == 0
            && status == STATUS_IDLE
            && created == EMPTY_GENERATION
            && dropped == EMPTY_GENERATION
            && current == published,
        "unfinished or inconsistent active schema generation"
    );
    DbSchema::parse_strict(current).context("invalid active schema generation")?;
    Ok(())
}

pub(super) fn require_settled_extension_schema(
    id: i64,
    status: i64,
    current: &[u8],
    created: &[u8],
    dropped: &[u8],
) -> Result<()> {
    use crate::restructure::storage::{EMPTY_GENERATION, STATUS_IDLE};
    ensure!(
        id == 1
            && status == STATUS_IDLE
            && created == EMPTY_GENERATION
            && dropped == EMPTY_GENERATION
            && !current.is_empty(),
        "unfinished or inconsistent active extension schema generation"
    );
    Ok(())
}

#[derive(Serialize)]
pub(super) struct SaveReport {
    extension: String,
    output: PathBuf,
    source_version: String,
    elements: usize,
    packed_bytes: u64,
    bytes_written: u64,
    cleanup_warning: Option<String>,
}

pub(super) fn absent(path: &Path) -> Result<()> {
    match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
        Ok(_) => bail!("save output already exists: {}", path.display()),
    }
}

pub(super) struct SaveCustody {
    requested_parent: PathBuf,
    pub(super) canonical_parent: PathBuf,
    _parent_guard: File,
    parent_identity: FileIdentity,
    temporary_identity: Option<FileIdentity>,
}
fn custody_error(error: anyhow::Error) -> StorageBuildError {
    StorageBuildError::Interrupted(format!("extension save output custody: {error:#}"))
}
impl SaveCustody {
    pub(super) fn new(parent: &Path) -> Result<Self> {
        ensure!(
            cfg!(any(windows, unix)),
            "CFE publication requires measured output identity support"
        );
        let canonical_parent = parent
            .canonicalize()
            .context("extension save parent must exist")?;
        ensure!(
            canonical_parent.is_dir(),
            "extension save parent is not a directory"
        );
        let guard = open_parent_guard(&canonical_parent)?;
        let parent_identity = file_identity(&guard)?;
        Ok(Self {
            requested_parent: parent.into(),
            canonical_parent,
            _parent_guard: guard,
            parent_identity,
            temporary_identity: None,
        })
    }
    fn verify_parent(&self) -> Result<()> {
        ensure!(
            self.requested_parent.canonicalize()? == self.canonical_parent
                && file_identity(&open_parent_guard(&self.canonical_parent)?)?
                    == self.parent_identity,
            "extension save output parent changed"
        );
        Ok(())
    }
    fn verify_file(&self, path: &Path, opened: Option<&File>) -> Result<()> {
        self.verify_parent()?;
        ensure!(
            path.parent() == Some(self.canonical_parent.as_path()),
            "CFE output escaped bound parent"
        );
        ensure!(
            std::fs::symlink_metadata(path)?.file_type().is_file(),
            "CFE output is not an ordinary file"
        );
        let expected = self
            .temporary_identity
            .as_ref()
            .context("unbound temporary output identity")?;
        ensure!(
            &file_identity(&File::open(path)?)? == expected,
            "CFE output path identity changed"
        );
        if let Some(opened) = opened {
            ensure!(
                &file_identity(opened)? == expected,
                "reopened CFE output identity changed"
            );
        }
        Ok(())
    }
}
impl BootstrapPublicationCustody for SaveCustody {
    fn check_parent(&self) -> Result<(), StorageBuildError> {
        self.verify_parent().map_err(custody_error)
    }
    fn bind_temporary(&mut self, path: &Path, file: &File) -> Result<(), StorageBuildError> {
        self.temporary_identity = Some(file_identity(file).map_err(custody_error)?);
        self.verify_file(path, Some(file))
            .with_context(|| format!("unbound temporary CFE retained: {}", path.display()))
            .map_err(custody_error)
    }
    fn check_temporary(&self, path: &Path, opened: Option<&File>) -> Result<(), StorageBuildError> {
        self.verify_file(path, opened)
            .with_context(|| format!("temporary CFE custody failed: {}", path.display()))
            .map_err(custody_error)
    }
    fn check_published(&self, path: &Path) -> Result<(), StorageBuildError> {
        self.verify_file(path, None).map_err(custody_error)
    }
}

pub(super) fn save(request: &super::parse::SaveRequest) -> Result<SaveReport> {
    let _engine = ibcmd_cancel::engine();
    ensure!(
        std::env::var_os("IBCMD_RS_ROW_OVERRIDE_DIR").is_none(),
        "CFE save cannot use a research row override"
    );
    let name = request
        .common
        .extension
        .as_deref()
        .context("missing extension name")?;
    let output = std::path::absolute(PathBuf::from(&request.path))?;
    let mut custody = SaveCustody::new(output.parent().context("missing CFE output parent")?)?;
    let destination = custody
        .canonical_parent
        .join(output.file_name().context("missing CFE output filename")?);
    absent(&destination)?;
    let config = super::postgres_apply::resolve(&request.common)?;
    let requested = config
        .xml_version_given
        .then(|| config.legacy_source_version())
        .transpose()?;
    let archive = if let Some(path) = &config.file_infobase {
        file::capture(path, name, requested)?
    } else if let Some(target) = config.postgres()? {
        sql::capture_pg(&target, name, requested)?
    } else {
        sql::capture_mssql(&request.common, &config, name, requested)?
    };
    custody.verify_parent()?;
    absent(&destination)?;
    let (report, cleanup_warning) = write_rows_cfe_with_policy(
        archive.rows,
        &destination,
        &mut || {
            crate::cancel::check()
                .map_err(|error| StorageBuildError::Interrupted(error.to_string()))
        },
        &mut custody,
    )?;
    if let Some(warning) = &cleanup_warning {
        eprintln!("[WARN] CFE опубликован, временный файл требует проверки: {warning}");
    }
    Ok(SaveReport {
        extension: name.into(),
        output,
        source_version: archive.version.as_str().into(),
        elements: report.elements,
        packed_bytes: report.packed_bytes,
        bytes_written: report.bytes_written,
        cleanup_warning,
    })
}

#[cfg(test)]
pub(super) fn write_test_cfe(rows: BTreeMap<String, Vec<u8>>, output: &Path) -> Result<()> {
    let mut custody = SaveCustody::new(output.parent().context("test CFE parent absent")?)?;
    let destination = custody
        .canonical_parent
        .join(output.file_name().context("test CFE filename absent")?);
    let _ = write_rows_cfe_with_policy(
        rows,
        &destination,
        &mut || {
            crate::cancel::check()
                .map_err(|error| StorageBuildError::Interrupted(error.to_string()))
        },
        &mut custody,
    )?;
    Ok(())
}
