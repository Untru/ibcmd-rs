//! Declarative schema for `Configuration` (`V8_3_27` rev `68` / 61 fields,
//! `V8_5_1` delta rev `76` / 77 fields, `V8_5_4` compatibility delta).
//!
//! Unifies the proven slot coordinates from `ibcmd-schema`, `ibcmd-metadata-model`,
//! and `ibcmd-edt` (`morph1c`) into a single declarative table.

use crate::{
    BaseObjectSchema, BraceSlot, CompatibilityRule, DeltaField, EdtBinding, EdtListMode, EnumEntry,
    FieldId, FieldSpec, ObjectKind, OrderAnchor, ProfileDelta, ProfileId, RevisionSpec,
    SlotAccounting, ValueKind, ValueMap, XmlBinding, XmlEmptyStyle,
};

pub const F_NAME: FieldId = FieldId("Name");
pub const F_SYNONYM: FieldId = FieldId("Synonym");
pub const F_COMMENT: FieldId = FieldId("Comment");
pub const F_NAME_PREFIX: FieldId = FieldId("NamePrefix");
pub const F_CONFIG_EXT_COMPAT_MODE: FieldId = FieldId("ConfigurationExtensionCompatibilityMode");
pub const F_DEFAULT_RUN_MODE: FieldId = FieldId("DefaultRunMode");
pub const F_SCRIPT_VARIANT: FieldId = FieldId("ScriptVariant");
pub const F_DEFAULT_ROLES: FieldId = FieldId("DefaultRoles");
pub const F_VENDOR: FieldId = FieldId("Vendor");
pub const F_VERSION: FieldId = FieldId("Version");
pub const F_UPDATE_CATALOG_ADDRESS: FieldId = FieldId("UpdateCatalogAddress");
pub const F_INCLUDE_HELP_IN_CONTENTS: FieldId = FieldId("IncludeHelpInContents");
pub const F_USE_MANAGED_IN_ORDINARY: FieldId = FieldId("UseManagedFormInOrdinaryApplication");
pub const F_USE_ORDINARY_IN_MANAGED: FieldId = FieldId("UseOrdinaryFormInManagedApplication");
pub const F_CONTENT: FieldId = FieldId("Content");
pub const F_DEFAULT_STYLE: FieldId = FieldId("DefaultStyle");
pub const F_DEFAULT_LANGUAGE: FieldId = FieldId("DefaultLanguage");
pub const F_BRIEF_INFORMATION: FieldId = FieldId("BriefInformation");
pub const F_DETAILED_INFORMATION: FieldId = FieldId("DetailedInformation");
pub const F_COPYRIGHT: FieldId = FieldId("Copyright");
pub const F_VENDOR_INFO_ADDRESS: FieldId = FieldId("VendorInformationAddress");
pub const F_CONFIG_INFO_ADDRESS: FieldId = FieldId("ConfigurationInformationAddress");
pub const F_DATA_LOCK_CONTROL_MODE: FieldId = FieldId("DataLockControlMode");
pub const F_OBJECT_AUTONUMERATION_MODE: FieldId = FieldId("ObjectAutonumerationMode");
pub const F_MODALITY_USE_MODE: FieldId = FieldId("ModalityUseMode");
pub const F_SYNC_CALL_USE_MODE: FieldId =
    FieldId("SynchronousPlatformExtensionAndAddInCallUseMode");
pub const F_INTERFACE_COMPAT_MODE: FieldId = FieldId("InterfaceCompatibilityMode");
pub const F_COMPATIBILITY_MODE: FieldId = FieldId("CompatibilityMode");
// 8.5.1 (XML 2.21 / rev 76) delta fields:
pub const F_CAPTION: FieldId = FieldId("Caption");
pub const F_SHORT_CAPTION: FieldId = FieldId("ShortCaption");

/// Extension-root borrowed property flags that EDT marks `Checked` under
/// `Customization` / `AddOn` extensions (synthesized on Designer -> EDT because
/// Designer descriptors omit them).
pub const EXTENSION_WITNESSED_FLAGS: &[&str] = &[
    "defaultRunMode",
    "usePurposes",
    "defaultLanguage",
    "modalityUseMode",
    "interfaceCompatibilityMode",
    "compatibilityMode",
];

pub static DATA_LOCK_CONTROL_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Automatic"),
        edt: Some("Automatic"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Managed"),
        edt: Some("Managed"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("AutomaticAndManaged"),
        edt: Some("AutomaticAndManaged"),
    },
]);

pub static OBJECT_AUTONUMERATION_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("AutoFree"),
        edt: Some("AutoFree"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("NotAutoFree"),
        edt: Some("NotAutoFree"),
    },
]);

pub static MODALITY_USE_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Use"),
        edt: Some("Use"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("UseWithWarnings"),
        edt: Some("UseWithWarnings"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("DontUse"),
        edt: Some("DontUse"),
    },
]);

pub static SYNC_CALL_USE_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Use"),
        edt: Some("Use"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("UseWithWarnings"),
        edt: Some("UseWithWarnings"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("DontUse"),
        edt: Some("DontUse"),
    },
]);

pub static INTERFACE_COMPAT_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Version8_2"),
        edt: Some("Version8_2"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Version8_2EnableTaxi"),
        edt: Some("Version8_2EnableTaxi"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("TaxiEnableVersion8_2"),
        edt: Some("TaxiEnableVersion8_2"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("Taxi"),
        edt: Some("Taxi"),
    },
]);

/// Measured `(slot_38, slot_62)` pairs for `Configuration` rev `76` (`8.5.1+`).
pub static INTERFACE_COMPAT_MODE_VALUES_V8_5_1: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0,0",
        xml: Some("Version8_2"),
        edt: Some("Version8_2"),
    },
    EnumEntry {
        brace: "1,1",
        xml: Some("Version8_2EnableTaxi"),
        edt: Some("Version8_2EnableTaxi"),
    },
    EnumEntry {
        brace: "2,2",
        xml: Some("TaxiEnableVersion8_2"),
        edt: Some("TaxiEnableVersion8_2"),
    },
    EnumEntry {
        brace: "3,3",
        xml: Some("Taxi"),
        edt: Some("Taxi"),
    },
    EnumEntry {
        brace: "3,4",
        xml: Some("TaxiEnableVersion8_5"),
        edt: Some("TaxiEnableVersion8_5"),
    },
    EnumEntry {
        brace: "3,6",
        xml: Some("Version8_5EnableTaxi"),
        edt: Some("Version8_5EnableTaxi"),
    },
]);

pub static DEFAULT_RUN_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("OrdinaryApplication"),
        edt: Some("OrdinaryApplication"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("ManagedApplication"),
        edt: Some("ManagedApplication"),
    },
]);

pub static SCRIPT_VARIANT_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("English"),
        edt: Some("English"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Russian"),
        edt: Some("Russian"),
    },
]);

/// Complete 61-slot accounting for `Configuration` rev `68` (`8.3.27`).
const SLOTS_V68: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,                         // 0: 68
    SlotAccounting::Header,                              // 1: header
    SlotAccounting::Field(F_NAME_PREFIX),                // 2
    SlotAccounting::Field(F_SCRIPT_VARIANT),             // 3
    SlotAccounting::Field(F_DETAILED_INFORMATION),       // 4
    SlotAccounting::Field(F_BRIEF_INFORMATION),          // 5
    SlotAccounting::Field(F_COPYRIGHT),                  // 6
    SlotAccounting::Field(F_VENDOR_INFO_ADDRESS),        // 7
    SlotAccounting::Field(F_CONFIG_INFO_ADDRESS),        // 8
    SlotAccounting::Field(F_DEFAULT_STYLE),              // 9
    SlotAccounting::Field(F_DEFAULT_LANGUAGE),           // 10
    SlotAccounting::DeferredUnmodeled,                   // 11
    SlotAccounting::IgnoredWithoutOutput,                // 12: first default role mirror
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),   // 13
    SlotAccounting::Field(F_VENDOR),                     // 14
    SlotAccounting::Field(F_VERSION),                    // 15
    SlotAccounting::Field(F_UPDATE_CATALOG_ADDRESS),     // 16
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),     // 17
    SlotAccounting::DeferredUnmodeled,                   // 18
    SlotAccounting::Field(F_OBJECT_AUTONUMERATION_MODE), // 19
    SlotAccounting::DeferredUnmodeled,                   // 20
    SlotAccounting::Field(F_DEFAULT_RUN_MODE),           // 21
    SlotAccounting::DeferredUnmodeled,                   // 22: CommonSettingsStorage
    SlotAccounting::DeferredUnmodeled,                   // 23: ReportsUserSettingsStorage
    SlotAccounting::DeferredUnmodeled,                   // 24: ReportsVariantsStorage
    SlotAccounting::DeferredUnmodeled,                   // 25: FormDataSettingsStorage
    SlotAccounting::Field(F_COMPATIBILITY_MODE),         // 26
    SlotAccounting::Field(F_CONTENT),                    // 27
    SlotAccounting::Field(F_USE_MANAGED_IN_ORDINARY),    // 28
    SlotAccounting::Field(F_USE_ORDINARY_IN_MANAGED),    // 29
    SlotAccounting::DeferredUnmodeled,                   // 30: DefaultReportForm
    SlotAccounting::DeferredUnmodeled,                   // 31: DefaultReportVariantForm
    SlotAccounting::DeferredUnmodeled,                   // 32: DefaultReportSettingsForm
    SlotAccounting::DeferredUnmodeled,                   // 33: UsePurposes
    SlotAccounting::DeferredUnmodeled,                   // 34
    SlotAccounting::DeferredUnmodeled,                   // 35
    SlotAccounting::Field(F_MODALITY_USE_MODE),          // 36
    SlotAccounting::DeferredUnmodeled,                   // 37: DefaultSearchForm
    SlotAccounting::Field(F_INTERFACE_COMPAT_MODE),      // 38
    SlotAccounting::Field(F_DEFAULT_ROLES),              // 39
    SlotAccounting::IgnoredWithoutOutput,                // 40
    SlotAccounting::Field(F_SYNC_CALL_USE_MODE),         // 41
    SlotAccounting::DeferredUnmodeled,                   // 42
    SlotAccounting::Field(F_CONFIG_EXT_COMPAT_MODE),     // 43
    SlotAccounting::DeferredUnmodeled,                   // 44
    SlotAccounting::DeferredUnmodeled,                   // 45
    SlotAccounting::DeferredUnmodeled,                   // 46
    SlotAccounting::DeferredUnmodeled,                   // 47
    SlotAccounting::DeferredUnmodeled,                   // 48
    SlotAccounting::DeferredUnmodeled,                   // 49
    SlotAccounting::DeferredUnmodeled,                   // 50
    SlotAccounting::IgnoredWithoutOutput,                // 51
    SlotAccounting::DeferredUnmodeled,                   // 52
    SlotAccounting::DeferredUnmodeled,                   // 53: UsedMobileApplicationFunctionalities
    SlotAccounting::DeferredUnmodeled,                   // 54
    SlotAccounting::DeferredUnmodeled,                   // 55
    SlotAccounting::DeferredUnmodeled,                   // 56
    SlotAccounting::DeferredUnmodeled,                   // 57
    SlotAccounting::DeferredUnmodeled,                   // 58
    SlotAccounting::DeferredUnmodeled,                   // 59: AllowedIncomingShareRequestTypes
    SlotAccounting::DeferredUnmodeled,                   // 60
];

/// Complete 77-slot accounting for `Configuration` rev `76` (`8.5.1`).
const SLOTS_V76: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,                              // 0: 76
    SlotAccounting::Header,                                   // 1
    SlotAccounting::Field(F_NAME_PREFIX),                     // 2
    SlotAccounting::Field(F_SCRIPT_VARIANT),                  // 3
    SlotAccounting::Field(F_DETAILED_INFORMATION),            // 4
    SlotAccounting::Field(F_BRIEF_INFORMATION),               // 5
    SlotAccounting::Field(F_COPYRIGHT),                       // 6
    SlotAccounting::Field(F_VENDOR_INFO_ADDRESS),             // 7
    SlotAccounting::Field(F_CONFIG_INFO_ADDRESS),             // 8
    SlotAccounting::Field(F_DEFAULT_STYLE),                   // 9
    SlotAccounting::Field(F_DEFAULT_LANGUAGE),                // 10
    SlotAccounting::DeferredUnmodeled,                        // 11
    SlotAccounting::IgnoredWithoutOutput,                     // 12
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),        // 13
    SlotAccounting::Field(F_VENDOR),                          // 14
    SlotAccounting::Field(F_VERSION),                         // 15
    SlotAccounting::Field(F_UPDATE_CATALOG_ADDRESS),          // 16
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),          // 17
    SlotAccounting::DeferredUnmodeled,                        // 18
    SlotAccounting::Field(F_OBJECT_AUTONUMERATION_MODE),      // 19
    SlotAccounting::DeferredUnmodeled,                        // 20
    SlotAccounting::Field(F_DEFAULT_RUN_MODE),                // 21
    SlotAccounting::DeferredUnmodeled,                        // 22
    SlotAccounting::DeferredUnmodeled,                        // 23
    SlotAccounting::DeferredUnmodeled,                        // 24
    SlotAccounting::DeferredUnmodeled,                        // 25
    SlotAccounting::Field(F_COMPATIBILITY_MODE),              // 26
    SlotAccounting::Field(F_CONTENT),                         // 27
    SlotAccounting::Field(F_USE_MANAGED_IN_ORDINARY),         // 28
    SlotAccounting::Field(F_USE_ORDINARY_IN_MANAGED),         // 29
    SlotAccounting::DeferredUnmodeled,                        // 30
    SlotAccounting::DeferredUnmodeled,                        // 31
    SlotAccounting::DeferredUnmodeled,                        // 32
    SlotAccounting::DeferredUnmodeled,                        // 33
    SlotAccounting::DeferredUnmodeled,                        // 34
    SlotAccounting::DeferredUnmodeled,                        // 35
    SlotAccounting::Field(F_MODALITY_USE_MODE),               // 36
    SlotAccounting::DeferredUnmodeled,                        // 37
    SlotAccounting::Field(F_INTERFACE_COMPAT_MODE),           // 38
    SlotAccounting::Field(F_DEFAULT_ROLES),                   // 39
    SlotAccounting::IgnoredWithoutOutput,                     // 40
    SlotAccounting::Field(F_SYNC_CALL_USE_MODE),              // 41
    SlotAccounting::DeferredUnmodeled,                        // 42
    SlotAccounting::Field(F_CONFIG_EXT_COMPAT_MODE),          // 43
    SlotAccounting::DeferredUnmodeled,                        // 44
    SlotAccounting::DeferredUnmodeled,                        // 45
    SlotAccounting::DeferredUnmodeled,                        // 46
    SlotAccounting::DeferredUnmodeled,                        // 47
    SlotAccounting::DeferredUnmodeled,                        // 48
    SlotAccounting::DeferredUnmodeled,                        // 49
    SlotAccounting::DeferredUnmodeled,                        // 50
    SlotAccounting::IgnoredWithoutOutput,                     // 51
    SlotAccounting::DeferredUnmodeled,                        // 52
    SlotAccounting::DeferredUnmodeled,                        // 53
    SlotAccounting::DeferredUnmodeled,                        // 54
    SlotAccounting::DeferredUnmodeled,                        // 55
    SlotAccounting::DeferredUnmodeled,                        // 56
    SlotAccounting::DeferredUnmodeled,                        // 57
    SlotAccounting::DeferredUnmodeled,                        // 58
    SlotAccounting::DeferredUnmodeled,                        // 59
    SlotAccounting::DeferredUnmodeled,                        // 60
    SlotAccounting::DeferredUnmodeled,                        // 61
    SlotAccounting::FieldPairSecond(F_INTERFACE_COMPAT_MODE), // 62
    SlotAccounting::DeferredUnmodeled,                        // 63
    SlotAccounting::Field(F_CAPTION),                         // 64
    SlotAccounting::Field(F_SHORT_CAPTION),                   // 65
    SlotAccounting::DeferredUnmodeled,                        // 66
    SlotAccounting::DeferredUnmodeled,                        // 67
    SlotAccounting::DeferredUnmodeled,                        // 68
    SlotAccounting::DeferredUnmodeled,                        // 69
    SlotAccounting::DeferredUnmodeled,                        // 70
    SlotAccounting::DeferredUnmodeled,                        // 71
    SlotAccounting::DeferredUnmodeled,                        // 72
    SlotAccounting::DeferredUnmodeled,                        // 73
    SlotAccounting::DeferredUnmodeled,                        // 74
    SlotAccounting::DeferredUnmodeled,                        // 75
    SlotAccounting::DeferredUnmodeled,                        // 76
];

const FIELDS_V8_3_27: &[FieldSpec] = &[
    FieldSpec {
        id: F_NAME,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::HeaderName,
        xml: XmlBinding {
            tag: "Name",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "name",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_SYNONYM,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::HeaderSynonym,
        xml: XmlBinding {
            tag: "Synonym",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "synonym",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_COMMENT,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::HeaderComment,
        xml: XmlBinding {
            tag: "Comment",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "comment",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_NAME_PREFIX,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(2),
        xml: XmlBinding {
            tag: "NamePrefix",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "namePrefix",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_CONFIG_EXT_COMPAT_MODE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::VersionToken,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(43),
        xml: XmlBinding {
            tag: "ConfigurationExtensionCompatibilityMode",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "configurationExtensionCompatibilityMode",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DEFAULT_RUN_MODE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&DEFAULT_RUN_MODE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(21),
        xml: XmlBinding {
            tag: "DefaultRunMode",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("ManagedApplication"),
        },
        edt: Some(EdtBinding {
            tag: "defaultRunMode",
            implicit_default: Some("ManagedApplication"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_SCRIPT_VARIANT,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&SCRIPT_VARIANT_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(3),
        xml: XmlBinding {
            tag: "ScriptVariant",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("Russian"),
        },
        edt: Some(EdtBinding {
            tag: "scriptVariant",
            implicit_default: Some("Russian"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DEFAULT_ROLES,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRefList {
            expected_kind: Some("Role"),
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(39),
        xml: XmlBinding {
            tag: "DefaultRoles",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "defaultRoles",
            implicit_default: None,
            list_mode: EdtListMode::RepeatedSibling,
        }),
        si: None,
    },
    FieldSpec {
        id: F_VENDOR,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(14),
        xml: XmlBinding {
            tag: "Vendor",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "vendor",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_VERSION,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(15),
        xml: XmlBinding {
            tag: "Version",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "version",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_UPDATE_CATALOG_ADDRESS,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(16),
        xml: XmlBinding {
            tag: "UpdateCatalogAddress",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "updateCatalogAddress",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_INCLUDE_HELP_IN_CONTENTS,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(13),
        xml: XmlBinding {
            tag: "IncludeHelpInContents",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "includeHelpInContents",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_USE_MANAGED_IN_ORDINARY,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(28),
        xml: XmlBinding {
            tag: "UseManagedFormInOrdinaryApplication",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "useManagedFormInOrdinaryApplication",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_USE_ORDINARY_IN_MANAGED,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(29),
        xml: XmlBinding {
            tag: "UseOrdinaryFormInManagedApplication",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "useOrdinaryFormInManagedApplication",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_CONTENT,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRefList {
            expected_kind: None,
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(27),
        xml: XmlBinding {
            tag: "Content",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "content",
            implicit_default: None,
            list_mode: EdtListMode::RepeatedSibling,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DEFAULT_STYLE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRef {
            expected_kind: Some("Style"),
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(9),
        xml: XmlBinding {
            tag: "DefaultStyle",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "defaultStyle",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DEFAULT_LANGUAGE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRef {
            expected_kind: Some("Language"),
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(10),
        xml: XmlBinding {
            tag: "DefaultLanguage",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "defaultLanguage",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_BRIEF_INFORMATION,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(5),
        xml: XmlBinding {
            tag: "BriefInformation",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "briefInformation",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DETAILED_INFORMATION,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(4),
        xml: XmlBinding {
            tag: "DetailedInformation",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "detailedInformation",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_COPYRIGHT,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(6),
        xml: XmlBinding {
            tag: "Copyright",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "copyright",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_VENDOR_INFO_ADDRESS,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(7),
        xml: XmlBinding {
            tag: "VendorInformationAddress",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "vendorInformationAddress",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_CONFIG_INFO_ADDRESS,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(8),
        xml: XmlBinding {
            tag: "ConfigurationInformationAddress",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "configurationInformationAddress",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DATA_LOCK_CONTROL_MODE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&DATA_LOCK_CONTROL_MODE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(17),
        xml: XmlBinding {
            tag: "DataLockControlMode",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("Managed"),
        },
        edt: Some(EdtBinding {
            tag: "dataLockControlMode",
            implicit_default: Some("Automatic"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_OBJECT_AUTONUMERATION_MODE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&OBJECT_AUTONUMERATION_MODE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(19),
        xml: XmlBinding {
            tag: "ObjectAutonumerationMode",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("NotAutoFree"),
        },
        edt: Some(EdtBinding {
            tag: "objectAutonumerationMode",
            implicit_default: Some("AutoFree"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_MODALITY_USE_MODE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&MODALITY_USE_MODE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(36),
        xml: XmlBinding {
            tag: "ModalityUseMode",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("DontUse"),
        },
        edt: Some(EdtBinding {
            tag: "modalityUseMode",
            implicit_default: Some("Use"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_SYNC_CALL_USE_MODE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&SYNC_CALL_USE_MODE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(41),
        xml: XmlBinding {
            tag: "SynchronousPlatformExtensionAndAddInCallUseMode",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("DontUse"),
        },
        edt: Some(EdtBinding {
            tag: "synchronousPlatformExtensionAndAddInCallUseMode",
            implicit_default: Some("Use"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_INTERFACE_COMPAT_MODE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&INTERFACE_COMPAT_MODE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(38),
        xml: XmlBinding {
            tag: "InterfaceCompatibilityMode",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("TaxiEnableVersion8_2"),
        },
        edt: Some(EdtBinding {
            tag: "interfaceCompatibilityMode",
            implicit_default: Some("Version8_2"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_COMPATIBILITY_MODE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::VersionToken,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(26),
        xml: XmlBinding {
            tag: "CompatibilityMode",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "compatibilityMode",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Configuration,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "68",
        arity: 61,
        slots: SLOTS_V68,
    },
    fields: FIELDS_V8_3_27,
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

const DELTA_V8_5_1_FIELDS: &[DeltaField] = &[
    DeltaField {
        spec: FieldSpec {
            id: F_CAPTION,
            property_id: None,
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Localized,
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::Tuple(64),
            xml: XmlBinding {
                tag: "Caption",
                namespace: None,
                empty_style: XmlEmptyStyle::SelfClosing,
                default_xml: None,
            },
            edt: Some(EdtBinding {
                tag: "caption",
                implicit_default: None,
                list_mode: EdtListMode::None,
            }),
            si: None,
        },
        xml_anchor: OrderAnchor::After("UpdateCatalogAddress"),
        edt_anchor: Some(OrderAnchor::After("updateCatalogAddress")),
    },
    DeltaField {
        spec: FieldSpec {
            id: F_SHORT_CAPTION,
            property_id: None,
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Localized,
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::Tuple(65),
            xml: XmlBinding {
                tag: "ShortCaption",
                namespace: None,
                empty_style: XmlEmptyStyle::SelfClosing,
                default_xml: None,
            },
            edt: Some(EdtBinding {
                tag: "shortCaption",
                implicit_default: None,
                list_mode: EdtListMode::None,
            }),
            si: None,
        },
        xml_anchor: OrderAnchor::After("Caption"),
        edt_anchor: Some(OrderAnchor::After("caption")),
    },
];

const DELTA_V8_5_1_OVERRIDES: &[FieldSpec] = &[FieldSpec {
    id: F_INTERFACE_COMPAT_MODE,
    property_id: None,
    since: crate::SchemaRevision::V3,
    value_kind: ValueKind::Enum(&INTERFACE_COMPAT_MODE_VALUES_V8_5_1),
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::TuplePair(38, 62),
    xml: XmlBinding {
        tag: "InterfaceCompatibilityMode",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "interfaceCompatibilityMode",
        implicit_default: Some("Taxi"),
        list_mode: EdtListMode::None,
    }),
    si: None,
}];

const DELTA_V8_5_4_RULES: &[CompatibilityRule] = &[CompatibilityRule::ForbidFieldValue {
    field: F_COMPATIBILITY_MODE,
    forbidden_value: "Version8_1",
    reason: "1C:Enterprise 8.5.4 refuses configurations with CompatibilityMode=Version8_1",
}];

pub const DELTAS: &[ProfileDelta] = &[
    ProfileDelta {
        profile: ProfileId::V8_5_1,
        revision_override: Some(RevisionSpec {
            revision_tag: "76",
            arity: 77,
            slots: SLOTS_V76,
        }),
        added_fields: DELTA_V8_5_1_FIELDS,
        override_fields: DELTA_V8_5_1_OVERRIDES,
        compatibility_rules: &[],
    },
    ProfileDelta {
        profile: ProfileId::V8_5_4,
        revision_override: None,
        added_fields: &[],
        override_fields: &[],
        compatibility_rules: DELTA_V8_5_4_RULES,
    },
];
