use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use ibcmd_cf::{
    archive::{
        CfArchive, CfDataState, CfEntryAttributes, decode_archive_uniform,
        decode_archive_uniform_with_policy, decode_archive_with_policy,
    },
    payload::{PayloadEncoding, encode_payload_with_policy},
    preamble::{
        PreambleMode, SemanticPreamble, SemanticPreambleEntry, write_format16_archive_to_vec,
    },
    writer::{
        AtomicRepackError, publish_storage_image_new, publish_storage_image_new_with_policy,
        validate_repacked_archive_with_policy, write_storage_image_with_policy,
    },
};
use ibcmd_core::{
    artifact::StorageProfileId,
    limits::ResourceLimits,
    source_policy::SourceOperationPolicy,
    storage::{StorageBuildError, StorageEntry, StorageImage, StoragePayloads, StorageProvenance},
};
use ibcmd_v8::{
    format::Revision,
    reader::StreamingReader,
    writer::{
        Format15Document, Format15Element, Format16Document, Format16Element, Format16Payload,
        make_element_header_checked, write_format15_to_vec,
    },
};

fn fixture(revision: Revision) -> (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>) {
    let plain = vec![b'Z'; 2_548_000];
    let packed = encode_payload_with_policy(
        PayloadEncoding::RawDeflate,
        &plain,
        ResourceLimits::default(),
        SourceOperationPolicy::Source,
        &mut || Ok(()),
    )
    .unwrap();
    let mut raw = make_element_header_checked("body").unwrap();
    raw[..16].copy_from_slice(b"exact raw header");
    let bytes = build_artifact(revision, &packed, &raw);
    (bytes, plain, packed, raw)
}

fn build_artifact(revision: Revision, packed: &[u8], raw: &[u8]) -> Vec<u8> {
    let absent = make_element_header_checked("absent").unwrap();
    match revision {
        Revision::Format15 => {
            let mut document = Format15Document::new(
                7,
                vec![
                    Format15Element::preserved(raw.to_vec(), Some(packed.to_vec())),
                    Format15Element::preserved(absent, None),
                ],
            );
            document.reserved = 42;
            write_format15_to_vec(&document).unwrap()
        }
        Revision::Format16 => {
            let preamble = PreambleMode::generate(SemanticPreamble::new(
                7,
                vec![SemanticPreambleEntry::new("root", Some(b"root".to_vec()))],
            ));
            let mut document = Format16Document::new(
                7,
                vec![
                    Format16Element::preserved(
                        raw.to_vec(),
                        Some(Format16Payload::from_bytes(packed)),
                    ),
                    Format16Element::preserved(absent, None),
                ],
            );
            document.reserved = 42;
            write_format16_archive_to_vec(&preamble, &mut document).unwrap()
        }
    }
}

fn origin() -> (StorageProfileId, StorageProvenance) {
    (
        StorageProfileId::parse("storage:cf-source-test").unwrap(),
        StorageProvenance::new("synthetic complete source archive").unwrap(),
    )
}

fn source(
    bytes: &[u8],
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<CfArchive, ibcmd_cf::archive::ArchiveDecodeError> {
    let (profile, provenance) = origin();
    decode_archive_uniform_with_policy(
        Cursor::new(bytes),
        ResourceLimits::new(1, 1, 1, 1, 1).unwrap(),
        profile,
        provenance,
        PayloadEncoding::RawDeflate,
        SourceOperationPolicy::Source,
        check,
    )
}

fn tiny_limits() -> ResourceLimits {
    ResourceLimits::new(1, 1, 1, 1, 1).unwrap()
}

fn assert_interrupted(error: &(dyn std::error::Error + 'static)) {
    let mut cause = error;
    while let Some(next) = cause.source() {
        cause = next;
    }
    assert!(
        matches!(
            cause.downcast_ref::<StorageBuildError>(),
            Some(StorageBuildError::Interrupted(_))
        ),
        "{error}"
    );
}

struct TempDirectory(PathBuf);
impl TempDirectory {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "ibcmd-cf-source-repack-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
    fn path(&self) -> &Path {
        &self.0
    }
    fn assert_empty(&self) {
        assert_eq!(fs::read_dir(&self.0).unwrap().count(), 0);
    }
}
impl Drop for TempDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn complete_source_archive_retains_both_native_revisions_and_absent_state() {
    for revision in [Revision::Format15, Revision::Format16] {
        let (bytes, plain, packed, raw) = fixture(revision);
        let (profile, provenance) = origin();
        assert!(
            decode_archive_uniform(
                Cursor::new(&bytes),
                ResourceLimits::default(),
                profile.clone(),
                provenance.clone(),
                PayloadEncoding::RawDeflate
            )
            .is_err()
        );
        let archive = decode_archive_uniform_with_policy(
            Cursor::new(&bytes),
            ResourceLimits::default(),
            profile,
            provenance,
            PayloadEncoding::RawDeflate,
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(archive.metadata().revision(), revision);
        assert_eq!(archive.metadata().reserved(), 42);
        let body = archive.entry("body").unwrap();
        assert_eq!(body.raw_header(), raw);
        assert_eq!(body.packed_payload(), packed);
        assert_eq!(body.unpacked_payload(), plain);
        assert_eq!(
            CfEntryAttributes::decode(body.attributes())
                .unwrap()
                .data_state(),
            CfDataState::Present
        );
        let absent = archive.entry("absent").unwrap();
        assert_eq!(
            CfEntryAttributes::decode(absent.attributes())
                .unwrap()
                .data_state(),
            CfDataState::Absent
        );
        assert!(absent.packed_payload().is_empty() && absent.unpacked_payload().is_empty());
        let indexed = StreamingReader::open_with_policy(
            Cursor::new(&bytes),
            tiny_limits(),
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(
            archive.metadata().raw_file_header(),
            indexed.index().raw_file_header
        );
        assert_eq!(
            archive.metadata().raw_preamble(),
            &bytes[..indexed.index().base_offset as usize]
        );
        for (entry, indexed) in archive
            .image()
            .entries()
            .iter()
            .zip(&indexed.index().entries)
        {
            assert_eq!(
                CfEntryAttributes::decode(entry.attributes())
                    .unwrap()
                    .raw_address(),
                indexed.raw_address
            );
        }
    }
}

#[test]
fn source_repack_reopens_and_rejects_corrupt_or_changed_postimages() {
    for revision in [Revision::Format15, Revision::Format16] {
        let (bytes, _, packed, raw) = fixture(revision);
        let archive = source(&bytes, &mut || Ok(())).unwrap();
        let mut first = Vec::new();
        let report = write_storage_image_with_policy(
            &mut first,
            archive.metadata(),
            archive.image(),
            tiny_limits(),
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(report.bytes_written, first.len() as u64);
        assert_eq!(report.entries_written, 2);
        let mut second = Vec::new();
        write_storage_image_with_policy(
            &mut second,
            archive.metadata(),
            archive.image(),
            tiny_limits(),
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(first, second);
        let validate = |bytes: &[u8]| {
            validate_repacked_archive_with_policy(
                Cursor::new(bytes),
                archive.metadata(),
                archive.image(),
                tiny_limits(),
                SourceOperationPolicy::Source,
                &mut || Ok(()),
            )
        };
        assert_eq!(validate(&first).unwrap().entries_validated, 2);
        let reopened = source(&first, &mut || Ok(())).unwrap();
        for (old, new) in archive
            .image()
            .entries()
            .iter()
            .zip(reopened.image().entries())
        {
            assert_eq!(old.logical_name(), new.logical_name());
            assert_eq!(old.raw_header(), new.raw_header());
            assert_eq!(old.packed_payload(), new.packed_payload());
            assert_eq!(old.unpacked_payload(), new.unpacked_payload());
            assert_eq!(
                CfEntryAttributes::decode(old.attributes())
                    .unwrap()
                    .data_state(),
                CfEntryAttributes::decode(new.attributes())
                    .unwrap()
                    .data_state()
            );
        }
        // Mutating a retained opaque header byte is still a forbidden change,
        // even though the logical name and payload remain valid.
        let mut changed = raw.clone();
        changed[0] ^= 1;
        assert!(
            validate(&build_artifact(revision, &packed, &changed))
                .unwrap_err()
                .to_string()
                .contains("raw_header")
        );
        for bad in [
            &packed[..packed.len() - 1],
            &[packed.as_slice(), b"extra"].concat(),
        ] {
            let corrupt = build_artifact(revision, bad, &raw);
            assert!(
                source(&corrupt, &mut || Ok(())).is_err(),
                "malformed stream admitted"
            );
            assert!(
                validate(&corrupt).is_err(),
                "malformed reopened stream admitted"
            );
        }
        let mut truncated = first.clone();
        truncated.pop();
        assert!(validate(&truncated).is_err());
        // The expected neutral image is also independently verified before
        // any writer output is emitted.
        let old = archive.entry("body").unwrap();
        let mut entries = archive.image().entries().to_vec();
        entries[0] = StorageEntry::new(
            old.logical_name().clone(),
            old.logical_key().clone(),
            old.multipart(),
            old.opaque_metadata().clone(),
            StoragePayloads::from_owned_bytes(
                old.packed_payload().to_vec(),
                b"wrong plaintext".to_vec(),
                &mut || Ok(()),
            )
            .unwrap(),
            old.compression().clone(),
            old.origin().clone(),
        )
        .unwrap();
        let invalid = StorageImage::from_owned_entries(entries, &mut || Ok(())).unwrap();
        let mut output = Vec::new();
        assert!(
            write_storage_image_with_policy(
                &mut output,
                archive.metadata(),
                &invalid,
                tiny_limits(),
                SourceOperationPolicy::Source,
                &mut || Ok(())
            )
            .is_err()
        );
        assert!(output.is_empty());
    }
}

#[test]
fn source_cancellation_and_atomic_publication_never_leave_partial_or_overwritten_output() {
    for revision in [Revision::Format15, Revision::Format16] {
        let (bytes, _, _, _) = fixture(revision);
        let mut decode_calls = 0;
        let archive = source(&bytes, &mut || {
            decode_calls += 1;
            Ok(())
        })
        .unwrap();
        for fail_at in [1, decode_calls / 4, decode_calls / 2, decode_calls] {
            let mut calls = 0;
            let error = source(&bytes, &mut || {
                calls += 1;
                if calls == fail_at {
                    Err(StorageBuildError::Interrupted("cancel decode".into()))
                } else {
                    Ok(())
                }
            })
            .unwrap_err();
            assert_interrupted(&error);
            assert_eq!(calls, fail_at);
        }
        let directory = TempDirectory::new();
        let destination = directory.path().join("source.cf");
        assert!(
            publish_storage_image_new(
                archive.metadata(),
                archive.image(),
                &destination,
                ResourceLimits::default()
            )
            .is_err()
        );
        directory.assert_empty();
        let mut publish_calls = 0;
        let report = publish_storage_image_new_with_policy(
            archive.metadata(),
            archive.image(),
            &destination,
            tiny_limits(),
            SourceOperationPolicy::Source,
            &mut || {
                publish_calls += 1;
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(report.write.bytes_written, report.published_bytes);
        assert_eq!(report.validation.entries_validated, 2);
        let first = fs::read(&destination).unwrap();
        assert_eq!(
            source(&first, &mut || Ok(()))
                .unwrap()
                .entry("body")
                .unwrap()
                .unpacked_payload(),
            archive.entry("body").unwrap().unpacked_payload()
        );
        assert!(matches!(
            publish_storage_image_new_with_policy(
                archive.metadata(),
                archive.image(),
                &destination,
                tiny_limits(),
                SourceOperationPolicy::Source,
                &mut || Ok(())
            ),
            Err(AtomicRepackError::ExistingDestination)
        ));
        assert_eq!(fs::read(&destination).unwrap(), first);
        fs::remove_file(&destination).unwrap();
        directory.assert_empty();
        for fail_at in [
            1,
            publish_calls / 4,
            publish_calls / 2,
            publish_calls * 3 / 4,
            publish_calls,
        ] {
            let mut calls = 0;
            let error = publish_storage_image_new_with_policy(
                archive.metadata(),
                archive.image(),
                &destination,
                tiny_limits(),
                SourceOperationPolicy::Source,
                &mut || {
                    calls += 1;
                    if calls == fail_at {
                        Err(StorageBuildError::Interrupted("cancel publication".into()))
                    } else {
                        Ok(())
                    }
                },
            )
            .unwrap_err();
            assert_interrupted(&error);
            assert_eq!(calls, fail_at);
            directory.assert_empty();
        }
        // Simulate a different writer winning immediately before the hard
        // link, after the initial destination-absent check and re-open proof.
        let mut calls = 0;
        let error = publish_storage_image_new_with_policy(
            archive.metadata(),
            archive.image(),
            &destination,
            tiny_limits(),
            SourceOperationPolicy::Source,
            &mut || {
                calls += 1;
                if calls == publish_calls {
                    fs::write(&destination, b"winner").unwrap();
                }
                Ok(())
            },
        )
        .unwrap_err();
        assert!(matches!(error, AtomicRepackError::ExistingDestination));
        assert_eq!(fs::read(&destination).unwrap(), b"winner");
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }
}

#[test]
fn present_empty_is_distinct_from_absent_and_only_present_entries_are_classified() {
    for revision in [Revision::Format15, Revision::Format16] {
        let packed = Vec::new();
        let raw = make_element_header_checked("body").unwrap();
        let bytes = build_artifact(revision, &packed, &raw);
        let (profile, provenance) = origin();
        let mut classified = Vec::new();
        let archive = decode_archive_with_policy(
            Cursor::new(&bytes),
            tiny_limits(),
            profile,
            provenance,
            |entry| {
                classified.push(entry.name.clone());
                PayloadEncoding::Stored
            },
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(classified, ["body"]);
        assert_eq!(
            CfEntryAttributes::decode(archive.entry("body").unwrap().attributes())
                .unwrap()
                .data_state(),
            CfDataState::Present
        );
        assert_eq!(
            CfEntryAttributes::decode(archive.entry("absent").unwrap().attributes())
                .unwrap()
                .data_state(),
            CfDataState::Absent
        );
        let mut output = Vec::new();
        write_storage_image_with_policy(
            &mut output,
            archive.metadata(),
            archive.image(),
            tiny_limits(),
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        validate_repacked_archive_with_policy(
            Cursor::new(output),
            archive.metadata(),
            archive.image(),
            tiny_limits(),
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
    }
}
