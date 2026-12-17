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
    pub const LEGACY_HEADER: &'static [u8] = b"MOXCEL\0\x08\0\x01\0\x06\0";
    pub const REVISION_ONE_HEADER: &'static [u8] = b"MOXCEL\0\x08\0\x01\0\x01\0";
    pub const REVISION_ONE_LANGUAGE_FLAG: &'static str = "1";
    pub const REVISION_ONE_TRAILER: [&'static str; 2] = ["0", "0"];
    pub const LEGACY_PRINT: (&'static str, usize) = ("2", 28);
    pub const CURRENT_PRINT: (&'static str, usize) = ("3", 29);
    pub const ROOT_MARKER: usize = 0;
    pub const ROOT_VERSION: usize = 1;
    pub const REVISION: usize = 2;
    pub const LANGUAGE: usize = 3;
    pub const LANGUAGE_COUNT: usize = 3;
    pub const HEAD: usize = Self::LANGUAGE + 1;
    pub const HEADER_FOOTERS: usize = 6;
    pub const AXES: usize = 2;
    pub const MERGE_TABLES: usize = 3;
    pub const REVISION_ONE_PRINT_AREA: [&'static str; 6] =
        ["0", "-1", "-1", "-1", "-1", crate::NIL_UUID];
    /// Repeat row bounds, zero repeat columns and two reserved zeroes,
    /// followed by four group and header colour indices.
    pub const PRINT_FIXED_ZEROES: std::ops::Range<usize> = 2..6;
    pub const PRINT_SCALARS: usize = 10;

    /// Member flags in storage order. Picture parameter precedes cell text.
    pub const CONTROL: usize = 1;
    pub const VALUE: usize = 1 << 1;
    pub const DETAIL: usize = 1 << 2;
    pub const DETAIL_PARAMETER: usize = 1 << 3;
    pub const PICTURE_PARAMETER: usize = 1 << 6;
    pub const TEXT: usize = 1 << 4;
    pub const NOTE: usize = 1 << 5;
    pub const CELL_MASK: usize = Self::CONTROL
        | Self::VALUE
        | Self::DETAIL
        | Self::DETAIL_PARAMETER
        | Self::PICTURE_PARAMETER
        | Self::TEXT
        | Self::NOTE;
    pub const PAIR_WIDTH: usize = 2;

    /// Value kinds of the print settings the MXL exporter can represent.
    pub fn printer_value(key: usize, tag: &str, value: &str) -> bool {
        match (key, tag) {
            (0 | 14, "\"S\"") => value
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .is_some(),
            (16 | 17, "\"N\"") => {
                let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
                !whole.is_empty()
                    && whole
                        .bytes()
                        .chain(fraction.bytes())
                        .all(|b| b.is_ascii_digit())
            }
            (1, "\"N\"") => matches!(value, "1" | "2"),
            (19, "\"N\"") => matches!(value, "1" | "2" | "4"),
            (20, "\"N\"") => value == "0",
            (0 | 2..=13 | 15 | 21, "\"N\"") => value.parse::<usize>().is_ok(),
            _ => false,
        }
    }

    /// Formats, fonts, number formats, value types, controls, palette, pictures.
    pub const STYLE_TABLES: usize = 7;
    pub const FIXED_PRINT_FIELDS: [&'static str; 4] = ["0", "0", "\"\"", "0"];
    pub const TRAILER: [&'static str; 6] = ["0", "0", "1", "0", "0", "0"];
    pub const TRAILER_PREFIX_SCALAR: &'static str = "0";
    pub const TRAILER_SUFFIX: [&'static str; 3] = ["0", "0", "0"];
    pub const ROOT_MARKER_TOKEN: &'static str = "8";
    pub const BASE_SHEET_ABSENT: &'static str = "0";
    pub const BASE_SHEET_PRESENT: &'static str = "1";

    pub fn is_valid_extension_method_token(token: &str) -> bool {
        matches!(token, "0" | "1")
    }

    pub fn matches_native_code(code: i64) -> bool {
        super::external_named::TEMPLATE_TYPES
            .iter()
            .any(|&(name, value)| value == code && name == "SpreadsheetDocument")
    }
}

/// Common data composition schema (distinct from an appearance template).
pub struct CompositionSchemaTemplate;

impl CompositionSchemaTemplate {
    pub fn matches_native_code(code: i64) -> bool {
        super::external_named::TEMPLATE_TYPES
            .iter()
            .any(|&(name, value)| value == code && name == "DataCompositionSchema")
    }
}

/// Families measured as declarations in the common resource registry.
/// A present body must still be handled by a dedicated payload codec.
pub struct DescriptorOnlyTemplate;

impl DescriptorOnlyTemplate {
    pub fn matches_native_code(code: i64) -> bool {
        super::external_named::TEMPLATE_TYPES
            .iter()
            .any(|&(name, value)| {
                value == code
                    && matches!(
                        name,
                        "HTMLDocument" | "AddIn" | "DataCompositionAppearanceTemplate"
                    )
            })
    }
}
