//! Selected entries are decoded once at admission. The remaining records
//! retain their physical state and never masquerade as decoded storage rows.
use super::*;
use crate::archive::decode_indexed;
use crate::overlay::{
    OverlayCodec, OverlayError, PublishOverlayError, PublishedOverlay, apply_selected,
};
use ibcmd_core::{
    artifact::StorageProfileId,
    limits::ResourceBudget,
    storage::{
        MAX_OPAQUE_STORAGE_METADATA_BYTES, MAX_STORAGE_ENTRIES, MAX_STORAGE_PAYLOAD_BYTES,
        StorageBuildError, StorageKey, StorageName, StoragePatch, StoragePatchOutcome,
        StorageProvenance,
    },
};
use ibcmd_v8::writer::write_format15_streamed;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

enum Row {
    Selected(usize),
    Packed {
        name: String,
        header: Vec<u8>,
        data: Option<Vec<u8>>,
    },
}

pub struct PackedOverlayBase {
    selected: CfArchive,
    rows: Vec<Row>,
    limits: ResourceLimits,
}

type OpenResult<T> = Result<T, Box<dyn Error + Send + Sync>>;

impl PackedOverlayBase {
    /// Retain all headers and packed bytes in TOC order. Only service rows,
    /// patch dependencies and the caller's reference inputs need plaintext.
    pub fn open(
        source: impl Read + Seek,
        limits: ResourceLimits,
        profile: StorageProfileId,
        provenance: StorageProvenance,
        patch: &StoragePatch,
        reference: impl Fn(&str) -> bool,
    ) -> OpenResult<Self> {
        let mut reader = StreamingReader::open(source, limits)?;
        if reader.index().entries.len() > MAX_STORAGE_ENTRIES {
            return Err("too many CF storage entries".into());
        }
        let mut keys = BTreeSet::from(["versions", "configinfo", "root", "version"]);
        for entry in patch.entries() {
            keys.insert(entry.target().key().as_str());
            if let StoragePatchOutcome::NeedsBase { required, .. } = entry.outcome() {
                keys.insert(required.as_str());
            }
        }
        for entry in &reader.index().entries {
            if entry.header.data_size > MAX_OPAQUE_STORAGE_METADATA_BYTES as u64
                || entry
                    .data
                    .as_ref()
                    .is_some_and(|chain| chain.data_size > MAX_STORAGE_PAYLOAD_BYTES as u64)
            {
                return Err(format!("oversized CF record {}", entry.name).into());
            }
        }
        let selected = decode_indexed(
            &mut reader,
            profile,
            provenance,
            &mut |_| PayloadEncoding::RawDeflate,
            &mut PayloadDecoder::new(limits),
            |name| keys.contains(name) || reference(name),
        )?;
        let mut retained = 0usize;
        let mut rows = Vec::with_capacity(reader.index().entries.len());
        let mut next = 0;
        for index in 0..reader.index().entries.len() {
            let entry = &reader.index().entries[index];
            let name = &entry.name;
            let record = if let Some(row) = selected.image().entries().get(next)
                && row.logical_key().as_str() == name
            {
                next += 1;
                Row::Selected(next - 1)
            } else {
                StorageKey::new(name)?;
                StorageName::new(name)?;
                let name = name.clone();
                let header = reader.read_entry_header(index)?;
                if decode_header_name(&header)? != name {
                    return Err(format!("CF header changed: {name}").into());
                }
                let data = reader.read_entry_data(index)?;
                Row::Packed { name, header, data }
            };
            check_retained(&record, selected.image(), &mut retained, limits)?;
            rows.push(record);
        }
        Ok(Self {
            selected,
            rows,
            limits,
        })
    }

    pub fn has_service(&self, key: &str) -> bool {
        self.selected.entry(key).is_some()
    }

    pub fn publish(
        self,
        patch: &StoragePatch,
        codec: &mut impl OverlayCodec,
        destination: &Path,
    ) -> Result<PublishedOverlay, PublishOverlayError> {
        let Self {
            selected,
            rows,
            limits,
        } = self;
        let (metadata, base) = selected.into_parts();
        let started = std::time::Instant::now();
        let remaining = rows
            .iter()
            .filter_map(|row| match row {
                Row::Packed {
                    name,
                    data: Some(bytes),
                    ..
                } => Some((name.as_str(), bytes.as_slice())),
                _ => None,
            })
            .collect::<BTreeMap<_, _>>();
        let (image, mut overlay) = apply_selected(base, &remaining, patch, codec, limits)
            .map_err(PublishOverlayError::Overlay)?;
        let mut retained = 0usize;
        for row in &rows {
            check_retained(row, &image, &mut retained, limits)
                .map_err(|reason| PublishOverlayError::Overlay(OverlayError::Storage(reason)))?;
        }
        let applied = std::time::Instant::now();
        let entries = project(&rows, &image, limits)
            .map_err(AtomicRepackError::Write)
            .map_err(PublishOverlayError::Publication)?;
        let mut digest = Sha256::new();
        let publication = publish_checked(
            destination,
            |output| write(&mut HashWriter(output, &mut digest), &metadata, &entries),
            |file| validate(file, &metadata, &entries, limits),
        )
        .map_err(PublishOverlayError::Publication)?;
        if std::env::var("IBCMD_RS_PROFILE_NATIVE_INVENTORY").is_ok_and(|v| v == "1") {
            eprintln!(
                "cf overlay container: selected={} copied={} apply_ms={} publish_ms={}",
                image.len(),
                rows.len() - image.len(),
                applied.duration_since(started).as_millis(),
                applied.elapsed().as_millis()
            );
        }
        overlay.preserved_entries += rows.len() - image.len();
        overlay.base_entries = rows.len();
        overlay.output_entries = rows.len();
        overlay.schema_version = 2;
        overlay.output_archive_sha256 = Some(format!("{:x}", digest.finalize()));
        Ok(PublishedOverlay {
            overlay,
            publication,
        })
    }
}

fn check_retained(
    row: &Row,
    image: &StorageImage,
    total: &mut usize,
    limits: ResourceLimits,
) -> Result<(), StorageBuildError> {
    let size = match row {
        Row::Packed { name, header, data } => name
            .len()
            .saturating_add(header.len())
            .saturating_add(data.as_ref().map_or(0, Vec::len)),
        Row::Selected(index) => image.entries()[*index].retained_byte_len()?,
    };
    *total = total.saturating_add(size);
    let maximum = limits.max_retained_bytes_usize();
    if *total > maximum {
        return Err(StorageBuildError::ImageRetainedBytesExceeded {
            maximum,
            actual: *total,
        });
    }
    Ok(())
}

struct HashWriter<'a, W>(&'a mut W, &'a mut Sha256);

impl<W: Write> Write for HashWriter<'_, W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let written = self.0.write(buf)?;
        self.1.update(&buf[..written]);
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

struct Record<'a> {
    name: &'a str,
    header: &'a [u8],
    data: Option<&'a [u8]>,
}

fn project<'a>(
    rows: &'a [Row],
    image: &'a StorageImage,
    limits: ResourceLimits,
) -> Result<Vec<Record<'a>>, CfWriteError> {
    let mut budget = ResourceBudget::new(limits);
    let mut records = Vec::with_capacity(rows.len());
    for (index, row) in rows.iter().enumerate() {
        let record = match row {
            Row::Packed { name, header, data } => Record {
                name,
                header,
                data: data.as_deref(),
            },
            Row::Selected(selected) => {
                let entry = &image.entries()[*selected];
                let name = entry.logical_key().as_str();
                let header = entry.raw_header();
                if decode_header_name(header).as_deref() != Ok(name) {
                    return Err(CfWriteError::PhysicalIdentity {
                        index,
                        name: name.to_owned(),
                        reason: "changed CF header name",
                    });
                }
                let state = CfEntryAttributes::decode(entry.attributes())
                    .map_err(|source| CfWriteError::Attributes {
                        index,
                        name: name.to_owned(),
                        source,
                    })?
                    .data_state();
                let data = if state == CfDataState::Absent {
                    if !entry.packed_payload().is_empty() {
                        return Err(CfWriteError::AbsentPayload {
                            index,
                            name: name.to_owned(),
                        });
                    }
                    None
                } else {
                    budget
                        .record_payload(
                            entry.payloads().packed().byte_len(),
                            entry.payloads().unpacked().byte_len(),
                            true,
                        )
                        .map_err(|source| CfWriteError::PayloadDecode {
                            index,
                            name: name.to_owned(),
                            source: source.into(),
                        })?;
                    Some(entry.packed_payload())
                };
                Record { name, header, data }
            }
        };
        records.push(record);
    }
    Ok(records)
}

fn write(
    output: &mut impl Write,
    metadata: &CfArchiveMetadata,
    entries: &[Record<'_>],
) -> Result<CfWriteReport, CfWriteError> {
    let elements = entries
        .iter()
        .map(|entry| {
            Format16Element::preserved(
                entry.header.to_vec(),
                entry.data.map(Format16Payload::from_bytes),
            )
        })
        .collect();
    let mut doc = Format16Document::new(metadata.storage_version(), elements);
    doc.page_size = metadata.page_size();
    doc.reserved = metadata.reserved();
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
        entries_written: entries.len(),
    })
}

fn validate(
    file: File,
    metadata: &CfArchiveMetadata,
    expected: &[Record<'_>],
    limits: ResourceLimits,
) -> Result<RepackValidationReport, RepackValidationError> {
    let mut reader = StreamingReader::open(file, limits).map_err(RepackValidationError::Reader)?;
    validate_layout(&mut reader, metadata)?;
    if reader.index().entries.len() != expected.len() {
        return Err(RepackValidationError::EntryCountMismatch {
            expected: expected.len(),
            actual: reader.index().entries.len(),
        });
    }
    for (index, record) in expected.iter().enumerate() {
        if reader.index().entries[index].name != record.name {
            return Err(entry_mismatch(index, record.name, "logical_name"));
        }
        if reader
            .read_entry_header(index)
            .map_err(RepackValidationError::Reader)?
            != record.header
        {
            return Err(entry_mismatch(index, record.name, "raw_header"));
        }
        if reader
            .read_entry_data(index)
            .map_err(RepackValidationError::Reader)?
            .as_deref()
            != record.data
        {
            return Err(entry_mismatch(index, record.name, "packed_payload"));
        }
    }
    Ok(RepackValidationReport {
        revision: metadata.revision(),
        entries_validated: expected.len(),
    })
}
