//! Base-free assembly and atomic publication of a new CF archive.
//!
//! The input is a completely compiled neutral [`StoragePatch`].  No base CF,
//! platform executable, EDT/JVM component, or opaque container template is
//! consulted.  Patch preflight and payload decoding finish before an output
//! file is created.

use std::{
    error::Error,
    ffi::OsString,
    fmt,
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use ibcmd_core::{
    artifact::StorageProfileId,
    limits::ResourceLimits,
    source_policy::SourceOperationPolicy,
    storage::{
        CompressionKind, MultipartIdentity, OpaqueStorageMetadata, Sha256Digest, StorageBuildError,
        StorageEntry, StorageImage, StorageKey, StorageName, StorageOrigin, StoragePatch,
        StoragePatchBuildError, StoragePatchOperationError, StoragePatchPreflightError,
        StoragePayloads, StorageProvenance,
    },
};
use ibcmd_v8::{
    format::Revision,
    format15, format16,
    writer::{
        Format16Document, Format16Element, Format16Payload, make_element_header,
        make_element_header_checked, write_format15_streamed,
    },
};

use crate::{
    archive::{
        CfArchiveMetadata, CfDataState, CfEntryAttributes, CfEntryAttributesError,
        decode_archive_uniform, decode_packed_archive_with_policy,
    },
    payload::{PayloadDecodeError, PayloadDecoder, PayloadEncoding},
    preamble::{
        Format16ArchiveWriterError, PreambleMode, SemanticPreamble, SemanticPreambleEntry,
        write_format16_archive,
    },
    writer::CfWriteReport,
};

mod streamed;
pub use streamed::publish_bootstrap_with_streams;

const TEMPORARY_ATTEMPTS: u32 = 1_024;
const REQUIRED_SPECIAL_ENTRIES: [&str; 3] = ["root", "version", "versions"];

/// Independent physical-container coordinates for a new CF artifact.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BootstrapCfProfile {
    revision: Revision,
    extension: bool,
    page_size: u32,
    storage_version: u32,
    reserved: u32,
    storage_profile: StorageProfileId,
}

impl BootstrapCfProfile {
    /// Creates the conservative clean-room layout used by the standalone
    /// bootstrap path.  Container revision is deliberately independent from
    /// XML dialect and platform-build profile.
    pub fn new(
        revision: Revision,
        storage_version: u32,
        storage_profile: StorageProfileId,
    ) -> Self {
        let page_size = match revision {
            Revision::Format15 => format15::DEFAULT_PAGE_SIZE,
            Revision::Format16 => format16::DEFAULT_PAGE_SIZE,
        };
        Self {
            revision,
            extension: false,
            page_size,
            storage_version,
            reserved: 0,
            storage_profile,
        }
    }

    /// Selects the CFE package contract: configinfo, with no ordinary CF service rows.
    #[must_use]
    pub const fn with_extension(mut self) -> Self {
        self.extension = true;
        self
    }

    /// Overrides the independently selected physical page size.
    #[must_use]
    pub const fn with_page_size(mut self, page_size: u32) -> Self {
        self.page_size = page_size;
        self
    }

    /// Overrides the retained container reserved word.
    #[must_use]
    pub const fn with_reserved(mut self, reserved: u32) -> Self {
        self.reserved = reserved;
        self
    }

    #[must_use]
    pub const fn revision(&self) -> Revision {
        self.revision
    }

    #[must_use]
    pub const fn page_size(&self) -> u32 {
        self.page_size
    }

    #[must_use]
    pub const fn storage_version(&self) -> u32 {
        self.storage_version
    }

    #[must_use]
    pub const fn reserved(&self) -> u32 {
        self.reserved
    }

    #[must_use]
    pub const fn storage_profile(&self) -> &StorageProfileId {
        &self.storage_profile
    }
}

/// A complete, preflighted image ready for deterministic CF serialization.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BootstrapArtifact {
    profile: BootstrapCfProfile,
    image: StorageImage,
}

impl BootstrapArtifact {
    #[must_use]
    pub const fn profile(&self) -> &BootstrapCfProfile {
        &self.profile
    }

    #[must_use]
    pub const fn image(&self) -> &StorageImage {
        &self.image
    }
}

/// Converts an all-compiled patch into a complete ordered storage image.
///
/// The raw-DEFLATE payload of every target is decoded under shared resource
/// limits before the returned artifact can be written.  Blocked, multipart,
/// malformed, or special-entry-incomplete patches fail closed.
pub fn assemble_bootstrap_artifact(
    patch: StoragePatch,
    profile: BootstrapCfProfile,
    limits: ResourceLimits,
) -> Result<BootstrapArtifact, BootstrapError> {
    assemble_bootstrap_artifact_with_policy(
        patch,
        profile,
        limits,
        SourceOperationPolicy::Bounded,
        &mut || Ok(()),
    )
}

pub fn assemble_bootstrap_artifact_with_policy(
    patch: StoragePatch,
    profile: BootstrapCfProfile,
    limits: ResourceLimits,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<BootstrapArtifact, BootstrapError> {
    check().map_err(BootstrapError::Storage)?;
    if profile.page_size == 0 {
        return Err(BootstrapError::ZeroPageSize);
    }
    if policy == SourceOperationPolicy::Bounded {
        patch.preflight().map_err(BootstrapError::PatchBlocked)?;
    } else {
        patch
            .preflight_checked(check)
            .map_err(patch_operation_error)?;
    }
    if profile.extension && profile.revision != Revision::Format15 {
        return Err(BootstrapError::InvalidPackageLayout {
            reason: "CFE bootstrap requires format15",
        });
    }
    require_special_entries(&patch, profile.extension, check)?;

    let address_bytes = match profile.revision {
        Revision::Format15 => format15::ELEMENT_ADDRESS_SIZE,
        Revision::Format16 => format16::ELEMENT_ADDRESS_SIZE,
    };
    let origin_profile = profile.storage_profile.clone();
    let mut decoder = PayloadDecoder::with_policy(limits, policy);
    let mut entries = Vec::new();
    reserve_entries(
        &mut entries,
        patch.len(),
        policy,
        "CF bootstrap storage image",
    )?;
    let compiled = if policy == SourceOperationPolicy::Bounded {
        patch
            .into_compiled()
            .map_err(BootstrapError::PatchBlocked)?
    } else {
        patch
            .into_compiled_checked(check)
            .map_err(patch_operation_error)?
    };
    for (index, compiled) in compiled.into_iter().enumerate() {
        check().map_err(BootstrapError::Storage)?;
        let (target, payload) = compiled.into_parts();
        let key = target.key().as_str();
        if target.multipart() != MultipartIdentity::single() {
            return Err(BootstrapError::MultipartTarget {
                index,
                key: key.to_owned(),
                part_index: target.multipart().part_index(),
                part_count: target.multipart().part_count(),
            });
        }
        let unpacked = decoder
            .decode_with_check(PayloadEncoding::RawDeflate, payload.bytes(), check)
            .map_err(|source| BootstrapError::Payload {
                index,
                key: key.to_owned(),
                source,
            })?
            .into_bytes();
        let attributes = CfEntryAttributes::new(CfDataState::Present, vec![0; address_bytes])
            .map_err(BootstrapError::Attributes)?
            .encode();
        let name =
            StorageName::new_with_policy(key, policy, check).map_err(BootstrapError::Storage)?;
        let key_name =
            StorageKey::new_with_policy(key, policy, check).map_err(BootstrapError::Storage)?;
        let (metadata, payloads, provenance) = if policy == SourceOperationPolicy::Source {
            (
                OpaqueStorageMetadata::from_owned_with_policy(
                    attributes,
                    make_element_header_checked(key)
                        .map_err(|error| writer15_error(error, policy))?,
                    policy,
                    check,
                )
                .map_err(BootstrapError::Storage)?,
                StoragePayloads::from_owned_packed(payload, unpacked, check)
                    .map_err(BootstrapError::Storage)?,
                target
                    .provenance()
                    .try_clone_owned(check)
                    .map_err(BootstrapError::Storage)?,
            )
        } else {
            (
                OpaqueStorageMetadata::new(attributes, make_element_header(key))
                    .map_err(BootstrapError::Storage)?,
                StoragePayloads::new(payload.bytes().to_vec(), unpacked)
                    .map_err(BootstrapError::Storage)?,
                target.provenance().clone(),
            )
        };
        let entry = StorageEntry::new(
            name,
            key_name,
            MultipartIdentity::single(),
            metadata,
            payloads,
            CompressionKind::raw_deflate(),
            StorageOrigin::new(origin_profile.clone(), provenance),
        )
        .map_err(BootstrapError::Storage)?;
        entries.push(entry);
    }
    // The image holds packed and unpacked payloads of every entry; its
    // budget follows what it holds (an ERP-sized tree passes the 512 MiB
    // floor) instead of refusing a tree the patch already accepted.
    let image = if policy == SourceOperationPolicy::Source {
        StorageImage::from_owned_entries(entries, check).map_err(BootstrapError::Storage)?
    } else {
        let retained: usize = entries
            .iter()
            .map(|entry| {
                entry.payloads().packed().bytes().len() + entry.payloads().unpacked().bytes().len()
            })
            .sum();
        StorageImage::with_retained_byte_limit(entries, retained.saturating_mul(2))
            .map_err(BootstrapError::Storage)?
    };
    check().map_err(BootstrapError::Storage)?;
    Ok(BootstrapArtifact { profile, image })
}

fn require_special_entries(
    patch: &StoragePatch,
    extension: bool,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<(), BootstrapError> {
    let mut present = [false; 4];
    let names = ["root", "version", "versions", "configinfo"];
    for entry in patch.entries() {
        check().map_err(BootstrapError::Storage)?;
        for (name, has) in names.iter().zip(&mut present) {
            *has |= entry.target().key().as_str() == *name;
        }
    }
    let has = |name: &str| {
        names
            .iter()
            .zip(present)
            .any(|(key, found)| *key == name && found)
    };
    if extension && REQUIRED_SPECIAL_ENTRIES.iter().any(|name| has(name))
        || !extension && has("configinfo")
    {
        return Err(BootstrapError::InvalidPackageLayout {
            reason: "ordinary CF service rows and CFE configinfo cannot be mixed",
        });
    }
    let required_entries: &[&str] = if extension {
        &["configinfo"]
    } else {
        &REQUIRED_SPECIAL_ENTRIES
    };
    for &required in required_entries {
        if !has(required) {
            return Err(BootstrapError::MissingSpecialEntry { key: required });
        }
    }
    Ok(())
}

fn patch_operation_error(error: StoragePatchOperationError) -> BootstrapError {
    match error {
        StoragePatchOperationError::Blocked(error) => BootstrapError::PatchBlocked(error),
        StoragePatchOperationError::Build(error) => BootstrapError::PatchBuild(error),
    }
}

fn reserve_entries<T>(
    entries: &mut Vec<T>,
    count: usize,
    policy: SourceOperationPolicy,
    resource: &'static str,
) -> Result<(), BootstrapError> {
    if policy == SourceOperationPolicy::Source {
        entries.try_reserve_exact(count).map_err(|error| {
            BootstrapError::Storage(StorageBuildError::AllocationFailed {
                resource,
                reason: error.to_string(),
            })
        })?;
    } else {
        entries.reserve_exact(count);
    }
    Ok(())
}

/// Serializes a preflighted artifact without consulting a base CF.
pub fn write_bootstrap_artifact<W: Write>(
    target: &mut W,
    artifact: &BootstrapArtifact,
) -> Result<CfWriteReport, BootstrapError> {
    write_bootstrap_artifact_with_policy(
        target,
        artifact,
        SourceOperationPolicy::Bounded,
        &mut || Ok(()),
    )
}

pub fn write_bootstrap_artifact_with_policy<W: Write>(
    target: &mut W,
    artifact: &BootstrapArtifact,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<CfWriteReport, BootstrapError> {
    write_artifact(target, artifact, &[], policy, check)
}

fn write_artifact<W: Write>(
    target: &mut W,
    artifact: &BootstrapArtifact,
    streams: &[streamed::PackedRow<'_>],
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<CfWriteReport, BootstrapError> {
    check().map_err(BootstrapError::Storage)?;
    let mut elements = Vec::new();
    reserve_entries(
        &mut elements,
        artifact.image.entries().len() + streams.len(),
        policy,
        "CF bootstrap elements",
    )?;
    for entry in artifact.image.entries() {
        elements.push(Format16Element::preserved(
            copy_bytes(entry.raw_header(), policy, check)?,
            Some(Format16Payload::from_bytes(entry.packed_payload())),
        ));
    }
    for row in streams {
        elements.push(Format16Element::named(
            row.key.as_str(),
            Some(row.payload()),
        ));
    }
    let mut document = Format16Document::new(artifact.profile.storage_version, elements);
    document.page_size = artifact.profile.page_size;
    document.reserved = artifact.profile.reserved;
    let revision = artifact.profile.revision;
    let entries_written = document.elements.len();
    let bytes_written = with_checked_write(target, policy, check, |mut target| match revision {
        Revision::Format15 => write_format15_streamed(&mut target, document)
            .map(|report| report.bytes_written)
            .map_err(|error| writer15_error(error, policy)),
        Revision::Format16 => {
            let mut preamble = SemanticPreamble::new(
                artifact.profile.storage_version,
                REQUIRED_SPECIAL_ENTRIES
                    .into_iter()
                    .map(|name| SemanticPreambleEntry::new(name, None))
                    .collect(),
            );
            preamble.page_size = format15::DEFAULT_PAGE_SIZE;
            preamble.reserved = artifact.profile.reserved;
            write_format16_archive(
                &mut target,
                &PreambleMode::generate(preamble),
                &mut document,
            )
            .map(|report| report.bytes_written())
            .map_err(|error| writer16_error(error, policy))
        }
    })?;
    Ok(CfWriteReport {
        revision,
        bytes_written,
        entries_written,
    })
}

fn copy_bytes(
    bytes: &[u8],
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<Vec<u8>, BootstrapError> {
    if policy == SourceOperationPolicy::Bounded {
        return Ok(bytes.to_vec());
    }
    check().map_err(BootstrapError::Storage)?;
    let mut result = Vec::new();
    reserve_entries(
        &mut result,
        bytes.len(),
        policy,
        "CF bootstrap writer buffer",
    )?;
    for chunk in bytes.chunks(8192) {
        check().map_err(BootstrapError::Storage)?;
        result.extend_from_slice(chunk);
    }
    Ok(result)
}

fn writer_allocation(resource: &'static str, reason: String) -> BootstrapError {
    BootstrapError::Storage(StorageBuildError::AllocationFailed { resource, reason })
}

fn writer15_error(
    error: ibcmd_v8::writer::WriterError,
    policy: SourceOperationPolicy,
) -> BootstrapError {
    if policy == SourceOperationPolicy::Source
        && matches!(
            &error,
            ibcmd_v8::writer::WriterError::Io {
                kind: std::io::ErrorKind::OutOfMemory,
                ..
            }
        )
    {
        writer_allocation("Format15 bootstrap writer", error.to_string())
    } else {
        BootstrapError::Format15(error)
    }
}
fn writer16_error(
    error: Format16ArchiveWriterError,
    policy: SourceOperationPolicy,
) -> BootstrapError {
    if policy == SourceOperationPolicy::Source
        && matches!(
            &error,
            Format16ArchiveWriterError::Primary(ibcmd_v8::writer::Format16WriterError::Io {
                kind: std::io::ErrorKind::OutOfMemory,
                ..
            }) | Format16ArchiveWriterError::Preamble(crate::preamble::PreambleError::Writer(
                ibcmd_v8::writer::WriterError::Io {
                    kind: std::io::ErrorKind::OutOfMemory,
                    ..
                }
            )) | Format16ArchiveWriterError::Output {
                kind: std::io::ErrorKind::OutOfMemory
            }
        )
    {
        writer_allocation("Format16 bootstrap writer", error.to_string())
    } else {
        BootstrapError::Format16(error)
    }
}

struct CheckedWriter<'a, W> {
    target: &'a mut W,
    check: &'a mut dyn FnMut() -> Result<(), StorageBuildError>,
    failure: Option<StorageBuildError>,
}
impl<W: Write> Write for CheckedWriter<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.failure.is_none() {
            self.failure = (self.check)().err();
        }
        if self.failure.is_some() {
            // Never return Interrupted here: Write::write_all retries that
            // kind. The first typed cause is latched and recovered below.
            return Err(std::io::Error::other("checked bootstrap write refused"));
        }
        self.target.write(&bytes[..bytes.len().min(8192)])
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.target.flush()
    }
}

fn with_checked_write<W: Write, T>(
    target: &mut W,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    write: impl FnOnce(&mut dyn Write) -> Result<T, BootstrapError>,
) -> Result<T, BootstrapError> {
    if policy == SourceOperationPolicy::Bounded {
        return write(target);
    }
    let mut writer = CheckedWriter {
        target,
        check,
        failure: None,
    };
    let result = write(&mut writer);
    if let Some(error) = writer.failure {
        return Err(BootstrapError::Storage(error));
    }
    let value = result?;
    (writer.check)().map_err(BootstrapError::Storage)?;
    Ok(value)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BootstrapValidationReport {
    pub revision: Revision,
    pub entries_validated: usize,
}

/// Reopens a generated artifact and proves exact ordered payload coverage.
pub fn validate_bootstrap_artifact<R: Read + Seek>(
    source: R,
    artifact: &BootstrapArtifact,
    limits: ResourceLimits,
) -> Result<BootstrapValidationReport, BootstrapError> {
    let provenance = StorageProvenance::new("standalone CF bootstrap reopen validation")
        .expect("static bootstrap provenance is valid");
    let archive = decode_archive_uniform(
        source,
        limits,
        artifact.profile.storage_profile.clone(),
        provenance,
        PayloadEncoding::RawDeflate,
    )
    .map_err(BootstrapError::Reopen)?;
    validate_layout(archive.metadata(), &artifact.profile)?;
    let actual = archive.image().entries();
    let expected = artifact.image.entries();
    if actual.len() != expected.len() {
        return Err(BootstrapError::EntryCountMismatch {
            expected: expected.len(),
            actual: actual.len(),
        });
    }
    for (index, (expected, actual)) in expected.iter().zip(actual).enumerate() {
        let key = expected.logical_key().as_str();
        if actual.logical_key() != expected.logical_key() {
            return Err(BootstrapError::EntryMismatch {
                index,
                key: key.to_owned(),
                field: "logical_key",
            });
        }
        if actual.packed_payload() != expected.packed_payload() {
            return Err(BootstrapError::EntryMismatch {
                index,
                key: key.to_owned(),
                field: "packed_payload",
            });
        }
        if actual.unpacked_payload() != expected.unpacked_payload() {
            return Err(BootstrapError::EntryMismatch {
                index,
                key: key.to_owned(),
                field: "unpacked_payload",
            });
        }
    }
    Ok(BootstrapValidationReport {
        revision: artifact.profile.revision,
        entries_validated: expected.len(),
    })
}

fn validate_layout(
    metadata: &CfArchiveMetadata,
    profile: &BootstrapCfProfile,
) -> Result<(), BootstrapError> {
    if metadata.revision() != profile.revision {
        return Err(BootstrapError::LayoutMismatch { field: "revision" });
    }
    if metadata.page_size() != profile.page_size {
        return Err(BootstrapError::LayoutMismatch { field: "page_size" });
    }
    if metadata.storage_version() != profile.storage_version {
        return Err(BootstrapError::LayoutMismatch {
            field: "storage_version",
        });
    }
    if metadata.reserved() != profile.reserved {
        return Err(BootstrapError::LayoutMismatch { field: "reserved" });
    }
    Ok(())
}

/// Source reopen compares the packed archive and one completely decoded row
/// at a time. It does not construct another complete unpacked StorageImage.
pub fn validate_bootstrap_artifact_with_policy<R: Read + Seek>(
    source: R,
    artifact: &BootstrapArtifact,
    limits: ResourceLimits,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<BootstrapValidationReport, BootstrapError> {
    check().map_err(BootstrapError::Storage)?;
    if policy == SourceOperationPolicy::Bounded {
        return validate_bootstrap_artifact(source, artifact, limits);
    }
    let archive = decode_packed_archive_with_policy(
        source,
        limits,
        artifact.profile.storage_profile.clone(),
        policy,
        check,
    )
    .map_err(BootstrapError::Reopen)?;
    validate_layout(archive.metadata(), &artifact.profile)?;
    let actual = archive.entries();
    let expected = artifact.image.entries();
    if actual.len() != expected.len() {
        return Err(BootstrapError::EntryCountMismatch {
            expected: expected.len(),
            actual: actual.len(),
        });
    }
    let mut decoder = PayloadDecoder::with_policy(limits, policy);
    for (index, (expected, actual)) in expected.iter().zip(actual).enumerate() {
        check().map_err(BootstrapError::Storage)?;
        let key = expected.logical_key().as_str();
        if actual.name() != key {
            return Err(BootstrapError::EntryMismatch {
                index,
                key: key.to_owned(),
                field: "logical_key",
            });
        }
        let decoded = decoder
            .decode_with_check(PayloadEncoding::RawDeflate, actual.payload(), check)
            .map_err(|source| BootstrapError::Payload {
                index,
                key: key.to_owned(),
                source,
            })?;
        if !equal_checked(actual.payload(), expected.packed_payload(), check)? {
            return Err(BootstrapError::EntryMismatch {
                index,
                key: key.to_owned(),
                field: "packed_payload",
            });
        }
        if !equal_checked(decoded.bytes(), expected.unpacked_payload(), check)? {
            return Err(BootstrapError::EntryMismatch {
                index,
                key: key.to_owned(),
                field: "unpacked_payload",
            });
        }
    }
    check().map_err(BootstrapError::Storage)?;
    Ok(BootstrapValidationReport {
        revision: artifact.profile.revision,
        entries_validated: expected.len(),
    })
}

fn equal_checked(
    actual: &[u8],
    expected: &[u8],
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<bool, BootstrapError> {
    if actual.len() != expected.len() {
        return Ok(false);
    }
    for (a, b) in actual.chunks(8192).zip(expected.chunks(8192)) {
        check().map_err(BootstrapError::Storage)?;
        if a != b {
            return Ok(false);
        }
    }
    Ok(true)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AtomicBootstrapReport {
    pub write: CfWriteReport,
    pub validation: BootstrapValidationReport,
    pub published_bytes: u64,
}

/// Preflights, writes, reopens, validates, and race-safely publishes a new CF.
/// Existing destinations are never overwritten.
pub fn publish_bootstrap_patch_new(
    patch: StoragePatch,
    profile: BootstrapCfProfile,
    destination: impl AsRef<Path>,
    limits: ResourceLimits,
) -> Result<AtomicBootstrapReport, BootstrapError> {
    publish_bootstrap_patch_new_with_policy(
        patch,
        profile,
        destination,
        limits,
        SourceOperationPolicy::Bounded,
        &mut || Ok(()),
    )
}

pub fn publish_bootstrap_patch_new_with_policy(
    patch: StoragePatch,
    profile: BootstrapCfProfile,
    destination: impl AsRef<Path>,
    limits: ResourceLimits,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<AtomicBootstrapReport, BootstrapError> {
    let guarded = publish_bootstrap_patch_new_guarded_with_policy(
        patch,
        profile,
        destination,
        limits,
        policy,
        check,
        &mut UncheckedPublication,
    )?;
    if let Some(warning) = guarded.cleanup_warning {
        return Err(BootstrapError::PublishedCleanup(warning));
    }
    Ok(guarded.receipt)
}

/// A caller's physical custody proof for an atomic publication. The caller
/// binds the parent and the exclusively-created temporary handle, and can
/// refuse a replaced path before reopen, commit or cleanup.
pub trait BootstrapPublicationCustody {
    fn check_parent(&self) -> Result<(), StorageBuildError>;
    fn bind_temporary(&mut self, path: &Path, file: &File) -> Result<(), StorageBuildError>;
    fn check_temporary(&self, path: &Path, opened: Option<&File>) -> Result<(), StorageBuildError>;
    fn check_published(&self, path: &Path) -> Result<(), StorageBuildError>;
    /// Optional input preimage check at the commit boundary. Cleanup of a
    /// still-owned temporary output must not depend on the input preimage.
    fn before_publish(&self) -> Result<(), StorageBuildError> {
        Ok(())
    }
}

struct UncheckedPublication;
impl BootstrapPublicationCustody for UncheckedPublication {
    fn check_parent(&self) -> Result<(), StorageBuildError> {
        Ok(())
    }
    fn bind_temporary(&mut self, _: &Path, _: &File) -> Result<(), StorageBuildError> {
        Ok(())
    }
    fn check_temporary(&self, _: &Path, _: Option<&File>) -> Result<(), StorageBuildError> {
        Ok(())
    }
    fn check_published(&self, _: &Path) -> Result<(), StorageBuildError> {
        Ok(())
    }
}

#[derive(Debug)]
pub struct GuardedBootstrapReport {
    pub receipt: AtomicBootstrapReport,
    /// Exclusive publication and its identity verification succeeded. An
    /// uncleared temporary name is not a rollback of that committed output.
    pub cleanup_warning: Option<String>,
}

pub fn publish_bootstrap_patch_new_guarded_with_policy(
    patch: StoragePatch,
    profile: BootstrapCfProfile,
    destination: impl AsRef<Path>,
    limits: ResourceLimits,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    custody: &mut dyn BootstrapPublicationCustody,
) -> Result<GuardedBootstrapReport, BootstrapError> {
    // Crucially, complete patch/payload preflight happens before even looking
    // for a temporary output name.
    let artifact = assemble_bootstrap_artifact_with_policy(patch, profile, limits, policy, check)?;
    publish_artifact(
        &artifact,
        &[],
        destination.as_ref(),
        limits,
        policy,
        check,
        custody,
    )
}

fn publish_artifact(
    artifact: &BootstrapArtifact,
    streams: &[streamed::PackedRow<'_>],
    destination: &Path,
    limits: ResourceLimits,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    custody: &mut dyn BootstrapPublicationCustody,
) -> Result<GuardedBootstrapReport, BootstrapError> {
    check().map_err(BootstrapError::Storage)?;
    custody.check_parent().map_err(BootstrapError::Storage)?;
    let (temporary_path, temporary) = create_temporary(destination)?;
    let mut guard = TemporaryGuard::new(temporary_path.clone(), custody);
    // Consume the writer in its own scope: an early error or unwind must
    // release its no-delete-share handle before the cleanup guard runs.
    let (write, published_bytes) = (|mut temporary: File| {
        guard.bind(&temporary).map_err(BootstrapError::Storage)?;
        let write = write_artifact(&mut temporary, artifact, streams, policy, check)?;
        check().map_err(BootstrapError::Storage)?;
        temporary
            .flush()
            .map_err(|error| atomic_io("flush temporary output", error))?;
        temporary
            .sync_all()
            .map_err(|error| atomic_io("synchronize temporary output", error))?;
        let published_bytes = temporary
            .metadata()
            .map_err(|error| atomic_io("inspect temporary output", error))?
            .len();
        Ok::<_, BootstrapError>((write, published_bytes))
    })(temporary)?;
    if write.bytes_written != published_bytes {
        return Err(BootstrapError::LayoutMismatch {
            field: "reported_output_length",
        });
    }

    let mut reopened = guard.open_read()?;
    let validated_digest = exact_file_digest(&mut reopened, published_bytes, check)?;
    reopened
        .seek(SeekFrom::Start(0))
        .map_err(|error| atomic_io("seek temporary output", error))?;
    let validation = if streams.is_empty() {
        validate_bootstrap_artifact_with_policy(&mut reopened, artifact, limits, policy, check)?
    } else {
        streamed::validate(&reopened, artifact, streams, limits)?
    };
    if exact_file_digest(&mut reopened, published_bytes, check)? != validated_digest {
        return Err(BootstrapError::LayoutMismatch {
            field: "validated_output_digest",
        });
    }
    guard
        .verify(Some(&reopened))
        .map_err(BootstrapError::Storage)?;
    drop(reopened);

    // Publication is the commit point. No cancellation error is emitted
    // after this irreversible, no-clobber link has succeeded.
    check().map_err(BootstrapError::Storage)?;
    guard
        .custody
        .before_publish()
        .map_err(BootstrapError::Storage)?;
    // The input/report callback may take arbitrarily long. Re-read the
    // entire staged byte stream, not only its identity or logical records,
    // and keep its regular read handle through the final exclusive link.
    check().map_err(BootstrapError::Storage)?;
    let mut held = guard.open_read()?;
    if exact_file_digest(&mut held, published_bytes, check)? != validated_digest {
        return Err(BootstrapError::LayoutMismatch {
            field: "validated_output_digest",
        });
    }
    guard.verify(Some(&held)).map_err(BootstrapError::Storage)?;
    check().map_err(BootstrapError::Storage)?;
    match fs::hard_link(&temporary_path, destination) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(BootstrapError::ExistingDestination);
        }
        Err(error) => return Err(atomic_io("publish temporary output", error)),
    }
    guard.published = true;
    // Commit already happened; check the actual destination's identity and
    // exact bytes without returning a misleading cancellation/rollback.
    (|| -> Result<(), BootstrapError> {
        guard
            .custody
            .check_published(destination)
            .map_err(BootstrapError::Storage)?;
        let mut published = open_regular_read(destination)?;
        if exact_file_digest(&mut published, published_bytes, &mut || Ok(()))? != validated_digest {
            return Err(BootstrapError::LayoutMismatch {
                field: "published_output_digest",
            });
        }
        guard
            .custody
            .check_published(destination)
            .map_err(BootstrapError::Storage)?;
        Ok(())
    })()
    .map_err(|error| {
        BootstrapError::PublishedUnverified(format!(
            "{}: {error}; temporary retained at {}",
            destination.display(),
            temporary_path.display()
        ))
    })?;
    drop(held);
    let cleanup_warning = guard.remove_owned().err();
    Ok(GuardedBootstrapReport {
        receipt: AtomicBootstrapReport {
            write,
            validation,
            published_bytes,
        },
        cleanup_warning,
    })
}

fn destination_absent(path: &Path) -> Result<(), BootstrapError> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(BootstrapError::ExistingDestination),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(atomic_io("inspect destination", error)),
    }
}

fn create_temporary(destination: &Path) -> Result<(PathBuf, File), BootstrapError> {
    destination_absent(destination)?;
    let filename = destination
        .file_name()
        .filter(|name| !name.is_empty())
        .ok_or(BootstrapError::InvalidDestination)?;
    let parent = destination
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    for attempt in 0..TEMPORARY_ATTEMPTS {
        let mut candidate_name = OsString::from(".");
        candidate_name.push(filename);
        candidate_name.push(format!(
            ".ibcmd-cf-bootstrap-{}-{attempt}.tmp",
            std::process::id()
        ));
        let candidate = parent.join(candidate_name);
        let mut options = OpenOptions::new();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1);
        }
        match options.open(&candidate) {
            Ok(file) => return Ok((candidate, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(atomic_io("create temporary output", error)),
        }
    }
    Err(BootstrapError::TemporaryNameExhausted)
}

fn regular_file(path: &Path) -> Result<(), BootstrapError> {
    let metadata =
        fs::symlink_metadata(path).map_err(|error| atomic_io("inspect output file kind", error))?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err(BootstrapError::LayoutMismatch {
                field: "output_file_kind",
            });
        }
    }
    if !metadata.file_type().is_file() {
        return Err(BootstrapError::LayoutMismatch {
            field: "output_file_kind",
        });
    }
    Ok(())
}

fn open_regular_read(path: &Path) -> Result<File, BootstrapError> {
    regular_file(path)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1);
    }
    let file = options
        .open(path)
        .map_err(|error| atomic_io("reopen temporary output", error))?;
    if !file
        .metadata()
        .map_err(|error| atomic_io("inspect opened output", error))?
        .is_file()
    {
        return Err(BootstrapError::LayoutMismatch {
            field: "output_file_kind",
        });
    }
    Ok(file)
}

fn exact_file_digest(
    file: &mut File,
    byte_len: u64,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<Sha256Digest, BootstrapError> {
    if file
        .metadata()
        .map_err(|error| atomic_io("inspect output length", error))?
        .len()
        != byte_len
    {
        return Err(BootstrapError::LayoutMismatch {
            field: "reported_output_length",
        });
    }
    file.seek(SeekFrom::Start(0))
        .map_err(|error| atomic_io("seek output digest", error))?;
    let digest = Sha256Digest::for_exact_reader_checked(
        file,
        byte_len,
        &mut || check().map_err(BootstrapError::Storage),
        |error| atomic_io("read exact output digest", error),
    )?;
    if file
        .metadata()
        .map_err(|error| atomic_io("inspect output length", error))?
        .len()
        != byte_len
    {
        return Err(BootstrapError::LayoutMismatch {
            field: "reported_output_length",
        });
    }
    Ok(digest)
}

struct TemporaryGuard<'a> {
    path: PathBuf,
    published: bool,
    bound: bool,
    custody: &'a mut dyn BootstrapPublicationCustody,
}

impl<'a> TemporaryGuard<'a> {
    fn new(path: PathBuf, custody: &'a mut dyn BootstrapPublicationCustody) -> Self {
        Self {
            path,
            published: false,
            bound: false,
            custody,
        }
    }
    fn bind(&mut self, file: &File) -> Result<(), StorageBuildError> {
        self.custody.bind_temporary(&self.path, file)?;
        self.bound = true;
        Ok(())
    }
    fn verify(&self, opened: Option<&File>) -> Result<(), StorageBuildError> {
        self.custody.check_parent()?;
        self.custody.check_temporary(&self.path, opened)
    }
    fn open_read(&self) -> Result<File, BootstrapError> {
        self.verify(None).map_err(BootstrapError::Storage)?;
        let file = open_regular_read(&self.path)?;
        self.verify(Some(&file)).map_err(BootstrapError::Storage)?;
        Ok(file)
    }
    fn remove_owned(&self) -> Result<(), String> {
        let remove = || -> Result<(), BootstrapError> {
            self.verify(None).map_err(BootstrapError::Storage)?;
            regular_file(&self.path)?;
            fs::remove_file(&self.path)
                .map_err(|error| atomic_io("remove temporary output", error))?;
            destination_absent(&self.path)?;
            Ok(())
        };
        remove().map_err(|error| format!("{}: {error}", self.path.display()))
    }
}

impl Drop for TemporaryGuard<'_> {
    fn drop(&mut self) {
        if !self.published {
            if !self.bound {
                eprintln!(
                    "[WARN] unbound temporary output retained: {}",
                    self.path.display()
                );
            } else if let Err(error) = self.remove_owned() {
                eprintln!("[WARN] temporary output cleanup requires verification: {error}");
            }
        }
    }
}

fn atomic_io(operation: &'static str, error: std::io::Error) -> BootstrapError {
    BootstrapError::Io {
        operation,
        kind: error.kind(),
    }
}

#[derive(Debug)]
pub enum BootstrapError {
    PublishedUnverified(String),
    PublishedCleanup(String),
    InvalidPackageLayout {
        reason: &'static str,
    },
    PatchBlocked(StoragePatchPreflightError),
    PatchBuild(StoragePatchBuildError),
    MissingSpecialEntry {
        key: &'static str,
    },
    MultipartTarget {
        index: usize,
        key: String,
        part_index: u32,
        part_count: u32,
    },
    ZeroPageSize,
    Payload {
        index: usize,
        key: String,
        source: PayloadDecodeError,
    },
    Attributes(CfEntryAttributesError),
    Storage(StorageBuildError),
    Format15(ibcmd_v8::writer::WriterError),
    Format16(Format16ArchiveWriterError),
    Reopen(crate::archive::ArchiveDecodeError),
    StreamedValidation(crate::writer::RepackValidationError),
    LayoutMismatch {
        field: &'static str,
    },
    EntryCountMismatch {
        expected: usize,
        actual: usize,
    },
    EntryMismatch {
        index: usize,
        key: String,
        field: &'static str,
    },
    ExistingDestination,
    InvalidDestination,
    TemporaryNameExhausted,
    Io {
        operation: &'static str,
        kind: std::io::ErrorKind,
    },
}

impl fmt::Display for BootstrapError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PublishedUnverified(reason) => write!(
                formatter,
                "exclusive output link was published, but its final identity could not be confirmed: {reason}; inspect the destination"
            ),
            Self::PublishedCleanup(reason) => write!(
                formatter,
                "output was published; temporary cleanup remains unresolved: {reason}"
            ),
            Self::InvalidPackageLayout { reason } => {
                write!(formatter, "invalid bootstrap package layout: {reason}")
            }
            Self::PatchBlocked(source) => write!(formatter, "bootstrap patch is blocked: {source}"),
            Self::PatchBuild(source) => {
                write!(formatter, "bootstrap patch processing failed: {source}")
            }
            Self::MissingSpecialEntry { key } => {
                write!(formatter, "bootstrap patch has no required `{key}` entry")
            }
            Self::MultipartTarget {
                index,
                key,
                part_index,
                part_count,
            } => write!(
                formatter,
                "bootstrap target {index} (`{key}`) is multipart part {part_index}/{part_count}"
            ),
            Self::ZeroPageSize => formatter.write_str("bootstrap CF page size must be non-zero"),
            Self::Payload { index, key, source } => write!(
                formatter,
                "bootstrap target {index} (`{key}`) is not a valid raw-DEFLATE payload: {source}"
            ),
            Self::Attributes(source) => {
                write!(formatter, "invalid bootstrap CF attributes: {source}")
            }
            Self::Storage(source) => write!(formatter, "invalid bootstrap storage image: {source}"),
            Self::Format15(source) => source.fmt(formatter),
            Self::Format16(source) => source.fmt(formatter),
            Self::Reopen(source) => write!(formatter, "generated CF cannot be reopened: {source}"),
            Self::StreamedValidation(source) => {
                write!(formatter, "streamed CF validation failed: {source}")
            }
            Self::LayoutMismatch { field } => {
                write!(formatter, "generated CF layout changed `{field}`")
            }
            Self::EntryCountMismatch { expected, actual } => write!(
                formatter,
                "generated CF has {actual} entries instead of {expected}"
            ),
            Self::EntryMismatch { index, key, field } => write!(
                formatter,
                "generated CF entry {index} (`{key}`) changed `{field}`"
            ),
            Self::ExistingDestination => formatter.write_str("CF destination already exists"),
            Self::InvalidDestination => {
                formatter.write_str("CF destination has no usable filename")
            }
            Self::TemporaryNameExhausted => {
                formatter.write_str("cannot reserve a temporary bootstrap CF filename")
            }
            Self::Io { operation, kind } => {
                write!(formatter, "atomic bootstrap CF {operation} failed: {kind}")
            }
        }
    }
}

impl Error for BootstrapError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::PatchBlocked(source) => Some(source),
            Self::PatchBuild(source) => Some(source),
            Self::Payload { source, .. } => Some(source),
            Self::Attributes(source) => Some(source),
            Self::Storage(source) => Some(source),
            Self::Format15(source) => Some(source),
            Self::Format16(source) => Some(source),
            Self::Reopen(source) => Some(source),
            Self::StreamedValidation(source) => Some(source),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        io::Cursor,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    use ibcmd_core::storage::{StoragePatchEntry, StoragePatchOutcome, StoragePatchTarget};
    use ibcmd_v8::format16;

    use crate::payload::{PayloadEncoding, encode_payload};

    use super::*;

    struct TempDirectory(PathBuf);

    impl TempDirectory {
        fn new(label: &str) -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "ibcmd-cf-bootstrap-{label}-{}-{nonce}",
                std::process::id()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn profile(revision: Revision) -> BootstrapCfProfile {
        BootstrapCfProfile::new(
            revision,
            5,
            StorageProfileId::parse("storage:cf-bootstrap-test").unwrap(),
        )
    }

    fn target(key: &str) -> StoragePatchTarget {
        StoragePatchTarget::new(
            StorageKey::new(key).unwrap(),
            MultipartIdentity::single(),
            StorageProvenance::new(&format!("fixture:{key}")).unwrap(),
        )
    }

    fn compiled_patch() -> StoragePatch {
        let limits = ResourceLimits::default();
        StoragePatch::new(
            [
                (
                    "11111111-1111-4111-8111-111111111111",
                    b"configuration".as_slice(),
                ),
                ("root", b"root".as_slice()),
                ("version", b"version".as_slice()),
                ("versions", b"versions".as_slice()),
            ]
            .into_iter()
            .map(|(key, bytes)| {
                let packed = encode_payload(PayloadEncoding::RawDeflate, bytes, limits).unwrap();
                StoragePatchEntry::new(target(key), StoragePatchOutcome::compiled(packed).unwrap())
            })
            .collect(),
        )
        .unwrap()
    }

    #[test]
    fn streamed_bootstrap_reopens_both_formats_and_removes_its_spool_on_error() {
        use ibcmd_v8::reader::StreamingReader;
        use std::{collections::BTreeMap, io};

        let rows = || {
            BTreeMap::from([
                (StorageKey::new("a.0").unwrap(), b"first".as_slice()),
                (StorageKey::new("b.0").unwrap(), b"second".as_slice()),
            ])
        };
        for revision in [Revision::Format15, Revision::Format16] {
            let dir = TempDirectory::new("streams");
            let destination = dir.0.join("result.cf");
            let failed = publish_bootstrap_with_streams(
                compiled_patch(),
                profile(revision),
                &destination,
                0,
                rows(),
                |bytes, writer| {
                    writer.write_all(bytes)?;
                    Err(io::Error::other("source interrupted"))
                },
            );
            assert!(failed.is_err());
            assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
            let result = publish_bootstrap_with_streams(
                compiled_patch(),
                profile(revision),
                &destination,
                0,
                rows(),
                |bytes, writer| writer.write_all(bytes),
            )
            .unwrap();
            assert_eq!(result.validation.entries_validated, 6);
            assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
            let mut reader =
                StreamingReader::open(File::open(destination).unwrap(), ResourceLimits::default())
                    .unwrap();
            for (key, body) in rows() {
                let packed = reader.read_named_data(key.as_str()).unwrap().unwrap();
                let mut plain = Vec::new();
                flate2::read::DeflateDecoder::new(&packed[..])
                    .read_to_end(&mut plain)
                    .unwrap();
                assert_eq!(plain, body);
            }
        }
    }

    #[test]
    fn extension_contract_uses_configinfo_and_rejects_mixed_cf_service_entries() {
        let manifest = encode_payload(
            PayloadEncoding::RawDeflate,
            b"manifest",
            ResourceLimits::default(),
        )
        .unwrap();
        let cfe_patch = || {
            StoragePatch::new(vec![StoragePatchEntry::new(
                target("configinfo"),
                StoragePatchOutcome::compiled(manifest.clone()).unwrap(),
            )])
            .unwrap()
        };
        let artifact = assemble_bootstrap_artifact(
            cfe_patch(),
            profile(Revision::Format15).with_extension(),
            ResourceLimits::default(),
        )
        .unwrap();
        let mut bytes = Vec::new();
        write_bootstrap_artifact(&mut bytes, &artifact).unwrap();
        assert_eq!(
            validate_bootstrap_artifact(Cursor::new(bytes), &artifact, ResourceLimits::default())
                .unwrap()
                .entries_validated,
            1
        );
        assert!(matches!(
            assemble_bootstrap_artifact(
                cfe_patch(),
                profile(Revision::Format16).with_extension(),
                ResourceLimits::default()
            ),
            Err(BootstrapError::InvalidPackageLayout { .. })
        ));
        let mut mixed = compiled_patch().into_entries();
        mixed.push(StoragePatchEntry::new(
            target("configinfo"),
            StoragePatchOutcome::compiled(manifest).unwrap(),
        ));
        for extension in [false, true] {
            let profile = if extension {
                profile(Revision::Format15).with_extension()
            } else {
                profile(Revision::Format15)
            };
            assert!(matches!(
                assemble_bootstrap_artifact(
                    StoragePatch::new(mixed.clone()).unwrap(),
                    profile,
                    ResourceLimits::default()
                ),
                Err(BootstrapError::InvalidPackageLayout { .. })
            ));
        }
    }

    #[test]
    fn both_revisions_assemble_write_and_reopen_without_a_base() {
        for revision in [Revision::Format15, Revision::Format16] {
            let artifact = assemble_bootstrap_artifact(
                compiled_patch(),
                profile(revision),
                ResourceLimits::default(),
            )
            .unwrap();
            assert_eq!(artifact.image().len(), 4);
            assert!(
                artifact
                    .image()
                    .entries()
                    .iter()
                    .all(|entry| entry.compression().as_str() == "raw-deflate")
            );

            let mut bytes = Vec::new();
            let report = write_bootstrap_artifact(&mut bytes, &artifact).unwrap();
            assert_eq!(report.revision, revision);
            assert_eq!(report.entries_written, 4);
            assert_eq!(report.bytes_written, bytes.len() as u64);
            let validation = validate_bootstrap_artifact(
                Cursor::new(&bytes),
                &artifact,
                ResourceLimits::default(),
            )
            .unwrap();
            assert_eq!(validation.entries_validated, 4);
            if revision == Revision::Format16 {
                let parsed = format16::parse(&bytes).unwrap();
                assert_eq!(parsed.base_offset, format16::BASE_OFFSET);
                assert_eq!(
                    parsed
                        .preamble
                        .as_ref()
                        .unwrap()
                        .elements
                        .iter()
                        .map(|entry| entry.name.as_str())
                        .collect::<Vec<_>>(),
                    REQUIRED_SPECIAL_ENTRIES
                );
            }
        }
    }

    #[test]
    fn source_bootstrap_retains_exact_bytes_under_tiny_compatibility_limits() {
        let tiny = ResourceLimits::new(1, 1, 1, 1, 1).unwrap();
        for revision in [Revision::Format15, Revision::Format16] {
            assert!(
                assemble_bootstrap_artifact(compiled_patch(), profile(revision), tiny).is_err()
            );
            let bounded = assemble_bootstrap_artifact(
                compiled_patch(),
                profile(revision),
                ResourceLimits::default(),
            )
            .unwrap();
            let source = assemble_bootstrap_artifact_with_policy(
                compiled_patch(),
                profile(revision),
                tiny,
                SourceOperationPolicy::Source,
                &mut || Ok(()),
            )
            .unwrap();
            let mut bounded_bytes = Vec::new();
            write_bootstrap_artifact(&mut bounded_bytes, &bounded).unwrap();
            let mut source_bytes = Vec::new();
            write_bootstrap_artifact_with_policy(
                &mut source_bytes,
                &source,
                SourceOperationPolicy::Source,
                &mut || Ok(()),
            )
            .unwrap();
            assert_eq!(source_bytes, bounded_bytes);
            let validation = validate_bootstrap_artifact_with_policy(
                Cursor::new(&source_bytes),
                &source,
                tiny,
                SourceOperationPolicy::Source,
                &mut || Ok(()),
            )
            .unwrap();
            assert_eq!(validation.entries_validated, 4);
            assert!(
                validate_bootstrap_artifact(Cursor::new(&source_bytes), &source, tiny).is_err()
            );
        }
    }

    #[test]
    fn source_writer16_preserves_typed_allocation_errors_at_every_writer_boundary() {
        use crate::preamble::PreambleError;
        use ibcmd_v8::writer::{Format16WriterError, WriterError};
        use std::io::ErrorKind;

        // Construct exact reachable writer errors, not a physical OOM. The
        // normal semantic preamble uses the fallible Format15 writer too.
        for error in [
            Format16ArchiveWriterError::Primary(Format16WriterError::Io {
                operation: "reserve primary plan",
                kind: ErrorKind::OutOfMemory,
            }),
            Format16ArchiveWriterError::Preamble(PreambleError::Writer(WriterError::Io {
                operation: "reserve semantic preamble",
                kind: ErrorKind::OutOfMemory,
            })),
            Format16ArchiveWriterError::Output {
                kind: ErrorKind::OutOfMemory,
            },
        ] {
            let cause = error.to_string();
            let source = writer16_error(error.clone(), SourceOperationPolicy::Source);
            assert!(
                matches!(source,
                BootstrapError::Storage(StorageBuildError::AllocationFailed { resource: "Format16 bootstrap writer", reason }) if reason == cause),
                "Source did not preserve typed allocation cause: {cause}"
            );
            let bounded = writer16_error(error.clone(), SourceOperationPolicy::Bounded);
            assert!(matches!(bounded, BootstrapError::Format16(actual) if actual == error));
        }
        for error in [
            Format16ArchiveWriterError::Preamble(PreambleError::Writer(WriterError::Io {
                operation: "preamble write",
                kind: ErrorKind::PermissionDenied,
            })),
            Format16ArchiveWriterError::Primary(Format16WriterError::Io {
                operation: "primary write",
                kind: ErrorKind::WriteZero,
            }),
            Format16ArchiveWriterError::Output {
                kind: ErrorKind::InvalidData,
            },
            Format16ArchiveWriterError::Preamble(PreambleError::GeneratedTooLarge {
                actual: 11,
                maximum: 10,
            }),
            Format16ArchiveWriterError::ArtifactSizeOverflow,
        ] {
            for policy in [
                SourceOperationPolicy::Bounded,
                SourceOperationPolicy::Source,
            ] {
                assert!(
                    matches!(writer16_error(error.clone(), policy), BootstrapError::Format16(actual) if actual == error)
                );
            }
        }
    }

    #[test]
    fn source_bootstrap_typed_write_interruption_does_not_publish_or_leave_temporary_file() {
        for revision in [Revision::Format15, Revision::Format16] {
            let temp = TempDirectory::new("source-cancel");
            let destination = temp.0.join("configuration.cf");
            let error = publish_bootstrap_patch_new_with_policy(
                compiled_patch(),
                profile(revision),
                &destination,
                ResourceLimits::default(),
                SourceOperationPolicy::Source,
                &mut || {
                    // Wait until the actual staged writer has published at least
                    // one byte, rather than cancelling before any temporary file.
                    if fs::read_dir(&temp.0)
                        .unwrap()
                        .any(|entry| entry.unwrap().metadata().unwrap().len() > 0)
                    {
                        Err(StorageBuildError::Interrupted(
                            "staged source write test".into(),
                        ))
                    } else {
                        Ok(())
                    }
                },
            )
            .unwrap_err();
            assert!(matches!(
                error,
                BootstrapError::Storage(StorageBuildError::Interrupted(_))
            ));
            assert!(!destination.exists());
            assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
        }
    }

    #[test]
    fn changed_source_preimage_refuses_before_link_and_cleans_owned_temporary() {
        struct ChangedSource<'a>(&'a Path);
        impl BootstrapPublicationCustody for ChangedSource<'_> {
            fn check_parent(&self) -> Result<(), StorageBuildError> {
                Ok(())
            }
            fn bind_temporary(&mut self, _: &Path, _: &File) -> Result<(), StorageBuildError> {
                Ok(())
            }
            fn check_temporary(&self, _: &Path, _: Option<&File>) -> Result<(), StorageBuildError> {
                Ok(())
            }
            fn check_published(&self, _: &Path) -> Result<(), StorageBuildError> {
                unreachable!()
            }
            fn before_publish(&self) -> Result<(), StorageBuildError> {
                let files = fs::read_dir(self.0)
                    .unwrap()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                assert_eq!(files.len(), 1);
                assert!(files[0].metadata().unwrap().len() > 0);
                Err(StorageBuildError::Interrupted(
                    "changed source preimage".into(),
                ))
            }
        }
        for revision in [Revision::Format15, Revision::Format16] {
            let scratch = TempDirectory::new("source-preimage");
            let output = scratch.0.join("output.cf");
            let error = publish_bootstrap_patch_new_guarded_with_policy(
                compiled_patch(),
                profile(revision),
                &output,
                ResourceLimits::default(),
                SourceOperationPolicy::Source,
                &mut || Ok(()),
                &mut ChangedSource(&scratch.0),
            )
            .unwrap_err();
            assert!(
                matches!(error, BootstrapError::Storage(StorageBuildError::Interrupted(reason)) if reason == "changed source preimage")
            );
            assert!(!output.exists());
            assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 0);
        }
    }

    enum CommitFault {
        Contents,
        Cancel,
    }

    struct PrecommitFault<'a> {
        fault: CommitFault,
        cancelled: &'a std::cell::Cell<bool>,
        temporary: Option<PathBuf>,
    }

    impl BootstrapPublicationCustody for PrecommitFault<'_> {
        fn check_parent(&self) -> Result<(), StorageBuildError> {
            Ok(())
        }
        fn bind_temporary(&mut self, path: &Path, _: &File) -> Result<(), StorageBuildError> {
            self.temporary = Some(path.to_owned());
            Ok(())
        }
        fn check_temporary(&self, path: &Path, _: Option<&File>) -> Result<(), StorageBuildError> {
            assert_eq!(self.temporary.as_deref(), Some(path));
            Ok(())
        }
        fn check_published(&self, _: &Path) -> Result<(), StorageBuildError> {
            Ok(())
        }
        fn before_publish(&self) -> Result<(), StorageBuildError> {
            match self.fault {
                CommitFault::Contents => {
                    // Fault simulation on the exclusively owned test file:
                    // its length and filesystem identity do not change.
                    let path = self.temporary.as_ref().unwrap();
                    let mut bytes = fs::read(path).unwrap();
                    *bytes.last_mut().unwrap() ^= 1;
                    fs::write(path, bytes).unwrap();
                }
                CommitFault::Cancel => self.cancelled.set(true),
            }
            Ok(())
        }
    }

    fn precommit_fault(revision: Revision, fault: CommitFault) -> BootstrapError {
        let scratch = TempDirectory::new("source-commit-fault");
        let output = scratch.0.join("output.cf");
        let cancelled = std::cell::Cell::new(false);
        let mut custody = PrecommitFault {
            fault,
            cancelled: &cancelled,
            temporary: None,
        };
        let error = publish_bootstrap_patch_new_guarded_with_policy(
            compiled_patch(),
            profile(revision),
            &output,
            ResourceLimits::default(),
            SourceOperationPolicy::Source,
            &mut || {
                if cancelled.get() {
                    Err(StorageBuildError::Interrupted(
                        "commit boundary cancellation".into(),
                    ))
                } else {
                    Ok(())
                }
            },
            &mut custody,
        )
        .unwrap_err();
        assert!(!output.exists());
        assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 0);
        error
    }

    #[test]
    fn guarded_bootstrap_refuses_changed_contents_after_callback() {
        for revision in [Revision::Format15, Revision::Format16] {
            let error = precommit_fault(revision, CommitFault::Contents);
            assert!(matches!(error, BootstrapError::LayoutMismatch { .. }));
        }
    }

    #[test]
    fn guarded_bootstrap_refuses_cancelled_commit_boundary() {
        for revision in [Revision::Format15, Revision::Format16] {
            let error = precommit_fault(revision, CommitFault::Cancel);
            assert!(
                matches!(error, BootstrapError::Storage(StorageBuildError::Interrupted(reason)) if reason == "commit boundary cancellation")
            );
        }
    }

    #[test]
    fn blocked_or_invalid_patch_fails_before_output_exists() {
        let temp = TempDirectory::new("blocked");
        let output = temp.0.join("blocked.cf");
        let mut entries = compiled_patch().into_entries();
        entries[0] = StoragePatchEntry::new(
            target("11111111-1111-4111-8111-111111111111"),
            StoragePatchOutcome::unsupported("fixture blocker").unwrap(),
        );
        let error = publish_bootstrap_patch_new(
            StoragePatch::new(entries).unwrap(),
            profile(Revision::Format15),
            &output,
            ResourceLimits::default(),
        )
        .unwrap_err();
        assert!(matches!(error, BootstrapError::PatchBlocked(_)));
        assert!(!output.exists());
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);

        let mut entries = compiled_patch().into_entries();
        entries[0] = StoragePatchEntry::new(
            target("11111111-1111-4111-8111-111111111111"),
            StoragePatchOutcome::compiled(b"not-deflate".to_vec()).unwrap(),
        );
        let error = publish_bootstrap_patch_new(
            StoragePatch::new(entries).unwrap(),
            profile(Revision::Format15),
            &output,
            ResourceLimits::default(),
        )
        .unwrap_err();
        assert!(matches!(error, BootstrapError::Payload { .. }));
        assert!(!output.exists());
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
    }

    #[test]
    fn atomic_publication_is_validated_and_never_clobbers() {
        let temp = TempDirectory::new("publish");
        for revision in [Revision::Format15, Revision::Format16] {
            let output = temp.0.join(format!("{revision:?}.cf"));
            let report = publish_bootstrap_patch_new(
                compiled_patch(),
                profile(revision),
                &output,
                ResourceLimits::default(),
            )
            .unwrap();
            assert_eq!(report.write.entries_written, 4);
            assert_eq!(report.validation.entries_validated, 4);
            assert_eq!(report.published_bytes, fs::metadata(&output).unwrap().len());

            let original = fs::read(&output).unwrap();
            assert!(matches!(
                publish_bootstrap_patch_new(
                    compiled_patch(),
                    profile(revision),
                    &output,
                    ResourceLimits::default(),
                ),
                Err(BootstrapError::ExistingDestination)
            ));
            assert_eq!(fs::read(&output).unwrap(), original);
        }
        assert!(!fs::read_dir(&temp.0).unwrap().any(|entry| {
            entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains(".tmp")
        }));
    }

    #[test]
    fn missing_special_entry_and_zero_page_size_fail_closed() {
        let mut entries = compiled_patch().into_entries();
        entries.retain(|entry| entry.target().key().as_str() != "versions");
        assert!(matches!(
            assemble_bootstrap_artifact(
                StoragePatch::new(entries).unwrap(),
                profile(Revision::Format15),
                ResourceLimits::default(),
            ),
            Err(BootstrapError::MissingSpecialEntry { key: "versions" })
        ));
        assert!(matches!(
            assemble_bootstrap_artifact(
                compiled_patch(),
                profile(Revision::Format15).with_page_size(0),
                ResourceLimits::default(),
            ),
            Err(BootstrapError::ZeroPageSize)
        ));
    }
}
