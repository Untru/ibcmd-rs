//! File backend for complete ordinary extension staging.

use super::CapturedBundle;
use anyhow::{Context, Result, ensure};
use ibcmd_filedb::{ConfigRow, Mutation, ReplaceReport, Timestamp, WriteSession};
use ibcmd_mssql_extensions::{
    cas::{CasGraphError, CasManifest, CasStorageRow, verify_complete_cas_graph},
    extension_bundle_stage::{
        BundleBackend, BundleCapture, BundleMemberCapture, BundleStagePlan, RegistryClock,
        RegistryEpoch,
    },
    registry::{NativeRegistryEntry, all_local_active_roots},
};
use ibcmd_schema::extension_registry::ExtensionCreationProfile;
use std::path::Path;

fn file_check() -> ibcmd_filedb::Result<()> {
    crate::cancel::check().map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))
}

fn cas_check() -> std::result::Result<(), CasGraphError> {
    crate::cancel::check().map_err(|error| CasGraphError::Interrupted(error.to_string()))
}

fn fingerprint(value: &str) -> Result<[u8; 32]> {
    ensure!(
        value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid File snapshot digest"
    );
    let mut digest = [0; 32];
    for (i, byte) in digest.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&value[i * 2..i * 2 + 2], 16)?;
    }
    Ok(digest)
}

fn owned_bytes(value: &[u8]) -> Result<Vec<u8>> {
    let mut copy = Vec::new();
    copy.try_reserve_exact(value.len())?;
    for chunk in value.chunks(1 << 20) {
        crate::cancel::check()?;
        copy.extend_from_slice(chunk);
    }
    Ok(copy)
}

/// One ordinary complete active state under the existing writer descriptor.
/// WriteSession::snapshot hashes the locked filesystem identity (NTFS volume
/// and file ID or Unix device/inode) AND all physical bytes (including
/// unreferenced CAS, base and application tables). Hence an identical copy
/// of the file is a different target, just as a different byte generation is.
fn capture_locked(
    db: &mut WriteSession,
    profile: ExtensionCreationProfile,
    snapshot: &str,
) -> Result<BundleCapture> {
    crate::file_extension_export::settled(db)?;
    let registry = db.extension_registry_stage_snapshot()?;
    let mut inventory = Vec::new();
    inventory.try_reserve_exact(registry.entries.len())?;
    for typed in &registry.entries {
        crate::cancel::check()?;
        let row = &typed.entry;
        inventory.push(NativeRegistryEntry::from_fields(
            row.physical_id,
            row.name.clone(),
            i64::from(row.order),
            i64::from(row.purpose),
            i64::from(row.scope),
            row.used_in_distributed_infobase,
            &row.zipped_info,
        )?);
    }
    let roots = all_local_active_roots(&inventory)?;
    let cas = crate::file_extension_export::assemble_active_cas(db.config_rows("CONFIGCAS")?)?;
    let mut members = Vec::new();
    members.try_reserve_exact(registry.entries.len())?;
    for (typed, (name, root)) in registry.entries.into_iter().zip(roots) {
        crate::cancel::check()?;
        let entry = typed.entry;
        ensure!(entry.name == name, "File registry root ordering differs");
        let manifest = CasManifest::decode_for_admission(
            cas.get(&root).context("missing File active CAS root")?,
            &mut cas_check,
        )?;
        ensure!(
            ExtensionCreationProfile::from_storage_format(manifest.identity().storage_format)
                == Some(profile),
            "File active extension profile differs from explicit bundle profile"
        );
        verify_complete_cas_graph(
            root,
            |hash| cas.get(&hash).map(Vec::as_slice),
            &mut cas_check,
        )?;
        let mut required = manifest.referenced_hashes();
        required.insert(root);
        let mut active_rows = Vec::new();
        active_rows.try_reserve_exact(required.len())?;
        for hash in required {
            active_rows.push(CasStorageRow::new(
                hash,
                owned_bytes(cas.get(&hash).context("missing File active CAS content")?)?,
            ));
        }
        members.push(BundleMemberCapture {
            physical_id: entry.physical_id,
            name: entry.name,
            order: i64::from(entry.order),
            purpose: i64::from(entry.purpose),
            scope: i64::from(entry.scope),
            distributed: entry.used_in_distributed_infobase,
            epoch: RegistryEpoch::File {
                row_version: typed.row_version,
                record_counter: registry.record_counter,
            },
            update_time: RegistryClock::File(typed.update_time.0),
            master_node: typed.master_node,
            zipped_info: entry.zipped_info,
            active_rows,
        });
    }
    ensure!(
        members.len() == inventory.len(),
        "incomplete File registry capture"
    );
    let digest = fingerprint(snapshot)?;
    Ok(BundleCapture {
        backend: BundleBackend::File,
        profile,
        target_generation: digest,
        base_generation: digest,
        staged_rows: 0,
        members,
    })
}

pub(super) fn capture(path: &Path, profile: ExtensionCreationProfile) -> Result<CapturedBundle> {
    let mut db = ibcmd_filedb::open_for_write_source(path, file_check)?;
    let snapshot = db.snapshot()?;
    let capture = capture_locked(&mut db, profile, &snapshot)?;
    let base = crate::mssql_dump::file_extension_active_base_provider_for_write(&mut db)?;
    ensure!(db.snapshot()? == snapshot, "File bundle capture changed");
    Ok(CapturedBundle { capture, base })
}

/// Publish only the complete combined CONFIGCASSAVE postimage, never an
/// individual namespace. No active CAS, registry, base or schema mutation.
pub(super) fn publish(
    path: &Path,
    plan: &BundleStagePlan,
    check_source: &mut dyn FnMut() -> Result<()>,
) -> Result<Option<ReplaceReport>> {
    ensure!(
        plan.preimage().backend == BundleBackend::File,
        "not a File bundle plan"
    );
    let mut db = ibcmd_filedb::open_for_write_source(path, file_check)?;
    let snapshot = db.snapshot()?;
    let actual = capture_locked(&mut db, plan.preimage().profile, &snapshot)?;
    plan.verify_preimage(actual)?;
    check_source()?;
    let physical = plan.physical_rows();
    if physical.len() == 0 {
        ensure!(db.snapshot()? == snapshot, "File bundle preimage changed");
        return Ok(None);
    }
    let now = Timestamp::now_local()?;
    let mut rows = Vec::new();
    rows.try_reserve_exact(physical.len())?;
    for entry in physical {
        crate::cancel::check()?;
        ensure!(
            entry.row.part_no == 0 && entry.row.attributes == 0,
            "unmeasured File extension stage part layout"
        );
        rows.push(ConfigRow {
            file_name: entry.file_name.to_owned(),
            part_no: 0,
            creation: now,
            modified: now,
            attributes: 0,
            data_size: u64::try_from(entry.row.binary_data.len())?,
            binary: owned_bytes(&entry.row.binary_data)?,
        });
    }
    let reports = db.mutate_at_snapshot_guarded(
        &snapshot,
        &[Mutation::Config {
            table: "CONFIGCASSAVE",
            rows: &rows,
        }],
        |_| {
            file_check()?;
            check_source().map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))
        },
    )?;
    let [report]: [ReplaceReport; 1] = reports.try_into().expect("one Config mutation");
    Ok(Some(report))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_filedb::FileDb;
    use ibcmd_mssql_extensions::{
        cas::{CasHash, CasManifest, inflate_complete_bytes},
        extension_bundle_stage::{BundleChild, BundlePreflight},
        mssql_extension_stage::ExtensionStageRow,
        registry::decode_file_extension_zipped_info,
    };
    use std::{
        fs,
        io::{Read, Write},
        path::PathBuf,
    };

    fn fixture() -> (crate::test_scratch::TestScratch, PathBuf, Vec<u8>) {
        let scratch = crate::test_scratch::TestScratch::new("file-bundle-stage");
        let path = scratch.join("1Cv8.1CD");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/file-infobase/extensions-8327/applied.1CD.gz");
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(fs::File::open(fixture).unwrap())
            .read_to_end(&mut bytes)
            .unwrap();
        fs::write(&path, &bytes).unwrap();
        (scratch, path, bytes)
    }

    fn plan(path: &Path, changed: bool) -> BundleStagePlan {
        let capture = capture(path, ExtensionCreationProfile::V8327)
            .unwrap()
            .capture;
        assert_eq!(capture.members.len(), 2);
        let names: Vec<_> = capture
            .members
            .iter()
            .map(|member| member.name.clone())
            .collect();
        let mut children = Vec::new();
        for member in &capture.members {
            let root = CasHash::parse_hex(
                &decode_file_extension_zipped_info(&member.zipped_info)
                    .unwrap()
                    .active_cas_root,
            )
            .unwrap();
            let active = |hash| {
                &member
                    .active_rows
                    .iter()
                    .find(|row| row.hash == hash)
                    .unwrap()
                    .packed
            };
            let manifest = CasManifest::decode_for_admission(active(root), &mut || Ok(())).unwrap();
            let mut content = Vec::new();
            for entry in manifest.entries() {
                let packed = active(entry.content_hash);
                let mut replacement = packed.clone();
                if changed && entry.logical_name == manifest.identity().configuration_id.to_string()
                {
                    // Same validated descriptor plaintext in a different valid raw
                    // deflate stream. Exercise physical staging independent of the
                    // source compiler (which must separately prove semantic changes).
                    let plain = inflate_complete_bytes(packed, &mut || Ok(())).unwrap();
                    let mut encoder =
                        flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::none());
                    encoder.write_all(&plain).unwrap();
                    replacement = encoder.finish().unwrap();
                    assert_ne!(&replacement, packed);
                }
                content.push(ExtensionStageRow::new(
                    entry.logical_name.clone(),
                    replacement,
                ));
            }
            children.push(BundleChild {
                name: member.name.clone(),
                content_rows: content,
            });
        }
        BundlePreflight::new(capture, names)
            .unwrap()
            .finish(children)
            .unwrap()
    }

    #[test]
    fn file_bundle_stages_both_namespaces_in_one_publication() {
        let (_scratch, path, before) = fixture();
        let plan = plan(&path, true);
        assert_eq!(plan.stages().len(), 2);
        let mut db = FileDb::open(&path).unwrap();
        let tables = ["CONFIG", "CONFIGSAVE", "CONFIGCAS", "PARAMS"];
        let prior: Vec<_> = tables
            .iter()
            .map(|table| db.config_rows(table).unwrap())
            .collect();
        let registry = db.extension_registry_inventory().unwrap();
        drop(db);
        let mut calls = 0;
        let report = publish(&path, &plan, &mut || {
            calls += 1;
            Ok(())
        })
        .unwrap()
        .unwrap();
        assert!(calls >= 2);
        assert_eq!(report.table, "CONFIGCASSAVE");
        assert_eq!(report.rows_before, 0);
        assert_eq!(report.rows_after, plan.physical_rows().len());
        assert_eq!(fs::read(report.backup).unwrap(), before);
        let mut db = FileDb::open(&path).unwrap();
        for (table, expected) in tables.into_iter().zip(prior) {
            assert_eq!(db.config_rows(table).unwrap(), expected);
        }
        assert_eq!(db.extension_registry_inventory().unwrap(), registry);
        let actual: std::collections::BTreeMap<_, _> = db
            .config_rows("CONFIGCASSAVE")
            .unwrap()
            .into_iter()
            .map(|row| (row.file_name.clone(), row))
            .collect();
        assert_eq!(actual.len(), plan.physical_rows().len());
        let clock = actual.values().next().unwrap().creation;
        assert_ne!(clock, ibcmd_filedb::Timestamp([0; 7]));
        for staged in plan.physical_rows() {
            let row = &actual[staged.file_name];
            assert_eq!(row.binary, staged.row.binary_data);
            assert_eq!(row.data_size, staged.row.data_size());
            assert_eq!(row.part_no, 0);
            assert_eq!(row.attributes, 0);
            assert_eq!((row.creation, row.modified), (clock, clock));
        }
        assert_eq!(db.verify_index("CONFIGCASSAVE").unwrap(), actual.len());
        drop(db);
        let post = fs::read(&path).unwrap();
        assert!(publish(&path, &plan, &mut || Ok(())).is_err());
        assert_eq!(fs::read(&path).unwrap(), post);
    }

    #[test]
    fn file_bundle_refuses_wrong_snapshot_final_source_drift_and_wrong_profile() {
        let (scratch, path, before) = fixture();
        let plan = plan(&path, true);
        let peer = scratch.join("peer.1CD");
        fs::write(&peer, &before).unwrap();
        assert!(publish(&peer, &plan, &mut || Ok(())).is_err());
        assert_eq!(fs::read(&peer).unwrap(), before);
        let mut checks = 0;
        assert!(
            publish(&path, &plan, &mut || {
                checks += 1;
                if checks > 1 {
                    anyhow::bail!("source preimage drift");
                }
                Ok(())
            })
            .is_err()
        );
        assert!(checks >= 2);
        assert!(capture(&path, ExtensionCreationProfile::V851529).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(fs::read_dir(&*scratch).unwrap().count(), 2);
    }

    #[test]
    fn file_bundle_exact_noop_does_not_replace_the_file_or_create_backup() {
        let (scratch, path, before) = fixture();
        let noop = plan(&path, false);
        assert_eq!(noop.unchanged().len(), 2);
        assert!(noop.physical_rows().len() == 0);
        assert!(publish(&path, &noop, &mut || Ok(())).unwrap().is_none());
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(fs::read_dir(&*scratch).unwrap().count(), 1);
    }
}
