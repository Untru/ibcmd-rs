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

/// Nested-object rights whose default value is governed by `setForAttributesByDefault`.
pub fn is_attribute_default_right(name: &str) -> bool {
    matches!(name, "View" | "Edit")
}

/// Nested-object category segments (`Kind.Name.<Category>.<Leaf>`) that name an
/// action/channel rather than a data attribute and therefore ignore
/// `setForAttributesByDefault`.
pub fn is_action_like_nested_rights_category(category: &str) -> bool {
    matches!(
        category,
        "Command" | "Subsystem" | "Operation" | "URLTemplate" | "IntegrationServiceChannel"
    )
}

pub fn source_version_supported(version: &str) -> bool {
    matches!(version, "2.20" | "2.21" | "2.22")
}

pub fn is_source_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n')
}

/// Role body and reference discriminants shared by the native admission
/// layer. The published body is retained in its original byte representation.
pub struct RoleRightsLayout;

impl RoleRightsLayout {
    pub const MARKER: &'static str = "10";
    /// Same seven fields for plain Configuration rights on 8.3.27.2342 (#1417).
    pub const PLAIN_EXPORT_MARKER: &'static str = "9";
    pub const KIND: &'static str = "Role";
    pub const BODY_SUFFIX: &'static str = "0";
    pub const CONFIGURATION: &'static str = "Configuration";
    pub const ACCOUNTING_REGISTER: &'static str = "AccountingRegister";
    pub const CHART_OF_ACCOUNTS: &'static str = "ChartOfAccounts";
    pub const XML_CHART: &'static str = "ChartOfAccounts";
    pub const XML_MAX_DIMENSIONS: &'static str = "MaxExtDimensionCount";
    pub const TABULAR_SECTION: &'static str = "TabularSection";
    pub const ZERO: &'static str = "0";
    pub const ONE: &'static str = "1";
    pub const FALSE_SENTINEL: &'static str = "4294967295";
    pub const UNSET: &'static str = "-1";
    pub const ADOPTED_UNSET: &'static str = "2";
    pub const FIELD_CATEGORIES: [&'static str; 7] = [
        "Attribute",
        "Dimension",
        "Resource",
        "TabularSection",
        "AccountingFlag",
        "ExtDimensionAccountingFlag",
        "AddressingAttribute",
    ];
    pub const fn flag(field: bool) -> &'static str {
        if field { Self::ONE } else { Self::ZERO }
    }

    pub fn is_restriction_field(kind: &str) -> bool {
        kind != Self::TABULAR_SECTION && Self::FIELD_CATEGORIES.contains(&kind)
    }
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
