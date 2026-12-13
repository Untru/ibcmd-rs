//! Native scalar-resource envelopes shared by the existing template codec.
//!
//! The BinaryData/AddIn writer emits UTF8 BOM + `{1,{#base64:...}}` with
//! platform line wrapping. These are protocol fields, not source-tree slots.

pub struct BinaryTemplateBody;

impl BinaryTemplateBody {
    pub const FIELD_COUNT: usize = 2;
    pub const MARKER_SLOT: usize = 0;
    pub const PAYLOAD_SLOT: usize = 1;
    pub const MARKER: &'static str = "1";
    /// Root, marker, wrapper, token. These are shape bounds, not byte quotas.
    pub const MAX_DEPTH: usize = 2;
    pub const MAX_NODES: usize = 4;
}

/// Exact nesting of the measured common picture body (root, marker,
/// transparency list and its four fields, two payload lists, base64 token).
pub struct CommonPictureBody;
impl CommonPictureBody {
    pub const MAX_DEPTH: usize = 3;
    pub const MAX_NODES: usize = 10;
}

/// One native base64 wrapper, also used by HTML template pages/files.
pub struct Base64Payload;

impl Base64Payload {
    pub const FIELD_COUNT: usize = 1;
    pub const TOKEN_SLOT: usize = 0;
    pub const PREFIX: &'static str = "#base64:";
}

/// Only the scalar common-template body kinds measured for first publication.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScalarTemplateKind {
    Text,
    Binary,
}

impl ScalarTemplateKind {
    pub fn from_native_code(code: i64) -> Option<Self> {
        let name = super::external_named::TEMPLATE_TYPES
            .iter()
            .find(|(_, value)| *value == code)?
            .0;
        match name {
            "TextDocument" => Some(Self::Text),
            "BinaryData" => Some(Self::Binary),
            _ => None,
        }
    }
}

/// Measured MOXCEL envelope and root fields. The third field is a format
/// revision, independent of the number of spreadsheet columns.
pub struct SpreadsheetTemplate;
impl SpreadsheetTemplate {
    pub const SIGNATURE: &'static [u8] = b"MOXCEL";
    pub const HEADER: &'static [u8] = b"MOXCEL\0\x08\0\x01\0\x0c\0";
    pub const ROOT_MARKER: usize = 0;
    pub const ROOT_VERSION: usize = 1;
    pub const REVISION: usize = 2;
    pub const LANGUAGE: usize = 3;
    pub const LANGUAGE_COUNT: usize = 3;
    pub const HEAD: usize = Self::LANGUAGE + 1;
    pub const HEADER_FOOTERS: usize = 6;
    pub const AXES: usize = 2;
    pub const MERGE_TABLES: usize = 3;
    pub const PRINT_SCALARS: usize = 10;
    /// Formats, fonts, number formats, value types, controls, palette, pictures.
    pub const STYLE_TABLES: usize = 7;
    pub const FIXED_PRINT_FIELDS: [&'static str; 4] = ["0", "0", "\"\"", "0"];
    pub const TRAILER: [&'static str; 6] = ["0", "0", "1", "0", "0", "0"];

    pub fn matches_native_code(code: i64) -> bool {
        super::external_named::TEMPLATE_TYPES
            .iter()
            .any(|&(name, value)| value == code && name == "SpreadsheetDocument")
    }
}
