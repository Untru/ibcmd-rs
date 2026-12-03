//! Bounded `Read + Seek` indexer for Format15 and Format16 containers.
//!
//! Opening a reader loads the TOC and element-name headers, but only indexes
//! data page headers. Entry payload bytes are fetched on an explicit read.

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    error::Error,
    fmt,
    io::{self, Read, Seek, SeekFrom},
};

use ibcmd_core::limits::{ResourceLimitError, ResourceLimits};
use ibcmd_core::{source_policy::SourceOperationPolicy, storage::StorageBuildError};

use crate::{format::Revision, format15, format16};

const ELEMENT_HEADER_PREFIX_SIZE: usize = 20;
const PAGE_MULTIPLIER: usize = 16;

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct PageIndex {
    /// Address relative to the primary container base.
    pub address: u64,
    /// Absolute stream offset of the page payload.
    pub payload_offset: u64,
    pub page_size: u64,
    pub data_length: u64,
    pub next_page_address: u64,
    pub raw_header: Vec<u8>,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct ChainIndex {
    pub data_size: u64,
    pub pages: Vec<PageIndex>,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct EntryIndex {
    pub name: String,
    pub raw_address: Vec<u8>,
    pub header: ChainIndex,
    pub data: Option<ChainIndex>,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct ContainerIndex {
    pub revision: Revision,
    pub base_offset: u64,
    pub stream_length: u64,
    pub raw_file_header: Vec<u8>,
    pub storage_version: u32,
    pub entries: Vec<EntryIndex>,
    pub indexed_pages: usize,
    pub encoded_payload_bytes: u64,
}

impl ContainerIndex {
    #[must_use]
    pub fn entry(&self, name: &str) -> Option<(usize, &EntryIndex)> {
        self.entries
            .iter()
            .enumerate()
            .find(|(_, entry)| entry.name == name)
    }
}

pub struct StreamingReader<R> {
    source: R,
    index: ContainerIndex,
    limits: ResourceLimits,
    policy: SourceOperationPolicy,
}

impl<R: Read + Seek> StreamingReader<R> {
    /// Opens with an explicitly selected operation policy and cooperative checks.
    pub fn open_with_policy(
        mut source: R,
        limits: ResourceLimits,
        policy: SourceOperationPolicy,
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<Self, ReaderError> {
        check().map_err(ReaderError::Storage)?;
        let index = build_index(&mut source, limits, policy, check)?;
        check().map_err(ReaderError::Storage)?;
        Ok(Self {
            source,
            index,
            limits,
            policy,
        })
    }

    pub fn read_entry_data_checked(
        &mut self,
        index: usize,
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<Option<Vec<u8>>, ReaderError> {
        check().map_err(ReaderError::Storage)?;
        let chain = &self
            .index
            .entries
            .get(index)
            .ok_or(ReaderError::EntryIndexOutOfRange {
                index,
                count: self.index.entries.len(),
            })?
            .data;
        let data = chain
            .as_ref()
            .map(|chain| {
                read_chain_payload(
                    &mut self.source,
                    chain,
                    if self.policy == SourceOperationPolicy::Source {
                        self.index.stream_length
                    } else {
                        self.limits.max_encoded_bytes()
                    },
                    self.policy,
                    check,
                )
            })
            .transpose()?;
        check().map_err(ReaderError::Storage)?;
        Ok(data)
    }

    pub fn open(source: R, limits: ResourceLimits) -> Result<Self, ReaderError> {
        Self::open_with_policy(source, limits, SourceOperationPolicy::Bounded, &mut || {
            Ok(())
        })
    }

    pub fn open_default(source: R) -> Result<Self, ReaderError> {
        Self::open(source, ResourceLimits::default())
    }

    pub const fn index(&self) -> &ContainerIndex {
        &self.index
    }

    pub const fn source(&self) -> &R {
        &self.source
    }

    pub fn source_mut(&mut self) -> &mut R {
        &mut self.source
    }

    pub fn into_inner(self) -> R {
        self.source
    }

    pub fn read_entry_header(&mut self, index: usize) -> Result<Vec<u8>, ReaderError> {
        let chain = &self
            .index
            .entries
            .get(index)
            .ok_or(ReaderError::EntryIndexOutOfRange {
                index,
                count: self.index.entries.len(),
            })?
            .header;
        read_chain_payload(
            &mut self.source,
            chain,
            if self.policy == SourceOperationPolicy::Source {
                self.index.stream_length
            } else {
                self.limits.max_encoded_bytes()
            },
            self.policy,
            &mut || Ok(()),
        )
    }

    pub fn read_entry_data(&mut self, index: usize) -> Result<Option<Vec<u8>>, ReaderError> {
        self.read_entry_data_checked(index, &mut || Ok(()))
    }

    pub fn read_named_data(&mut self, name: &str) -> Result<Option<Vec<u8>>, ReaderError> {
        let Some((index, _)) = self.index.entry(name) else {
            return Ok(None);
        };
        self.read_entry_data(index)
    }
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub enum ReaderError {
    Storage(StorageBuildError),
    Io {
        operation: &'static str,
        position: u64,
        kind: io::ErrorKind,
    },
    InputTooShort {
        minimum: u64,
        actual: u64,
    },
    UnknownSignature {
        found: u32,
    },
    UnexpectedFileMarker {
        revision: Revision,
        found: u64,
    },
    RangeOverflow {
        address: u64,
        length: u64,
    },
    RangeOutOfBounds {
        address: u64,
        length: u64,
        stream_length: u64,
    },
    InvalidBlockHeader {
        address: u64,
    },
    InvalidHexField {
        address: u64,
        field_offset: usize,
    },
    Cycle {
        start_address: u64,
        address: u64,
    },
    RepeatedAddress {
        address: u64,
        claimed_by: u64,
    },
    Overlap {
        address: u64,
        end: u64,
        conflicting_address: u64,
        conflicting_end: u64,
    },
    SizeMismatch {
        start_address: u64,
        declared_size: u64,
        collected_size: u64,
        next_page_address: Option<u64>,
    },
    TocSizeNotDivisible {
        size: u64,
        record_size: usize,
    },
    InvalidAddressTableMarker {
        index: usize,
        found: u64,
    },
    AbsentHeaderAddress {
        index: usize,
    },
    ElementHeaderTooShort {
        index: usize,
        actual: usize,
    },
    OddElementNameLength {
        index: usize,
        actual: usize,
    },
    InvalidElementName {
        index: usize,
    },
    PageCountExceeded {
        maximum: usize,
        actual: usize,
    },
    StructuralBytesExceeded {
        maximum: u64,
        actual: u64,
    },
    EntryIndexOutOfRange {
        index: usize,
        count: usize,
    },
    Limit(ResourceLimitError),
}

impl fmt::Display for ReaderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Storage(source) => fmt::Display::fmt(source, formatter),
            Self::Io {
                operation,
                position,
                kind,
            } => write!(
                formatter,
                "stream {operation} failed at offset {position}: {kind}"
            ),
            Self::InputTooShort { minimum, actual } => write!(
                formatter,
                "stream is too short: expected at least {minimum} bytes, got {actual}"
            ),
            Self::UnknownSignature { found } => write!(
                formatter,
                "unknown V8 stream signature: first word is 0x{found:08x}"
            ),
            Self::UnexpectedFileMarker { revision, found } => write!(
                formatter,
                "unexpected {revision:?} file marker 0x{found:016x}"
            ),
            Self::RangeOverflow { address, length } => write!(
                formatter,
                "stream range overflows u64: address {address}, length {length}"
            ),
            Self::RangeOutOfBounds {
                address,
                length,
                stream_length,
            } => write!(
                formatter,
                "stream range is out of bounds: address {address}, length {length}, stream length {stream_length}"
            ),
            Self::InvalidBlockHeader { address } => {
                write!(formatter, "invalid streamed block header at {address}")
            }
            Self::InvalidHexField {
                address,
                field_offset,
            } => write!(
                formatter,
                "invalid streamed block hex field at {address}+{field_offset}"
            ),
            Self::Cycle {
                start_address,
                address,
            } => write!(
                formatter,
                "streamed chain at {start_address} cycles through {address}"
            ),
            Self::RepeatedAddress {
                address,
                claimed_by,
            } => write!(
                formatter,
                "streamed page {address} is already claimed by chain {claimed_by}"
            ),
            Self::Overlap {
                address,
                end,
                conflicting_address,
                conflicting_end,
            } => write!(
                formatter,
                "streamed page extent {address}..{end} overlaps {conflicting_address}..{conflicting_end}"
            ),
            Self::SizeMismatch {
                start_address,
                declared_size,
                collected_size,
                next_page_address,
            } => write!(
                formatter,
                "streamed chain at {start_address} declares {declared_size} bytes, indexed {collected_size}, next {next_page_address:?}"
            ),
            Self::TocSizeNotDivisible { size, record_size } => write!(
                formatter,
                "streamed TOC size {size} is not divisible by record size {record_size}"
            ),
            Self::InvalidAddressTableMarker { index, found } => write!(
                formatter,
                "invalid streamed address marker at entry {index}: 0x{found:016x}"
            ),
            Self::AbsentHeaderAddress { index } => {
                write!(formatter, "streamed entry {index} has no header address")
            }
            Self::ElementHeaderTooShort { index, actual } => write!(
                formatter,
                "streamed entry {index} header is too short: {actual} bytes"
            ),
            Self::OddElementNameLength { index, actual } => write!(
                formatter,
                "streamed entry {index} UTF-16LE name has odd byte length {actual}"
            ),
            Self::InvalidElementName { index } => {
                write!(formatter, "streamed entry {index} name is invalid UTF-16LE")
            }
            Self::PageCountExceeded { maximum, actual } => write!(
                formatter,
                "streamed page index count {actual} exceeds maximum {maximum}"
            ),
            Self::StructuralBytesExceeded { maximum, actual } => write!(
                formatter,
                "streamed structural bytes {actual} exceed maximum {maximum}"
            ),
            Self::EntryIndexOutOfRange { index, count } => write!(
                formatter,
                "entry index {index} is out of range for {count} entries"
            ),
            Self::Limit(error) => error.fmt(formatter),
        }
    }
}

impl Error for ReaderError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Storage(error) => Some(error),
            Self::Limit(error) => Some(error),
            _ => None,
        }
    }
}

impl From<ResourceLimitError> for ReaderError {
    fn from(error: ResourceLimitError) -> Self {
        Self::Limit(error)
    }
}

#[derive(Clone, Copy)]
struct Layout {
    revision: Revision,
    base_offset: u64,
    file_header_size: usize,
    block_header_size: usize,
    field_width: usize,
    address_width: usize,
    record_size: usize,
    sentinel: u64,
}

impl Layout {
    fn format15() -> Self {
        Self {
            revision: Revision::Format15,
            base_offset: 0,
            file_header_size: format15::FILE_HEADER_SIZE,
            block_header_size: format15::BLOCK_HEADER_SIZE,
            field_width: 8,
            address_width: 4,
            record_size: format15::ELEMENT_ADDRESS_SIZE,
            sentinel: u64::from(format15::SENTINEL),
        }
    }

    fn format16() -> Self {
        Self {
            revision: Revision::Format16,
            base_offset: format16::BASE_OFFSET as u64,
            file_header_size: format16::FILE_HEADER_SIZE,
            block_header_size: format16::BLOCK_HEADER_SIZE,
            field_width: 16,
            address_width: 8,
            record_size: format16::ELEMENT_ADDRESS_SIZE,
            sentinel: format16::SENTINEL,
        }
    }
}

#[derive(Clone, Copy)]
struct BlockFields {
    data_size: u64,
    page_size: u64,
    next_page_address: u64,
}

#[derive(Clone, Copy)]
struct ClaimedRange {
    start: u64,
    end: u64,
    owner: u64,
    order: usize,
}

struct ClaimIndex {
    by_start: BTreeMap<u64, ClaimedRange>,
    next_order: usize,
}

impl ClaimIndex {
    fn with_initial(start: u64, end: u64, owner: u64) -> Self {
        let mut index = Self {
            by_start: BTreeMap::new(),
            next_order: 0,
        };
        index.insert_unchecked(start, end, owner);
        index
    }

    fn ensure_unclaimed(&self, address: u64, end: u64) -> Result<(), ReaderError> {
        let predecessor = self
            .by_start
            .range(..address)
            .next_back()
            .map(|(_, claimed)| claimed)
            .filter(|claimed| address < claimed.end);
        let mut successors = self
            .by_start
            .range(address..end)
            .map(|(_, claimed)| claimed);
        let successor = successors.next();
        let Some(mut conflict) = predecessor.or(successor) else {
            return Ok(());
        };

        // A malformed candidate may span multiple existing ranges. Preserve the
        // former linear check's observable error by reporting the earliest claim.
        if let Some(claimed) = successor
            && claimed.order < conflict.order
        {
            conflict = claimed;
        }
        for claimed in successors {
            if claimed.order < conflict.order {
                conflict = claimed;
            }
        }

        if address == conflict.start {
            return Err(ReaderError::RepeatedAddress {
                address,
                claimed_by: conflict.owner,
            });
        }
        Err(ReaderError::Overlap {
            address,
            end,
            conflicting_address: conflict.start,
            conflicting_end: conflict.end,
        })
    }

    fn insert_unchecked(&mut self, start: u64, end: u64, owner: u64) {
        let order = self.next_order;
        self.next_order += 1;
        let previous = self.by_start.insert(
            start,
            ClaimedRange {
                start,
                end,
                owner,
                order,
            },
        );
        debug_assert!(previous.is_none());
    }
}

struct IndexState {
    claims: ClaimIndex,
    pages: usize,
    maximum_pages: usize,
    policy: SourceOperationPolicy,
}

// Membership is never enumerated, so Source hashing preserves cycle diagnostics.
enum ChainAddresses {
    Bounded(BTreeSet<u64>),
    Source(HashSet<u64>),
}
impl ChainAddresses {
    fn new(policy: SourceOperationPolicy) -> Self {
        match policy {
            SourceOperationPolicy::Bounded => Self::Bounded(BTreeSet::new()),
            SourceOperationPolicy::Source => Self::Source(HashSet::new()),
        }
    }
    fn insert(&mut self, address: u64) -> Result<bool, ReaderError> {
        match self {
            Self::Bounded(values) => Ok(values.insert(address)),
            Self::Source(values) => {
                values
                    .try_reserve(1)
                    .map_err(|error| reader_allocation("CF chain address membership", error))?;
                Ok(values.insert(address))
            }
        }
    }
}

fn reader_allocation(
    resource: &'static str,
    error: std::collections::TryReserveError,
) -> ReaderError {
    ReaderError::Storage(StorageBuildError::AllocationFailed {
        resource,
        reason: error.to_string(),
    })
}

fn build_index<R: Read + Seek>(
    source: &mut R,
    limits: ResourceLimits,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<ContainerIndex, ReaderError> {
    let stream_length = stream_length(source)?;
    let layout = detect_layout(source, stream_length)?;
    let raw_file_header = read_vec_at(
        source,
        layout.base_offset,
        layout.file_header_size,
        stream_length,
    )?;
    let marker = read_address(&raw_file_header, 0, layout.address_width);
    let storage_offset = layout.address_width + 4;
    let storage_version = u32::from_le_bytes(
        raw_file_header[storage_offset..storage_offset + 4]
            .try_into()
            .unwrap(),
    );

    let maximum_pages = match policy {
        SourceOperationPolicy::Bounded => {
            limits.max_entries().saturating_mul(PAGE_MULTIPLIER).max(1)
        }
        // Every claimed page owns a disjoint physical header; a sparse large
        // file does not require allocating its possible page count up front.
        SourceOperationPolicy::Source => {
            usize::try_from(stream_length / layout.block_header_size as u64).unwrap_or(usize::MAX)
        }
    };
    let maximum_encoded = match policy {
        SourceOperationPolicy::Bounded => limits.max_encoded_bytes(),
        SourceOperationPolicy::Source => stream_length,
    };
    let mut state = IndexState {
        claims: ClaimIndex::with_initial(
            layout.base_offset,
            layout.base_offset + layout.file_header_size as u64,
            0,
        ),
        pages: 0,
        maximum_pages,
        policy,
    };
    index_free_pages(source, stream_length, layout, marker, &mut state, check)?;
    let toc = index_chain(
        source,
        stream_length,
        layout,
        layout.file_header_size as u64,
        &mut state,
        check,
    )?;
    let mut structural_bytes = toc.data_size;
    ensure_structural_limit(structural_bytes, maximum_encoded)?;
    let toc_bytes = read_chain_payload(source, &toc, maximum_encoded, policy, check)?;
    if toc_bytes.len() % layout.record_size != 0 {
        return Err(ReaderError::TocSizeNotDivisible {
            size: toc.data_size,
            record_size: layout.record_size,
        });
    }
    let entry_count = toc_bytes.len() / layout.record_size;
    if policy == SourceOperationPolicy::Bounded && entry_count > limits.max_entries() {
        return Err(ResourceLimitError::EntryCountExceeded {
            maximum: limits.max_entries(),
            actual: entry_count,
        }
        .into());
    }

    let mut entries = if policy == SourceOperationPolicy::Bounded {
        Vec::with_capacity(entry_count)
    } else {
        Vec::new()
    };
    if policy == SourceOperationPolicy::Source {
        entries
            .try_reserve_exact(entry_count)
            .map_err(|error| reader_allocation("CF container entries", error))?;
    }
    let mut encoded_payload_bytes = 0_u64;
    for (index, raw) in toc_bytes.chunks_exact(layout.record_size).enumerate() {
        check().map_err(ReaderError::Storage)?;
        let header_address = read_address(raw, 0, layout.address_width);
        let data_address = read_address(raw, layout.address_width, layout.address_width);
        let marker = read_address(raw, layout.address_width * 2, layout.address_width);
        if marker != layout.sentinel {
            return Err(ReaderError::InvalidAddressTableMarker {
                index,
                found: marker,
            });
        }
        if header_address == layout.sentinel {
            return Err(ReaderError::AbsentHeaderAddress { index });
        }

        let header = index_chain(
            source,
            stream_length,
            layout,
            header_address,
            &mut state,
            check,
        )?;
        structural_bytes = structural_bytes.checked_add(header.data_size).ok_or(
            ReaderError::StructuralBytesExceeded {
                maximum: maximum_encoded,
                actual: u64::MAX,
            },
        )?;
        ensure_structural_limit(structural_bytes, maximum_encoded)?;
        let header_bytes = read_chain_payload(source, &header, maximum_encoded, policy, check)?;
        let name = element_name(&header_bytes, index)?;

        let data = if data_address == layout.sentinel {
            None
        } else {
            let chain = index_chain(
                source,
                stream_length,
                layout,
                data_address,
                &mut state,
                check,
            )?;
            encoded_payload_bytes = encoded_payload_bytes.checked_add(chain.data_size).ok_or(
                ResourceLimitError::EncodedBytesExceeded {
                    maximum: maximum_encoded,
                    actual: u64::MAX,
                },
            )?;
            if encoded_payload_bytes > maximum_encoded {
                return Err(ResourceLimitError::EncodedBytesExceeded {
                    maximum: maximum_encoded,
                    actual: encoded_payload_bytes,
                }
                .into());
            }
            Some(chain)
        };
        entries.push(EntryIndex {
            name,
            raw_address: raw.to_vec(),
            header,
            data,
        });
    }

    Ok(ContainerIndex {
        revision: layout.revision,
        base_offset: layout.base_offset,
        stream_length,
        raw_file_header,
        storage_version,
        entries,
        indexed_pages: state.pages,
        encoded_payload_bytes,
    })
}

fn detect_layout<R: Read + Seek>(
    source: &mut R,
    stream_length: u64,
) -> Result<Layout, ReaderError> {
    if stream_length < 4 {
        return Err(ReaderError::InputTooShort {
            minimum: 4,
            actual: stream_length,
        });
    }
    let first = read_vec_at(source, 0, 4, stream_length)?;
    let marker = u32::from_le_bytes(first.try_into().unwrap());
    if marker != format15::SENTINEL
        && !matches_free_head(source, stream_length, Layout::format15(), u64::from(marker))?
    {
        return Err(ReaderError::UnknownSignature { found: marker });
    }

    let wide_position = format16::BASE_OFFSET as u64;
    if stream_length >= wide_position + 8 {
        let wide = read_vec_at(source, wide_position, 8, stream_length)?;
        let marker = u64::from_le_bytes(wide.try_into().unwrap());
        if marker == format16::SENTINEL
            || matches_free_head(source, stream_length, Layout::format16(), marker)?
        {
            return Ok(Layout::format16());
        }
    }
    Ok(Layout::format15())
}

fn matches_free_head<R: Read + Seek>(
    source: &mut R,
    stream_length: u64,
    layout: Layout,
    head: u64,
) -> Result<bool, ReaderError> {
    if head < layout.file_header_size as u64 {
        return Ok(false);
    }
    let Some(physical) = layout.base_offset.checked_add(head) else {
        return Ok(false);
    };
    let Some(end) = physical.checked_add(layout.block_header_size as u64) else {
        return Ok(false);
    };
    if end > stream_length {
        return Ok(false);
    }
    let toc = layout.base_offset + layout.file_header_size as u64;
    if read_vec_at(source, toc, 2, stream_length)? != b"\r\n" {
        return Ok(false);
    }
    let raw = read_vec_at(source, physical, layout.block_header_size, stream_length)?;
    Ok(parse_block_header(&raw, head, layout)
        .is_ok_and(|fields| fields.data_size == layout.sentinel))
}

/// Free pages are separate allocations linked through their next field.
/// They have no logical payload to concatenate. Claim them before the TOC,
/// so a live/free alias or cycle fails just like an alias of two live rows.
fn index_free_pages<R: Read + Seek>(
    source: &mut R,
    stream_length: u64,
    layout: Layout,
    start: u64,
    state: &mut IndexState,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<(), ReaderError> {
    let mut address = start;
    let mut seen = ChainAddresses::new(state.policy);
    while address != layout.sentinel {
        check().map_err(ReaderError::Storage)?;
        if !seen.insert(address)? {
            return Err(ReaderError::Cycle {
                start_address: start,
                address,
            });
        }
        let physical =
            layout
                .base_offset
                .checked_add(address)
                .ok_or(ReaderError::RangeOverflow {
                    address: layout.base_offset,
                    length: address,
                })?;
        let raw = read_vec_at(source, physical, layout.block_header_size, stream_length)?;
        let fields = parse_block_header(&raw, address, layout)?;
        if fields.data_size != layout.sentinel {
            return Err(ReaderError::InvalidBlockHeader { address });
        }
        let length = (layout.block_header_size as u64)
            .checked_add(fields.page_size)
            .ok_or(ReaderError::RangeOverflow {
                address: physical,
                length: fields.page_size,
            })?;
        let end = physical
            .checked_add(length)
            .ok_or(ReaderError::RangeOverflow {
                address: physical,
                length,
            })?;
        if end > stream_length {
            return Err(ReaderError::RangeOutOfBounds {
                address: physical,
                length,
                stream_length,
            });
        }
        state.claims.ensure_unclaimed(physical, end)?;
        state.claims.insert_unchecked(physical, end, start);
        state.pages = state
            .pages
            .checked_add(1)
            .ok_or(ReaderError::PageCountExceeded {
                maximum: state.maximum_pages,
                actual: usize::MAX,
            })?;
        if state.pages > state.maximum_pages {
            return Err(ReaderError::PageCountExceeded {
                maximum: state.maximum_pages,
                actual: state.pages,
            });
        }
        address = fields.next_page_address;
    }
    Ok(())
}

fn index_chain<R: Read + Seek>(
    source: &mut R,
    stream_length: u64,
    layout: Layout,
    start_address: u64,
    state: &mut IndexState,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<ChainIndex, ReaderError> {
    let mut address = start_address;
    let mut seen = ChainAddresses::new(state.policy);
    let mut pages = Vec::new();
    let mut declared_size = None;
    let mut collected = 0_u64;

    loop {
        check().map_err(ReaderError::Storage)?;
        if !seen.insert(address)? {
            return Err(ReaderError::Cycle {
                start_address,
                address,
            });
        }
        let physical =
            layout
                .base_offset
                .checked_add(address)
                .ok_or(ReaderError::RangeOverflow {
                    address: layout.base_offset,
                    length: address,
                })?;
        let header_end = physical
            .checked_add(layout.block_header_size as u64)
            .ok_or(ReaderError::RangeOverflow {
                address: physical,
                length: layout.block_header_size as u64,
            })?;
        state.claims.ensure_unclaimed(physical, header_end)?;
        let raw_header = read_vec_at(source, physical, layout.block_header_size, stream_length)?;
        let fields = parse_block_header(&raw_header, address, layout)?;
        let page_end =
            header_end
                .checked_add(fields.page_size)
                .ok_or(ReaderError::RangeOverflow {
                    address: header_end,
                    length: fields.page_size,
                })?;
        if page_end > stream_length {
            return Err(ReaderError::RangeOutOfBounds {
                address: physical,
                length: layout.block_header_size as u64 + fields.page_size,
                stream_length,
            });
        }
        state.claims.ensure_unclaimed(physical, page_end)?;

        state.pages = state
            .pages
            .checked_add(1)
            .ok_or(ReaderError::PageCountExceeded {
                maximum: state.maximum_pages,
                actual: usize::MAX,
            })?;
        if state.pages > state.maximum_pages {
            return Err(ReaderError::PageCountExceeded {
                maximum: state.maximum_pages,
                actual: state.pages,
            });
        }

        let total = *declared_size.get_or_insert(fields.data_size);
        let remaining = total.saturating_sub(collected);
        let data_length = remaining.min(fields.page_size);
        collected = collected
            .checked_add(data_length)
            .ok_or(ReaderError::SizeMismatch {
                start_address,
                declared_size: total,
                collected_size: u64::MAX,
                next_page_address: None,
            })?;
        state
            .claims
            .insert_unchecked(physical, page_end, start_address);
        if state.policy == SourceOperationPolicy::Source {
            pages
                .try_reserve(1)
                .map_err(|error| reader_allocation("CF chain pages", error))?;
        }
        pages.push(PageIndex {
            address,
            payload_offset: header_end,
            page_size: fields.page_size,
            data_length,
            next_page_address: fields.next_page_address,
            raw_header,
        });

        let next =
            (fields.next_page_address != layout.sentinel).then_some(fields.next_page_address);
        if collected == total {
            if next.is_some() {
                return Err(ReaderError::SizeMismatch {
                    start_address,
                    declared_size: total,
                    collected_size: collected,
                    next_page_address: next,
                });
            }
            return Ok(ChainIndex {
                data_size: total,
                pages,
            });
        }
        let Some(next_address) = next else {
            return Err(ReaderError::SizeMismatch {
                start_address,
                declared_size: total,
                collected_size: collected,
                next_page_address: None,
            });
        };
        if data_length == 0 {
            return Err(ReaderError::SizeMismatch {
                start_address,
                declared_size: total,
                collected_size: collected,
                next_page_address: Some(next_address),
            });
        }
        address = next_address;
    }
}

fn parse_block_header(
    raw: &[u8],
    address: u64,
    layout: Layout,
) -> Result<BlockFields, ReaderError> {
    let width = layout.field_width;
    if raw.len() != 3 * width + 7
        || raw[0..2] != *b"\r\n"
        || raw[2 + width] != b' '
        || raw[3 + 2 * width] != b' '
        || raw[4 + 3 * width] != b' '
        || raw[5 + 3 * width..] != *b"\r\n"
    {
        return Err(ReaderError::InvalidBlockHeader { address });
    }
    Ok(BlockFields {
        data_size: parse_hex(&raw[2..2 + width], address, 2)?,
        page_size: parse_hex(&raw[3 + width..3 + 2 * width], address, 3 + width)?,
        next_page_address: parse_hex(&raw[4 + 2 * width..4 + 3 * width], address, 4 + 2 * width)?,
    })
}

fn parse_hex(bytes: &[u8], address: u64, field_offset: usize) -> Result<u64, ReaderError> {
    let mut value = 0_u64;
    for byte in bytes {
        let digit = match byte {
            b'0'..=b'9' => u64::from(byte - b'0'),
            b'a'..=b'f' => u64::from(byte - b'a' + 10),
            b'A'..=b'F' => u64::from(byte - b'A' + 10),
            _ => {
                return Err(ReaderError::InvalidHexField {
                    address,
                    field_offset,
                });
            }
        };
        value = (value << 4) | digit;
    }
    Ok(value)
}

fn read_address(bytes: &[u8], offset: usize, width: usize) -> u64 {
    match width {
        4 => u64::from(u32::from_le_bytes(
            bytes[offset..offset + 4].try_into().unwrap(),
        )),
        8 => u64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap()),
        _ => unreachable!("supported V8 address widths are 4 and 8"),
    }
}

fn element_name(header: &[u8], index: usize) -> Result<String, ReaderError> {
    if header.len() < ELEMENT_HEADER_PREFIX_SIZE {
        return Err(ReaderError::ElementHeaderTooShort {
            index,
            actual: header.len(),
        });
    }
    let name = &header[ELEMENT_HEADER_PREFIX_SIZE..];
    if !name.len().is_multiple_of(2) {
        return Err(ReaderError::OddElementNameLength {
            index,
            actual: name.len(),
        });
    }
    let units = name
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|unit| *unit != 0)
        .collect::<Vec<_>>();
    String::from_utf16(&units).map_err(|_| ReaderError::InvalidElementName { index })
}

fn read_chain_payload<R: Read + Seek>(
    source: &mut R,
    chain: &ChainIndex,
    maximum: u64,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<Vec<u8>, ReaderError> {
    check().map_err(ReaderError::Storage)?;
    if chain.data_size > maximum {
        return Err(ResourceLimitError::EncodedBytesExceeded {
            maximum,
            actual: chain.data_size,
        }
        .into());
    }
    let capacity = usize::try_from(chain.data_size).map_err(|_| {
        ReaderError::Limit(ResourceLimitError::EncodedBytesExceeded {
            maximum,
            actual: chain.data_size,
        })
    })?;
    let mut output = if policy == SourceOperationPolicy::Bounded {
        Vec::with_capacity(capacity)
    } else {
        Vec::new()
    };
    if policy == SourceOperationPolicy::Source {
        output
            .try_reserve_exact(capacity)
            .map_err(|error| reader_allocation("CF chain payload", error))?;
    }
    for page in &chain.pages {
        check().map_err(ReaderError::Storage)?;
        let length = usize::try_from(page.data_length).map_err(|_| {
            ReaderError::Limit(ResourceLimitError::EncodedBytesExceeded {
                maximum,
                actual: page.data_length,
            })
        })?;
        let start = output.len();
        let end = start
            .checked_add(length)
            .ok_or(ResourceLimitError::EncodedBytesExceeded {
                maximum,
                actual: u64::MAX,
            })?;
        output.resize(end, 0);
        if policy == SourceOperationPolicy::Bounded {
            read_exact_at(source, page.payload_offset, &mut output[start..end])?;
        } else {
            let mut position = page.payload_offset;
            for chunk in output[start..end].chunks_mut(64 * 1024) {
                check().map_err(ReaderError::Storage)?;
                read_exact_at(source, position, chunk)?;
                position =
                    position
                        .checked_add(chunk.len() as u64)
                        .ok_or(ReaderError::RangeOverflow {
                            address: position,
                            length: chunk.len() as u64,
                        })?;
            }
        }
    }
    check().map_err(ReaderError::Storage)?;
    Ok(output)
}

fn ensure_structural_limit(actual: u64, maximum: u64) -> Result<(), ReaderError> {
    if actual > maximum {
        return Err(ReaderError::StructuralBytesExceeded { maximum, actual });
    }
    Ok(())
}

fn stream_length<R: Seek>(source: &mut R) -> Result<u64, ReaderError> {
    source
        .seek(SeekFrom::End(0))
        .map_err(|error| ReaderError::Io {
            operation: "length seek",
            position: 0,
            kind: error.kind(),
        })
}

fn read_vec_at<R: Read + Seek>(
    source: &mut R,
    position: u64,
    length: usize,
    stream_length: u64,
) -> Result<Vec<u8>, ReaderError> {
    let length_u64 = length as u64;
    let end = position
        .checked_add(length_u64)
        .ok_or(ReaderError::RangeOverflow {
            address: position,
            length: length_u64,
        })?;
    if end > stream_length {
        return Err(ReaderError::RangeOutOfBounds {
            address: position,
            length: length_u64,
            stream_length,
        });
    }
    let mut bytes = vec![0; length];
    read_exact_at(source, position, &mut bytes)?;
    Ok(bytes)
}

fn read_exact_at<R: Read + Seek>(
    source: &mut R,
    position: u64,
    bytes: &mut [u8],
) -> Result<(), ReaderError> {
    source
        .seek(SeekFrom::Start(position))
        .map_err(|error| ReaderError::Io {
            operation: "seek",
            position,
            kind: error.kind(),
        })?;
    source.read_exact(bytes).map_err(|error| ReaderError::Io {
        operation: "read",
        position,
        kind: error.kind(),
    })
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Read, Seek, SeekFrom};

    use ibcmd_core::limits::ResourceLimits;

    use super::{ClaimIndex, ClaimedRange, ReaderError, StreamingReader};
    use crate::format15;

    #[test]
    fn source_reader_uses_actual_container_instead_of_compatibility_shape_quotas() {
        use crate::writer::{Format15Document, Format15Element, write_format15_to_vec};
        use ibcmd_core::source_policy::SourceOperationPolicy;
        let document = Format15Document::new(
            4,
            vec![
                Format15Element::named("first", Some(b"first".to_vec())),
                Format15Element::named("second", Some(b"second".to_vec())),
            ],
        );
        let bytes = write_format15_to_vec(&document).unwrap();
        let limits = ResourceLimits::new(1, 1, 1024, 1024, 2).unwrap();
        assert!(StreamingReader::open(Cursor::new(&bytes), limits).is_err());
        let mut source = StreamingReader::open_with_policy(
            Cursor::new(&bytes),
            limits,
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(source.index().entries.len(), 2);
        assert_eq!(
            source
                .read_entry_data_checked(1, &mut || Ok(()))
                .unwrap()
                .unwrap(),
            b"second"
        );
        let tiny = ResourceLimits::new(1, 1, 1, 1, 1).unwrap();
        let mut source = StreamingReader::open_with_policy(
            Cursor::new(&bytes),
            tiny,
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(
            source
                .read_entry_data_checked(0, &mut || Ok(()))
                .unwrap()
                .unwrap(),
            b"first"
        );
    }

    #[test]
    fn source_reader_preserves_complete_container_corruption_refusals() {
        use crate::writer::{Format15Document, Format15Element, write_format15_to_vec};
        use ibcmd_core::source_policy::SourceOperationPolicy;
        let bytes = write_format15_to_vec(&Format15Document::new(
            4,
            vec![
                Format15Element::named("first", Some(b"first".to_vec())),
                Format15Element::named("second", Some(b"second".to_vec())),
            ],
        ))
        .unwrap();
        let toc = format15::FILE_HEADER_SIZE + format15::BLOCK_HEADER_SIZE;
        let address = std::mem::size_of::<u32>();
        let mut marker = bytes.clone();
        marker[toc + 2 * address..toc + 3 * address].fill(0);
        let mut overlap = bytes.clone();
        overlap
            [toc + format15::ELEMENT_ADDRESS_SIZE..toc + format15::ELEMENT_ADDRESS_SIZE + address]
            .copy_from_slice(&bytes[toc..toc + address]);
        let mut bad_address = bytes.clone();
        bad_address[toc + address..toc + 2 * address]
            .copy_from_slice(&(u32::MAX - 1).to_le_bytes());
        let mut cycle = bytes.clone();
        cycle[format15::FILE_HEADER_SIZE..toc].copy_from_slice(&block_header(
            1024,
            512,
            format15::FILE_HEADER_SIZE as u64,
            8,
        ));
        let truncated = bytes[..bytes.len() - 1].to_vec();
        for malformed in [marker, overlap, bad_address, cycle, truncated] {
            let bounded = StreamingReader::open(Cursor::new(&malformed), ResourceLimits::default())
                .err()
                .unwrap();
            let source = StreamingReader::open_with_policy(
                Cursor::new(&malformed),
                ResourceLimits::default(),
                SourceOperationPolicy::Source,
                &mut || Ok(()),
            )
            .err()
            .unwrap();
            assert_eq!(source, bounded);
        }
    }

    fn legacy_ensure_unclaimed(
        address: u64,
        end: u64,
        claims: &[ClaimedRange],
    ) -> Result<(), ReaderError> {
        for claimed in claims {
            if address == claimed.start {
                return Err(ReaderError::RepeatedAddress {
                    address,
                    claimed_by: claimed.owner,
                });
            }
            if address < claimed.end && claimed.start < end {
                return Err(ReaderError::Overlap {
                    address,
                    end,
                    conflicting_address: claimed.start,
                    conflicting_end: claimed.end,
                });
            }
        }
        Ok(())
    }

    #[test]
    fn claim_index_matches_legacy_overlap_errors() {
        let ranges = [(40, 50, 4), (0, 10, 0), (20, 30, 2), (60, 70, 6)];
        let mut index = ClaimIndex::with_initial(ranges[0].0, ranges[0].1, ranges[0].2);
        for &(start, end, owner) in &ranges[1..] {
            index.insert_unchecked(start, end, owner);
        }
        let legacy = ranges
            .into_iter()
            .enumerate()
            .map(|(order, (start, end, owner))| ClaimedRange {
                start,
                end,
                owner,
                order,
            })
            .collect::<Vec<_>>();

        for address in 0..80 {
            for end in address + 1..=80 {
                assert_eq!(
                    index.ensure_unclaimed(address, end),
                    legacy_ensure_unclaimed(address, end, &legacy),
                    "candidate range {address}..{end}"
                );
            }
        }
    }

    #[test]
    fn claim_index_accepts_adjacent_ranges() {
        let index = ClaimIndex::with_initial(10, 20, 10);

        assert_eq!(index.ensure_unclaimed(0, 10), Ok(()));
        assert_eq!(index.ensure_unclaimed(20, 30), Ok(()));
    }

    #[test]
    fn claim_index_reservation_failure_preserves_claims() {
        use ibcmd_core::storage::StorageBuildError;

        let mut index = ClaimIndex::with_initial(40, 50, 4).unwrap();
        index.insert_unchecked(0, 10, 0).unwrap();
        index.insert_unchecked(20, 30, 2).unwrap();
        let previous_error = index.ensure_unclaimed(0, 60);
        let error = index
            .insert_with_reserve(60, 70, 6, |nodes| nodes.try_reserve(usize::MAX))
            .unwrap_err();
        assert!(matches!(
            error,
            ReaderError::Storage(StorageBuildError::AllocationFailed {
                resource: "CF interval claim index",
                ..
            })
        ));
        assert_eq!(index.ensure_unclaimed(0, 60), previous_error);
        assert_eq!(index.ensure_unclaimed(60, 70), Ok(()));
        index.insert_unchecked(60, 70, 6).unwrap();
        assert_eq!(
            index.ensure_unclaimed(60, 70),
            Err(ReaderError::RepeatedAddress {
                address: 60,
                claimed_by: 6,
            })
        );
    }

    #[derive(Default)]
    struct SparseSource {
        length: u64,
        position: u64,
        segments: Vec<(u64, Vec<u8>)>,
        bytes_read: u64,
        maximum_request: usize,
    }

    impl SparseSource {
        fn new(length: u64, segments: Vec<(u64, Vec<u8>)>) -> Self {
            Self {
                length,
                segments,
                ..Self::default()
            }
        }
    }

    impl Read for SparseSource {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let available = self.length.saturating_sub(self.position);
            let count = usize::try_from(available.min(buffer.len() as u64)).unwrap();
            buffer[..count].fill(0);
            for (start, data) in &self.segments {
                let segment_end = *start + data.len() as u64;
                let read_end = self.position + count as u64;
                let overlap_start = self.position.max(*start);
                let overlap_end = read_end.min(segment_end);
                if overlap_start < overlap_end {
                    let destination = (overlap_start - self.position) as usize;
                    let source = (overlap_start - *start) as usize;
                    let length = (overlap_end - overlap_start) as usize;
                    buffer[destination..destination + length]
                        .copy_from_slice(&data[source..source + length]);
                }
            }
            self.position += count as u64;
            self.bytes_read += count as u64;
            self.maximum_request = self.maximum_request.max(buffer.len());
            Ok(count)
        }
    }

    impl Seek for SparseSource {
        fn seek(&mut self, position: SeekFrom) -> std::io::Result<u64> {
            let next = match position {
                SeekFrom::Start(value) => i128::from(value),
                SeekFrom::End(value) => i128::from(self.length) + i128::from(value),
                SeekFrom::Current(value) => i128::from(self.position) + i128::from(value),
            };
            if next < 0 || next > i128::from(u64::MAX) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "invalid sparse seek",
                ));
            }
            self.position = next as u64;
            Ok(self.position)
        }
    }

    #[test]
    fn sparse_gigabyte_page_is_indexed_and_selected_without_full_read() {
        let page_size = 1_u64 << 30;
        let header_address = 100_u32;
        let data_address = 200_u32;
        let element_header = element_header("huge");
        let mut file_header = Vec::new();
        file_header.extend_from_slice(&format15::SENTINEL.to_le_bytes());
        file_header.extend_from_slice(&512_u32.to_le_bytes());
        file_header.extend_from_slice(&1_u32.to_le_bytes());
        file_header.extend_from_slice(&0_u32.to_le_bytes());

        let mut toc = Vec::new();
        toc.extend_from_slice(&header_address.to_le_bytes());
        toc.extend_from_slice(&data_address.to_le_bytes());
        toc.extend_from_slice(&format15::SENTINEL.to_le_bytes());
        let segments = vec![
            (0, file_header),
            (16, block_header(12, 12, u64::from(format15::SENTINEL), 8)),
            (47, toc),
            (
                u64::from(header_address),
                block_header(
                    element_header.len() as u64,
                    element_header.len() as u64,
                    u64::from(format15::SENTINEL),
                    8,
                ),
            ),
            (u64::from(header_address) + 31, element_header),
            (
                u64::from(data_address),
                block_header(4, page_size, u64::from(format15::SENTINEL), 8),
            ),
            (u64::from(data_address) + 31, b"lazy".to_vec()),
        ];
        let length = u64::from(data_address) + 31 + page_size;
        let limits = ResourceLimits::new(8, 64, 1_048_576, 1_048_576, 200).unwrap();
        let mut reader =
            StreamingReader::open(SparseSource::new(length, segments), limits).unwrap();

        assert_eq!(reader.index().entries[0].name, "huge");
        assert_eq!(reader.index().stream_length, length);
        assert!(reader.source().bytes_read < 512);
        assert!(reader.source().maximum_request < 128);

        assert_eq!(
            reader.read_named_data("huge").unwrap(),
            Some(b"lazy".to_vec())
        );
        assert!(reader.source().bytes_read < 512);
        assert!(reader.source().maximum_request < 128);
    }

    #[test]
    fn format16_fixture_is_indexed_and_one_payload_is_read_lazily() {
        let bytes = decode_base64(include_str!(
            "../../../tests/fixtures/cf/format16-clean-room.cf.b64"
        ));
        let expected = crate::format16::parse(&bytes)
            .unwrap()
            .element("root")
            .unwrap()
            .data
            .clone()
            .unwrap();
        let mut reader = StreamingReader::open_default(Cursor::new(bytes)).unwrap();

        assert_eq!(reader.index().revision, crate::format::Revision::Format16);
        assert_eq!(reader.index().entries.len(), 5);
        assert_eq!(reader.read_named_data("root").unwrap(), Some(expected));
        assert_eq!(reader.read_named_data("missing").unwrap(), None);
    }

    #[test]
    fn fragmented_containers_preserve_index_and_payload_under_both_policies() {
        use super::Layout;
        use ibcmd_core::source_policy::SourceOperationPolicy;

        const PAGE_COUNT: usize = 8192;
        const PAYLOAD_SIZE: usize = 8;
        let expected: Vec<u8> = (0..PAGE_COUNT as u64).flat_map(u64::to_le_bytes).collect();
        for layout in [Layout::format15(), Layout::format16()] {
            let base = layout.base_offset as usize;
            let toc = layout.file_header_size;
            let named = toc + layout.block_header_size + layout.record_size;
            let name = element_header("fragmented");
            let data = named + layout.block_header_size + name.len();
            let page_width = layout.block_header_size + PAYLOAD_SIZE;
            // Traverse a full permutation of densely packed physical pages;
            // the odd multiplier is invertible modulo the power-of-two count.
            let page = |ordinal: usize| data + ((ordinal * 4051) % PAGE_COUNT) * page_width;
            let address_bytes = |address: u64| address.to_le_bytes()[..layout.address_width].to_vec();
            let mut bytes = vec![0; base + data + PAGE_COUNT * page_width];
            if base != 0 {
                let preamble = decode_base64(include_str!(
                    "../../../tests/fixtures/cf/format16-clean-room.cf.b64"
                ));
                bytes[..base].copy_from_slice(&preamble[..base]);
            }
            let mut file_header = address_bytes(layout.sentinel);
            file_header.extend_from_slice(&512_u32.to_le_bytes());
            file_header.extend_from_slice(&1_u32.to_le_bytes());
            file_header.extend_from_slice(&0_u32.to_le_bytes());
            bytes[base..base + toc].copy_from_slice(&file_header);

            let mut record = address_bytes(named as u64);
            record.extend(address_bytes(page(0) as u64));
            record.extend(address_bytes(layout.sentinel));
            let mut write_page = |address: usize, total: u64, next: u64, payload: &[u8]| {
                let header = block_header(total, payload.len() as u64, next, layout.field_width);
                let start = base + address;
                let payload_start = start + layout.block_header_size;
                bytes[start..payload_start].copy_from_slice(&header);
                bytes[payload_start..payload_start + payload.len()].copy_from_slice(payload);
            };
            write_page(toc, record.len() as u64, layout.sentinel, &record);
            write_page(named, name.len() as u64, layout.sentinel, &name);
            for ordinal in 0..PAGE_COUNT {
                let next = if ordinal + 1 == PAGE_COUNT {
                    layout.sentinel
                } else {
                    page(ordinal + 1) as u64
                };
                let total = if ordinal == 0 {
                    expected.len() as u64
                } else {
                    0
                };
                write_page(page(ordinal), total, next, &(ordinal as u64).to_le_bytes());
            }

            let limits = ResourceLimits::new(
                8,
                PAGE_COUNT,
                bytes.len() as u64,
                bytes.len() as u64,
                200,
            )
            .unwrap();
            let mut bounded = StreamingReader::open(Cursor::new(&bytes), limits).unwrap();
            let mut source = StreamingReader::open_with_policy(
                Cursor::new(&bytes),
                limits,
                SourceOperationPolicy::Source,
                &mut || Ok(()),
            )
            .unwrap();
            assert_eq!(bounded.index().revision, layout.revision);
            assert_eq!(source.index(), bounded.index());
            assert_eq!(source.index().indexed_pages, PAGE_COUNT + 2);
            let chain = source.index().entries[0].data.as_ref().unwrap();
            assert_eq!(chain.pages.len(), PAGE_COUNT);
            for (ordinal, indexed) in chain.pages.iter().enumerate() {
                assert_eq!(indexed.address, page(ordinal) as u64);
            }
            assert_eq!(
                bounded.read_named_data("fragmented").unwrap().as_deref(),
                Some(expected.as_slice())
            );
            assert_eq!(
                source.read_named_data("fragmented").unwrap().as_deref(),
                Some(expected.as_slice())
            );
        }
    }

    fn block_header(data: u64, page: u64, next: u64, width: usize) -> Vec<u8> {
        format!(
            "\r\n{data:0width$x} {page:0width$x} {next:0width$x} \r\n",
            width = width
        )
        .into_bytes()
    }

    fn element_header(name: &str) -> Vec<u8> {
        let mut bytes = vec![0; 20];
        bytes.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
        bytes.extend_from_slice(&[0; 4]);
        bytes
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
