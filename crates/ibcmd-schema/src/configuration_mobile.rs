//! Configuration mobile functionality names and physical IDs.
//!
//! These existing facts are shared by the Config reader, both root writers
//! and source XML admission. Permission IDs are a separate vocabulary.

pub const FUNCTIONALITIES: [(u32, &str); 38] = [
    (0, "Biometrics"),
    (1, "Location"),
    (2, "BackgroundLocation"),
    (3, "BluetoothPrinters"),
    (4, "WiFiPrinters"),
    (5, "Contacts"),
    (6, "Calendars"),
    (7, "PushNotifications"),
    (8, "LocalNotifications"),
    (9, "InAppPurchases"),
    (10, "PersonalComputerFileExchange"),
    (11, "Ads"),
    (12, "NumberDialing"),
    (13, "CallProcessing"),
    (14, "CallLog"),
    (15, "AutoSendSMS"),
    (16, "ReceiveSMS"),
    (17, "SMSLog"),
    (18, "Camera"),
    (19, "Microphone"),
    (20, "MusicLibrary"),
    (21, "PictureAndVideoLibraries"),
    (22, "AudioPlaybackAndVibration"),
    (23, "BackgroundAudioPlaybackAndVibration"),
    (24, "InstallPackages"),
    (25, "OSBackup"),
    (26, "ApplicationUsageStatistics"),
    (27, "BarcodeScanning"),
    (32, "BackgroundAudioRecording"),
    (33, "AllFilesAccess"),
    (34, "Videoconferences"),
    (35, "NFC"),
    (36, "DocumentScanning"),
    (37, "SpeechToText"),
    (38, "Geofences"),
    (39, "IncomingShareRequests"),
    (40, "AllIncomingShareRequestsTypesProcessing"),
    (41, "TextToSpeech"),
];

/// The 8.5.1.189 XDTO roster (XML 2.21) omits both SpeechToText and
/// TextToSpeech. The remaining entries keep their physical IDs.
pub const XML_221_OMITTED_SPEECH_IDS: [u32; 2] = [37, 41];

/// The complete named XML roster already emitted by the native reader.
/// 2.17 omits TextToSpeech; 2.20/2.21 include it even for older sparse rows.
/// Unversioned legacy source retains the current complete roster contract.
pub fn source_functionalities(version: Option<&str>) -> Option<&'static [(u32, &'static str)]> {
    match version {
        Some("2.17") => Some(&FUNCTIONALITIES[..FUNCTIONALITIES.len() - 1]),
        None | Some("2.20" | "2.21" | "2.22") => Some(&FUNCTIONALITIES),
        _ => None,
    }
}

/// Native message IDs are distinct from functionality IDs. Measured on the
/// full `UsedMobileApplicationFunctionalities` permission-message roster.
pub const PERMISSIONS: [(u32, &str); 15] = [
    (0, "Biometrics"),
    (1, "Location"),
    (2, "BackgroundLocation"),
    (3, "BluetoothPrinters"),
    (4, "Contacts"),
    (5, "Calendars"),
    (12, "Camera"),
    (13, "Microphone"),
    (14, "MusicLibrary"),
    (15, "PictureAndVideoLibraries"),
    (16, "AudioPlaybackAndVibration"),
    (17, "PermissionGroupPhone"),
    (18, "PermissionGroupCallLog"),
    (19, "PermissionGroupSMS"),
    (20, "PostNotifications"),
];

/// Capability map written by pre-capability-table `ibcmd-rs` releases.
/// Accepted on export as a closed legacy read form because the platform
/// loads and preserves such rows; writes always use the measured tables above.
pub const LEGACY_WRITER_PERMISSIONS: &[(u32, &[u32])] = &[
    (0, &[29]),
    (3, &[30]),
    (4, &[31]),
    (7, &[5, 35]),
    (8, &[6]),
    (12, &[13, 16]),
    (13, &[14]),
    (14, &[17]),
    (18, &[22]),
    (19, &[23]),
    (20, &[24]),
    (21, &[7, 25]),
    (22, &[26]),
    (23, &[27]),
    (24, &[27]),
    (25, &[28]),
    (34, &[33]),
    (35, &[34]),
    (36, &[18]),
    (39, &[37]),
];

/// Native 8.3.21 tag-63 roots predate the extra phone and SMS permission bits.
/// Both stored capability fields use this measured subset for prefix 62/63.
pub const V63_PERMISSION_OVERRIDES: &[(u32, &[u32])] = &[
    (12, &[16]),
    (13, &[18]),
    (14, &[14]),
    (15, &[19]),
    (16, &[20]),
    (17, &[21]),
];

/// Distinct legacy capability IDs measured in the native message controls.
pub fn legacy_permission_id(permission: u32) -> Option<u32> {
    match permission {
        0 => Some(29),
        1 => Some(1),
        2 => Some(10),
        3 => Some(30),
        4 => Some(2),
        5 => Some(3),
        12 => Some(22),
        13 => Some(23),
        14 => Some(24),
        15 => Some(25),
        16 => Some(26),
        17 => Some(13),
        18 => Some(14),
        19 => Some(15),
        20 => Some(35),
        _ => None,
    }
}

/// Property-tuple field carrying legacy permission flags and descriptions.
pub const LEGACY_PERMISSION_TABLE_FIELD: usize = 51;

/// The counted pair table starts after its version and pair count.
pub fn functionality_tail_start(pair_count: usize) -> Option<usize> {
    pair_count.checked_add(2)
}

/// Physical markers of the pre-V68 permission map stored at Configuration
/// tuple field 40 (`{"U"}` undefined key, `{"#", class, id}` typed key).
pub fn legacy_permission_key_undefined(marker: &str) -> bool {
    marker == "U"
}

/// Typed key marker of the pre-V68 permission map.
pub fn legacy_permission_key_typed(marker: &str) -> bool {
    marker == "#"
}

/// Boolean value marker of the pre-V68 permission map.
pub fn legacy_permission_boolean(marker: &str) -> bool {
    marker == "B"
}

/// Zero marker of the pre-V68 functionality table tail.
pub fn legacy_zero_marker(value: &str) -> bool {
    value == "0"
}
