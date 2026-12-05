//! ExternalDataSource descriptor facts. Layout corroborated against a native
//! 8.3.27.2214 and 8.5.1.1529 CF/XML and the pinned morph1c source; enum 1/2
//! are source facts, not a claim of native acceptance of this compiler.
//!
//! These are schema identifiers. Object/type/value identities come from input.

pub const KIND: &str = "ExternalDataSource";
pub const ROOT_CLASS: &str = "5274d9fc-9c3a-4a71-8f5e-a0db8ab23de5";
pub const COLLECTION: &str = "ExternalDataSources";
/// Declared root-reference prefix; descriptor identity still needs validation.
pub const FULL_NAME_PREFIX: &str = "ExternalDataSource.";
/// A single global relation, allocated by the first nonempty collection of
/// ExternalDataSource roots; its physical name has no numeric suffix.
pub const PARAMETERS_TABLE_KIND: &str = "ExtDataSrcPrms";
/// Nonphysical name allocated for every EDS table/cube/dimension table.
pub const VIRTUAL_TABLE_KIND: &str = "EDBT";
pub const PARAMETERS_FIELDS: &[(&str, &str, u64, u64, bool)] = &[
    ("UserId", "B", 16, 0, false),
    ("ExtDataSrcId", "B", 16, 0, false),
    ("ConnectPrms", "B", 0x8000_0000, 0, true),
];
pub const PARAMETERS_INDEX_NAME: &str = "ByUsrExtDataSrc";
pub const PARAMETERS_INDEX_FIELDS: &[&str] = &["UserId", "ExtDataSrcId"];
/// Files service rows written for external-source roots by first publication.
/// These record keys identify the source owner and the nil extension owner.
pub const FILE_OWNER_PREFIX: &str = "EDB_";
pub const FILE_OWNER_VECTOR: &str = "{B938CB6A-A220-433D-9459-39751741348C}";
pub const INITIAL_OWNER_STATE: &str = "\u{feff}{1,\r\n{0,\r\n{0}\r\n}\r\n}";

/// Typed owner-vector wire layout. Native controls on both supported builds
/// prove inline 1..9, byte 10..255, word counts beginning at 256,
/// and the native-emitted dword count at 65,536.
pub mod owner_vector {
    pub const SMALL_COUNT_BASE: u8 = 0x41;
    pub const SMALL_COUNT_MAX: usize = 9;
    pub const BYTE_COUNT_TAG: u8 = 0x4b;
    pub const WORD_COUNT_TAG: u8 = 0x4d;
    pub const DWORD_COUNT_TAG: u8 = 0x4f;
    pub const UUID_TAG: u8 = 0x95;
    pub const GENERATION_TAG: u8 = 0x81;
    pub const END_TAG: u8 = 0x20;
    pub const UUID_TOKEN_LEN: usize = 17;
    pub const TRAILER_LEN: usize = UUID_TOKEN_LEN + 2;
}
pub const OUTER_ARITY: usize = 6;
pub const BODY_ARITY: usize = 10;
pub const RECORD_CODE: &str = "2";
/// Exact declared-family header slot; reading it alone does not admit a body.
pub const HEADER_PATH: [usize; 3] = [1, 1, 1];
/// The deepest scalar in this fixed empty-family grammar: identity UUID or
/// a localized header string. This is a layout fact, not a configuration cap.
pub const MAX_VALUE_DEPTH: usize = 5;
pub const EMPTY_COLLECTIONS: [&str; 3] = [
    "2bb208ca-e441-4023-9ab9-32a7807a85d0",
    "a98a108a-49a0-4dcf-bfd0-aa4b89eeb3f5",
    "e3403acd-1c95-421b-87e4-4dfa29d38b52",
];

/// The native root's inline Function record uses the ordinary typed
/// attribute body and an expression tail with both text projections. Native
/// File imports on 8.3.27.2214 and 8.5.1.1529 agree on this wrapper.
pub mod function {
    pub const KIND: &str = "Function";
    pub const WRAPPER_CODE: i64 = 0;
    pub const EXPRESSION_CODE: i64 = 0;
    pub const EXPRESSION_FLAGS: [i64; 3] = [0, 0, 0];
    pub const ITEM_TRAILER: i64 = 0;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GeneratedCategory {
    pub category: &'static str,
    pub name_stem: &'static str,
    pub type_slot: usize,
    pub value_slot: usize,
}

pub const GENERATED_CATEGORIES: [GeneratedCategory; 3] = [
    GeneratedCategory {
        category: "Manager",
        name_stem: "ExternalDataSourceManager",
        type_slot: 2,
        value_slot: 3,
    },
    GeneratedCategory {
        category: "TablesManager",
        name_stem: "ExternalDataSourceTablesManager",
        type_slot: 4,
        value_slot: 5,
    },
    GeneratedCategory {
        category: "CubesManager",
        name_stem: "ExternalDataSourceCubesManager",
        type_slot: 6,
        value_slot: 7,
    },
];

pub fn generated_name(category: GeneratedCategory, object_name: &str) -> String {
    format!("{}.{object_name}", category.name_stem)
}

pub fn data_lock_code(value: &str) -> Option<i64> {
    match value {
        "Automatic" => Some(0),
        "Managed" => Some(1),
        "AutomaticAndManaged" => Some(2),
        _ => None,
    }
}

pub fn data_lock_name(code: &str) -> Option<&'static str> {
    match code {
        "0" => Some("Automatic"),
        "1" => Some("Managed"),
        "2" => Some("AutomaticAndManaged"),
        _ => None,
    }
}
