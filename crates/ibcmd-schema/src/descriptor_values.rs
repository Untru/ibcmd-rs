//! Enum spellings for native metadata descriptors.

/// Lock modes accepted by the shared descriptor codec.
pub const DATA_LOCK_CONTROL_MODE: &[(&str, i64)] =
    &[("Automatic", 0), ("Managed", 1), ("AutomaticAndManaged", 2)];

/// Data history modes accepted by the shared descriptor codec.
pub const DATA_HISTORY: &[(&str, i64)] = &[("DontUse", 0), ("Use", 1)];

/// XML element local name emitted for an unresolved generated type UUID.
pub const UNRESOLVED_TYPE_ID_TAG: &str = "TypeId";

/// Expected metadata family prefix (`"<Kind>."`) for single-family reference properties.
pub fn expected_reference_family_prefix(property: &str) -> Option<&'static str> {
    match property {
        "ExtDimensionTypes" => Some("ChartOfCharacteristicTypes."),
        "BaseCalculationTypes" => Some("ChartOfCalculationTypes."),
        _ => None,
    }
}
