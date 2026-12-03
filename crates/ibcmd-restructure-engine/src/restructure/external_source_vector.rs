//! Native external-source Files owner-vector codec, shared by first and
//! existing service planners. The vector is a generation-local change set,
//! not the full current owner inventory after the first publication.

use std::collections::BTreeSet;

use anyhow::{Context, Result, ensure};
use uuid::Uuid;

use ibcmd_restructure::schema::external_data_source_layout::owner_vector as wire;

pub fn count_prefix(count: usize) -> Result<Vec<u8>> {
    ensure!(count != 0, "empty EDS owner-vector count");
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
    let count =
        u32::try_from(count).context("EDS owner count exceeds native dword representation")?;
    let mut result = vec![wire::DWORD_COUNT_TAG];
    result.extend(count.to_le_bytes());
    Ok(result)
}

fn append_uuid(bytes: &mut Vec<u8>, value: Uuid) {
    bytes.push(wire::UUID_TAG);
    bytes.extend(value.to_bytes_le());
}

pub fn encode_owner_vector(owners: &BTreeSet<Uuid>, generation: Uuid) -> Result<Vec<u8>> {
    ensure!(
        !generation.is_nil() && !owners.contains(&Uuid::nil()),
        "nil EDS owner or generation"
    );
    let mut vector = count_prefix(owners.len())?;
    let tail = owners
        .len()
        .checked_mul(wire::UUID_TOKEN_LEN)
        .and_then(|len| len.checked_add(wire::TRAILER_LEN))
        .context("EDS owner-vector size overflow")?;
    vector.try_reserve_exact(tail)?;
    for owner in owners {
        append_uuid(&mut vector, *owner);
    }
    vector.push(wire::GENERATION_TAG);
    append_uuid(&mut vector, generation);
    vector.push(wire::END_TAG);
    Ok(vector)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerVector {
    pub owners: BTreeSet<Uuid>,
    pub generation: Uuid,
}

pub fn decode_owner_vector(bytes: &[u8]) -> Result<OwnerVector> {
    let (tag, tail) = bytes.split_first().context("empty EDS owner-vector")?;
    let (count, token_start) = match *tag {
        wire::BYTE_COUNT_TAG => (
            usize::from(*tail.first().context("missing EDS byte count")?),
            2,
        ),
        wire::WORD_COUNT_TAG => (
            usize::from(u16::from_le_bytes(
                tail.get(..2)
                    .context("missing EDS word count")?
                    .try_into()?,
            )),
            3,
        ),
        wire::DWORD_COUNT_TAG => (
            usize::try_from(u32::from_le_bytes(
                tail.get(..4)
                    .context("missing EDS dword count")?
                    .try_into()?,
            ))?,
            5,
        ),
        small
            if small > wire::SMALL_COUNT_BASE
                && usize::from(small - wire::SMALL_COUNT_BASE) <= wire::SMALL_COUNT_MAX =>
        {
            (usize::from(small - wire::SMALL_COUNT_BASE), 1)
        }
        _ => anyhow::bail!("unknown EDS owner-vector count spelling"),
    };
    let token_bytes = count
        .checked_mul(wire::UUID_TOKEN_LEN)
        .context("EDS owner-vector count overflow")?;
    let body = bytes
        .get(token_start..)
        .context("EDS owner-vector body missing")?;
    ensure!(
        token_bytes.checked_add(wire::TRAILER_LEN) == Some(body.len()),
        "EDS owner-vector size differs from count"
    );
    let read_uuid = |token: &[u8]| -> Result<Uuid> {
        ensure!(
            token.len() == wire::UUID_TOKEN_LEN && token[0] == wire::UUID_TAG,
            "EDS owner-vector UUID token differs"
        );
        let id = Uuid::from_bytes_le(token[1..].try_into()?);
        ensure!(!id.is_nil(), "nil EDS owner-vector UUID");
        Ok(id)
    };
    let (tokens, suffix) = body.split_at(token_bytes);
    let mut owners = BTreeSet::new();
    for token in tokens.chunks_exact(wire::UUID_TOKEN_LEN) {
        ensure!(
            owners.insert(read_uuid(token)?),
            "duplicate EDS owner-vector UUID"
        );
    }
    ensure!(
        suffix.first() == Some(&wire::GENERATION_TAG) && suffix.last() == Some(&wire::END_TAG),
        "EDS owner-vector trailer differs"
    );
    let generation = read_uuid(&suffix[1..suffix.len() - 1])?;
    // Exact round-trip admission rejects noncanonical count widths and
    // unsorted tokens, not merely malformed/truncated data.
    ensure!(
        encode_owner_vector(&owners, generation)? == bytes,
        "noncanonical EDS owner-vector"
    );
    Ok(OwnerVector { owners, generation })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_owner_vector_is_exact_and_rejects_wrong_inventory() {
        let owners = BTreeSet::from([Uuid::from_u128(1), Uuid::from_u128(2)]);
        let generation = Uuid::from_u128(3);
        let bytes = encode_owner_vector(&owners, generation).unwrap();
        assert_eq!(
            decode_owner_vector(&bytes).unwrap(),
            OwnerVector { owners, generation }
        );
        assert!(decode_owner_vector(&bytes[..bytes.len() - 1]).is_err());
        let mut repeated = bytes.clone();
        repeated[18..35].copy_from_slice(&bytes[1..18]);
        assert!(decode_owner_vector(&repeated).is_err());
        let mut reversed = bytes.clone();
        reversed[1..18].copy_from_slice(&bytes[18..35]);
        reversed[18..35].copy_from_slice(&bytes[1..18]);
        assert!(decode_owner_vector(&reversed).is_err());
        let mut wrong_width = vec![wire::BYTE_COUNT_TAG, 2];
        wrong_width.extend_from_slice(&bytes[1..]);
        assert!(decode_owner_vector(&wrong_width).is_err());
    }
}
