//! Measured CommonAttribute descriptor and its declared separation property.

pub const KIND: &str = "CommonAttribute";
/// A document's shared-field index has a separate DBNames identity.
pub const DOCUMENT_INDEX_KIND: &str = "ByField";
pub const DESCRIPTOR_VERSION: &str = "5";
pub const DESCRIPTOR_FIELDS: usize = 15;
pub const BODY_SLOT: usize = 1;
pub const BODY_VERSION: i64 = 27;
pub const BODY_FIELDS: usize = 23;
pub const TYPED_HEADER_SLOT: usize = 1;
pub const TYPED_HEADER_VERSION: i64 = 2;
pub const TYPED_HEADER_FIELDS: usize = 3;
pub const TYPED_HEADER_IDENTITY: usize = 1;
pub const TYPED_HEADER_PATTERN: usize = 2;
pub const HEADER_IDENTITY_SLOT: usize = 1;
pub const HEADER_IDENTITY_FIELDS: usize = 3;
pub const HEADER_IDENTITY_VERSION: usize = 0;
pub const HEADER_IDENTITY_RESERVED: usize = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataSeparation {
    Separate,
    DontUse,
}

impl DataSeparation {
    pub const SLOT: usize = 5;
    pub const XML_CODES: &[(&str, i64)] = &[("Separate", 0), ("DontUse", 1)];

    pub fn from_code(code: i64) -> Option<Self> {
        match code {
            0 => Some(Self::Separate),
            1 => Some(Self::DontUse),
            _ => None,
        }
    }

    pub fn xml_name(self) -> &'static str {
        Self::XML_CODES[match self {
            Self::Separate => 0,
            Self::DontUse => 1,
        }]
        .0
    }
}
