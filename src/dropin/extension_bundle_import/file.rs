//! File backend for complete ordinary extension staging.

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
