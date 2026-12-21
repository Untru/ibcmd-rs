//! Versions-bearing CF overlays. Only edited entries and their service row
//! enter StorageImage. Unchanged page chains are verified, streamed verbatim
//! and checked against their packed hashes after reopening the candidate.

use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, BufReader},
};

use super::*;
use crate::{
    archive::decode_indexed,
    overlay::{OverlayCodec, apply_overlay},
};
use ibcmd_core::{
    artifact::StorageProfileId,
    storage::{
        MAX_OPAQUE_STORAGE_METADATA_BYTES, MAX_STORAGE_ENTRIES, MAX_STORAGE_PAYLOAD_BYTES,
        StorageKey, StorageName, StoragePatch, StorageProvenance,
    },
};
use ibcmd_v8::{
    reader::{ChainIndex, PageIndex},
    writer::write_format15_streamed,
};
use sha2::{Digest, Sha256};

type StreamResult<T> = Result<T, Box<dyn Error + Send + Sync>>;

/// A chain borrows one open file for the whole traversal, even when the
/// source has thousands of entries. Page offsets exclude headers and padding.
struct Chain<'a> {
    file: &'a File,
    pages: &'a [PageIndex],
    offset: u64,
}

impl<'a> Chain<'a> {
    fn new(file: &'a File, chain: &'a ChainIndex) -> Self {
        Self {
            file,
            pages: &chain.pages,
            offset: 0,
        }
    }
}

impl Read for Chain<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while let Some(page) = self.pages.first() {
            if self.offset == page.data_length {
                self.pages = &self.pages[1..];
                self.offset = 0;
                continue;
            }
            if self.offset == 0 {
                self.file.seek(SeekFrom::Start(page.payload_offset))?;
            }
            let n = (page.data_length - self.offset).min(buf.len() as u64) as usize;
            self.file.read_exact(&mut buf[..n])?;
            self.offset += n as u64;
            return Ok(n);
        }
        Ok(0)
    }
}

struct HashingReader<'a> {
    chain: Chain<'a>,
    digest: Sha256,
}

impl Read for HashingReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.chain.read(buf)?;
        self.digest.update(&buf[..n]);
        Ok(n)
    }
}

fn verify_chain(
    file: &File,
    chain: &ChainIndex,
    decoder: &mut PayloadDecoder,
) -> Result<[u8; 32], PayloadDecodeError> {
    let mut source = HashingReader {
        chain: Chain::new(file, chain),
        digest: Sha256::new(),
    };
    decoder.verify_raw_reader(BufReader::new(&mut source), chain.data_size)?;
    Ok(source.digest.finalize().into())
}

pub(crate) struct Expected {
    pub(crate) header: Vec<u8>,
    pub(crate) packed: Option<(u64, [u8; 32])>,
}

/// Apply a raw-DEFLATE module overlay to a versions-bearing CF. Returns
/// false without writing for other containers (notably configinfo-only CFE).
pub fn try_publish_streamed_overlay(
    file: &File,
    destination: &Path,
    source_profile: StorageProfileId,
    patch: &StoragePatch,
    codec: &mut impl OverlayCodec,
    limits: ResourceLimits,
) -> StreamResult<bool> {
    let mut reader = StreamingReader::open(file, limits)?;
    if reader.index().entry("versions").is_none() {
        return Ok(false);
    }
    if reader.index().entries.len() > MAX_STORAGE_ENTRIES {
        return Err("too many CF storage entries".into());
    }
    let mut keys = BTreeSet::new();
    for entry in patch.entries() {
        keys.insert(entry.target().key().as_str());
        if let ibcmd_core::storage::StoragePatchOutcome::NeedsBase { required, .. } =
            entry.outcome()
        {
            keys.insert(required.as_str());
        }
    }
    keys.insert("versions");
    for entry in &reader.index().entries {
        if entry.header.data_size > MAX_OPAQUE_STORAGE_METADATA_BYTES as u64 {
            return Err("oversized CF entry header".into());
        }
        if keys.contains(entry.name.as_str())
            && entry
                .data
                .as_ref()
                .is_some_and(|chain| chain.data_size > MAX_STORAGE_PAYLOAD_BYTES as u64)
        {
            return Err(
                format!("editable CF payload exceeds storage limit: {}", entry.name).into(),
            );
        }
    }
    let mut decoder = PayloadDecoder::new(limits);
    let selected = decode_indexed(
        &mut reader,
        source_profile,
        StorageProvenance::new("cf load base")?,
        &mut |_| PayloadEncoding::RawDeflate,
        &mut decoder,
        |key| keys.contains(key),
    )?;
    let (image, _) = apply_overlay(selected.image(), patch, codec, limits)?;
    let replacements = project_entries(&image, limits)?
        .into_iter()
        .map(|entry| (entry.entry.logical_key().as_str(), entry))
        .collect::<BTreeMap<_, _>>();
    let mut expected = Vec::new();
    for index in 0..reader.index().entries.len() {
        let header = reader.read_entry_header(index)?;
        let entry = &reader.index().entries[index];
        StorageKey::new(&entry.name)?;
        StorageName::new(&entry.name)?;
        if decode_header_name(&header)? != entry.name {
            return Err(format!("CF header changed: {}", entry.name).into());
        }
        let packed = if let Some(replacement) = replacements.get(entry.name.as_str()) {
            if header != replacement.entry.raw_header() {
                return Err("overlay changed a CF header".into());
            }
            let bytes = replacement.entry.packed_payload();
            (replacement.state == CfDataState::Present)
                .then(|| (bytes.len() as u64, Sha256::digest(bytes).into()))
        } else if let Some(chain) = &entry.data {
            let digest = verify_chain(file, chain, &mut decoder)
                .map_err(|error| format!("invalid CF entry {}: {error}", entry.name))?;
            Some((chain.data_size, digest))
        } else {
            None
        };
        expected.push(Expected { header, packed });
    }
    let elements = reader
        .index()
        .entries
        .iter()
        .zip(&expected)
        .map(|(entry, expected)| {
            let data = if let Some(replacement) = replacements.get(entry.name.as_str()) {
                (replacement.state == CfDataState::Present)
                    .then(|| Format16Payload::from_bytes(replacement.entry.packed_payload()))
            } else {
                entry.data.as_ref().map(|chain| {
                    Format16Payload::from_reader(chain.data_size, Chain::new(file, chain))
                })
            };
            Format16Element::preserved(expected.header.clone(), data)
        })
        .collect();
    let metadata = selected.metadata();
    let mut doc = Format16Document::new(metadata.storage_version(), elements);
    doc.page_size = metadata.page_size();
    doc.reserved = metadata.reserved();
    publish_checked(
        destination,
        |output| {
            let bytes_written = match metadata.revision() {
                Revision::Format15 => write_format15_streamed(output, doc)?.bytes_written,
                Revision::Format16 => write_format16_archive(
                    output,
                    &PreambleMode::preserve(metadata.raw_preamble().to_vec())?,
                    &mut doc,
                )?
                .bytes_written(),
            };

            Ok(CfWriteReport {
                revision: metadata.revision(),
                bytes_written,
                entries_written: expected.len(),
            })
        },
        |output| validate(&output, metadata, &expected, limits),
    )?;
    Ok(true)
}

fn validate(
    file: &File,
    metadata: &CfArchiveMetadata,
    expected: &[Expected],
    limits: ResourceLimits,
) -> Result<RepackValidationReport, RepackValidationError> {
    let mut reader = StreamingReader::open(file, limits).map_err(RepackValidationError::Reader)?;
    validate_layout(&mut reader, metadata)?;
    validate_entries(file, &mut reader, expected, limits)
}

pub(crate) fn validate_entries(
    file: &File,
    reader: &mut StreamingReader<&File>,
    expected: &[Expected],
    limits: ResourceLimits,
) -> Result<RepackValidationReport, RepackValidationError> {
    if reader.index().entries.len() != expected.len() {
        return Err(RepackValidationError::EntryCountMismatch {
            expected: expected.len(),
            actual: reader.index().entries.len(),
        });
    }
    let mut decoder = PayloadDecoder::new(limits);
    for (index, want) in expected.iter().enumerate() {
        let header = reader
            .read_entry_header(index)
            .map_err(RepackValidationError::Reader)?;
        let entry = &reader.index().entries[index];
        if header != want.header {
            return Err(entry_mismatch(index, &entry.name, "raw_header"));
        }
        match (&entry.data, want.packed) {
            (None, None) => {}
            (Some(chain), Some((length, digest))) if length == chain.data_size => {
                let actual = verify_chain(file, chain, &mut decoder).map_err(|source| {
                    RepackValidationError::PayloadDecode {
                        index,
                        name: entry.name.clone(),
                        source,
                    }
                })?;
                if actual != digest {
                    return Err(entry_mismatch(index, &entry.name, "packed_sha256"));
                }
            }
            _ => return Err(entry_mismatch(index, &entry.name, "data_state")),
        }
    }
    Ok(RepackValidationReport {
        revision: reader.index().revision,
        entries_validated: expected.len(),
    })
}
