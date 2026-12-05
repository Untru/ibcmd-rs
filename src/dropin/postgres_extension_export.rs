//! Named export of one settled local extension from a protected PG snapshot.
use super::{
    extension_bundle::{ExtensionBundleReport, write_bundle},
    extension_output::atomic_output,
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
    legacy_version::InfobaseConfigSourceVersion as Version,
    mssql_dump::{StorageImageSourceExportReport, extension::BaseIndexProvider},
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
use std::{collections::BTreeSet, path::Path};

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

pub(super) fn storage_layout(connection: &mut PgConnection) -> Result<()> {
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

pub(super) fn capture_active_archive(
    target: &PgTarget,
    name: &str,
    requested: Option<Version>,
) -> Result<super::extension_save::ActiveArchive> {
    with_pg_read_snapshot(target, |connection| {
        protect_pg(connection, false)?;
        require_pg_snapshot(connection)?;
        storage_layout(connection)?;
        require_pg_snapshot(connection)?;
        pg_settled(connection)?;
        require_pg_snapshot(connection)?;
        let inventory = postgres_inventory(connection)?;
        let root = named_local_active_root(&inventory, name)?
            .ok_or_else(|| MissingExtension(name.into()))?;
        let (_, rows) = read_active_cas_graph(root, |hash| {
            require_pg_snapshot(connection)?;
            let parts = pg_cas(connection, hash)?;
            require_pg_snapshot(connection)?;
            Ok(parts)
        })?;
        super::extension_save::archive_rows(root, rows, requested)
    })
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
}
