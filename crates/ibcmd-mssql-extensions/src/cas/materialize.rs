//! The shared verified visitor's owned consumer, with no implicit quotas.
use super::*;

pub(super) fn resolve(
    root: CasHash,
    rows: impl IntoIterator<Item = CasStorageRow>,
    origin: StorageOrigin,
    file_profile: bool,
) -> Result<StorageImage, CasGraphError> {
    let mut by_hash = std::collections::HashMap::new();
    for row in rows {
        cancellation()?;
        by_hash
            .try_reserve(1)
            .map_err(|error| CasGraphError::AllocationFailed {
                resource: "CAS packed row index",
                reason: error.to_string(),
            })?;
        let hash = row.hash;
        if by_hash.insert(hash, row).is_some() {
            return Err(CasGraphError::DuplicateRow(hash));
        }
    }
    let mut entries = Vec::new();
    walk_cas(
        root,
        |hash| by_hash.get(&hash).map(|row| row.packed.as_slice()),
        |_| Ok(true),
        &mut cancellation,
        file_profile,
        |record, check| {
            let mut packed = Vec::new();
            packed
                .try_reserve_exact(record.packed.len())
                .map_err(|error| CasGraphError::AllocationFailed {
                    resource: "owned packed CAS payload",
                    reason: error.to_string(),
                })?;
            for chunk in record.packed.chunks(8192) {
                check()?;
                packed.extend_from_slice(chunk);
            }
            let mut storage_check =
                || check().map_err(|error| StorageBuildError::Interrupted(error.to_string()));
            let payloads = StoragePayloads::from_owned_bytes(
                packed,
                record.plain.expect("owned consumer selects every payload"),
                &mut storage_check,
            )?;
            let hash = record.content_hash;
            let entry = StorageEntry::new(
                StorageName::new(record.name)?,
                StorageKey::new(record.name)?,
                MultipartIdentity::single(),
                OpaqueStorageMetadata::new(hash.as_bytes().to_vec(), Vec::new())?,
                payloads,
                CompressionKind::raw_deflate(),
                origin.clone(),
            )?;
            entries
                .try_reserve(1)
                .map_err(|error| CasGraphError::AllocationFailed {
                    resource: "owned CAS image entries",
                    reason: error.to_string(),
                })?;
            entries.push(entry);
            Ok(())
        },
    )?;
    StorageImage::from_owned_entries(entries, &mut || {
        cancellation().map_err(|error| StorageBuildError::Interrupted(error.to_string()))
    })
    .map_err(Into::into)
}
