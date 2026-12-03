//! Native HelpSearch logical document and three-stream storage format.
use anyhow::{Result, bail};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelpDocument {
    pub id: u32,
    /// The native configuration version UUID in little-endian storage order.
    pub version_le: [u8; 16],
    pub url: String,
    pub title: String,
    pub positions: BTreeMap<String, Vec<u32>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelpSearchIndex {
    pub documents: Vec<u8>,
    pub vocabulary: Vec<u8>,
    pub postings: Vec<u8>,
}

pub fn encode(_documents: &[HelpDocument]) -> Result<HelpSearchIndex> {
    bail!("HelpSearch wire writer has not been implemented")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(id: u32, terms: &[(&str, &[u32])]) -> HelpDocument {
        HelpDocument {
            id,
            version_le: [id as u8; 16],
            url: format!("v8config://mdobject/id{id}"),
            title: format!("Generated document {id}"),
            positions: terms
                .iter()
                .map(|(term, positions)| (term.to_string(), positions.to_vec()))
                .collect(),
        }
    }
    fn utf16(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn native_help_search_documents_vocabulary_and_position_streams() {
        let first = doc(
            1,
            &[("canonical", &[2]), ("coverage", &[0, 1]), ("target", &[3])],
        );
        let second = doc(2, &[("coverage", &[0]), ("target", &[1])]);
        let third = doc(3, &[("help", &[0])]);
        let index = encode(&[first, second, third]).unwrap();
        assert_eq!(
            index.documents,
            utf16(concat!(
                "1\t2\t0101010101010101010101010101010100000000\tv8config://mdobject/id1\tGenerated document 1\r\n",
                "2\t1\t0202020202020202020202020202020200000000\tv8config://mdobject/id2\tGenerated document 2\r\n",
                "3\t1\t0303030303030303030303030303030300000000\tv8config://mdobject/id3\tGenerated document 3\r\n"
            ))
        );
        assert_eq!(
            index.vocabulary,
            utf16("canonical 3 0\r\ncoverage 7 3\r\nhelp 3 10\r\ntarget 6 13\r\n")
        );
        assert_eq!(
            index.postings,
            [
                0x81, 0x81, 0x82, 0x81, 0x82, 0x80, 0x81, 0x82, 0x81, 0x80, 0x83, 0x81, 0x80, 0x81,
                0x81, 0x83, 0x82, 0x81, 0x81
            ]
        );
    }

    #[test]
    fn native_varints_count_bytes_not_position_count_and_support_large_values() {
        let index = encode(&[doc(129, &[("a", &[0, 128, 257])])]).unwrap();
        // doc 129, then 5 position-stream bytes, then delta 0,128,129.
        assert_eq!(
            index.postings,
            [0x01, 0x81, 0x85, 0x80, 0x01, 0x80, 0x01, 0x81]
        );
        assert_eq!(index.vocabulary, utf16("a 8 0\r\n"));
        let empty = encode(&[]).unwrap();
        assert!(
            empty.documents.is_empty() && empty.vocabulary.is_empty() && empty.postings.is_empty()
        );
    }

    #[test]
    fn malformed_document_and_positions_refuse_before_encoding() {
        let good = doc(1, &[("a", &[0, 1])]);
        for bad in [
            vec![doc(0, &[])],
            vec![good.clone(), good.clone()],
            vec![doc(2, &[]), good.clone()],
            vec![doc(1, &[("a", &[1, 1])])],
            vec![doc(1, &[("a", &[3, 1])])],
            vec![doc(1, &[("", &[0])])],
            vec![doc(1, &[("a b", &[0])])],
            vec![doc(1, &[("a", &[])])],
        ] {
            assert!(encode(&bad).is_err());
        }
        let mut bad = good;
        bad.title = "a\tb".into();
        assert!(encode(&[bad]).is_err());
    }
}
