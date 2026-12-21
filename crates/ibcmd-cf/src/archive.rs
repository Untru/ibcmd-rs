//! Mapping of a native CF archive into the neutral ordered `StorageImage`.
//!
//! Physical CF names remain exact logical keys, including native suffixes such
//! as `.3`. Multipart identity is a separate axis; one CF TOC record maps to
//! one physical single-part entry and duplicate names are rejected rather than
//! being guessed into a multipart sequence.

use std::{
    collections::{BTreeMap, HashMap},
    error::Error,
    fmt,
    io::{Read, Seek, SeekFrom},
};

use ibcmd_core::{
    artifact::StorageProfileId,
    limits::ResourceLimits,
    source_policy::SourceOperationPolicy,
    storage::{
        CompressionKind, MultipartIdentity, OpaqueStorageMetadata, StorageBuildError, StorageEntry,
        StorageImage, StorageKey, StorageName, StorageOrigin, StoragePayloads, StorageProvenance,
    },
};
use ibcmd_v8::{
    format::Revision,
    reader::{ContainerIndex, EntryIndex, ReaderError, StreamingReader},
};

use crate::payload::{PayloadDecodeError, PayloadDecoder, PayloadEncoding};

const ENTRY_ATTRIBUTES_MAGIC: &[u8] = b"ibcmd-cf-entry-v1\0";

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum CfDataState {
    Absent,
    Present,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CfEntryAttributes {
    data_state: CfDataState,
    raw_address: Vec<u8>,
}

impl CfEntryAttributes {
    pub fn new(
        data_state: CfDataState,
        raw_address: Vec<u8>,
    ) -> Result<Self, CfEntryAttributesError> {
        if raw_address.len() > usize::from(u16::MAX) {
            return Err(CfEntryAttributesError::AddressTooLong {
                actual: raw_address.len(),
            });
        }
        Ok(Self {
            data_state,
            raw_address,
        })
    }

    #[must_use]
    pub const fn data_state(&self) -> CfDataState {
        self.data_state
    }

    #[must_use]
    pub fn raw_address(&self) -> &[u8] {
        &self.raw_address
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes =
            Vec::with_capacity(ENTRY_ATTRIBUTES_MAGIC.len() + 3 + self.raw_address.len());
        bytes.extend_from_slice(ENTRY_ATTRIBUTES_MAGIC);
        bytes.push(match self.data_state {
            CfDataState::Absent => 0,
            CfDataState::Present => 1,
        });
        debug_assert!(u16::try_from(self.raw_address.len()).is_ok());
        bytes.extend_from_slice(&(self.raw_address.len() as u16).to_le_bytes());
        bytes.extend_from_slice(&self.raw_address);
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, CfEntryAttributesError> {
        let prefix_end = ENTRY_ATTRIBUTES_MAGIC.len();
        if bytes.get(..prefix_end) != Some(ENTRY_ATTRIBUTES_MAGIC) {
            return Err(CfEntryAttributesError::InvalidMagic);
        }
        let state = *bytes
            .get(prefix_end)
            .ok_or(CfEntryAttributesError::Truncated)?;
        let data_state = match state {
            0 => CfDataState::Absent,
            1 => CfDataState::Present,
            value => return Err(CfEntryAttributesError::InvalidDataState { value }),
        };
        let length_end = prefix_end + 3;
        let length_bytes: [u8; 2] = bytes
            .get(prefix_end + 1..length_end)
            .ok_or(CfEntryAttributesError::Truncated)?
            .try_into()
            .expect("checked attribute length field");
        let declared = usize::from(u16::from_le_bytes(length_bytes));
        let raw_address = bytes
            .get(length_end..)
            .ok_or(CfEntryAttributesError::Truncated)?;
        if raw_address.len() != declared {
            return Err(CfEntryAttributesError::AddressLengthMismatch {
                declared,
                actual: raw_address.len(),
            });
        }
        Ok(Self {
            data_state,
            raw_address: raw_address.to_vec(),
        })
    }
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub enum CfEntryAttributesError {
    InvalidMagic,
    Truncated,
    InvalidDataState { value: u8 },
    AddressTooLong { actual: usize },
    AddressLengthMismatch { declared: usize, actual: usize },
}

impl fmt::Display for CfEntryAttributesError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMagic => write!(formatter, "storage entry has no CF attribute marker"),
            Self::Truncated => write!(formatter, "CF storage entry attributes are truncated"),
            Self::InvalidDataState { value } => {
                write!(
                    formatter,
                    "CF storage entry has invalid data-state byte {value}"
                )
            }
            Self::AddressTooLong { actual } => write!(
                formatter,
                "CF storage entry address record has {actual} bytes, exceeding 65535"
            ),
            Self::AddressLengthMismatch { declared, actual } => write!(
                formatter,
                "CF storage entry declares a {declared}-byte address record but retains {actual} bytes"
            ),
        }
    }
}

impl Error for CfEntryAttributesError {}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CfArchiveMetadata {
    revision: Revision,
    base_offset: u64,
    stream_length: u64,
    page_size: u32,
    storage_version: u32,
    reserved: u32,
    raw_file_header: Vec<u8>,
    raw_preamble: Vec<u8>,
}

impl CfArchiveMetadata {
    #[must_use]
    pub const fn revision(&self) -> Revision {
        self.revision
    }

    #[must_use]
    pub const fn base_offset(&self) -> u64 {
        self.base_offset
    }

    #[must_use]
    pub const fn stream_length(&self) -> u64 {
        self.stream_length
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
    pub fn raw_file_header(&self) -> &[u8] {
        &self.raw_file_header
    }

    #[must_use]
    pub fn raw_preamble(&self) -> &[u8] {
        &self.raw_preamble
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CfArchive {
    metadata: CfArchiveMetadata,
    image: StorageImage,
}

impl CfArchive {
    #[must_use]
    pub const fn metadata(&self) -> &CfArchiveMetadata {
        &self.metadata
    }

    #[must_use]
    pub const fn image(&self) -> &StorageImage {
        &self.image
    }

    #[must_use]
    pub fn entry(&self, logical_key: &str) -> Option<&StorageEntry> {
        self.image
            .entries()
            .iter()
            .find(|entry| entry.logical_key().as_str() == logical_key)
    }

    #[must_use]
    pub fn into_parts(self) -> (CfArchiveMetadata, StorageImage) {
        (self.metadata, self.image)
    }
}

/// One top-level CF entry retaining only the representation source exporters
/// consume. Unlike [`StorageEntry`], this does not claim to carry a decoded
/// neutral payload and therefore never duplicates or eagerly inflates bytes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PackedCfEntry {
    name: String,
    payload: Vec<u8>,
}

impl PackedCfEntry {
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }

    #[must_use]
    pub fn into_parts(self) -> (String, Vec<u8>) {
        (self.name, self.payload)
    }
}

/// Packed-only CF projection for source export. It preserves top-level order,
/// exact names, exact bytes, profile identity, and bounded reader validation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PackedCfArchive {
    metadata: CfArchiveMetadata,
    source_profile: StorageProfileId,
    entries: Vec<PackedCfEntry>,
}

impl PackedCfArchive {
    #[must_use]
    pub const fn metadata(&self) -> &CfArchiveMetadata {
        &self.metadata
    }

    #[must_use]
    pub const fn source_profile(&self) -> &StorageProfileId {
        &self.source_profile
    }

    #[must_use]
    pub fn entries(&self) -> &[PackedCfEntry] {
        &self.entries
    }

    #[must_use]
    pub fn into_parts(self) -> (CfArchiveMetadata, StorageProfileId, Vec<PackedCfEntry>) {
        (self.metadata, self.source_profile, self.entries)
    }
}

/// Decodes a CF archive using an explicit per-entry encoding resolver.
///
/// Compression is never inferred from payload bytes or a dotted name. A
/// profile adapter must classify every present entry as stored or raw DEFLATE.
pub fn decode_archive<R, C>(
    source: R,
    limits: ResourceLimits,
    source_profile: StorageProfileId,
    provenance: StorageProvenance,
    mut classify: C,
) -> Result<CfArchive, ArchiveDecodeError>
where
    R: Read + Seek,
    C: FnMut(&EntryIndex) -> PayloadEncoding,
{
    let mut reader = StreamingReader::open(source, limits).map_err(ArchiveDecodeError::Reader)?;
    decode_indexed(
        &mut reader,
        source_profile,
        provenance,
        &mut classify,
        &mut PayloadDecoder::new(limits),
        |_| true,
    )
}

/// Retain only entries needed by the overlay. The caller must stream and
/// validate the remaining chains against the same aggregate decoder budget.
pub(crate) fn decode_indexed<R: Read + Seek>(
    reader: &mut StreamingReader<R>,
    source_profile: StorageProfileId,
    provenance: StorageProvenance,
    classify: &mut impl FnMut(&EntryIndex) -> PayloadEncoding,
    decoder: &mut PayloadDecoder,
    select: impl Fn(&str) -> bool,
) -> Result<CfArchive, ArchiveDecodeError> {
    reject_duplicate_names(reader.index())?;
    let metadata = read_metadata(reader)?;
    let limits = decoder.budget().limits();
    let mut entries = Vec::new();

    for index in 0..reader.index().entries.len() {
        if !select(&reader.index().entries[index].name) {
            continue;
        }
        let native = reader.index().entries[index].clone();
        let raw_header = reader
            .read_entry_header(index)
            .map_err(ArchiveDecodeError::Reader)?;
        let packed = reader
            .read_entry_data(index)
            .map_err(ArchiveDecodeError::Reader)?;
        let data_state = if packed.is_some() {
            CfDataState::Present
        } else {
            CfDataState::Absent
        };
        let attributes = CfEntryAttributes::new(data_state, native.raw_address.clone())
            .map_err(|source| ArchiveDecodeError::Attributes {
                index,
                name: native.name.clone(),
                source,
            })?
            .encode();
        let (packed, unpacked, compression) = match packed {
            None => (Vec::new(), Vec::new(), CompressionKind::stored()),
            Some(packed) => {
                let encoding = classify(&native);
                let decoded = decoder.decode(encoding, &packed).map_err(|source| {
                    ArchiveDecodeError::Payload {
                        index,
                        name: native.name.clone(),
                        source,
                    }
                })?;
                let compression = match encoding {
                    PayloadEncoding::Stored => CompressionKind::stored(),
                    PayloadEncoding::RawDeflate => CompressionKind::raw_deflate(),
                };
                (packed, decoded.into_bytes(), compression)
            }
        };
        let entry = StorageEntry::new(
            StorageName::new(&native.name).map_err(|source| ArchiveDecodeError::StorageEntry {
                index,
                name: native.name.clone(),
                source,
            })?,
            StorageKey::new(&native.name).map_err(|source| ArchiveDecodeError::StorageEntry {
                index,
                name: native.name.clone(),
                source,
            })?,
            MultipartIdentity::single(),
            OpaqueStorageMetadata::new(attributes, raw_header).map_err(|source| {
                ArchiveDecodeError::StorageEntry {
                    index,
                    name: native.name.clone(),
                    source,
                }
            })?,
            StoragePayloads::new(packed, unpacked).map_err(|source| {
                ArchiveDecodeError::StorageEntry {
                    index,
                    name: native.name.clone(),
                    source,
                }
            })?,
            compression,
            StorageOrigin::new(source_profile.clone(), provenance.clone()),
        )
        .map_err(|source| ArchiveDecodeError::StorageEntry {
            index,
            name: native.name,
            source,
        })?;
        entries.push(entry);
    }

    // The retention budget travels with the traversal limits so that a caller
    // that derived them from the input file also gets a retention ceiling
    // scaled to that file, instead of the unreachable module constant.
    let image = StorageImage::with_retained_byte_limit(entries, limits.max_retained_bytes_usize())
        .map_err(ArchiveDecodeError::StorageImage)?;
    Ok(CfArchive { metadata, image })
}

fn bind_read_header(
    index: usize,
    name: &str,
    header: &[u8],
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<(), ArchiveDecodeError> {
    let raw = header.get(20..).ok_or(ArchiveDecodeError::Reader(
        ReaderError::ElementHeaderTooShort {
            index,
            actual: header.len(),
        },
    ))?;
    if !raw.len().is_multiple_of(2) {
        return Err(ArchiveDecodeError::Reader(
            ReaderError::OddElementNameLength {
                index,
                actual: raw.len(),
            },
        ));
    }
    let units = raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|unit| *unit != 0);
    let mut expected = name.encode_utf16();
    for (offset, unit) in units.enumerate() {
        if offset.is_multiple_of(4096) {
            check().map_err(ArchiveDecodeError::Resource)?;
        }
        if expected.next() != Some(unit) {
            return Err(ArchiveDecodeError::Reader(
                ReaderError::InvalidElementName { index },
            ));
        }
    }
    if expected.next().is_some() {
        return Err(ArchiveDecodeError::Reader(
            ReaderError::InvalidElementName { index },
        ));
    }
    check().map_err(ArchiveDecodeError::Resource)?;
    Ok(())
}

/// Convenience decoder for profiles where all present top-level entries use
/// one explicitly selected representation.
pub fn decode_archive_uniform<R: Read + Seek>(
    source: R,
    limits: ResourceLimits,
    source_profile: StorageProfileId,
    provenance: StorageProvenance,
    encoding: PayloadEncoding,
) -> Result<CfArchive, ArchiveDecodeError> {
    decode_archive(source, limits, source_profile, provenance, |_| encoding)
}

pub fn decode_archive_with_policy<R, C>(
    source: R,
    limits: ResourceLimits,
    source_profile: StorageProfileId,
    provenance: StorageProvenance,
    classify: C,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<CfArchive, ArchiveDecodeError>
where
    R: Read + Seek,
    C: FnMut(&EntryIndex) -> PayloadEncoding,
{
    check().map_err(ArchiveDecodeError::Resource)?;
    if policy == SourceOperationPolicy::Bounded {
        let archive = decode_archive(source, limits, source_profile, provenance, classify)?;
        check().map_err(ArchiveDecodeError::Resource)?;
        return Ok(archive);
    }
    let checkpoints = crate::checked_io::IoCheck::new(check);
    let result = decode_owned_archive(
        checkpoints.wrap(source),
        limits,
        source_profile,
        provenance,
        classify,
        &mut || checkpoints.check(),
    );
    if let Some(error) = checkpoints.take_failure() {
        return Err(ArchiveDecodeError::Resource(error));
    }
    result
}

/// The complete owned image is not a packed-only projection. Preserve native
/// attributes, exact header bytes, absent-vs-present state and both payloads.
/// No declared count or compressed expansion ratio becomes an allocation quota.
fn decode_owned_archive<R: Read + Seek, C: FnMut(&EntryIndex) -> PayloadEncoding>(
    source: R,
    limits: ResourceLimits,
    source_profile: StorageProfileId,
    provenance: StorageProvenance,
    mut classify: C,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<CfArchive, ArchiveDecodeError> {
    let policy = SourceOperationPolicy::Source;
    let mut reader = StreamingReader::open_with_policy(source, limits, policy, check)
        .map_err(ArchiveDecodeError::Reader)?;
    reject_duplicate_names_source(reader.index(), check)?;
    let metadata = read_metadata(&mut reader)?;
    let mut decoder = PayloadDecoder::with_policy(limits, policy);
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(reader.index().entries.len())
        .map_err(|error| archive_allocation("CF owned records", error))?;
    for index in 0..reader.index().entries.len() {
        check().map_err(ArchiveDecodeError::Resource)?;
        // Do not clone the indexed chain/page graph. Only the actual name
        // and bounded physical address record are needed after source IO.
        let native = &reader.index().entries[index];
        let name = archive_text(&native.name)?;
        let raw_address = native.raw_address.clone();
        let encoding = native.data.as_ref().map(|_| classify(native));
        let raw_header = reader
            .read_entry_header(index)
            .map_err(ArchiveDecodeError::Reader)?;
        // The retained physical header is read again after indexing. A
        // changed/malformed name must not silently acquire the earlier key.
        bind_read_header(index, &name, &raw_header, check)?;
        let packed = reader
            .read_entry_data_checked(index, check)
            .map_err(ArchiveDecodeError::Reader)?;
        let state = if packed.is_some() {
            CfDataState::Present
        } else {
            CfDataState::Absent
        };
        let attributes = CfEntryAttributes::new(state, raw_address)
            .map_err(|source| ArchiveDecodeError::Attributes {
                index,
                name: name.clone(),
                source,
            })?
            .encode();
        let (packed, unpacked, compression) = match (packed, encoding) {
            (None, None) => (Vec::new(), Vec::new(), CompressionKind::stored()),
            (Some(packed), Some(encoding)) => {
                let decoded = decoder
                    .decode_with_check(encoding, &packed, check)
                    .map_err(|source| ArchiveDecodeError::Payload {
                        index,
                        name: name.clone(),
                        source,
                    })?;
                let compression = match encoding {
                    PayloadEncoding::Stored => CompressionKind::stored(),
                    PayloadEncoding::RawDeflate => CompressionKind::raw_deflate(),
                };
                (packed, decoded.into_bytes(), compression)
            }
            _ => unreachable!("the indexed data presence controls read_entry_data_checked"),
        };
        let contextual = |source| ArchiveDecodeError::StorageEntry {
            index,
            name: name.clone(),
            source,
        };
        let logical_name =
            StorageName::new_with_policy(&name, policy, check).map_err(contextual)?;
        let logical_key = StorageKey::new_with_policy(&name, policy, check).map_err(contextual)?;
        let opaque =
            OpaqueStorageMetadata::from_owned_with_policy(attributes, raw_header, policy, check)
                .map_err(contextual)?;
        let payloads =
            StoragePayloads::from_owned_bytes(packed, unpacked, check).map_err(contextual)?;
        let origin = StorageOrigin::new(
            source_profile.clone(),
            provenance.try_clone_owned(check).map_err(contextual)?,
        );
        let entry = StorageEntry::new(
            logical_name,
            logical_key,
            MultipartIdentity::single(),
            opaque,
            payloads,
            compression,
            origin,
        )
        .map_err(contextual)?;
        entries.push(entry);
    }
    let image = StorageImage::from_owned_entries(entries, check)
        .map_err(ArchiveDecodeError::StorageImage)?;
    check().map_err(ArchiveDecodeError::Resource)?;
    Ok(CfArchive { metadata, image })
}

pub fn decode_archive_uniform_with_policy<R: Read + Seek>(
    source: R,
    limits: ResourceLimits,
    source_profile: StorageProfileId,
    provenance: StorageProvenance,
    encoding: PayloadEncoding,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<CfArchive, ArchiveDecodeError> {
    decode_archive_with_policy(
        source,
        limits,
        source_profile,
        provenance,
        |_| encoding,
        policy,
        check,
    )
}

/// Reads the exact packed top-level records without eagerly decoding payloads.
/// This is the source-export boundary: family decoders consume these same
/// packed bytes later, so retaining a second unpacked copy here is redundant.
pub fn decode_packed_archive<R: Read + Seek>(
    source: R,
    limits: ResourceLimits,
    source_profile: StorageProfileId,
) -> Result<PackedCfArchive, ArchiveDecodeError> {
    let mut reader = StreamingReader::open(source, limits).map_err(ArchiveDecodeError::Reader)?;
    reject_duplicate_names(reader.index())?;
    let metadata = read_metadata(&mut reader)?;
    let mut entries = Vec::with_capacity(reader.index().entries.len());
    for index in 0..reader.index().entries.len() {
        let name = reader.index().entries[index].name.clone();
        let payload = reader
            .read_entry_data(index)
            .map_err(ArchiveDecodeError::Reader)?
            .unwrap_or_default();
        entries.push(PackedCfEntry { name, payload });
    }
    Ok(PackedCfArchive {
        metadata,
        source_profile,
        entries,
    })
}

/// Reads packed records with explicitly selected Source accounting and checks.
/// Payload interpretation remains with the caller; this never infers encoding.
pub fn decode_packed_archive_with_policy<R: Read + Seek>(
    source: R,
    limits: ResourceLimits,
    source_profile: StorageProfileId,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<PackedCfArchive, ArchiveDecodeError> {
    check().map_err(ArchiveDecodeError::Resource)?;
    if policy == SourceOperationPolicy::Bounded {
        let archive = decode_packed_archive(source, limits, source_profile)?;
        check().map_err(ArchiveDecodeError::Resource)?;
        return Ok(archive);
    }
    let mut reader = StreamingReader::open_with_policy(source, limits, policy, check)
        .map_err(ArchiveDecodeError::Reader)?;
    let mut first = HashMap::new();
    first
        .try_reserve(reader.index().entries.len())
        .map_err(|error| archive_allocation("CF name inventory", error))?;
    for (index, entry) in reader.index().entries.iter().enumerate() {
        check().map_err(ArchiveDecodeError::Resource)?;
        if let Some(previous) = first.insert(entry.name.as_str(), index) {
            return Err(ArchiveDecodeError::DuplicateName {
                name: archive_text(&entry.name)?,
                first_index: previous,
                duplicate_index: index,
            });
        }
    }
    drop(first);
    let metadata = read_metadata(&mut reader)?;
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(reader.index().entries.len())
        .map_err(|error| archive_allocation("CF packed records", error))?;
    for index in 0..reader.index().entries.len() {
        check().map_err(ArchiveDecodeError::Resource)?;
        let name = archive_text(&reader.index().entries[index].name)?;
        let payload = reader
            .read_entry_data_checked(index, check)
            .map_err(ArchiveDecodeError::Reader)?
            .unwrap_or_default();
        entries.push(PackedCfEntry { name, payload });
    }
    check().map_err(ArchiveDecodeError::Resource)?;
    Ok(PackedCfArchive {
        metadata,
        source_profile,
        entries,
    })
}

fn archive_allocation(
    resource: &'static str,
    error: std::collections::TryReserveError,
) -> ArchiveDecodeError {
    ArchiveDecodeError::Resource(StorageBuildError::AllocationFailed {
        resource,
        reason: error.to_string(),
    })
}
fn archive_text(value: &str) -> Result<String, ArchiveDecodeError> {
    let mut text = String::new();
    text.try_reserve_exact(value.len())
        .map_err(|error| archive_allocation("CF physical name", error))?;
    text.push_str(value);
    Ok(text)
}

fn reject_duplicate_names(index: &ContainerIndex) -> Result<(), ArchiveDecodeError> {
    let mut first = BTreeMap::<&str, usize>::new();
    for (entry_index, entry) in index.entries.iter().enumerate() {
        if let Some(first_index) = first.insert(&entry.name, entry_index) {
            return Err(ArchiveDecodeError::DuplicateName {
                name: entry.name.clone(),
                first_index,
                duplicate_index: entry_index,
            });
        }
    }
    Ok(())
}

fn reject_duplicate_names_source(
    index: &ContainerIndex,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<(), ArchiveDecodeError> {
    let mut first = HashMap::new();
    first
        .try_reserve(index.entries.len())
        .map_err(|error| archive_allocation("CF name inventory", error))?;
    for (entry_index, entry) in index.entries.iter().enumerate() {
        check().map_err(ArchiveDecodeError::Resource)?;
        if let Some(first_index) = first.insert(entry.name.as_str(), entry_index) {
            return Err(ArchiveDecodeError::DuplicateName {
                name: archive_text(&entry.name)?,
                first_index,
                duplicate_index: entry_index,
            });
        }
    }
    Ok(())
}

pub(crate) fn read_metadata<R: Read + Seek>(
    reader: &mut StreamingReader<R>,
) -> Result<CfArchiveMetadata, ArchiveDecodeError> {
    let index = reader.index();
    let revision = index.revision;
    let base_offset = index.base_offset;
    let stream_length = index.stream_length;
    let storage_version = index.storage_version;
    let raw_file_header = index.raw_file_header.clone();
    let (page_offset, reserved_offset) = match revision {
        Revision::Format15 => (4, 12),
        Revision::Format16 => (8, 16),
    };
    let page_size = u32::from_le_bytes(
        raw_file_header[page_offset..page_offset + 4]
            .try_into()
            .expect("indexed file header contains page size"),
    );
    let reserved = u32::from_le_bytes(
        raw_file_header[reserved_offset..reserved_offset + 4]
            .try_into()
            .expect("indexed file header contains reserved word"),
    );
    let preamble_length = usize::try_from(base_offset)
        .map_err(|_| ArchiveDecodeError::PreambleLengthOverflow { base_offset })?;
    let mut raw_preamble = vec![0; preamble_length];
    if preamble_length != 0 {
        reader
            .source_mut()
            .seek(SeekFrom::Start(0))
            .map_err(|error| ArchiveDecodeError::Io {
                operation: "seek to preamble",
                position: 0,
                kind: error.kind(),
            })?;
        reader
            .source_mut()
            .read_exact(&mut raw_preamble)
            .map_err(|error| ArchiveDecodeError::Io {
                operation: "read preamble",
                position: 0,
                kind: error.kind(),
            })?;
    }
    Ok(CfArchiveMetadata {
        revision,
        base_offset,
        stream_length,
        page_size,
        storage_version,
        reserved,
        raw_file_header,
        raw_preamble,
    })
}

#[derive(Debug)]
pub enum ArchiveDecodeError {
    Resource(StorageBuildError),
    Reader(ReaderError),
    DuplicateName {
        name: String,
        first_index: usize,
        duplicate_index: usize,
    },
    Payload {
        index: usize,
        name: String,
        source: PayloadDecodeError,
    },
    StorageEntry {
        index: usize,
        name: String,
        source: StorageBuildError,
    },
    StorageImage(StorageBuildError),
    Attributes {
        index: usize,
        name: String,
        source: CfEntryAttributesError,
    },
    PreambleLengthOverflow {
        base_offset: u64,
    },
    Io {
        operation: &'static str,
        position: u64,
        kind: std::io::ErrorKind,
    },
}

impl fmt::Display for ArchiveDecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Resource(source) => source.fmt(formatter),
            Self::Reader(source) => source.fmt(formatter),
            Self::DuplicateName {
                name,
                first_index,
                duplicate_index,
            } => write!(
                formatter,
                "CF archive entry `{name}` is duplicated at TOC indexes {first_index} and {duplicate_index}"
            ),
            Self::Payload {
                index,
                name,
                source,
            } => write!(
                formatter,
                "CF archive payload {index} (`{name}`) cannot be decoded: {source}"
            ),
            Self::StorageEntry {
                index,
                name,
                source,
            } => write!(
                formatter,
                "CF archive entry {index} (`{name}`) cannot enter StorageImage: {source}"
            ),
            Self::StorageImage(source) => {
                write!(
                    formatter,
                    "decoded CF archive is not a valid StorageImage: {source}"
                )
            }
            Self::Attributes {
                index,
                name,
                source,
            } => write!(
                formatter,
                "CF archive entry {index} (`{name}`) attributes cannot be retained: {source}"
            ),
            Self::PreambleLengthOverflow { base_offset } => write!(
                formatter,
                "CF archive base offset {base_offset} does not fit in memory address space"
            ),
            Self::Io {
                operation,
                position,
                kind,
            } => write!(
                formatter,
                "CF archive {operation} failed at offset {position}: {kind}"
            ),
        }
    }
}

impl Error for ArchiveDecodeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Resource(source) => Some(source),
            Self::Reader(source) => Some(source),
            Self::Payload { source, .. } => Some(source),
            Self::StorageEntry { source, .. } | Self::StorageImage(source) => Some(source),
            Self::Attributes { source, .. } => Some(source),
            Self::DuplicateName { .. } | Self::PreambleLengthOverflow { .. } | Self::Io { .. } => {
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use ibcmd_core::{
        artifact::StorageProfileId, limits::ResourceLimits, storage::StorageProvenance,
    };
    use ibcmd_v8::{
        format::Revision,
        writer::{Format15Document, Format15Element, write_format15_to_vec},
    };

    use crate::payload::{PayloadEncoding, encode_payload};

    use super::{
        ArchiveDecodeError, CfDataState, CfEntryAttributes, decode_archive, decode_archive_uniform,
        decode_packed_archive,
    };

    fn origin(revision: &str) -> (StorageProfileId, StorageProvenance) {
        (
            StorageProfileId::parse(&format!("storage:cf-{revision}-clean-room")).unwrap(),
            StorageProvenance::new("checked-in clean-room CF fixture").unwrap(),
        )
    }

    #[test]
    fn source_packed_archive_keeps_both_native_revisions_and_cancellation() {
        use ibcmd_core::{source_policy::SourceOperationPolicy, storage::StorageBuildError};
        for fixture in [
            include_str!("../../../tests/fixtures/cf/format15-clean-room.cf.b64"),
            include_str!("../../../tests/fixtures/cf/format16-clean-room.cf.b64"),
        ] {
            let bytes = decode_base64(fixture);
            let profile = StorageProfileId::parse("storage:test").unwrap();
            let bounded = decode_packed_archive(
                Cursor::new(&bytes),
                ResourceLimits::default(),
                profile.clone(),
            )
            .unwrap();
            let mut calls = 0;
            let source = super::decode_packed_archive_with_policy(
                Cursor::new(&bytes),
                ResourceLimits::new(1, 1, 1, 1, 1).unwrap(),
                profile.clone(),
                SourceOperationPolicy::Source,
                &mut || {
                    calls += 1;
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(source.metadata(), bounded.metadata());
            assert_eq!(source.entries(), bounded.entries());
            for fail_at in [1, calls / 2, calls] {
                let mut current = 0;
                let error = super::decode_packed_archive_with_policy(
                    Cursor::new(&bytes),
                    ResourceLimits::default(),
                    profile.clone(),
                    SourceOperationPolicy::Source,
                    &mut || {
                        current += 1;
                        if current == fail_at {
                            Err(StorageBuildError::Interrupted(
                                "controlled cancellation".into(),
                            ))
                        } else {
                            Ok(())
                        }
                    },
                )
                .unwrap_err();
                let mut cause: &(dyn std::error::Error + 'static) = &error;
                while let Some(next) = cause.source() {
                    cause = next;
                }
                assert!(
                    matches!(
                        cause.downcast_ref::<StorageBuildError>(),
                        Some(StorageBuildError::Interrupted(_))
                    ),
                    "{error}"
                );
                assert_eq!(current, fail_at);
            }
        }
    }

    #[test]
    fn source_packed_archive_preserves_records_and_duplicate_refusal() {
        use ibcmd_core::source_policy::SourceOperationPolicy;
        let limits = ResourceLimits::new(1, 1, 1, 1, 1).unwrap();
        let bytes = write_format15_to_vec(&Format15Document::new(
            4,
            vec![
                Format15Element::named("first", Some(b"first".to_vec())),
                Format15Element::named("second", Some(b"second".to_vec())),
            ],
        ))
        .unwrap();
        let profile = StorageProfileId::parse("storage:test").unwrap();
        assert!(decode_packed_archive(Cursor::new(&bytes), limits, profile.clone()).is_err());
        let source = super::decode_packed_archive_with_policy(
            Cursor::new(&bytes),
            limits,
            profile.clone(),
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(
            source
                .entries()
                .iter()
                .map(|entry| (entry.name(), entry.payload()))
                .collect::<Vec<_>>(),
            vec![
                ("first", b"first".as_slice()),
                ("second", b"second".as_slice())
            ]
        );
        let duplicate = write_format15_to_vec(&Format15Document::new(
            4,
            vec![
                Format15Element::named("same", Some(b"first".to_vec())),
                Format15Element::named("same", Some(b"second".to_vec())),
            ],
        ))
        .unwrap();
        let old = decode_packed_archive(
            Cursor::new(&duplicate),
            ResourceLimits::default(),
            profile.clone(),
        )
        .err()
        .unwrap();
        let new = super::decode_packed_archive_with_policy(
            Cursor::new(&duplicate),
            ResourceLimits::default(),
            profile,
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .err()
        .unwrap();
        assert_eq!(new.to_string(), old.to_string());
    }

    #[test]
    fn both_clean_room_revisions_map_deterministically_in_source_order() {
        let fixtures = [
            (
                "format15",
                decode_base64(include_str!(
                    "../../../tests/fixtures/cf/format15-clean-room.cf.b64"
                )),
                Revision::Format15,
                0,
            ),
            (
                "format16",
                decode_base64(include_str!(
                    "../../../tests/fixtures/cf/format16-clean-room.cf.b64"
                )),
                Revision::Format16,
                ibcmd_v8::format16::BASE_OFFSET,
            ),
        ];
        for (name, bytes, expected_revision, expected_base) in fixtures {
            let (profile, provenance) = origin(name);
            let first = decode_archive_uniform(
                Cursor::new(&bytes),
                ResourceLimits::default(),
                profile.clone(),
                provenance.clone(),
                PayloadEncoding::RawDeflate,
            )
            .unwrap();
            let second = decode_archive_uniform(
                Cursor::new(&bytes),
                ResourceLimits::default(),
                profile,
                provenance,
                PayloadEncoding::RawDeflate,
            )
            .unwrap();

            assert_eq!(first.metadata().revision(), expected_revision);
            assert_eq!(first.metadata().base_offset(), expected_base as u64);
            assert_eq!(first.metadata().raw_preamble().len(), expected_base);
            assert_eq!(first.image().sha256(), second.image().sha256());
            assert_eq!(
                first
                    .image()
                    .entries()
                    .iter()
                    .map(|entry| entry.logical_key().as_str())
                    .collect::<Vec<_>>(),
                [
                    "11111111-1111-4111-8111-111111111111",
                    "22222222-2222-4222-8222-222222222222",
                    "root",
                    "version",
                    "versions",
                ]
            );
            for required in [
                "11111111-1111-4111-8111-111111111111",
                "root",
                "version",
                "versions",
            ] {
                let entry = first.entry(required).unwrap();
                assert_eq!(entry.multipart().part_count(), 1);
                assert_eq!(entry.compression().as_str(), "raw-deflate");
                assert_ne!(entry.packed_payload(), entry.unpacked_payload());
                let attributes = CfEntryAttributes::decode(entry.attributes()).unwrap();
                assert_eq!(attributes.data_state(), CfDataState::Present);
                assert_eq!(
                    attributes.raw_address().len(),
                    if expected_revision == Revision::Format15 {
                        12
                    } else {
                        24
                    }
                );
            }
        }
    }

    #[test]
    fn packed_projection_preserves_exact_order_names_and_payloads() {
        let bytes = decode_base64(include_str!(
            "../../../tests/fixtures/cf/format15-clean-room.cf.b64"
        ));
        let (profile, provenance) = origin("format15-packed");
        let full = decode_archive_uniform(
            Cursor::new(&bytes),
            ResourceLimits::default(),
            profile.clone(),
            provenance,
            PayloadEncoding::RawDeflate,
        )
        .unwrap();
        let packed = decode_packed_archive(
            Cursor::new(bytes),
            ResourceLimits::default(),
            profile.clone(),
        )
        .unwrap();

        assert_eq!(packed.source_profile(), &profile);
        assert_eq!(packed.metadata(), full.metadata());
        assert_eq!(packed.entries().len(), full.image().entries().len());
        for (packed, full) in packed.entries().iter().zip(full.image().entries()) {
            assert_eq!(packed.name(), full.logical_name().as_str());
            assert_eq!(packed.payload(), full.packed_payload());
        }
    }

    #[test]
    fn suffix_absent_state_and_mixed_explicit_encodings_remain_distinct() {
        let limits = ResourceLimits::default();
        let compressed = encode_payload(PayloadEncoding::RawDeflate, b"inflated", limits).unwrap();
        let bytes = write_format15_to_vec(&Format15Document::new(
            5,
            vec![
                Format15Element::named(
                    "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa.3",
                    Some(b"stored".to_vec()),
                ),
                Format15Element::named("compressed", Some(compressed.clone())),
                Format15Element::named("absent", None),
            ],
        ))
        .unwrap();
        let (profile, provenance) = origin("mixed");
        let archive = decode_archive(Cursor::new(bytes), limits, profile, provenance, |entry| {
            if entry.name == "compressed" {
                PayloadEncoding::RawDeflate
            } else {
                PayloadEncoding::Stored
            }
        })
        .unwrap();

        let suffixed = archive
            .entry("aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa.3")
            .unwrap();
        assert_eq!(
            suffixed.logical_name().as_str(),
            suffixed.logical_key().as_str()
        );
        assert_eq!(suffixed.multipart().part_count(), 1);
        assert_eq!(suffixed.unpacked_payload(), b"stored");
        assert_eq!(
            archive.entry("compressed").unwrap().packed_payload(),
            compressed
        );
        assert_eq!(
            archive.entry("compressed").unwrap().unpacked_payload(),
            b"inflated"
        );
        let absent = archive.entry("absent").unwrap();
        assert!(absent.packed_payload().is_empty());
        assert_eq!(
            CfEntryAttributes::decode(absent.attributes())
                .unwrap()
                .data_state(),
            CfDataState::Absent
        );
    }

    #[test]
    fn duplicate_native_names_fail_before_storage_image_construction() {
        let bytes = write_format15_to_vec(&Format15Document::new(
            5,
            vec![
                Format15Element::named("root", Some(b"first".to_vec())),
                Format15Element::named("root", Some(b"second".to_vec())),
            ],
        ))
        .unwrap();
        let (profile, provenance) = origin("duplicate");
        let error = decode_archive_uniform(
            Cursor::new(bytes),
            ResourceLimits::default(),
            profile,
            provenance,
            PayloadEncoding::Stored,
        )
        .unwrap_err();

        assert!(matches!(
            error,
            ArchiveDecodeError::DuplicateName {
                name,
                first_index: 0,
                duplicate_index: 1,
            } if name == "root"
        ));
    }

    #[test]
    fn public_cf_attributes_reject_unencodable_address_length() {
        let error = CfEntryAttributes::new(CfDataState::Present, vec![0; 65_536]).unwrap_err();
        assert!(error.to_string().contains("exceeding 65535"));
    }

    fn decode_base64(source: &str) -> Vec<u8> {
        let mut output = Vec::new();
        let mut buffer = 0_u32;
        let mut bits = 0_u8;
        for byte in source.bytes().filter(|byte| !byte.is_ascii_whitespace()) {
            if byte == b'=' {
                break;
            }
            let value = match byte {
                b'A'..=b'Z' => byte - b'A',
                b'a'..=b'z' => byte - b'a' + 26,
                b'0'..=b'9' => byte - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => panic!("invalid fixture Base64 byte"),
            };
            buffer = (buffer << 6) | u32::from(value);
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                output.push(((buffer >> bits) & 0xff) as u8);
                buffer &= if bits == 0 { 0 } else { (1_u32 << bits) - 1 };
            }
        }
        output
    }
}
