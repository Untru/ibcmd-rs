//! The `deleted` row of the platform's import, which a stage writes into
//! ConfigSave and the export of a file infobase compares a stored one with.
//! It moved here from the root's `mssql/override_stage.rs`, which re-exports
//! it at its old path; its test stays there.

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
    let mut text = format!("\u{feff}{}", names.len());
    for name in names {
        if name.contains('"') {
            bail!("a row name with a quote cannot be listed in the deleted row: {name}");
        }
        text.push_str(&format!(",\"{name}\",0"));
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
}
