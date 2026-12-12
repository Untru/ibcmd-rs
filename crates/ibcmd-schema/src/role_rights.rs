//! Partial top-level right orders measured on native 8.3.27.2214 and 8.5.1.1529.
//!
//! The public `corpus-native-right-order` control and its physical pair
//! permutations establish these relative orders. Unlisted rights have no
//! ranking; adapters leave their positions and complete records unchanged.

pub const SOURCE_NAMESPACE: &[u8] = b"http://v8.1c.ru/8.2/roles";
pub const SOURCE_SCHEMA_INSTANCE_NAMESPACE: &[u8] = b"http://www.w3.org/2001/XMLSchema-instance";
pub const SOURCE_ROOT: &[u8] = b"Rights";
pub const SOURCE_TYPE_ATTRIBUTE: &[u8] = b"type";
pub const SOURCE_VERSION_ATTRIBUTE: &[u8] = b"version";
pub const ADOPTED_OBJECT_MARKER: &str = "3";
pub const DECLARED_FIELD_MARKER: &str = "0";
pub const PLAIN_OBJECT_REFERENCE: &str = "0";
pub const OWN_FIELD_REFERENCE_MARKER: &str = "1";

pub fn is_standard_member_kind(kind: &str) -> bool {
    matches!(kind, "StandardAttribute" | "StandardTabularSection")
}

pub fn source_version_supported(version: &str) -> bool {
    matches!(version, "2.20" | "2.21")
}

pub fn is_source_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n')
}

const CATALOG: &[&str] = &[
    "Read",
    "View",
    "ReadDataHistory",
    "UpdateDataHistoryVersionComment",
    "ViewDataHistory",
];

const INFORMATION_REGISTER: &[&str] = &[
    "Read",
    "View",
    "TotalsControl",
    "ReadDataHistory",
    "ViewDataHistory",
];

/// Known relative order for one top-level metadata family, not its children.
pub fn top_level_order(family: &str) -> Option<&'static [&'static str]> {
    match family {
        "Catalog" => Some(CATALOG),
        "InformationRegister" => Some(INFORMATION_REGISTER),
        _ => None,
    }
}
