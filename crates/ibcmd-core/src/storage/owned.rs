//! Owned normal-route construction without an implicit caller resource quota.
use super::*;

pub(super) fn validate_source_text(
    value: &str,
    field: &'static str,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<(), StorageBuildError> {
    check()?;
    if value.is_empty() {
        return Err(StorageBuildError::EmptyText { field });
    }
    let mut next = 0;
    for (offset, ch) in value.char_indices() {
        if offset >= next {
            check()?;
            next = offset.saturating_add(8192);
        }
        if ch.is_control() {
            return Err(StorageBuildError::ControlCharacter { field });
        }
    }
    Ok(())
}

pub(super) fn copy_text(
    value: &str,
    field: &'static str,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<String, StorageBuildError> {
    validate_source_text(value, field, check)?;
    let mut result = String::new();
    result
        .try_reserve_exact(value.len())
        .map_err(|error| StorageBuildError::AllocationFailed {
            resource: "owned storage text",
            reason: error.to_string(),
        })?;
    let mut next = 0;
    for ch in value.chars() {
        if result.len() >= next {
            check()?;
            next = result.len().saturating_add(8192);
        }
        result.push(ch);
    }
    Ok(result)
}

impl Sha256Digest {
    /// Hashes exact bytes without a size quota, with cooperative checks even
    /// for an empty buffer.
    pub fn for_bytes_checked(
        bytes: &[u8],
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<Self, StorageBuildError> {
        let mut hasher = Sha256::new();
        for chunk in bytes.chunks(8192) {
            check()?;
            hasher.update(chunk);
        }
        check()?;
        Ok(digest_from_hasher(hasher))
    }

    /// Hashes exactly the declared number of bytes from a reader,
    /// with bounded scratch and cooperative checks. A short or extended
    /// stream is an error; the caller maps I/O and cancellation into its
    /// own typed operation error without losing their distinction.
    pub fn for_exact_reader_checked<E>(
        reader: &mut dyn std::io::Read,
        byte_len: u64,
        check: &mut dyn FnMut() -> Result<(), E>,
        map_io: impl Fn(std::io::Error) -> E,
    ) -> Result<Self, E> {
        let mut hasher = Sha256::new();
        let mut remaining = byte_len;
        let mut block = [0u8; 65536];
        while remaining != 0 {
            check()?;
            let length = remaining.min(block.len() as u64) as usize;
            reader.read_exact(&mut block[..length]).map_err(&map_io)?;
            hasher.update(&block[..length]);
            remaining -= length as u64;
        }
        check()?;
        if reader.read(&mut block[..1]).map_err(&map_io)? != 0 {
            return Err(map_io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "reader exceeds its declared byte length",
            )));
        }
        check()?;
        Ok(digest_from_hasher(hasher))
    }
}

impl StoragePayload {
    /// Retains caller-owned bytes without a fixed payload ceiling. Hashing is
    /// chunked so a large valid payload remains cancellable. No payload copy is
    /// made; host allocation and addressability are the resource constraints.
    pub fn from_owned_bytes(
        bytes: Vec<u8>,
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<Self, StorageBuildError> {
        let byte_len =
            u64::try_from(bytes.len()).map_err(|_| StorageBuildError::RetainedByteCountOverflow)?;
        let sha256 = Sha256Digest::for_bytes_checked(&bytes, check)?;
        Ok(Self {
            byte_len,
            sha256,
            bytes,
        })
    }
}

impl StoragePayloads {
    /// Moves an already validated packed payload into the image without
    /// copying or recomputing its digest; hashes the owned decoded bytes.
    pub fn from_owned_packed(
        packed: StoragePayload,
        unpacked: Vec<u8>,
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<Self, StorageBuildError> {
        Ok(Self {
            packed,
            unpacked: StoragePayload::from_owned_bytes(unpacked, check)?,
        })
    }

    /// Constructs packed and unpacked forms without the legacy payload quota.
    pub fn from_owned_bytes(
        packed: Vec<u8>,
        unpacked: Vec<u8>,
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<Self, StorageBuildError> {
        Ok(Self {
            packed: StoragePayload::from_owned_bytes(packed, check)?,
            unpacked: StoragePayload::from_owned_bytes(unpacked, check)?,
        })
    }
}

impl StorageImage {
    /// Validates caller-owned entries against their actual complete identity,
    /// multipart and source-profile facts, without a count or retention quota.
    /// The legacy constructors and bounded deserialization remain explicitly
    /// separate compatibility policies.
    pub fn from_owned_entries(
        entries: Vec<StorageEntry>,
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<Self, StorageBuildError> {
        validate_image_with_policy(&entries, None, None, check)?;
        Ok(Self { entries })
    }
}

fn copy_bytes(
    bytes: &[u8],
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<Vec<u8>, StorageBuildError> {
    let mut output = Vec::new();
    output
        .try_reserve_exact(bytes.len())
        .map_err(|error| StorageBuildError::AllocationFailed {
            resource: "owned storage entry buffer",
            reason: error.to_string(),
        })?;
    for chunk in bytes.chunks(8192) {
        check()?;
        output.extend_from_slice(chunk);
    }
    Ok(output)
}

impl StorageEntry {
    /// Makes an owned entry copy with fallible buffer allocation and cooperative
    /// cancellation, preserving every exact header/provenance/payload value.
    pub fn try_clone_owned(
        &self,
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<Self, StorageBuildError> {
        Self::new(
            self.logical_name.try_clone_owned(check)?,
            self.logical_key.try_clone_owned(check)?,
            self.multipart,
            OpaqueStorageMetadata::from_owned_with_policy(
                copy_bytes(self.attributes(), check)?,
                copy_bytes(self.raw_header(), check)?,
                SourceOperationPolicy::Source,
                check,
            )?,
            StoragePayloads::from_owned_bytes(
                copy_bytes(self.packed_payload(), check)?,
                copy_bytes(self.unpacked_payload(), check)?,
                check,
            )?,
            self.compression.clone(),
            StorageOrigin::new(
                self.origin.source_profile.clone(),
                self.origin.provenance.try_clone_owned(check)?,
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_reader_digest_binds_length_bytes_and_cancellation() {
        use std::io::{Cursor, Error, ErrorKind};
        let bytes = vec![42; 150_000];
        let read = |length, input: &[u8]| {
            Sha256Digest::for_exact_reader_checked(
                &mut Cursor::new(input),
                length,
                &mut || Ok(()),
                |error| error,
            )
        };
        assert_eq!(
            read(bytes.len() as u64, &bytes).unwrap(),
            Sha256Digest::for_bytes(&bytes)
        );
        assert_eq!(
            read(bytes.len() as u64 + 1, &bytes).unwrap_err().kind(),
            ErrorKind::UnexpectedEof
        );
        assert_eq!(
            read(bytes.len() as u64 - 1, &bytes).unwrap_err().kind(),
            ErrorKind::InvalidData
        );
        let mut checks = 0;
        let cancelled = Sha256Digest::for_exact_reader_checked(
            &mut Cursor::new(&bytes),
            bytes.len() as u64,
            &mut || {
                checks += 1;
                if checks == 2 {
                    Err(Error::other("fixture cancelled"))
                } else {
                    Ok(())
                }
            },
            |error| error,
        );
        assert_eq!(cancelled.unwrap_err().to_string(), "fixture cancelled");
    }

    #[test]
    fn review_empty_checked_patch_operations_honor_initial_and_final_cancellation() {
        for cancel_at in [1, 2] {
            for operation in 0..4 {
                let mut calls = 0;
                let mut check = || {
                    calls += 1;
                    if calls >= cancel_at {
                        Err(StorageBuildError::Interrupted(
                            "empty operation cancelled".into(),
                        ))
                    } else {
                        Ok(())
                    }
                };
                let patch = StoragePatch::new(Vec::new()).unwrap();
                let rejected = match operation {
                    0 => StoragePatch::from_owned_entries(
                        Vec::new(),
                        SourceOperationPolicy::Source,
                        &mut check,
                    )
                    .is_err(),
                    1 => patch.sha256_checked(&mut check).is_err(),
                    2 => patch.preflight_checked(&mut check).is_err(),
                    _ => patch.into_compiled_checked(&mut check).is_err(),
                };
                assert!(
                    rejected,
                    "empty checked operation {operation} ignored cancellation at {cancel_at} (calls={calls})"
                );
            }
        }
    }

    #[test]
    fn checked_patch_digest_consumption_and_blocker_order_match_legacy() {
        let target = |key| {
            StoragePatchTarget::new(
                StorageKey::new(key).unwrap(),
                MultipartIdentity::single(),
                StorageProvenance::new("source").unwrap(),
            )
        };
        let ready = StoragePatch::new(vec![
            StoragePatchEntry::new(
                target("second"),
                StoragePatchOutcome::compiled(vec![1; 32769]).unwrap(),
            ),
            StoragePatchEntry::new(
                target("first"),
                StoragePatchOutcome::compiled(vec![2]).unwrap(),
            ),
        ])
        .unwrap();
        assert_eq!(
            ready.sha256(),
            ready.sha256_checked(&mut || Ok(())).unwrap()
        );
        assert_eq!(
            ready.clone().into_compiled().unwrap(),
            ready.clone().into_compiled_checked(&mut || Ok(())).unwrap()
        );
        let mut calls = 0;
        assert!(matches!(
            ready.sha256_checked(&mut || {
                calls += 1;
                if calls == 5 {
                    Err(StorageBuildError::Interrupted("controlled".into()))
                } else {
                    Ok(())
                }
            }),
            Err(StoragePatchBuildError::Storage(
                StorageBuildError::Interrupted(_)
            ))
        ));
        let blocked = StoragePatch::new(vec![
            StoragePatchEntry::new(
                target("second"),
                StoragePatchOutcome::unsupported("unsupported").unwrap(),
            ),
            StoragePatchEntry::new(
                target("first"),
                StoragePatchOutcome::needs_base(StorageKey::new("base").unwrap(), "requires base")
                    .unwrap(),
            ),
        ])
        .unwrap();
        assert_eq!(
            blocked.sha256(),
            blocked.sha256_checked(&mut || Ok(())).unwrap()
        );
        let original = blocked.preflight().unwrap_err();
        let StoragePatchOperationError::Blocked(checked) =
            blocked.preflight_checked(&mut || Ok(())).unwrap_err()
        else {
            panic!("blockers lost")
        };
        assert_eq!(original, checked);
        assert!(matches!(
            blocked.into_compiled_checked(&mut || Ok(())),
            Err(StoragePatchOperationError::Blocked(_))
        ));
    }

    #[test]
    fn source_scalar_policy_keeps_syntax_and_bounded_serde_contracts() {
        let text = "я".repeat(513);
        let name =
            StorageName::new_with_policy(&text, SourceOperationPolicy::Source, &mut || Ok(()))
                .unwrap();
        let key = StorageKey::new_with_policy(&text, SourceOperationPolicy::Source, &mut || Ok(()))
            .unwrap();
        assert_eq!(name.as_str(), text);
        assert_eq!(key.as_str(), text);
        assert!(StorageName::new(&text).is_err());
        assert!(StorageKey::new(&text).is_err());
        assert!(
            serde_json::from_str::<StorageName>(&serde_json::to_string(&name).unwrap()).is_err()
        );
        for text in ["", "a\n", "a\u{85}"] {
            assert!(
                StorageKey::new_with_policy(text, SourceOperationPolicy::Source, &mut || Ok(()))
                    .is_err()
            );
        }
        let text = "p".repeat(4097);
        assert_eq!(
            StorageProvenance::new_with_policy(
                &text,
                SourceOperationPolicy::Source,
                &mut || Ok(())
            )
            .unwrap()
            .as_str(),
            text
        );
        assert_eq!(
            StoragePatchReason::new_with_policy(&text, SourceOperationPolicy::Source, &mut || Ok(
                ()
            ))
            .unwrap()
            .as_str(),
            text
        );
        assert!(StorageProvenance::new(&text).is_err());
        assert!(StoragePatchReason::new(&text).is_err());
    }

    #[test]
    fn source_metadata_keeps_exact_bytes_and_bounded_constructor_contract() {
        let bytes = vec![7; MAX_OPAQUE_STORAGE_METADATA_BYTES + 1];
        let metadata = OpaqueStorageMetadata::from_owned_with_policy(
            bytes.clone(),
            Vec::new(),
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(metadata.attributes(), bytes);
        assert!(OpaqueStorageMetadata::new(bytes, Vec::new()).is_err());
    }

    #[test]
    fn source_parts_keep_index_count_and_bounded_serde_contracts() {
        let part =
            MultipartIdentity::new_with_policy(65_536, 65_537, SourceOperationPolicy::Source)
                .unwrap();
        assert_eq!(part.part_count(), 65_537);
        assert!(MultipartIdentity::new(65_536, 65_537).is_err());
        assert!(
            serde_json::from_str::<MultipartIdentity>(&serde_json::to_string(&part).unwrap())
                .is_err()
        );
        assert!(MultipartIdentity::new_with_policy(0, 0, SourceOperationPolicy::Source).is_err());
        assert!(MultipartIdentity::new_with_policy(3, 3, SourceOperationPolicy::Source).is_err());
    }

    #[test]
    fn source_patch_counts_owned_scalar_and_payload_capacities() {
        let mut key = String::with_capacity(4096);
        key.push_str("key");
        let mut provenance = String::with_capacity(8192);
        provenance.push_str("source");
        let mut bytes = Vec::with_capacity(16384);
        bytes.push(1);
        let capacity = key.capacity() + provenance.capacity() + bytes.capacity();
        let target = StoragePatchTarget::new(
            StorageKey::from_owned_with_policy(key, SourceOperationPolicy::Source, &mut || Ok(()))
                .unwrap(),
            MultipartIdentity::single(),
            StorageProvenance::from_owned_with_policy(
                provenance,
                SourceOperationPolicy::Source,
                &mut || Ok(()),
            )
            .unwrap(),
        );
        let entry = StoragePatchEntry::new(
            target,
            StoragePatchOutcome::compiled_with_source_policy(
                bytes,
                SourceOperationPolicy::Source,
                &mut || Ok(()),
            )
            .unwrap(),
        );
        assert_eq!(entry.retained_byte_len().unwrap(), capacity);
        assert!(matches!(
            validate_patch_with_policy(
                std::slice::from_ref(&entry),
                None,
                Some(capacity - 1),
                &mut || Ok(())
            ),
            Err(StoragePatchBuildError::RetainedBytesExceeded { .. })
        ));
        assert!(matches!(
            checked_patch_retained_bytes(usize::MAX, &entry, usize::MAX),
            Err(StoragePatchBuildError::RetainedByteCountOverflow)
        ));
    }

    #[test]
    fn source_patch_preserves_collision_part_count_and_cancel_refusals() {
        let make = |index, count| {
            StoragePatchEntry::new(
                StoragePatchTarget::new(
                    StorageKey::new("key").unwrap(),
                    MultipartIdentity::new_with_policy(index, count, SourceOperationPolicy::Source)
                        .unwrap(),
                    StorageProvenance::new("source").unwrap(),
                ),
                StoragePatchOutcome::compiled(vec![1]).unwrap(),
            )
        };
        assert!(matches!(
            StoragePatch::from_owned_entries(
                vec![make(0, 2), make(0, 2)],
                SourceOperationPolicy::Source,
                &mut || Ok(())
            ),
            Err(StoragePatchBuildError::DuplicateTarget { part_index: 0, .. })
        ));
        assert!(matches!(
            StoragePatch::from_owned_entries(
                vec![make(0, 2), make(1, 3)],
                SourceOperationPolicy::Source,
                &mut || Ok(())
            ),
            Err(StoragePatchBuildError::ConflictingPartCount { .. })
        ));
        assert!(matches!(
            StoragePatch::from_owned_entries(
                vec![make(0, 1)],
                SourceOperationPolicy::Source,
                &mut || Err(StorageBuildError::Interrupted("controlled".into()))
            ),
            Err(StoragePatchBuildError::Storage(
                StorageBuildError::Interrupted(_)
            ))
        ));
    }

    #[test]
    fn owned_hashing_can_be_cancelled_without_returning_a_partial_payload() {
        let mut count = 0;
        let error = StoragePayload::from_owned_bytes(vec![7; 32768], &mut || {
            count += 1;
            if count == 2 {
                Err(StorageBuildError::Interrupted("controlled".into()))
            } else {
                Ok(())
            }
        })
        .unwrap_err();
        assert!(matches!(error, StorageBuildError::Interrupted(_)));
        assert_eq!(count, 2);
    }

    #[test]
    fn owned_entry_copy_preserves_every_field_and_the_ordered_image_digest() {
        let origin = StorageOrigin::new(
            StorageProfileId::parse("storage:file-configcas").unwrap(),
            StorageProvenance::new("clean-room").unwrap(),
        );
        let entry = StorageEntry::new(
            StorageName::new("row").unwrap(),
            StorageKey::new("key").unwrap(),
            MultipartIdentity::single(),
            OpaqueStorageMetadata::new(vec![1, 2], vec![0, 255, 3]).unwrap(),
            StoragePayloads::new(vec![1, 2, 3], vec![4, 5, 6]).unwrap(),
            CompressionKind::raw_deflate(),
            origin,
        )
        .unwrap();
        let copy = entry.try_clone_owned(&mut || Ok(())).unwrap();
        assert_eq!(copy, entry);
        let legacy = StorageImage::new(vec![entry]).unwrap();
        let owned = StorageImage::from_owned_entries(vec![copy], &mut || Ok(())).unwrap();
        assert_eq!(legacy, owned);
        assert_eq!(legacy.sha256(), owned.sha256());
    }

    #[test]
    fn owned_spare_capacity_is_counted_by_an_explicit_retention_policy() {
        let mut packed = Vec::with_capacity(4096);
        packed.extend_from_slice(b"abc");
        let mut unpacked = Vec::with_capacity(8192);
        unpacked.extend_from_slice(b"abc");
        let capacity = packed.capacity() + unpacked.capacity();
        let entry = StorageEntry::new(
            StorageName::new("row").unwrap(),
            StorageKey::new("key").unwrap(),
            MultipartIdentity::single(),
            OpaqueStorageMetadata::empty(),
            StoragePayloads::from_owned_bytes(packed, unpacked, &mut || Ok(())).unwrap(),
            CompressionKind::stored(),
            StorageOrigin::new(
                StorageProfileId::parse("storage:file-configcas").unwrap(),
                StorageProvenance::new("clean-room").unwrap(),
            ),
        )
        .unwrap();
        assert!(entry.retained_byte_len().unwrap() >= capacity);
        assert!(matches!(
            validate_image_with_retained_byte_limit(&[entry], capacity - 1),
            Err(StorageBuildError::ImageRetainedBytesExceeded { .. })
        ));
    }
}
