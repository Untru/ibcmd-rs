//! First-publication Files registry for external source descriptors. The
//! connections themselves are never opened by configuration application.

use std::collections::BTreeSet;

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::schema::external_data_source_layout as layout;
use uuid::Uuid;

use super::ServiceRow;
use crate::restructure::names::deflate;

pub(super) fn is_registry_file(name: &str) -> bool {
    name.eq_ignore_ascii_case(layout::FILE_OWNER_VECTOR)
        || name
            .to_ascii_lowercase()
            .starts_with(&layout::FILE_OWNER_PREFIX.to_ascii_lowercase())
}

fn count_prefix(count: usize) -> Result<Vec<u8>> {
    use layout::owner_vector as wire;
    ensure!(
        count != 0,
        "empty external source vector has no registry file"
    );
    if count <= wire::SMALL_COUNT_MAX {
        return Ok(vec![wire::SMALL_COUNT_BASE + u8::try_from(count)?]);
    }
    if let Ok(count) = u8::try_from(count) {
        return Ok(vec![wire::BYTE_COUNT_TAG, count]);
    }
    if let Ok(count) = u16::try_from(count) {
        let mut result = vec![wire::WORD_COUNT_TAG];
        result.extend(count.to_le_bytes());
        return Ok(result);
    }
    let count = u32::try_from(count)
        .context("external source owner count exceeds the measured native dword representation")?;
    let mut result = vec![wire::DWORD_COUNT_TAG];
    result.extend(count.to_le_bytes());
    Ok(result)
}

fn append_uuid(bytes: &mut Vec<u8>, value: Uuid) {
    bytes.push(layout::owner_vector::UUID_TAG);
    bytes.extend(value.to_bytes_le());
}

pub(super) fn plan(
    children: &[(String, Vec<String>)],
    generation: &str,
) -> Result<Vec<ServiceRow>> {
    let mut owners = BTreeSet::new();
    for id in children
        .iter()
        .filter(|(kind, _)| kind == layout::KIND)
        .flat_map(|(_, ids)| ids)
    {
        let owner = Uuid::parse_str(id).context("external source owner identity")?;
        ensure!(
            !owner.is_nil() && owners.insert(owner),
            "duplicate or nil external source owner"
        );
    }
    if owners.is_empty() {
        return Ok(Vec::new());
    }
    let generation =
        Uuid::parse_str(generation).context("external source configuration generation")?;
    ensure!(
        !generation.is_nil(),
        "nil external source configuration generation"
    );
    let mut vector = count_prefix(owners.len())?;
    let tail_bytes = owners
        .len()
        .checked_mul(layout::owner_vector::UUID_TOKEN_LEN)
        .and_then(|len| len.checked_add(layout::owner_vector::TRAILER_LEN))
        .context("external source owner vector size overflow")?;
    vector.try_reserve_exact(tail_bytes)?;
    let owner_state = deflate(layout::INITIAL_OWNER_STATE.as_bytes())?;
    let mut files = Vec::new();
    files.try_reserve_exact(
        owners
            .len()
            .checked_add(1)
            .context("external source row count overflow")?,
    )?;
    for owner in owners {
        // Uuid's ordering follows the canonical UUID string, not the native
        // byte-swapped storage representation.
        append_uuid(&mut vector, owner);
        files.push(ServiceRow {
            name: format!("{}{owner}_{}", layout::FILE_OWNER_PREFIX, Uuid::nil()),
            bytes: owner_state.clone(),
        });
    }
    vector.push(layout::owner_vector::GENERATION_TAG);
    append_uuid(&mut vector, generation);
    vector.push(layout::owner_vector::END_TAG);
    files.push(ServiceRow {
        name: layout::FILE_OWNER_VECTOR.into(),
        bytes: vector,
    });
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_count_widths_and_boundaries() {
        for (count, expected) in [
            (1, vec![0x42]),
            (2, vec![0x43]),
            (9, vec![0x4a]),
            (10, vec![0x4b, 10]),
            (11, vec![0x4b, 11]),
            (127, vec![0x4b, 127]),
            (128, vec![0x4b, 128]),
            (255, vec![0x4b, 255]),
            (256, vec![0x4d, 0, 1]),
            (65535, vec![0x4d, 0xff, 0xff]),
            (65536, vec![0x4f, 0, 0, 1, 0]),
            (u32::MAX as usize, vec![0x4f, 0xff, 0xff, 0xff, 0xff]),
        ] {
            assert_eq!(count_prefix(count).unwrap(), expected);
        }
        assert!(count_prefix(0).is_err());
    }

    #[test]
    fn complete_dword_owner_vector_does_not_truncate() {
        let ids = (1..=65536u128)
            .rev()
            .map(|id| Uuid::from_u128(id).to_string())
            .collect();
        let generation = Uuid::from_u128(1u128 << 126);
        let files = plan(&[(layout::KIND.to_owned(), ids)], &generation.to_string()).unwrap();
        assert_eq!(files.len(), 65537);
        let bytes = &files.last().unwrap().bytes;
        assert_eq!(bytes.len(), 1114136);
        assert_eq!(&bytes[..5], &[0x4f, 0, 0, 1, 0]);
        for (offset, member) in bytes[5..bytes.len() - 19].chunks_exact(17).enumerate() {
            assert_eq!(member[0], 0x95);
            assert_eq!(
                &member[1..],
                &Uuid::from_u128(offset as u128 + 1).to_bytes_le()
            );
        }
        assert_eq!(&bytes[bytes.len() - 19..bytes.len() - 17], &[0x81, 0x95]);
        assert_eq!(
            &bytes[bytes.len() - 17..bytes.len() - 1],
            &generation.to_bytes_le()
        );
        assert_eq!(bytes[bytes.len() - 1], 0x20);
    }
}
