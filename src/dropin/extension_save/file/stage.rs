//! Complete, single-namespace File stages for named 8.5 XML export only.

use super::{ActiveArchive, FileSchemas, Version, read_file_archive_for, registry_entries};
use crate::mssql_dump::cas::{CasHash, CasManifest};
use anyhow::{Context, Result, ensure};
use ibcmd_core::storage::{MAX_STORAGE_ENTRIES, MAX_STORAGE_IMAGE_RETAINED_BYTES};
use ibcmd_filedb::{ConfigRow, FileDb};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub(super) fn capture(
    db: &mut FileDb,
    name: &str,
    requested: Option<Version>,
    version: Version,
    schemas: &FileSchemas,
) -> Result<ActiveArchive> {
    ensure!(
        requested.is_none_or(|v| v == version)
            && !schemas.extension
            && db.rows("_EXTENSIONSINFONGS")?.is_empty()
            && db.config_headers("CONFIGSAVE")?.is_empty(),
        "unclassified File extension preparation"
    );
    let entries = registry_entries(db)?;
    let [selected] = entries.as_slice() else {
        anyhow::bail!("expected one local File stage owner")
    };
    ensure!(selected.name() == name, "File stage owner mismatch");
    let (id, digest) = selected.file_stage_address()?;
    let prefix = format!(
        "{}__",
        crate::mssql_extension_stage::extension_namespace_prefix(id)
    );
    let headers = db.config_headers("CONFIGCAS")?;
    let active_id = if let Some(digest) = digest {
        // A restage retains a complete active graph. Validate it separately,
        // without supplying any of its rows to the prepared manifest.
        let root = super::super::cas_digest(digest)?;
        let active =
            read_file_archive_for(db, &headers, root, Some(version), version == Version::V2_22)?;
        let info = active
            .rows
            .get("configinfo")
            .context("missing active configinfo")?;
        let manifest = CasManifest::decode_source(info)?;
        ensure!(
            headers.len() == manifest.referenced_hashes().len() + 1,
            "unexpected active File stage content"
        );
        Some(manifest.identity().configuration_id)
    } else {
        ensure!(headers.is_empty(), "unbound active File stage content");
        None
    };
    let rows = db.config_rows_bounded(
        "CONFIGCASSAVE",
        MAX_STORAGE_IMAGE_RETAINED_BYTES as u64,
        MAX_STORAGE_ENTRIES,
    )?;
    complete_stage(rows, &prefix, version, active_id)
}

fn complete_stage(
    physical: Vec<ConfigRow>,
    prefix: &str,
    version: Version,
    active_id: Option<Uuid>,
) -> Result<ActiveArchive> {
    let stamp = physical
        .first()
        .context("empty File extension stage")?
        .creation;
    let mut rows = BTreeMap::new();
    let mut names = BTreeSet::new();
    for row in physical {
        crate::cancel::check()?;
        let logical = row
            .file_name
            .strip_prefix(prefix)
            .context("foreign File stage namespace")?;
        ensure!(
            !logical.ends_with(' ')
                && names.insert(logical.to_lowercase())
                && row.part_no == 0
                && row.attributes == 0
                && row.data_size == u64::try_from(row.binary.len())?
                && row.creation == stamp
                && row.modified == stamp
                && rows.insert(logical.to_owned(), row.binary).is_none(),
            "ambiguous or incomplete File stage row"
        );
    }
    let info = rows
        .get("configinfo")
        .context("missing staged configinfo")?;
    let manifest = CasManifest::decode_source(info)?;
    let identity = manifest.identity();
    let id = identity.configuration_id;
    ensure!(
        matches!(
            (version, identity.storage_format),
            (Version::V2_21, 80501) | (Version::V2_22, 80504)
        ) && !id.is_nil()
            && active_id.is_none_or(|active| active == id)
            && rows.contains_key(&id.to_string())
            && rows.len() == manifest.entries().len() + 1,
        "incomplete or inconsistent staged File manifest"
    );
    let root = CasHash::for_packed_bytes(info);
    for item in manifest.entries() {
        ensure!(
            item.content_hash != root,
            "self-referencing staged manifest"
        );
        let bytes = rows
            .get(&item.logical_name)
            .context("missing staged File body")?;
        item.content_hash.verify_source_bytes(bytes)?;
    }
    Ok(ActiveArchive { rows, version })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dropin::extension_save::tests::graph;
    use ibcmd_filedb::Timestamp;

    #[test]
    fn complete_stage_never_borrows_an_active_body() -> Result<()> {
        let prefix = "00000000-0000-0000-0000-000000000003__";
        for (format, version) in [(80501, Version::V2_21), (80504, Version::V2_22)] {
            let (_, _, expected) = graph(format);
            let stamp = Timestamp::new(2027, 1, 2, 12, 0, 1).unwrap();
            let rows = expected
                .iter()
                .map(|(name, bytes)| ConfigRow {
                    file_name: format!("{prefix}{name}"),
                    part_no: 0,
                    attributes: 0,
                    data_size: bytes.len() as u64,
                    binary: bytes.clone(),
                    creation: stamp,
                    modified: stamp,
                })
                .collect::<Vec<_>>();
            let active = uuid::Uuid::from_u128(1);
            let read = |rows| complete_stage(rows, prefix, version, Some(active));
            assert_eq!(read(rows.clone())?.rows, expected);
            assert_eq!(
                complete_stage(rows.clone(), prefix, version, None)?.rows,
                expected
            );
            assert!(
                complete_stage(
                    rows.clone(),
                    prefix,
                    version,
                    Some(uuid::Uuid::from_u128(3))
                )
                .is_err()
            );
            assert!(complete_stage(rows.clone(), prefix, Version::V2_20, None).is_err());
            // Both logical bodies have the same digest. Even a verified alias
            // cannot replace a missing member of this prepared generation.
            assert!(read(rows[1..].to_vec()).is_err());
            assert!(read(rows[..2].to_vec()).is_err());
            for fault in [
                "foreign",
                "duplicate",
                "extra",
                "part",
                "size",
                "flags",
                "time",
                "hash",
            ] {
                let mut broken = rows.clone();
                match fault {
                    "foreign" => broken[0].file_name.insert(0, 'x'),
                    "duplicate" => broken.push(rows[0].clone()),
                    "extra" => {
                        let mut extra = rows[0].clone();
                        extra.file_name.push('x');
                        broken.push(extra);
                    }
                    "part" => broken[0].part_no = 1,
                    "size" => broken[0].data_size += 1,
                    "flags" => broken[0].attributes = 1,
                    "time" => broken[0].modified = Timestamp([0; 7]),
                    "hash" => broken[0].binary[0] ^= 1,
                    _ => unreachable!(),
                }
                assert!(read(broken).is_err(), "{fault}");
            }
        }
        Ok(())
    }
}
