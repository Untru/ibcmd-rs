//! Staging of complete existing extension content, never activation.
pub(super) mod batch;
mod file;
mod sql;

use super::{
    extension_bundle::render_image, extension_output::with_private_payload, parse::LoadRequest,
};
use crate::{
    infobase::{
        ConnectionRequest, PlatformNeed, export_commands::validate_unlinked_path,
        resolve_connection,
    },
    legacy_version::InfobaseConfigSourceVersion as Version,
    mssql_dump::extension::BaseIndexProvider,
    source_oracle::{FileIdentity, file_identity, open_parent_guard},
    sql::{SqlExec, SqlOptions},
};
use anyhow::{Context, Result, ensure};
use ibcmd_cf::archive::decode_packed_archive_with_policy;
use ibcmd_core::{
    artifact::StorageProfileId,
    limits::ResourceLimits,
    source_policy::SourceOperationPolicy,
    storage::{StorageBuildError, StorageImage, StorageOrigin, StorageProvenance},
};
use ibcmd_mssql_extensions::{
    cas::{
        CasGraphError, CasHash, CasManifest, CasStorageRow, resolve_cas_storage_image_with_origin,
        validate_content_bytes, verify_complete_cas_graph,
    },
    extension_bundle_stage::{
        BundleBackend, BundleCapture, BundleChild, BundlePreflight, BundleStagePlan,
    },
    mssql_extension_stage::ExtensionStageRow,
};
use ibcmd_schema::extension_registry::{
    CONFIGINFO_STORAGE_NAME, ExtensionCreationProfile as Profile,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

pub(super) struct CapturedBundle {
    capture: BundleCapture,
    base: BaseIndexProvider,
}

fn cas_check() -> Result<(), CasGraphError> {
    crate::cancel::check().map_err(|error| CasGraphError::Interrupted(error.to_string()))
}

fn copy_bytes(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut copy = Vec::new();
    copy.try_reserve_exact(bytes.len())?;
    for chunk in bytes.chunks(8192) {
        crate::cancel::check()?;
        copy.extend_from_slice(chunk);
    }
    Ok(copy)
}

struct SourceFile {
    path: PathBuf,
    parent: File,
    identity: FileIdentity,
    file: File,
    fingerprint: [u8; 32],
    len: u64,
}

fn open_source(path: &Path) -> Result<File> {
    validate_unlinked_path(path)?;
    ensure!(
        fs::symlink_metadata(path)?.is_file(),
        "CFE input is not an ordinary file"
    );
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Keep the admitted source read-only/unreplaceable until commit.
        options.share_mode(1);
    }
    let file = options.open(path)?;
    ensure!(file.metadata()?.is_file(), "CFE input changed kind");
    Ok(file)
}

fn fingerprint(file: &mut File) -> Result<([u8; 32], u64)> {
    file.seek(SeekFrom::Start(0))?;
    let mut digest = Sha256::new();
    let mut len = 0u64;
    let mut block = [0u8; 65536];
    loop {
        crate::cancel::check()?;
        let n = file.read(&mut block)?;
        if n == 0 {
            break;
        }
        len = len.checked_add(n as u64).context("CFE length overflow")?;
        digest.update(&block[..n]);
    }
    file.seek(SeekFrom::Start(0))?;
    Ok((digest.finalize().into(), len))
}

impl SourceFile {
    fn open(path: &Path) -> Result<Self> {
        let path = std::path::absolute(path)?;
        validate_unlinked_path(&path)?;
        let parent = open_parent_guard(path.parent().context("CFE input has no parent")?)?;
        let mut file = open_source(&path)?;
        let identity = file_identity(&file)?;
        let (fingerprint, len) = fingerprint(&mut file)?;
        let mut result = Self {
            path,
            parent,
            identity,
            file,
            fingerprint,
            len,
        };
        result.verify()?;
        Ok(result)
    }
    fn verify(&mut self) -> Result<()> {
        let parent = self.path.parent().context("CFE input has no parent")?;
        ensure!(
            file_identity(&open_parent_guard(parent)?)? == file_identity(&self.parent)?,
            "CFE input parent changed"
        );
        let reopened = open_source(&self.path)?;
        ensure!(
            file_identity(&reopened)? == self.identity
                && file_identity(&self.file)? == self.identity,
            "CFE source file identity changed"
        );
        ensure!(
            fingerprint(&mut self.file)? == (self.fingerprint, self.len),
            "CFE source bytes changed after admission"
        );
        crate::cancel::check()?;
        Ok(())
    }
    fn decode(&mut self) -> Result<Candidate> {
        let archive = decode_packed_archive_with_policy(
            &mut self.file,
            ResourceLimits::for_input_bytes(self.len),
            StorageProfileId::parse("storage:cfe-bundle-stage")?,
            SourceOperationPolicy::Source,
            &mut || {
                crate::cancel::check()
                    .map_err(|error| StorageBuildError::Interrupted(error.to_string()))
            },
        )?;
        ensure!(
            crate::extension::is_extension(&archive),
            "input is not an extension CFE"
        );
        let (_, _, entries) = archive.into_parts();
        let candidate = Candidate::from_rows(entries.into_iter().map(|entry| entry.into_parts()))?;
        self.verify()?;
        Ok(candidate)
    }
}

struct Candidate {
    manifest: CasManifest,
    profile: Profile,
    content: Vec<ExtensionStageRow>,
}

impl Candidate {
    fn from_rows(entries: impl IntoIterator<Item = (String, Vec<u8>)>) -> Result<Self> {
        let mut rows = BTreeMap::new();
        let mut folded = BTreeSet::new();
        for (name, packed) in entries {
            crate::cancel::check()?;
            let key = name.trim_end_matches(' ').to_lowercase();
            ensure!(
                !key.is_empty()
                    && !matches!(key.as_str(), "root" | "version" | "versions")
                    && folded.insert(key),
                "invalid or ambiguous CFE logical row name"
            );
            ensure!(
                rows.insert(name, packed).is_none(),
                "duplicate CFE logical row"
            );
        }
        let root = rows
            .remove(CONFIGINFO_STORAGE_NAME)
            .context("missing CFE configinfo")?;
        let manifest = CasManifest::decode_for_admission(&root, &mut cas_check)?;
        let profile = Profile::from_storage_format(manifest.identity().storage_format)
            .context("unclassified CFE storage profile")?;
        ensure!(
            !manifest.identity().configuration_id.is_nil(),
            "CFE has no configuration identity"
        );
        ensure!(
            rows.len() == manifest.entries().len(),
            "CFE logical census differs from configinfo"
        );
        let mut content = Vec::new();
        content.try_reserve_exact(rows.len())?;
        for entry in manifest.entries() {
            crate::cancel::check()?;
            let packed = rows
                .remove(&entry.logical_name)
                .context("CFE content mapped by configinfo is missing")?;
            validate_content_bytes(entry.content_hash, &packed, &mut cas_check)?;
            content.push(ExtensionStageRow::new(entry.logical_name.clone(), packed));
        }
        ensure!(rows.is_empty(), "unexpected CFE logical rows");
        // Verify complete deflate streams even before a database is opened.
        let root_hash = CasHash::for_packed_bytes_checked(&root, &mut cas_check)?;
        let mut bodies = BTreeMap::from([(root_hash, root.as_slice())]);
        for (entry, row) in manifest.entries().iter().zip(&content) {
            if let Some(previous) = bodies.insert(entry.content_hash, row.binary_data.as_slice()) {
                ensure!(
                    previous == row.binary_data.as_slice(),
                    "ambiguous CFE packed address"
                );
            }
        }
        verify_complete_cas_graph(root_hash, |hash| bodies.get(&hash).copied(), &mut cas_check)?;
        Ok(Self {
            manifest,
            profile,
            content,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_mssql_extensions::mssql_extension_stage::{
        ConfigInfoIdentity, generate_container_configinfo_manifest,
    };

    fn archive(profile: Profile) -> BTreeMap<String, Vec<u8>> {
        let identity = ConfigInfoIdentity {
            storage_format: profile.storage_format(),
            configuration_id: uuid::Uuid::from_u128(1),
            descriptor: Vec::new(),
        };
        let name = identity.configuration_id.to_string();
        let packed = crate::module_blob::deflate_raw(b"ordinary body").unwrap();
        let content = [ExtensionStageRow::new(name.clone(), packed.clone())];
        let manifest = crate::module_blob::deflate_raw(
            &generate_container_configinfo_manifest(&identity, &content).unwrap(),
        )
        .unwrap();
        BTreeMap::from([
            (name, packed),
            (CONFIGINFO_STORAGE_NAME.to_owned(), manifest),
        ])
    }

    #[test]
    fn cfe_requires_exact_packed_graph_and_names_on_both_profiles() {
        for profile in Profile::ALL {
            let rows = archive(profile);
            assert_eq!(Candidate::from_rows(rows.clone()).unwrap().profile, profile);
            let name = uuid::Uuid::from_u128(1).to_string();
            let mut bad = rows.clone();
            bad.remove(&name);
            assert!(Candidate::from_rows(bad).is_err());
            let mut bad = rows.clone();
            bad.insert(name, b"invalid".to_vec());
            assert!(Candidate::from_rows(bad).is_err());
            let mut bad = rows.clone();
            bad.insert("CONFIGINFO".to_owned(), vec![]);
            assert!(Candidate::from_rows(bad).is_err());
            let mut bad = rows;
            bad.insert("root".to_owned(), vec![]);
            assert!(Candidate::from_rows(bad).is_err());
        }
    }
}

fn source_version(profile: Profile) -> Version {
    match profile {
        Profile::V8327 => Version::V2_20,
        Profile::V851529 => Version::V2_21,
    }
}

fn materialize(
    backend: BundleBackend,
    root: CasHash,
    rows: Vec<CasStorageRow>,
) -> Result<StorageImage> {
    let (profile, label) = match backend {
        BundleBackend::File => ("storage:file-configcas", "file"),
        BundleBackend::Postgres => ("storage:postgres-configcas", "postgres"),
        BundleBackend::Mssql => ("storage:mssql-configcas", "mssql"),
    };
    let origin = StorageOrigin::new(
        StorageProfileId::parse(profile)?,
        StorageProvenance::new(&format!("{label}:configcas-root:{root}"))?,
    );
    Ok(resolve_cas_storage_image_with_origin(root, rows, origin)?)
}

fn stage_graph(rows: &[ExtensionStageRow]) -> Result<(CasHash, Vec<CasStorageRow>)> {
    let mut by_hash = BTreeMap::new();
    let mut root = None;
    for row in rows {
        let hash = CasHash::for_packed_bytes_checked(&row.binary_data, &mut cas_check)?;
        if row.logical_name == CONFIGINFO_STORAGE_NAME {
            ensure!(root.replace(hash).is_none(), "multiple staged manifests");
        }
        if let Some(prior) = by_hash.insert(hash, row.binary_data.as_slice()) {
            ensure!(
                prior == row.binary_data.as_slice(),
                "ambiguous packed stage address"
            );
        }
    }
    let mut owned = Vec::new();
    owned.try_reserve_exact(by_hash.len())?;
    for (hash, bytes) in by_hash {
        owned.push(CasStorageRow::new(hash, copy_bytes(bytes)?));
    }
    Ok((root.context("stage manifest absent")?, owned))
}

fn plan_named(
    captured: CapturedBundle,
    name: &str,
    candidate: Candidate,
    temporary: Option<&Path>,
) -> Result<BundleStagePlan> {
    let CapturedBundle { capture, base } = captured;
    ensure!(
        capture.profile == candidate.profile,
        "CFE and target storage profiles differ"
    );
    let names: Vec<_> = capture
        .members
        .iter()
        .map(|member| member.name.clone())
        .collect();
    ensure!(
        names.iter().any(|registered| registered == name),
        "named extension is missing: {name}"
    );
    let preflight = BundlePreflight::new(capture, names)?;
    let mut content = Some(candidate.content);
    let mut children = Vec::new();
    children.try_reserve_exact(preflight.members().len())?;
    for (member, _, active_manifest) in preflight.members() {
        let content_rows = if name == member.name {
            ensure!(
                candidate.manifest.identity() == active_manifest.identity(),
                "CFE identity differs from the registered extension"
            );
            content.take().context("duplicate registered extension")?
        } else {
            let mut rows = Vec::new();
            rows.try_reserve_exact(active_manifest.entries().len())?;
            let by_hash: BTreeMap<_, _> = member
                .active_rows
                .iter()
                .map(|row| (row.hash, &row.packed))
                .collect();
            for entry in active_manifest.entries() {
                let bytes = by_hash
                    .get(&entry.content_hash)
                    .context("missing active peer content")?;
                rows.push(ExtensionStageRow::new(
                    entry.logical_name.clone(),
                    copy_bytes(bytes)?,
                ));
            }
            rows
        };
        children.push(BundleChild {
            name: member.name.clone(),
            content_rows,
        });
    }
    let plan = preflight.finish(children)?;
    prove_nonstructural(&plan, base, temporary)?;
    Ok(plan)
}

fn prove_nonstructural(
    plan: &BundleStagePlan,
    base: BaseIndexProvider,
    temporary: Option<&Path>,
) -> Result<()> {
    for stage in plan.stages() {
        let member = plan
            .preimage()
            .members
            .iter()
            .find(|member| member.name == stage.name())
            .context("stage owner missing")?;
        let registry = ibcmd_mssql_extensions::registry::NativeRegistryEntry::from_fields(
            member.physical_id,
            member.name.clone(),
            member.order,
            member.purpose,
            member.scope,
            member.distributed,
            &member.zipped_info,
        )?;
        let active_root =
            ibcmd_mssql_extensions::registry::named_local_active_root(&[registry], &member.name)?
                .context("active extension image missing")?;
        let mut rows = Vec::new();
        rows.try_reserve_exact(member.active_rows.len())?;
        for row in &member.active_rows {
            rows.push(CasStorageRow::new(row.hash, copy_bytes(&row.packed)?));
        }
        let active = materialize(plan.preimage().backend, active_root, rows)?;
        let (root, rows) = stage_graph(stage.plan().rows())?;
        let proposed = materialize(plan.preimage().backend, root, rows)?;
        let version = source_version(plan.preimage().profile);
        with_private_payload(temporary, |scratch| {
            let old = scratch.join("active");
            let next = scratch.join("proposed");
            fs::create_dir(&old)?;
            fs::create_dir(&next)?;
            render_image(&active, &old, version, base.clone())?;
            render_image(&proposed, &next, version, base.clone())?;
            crate::mssql_extension_tree_load::require_nonstructural_compiled_source_transition(
                &old, &next,
            )
        })?;
    }
    Ok(())
}

#[derive(Serialize)]
pub(super) struct LoadReport {
    extension: String,
    source_version: String,
    changed: bool,
    staged_rows: usize,
    backup: Option<PathBuf>,
}

fn check_profile(
    common: &super::parse::Common,
    config: &crate::infobase::ConnectionConfig,
    profile: Profile,
) -> Result<()> {
    if let Some(platform) = common.platform {
        if platform.is_exact_build() {
            ensure!(
                Profile::from_build(platform.display()) == Some(profile),
                "requested build differs from the admitted CFE profile"
            );
        }
    }
    ensure!(
        !config.xml_version_given || config.legacy_source_version()? == source_version(profile),
        "requested XML dialect differs from the admitted extension profile"
    );
    Ok(())
}

fn resolve(common: &super::parse::Common) -> Result<crate::infobase::ConnectionConfig> {
    let server = common.db_server.as_deref().map(super::sql_server_name);
    let password_env = common.db_pwd_env.as_deref().unwrap_or("IBCMD_DB_PSW");
    resolve_connection(ConnectionRequest {
        settings: common.settings.as_deref(),
        native_config: common.native_config.as_deref(),
        format: None,
        platform: common.platform,
        source_version: common.source_version,
        db_path: common.db_path.as_deref(),
        dbms: common.dbms.as_deref(),
        db_server: server.as_deref(),
        db_name: common.db_name.as_deref(),
        db_user: common.db_user.as_deref(),
        db_pwd: common.db_pwd.as_deref(),
        db_pwd_env: password_env,
        need: PlatformNeed::Given,
    })
}

enum Target {
    File(PathBuf),
    Postgres(crate::sql::postgres::PgTarget),
    Mssql(SqlExec, String),
}

impl Target {
    fn open(
        common: &super::parse::Common,
        config: crate::infobase::ConnectionConfig,
    ) -> Result<Self> {
        if let Some(path) = config.file_infobase.as_ref() {
            return Ok(Self::File(path.clone()));
        }
        if let Some(target) = config.postgres()? {
            return Ok(Self::Postgres(target));
        }
        crate::infobase::ensure_mssql(&config.dbms)?;
        let sql = SqlExec::from_options(SqlOptions {
            sqlcmd: None,
            bcp: None,
            server: &config.db_server,
            user: config.db_user.as_deref(),
            password: config.db_pwd.as_deref(),
            password_env: common.db_pwd_env.as_deref().unwrap_or("IBCMD_DB_PSW"),
            trust_server_certificate: common.trust_server_certificate,
        })?;
        Ok(Self::Mssql(sql, config.db_name))
    }

    fn capture(&self, profile: Profile) -> Result<CapturedBundle> {
        match self {
            Self::File(path) => file::capture(path, profile),
            Self::Postgres(target) => sql::capture_postgres(target, profile),
            Self::Mssql(sql, database) => sql::capture_mssql(sql, database, profile),
        }
    }

    fn publish(
        &self,
        plan: &BundleStagePlan,
        verify: &mut dyn FnMut() -> Result<()>,
    ) -> Result<Option<PathBuf>> {
        match self {
            Self::File(path) => Ok(file::publish(path, plan, verify)?.map(|report| report.backup)),
            Self::Postgres(target) => {
                sql::publish_postgres(target, plan, verify)?;
                Ok(None)
            }
            Self::Mssql(sql, database) => {
                sql::publish_mssql(sql, database, plan, verify)?;
                Ok(None)
            }
        }
    }
}

pub(super) fn load(request: &LoadRequest) -> Result<LoadReport> {
    let common = &request.common;
    let name = common
        .extension
        .as_deref()
        .context("missing extension name")?;
    let mut source = SourceFile::open(Path::new(&request.path))?;
    let candidate = source.decode()?;
    let profile = candidate.profile;
    let config = resolve(common)?;
    check_profile(common, &config, profile)?;
    let target = Target::open(common, config)?;
    let plan = plan_named(
        target.capture(profile)?,
        name,
        candidate,
        common.temp.as_deref(),
    )?;
    let backup = target.publish(&plan, &mut || source.verify())?;
    Ok(LoadReport {
        extension: name.to_owned(),
        source_version: source_version(profile).as_str().to_owned(),
        changed: !plan.stages().is_empty(),
        staged_rows: plan.physical_rows().len(),
        backup,
    })
}
