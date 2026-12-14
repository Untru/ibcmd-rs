//! Stored codes of the command-interface family of configuration assets:
//! command placements, home-page work-area templates, and platform-owned
//! client-application panel definitions.

/// Definition tags and supported representation codes in a client layout.
pub const CUSTOM_PANEL: &str = "1";
pub const STANDARD_PANEL: &str = "2";
pub const PANEL_PICTURE: &str = "0";
pub const PANEL_PICTURE_ON_LEFT_AND_TEXT: &str = "4";

/// The panel definitions the platform owns, in the platform's own order.
pub const CLIENT_APPLICATION_STANDARD_PANEL_DEFS: [&str; 5] = [
    "b553047f-c9aa-4157-978d-448ecad24248",
    "13322b22-3960-4d68-93a6-fe2dd7f28ca3",
    "c933ac92-92cd-459d-81cc-e0c8a83ced99",
    "cbab57f2-a0f3-4f0a-89ea-4cb19570ab75",
    "b2735bd3-d822-4430-ba59-c9e869693b24",
];

pub fn client_application_panel_def_is_standard(id: &str) -> bool {
    CLIENT_APPLICATION_STANDARD_PANEL_DEFS
        .iter()
        .any(|standard| standard.eq_ignore_ascii_case(id))
}

/// Stored placement codes and the names the platform exports them under.
pub const COMMAND_INTERFACE_PLACEMENTS: [(&str, &str); 2] = [("0", "Auto"), ("1", "Manual")];

/// Stored work-area template codes and the names the platform exports them under.
pub const HOME_PAGE_WORK_AREA_TEMPLATES: [(&str, &str); 3] = [
    ("0", ONE_COLUMN_TEMPLATE),
    ("1", "TwoColumnsEqualWidth"),
    ("2", "TwoColumnsVariableWidth"),
];

pub const ONE_COLUMN_TEMPLATE: &str = "OneColumn";
