//! Partial top-level right orders measured on native 8.3.27.2214 and 8.5.1.1529.
//!
//! The public `corpus-native-right-order` control and its physical pair
//! permutations establish these relative orders. Unlisted rights have no
//! ranking; adapters leave their positions and complete records unchanged.

/// Role body and reference discriminants shared by the native admission
/// layer. The published body is retained in its original byte representation.
pub struct RoleRightsLayout;

/// Exact native XML envelope used by the Role document read-back comparator.
pub struct RoleRightsXml;
impl RoleRightsXml {
    pub const ROOT: &'static [u8] = b"Rights";
    pub const XML_VERSION: &'static [u8] = b"1.0";
    pub const VERSION: &'static str = "version";
    pub const VERSIONS: [&'static str; 2] = ["2.20", "2.21"];
    pub const ENVELOPE: [(&'static str, &'static str); 4] = [
        ("xmlns", "http://v8.1c.ru/8.2/roles"),
        ("xmlns:xs", "http://www.w3.org/2001/XMLSchema"),
        ("xmlns:xsi", "http://www.w3.org/2001/XMLSchema-instance"),
        ("xsi:type", "Rights"),
    ];
    pub const FLAGS: [&'static [u8]; 3] = [
        b"setForNewObjects",
        b"setForAttributesByDefault",
        b"independentRightsOfChildObjects",
    ];
    pub const PROPERTIES: &'static str = "Properties";
    pub const EXTENSION_MARKERS: [&'static str; 4] = [
        "ObjectBelonging",
        "ConfigurationExtensionPurpose",
        "KeepMappingToExtendedConfigurationObjectsByIDs",
        "ExtendedConfigurationObject",
    ];
}

impl RoleRightsLayout {
    pub const KIND: &'static str = "Role";
    pub const VIEW: &'static str = "View";
    pub const EDIT: &'static str = "Edit";
    pub const BODY_SUFFIX: &'static str = "0";
    pub const CONFIGURATION: &'static str = "Configuration";
    pub const ACCOUNTING_REGISTER: &'static str = "AccountingRegister";
    pub const CHART_OF_ACCOUNTS: &'static str = "ChartOfAccounts";
    pub const XML_CHART: &'static str = "ChartOfAccounts";
    pub const XML_MAX_DIMENSIONS: &'static str = "MaxExtDimensionCount";
    pub const TABULAR_SECTION: &'static str = "TabularSection";
    pub const ZERO: &'static str = "0";
    pub const ONE: &'static str = "1";
    pub const TWO: &'static str = "2";
    pub const FALSE_SENTINEL: &'static str = "4294967295";
    pub const UNSET: &'static str = "-1";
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

pub const SOURCE_NAMESPACE: &[u8] = b"http://v8.1c.ru/8.2/roles";
pub const SOURCE_SCHEMA_INSTANCE_NAMESPACE: &[u8] = b"http://www.w3.org/2001/XMLSchema-instance";
pub const SOURCE_ROOT: &[u8] = b"Rights";
pub const SOURCE_TYPE_ATTRIBUTE: &[u8] = b"type";
pub const SOURCE_VERSION_ATTRIBUTE: &[u8] = b"version";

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

/// The native XML export of an ordinary top-level right without a
/// condition or value-only marker omits a value equal to the Role's own
/// default. This is a projection of stored rights, not permission to
/// change their actual stored value or to omit a restriction.
pub fn top_level_default_right_visible(value: bool, set_for_new_objects: bool) -> bool {
    value != set_for_new_objects
}

/// Native XML intake on 8.3.27.2214 and 8.5.1.1529 materializes the missing
/// Edit denial after an unrestricted View denial on an own direct Catalog
/// attribute/standard attribute, with the measured default flag combination.
/// Other categories, adopted fields, flag combinations and explicit rights
/// are outside this deliberately narrow rule.
pub fn catalog_field_view_denial(
    reference: &str,
    set_for_new_objects: bool,
    set_for_attributes_by_default: bool,
    independent_rights_of_child_objects: bool,
) -> bool {
    if set_for_new_objects || !set_for_attributes_by_default || independent_rights_of_child_objects
    {
        return false;
    }
    let mut parts = reference.split('.');
    matches!(parts.next(), Some("Catalog"))
        && parts.next().is_some_and(|name| !name.is_empty())
        && matches!(parts.next(), Some("Attribute" | "StandardAttribute"))
        && parts.next().is_some_and(|name| !name.is_empty())
        && parts.next().is_none()
}
