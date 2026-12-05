//! The `deleted` row of the platform's import, which a stage writes into
//! ConfigSave and the export of a file infobase compares a stored one with.
//! It moved here from the root's `mssql/override_stage.rs`, which re-exports
//! it at its old path; its test stays there.

use std::collections::BTreeSet;

use anyhow::{Context, Result, bail, ensure};

use crate::deflate_raw;

/// The two flags in a native configuration preparation's deletion list.
/// Presence in this protocol is not by itself a permission to delete a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeletedEntryKind {
    PhysicalRow,
    MetadataElement,
}

impl DeletedEntryKind {
    pub const fn from_wire(flag: i64) -> Option<Self> {
        match flag {
            0 => Some(Self::PhysicalRow),
            1 => Some(Self::MetadataElement),
            _ => None,
        }
    }
}

/// The `deleted` row of the platform's import: a BOM, the number of names,
/// then each name in quotes followed by `0` (the flag of a Config row), raw
/// deflate.
pub fn deleted_row(names: &[String]) -> Result<Vec<u8>> {
    deleted_row_with_metadata(names, &BTreeSet::new())
}

/// Metadata identity of a physical descriptor/body name, including a
/// superseded dynamic-update generation. The suffix is not a new identity.
pub fn physical_uuid_stem(name: &str) -> Option<uuid::Uuid> {
    let owner = name.split('.').next()?;
    if let Ok(uuid) = uuid::Uuid::parse_str(owner) {
        return Some(uuid);
    }
    let normalized = owner.to_ascii_lowercase();
    let (base, generation) = normalized.split_once("_dynupdate_")?;
    uuid::Uuid::parse_str(generation).ok()?;
    uuid::Uuid::parse_str(base).ok()
}

/// Inline metadata members are distinct from independently stored Config rows.
/// Retain the existing physical row order and emit the metadata UUIDs with flag 1.
pub fn deleted_row_with_metadata(names: &[String], metadata: &BTreeSet<String>) -> Result<Vec<u8>> {
    let count = names
        .len()
        .checked_add(metadata.len())
        .context("deleted count overflow")?;
    let mut text = format!("\u{feff}{count}");
    for name in names {
        if name.contains('"') {
            bail!("a row name with a quote cannot be listed in the deleted row: {name}");
        }
        text.push_str(&format!(",\"{name}\",0"));
    }
    let physical_identities = if metadata.is_empty() {
        BTreeSet::new()
    } else {
        names
            .iter()
            .filter_map(|name| physical_uuid_stem(name))
            .collect::<BTreeSet<_>>()
    };
    for id in metadata {
        let uuid = uuid::Uuid::parse_str(id).context("invalid deleted metadata identity")?;
        ensure!(
            !uuid.is_nil() && uuid.to_string() == *id,
            "noncanonical deleted metadata identity {id}"
        );
        ensure!(
            !physical_identities.contains(&uuid),
            "deleted metadata identity aliases a physical row {id}"
        );
        text.push_str(&format!(",\"{id}\",1"));
    }
    deflate_raw(text.as_bytes())
}

/// Parse the already decoded native deleted-list protocol. A declared count
/// is never an allocation authority; it must match the actual remaining pairs.
pub fn parse_deleted_plain(bytes: &[u8]) -> Result<Vec<(String, i64)>> {
    let text = std::str::from_utf8(bytes).context("the deleted row is not UTF-8")?;
    let mut tokens = text
        .trim_start_matches('\u{feff}')
        .trim()
        .split(',')
        .map(str::trim);
    let count: usize = tokens
        .next()
        .and_then(|token| token.parse().ok())
        .context("the deleted row has no count")?;
    ensure!(
        count.checked_mul(2) == Some(tokens.clone().count()),
        "the deleted row count differs from its actual pairs"
    );
    let mut list = Vec::new();
    list.try_reserve_exact(count)?;
    for _ in 0..count {
        let id = tokens
            .next()
            .and_then(|token| token.strip_prefix('"')?.strip_suffix('"'))
            .context("the deleted row lists a malformed name")?;
        ensure!(
            !id.is_empty() && !id.contains('"'),
            "the deleted row lists an invalid name"
        );
        let flag = tokens
            .next()
            .and_then(|token| token.parse::<i64>().ok())
            .context("the deleted row has a name without a flag")?;
        list.push((id.to_ascii_lowercase(), flag));
    }
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deleted_protocol_counts_actual_pairs_before_allocation() {
        assert_eq!(parse_deleted_plain(b"\xef\xbb\xbf0").unwrap(), Vec::new());
        assert_eq!(
            parse_deleted_plain(b"2,\"A.1\",0,\"B\",1").unwrap(),
            vec![("a.1".into(), 0), ("b".into(), 1)]
        );
        assert!(parse_deleted_plain(format!("{},\"x\",0", usize::MAX).as_bytes()).is_err());
        assert!(parse_deleted_plain(b"0,\"unexpected\",0").is_err());
        assert!(parse_deleted_plain(b"1,\"x\",0,trailer").is_err());
    }

    #[test]
    fn mixed_deletion_preserves_the_two_protocol_kinds() {
        let id = "9ce70b7a-323a-4aee-b905-14c77f7acba5".to_string();
        let inline = BTreeSet::from([id.clone()]);
        let bytes = deleted_row_with_metadata(&["Asset.1".into()], &inline).unwrap();
        let plain = crate::inflate_raw(&bytes).unwrap();
        assert_eq!(
            parse_deleted_plain(&plain).unwrap(),
            vec![("asset.1".into(), 0), (id.clone(), 1)]
        );
        assert!(deleted_row_with_metadata(&[id.to_ascii_uppercase()], &inline).is_err());
        assert!(
            deleted_row_with_metadata(&[format!("{}.0", id.replace('-', ""))], &inline).is_err()
        );
        let dynamic = format!(
            "{}_DYNUPDATE_{}.0",
            id.to_ascii_uppercase(),
            uuid::Uuid::from_u128(7)
        );
        assert!(deleted_row_with_metadata(&[dynamic], &inline).is_err());
        assert!(
            deleted_row_with_metadata(&[], &BTreeSet::from([uuid::Uuid::nil().to_string()]))
                .is_err()
        );
    }
}
