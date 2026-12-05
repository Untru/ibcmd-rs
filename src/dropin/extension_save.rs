//! Read-only CFE save from one exact settled local CAS graph.
use crate::{
    infobase::{ConnectionRequest, PlatformNeed, resolve_connection},
    legacy_version::InfobaseConfigSourceVersion as Version,
    mssql_dump::config_save::write_rows_cfe_with_policy,
    source_oracle::{FileIdentity, file_identity, open_parent_guard},
    sql::{SqlExec, SqlOptions},
};
use anyhow::{Context, Result, ensure};
use ibcmd_cf::bootstrap::BootstrapPublicationCustody;
use ibcmd_core::storage::StorageBuildError;
use ibcmd_mssql_extensions::cas::{
    CasGraphError, CasHash, CasManifest, CasStorageRow, validate_content_bytes,
};
use ibcmd_schema::extension_registry::ExtensionCreationProfile as Profile;
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs::File,
    path::{Path, PathBuf},
};

pub(crate) struct ActiveArchive {
    pub(crate) rows: BTreeMap<String, Vec<u8>>,
    pub(crate) version: Version,
}

fn cas_check() -> Result<(), CasGraphError> {
    crate::cancel::check().map_err(|error| CasGraphError::Interrupted(error.to_string()))
}

/// The original manifest is the CFE's configinfo. Each logical element is
/// addressed by the actual packed digest; keep it exactly, without
/// regenerating or modifying the opaque descriptor.
pub(crate) fn archive_rows(
    root: CasHash,
    rows: impl IntoIterator<Item = CasStorageRow>,
    requested: Option<Version>,
) -> Result<ActiveArchive> {
    let mut by_hash = BTreeMap::new();
    for row in rows {
        crate::cancel::check()?;
        ensure!(
            by_hash.insert(row.hash, row.packed).is_none(),
            "duplicate CAS body in save graph"
        );
    }
    let packed_root = by_hash
        .remove(&root)
        .context("missing active CAS manifest")?;
    validate_content_bytes(root, &packed_root, &mut cas_check)?;
    let manifest = CasManifest::decode_for_admission(&packed_root, &mut cas_check)?;
    ensure!(
        !manifest.identity().configuration_id.is_nil(),
        "active extension manifest has no configuration identity"
    );
    let version = match Profile::from_storage_format(manifest.identity().storage_format)
        .context("unclassified active extension CAS storage profile")?
    {
        Profile::V8327 => Version::V2_20,
        Profile::V851529 => Version::V2_21,
    };
    ensure!(
        requested.is_none_or(|requested| requested == version),
        "requested source dialect does not match the admitted extension CAS storage profile"
    );
    let hashes = manifest.referenced_hashes();
    ensure!(
        !hashes.contains(&root) && by_hash.keys().copied().eq(hashes.iter().copied()),
        "incomplete or unexpected active CAS save graph"
    );
    for (&hash, packed) in &by_hash {
        validate_content_bytes(hash, packed, &mut cas_check)?;
    }
    // A shared CAS body may have multiple logical addresses in the CFE.
    // Move its allocation at the last reference, copying only when necessary.
    let mut uses = BTreeMap::<CasHash, usize>::new();
    for item in manifest.entries() {
        let count = uses.entry(item.content_hash).or_default();
        *count = count.checked_add(1).context("CAS alias count overflow")?;
    }
    let mut result = BTreeMap::from([("configinfo".to_string(), packed_root)]);
    for item in manifest.entries() {
        crate::cancel::check()?;
        let count = uses
            .get_mut(&item.content_hash)
            .context("missing CAS use count")?;
        *count = count.checked_sub(1).context("invalid CAS use count")?;
        let bytes = if *count == 0 {
            by_hash
                .remove(&item.content_hash)
                .context("missing CAS content")?
        } else {
            let source = by_hash
                .get(&item.content_hash)
                .context("missing aliased CAS content")?;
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
    ensure!(by_hash.is_empty(), "unconsumed CAS graph body");
    // The shared CFE writer preflights every complete raw-deflate stream
    // before opening the temporary output, then verifies all packed bytes.
    Ok(ActiveArchive {
        rows: result,
        version,
    })
}

#[derive(Serialize)]
pub(super) struct SaveReport {
    extension: String,
    output: PathBuf,
    source_version: String,
    elements: usize,
    packed_bytes: u64,
    bytes_written: u64,
}

fn absent(path: &Path) -> Result<()> {
    match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
        Ok(_) => anyhow::bail!("save output already exists: {}", path.display()),
    }
}

struct SaveCustody {
    requested_parent: PathBuf,
    canonical_parent: PathBuf,
    _parent_guard: File,
    parent_identity: FileIdentity,
    temporary_identity: Option<FileIdentity>,
}

/// Serialize a complete captured peer into the private worker directory using
/// the same verified CFE publication protocol as the public save command.
pub(super) fn write_worker_base(archive: ActiveArchive, path: &Path) -> Result<()> {
    let parent = path.parent().context("CFE worker base has no parent")?;
    let mut custody = SaveCustody::new(parent)?;
    let destination = custody
        .canonical_parent
        .join(path.file_name().context("CFE worker base name missing")?);
    custody.verify_parent()?;
    absent(&destination)?;
    write_rows_cfe_with_policy(
        archive.rows,
        &destination,
        &mut || {
            crate::cancel::check()
                .map_err(|error| StorageBuildError::Interrupted(error.to_string()))
        },
        &mut custody,
    )?;
    Ok(())
}

fn custody_error(error: anyhow::Error) -> StorageBuildError {
    StorageBuildError::Interrupted(format!("extension save output custody: {error:#}"))
}

impl SaveCustody {
    fn new(parent: &Path) -> Result<Self> {
        let canonical_parent = parent
            .canonicalize()
            .context("extension save destination parent must exist")?;
        ensure!(
            canonical_parent.is_dir(),
            "extension save parent is not a directory"
        );
        let parent_guard = open_parent_guard(&canonical_parent)?;
        let parent_identity = file_identity(&parent_guard)?;
        Ok(Self {
            requested_parent: parent.to_owned(),
            canonical_parent,
            _parent_guard: parent_guard,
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

    fn verify_temporary(&self, path: &Path, opened: Option<&File>) -> Result<()> {
        self.verify_parent()?;
        ensure!(
            path.parent() == Some(self.canonical_parent.as_path()),
            "temporary save outside bound parent"
        );
        ensure!(
            std::fs::symlink_metadata(path)?.file_type().is_file(),
            "temporary save is not an ordinary file"
        );
        let expected = self
            .temporary_identity
            .as_ref()
            .context("unbound temporary save")?;
        ensure!(
            &file_identity(&File::open(path)?)? == expected,
            "temporary save path identity changed"
        );
        if let Some(opened) = opened {
            ensure!(
                &file_identity(opened)? == expected,
                "reopened temporary save identity changed"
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
        self.verify_temporary(path, Some(file))
            .with_context(|| format!("unbound temporary save retained: {}", path.display()))
            .map_err(custody_error)
    }
    fn check_temporary(&self, path: &Path, opened: Option<&File>) -> Result<(), StorageBuildError> {
        self.verify_temporary(path, opened)
            .with_context(|| format!("temporary save custody failed: {}", path.display()))
            .map_err(custody_error)
    }
}

pub(super) fn save(request: &super::parse::SaveRequest) -> Result<SaveReport> {
    let common = &request.common;
    let name = common
        .extension
        .as_deref()
        .context("missing extension name")?;
    let output = std::path::absolute(PathBuf::from(&request.path))?;
    let parent = output
        .parent()
        .context("extension save destination has no parent")?;
    let mut custody = SaveCustody::new(parent)?;
    let destination = custody.canonical_parent.join(
        output
            .file_name()
            .context("extension save destination has no file name")?,
    );
    absent(&destination)?;
    let server = common.db_server.as_deref().map(super::sql_server_name);
    let password_env = common.db_pwd_env.as_deref().unwrap_or("IBCMD_DB_PSW");
    let config = resolve_connection(ConnectionRequest {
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
    })?;
    let requested = config
        .xml_version_given
        .then(|| config.legacy_source_version())
        .transpose()?;
    let archive = if let Some(path) = &config.file_infobase {
        crate::file_extension_export::capture_active_archive(path, name, requested)?
    } else if let Some(target) = config.postgres()? {
        super::postgres_extension_export::capture_active_archive(&target, name, requested)?
    } else {
        crate::infobase::ensure_mssql(&config.dbms)?;
        let sql = SqlExec::from_options(SqlOptions {
            sqlcmd: None,
            bcp: None,
            server: &config.db_server,
            user: config.db_user.as_deref(),
            password: config.db_pwd.as_deref(),
            password_env,
            trust_server_certificate: common.trust_server_certificate,
        })?;
        super::mssql_extension_bundle::capture_active_archive(
            &sql,
            &config.db_name,
            name,
            requested,
        )?
    };
    custody.verify_parent()?;
    absent(&destination)?;
    let report = write_rows_cfe_with_policy(
        archive.rows,
        &destination,
        &mut || {
            crate::cancel::check()
                .map_err(|error| StorageBuildError::Interrupted(error.to_string()))
        },
        &mut custody,
    )?;
    Ok(SaveReport {
        extension: name.to_owned(),
        output,
        source_version: archive.version.as_str().to_owned(),
        elements: report.elements,
        packed_bytes: report.packed_bytes,
        bytes_written: report.bytes_written,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
    use ibcmd_mssql_extensions::mssql_extension_stage::{
        ConfigInfoIdentity, ExtensionStageRow, generate_container_configinfo_manifest,
    };
    use std::{fs, io::Read};

    #[test]
    fn precommit_custody_refusal_never_publishes_or_deletes_unowned_path() {
        use std::cell::Cell;
        struct RejectAtCommit {
            inner: SaveCustody,
            checks: Cell<usize>,
            reject_at: usize,
        }
        impl BootstrapPublicationCustody for RejectAtCommit {
            fn check_parent(&self) -> Result<(), StorageBuildError> {
                self.inner.check_parent()
            }
            fn bind_temporary(
                &mut self,
                path: &Path,
                file: &File,
            ) -> Result<(), StorageBuildError> {
                self.inner.bind_temporary(path, file)
            }
            fn check_temporary(
                &self,
                path: &Path,
                opened: Option<&File>,
            ) -> Result<(), StorageBuildError> {
                let count = self.checks.get();
                self.checks.set(count + 1);
                self.inner.check_temporary(path, opened)?;
                // Check 0: before reopen, 1: reopened handle, 2: link commit.
                if count == self.reject_at {
                    return Err(StorageBuildError::Interrupted(
                        "changed output parent before commit".into(),
                    ));
                }
                Ok(())
            }
        }
        for (reject_at, published) in [(2, false), (3, true)] {
            let scratch = crate::test_scratch::TestScratch::new("cfe-save-custody");
            let destination = scratch.join("out.cfe");
            let parent = destination.parent().unwrap();
            let sentinel = scratch.join("unrelated");
            fs::write(&sentinel, b"keep").unwrap();
            let (root, rows, _) = graph(80327);
            let archive = archive_rows(root, rows, None).unwrap();
            let mut custody = RejectAtCommit {
                inner: SaveCustody::new(parent).unwrap(),
                checks: Cell::new(0),
                reject_at,
            };
            // Production also passes the canonical parent to the writer.
            let canonical = custody.inner.canonical_parent.join("out.cfe");
            let error =
                write_rows_cfe_with_policy(archive.rows, &canonical, &mut || Ok(()), &mut custody)
                    .unwrap_err();
            if published {
                assert!(matches!(
                    error.downcast_ref::<ibcmd_cf::bootstrap::BootstrapError>(),
                    Some(ibcmd_cf::bootstrap::BootstrapError::PublishedCleanup { .. })
                ));
                assert!(format!("{error:#}").contains("already published"));
                assert!(fs::metadata(&destination).unwrap().len() > 0);
                assert_eq!(fs::read_dir(parent).unwrap().count(), 3);
            } else {
                assert!(
                    format!("{error:#}").contains("changed output parent before commit"),
                    "{error:#}"
                );
                assert!(!destination.exists());
                assert_eq!(fs::read_dir(parent).unwrap().count(), 1);
            }
            assert_eq!(fs::read(&sentinel).unwrap(), b"keep");
        }
    }

    #[cfg(unix)]
    #[test]
    fn replaced_parent_and_temporary_are_not_re_adopted() {
        let scratch = crate::test_scratch::TestScratch::new("cfe-parent-replaced");
        let parent = scratch.join("parent");
        fs::create_dir(&parent).unwrap();
        let mut custody = SaveCustody::new(&parent).unwrap();
        let temp = parent.join("temporary");
        let file = File::create(&temp).unwrap();
        custody.bind_temporary(&temp, &file).unwrap();
        fs::rename(&parent, scratch.join("original")).unwrap();
        fs::create_dir(&parent).unwrap();
        fs::write(&temp, b"unrelated replacement").unwrap();
        assert!(custody.check_parent().is_err());
        assert!(custody.check_temporary(&temp, None).is_err());
        assert_eq!(fs::read(&temp).unwrap(), b"unrelated replacement");
        assert!(!parent.join("out.cfe").exists());
    }

    fn graph(format: u32) -> (CasHash, Vec<CasStorageRow>, BTreeMap<String, Vec<u8>>) {
        let root_id = uuid::Uuid::from_u128(1);
        let peer_id = uuid::Uuid::from_u128(2);
        let body = crate::module_blob::deflate_raw(b"synthetic complete body").unwrap();
        let identity = ConfigInfoIdentity {
            storage_format: format,
            configuration_id: root_id,
            descriptor: Vec::new(),
        };
        let contents =
            [root_id, peer_id].map(|id| ExtensionStageRow::new(id.to_string(), body.clone()));
        let packed = crate::module_blob::deflate_raw(
            &generate_container_configinfo_manifest(&identity, &contents).unwrap(),
        )
        .unwrap();
        let root = CasHash::for_packed_bytes(&packed);
        let content = CasHash::for_packed_bytes(&body);
        let expected = BTreeMap::from([
            ("configinfo".to_owned(), packed.clone()),
            (root_id.to_string(), body.clone()),
            (peer_id.to_string(), body.clone()),
        ]);
        (
            root,
            vec![
                CasStorageRow::new(root, packed),
                CasStorageRow::new(content, body),
            ],
            expected,
        )
    }

    #[test]
    fn complete_original_manifest_and_aliased_packed_bodies_on_both_profiles() {
        for (format, version) in [(80327, Version::V2_20), (80501, Version::V2_21)] {
            let (root, rows, expected) = graph(format);
            let captured = archive_rows(root, rows.clone(), Some(version)).unwrap();
            assert_eq!(captured.version, version);
            assert_eq!(captured.rows, expected);
            assert!(
                archive_rows(
                    root,
                    rows.clone(),
                    Some(if version == Version::V2_20 {
                        Version::V2_21
                    } else {
                        Version::V2_20
                    })
                )
                .is_err()
            );
            assert!(archive_rows(root, rows[..1].to_vec(), None).is_err());
            let mut duplicate = rows.clone();
            duplicate.push(rows[1].clone());
            assert!(archive_rows(root, duplicate, None).is_err());
            let mut corrupt = rows.clone();
            corrupt[1].packed.push(0);
            assert!(archive_rows(root, corrupt, None).is_err());
            let mut extra = rows.clone();
            extra.push(CasStorageRow::new(
                CasHash::for_packed_bytes(b"extra"),
                b"extra".to_vec(),
            ));
            assert!(archive_rows(root, extra, None).is_err());
        }
    }

    #[test]
    fn file_extension_save_publishes_exact_complete_packed_graph_and_keeps_database() {
        let scratch = crate::test_scratch::TestScratch::new("file-cfe-save");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/file-infobase/extensions-8327/applied.1CD.gz");
        let mut before = Vec::new();
        flate2::read::GzDecoder::new(fs::File::open(fixture).unwrap())
            .read_to_end(&mut before)
            .unwrap();
        let db = scratch.join("1Cv8.1CD");
        fs::write(&db, &before).unwrap();
        let parent = db.parent().unwrap();
        let expected = crate::file_extension_export::capture_active_archive(
            parent,
            "ТестРасширение",
            Some(Version::V2_20),
        )
        .unwrap();
        let destination = parent.join("saved.cfe");
        let args = [
            "config".into(),
            "save".into(),
            format!("--db-path={}", parent.display()).into(),
            "--db".into(),
            "--extension=ТестРасширение".into(),
            destination.clone().into_os_string(),
        ];
        let super::super::parse::Invocation::Save(request) =
            super::super::parse::parse_infobase(&args).unwrap()
        else {
            panic!("save route")
        };
        let report = save(&request).unwrap();
        let saved = fs::read(&destination).unwrap();
        let archive = ibcmd_cf::archive::decode_packed_archive_with_policy(
            std::io::Cursor::new(&saved),
            ResourceLimits::for_input_bytes(saved.len() as u64),
            StorageProfileId::parse("storage:test-cfe-save").unwrap(),
            ibcmd_core::source_policy::SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert!(crate::extension::is_extension(&archive));
        let actual = archive
            .entries()
            .iter()
            .map(|entry| (entry.name().to_owned(), entry.payload().to_vec()))
            .collect::<BTreeMap<_, _>>();
        assert_eq!(actual, expected.rows);
        assert_eq!(report.elements, actual.len());
        assert!(save(&request).is_err());
        assert_eq!(fs::read(&destination).unwrap(), saved);
        assert_eq!(fs::read(&db).unwrap(), before);
    }
}
