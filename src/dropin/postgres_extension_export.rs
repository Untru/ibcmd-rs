//! Named export of one settled local extension from a protected PG snapshot.
use super::{
    extension_bundle::{ExtensionBundleReport, write_bundle},
    extension_query::{
        pg_number, pg_text, postgres_inventory, require_pg_snapshot, with_pg_read_snapshot,
    },
    extension_update::{
        read_active_cas_graph,
        sql::{pg_cas, pg_settled, protect_pg},
    },
};
use crate::{
    file_extension_export::MissingExtension,
    infobase::{OutputDirectoryNotEmpty, export_commands::validate_unlinked_path},
    legacy_version::InfobaseConfigSourceVersion as Version,
    mssql_dump::{StorageImageSourceExportReport, extension::BaseIndexProvider},
    source_oracle::{FileIdentity, file_identity, open_parent_guard},
    sql::postgres::{PgClient, PgConnection, PgTarget, TransactionStatus},
};
use anyhow::{Context, Result, ensure};
use ibcmd_core::{
    artifact::StorageProfileId,
    storage::{StorageImage, StorageOrigin, StorageProvenance},
};
use ibcmd_mssql_extensions::{
    cas::{CasHash, resolve_cas_storage_image_with_origin},
    registry::{all_local_active_roots, named_local_active_root},
};
use ibcmd_xml::source_tree::rename_directory_new;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

fn dialect(format: u32, requested: Option<Version>) -> Result<Version> {
    use ibcmd_schema::extension_registry::ExtensionCreationProfile as Profile;
    let observed = match Profile::from_storage_format(format)
        .context("unclassified PostgreSQL extension CAS storage profile")?
    {
        Profile::V8327 => Version::V2_20,
        Profile::V851529 => Version::V2_21,
    };
    ensure!(
        requested.is_none_or(|version| version == observed),
        "requested source dialect does not match the admitted extension CAS storage profile"
    );
    Ok(observed)
}

struct Captured {
    image: StorageImage,
    base: BaseIndexProvider,
    version: Version,
}

fn storage_layout(connection: &mut PgConnection) -> Result<()> {
    use ibcmd_schema::extension_registry::SqlExtensionStorageLayout as S;
    let mut seen = BTreeSet::new();
    connection.query("SELECT c.relname::text,a.attnum,a.attname::text,n.nspname::text,t.typname::text,a.atttypmod,CASE WHEN a.attnotnull AND NOT a.attisdropped AND a.attgenerated='' AND a.attidentity='' THEN 1 ELSE 0 END FROM pg_catalog.pg_class c JOIN pg_catalog.pg_attribute a ON a.attrelid=c.oid JOIN pg_catalog.pg_type t ON t.oid=a.atttypid JOIN pg_catalog.pg_namespace n ON n.oid=t.typnamespace WHERE c.oid IN ('public.config'::regclass,'public.configsave'::regclass,'public.configcas'::regclass,'public.configcassave'::regclass,'public.params'::regclass) AND a.attnum>0", &mut |row| {
        ensure!(row.len() == 7, "invalid PostgreSQL extension multipart catalog");
        let table = pg_text(&row, 0)?;
        let ordinal = usize::try_from(pg_number(&row, 1)?)?;
        ensure!(matches!(table, "config"|"configsave"|"configcas"|"configcassave"|"params") && seen.insert((table.to_owned(), ordinal)), "unclassified PostgreSQL extension multipart catalog");
        let expected = ordinal.checked_sub(1).and_then(|index| S::POSTGRES_STORAGE_COLUMNS.get(index));
        ensure!(expected == Some(&(pg_text(&row, 2)?, pg_text(&row, 3)?, pg_text(&row, 4)?, pg_number(&row, 5)?)) && pg_number(&row, 6)? == 1, "unclassified PostgreSQL extension multipart column {table}/{ordinal}");
        Ok(())
    })?;
    ensure!(
        seen.len() == 5 * S::POSTGRES_STORAGE_COLUMNS.len(),
        "incomplete PostgreSQL extension multipart catalog"
    );
    Ok(())
}

fn capture(
    connection: &mut PgConnection,
    name: &str,
    requested: Option<Version>,
) -> Result<Captured> {
    protect_pg(connection, false)?;
    storage_layout(connection)?;
    pg_settled(connection)?;
    let inventory = postgres_inventory(connection)?;
    let root =
        named_local_active_root(&inventory, name)?.ok_or_else(|| MissingExtension(name.into()))?;
    let (image, version) = active_image(connection, root, requested)?;
    let base = crate::mssql_dump::postgres_extension_base_provider(connection)?;
    crate::cancel::check()?;
    Ok(Captured {
        image,
        base,
        version,
    })
}

fn active_image(
    connection: &mut PgConnection,
    root: CasHash,
    requested: Option<Version>,
) -> Result<(StorageImage, Version)> {
    let (format, rows) = read_active_cas_graph(root, |hash| {
        require_pg_snapshot(connection)?;
        let parts = pg_cas(connection, hash)?;
        require_pg_snapshot(connection)?;
        Ok(parts)
    })?;
    let version = dialect(format, requested)?;
    let origin = StorageOrigin::new(
        StorageProfileId::parse("storage:postgres-configcas")?,
        StorageProvenance::new(&format!("postgres:configcas-root:{root}"))?,
    );
    let image = resolve_cas_storage_image_with_origin(root, rows, origin)?;
    crate::cancel::check()?;
    Ok((image, version))
}

/// Read and render each registered peer under one protected PostgreSQL
/// generation. The sink only stages output: this function returns success
/// after the transaction owner confirms COMMIT, not after the last image.
fn read_all<S>(
    target: &PgTarget,
    requested: Option<Version>,
    sink: &mut S,
    register: impl FnOnce(&mut S, &[(String, CasHash)]) -> Result<()>,
    mut write: impl FnMut(&mut S, &str, &StorageImage, Version, BaseIndexProvider) -> Result<()>,
) -> Result<()> {
    with_pg_read_snapshot(target, |connection| {
        protect_pg(connection, false)?;
        require_pg_snapshot(connection)?;
        storage_layout(connection)?;
        require_pg_snapshot(connection)?;
        pg_settled(connection)?;
        require_pg_snapshot(connection)?;
        let inventory = postgres_inventory(connection)?;
        let roots = all_local_active_roots(&inventory)?;
        // Authorize the whole exact directory census before the first image
        // can be written. An empty inventory is a complete empty bundle.
        register(sink, &roots)?;
        if roots.is_empty() {
            return Ok(());
        }
        let base = crate::mssql_dump::postgres_extension_base_provider(connection)?;
        require_pg_snapshot(connection)?;
        for (name, root) in roots {
            crate::cancel::check()?;
            let (image, version) = active_image(connection, root, requested)
                .with_context(|| format!("failed to read extension {name:?}"))?;
            write(sink, &name, &image, version, base.clone())
                .with_context(|| format!("failed to write extension {name:?}"))?;
            require_pg_snapshot(connection)?;
        }
        crate::cancel::check()?;
        Ok(())
    })
}

pub(crate) fn export_all(
    target: &PgTarget,
    output: &Path,
    requested: Option<Version>,
) -> Result<ExtensionBundleReport> {
    write_bundle(output, |writer| {
        read_all(
            target,
            requested,
            writer,
            |writer, roots| writer.register_names(roots.iter().map(|(name, _)| name.as_str())),
            |writer, name, image, version, base| writer.write_image(name, image, version, base),
        )
    })
}

#[cfg(test)]
pub(super) fn read_bundle_for_wire_test(
    target: &PgTarget,
    requested: Option<Version>,
    registered: &mut Vec<String>,
    images: &mut Vec<(String, Version, usize)>,
) -> Result<()> {
    read_all(
        target,
        requested,
        &mut (registered, images),
        |sink, roots| {
            sink.0.extend(roots.iter().map(|(name, _)| name.clone()));
            Ok(())
        },
        |sink, name, image, version, _| {
            sink.1
                .push((name.to_owned(), version, image.entries().len()));
            Ok(())
        },
    )
}

fn snapshot(target: &PgTarget, name: &str, requested: Option<Version>) -> Result<Captured> {
    PgClient::new(target.clone()).with_session(|connection| {
        let tags = connection.query_with_tags(
            "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY",
            &mut |_| Ok(()),
        )?;
        ensure!(
            tags == ["BEGIN"]
                && connection.transaction_status() == Some(TransactionStatus::InTransaction),
            "PostgreSQL did not enter the named extension snapshot"
        );
        let result = capture(connection, name, requested);
        match result {
            Ok(captured) => {
                ensure!(
                    connection.transaction_status() == Some(TransactionStatus::InTransaction),
                    "PostgreSQL lost its named extension snapshot"
                );
                let tags = connection.query_with_tags("COMMIT", &mut |_| Ok(()))?;
                ensure!(
                    tags == ["COMMIT"]
                        && connection.transaction_status() == Some(TransactionStatus::Idle),
                    "PostgreSQL did not confirm the extension read transaction"
                );
                Ok(captured)
            }
            Err(error) => {
                let rolled_back = connection.query_with_tags("ROLLBACK", &mut |_| Ok(()));
                if rolled_back.is_ok_and(|tags| tags == ["ROLLBACK"])
                    && connection.transaction_status() == Some(TransactionStatus::Idle)
                {
                    Err(error)
                } else {
                    Err(error
                        .context("PostgreSQL extension snapshot rollback could not be confirmed"))
                }
            }
        }
    })
}

#[cfg(test)]
pub(super) fn read_snapshot_for_wire_test(
    target: &PgTarget,
    name: &str,
    requested: Option<Version>,
) -> Result<(Version, usize)> {
    let captured = snapshot(target, name, requested)?;
    Ok((captured.version, captured.image.entries().len()))
}

/// Only an absent destination or an identified empty ordinary directory may
/// be replaced. A later path collision is handled by the exclusive rename.
fn destination(path: &Path) -> Result<Option<FileIdentity>> {
    validate_unlinked_path(path)?;
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
        Ok(metadata) => {
            ensure!(
                metadata.is_dir(),
                "extension export destination is not a directory: {}",
                path.display()
            );
            if fs::read_dir(path)?.next().transpose()?.is_some() {
                return Err(OutputDirectoryNotEmpty(path.to_owned()).into());
            }
            Ok(Some(file_identity(&open_parent_guard(path)?)?))
        }
    }
}

struct Stage {
    path: PathBuf,
    identity: FileIdentity,
    payload_identity: Option<FileIdentity>,
    // If a changed destination was moved into the stage and restoring it
    // is blocked by another writer, preserve it instead of recursive cleanup.
    preserve: bool,
}

fn directory_identity(path: &Path) -> Result<FileIdentity> {
    validate_unlinked_path(path)?;
    ensure!(
        fs::symlink_metadata(path)?.is_dir(),
        "extension export staging path is not a directory: {}",
        path.display()
    );
    file_identity(&open_parent_guard(path)?)
}

impl Stage {
    fn require_owned(&self) -> Result<()> {
        ensure!(
            directory_identity(&self.path)? == self.identity,
            "extension export staging identity changed"
        );
        Ok(())
    }

    fn require_payload(&self, payload: &Path, identity: &FileIdentity) -> Result<()> {
        self.require_owned()?;
        ensure!(
            payload.parent() == Some(self.path.as_path()),
            "extension export payload left its owned stage"
        );
        ensure!(
            &directory_identity(payload)? == identity,
            "extension export completed payload identity changed"
        );
        Ok(())
    }

    fn create_payload(&mut self) -> Result<(PathBuf, FileIdentity)> {
        self.require_owned()?;
        let payload = self.path.join("payload");
        fs::create_dir(&payload)?;
        let identity = match directory_identity(&payload) {
            Ok(identity) => identity,
            Err(error) => {
                if self.require_owned().is_ok() {
                    let _ = fs::remove_dir(&payload);
                }
                return Err(error);
            }
        };
        self.payload_identity = Some(identity.clone());
        self.require_payload(&payload, &identity)?;
        Ok((payload, identity))
    }

    /// Never clean a foreign replacement payload or an unexpected sibling.
    fn cleanup_owned(&self) -> Result<()> {
        self.require_owned()?;
        for entry in fs::read_dir(&self.path)? {
            let entry = entry?;
            ensure!(
                entry.file_name() == "payload",
                "unexpected entry in extension export staging directory"
            );
            let identity = self
                .payload_identity
                .as_ref()
                .context("unknown extension export payload ownership")?;
            self.require_payload(&entry.path(), identity)?;
        }
        Ok(())
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if !self.preserve && self.cleanup_owned().is_ok() {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

/// Bind the actual directory moved to the backup path, or revalidate that
/// bound identity before any rename or cleanup. A link, replacement or
/// missing witness is never eligible for restoration into the output path.
fn bind_saved_backup(
    stage: &Stage,
    backup: &Path,
    expected: &FileIdentity,
) -> Result<FileIdentity> {
    (|| {
        stage.require_owned()?;
        ensure!(
            backup.parent() == Some(stage.path.as_path()),
            "backup left its owned stage"
        );
        let actual = directory_identity(backup)?;
        ensure!(
            &actual == expected,
            "original destination backup identity changed"
        );
        Ok(actual)
    })()
    .with_context(|| {
        format!(
            "original destination restoration or cleanup blocked; backup preserved at {}",
            backup.display()
        )
    })
}

fn restore_saved_backup(
    stage: &mut Stage,
    backup: &Path,
    output: &Path,
    saved: &FileIdentity,
) -> Result<()> {
    stage.preserve = true;
    bind_saved_backup(stage, backup, saved)?;
    rename_directory_new(backup, output).with_context(|| {
        format!(
            "original destination restoration blocked; backup preserved at {}",
            backup.display()
        )
    })?;
    stage.preserve = false;
    Ok(())
}

fn publish(
    stage: &mut Stage,
    payload: &Path,
    payload_identity: &FileIdentity,
    output: &Path,
    expected: Option<FileIdentity>,
) -> Result<()> {
    ensure!(
        destination(output)? == expected,
        "extension export destination changed during export"
    );
    stage.require_payload(payload, payload_identity)?;
    let backup = stage.path.join("previous-empty-output");
    let saved = if let Some(expected) = expected.as_ref() {
        // Move exactly the old directory, then verify its identity and
        // emptiness. Never recursively delete a replaced destination.
        rename_directory_new(output, &backup)?;
        stage.preserve = true;
        // Establish the physical preimage before trying its emptiness. An
        // unbound/link/replaced backup stays at the blocked path even when
        // checking destination() raises an error.
        let saved = bind_saved_backup(stage, &backup, expected)?;
        let verified = destination(&backup).and_then(|actual| {
            ensure!(
                actual.as_ref() == Some(&saved),
                "extension export destination changed before publication"
            );
            Ok(())
        });
        if let Err(error) = verified {
            restore_saved_backup(stage, &backup, output, &saved)?;
            return Err(error);
        }
        Some(saved)
    } else {
        None
    };
    let publication = (|| -> Result<()> {
        if let Some(saved) = saved.as_ref() {
            bind_saved_backup(stage, &backup, saved)?;
            ensure!(
                destination(&backup)?.as_ref() == Some(saved),
                "extension export saved destination changed before publication"
            );
        }
        stage.require_payload(payload, payload_identity)?;
        Ok(rename_directory_new(payload, output)?)
    })();
    if let Err(error) = publication {
        if let Some(saved) = saved.as_ref() {
            restore_saved_backup(stage, &backup, output, saved)?;
        }
        return Err(error);
    }
    if let Some(saved) = saved.as_ref() {
        // A concurrent open handle might have added contents while it was
        // moved. Preserve that directory if it cannot be removed empty.
        bind_saved_backup(stage, &backup, saved)?;
        fs::remove_dir(&backup)
            .with_context(|| format!("original destination preserved at {}", backup.display()))?;
        stage.preserve = false;
    }
    Ok(())
}

/// Only directories actually created by this publication may be collected.
/// A concurrent addition or identity replacement is preserved.
struct NewParents {
    paths: Vec<(PathBuf, FileIdentity)>,
    keep: bool,
}

impl NewParents {
    fn create(nearest: &Path, nearest_identity: &FileIdentity, parent: &Path) -> Result<Self> {
        let mut created = Self {
            paths: Vec::new(),
            keep: false,
        };
        let mut path = nearest.to_owned();
        for component in parent.strip_prefix(nearest)?.components() {
            let std::path::Component::Normal(component) = component else {
                anyhow::bail!("unclassified extension output parent component");
            };
            ensure!(
                &directory_identity(nearest)? == nearest_identity,
                "extension output ancestor changed while creating parents"
            );
            created.require_owned()?;
            created.paths.try_reserve(1)?;
            path.push(component);
            fs::create_dir(&path)?;
            let identity = directory_identity(&path)?;
            created.paths.push((path.clone(), identity));
        }
        Ok(created)
    }

    fn require_owned(&self) -> Result<()> {
        for (path, identity) in &self.paths {
            ensure!(
                &directory_identity(path)? == identity,
                "extension output parent identity changed"
            );
        }
        Ok(())
    }
}

impl Drop for NewParents {
    fn drop(&mut self) {
        if !self.keep {
            for (path, identity) in self.paths.iter().rev() {
                if directory_identity(path).is_ok_and(|actual| &actual == identity) {
                    let _ = fs::remove_dir(path);
                }
            }
        }
    }
}

pub(super) fn atomic_output<P, T>(
    output: &Path,
    prepare: impl FnOnce() -> Result<P>,
    render: impl FnOnce(P, &Path) -> Result<T>,
) -> Result<T> {
    let expected = destination(output)?;
    let parent = output
        .parent()
        .context("extension export destination has no parent")?;
    let nearest = parent
        .ancestors()
        .find(|path| path.exists())
        .context("extension output has no existing ancestor")?;
    let nearest_guard = open_parent_guard(nearest)?;
    let nearest_identity = file_identity(&nearest_guard)?;
    let prepared = prepare()?;
    ensure!(
        destination(output)? == expected,
        "extension export destination changed while reading database"
    );
    ensure!(
        file_identity(&open_parent_guard(nearest)?)? == nearest_identity,
        "extension export output ancestor identity changed"
    );
    // Build the private payload next to the closest existing ancestor. This
    // avoids creating output parent directories before a late database/codec
    // failure has been ruled out.
    let stage_path =
        crate::mssql_extension_export::prepare_atomic_staging_root(&nearest.join("bundle-output"))?;
    let identity = match open_parent_guard(&stage_path).and_then(|file| file_identity(&file)) {
        Ok(identity) => identity,
        Err(error) => {
            // The newly created directory is still empty. Do not recursively
            // remove an unknown identity if acquiring the witness failed.
            let _ = fs::remove_dir(&stage_path);
            return Err(error);
        }
    };
    let mut stage = Stage {
        identity,
        path: stage_path,
        payload_identity: None,
        preserve: false,
    };
    stage.require_owned()?;
    let (payload, payload_identity) = stage.create_payload()?;
    // On Windows these handles also deny directory replacement during the
    // renderer. Revalidate path identities on all platforms on completion.
    let stage_guard = open_parent_guard(&stage.path)?;
    let payload_guard = open_parent_guard(&payload)?;
    stage.require_payload(&payload, &payload_identity)?;
    let result = match render(prepared, &payload) {
        Ok(result) => result,
        Err(error)
            if error
                .downcast_ref::<super::extension_bundle::UnboundBundleTree>()
                .is_some() =>
        {
            stage.preserve = true;
            return Err(error.context(format!(
                "extension output stage preserved at {}",
                stage.path.display()
            )));
        }
        Err(error) => return Err(error),
    };
    stage.require_payload(&payload, &payload_identity)?;
    crate::cancel::check()?;
    drop(payload_guard);
    validate_unlinked_path(output)?;
    ensure!(
        file_identity(&open_parent_guard(nearest)?)? == nearest_identity,
        "extension export output ancestor identity changed"
    );
    let mut parents = NewParents::create(nearest, &nearest_identity, parent)?;
    let parent_guard = open_parent_guard(parent)?;
    let parent_identity = file_identity(&parent_guard)?;
    parents.require_owned()?;
    validate_unlinked_path(output)?;
    ensure!(
        &parent_identity
            == parents
                .paths
                .last()
                .map(|(_, id)| id)
                .unwrap_or(&nearest_identity)
            && file_identity(&open_parent_guard(parent)?)? == parent_identity,
        "extension export output parent identity changed"
    );
    publish(&mut stage, &payload, &payload_identity, output, expected)?;
    parents.keep = true;
    drop(parent_guard);
    drop(stage_guard);
    Ok(result)
}

pub(crate) fn export(
    target: &PgTarget,
    name: &str,
    output: &Path,
    requested: Option<Version>,
) -> Result<(StorageImageSourceExportReport, Version)> {
    let (mut report, version) = atomic_output(
        output,
        || snapshot(target, name, requested),
        |captured, payload| {
            let report = super::extension_bundle::render_image(
                &captured.image,
                payload,
                captured.version,
                captured.base,
            )?;
            Ok((report, captured.version))
        },
    )?;
    report.output_dir = output.to_owned();
    Ok((report, version))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dropin::extension_update::CasPart;
    use ibcmd_mssql_extensions::cas::CasHash;
    use std::collections::BTreeMap;

    fn graph(format: u32) -> (CasHash, BTreeMap<CasHash, Vec<CasPart>>) {
        let body = crate::module_blob::deflate_raw(b"clean-room payload").unwrap();
        let hash = CasHash::for_packed_bytes(&body);
        let id = "00000000-0000-0000-0000-000000000001";
        let manifest = format!(
            "{{0,{{216,0,{{{format},0}}}}}},\r\n{{2,{id},}},\r\n{{1,\"{id}\",{}}}",
            crate::module_blob::encode_base64(hash.as_bytes())
        );
        let packed = crate::module_blob::deflate_raw(manifest.as_bytes()).unwrap();
        let root = CasHash::for_packed_bytes(&packed);
        let parts = |hash: CasHash, bytes: Vec<u8>| {
            let size = bytes.len() as u64;
            bytes
                .chunks(bytes.len().div_ceil(2))
                .enumerate()
                .map(|(part, bytes)| CasPart {
                    name: hash.to_hex(),
                    part: part as u32,
                    size,
                    attributes: 0,
                    bytes: bytes.to_vec(),
                })
                .collect::<Vec<_>>()
        };
        (
            root,
            BTreeMap::from([(root, parts(root, packed)), (hash, parts(hash, body))]),
        )
    }

    #[test]
    fn postgres_named_extension_reads_only_complete_reachable_parts_and_observed_dialect() {
        for (format, version) in [(80_327, Version::V2_20), (80_501, Version::V2_21)] {
            let (root, mut parts) = graph(format);
            let (actual, rows) =
                read_active_cas_graph(root, |hash| Ok(parts.remove(&hash).unwrap())).unwrap();
            assert_eq!(actual, format);
            assert_eq!(dialect(actual, None).unwrap(), version);
            assert_eq!(dialect(actual, Some(version)).unwrap(), version);
            assert!(parts.is_empty());
            let origin = StorageOrigin::new(
                StorageProfileId::parse("storage:postgres-configcas").unwrap(),
                StorageProvenance::new("fixture:pg-named-extension").unwrap(),
            );
            assert!(resolve_cas_storage_image_with_origin(root, rows, origin).is_ok());
        }
        assert!(dialect(80_327, Some(Version::V2_21)).is_err());
        assert!(dialect(80_324, None).is_err());
        let (root, parts) = graph(80_327);
        for case in 0..5 {
            let mut altered = parts.clone();
            let content = *altered.keys().find(|hash| **hash != root).unwrap();
            let body = altered.get_mut(&content).unwrap();
            match case {
                0 => {
                    body.pop();
                }
                1 => body[0].attributes = 1,
                2 => body[1].part = 0,
                3 => body[0].size += 1,
                _ => body[0].bytes[0] ^= 1,
            }
            assert!(
                read_active_cas_graph(root, |hash| Ok(altered.remove(&hash).unwrap())).is_err(),
                "corrupt part case {case}"
            );
        }
        let (root, mut parts) = graph(80_327);
        assert!(
            read_active_cas_graph(root, |hash| Ok(if hash == root {
                parts.remove(&hash).unwrap()
            } else {
                Vec::new()
            }))
            .is_err()
        );
        // A valid digest and exact multipart framing alone cannot admit an
        // invalid manifest or corrupt compressed body.
        let packed = b"not a deflate manifest".to_vec();
        let invalid = CasHash::for_packed_bytes(&packed);
        assert!(
            read_active_cas_graph(invalid, |_| Ok(vec![CasPart {
                name: invalid.to_hex(),
                part: 0,
                size: packed.len() as u64,
                attributes: 0,
                bytes: packed.clone()
            }]))
            .is_err()
        );
    }

    fn stage(root: &Path) -> Stage {
        let path = root.join("stage");
        fs::create_dir(&path).unwrap();
        Stage {
            identity: file_identity(&open_parent_guard(&path).unwrap()).unwrap(),
            path,
            payload_identity: None,
            preserve: false,
        }
    }

    #[test]
    fn postgres_named_extension_publishes_complete_tree_and_preserves_destination_conflicts() {
        for existing in [false, true] {
            let scratch = crate::test_scratch::TestScratch::new("pg-named-extension-publish");
            let output = scratch.join("out");
            if existing {
                fs::create_dir(&output).unwrap();
            }
            let expected = destination(&output).unwrap();
            let mut stage = stage(scratch.as_ref());
            let (payload, payload_identity) = stage.create_payload().unwrap();
            fs::write(payload.join("complete"), b"tree").unwrap();
            publish(&mut stage, &payload, &payload_identity, &output, expected).unwrap();
            assert_eq!(fs::read(output.join("complete")).unwrap(), b"tree");
        }
        for existing in [false, true] {
            let scratch = crate::test_scratch::TestScratch::new("pg-named-extension-collision");
            let output = scratch.join("out");
            if existing {
                fs::create_dir(&output).unwrap();
            }
            let expected = destination(&output).unwrap();
            if !existing {
                fs::create_dir(&output).unwrap();
            }
            fs::write(output.join("sentinel"), b"untouched").unwrap();
            let mut stage = stage(scratch.as_ref());
            let (payload, payload_identity) = stage.create_payload().unwrap();
            fs::write(payload.join("complete"), b"tree").unwrap();
            assert!(publish(&mut stage, &payload, &payload_identity, &output, expected).is_err());
            assert_eq!(fs::read(output.join("sentinel")).unwrap(), b"untouched");
            assert!(!output.join("complete").exists());
        }
    }

    #[test]
    fn postgres_named_extension_refuses_replaced_stage_and_payload_without_cleaning_foreign_tree() {
        for replace_stage in [false, true] {
            let scratch = crate::test_scratch::TestScratch::new("pg-named-extension-drifted-stage");
            let output = scratch.join("out");
            fs::create_dir(&output).unwrap();
            let expected = destination(&output).unwrap();
            let mut stage = stage(scratch.as_ref());
            let (payload, payload_identity) = stage.create_payload().unwrap();
            fs::write(payload.join("own"), b"owned").unwrap();
            let original = if replace_stage {
                stage.path.clone()
            } else {
                payload.clone()
            };
            fs::rename(&original, scratch.join("detached")).unwrap();
            fs::create_dir(&original).unwrap();
            if replace_stage {
                fs::create_dir(&payload).unwrap();
            }
            let sentinel = payload.join("foreign");
            fs::write(&sentinel, b"do not delete").unwrap();
            assert!(
                publish(
                    &mut stage,
                    &payload,
                    &payload_identity,
                    &output,
                    expected.clone()
                )
                .is_err()
            );
            assert_eq!(destination(&output).unwrap(), expected);
            drop(stage);
            assert_eq!(fs::read(sentinel).unwrap(), b"do not delete");
        }
    }

    #[test]
    fn postgres_named_extension_restores_only_exact_saved_backup_identity() {
        for replace in [false, true] {
            let scratch = crate::test_scratch::TestScratch::new("pg-named-extension-backup");
            let output = scratch.join("out");
            fs::create_dir(&output).unwrap();
            let saved = destination(&output).unwrap().unwrap();
            let mut stage = stage(scratch.as_ref());
            let backup = stage.path.join("previous-empty-output");
            rename_directory_new(&output, &backup).unwrap();
            stage.preserve = true;
            let captured = bind_saved_backup(&stage, &backup, &saved).unwrap();
            if replace {
                fs::rename(&backup, scratch.join("detached")).unwrap();
                fs::create_dir(&backup).unwrap();
                assert!(bind_saved_backup(&stage, &backup, &saved).is_err());
            }
            // A newly added file must not be discarded, even if the saved
            // directory is no longer empty when publication is abandoned.
            fs::write(backup.join("sentinel"), b"preserve").unwrap();
            let restored = restore_saved_backup(&mut stage, &backup, &output, &captured);
            if replace {
                assert!(
                    restored
                        .unwrap_err()
                        .to_string()
                        .contains(&backup.display().to_string())
                );
                assert!(!output.exists());
                assert!(stage.preserve);
                drop(stage);
                assert_eq!(fs::read(backup.join("sentinel")).unwrap(), b"preserve");
            } else {
                restored.unwrap();
                assert!(!stage.preserve);
                assert!(!backup.exists());
                assert_eq!(directory_identity(&output).unwrap(), saved);
                assert_eq!(fs::read(output.join("sentinel")).unwrap(), b"preserve");
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn postgres_named_extension_does_not_restore_a_linked_backup() {
        let scratch = crate::test_scratch::TestScratch::new("pg-named-extension-linked-backup");
        let output = scratch.join("out");
        fs::create_dir(&output).unwrap();
        let saved = destination(&output).unwrap().unwrap();
        let foreign = scratch.join("foreign");
        fs::create_dir(&foreign).unwrap();
        fs::write(foreign.join("sentinel"), b"untouched").unwrap();
        let mut stage = stage(scratch.as_ref());
        let backup = stage.path.join("previous-empty-output");
        rename_directory_new(&output, &backup).unwrap();
        stage.preserve = true;
        let captured = bind_saved_backup(&stage, &backup, &saved).unwrap();
        fs::rename(&backup, scratch.join("detached")).unwrap();
        std::os::unix::fs::symlink(&foreign, &backup).unwrap();
        assert!(bind_saved_backup(&stage, &backup, &saved).is_err());
        assert!(restore_saved_backup(&mut stage, &backup, &output, &captured).is_err());
        assert!(!output.exists());
        assert!(stage.preserve);
        drop(stage);
        assert!(
            fs::symlink_metadata(&backup)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read(foreign.join("sentinel")).unwrap(), b"untouched");
    }

    #[cfg(unix)]
    #[test]
    fn postgres_named_extension_refuses_linked_stage_payload_and_destination() {
        let scratch = crate::test_scratch::TestScratch::new("pg-named-extension-linked-stage");
        let output = scratch.join("out");
        let foreign = scratch.join("foreign");
        fs::create_dir(&foreign).unwrap();
        fs::write(foreign.join("sentinel"), b"untouched").unwrap();
        std::os::unix::fs::symlink(&foreign, &output).unwrap();
        assert!(destination(&output).is_err());
        fs::remove_file(&output).unwrap();
        let mut stage = stage(scratch.as_ref());
        let (payload, payload_identity) = stage.create_payload().unwrap();
        fs::remove_dir(&payload).unwrap();
        std::os::unix::fs::symlink(&foreign, &payload).unwrap();
        assert!(publish(&mut stage, &payload, &payload_identity, &output, None).is_err());
        assert!(!output.exists());
        drop(stage);
        assert_eq!(fs::read(foreign.join("sentinel")).unwrap(), b"untouched");
        assert!(
            fs::symlink_metadata(&payload)
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }
}
