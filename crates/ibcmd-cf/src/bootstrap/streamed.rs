//! File-backed raw-DEFLATE rows for ordinary configuration bootstrap.
//! Rows share one spool in writer order. No raw, Base64 or packed body is
//! materialized in the storage image.

use super::*;
use crate::writer::streamed::{Expected, validate_entries};
use flate2::{Compression, write::DeflateEncoder};
use ibcmd_core::storage::MAX_STORAGE_ENTRIES;
use ibcmd_v8::reader::StreamingReader;
use std::{collections::BTreeMap, io};

pub(super) struct PackedRow<'a> {
    pub(super) key: StorageKey,
    spool: &'a File,
    length: u64,
    digest: Sha256Digest,
}

impl PackedRow<'_> {
    pub(super) fn payload(&self) -> Format16Payload<'_> {
        Format16Payload::from_reader(self.length, self.spool.take(self.length))
    }
}

/// Compile additional raw bodies into one guarded temporary file and publish
/// them together with the in-memory patch. The writer supplies native plain
/// bytes, including any framing. Compression and verification belong here.
pub fn publish_bootstrap_with_streams<T>(
    patch: StoragePatch,
    profile: BootstrapCfProfile,
    destination: &Path,
    minimum_budget_bytes: u64,
    bodies: BTreeMap<StorageKey, T>,
    encode: impl Fn(T, &mut dyn Write) -> io::Result<()>,
) -> Result<AtomicBootstrapReport, BootstrapError> {
    let ordinary_bytes: u64 = patch
        .entries()
        .iter()
        .filter_map(|entry| entry.outcome().compiled_payload())
        .map(|payload| payload.byte_len())
        .sum();
    let limits = |total: u64| ResourceLimits::for_input_bytes(total.max(minimum_budget_bytes));
    if bodies.is_empty() {
        return publish_bootstrap_patch_new(patch, profile, destination, limits(ordinary_bytes));
    }
    if profile.extension
        || patch
            .entries()
            .iter()
            .any(|entry| bodies.contains_key(entry.target().key()))
    {
        return Err(BootstrapError::InvalidPackageLayout {
            reason: "streamed rows require distinct keys in an ordinary configuration",
        });
    }
    let count = patch.len() + bodies.len();
    if count > MAX_STORAGE_ENTRIES {
        return Err(BootstrapError::Storage(StorageBuildError::TooManyEntries {
            maximum: MAX_STORAGE_ENTRIES,
            actual: count,
        }));
    }

    let (path, temporary) = create_temporary(destination)?;
    let mut custody = UncheckedPublication;
    let mut guard = TemporaryGuard::new(path, &mut custody);
    // Close the handle before the guard removes its path, including on unwind.
    let spool = temporary;
    guard.bind(&spool).map_err(BootstrapError::Storage)?;
    let mut cursor = &spool;
    let mut rows = Vec::with_capacity(bodies.len());
    let mut offset = 0;
    for (key, body) in bodies {
        let mut encoder = DeflateEncoder::new(&mut cursor, Compression::default());
        encode(body, &mut encoder).map_err(|e| atomic_io("encode streamed CF body", e))?;
        encoder
            .finish()
            .map_err(|e| atomic_io("finish streamed CF body", e))?;
        let end = cursor
            .stream_position()
            .map_err(|e| atomic_io("measure streamed CF body", e))?;
        let length = end - offset;
        cursor
            .seek(SeekFrom::Start(offset))
            .map_err(|e| atomic_io("seek streamed CF body", e))?;
        let digest =
            Sha256Digest::for_exact_reader_checked(&mut cursor, length, &mut || Ok(()), |e| {
                atomic_io("digest streamed CF body", e)
            })?;
        rows.push(PackedRow {
            key,
            spool: &spool,
            length,
            digest,
        });
        offset = end;
    }
    cursor
        .rewind()
        .map_err(|e| atomic_io("rewind streamed CF bodies", e))?;
    let limits = limits(ordinary_bytes + offset);
    let artifact = assemble_bootstrap_artifact(patch, profile, limits)?;
    let report = publish_artifact(
        &artifact,
        &rows,
        destination,
        limits,
        SourceOperationPolicy::Bounded,
        &mut || Ok(()),
        &mut UncheckedPublication,
    )?;
    if let Some(warning) = report.cleanup_warning {
        return Err(BootstrapError::PublishedCleanup(warning));
    }
    Ok(report.receipt)
}

pub(super) fn validate(
    file: &File,
    artifact: &BootstrapArtifact,
    streams: &[PackedRow<'_>],
    limits: ResourceLimits,
) -> Result<BootstrapValidationReport, BootstrapError> {
    let mut reader = StreamingReader::open(file, limits)
        .map_err(crate::archive::ArchiveDecodeError::Reader)
        .map_err(BootstrapError::Reopen)?;
    let metadata = crate::archive::read_metadata(&mut reader).map_err(BootstrapError::Reopen)?;
    validate_layout(&metadata, &artifact.profile)?;
    let expected = artifact
        .image
        .entries()
        .iter()
        .map(|entry| {
            let payload = entry.payloads().packed();
            Expected {
                header: entry.raw_header().to_vec(),
                packed: Some((payload.byte_len(), *payload.sha256().as_bytes())),
            }
        })
        .chain(streams.iter().map(|row| Expected {
            header: make_element_header(row.key.as_str()),
            packed: Some((row.length, *row.digest.as_bytes())),
        }))
        .collect::<Vec<_>>();
    let report = validate_entries(file, &mut reader, &expected, limits)
        .map_err(BootstrapError::StreamedValidation)?;
    Ok(BootstrapValidationReport {
        revision: report.revision,
        entries_validated: report.entries_validated,
    })
}
