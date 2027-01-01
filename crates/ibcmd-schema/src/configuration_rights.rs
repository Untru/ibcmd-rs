//! Configuration-root rights shared by the native reader and writer.
//!
//! The root order is evidenced by the existing ERP UH role corpus. The
//! termination right's name/UUID is witnessed in native 8.3.27.2214 ITK
//! roles; its position after AnalyticsSystemClient and before SaveUserData
//! is also reported for native 8.3.27.2074 in ibcmd-rs issue #436.

pub const EXCLUSIVE_MODE_TERMINATION_AT_SESSION_START: &str =
    "ExclusiveModeTerminationAtSessionStart";
pub const EXCLUSIVE_MODE_TERMINATION_AT_SESSION_START_UUID: &str =
    "4df6d046-3bf8-4dda-991c-53ba664296a5";

/// The native order places the mode/termination presentation group before this right.
pub const CONFIGURATION_MODE_GROUP_ANCHOR: &str = "SaveUserData";

pub fn termination_right_uuid(name: &str) -> Option<&'static str> {
    (name == EXCLUSIVE_MODE_TERMINATION_AT_SESSION_START)
        .then_some(EXCLUSIVE_MODE_TERMINATION_AT_SESSION_START_UUID)
}

pub fn termination_right_name(uuid: &str) -> Option<&'static str> {
    (uuid == EXCLUSIVE_MODE_TERMINATION_AT_SESSION_START_UUID)
        .then_some(EXCLUSIVE_MODE_TERMINATION_AT_SESSION_START)
}

pub const ADMINISTRATION: &str = "Administration";
const ANALYTICS_CLIENT: &str = "AnalyticsSystemClient";

pub const CONFIGURATION_MODE_RIGHT_NAMES: [&str; 6] = [
    "MainWindowModeNormal",
    "MainWindowModeWorkplace",
    "MainWindowModeEmbeddedWorkplace",
    "MainWindowModeFullscreenWorkplace",
    "MainWindowModeKiosk",
    ANALYTICS_CLIENT,
];

/// Native 8.5.4.2145 writes these five as 1 or -1 even when omitted in XML.
/// Only reading a missing pair inherits Administration (8.3.27.2214 / 8.5.1.1621 bodies).
pub const CONFIGURATION_RIGHTS_222: [&str; 5] = [
    "MainConfigurationChange",
    "MainConfigurationRead",
    "ConfigurationExtensionsRead",
    "UsersRead",
    "Debug",
];

pub const CONFIGURATION_RIGHT_ORDER: [&str; 31] = [
    ADMINISTRATION,
    "DataAdministration",
    "UpdateDataBaseConfiguration",
    "ExclusiveMode",
    "ActiveUsers",
    "EventLog",
    "ThinClient",
    "WebClient",
    "MobileClient",
    "ThickClient",
    "ExternalConnection",
    "Automation",
    "TechnicalSpecialistMode",
    "CollaborationSystemInfoBaseRegistration",
    "MainWindowModeNormal",
    "MainWindowModeWorkplace",
    "MainWindowModeEmbeddedWorkplace",
    "MainWindowModeFullscreenWorkplace",
    "MainWindowModeKiosk",
    ANALYTICS_CLIENT,
    EXCLUSIVE_MODE_TERMINATION_AT_SESSION_START,
    CONFIGURATION_RIGHTS_222[0],
    CONFIGURATION_RIGHTS_222[1],
    CONFIGURATION_RIGHTS_222[2],
    CONFIGURATION_RIGHTS_222[3],
    CONFIGURATION_RIGHTS_222[4],
    CONFIGURATION_MODE_GROUP_ANCHOR,
    "ConfigurationExtensionsAdministration",
    "InteractiveOpenExtDataProcessors",
    "InteractiveOpenExtReports",
    "Output",
];

/// The native reader supports all modes, the older set without analytics,
/// or a fully omitted group anchored at SaveUserData. Validate the stored
/// representation without synthesizing permissions during publication.
pub fn readable_launch_modes(has: impl Fn(&str) -> bool) -> bool {
    let modes = CONFIGURATION_MODE_RIGHT_NAMES;
    if !modes.iter().any(|name| has(name)) {
        return has(CONFIGURATION_MODE_GROUP_ANCHOR);
    }
    modes
        .iter()
        .all(|&name| name == ANALYTICS_CLIENT || has(name))
}
