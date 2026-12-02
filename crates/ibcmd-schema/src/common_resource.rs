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
}

/// One native base64 wrapper, also used by HTML template pages/files.
pub struct Base64Payload;

impl Base64Payload {
    pub const FIELD_COUNT: usize = 1;
    pub const TOKEN_SLOT: usize = 0;
    pub const PREFIX: &'static str = "#base64:";
}

/// Complete common-resource descriptor envelopes, paired with common.rs writers
/// and independent synthetic native 8.3.27 / 8.5.1 imports.
pub struct CommonResourceDescriptor;
impl CommonResourceDescriptor {
    pub const FIELD_COUNT: usize = 3;
    pub const VERSION_SLOT: usize = 0;
    pub const RECORD_SLOT: usize = 1;
    pub const COLLECTION_COUNT_SLOT: usize = 2;
    pub const VERSION: &'static str = "1";
    pub const NO_COLLECTIONS: &'static str = "0";
    pub const RECORD_VERSION_SLOT: usize = 0;
    pub const RECORD_VERSION: &'static str = "4";
    pub const HEADER_SLOT: usize = 1;
    pub const PICTURE_FIELD_COUNT: usize = 4;
    pub const TEMPLATE_FIELD_COUNT: usize = 3;
}

/// Ordinary metadata header shared by these resource descriptors. Extension
/// adoption tails are a different, explicitly versioned protocol.
pub struct MetadataHeader;
impl MetadataHeader {
    pub const FIELD_COUNT: usize = 9;
    pub const VERSION_SLOT: usize = 0;
    pub const VERSION: &'static str = "3";
    pub const IDENTITY_SLOT: usize = 1;
    pub const IDENTITY_FIELD_COUNT: usize = 3;
    pub const IDENTITY_VERSION_SLOT: usize = 0;
    pub const IDENTITY_VERSION: &'static str = "1";
    pub const IDENTITY_RESERVED_SLOT: usize = 1;
    pub const UUID_SLOT: usize = 2;
    pub const NAME_SLOT: usize = 2;
    pub const COMMENT_SLOT: usize = 4;
    pub const RESERVED_SLOTS: [usize; 3] = [5, 6, 8];
    pub const RESERVED: &'static str = "0";
    pub const NIL_SLOT: usize = 7;
}
