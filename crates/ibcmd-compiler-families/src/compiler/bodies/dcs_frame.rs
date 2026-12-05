//! Evidence-gated framing shared by the DCS codec and initial service planner.

use std::{collections::BTreeMap, fmt, ops::Range};

use ibcmd_xml::analyze_dcs_schema_template_documents_with_references;

use crate::compiler::families::native::inflate;

#[doc(hidden)]
pub const MIN_DCS_HEADER_BYTES: usize = 24;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DcsFrameError {
    UnsupportedLayout(String),
    LimitExceeded(&'static str),
}

impl fmt::Display for DcsFrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedLayout(reason) => write!(f, "unsupported DCS body layout: {reason}"),
            Self::LimitExceeded(field) => write!(f, "{field} exceeds the standalone limit"),
        }
    }
}

impl std::error::Error for DcsFrameError {}

/// Native schema envelopes contain a primary, counted Settings, and final
/// SchemaFile document. Return exact document boundaries without scanning XML.
pub fn read_native_dcs_ranges(plain: &[u8]) -> Result<Vec<Range<usize>>, DcsFrameError> {
    if plain.len() < MIN_DCS_HEADER_BYTES {
        return Err(DcsFrameError::UnsupportedLayout(
            "DCS schema header is truncated".to_string(),
        ));
    }
    if read_u32(plain, 0)? != 0 {
        return Err(DcsFrameError::UnsupportedLayout(
            "unknown DCS schema header version".to_string(),
        ));
    }
    let settings_count = usize::try_from(read_u32(plain, 4)?)
        .map_err(|_| DcsFrameError::LimitExceeded("DCS settings document count"))?;
    if settings_count == 0 {
        return Err(DcsFrameError::UnsupportedLayout(
            "DCS schema has no settings documents".to_string(),
        ));
    }
    let stored_length_count = settings_count
        .checked_add(1)
        .ok_or(DcsFrameError::LimitExceeded("DCS document count"))?;
    let header_len = stored_length_count
        .checked_mul(std::mem::size_of::<u64>())
        .and_then(|lengths| 8usize.checked_add(lengths))
        .ok_or(DcsFrameError::LimitExceeded("DCS schema header"))?;
    if header_len >= plain.len() {
        return Err(DcsFrameError::UnsupportedLayout(
            "DCS schema header is truncated".to_string(),
        ));
    }

    let document_count = settings_count
        .checked_add(2)
        .ok_or(DcsFrameError::LimitExceeded("DCS document count"))?;
    let mut document_start = header_len;
    let mut document_ranges = Vec::with_capacity(document_count);
    for index in 0..stored_length_count {
        let length_offset = index
            .checked_mul(std::mem::size_of::<u64>())
            .and_then(|offset| 8usize.checked_add(offset))
            .ok_or(DcsFrameError::LimitExceeded("DCS document length offset"))?;
        let length = read_len(plain, length_offset, "DCS XML document")?;
        let document_end = document_start
            .checked_add(length)
            .ok_or(DcsFrameError::LimitExceeded("DCS document offset"))?;
        if length == 0 || document_end > plain.len() {
            return Err(DcsFrameError::UnsupportedLayout(
                "DCS schema document lengths are invalid".to_string(),
            ));
        }
        document_ranges.push(document_start..document_end);
        document_start = document_end;
    }
    if document_start >= plain.len() {
        return Err(DcsFrameError::UnsupportedLayout(
            "DCS schema document lengths are invalid".to_string(),
        ));
    }
    document_ranges.push(document_start..plain.len());
    Ok(document_ranges)
}

fn read_u32(input: &[u8], offset: usize) -> Result<u32, DcsFrameError> {
    let bytes: [u8; 4] = input
        .get(offset..offset + 4)
        .ok_or_else(|| DcsFrameError::UnsupportedLayout("truncated DCS header".to_string()))?
        .try_into()
        .expect("slice length is checked");
    Ok(u32::from_le_bytes(bytes))
}

#[doc(hidden)]
pub fn read_len(input: &[u8], offset: usize, field: &'static str) -> Result<usize, DcsFrameError> {
    let bytes: [u8; 8] = input
        .get(offset..offset + 8)
        .ok_or_else(|| DcsFrameError::UnsupportedLayout("truncated DCS header".to_string()))?
        .try_into()
        .expect("slice length is checked");
    usize::try_from(u64::from_le_bytes(bytes)).map_err(|_| DcsFrameError::LimitExceeded(field))
}

/// The planner admits only the framed native schema and fully checked roles.
pub fn validate_native_schema(
    blob: &[u8],
    style_reference_types: &BTreeMap<String, String>,
) -> anyhow::Result<()> {
    let plain = inflate(blob)?;
    let ranges = read_native_dcs_ranges(&plain)?;
    let documents: Vec<_> = ranges.iter().map(|range| &plain[range.clone()]).collect();
    analyze_dcs_schema_template_documents_with_references(&documents, style_reference_types)?;
    Ok(())
}
