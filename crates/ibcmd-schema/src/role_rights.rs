//! Partial top-level right orders measured on native 8.3.27.2214 and 8.5.1.1529.
//!
//! The public `corpus-native-right-order` control and its physical pair
//! permutations establish these relative orders. Unlisted rights have no
//! ranking; adapters leave their positions and complete records unchanged.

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
