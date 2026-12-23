//! Measured CommonAttribute descriptor and its declared separation property.

pub const KIND: &str = "CommonAttribute";
/// A document's shared-field index has a separate DBNames identity.
pub const DOCUMENT_INDEX_KIND: &str = "ByField";
pub const DESCRIPTOR_VERSION: &str = "5";
pub const DESCRIPTOR_FIELDS: usize = 15;
pub const ROW_FIELDS: usize = 3;
pub const ROW_VERSION_SLOT: usize = 0;
pub const ROW_PAYLOAD_SLOT: usize = 1;
pub const ROW_FOOTER_SLOT: usize = 2;
pub const ROW_VERSION: i64 = 1;
pub const ROW_FOOTER: i64 = 0;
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
pub const CONTENT_SLOT: usize = 2;
pub const CONTENT_VERSION: i64 = 3;
/// Pre-2.8 rows store content header version 1 with the same item layout
/// and `Use` tuple as version 3. The measured input has two items, one Use
/// and one DontUse; every item field is validated by the same decoder.
pub const LEGACY_CONTENT_VERSION: i64 = 1;
/// Pre-2.8 rows also store content header version 2. Re-serializing a
/// version-1 descriptor through the 8.3.13 XML writer yields version 2 with
/// the same item layout; every item is validated by the same decoder.
pub const LEGACY_CONTENT_VERSION_2: i64 = 2;
pub const CONTENT_COUNT_SLOT: usize = 1;
pub const CONTENT_ITEMS_START: usize = 2;
pub const CONTENT_ITEM_WIDTH: usize = 2;
pub const CONTENT_ITEM_USE_SLOT: usize = 1;
pub const CONTENT_USE_VERSION: i64 = 2;
pub const CONTENT_USE_FIELDS: usize = 3;
pub const CONTENT_USE_SLOT: usize = 1;
pub const CONTENT_CONDITION_SLOT: usize = 2;
pub const INDEXING_SLOT: usize = 3;
pub const NO_INDEXING_CODE: i64 = 0;
pub const VALUE_PARAMETER_SLOT: usize = 7;
pub const USE_PARAMETER_SLOT: usize = 8;
pub const CONDITIONAL_REFERENCE_SLOT: usize = 9;
pub const REFERENCE_WRAPPER_VERSION: i64 = 1;
pub const REFERENCE_WRAPPER_FIELDS: usize = 2;
pub const REFERENCE_WRAPPER_ID: usize = 1;

/// The measured simple separator leaves these extra declaration settings
/// untouched. Their semantics are not part of the ordinary declaration proof.
pub const ADDITIONAL_SEPARATION_SETTINGS_SLOTS: &[usize] = &[10, 11, 13];
pub const ADDITIONAL_SETTINGS_DONT_USE: i64 = 0;

/// Ordinary SessionParameter metadata referenced by a separator declaration.
/// It is a descriptor only; it has no session value or access-state field.
pub struct SessionParameterLayout;
impl SessionParameterLayout {
    pub const KIND: &'static str = "SessionParameter";
    pub const RECORD_VERSION: &'static str = "1";
    pub const RECORD_FIELDS: usize = 2;
    pub const TYPED_HEADER_SLOT: usize = 1;
    pub const TYPE_PATTERN_NAME: &'static str = "Pattern";
    pub const BOOLEAN_TYPE_TAG: &'static str = "B";
    pub const STRING_TYPE_TAG: &'static str = "S";
    pub const BOUNDED_STRING_TYPE_FIELDS: usize = 3;
    pub const STRING_LENGTH_SLOT: usize = 1;
    pub const STRING_LENGTH_MODE_SLOT: usize = 2;
    pub const STRING_LENGTH_FIXED: i64 = 0;
    pub const STRING_LENGTH_VARIABLE: i64 = 1;
}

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeparatedDataUse {
    Independently,
    IndependentlyAndSimultaneously,
}

impl SeparatedDataUse {
    pub const SLOT: usize = 12;
    pub const XML_CODES: &[(&str, i64)] =
        &[("Independently", 0), ("IndependentlyAndSimultaneously", 1)];
    pub fn from_code(code: i64) -> Option<Self> {
        match code {
            0 => Some(Self::Independently),
            1 => Some(Self::IndependentlyAndSimultaneously),
            _ => None,
        }
    }
    pub fn xml_name(self) -> &'static str {
        Self::XML_CODES[match self {
            Self::Independently => 0,
            Self::IndependentlyAndSimultaneously => 1,
        }]
        .0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoUse {
    Use,
    DontUse,
}

impl AutoUse {
    pub const SLOT: usize = 6;
    pub const XML_CODES: &[(&str, i64)] = &[("Use", 0), ("DontUse", 1)];
    pub fn from_code(code: i64) -> Option<Self> {
        match code {
            0 => Some(Self::Use),
            1 => Some(Self::DontUse),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentUse {
    Auto,
    Use,
    DontUse,
}
impl ContentUse {
    pub const XML_CODES: &[(&str, i64)] = &[("Auto", 0), ("Use", 1), ("DontUse", 2)];
    pub fn from_code(code: i64) -> Option<Self> {
        match code {
            0 => Some(Self::Auto),
            1 => Some(Self::Use),
            2 => Some(Self::DontUse),
            _ => None,
        }
    }
}

/// Flags for users, authentication and configuration extensions. The
/// wire values are the reverse of the master DataSeparation switch.
pub const SEPARATION_PREFERENCE_CODES: &[(&str, i64)] = &[("DontUse", 0), ("Separate", 1)];
