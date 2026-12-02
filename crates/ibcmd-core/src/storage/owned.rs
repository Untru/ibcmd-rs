//! Owned normal-route construction without an implicit caller resource quota.
use super::*;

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
        let mut hasher = Sha256::new();
        for chunk in bytes.chunks(8192) {
            check()?;
            hasher.update(chunk);
        }
        check()?;
        Ok(Self {
            byte_len,
            sha256: digest_from_hasher(hasher),
            bytes,
        })
    }
}

impl StoragePayloads {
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
            self.logical_name.clone(),
            self.logical_key.clone(),
            self.multipart,
            OpaqueStorageMetadata::new(
                copy_bytes(self.attributes(), check)?,
                copy_bytes(self.raw_header(), check)?,
            )?,
            StoragePayloads::from_owned_bytes(
                copy_bytes(self.packed_payload(), check)?,
                copy_bytes(self.unpacked_payload(), check)?,
                check,
            )?,
            self.compression.clone(),
            self.origin.clone(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
