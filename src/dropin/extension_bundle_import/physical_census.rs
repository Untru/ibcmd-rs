//! Complete ordinary physical multipart census, independently of the selected
//! active extension graph. Only metadata is retained per physical part.

use super::*;
use crate::mssql_dump::cas::CasHash;

#[derive(Default)]
pub(super) struct Census {
    groups: BTreeMap<String, Group>,
}

struct Group {
    spelling: String,
    parts: BTreeMap<u32, Part>,
}

struct Part {
    size: u64,
    attributes: u32,
    bytes: Option<u64>,
}

impl Census {
    pub(super) fn add(
        &mut self,
        cas: bool,
        name: &str,
        part: u32,
        size: u64,
        attributes: u32,
        bytes: Option<u64>,
    ) -> Result<()> {
        crate::cancel::check()?;
        let folded = name.trim_end_matches(' ').to_lowercase();
        ensure!(
            !folded.is_empty() && !name.chars().any(char::is_control),
            "unclassified physical extension storage name"
        );
        if cas {
            ensure!(
                CasHash::parse_hex(name)?.to_hex() == name && attributes == 0,
                "unclassified physical active CAS filename or attributes"
            );
        }
        let group = self.groups.entry(folded).or_insert_with(|| Group {
            spelling: name.to_owned(),
            parts: BTreeMap::new(),
        });
        ensure!(
            group.spelling == name
                && group
                    .parts
                    .insert(
                        part,
                        Part {
                            size,
                            attributes,
                            bytes
                        }
                    )
                    .is_none(),
            "ambiguous physical extension storage name or part"
        );
        Ok(())
    }

    pub(super) fn finish(self) -> Result<()> {
        for group in self.groups.into_values() {
            crate::cancel::check()?;
            let first = group.parts.get(&0).context("missing physical first part")?;
            let mut total = 0u64;
            for (expected, (&part, row)) in group.parts.iter().enumerate() {
                ensure!(
                    part == u32::try_from(expected)?
                        && row.size == first.size
                        && row.attributes == first.attributes
                        && row.bytes.is_some() == first.bytes.is_some(),
                    "inconsistent physical extension multipart framing"
                );
                total = total
                    .checked_add(row.bytes.unwrap_or(0))
                    .context("physical multipart size overflow")?;
            }
            ensure!(
                first.bytes.is_none() || total == first.size,
                "incomplete physical extension payload"
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_physical_parts_and_header_only_censuses_are_order_independent() {
        for lengths in [[Some(2), Some(3)], [None, None]] {
            let mut census = Census::default();
            census.add(false, "ordinary", 1, 5, 1, lengths[1]).unwrap();
            census.add(false, "ordinary", 0, 5, 1, lengths[0]).unwrap();
            census.finish().unwrap();
        }
        for (part, size, attributes, bytes) in
            [(2, 5, 1, 3), (1, 4, 1, 3), (1, 5, 2, 3), (1, 5, 1, 2)]
        {
            let mut census = Census::default();
            census.add(false, "ordinary", 0, 5, 1, Some(2)).unwrap();
            census
                .add(false, "ordinary", part, size, attributes, Some(bytes))
                .unwrap();
            assert!(census.finish().is_err());
        }
        let mut census = Census::default();
        census.add(false, "ordinary", 0, 5, 1, Some(2)).unwrap();
        assert!(census.add(false, "Ordinary", 1, 5, 1, Some(3)).is_err());
        assert!(census.add(true, "not-a-cas", 0, 1, 0, Some(1)).is_err());
    }
}
