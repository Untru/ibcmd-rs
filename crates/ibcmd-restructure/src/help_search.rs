//! Native HelpSearch logical document and three-stream storage format.
use anyhow::{Context, Result, ensure};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
};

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

pub fn decode(_index: &HelpSearchIndex) -> Result<Vec<HelpDocument>> {
    anyhow::bail!("HelpSearch wire reader has not been implemented")
}

/// Serialize complete native logical records, independently of the text
/// extractor and linguistic analyzer. The caller supplies the exact term
/// occurrences; no lexical words are inferred by this representation codec.
pub fn encode(documents: &[HelpDocument]) -> Result<HelpSearchIndex> {
    let mut doc_text = String::new();
    let mut inverted: BTreeMap<&str, Vec<(u32, &[u32])>> = BTreeMap::new();
    let mut urls = BTreeSet::new();
    let mut prior = 0;
    for document in documents {
        ensure!(
            document.id > prior,
            "HelpSearch document identities are zero, duplicate or unordered"
        );
        prior = document.id;
        ensure!(
            document.version_le != [0; 16],
            "HelpSearch document version is nil"
        );
        ensure!(
            !document.url.is_empty()
                && urls.insert(document.url.as_str())
                && !document.url.contains(['\t', '\r', '\n']),
            "HelpSearch document URL is absent, duplicated or not record-safe"
        );
        ensure!(
            !document.title.contains(['\t', '\r', '\n']),
            "HelpSearch title contains record delimiters"
        );
        let mut maximum = 0;
        for (term, positions) in &document.positions {
            ensure!(
                !term.is_empty() && !term.chars().any(char::is_whitespace),
                "HelpSearch term has invalid record framing"
            );
            ensure!(
                !positions.is_empty() && positions.windows(2).all(|pair| pair[0] < pair[1]),
                "HelpSearch term positions are empty, duplicate or unordered"
            );
            maximum = maximum.max(positions.len());
            inverted
                .entry(term)
                .or_default()
                .push((document.id, positions));
        }
        write!(
            &mut doc_text,
            "{}\t{}\t",
            document.id,
            u32::try_from(maximum).context("HelpSearch maximum frequency does not fit u32")?
        )?;
        for byte in document.version_le {
            write!(&mut doc_text, "{byte:02x}")?;
        }
        write!(
            &mut doc_text,
            "00000000\t{}\t{}\r\n",
            document.url, document.title
        )?;
    }
    let mut terms: Vec<_> = inverted.into_iter().collect();
    // The stored vocabulary is an ordinal Unicode string map, in UTF-16
    // storage order, independently of a database's SQL collation.
    terms.sort_unstable_by(|(left, _), (right, _)| left.encode_utf16().cmp(right.encode_utf16()));
    let mut vocabulary = String::new();
    let mut postings = Vec::new();
    for (term, records) in terms {
        let offset = postings.len();
        for (document, positions) in records {
            let mut previous = 0;
            let mut length = 0usize;
            for position in positions {
                let delta = position
                    .checked_sub(previous)
                    .context("HelpSearch position delta underflows")?;
                previous = *position;
                length = length
                    .checked_add(varint_length(delta))
                    .context("HelpSearch position stream length overflows")?;
            }
            let stream_length = u32::try_from(length)
                .context("HelpSearch position stream exceeds its u32 wire representation")?;
            let record_length = length
                .checked_add(varint_length(document))
                .and_then(|n| n.checked_add(varint_length(stream_length)))
                .context("HelpSearch posting record length overflows")?;
            postings
                .try_reserve(record_length)
                .context("HelpSearch postings allocation failed")?;
            push_varint(&mut postings, document);
            push_varint(&mut postings, stream_length);
            let mut previous = 0;
            for position in positions {
                push_varint(&mut postings, *position - previous);
                previous = *position;
            }
        }
        write!(
            &mut vocabulary,
            "{term} {} {offset}\r\n",
            postings.len() - offset
        )?;
    }
    Ok(HelpSearchIndex {
        documents: utf16le(&doc_text)?,
        vocabulary: utf16le(&vocabulary)?,
        postings,
    })
}

fn utf16le(text: &str) -> Result<Vec<u8>> {
    let byte_bound = text
        .len()
        .checked_mul(2)
        .context("HelpSearch UTF-16 size overflows")?;
    let mut output = Vec::new();
    output
        .try_reserve(byte_bound)
        .context("HelpSearch UTF-16 allocation failed")?;
    for unit in text.encode_utf16() {
        output.extend(unit.to_le_bytes());
    }
    Ok(output)
}

fn varint_length(value: u32) -> usize {
    let bits = (u32::BITS - value.leading_zeros()).max(1);
    bits.div_ceil(7) as usize
}

fn push_varint(output: &mut Vec<u8>, mut value: u32) {
    // Native big-endian groups, high bit signals the final byte.
    let mut bytes = [0; 5];
    let mut index = bytes.len() - 1;
    bytes[index] = (value as u8 & 0x7f) | 0x80;
    value >>= 7;
    while value != 0 {
        index -= 1;
        bytes[index] = value as u8 & 0x7f;
        value >>= 7;
    }
    output.extend_from_slice(&bytes[index..]);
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

    #[test]
    fn native_three_stream_reader_checks_exact_partition_and_postings() {
        let docs = vec![
            doc(1, &[("a", &[0, 128]), ("z", &[4])]),
            doc(129, &[("a", &[2])]),
        ];
        let index = encode(&docs).unwrap();
        assert_eq!(decode(&index).unwrap(), docs);
        assert_eq!(decode(&encode(&[]).unwrap()).unwrap(), []);
        let mut bad = index.clone();
        bad.postings.push(0x80);
        assert!(decode(&bad).is_err());
        let mut bad = index.clone();
        bad.postings[0] = 0;
        assert!(decode(&bad).is_err());
        let mut bad = index.clone();
        bad.postings[1] = 0xff;
        assert!(decode(&bad).is_err());
        let mut bad = index.clone();
        bad.documents.pop();
        assert!(decode(&bad).is_err());
        let mut bad = index.clone();
        bad.vocabulary = utf16("a 1 1\r\nz 1 2\r\n");
        assert!(decode(&bad).is_err());
        let mut bad = index;
        let text = String::from_utf16(
            &bad.documents
                .chunks_exact(2)
                .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
                .collect::<Vec<_>>(),
        )
        .unwrap();
        bad.documents = utf16(&text.replacen("1\t2\t", "1\t3\t", 1));
        assert!(decode(&bad).is_err());
    }
}
