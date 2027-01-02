use super::*;
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
use ibcmd_mssql_extensions::mssql_extension_stage::{
    ConfigInfoIdentity, ExtensionStageRow, generate_container_configinfo_manifest,
};
use std::{cell::Cell, fs};

#[test]
fn settled_inventory_rejects_known_markers_and_case_aliases() {
    for name in [
        "commit",
        "DELETED",
        "dynamicCommit",
        "dbStruFinal",
        "convertPhase",
        "erase_save",
        "item.New",
        "DYNAMICALLYUPDATED",
        "item_DYNUPDATE_any",
    ] {
        assert!(require_no_dynamic(name).is_err(), "{name}");
    }
    for name in ["root", "version", "versions", "DBNames", "itemnew"] {
        require_no_dynamic(name).unwrap();
    }
}

pub(super) fn graph(
    format: u32,
) -> (
    CasHash,
    BTreeMap<CasHash, Vec<u8>>,
    BTreeMap<String, Vec<u8>>,
) {
    let owner = uuid::Uuid::from_u128(1);
    let peer = uuid::Uuid::from_u128(2);
    let packed = crate::module_blob::deflate_raw(b"clean-room logical CAS body").unwrap();
    let identity = ConfigInfoIdentity {
        storage_format: format,
        configuration_id: owner,
        descriptor: vec![],
        features: Vec::new(),
    };
    let rows = [owner, peer].map(|id| ExtensionStageRow::new(id.to_string(), packed.clone()));
    let manifest = crate::module_blob::deflate_raw(
        &generate_container_configinfo_manifest(&identity, &rows).unwrap(),
    )
    .unwrap();
    let root = CasHash::for_packed_bytes(&manifest);
    let hash = CasHash::for_packed_bytes(&packed);
    let physical = BTreeMap::from([(root, manifest.clone()), (hash, packed.clone())]);
    let expected = BTreeMap::from([
        ("configinfo".into(), manifest),
        (owner.to_string(), packed.clone()),
        (peer.to_string(), packed),
    ]);
    (root, physical, expected)
}

fn physical_parts(hash: CasHash, bytes: &[u8]) -> Vec<CasPart> {
    let split = bytes.len() / 2;
    [&bytes[..split], &bytes[split..]]
        .into_iter()
        .enumerate()
        .map(|(index, part)| CasPart {
            name: hash.to_hex(),
            part: index as u32,
            total: bytes.len() as u64,
            attributes: 0,
            bytes: part.to_vec(),
        })
        .collect()
}

fn archive_fixture(format: u32) -> ActiveArchive {
    let (root, physical, expected) = graph(format);
    let archive = read_archive(root, None, |hashes| {
        Ok(hashes
            .iter()
            .map(|&hash| (hash, physical_parts(hash, &physical[&hash])))
            .collect())
    })
    .unwrap();
    assert_eq!(archive.rows, expected);
    archive
}

#[test]
fn object_file_export_reads_the_80504_manifest_only_on_its_own_route() {
    let (root, physical, expected) = graph(80504);
    let fetch = |hashes: &BTreeSet<CasHash>| {
        Ok(hashes
            .iter()
            .map(|&hash| (hash, physical_parts(hash, &physical[&hash])))
            .collect())
    };
    let archive = read_archive_for(root, Some(Version::V2_22), true, fetch).unwrap();
    assert_eq!(archive.rows, expected);
    assert_eq!(archive.version, Version::V2_22);
    assert!(read_archive(root, Some(Version::V2_22), fetch).is_err());
    let (root, physical, _) = graph(80501);
    let fetch = |hashes: &BTreeSet<CasHash>| {
        Ok(hashes
            .iter()
            .map(|&hash| (hash, physical_parts(hash, &physical[&hash])))
            .collect())
    };
    assert!(read_archive_for(root, None, true, fetch).is_err());
}

#[test]
fn exact_shared_digest_alias_and_source_format_round_trip() {
    for (format, version) in [(80327, Version::V2_20), (80501, Version::V2_21)] {
        let archive = archive_fixture(format);
        assert_eq!(archive.version, version);
        let scratch = crate::test_scratch::TestScratch::new("active-cfe-graph");
        let output = scratch.join("fixture.cfe");
        let mut custody = SaveCustody::new(output.parent().unwrap()).unwrap();
        let output = custody.canonical_parent.join("fixture.cfe");
        let expected = archive.rows.clone();
        let (report, warning) =
            write_rows_cfe_with_policy(archive.rows, &output, &mut || Ok(()), &mut custody)
                .unwrap();
        assert!(warning.is_none());
        assert_eq!(report.elements, expected.len());
        let file = File::open(&output).unwrap();
        let limits = ResourceLimits::for_input_bytes(file.metadata().unwrap().len());
        let (_, _, entries) = ibcmd_cf::archive::decode_packed_archive(
            file,
            limits,
            StorageProfileId::parse("storage:test").unwrap(),
        )
        .unwrap()
        .into_parts();
        assert_eq!(
            entries
                .into_iter()
                .map(|e| e.into_parts())
                .collect::<BTreeMap<_, _>>(),
            expected
        );
        assert!(output.exists());
        assert_eq!(fs::read_dir(output.parent().unwrap()).unwrap().count(), 1);
    }
}

#[test]
fn graph_refuses_incomplete_aliased_and_corrupt_physical_parts() {
    for format in [80327, 80501] {
        let (root, physical, _) = graph(format);
        let read = |wrong, fault| {
            read_archive(root, wrong, |hashes| {
                let mut out = hashes
                    .iter()
                    .map(|&hash| (hash, physical_parts(hash, &physical[&hash])))
                    .collect::<BTreeMap<_, _>>();
                let (_, parts) = out.iter_mut().next().unwrap();
                match fault {
                    1 => {
                        parts.pop();
                    }
                    2 => parts[1].part = 2,
                    3 => parts[0].name = parts[0].name.to_ascii_uppercase(),
                    4 => parts[0].attributes = 1,
                    5 => parts[0].bytes[0] ^= 1,
                    6 => {
                        out.clear();
                    }
                    _ => {}
                }
                Ok(out)
            })
        };
        assert!(
            read(
                Some(if format == 80327 {
                    Version::V2_21
                } else {
                    Version::V2_20
                }),
                0
            )
            .is_err()
        );
        for fault in 1..=6 {
            assert!(read(None, fault).is_err(), "fault {fault}");
        }
    }
}

#[test]
fn custody_refusal_before_link_and_cleanup_warning_after_link_are_distinct() {
    struct FaultCustody {
        inner: SaveCustody,
        callback_complete: Cell<bool>,
        published: Cell<bool>,
        injected: Cell<bool>,
        fail_after_link: bool,
    }
    impl BootstrapPublicationCustody for FaultCustody {
        fn check_parent(&self) -> Result<(), StorageBuildError> {
            self.inner.check_parent()
        }
        fn bind_temporary(&mut self, path: &Path, file: &File) -> Result<(), StorageBuildError> {
            self.inner.bind_temporary(path, file)
        }
        fn check_temporary(
            &self,
            path: &Path,
            opened: Option<&File>,
        ) -> Result<(), StorageBuildError> {
            self.inner.check_temporary(path, opened)?;
            // Check actual phases rather than the number of identity reads;
            // additional full-file proof must not retarget this fault.
            if self.callback_complete.get()
                && self.published.get() == self.fail_after_link
                && !self.injected.replace(true)
            {
                return Err(StorageBuildError::Interrupted(
                    "simulated custody failure".into(),
                ));
            }
            Ok(())
        }
        fn check_published(&self, path: &Path) -> Result<(), StorageBuildError> {
            self.inner.check_published(path)?;
            self.published.set(true);
            Ok(())
        }
        fn before_publish(&self) -> Result<(), StorageBuildError> {
            self.callback_complete.set(true);
            Ok(())
        }
    }
    for fail_after_link in [false, true] {
        let scratch = crate::test_scratch::TestScratch::new("active-cfe-custody");
        let output = scratch.join("out.cfe");
        let sentinel = scratch.join("unrelated");
        fs::write(&sentinel, b"keep").unwrap();
        let mut custody = FaultCustody {
            inner: SaveCustody::new(output.parent().unwrap()).unwrap(),
            callback_complete: Cell::new(false),
            published: Cell::new(false),
            injected: Cell::new(false),
            fail_after_link,
        };
        let output = custody.inner.canonical_parent.join("out.cfe");
        let result = write_rows_cfe_with_policy(
            archive_fixture(80327).rows,
            &output,
            &mut || Ok(()),
            &mut custody,
        );
        if !fail_after_link {
            assert!(result.is_err());
            assert!(!output.exists());
            assert_eq!(fs::read_dir(output.parent().unwrap()).unwrap().count(), 1);
        } else {
            let (_, warning) = result.unwrap();
            assert!(warning.unwrap().contains("simulated custody failure"));
            assert!(
                output.exists(),
                "committed output must not be reported rolled back"
            );
            assert_eq!(fs::read_dir(output.parent().unwrap()).unwrap().count(), 3);
        }
        assert_eq!(fs::read(&sentinel).unwrap(), b"keep");
    }
}
