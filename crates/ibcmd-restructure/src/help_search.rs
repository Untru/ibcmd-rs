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

/// Filter a complete master index without changing the IDs or term positions
/// of surviving documents. `None` means the stored bytes can be retained.
pub fn retain_documents(
    index: &HelpSearchIndex,
    mut keep: impl FnMut(&HelpDocument) -> Result<bool>,
) -> Result<Option<HelpSearchIndex>> {
    let documents = decode(index)?;
    let count = documents.len();
    let mut retained = Vec::new();
    retained
        .try_reserve(count)
        .context("HelpSearch retained-document allocation failed")?;
    for document in documents {
        if keep(&document)? {
            retained.push(document);
        }
    }
    if retained.len() == count {
        return Ok(None);
    }
    Ok(Some(encode(&retained)?))
}

/// Read the complete native master index. Every vocabulary byte range and
/// posting must bind to a real document; no incomplete prefix is returned.
pub fn decode(index: &HelpSearchIndex) -> Result<Vec<HelpDocument>> {
    let document_text = decode_utf16le(&index.documents)?;
    let vocabulary = decode_utf16le(&index.vocabulary)?;
    let mut documents = Vec::new();
    let mut expected_maximum = Vec::new();
    let mut by_id = BTreeMap::new();
    let mut urls = BTreeSet::new();
    let mut previous = 0;
    for line in lines(&document_text)? {
        let fields = line.split('\t').collect::<Vec<_>>();
        let [id, maximum, version, url, title] = fields.as_slice() else {
            anyhow::bail!("HelpSearch document record has an invalid field count")
        };
        let id: u32 = decimal(id, "HelpSearch document ID")?;
        ensure!(
            id > previous,
            "HelpSearch document identities are zero, duplicate or unordered"
        );
        previous = id;
        let maximum: u32 = decimal(maximum, "HelpSearch maximum frequency")?;
        ensure!(
            !url.is_empty() && urls.insert(*url) && !url.contains(['\r', '\n']),
            "HelpSearch URL absent, duplicate or malformed"
        );
        ensure!(!title.contains(['\r', '\n']), "HelpSearch malformed title");
        let version_le = fingerprint(version)?;
        by_id.insert(id, documents.len());
        documents.push(HelpDocument {
            id,
            version_le,
            url: (*url).to_owned(),
            title: (*title).to_owned(),
            positions: BTreeMap::new(),
        });
        expected_maximum.push(maximum);
    }
    let mut offset = 0usize;
    let mut previous_term: Option<&str> = None;
    for line in lines(&vocabulary)? {
        let fields = line.split(' ').collect::<Vec<_>>();
        let [term, length, start] = fields.as_slice() else {
            anyhow::bail!("HelpSearch vocabulary record has an invalid field count")
        };
        ensure!(
            !term.is_empty() && !term.chars().any(char::is_whitespace),
            "HelpSearch invalid term"
        );
        if let Some(prior) = previous_term {
            ensure!(
                prior.encode_utf16().cmp(term.encode_utf16()).is_lt(),
                "HelpSearch vocabulary not in unique ordinal order"
            );
        }
        previous_term = Some(*term);
        let start: usize = decimal(start, "HelpSearch vocabulary byte offset")?;
        let length: usize = decimal(length, "HelpSearch vocabulary byte length")?;
        ensure!(
            start == offset && length != 0,
            "HelpSearch vocabulary ranges are not a complete consecutive partition"
        );
        offset = start
            .checked_add(length)
            .context("HelpSearch vocabulary range overflow")?;
        let mut range = index
            .postings
            .get(start..offset)
            .context("HelpSearch vocabulary range lies outside postings")?;
        let mut previous_document = 0;
        while !range.is_empty() {
            let id = read_varint(&mut range)?;
            ensure!(
                id > previous_document,
                "HelpSearch posting document is zero, duplicate or out of order"
            );
            previous_document = id;
            let document = by_id
                .get(&id)
                .context("HelpSearch posting has no document")?;
            let length = usize::try_from(read_varint(&mut range)?)?;
            ensure!(length != 0, "HelpSearch posting position stream is empty");
            let (mut stream, remaining) = range
                .split_at_checked(length)
                .context("HelpSearch position stream exceeds its term range")?;
            range = remaining;
            let mut positions = Vec::new();
            let mut position = 0u32;
            while !stream.is_empty() {
                let delta = read_varint(&mut stream)?;
                ensure!(
                    positions.is_empty() || delta != 0,
                    "HelpSearch duplicate term position"
                );
                position = position
                    .checked_add(delta)
                    .context("HelpSearch position overflow")?;
                positions.push(position);
            }
            ensure!(
                documents[*document]
                    .positions
                    .insert((*term).to_owned(), positions)
                    .is_none(),
                "HelpSearch duplicate term in one document"
            );
        }
    }
    ensure!(
        offset == index.postings.len(),
        "HelpSearch unreferenced posting bytes"
    );
    for (doc, maximum) in documents.iter().zip(expected_maximum) {
        let actual = doc.positions.values().map(Vec::len).max().unwrap_or(0);
        ensure!(
            actual == usize::try_from(maximum)?,
            "HelpSearch document maximum frequency differs from postings"
        );
    }
    Ok(documents)
}

fn decode_utf16le(bytes: &[u8]) -> Result<String> {
    ensure!(
        bytes.len().is_multiple_of(2),
        "HelpSearch UTF-16 payload has a partial code unit"
    );
    let units = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    String::from_utf16(&units).context("HelpSearch invalid UTF-16 text")
}

fn lines(text: &str) -> Result<impl Iterator<Item = &str>> {
    ensure!(
        text.is_empty() || text.ends_with("\r\n"),
        "HelpSearch partial text record"
    );
    Ok(text.split_terminator("\r\n"))
}

fn decimal<T: std::str::FromStr + ToString>(value: &str, label: &str) -> Result<T> {
    let number: T = value
        .parse()
        .ok()
        .with_context(|| format!("invalid {label}"))?;
    ensure!(number.to_string() == value, "noncanonical {label}");
    Ok(number)
}

fn fingerprint(value: &str) -> Result<[u8; 16]> {
    ensure!(
        value.len() == 40
            && value
                .as_bytes()
                .iter()
                .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
            && value.ends_with("00000000"),
        "HelpSearch unknown version fingerprint shape"
    );
    let mut bytes = [0; 16];
    for (at, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&value[at * 2..at * 2 + 2], 16)?;
    }
    ensure!(bytes != [0; 16], "HelpSearch document version is nil");
    Ok(bytes)
}

fn read_varint(input: &mut &[u8]) -> Result<u32> {
    let mut value = 0u32;
    for at in 0..5 {
        let (byte, tail) = input
            .split_first()
            .context("HelpSearch truncated variable integer")?;
        *input = tail;
        ensure!(
            at != 0 || *byte != 0,
            "HelpSearch noncanonical leading zero group"
        );
        value = value
            .checked_mul(128)
            .and_then(|number| number.checked_add(u32::from(*byte & 0x7f)))
            .context("HelpSearch variable integer exceeds u32")?;
        if *byte & 0x80 != 0 {
            return Ok(value);
        }
    }
    anyhow::bail!("HelpSearch unterminated variable integer")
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

    #[test]
    fn invalidation_retains_original_document_ids_and_repartitions_terms() {
        let docs = [
            doc(1, &[("a", &[0]), ("onlyfirst", &[1])]),
            doc(9, &[("a", &[2, 8]), ("other", &[3])]),
            doc(129, &[("other", &[0])]),
        ];
        let index = encode(&docs).unwrap();
        assert_eq!(retain_documents(&index, |_| Ok(true)).unwrap(), None);
        let retained = retain_documents(&index, |doc| Ok(doc.id != 1))
            .unwrap()
            .unwrap();
        assert_eq!(retained, encode(&docs[1..]).unwrap());
        assert_eq!(decode(&retained).unwrap(), docs[1..]);
        let mut invalid = index;
        invalid.postings.push(0x80);
        assert!(retain_documents(&invalid, |_| Ok(false)).is_err());
    }
}
