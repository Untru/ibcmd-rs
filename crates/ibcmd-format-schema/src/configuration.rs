//! Declarative schema for `Configuration` (`V8_3_27` rev `68` / 61 fields,
//! `V8_5_1` delta rev `76` / 77 fields, `V8_5_4` rev `79` / 81 fields).
//!
//! Unifies the proven slot coordinates from `ibcmd-schema`, `ibcmd-metadata-model`,
//! and `ibcmd-edt` (`morph1c`) into a single declarative table.

use crate::md_object::{ClassSchema, MdClass, TransientField};
pub use crate::md_object::{F_COMMENT, F_NAME, F_SYNONYM};
use crate::{
    BaseObjectSchema, BraceSlot, CompatibilityRule, DeltaField, EdtBinding, EdtListMode, EnumEntry,
    FieldId, FieldSpec, ObjectKind, OrderAnchor, ProfileDelta, ProfileId, RevisionSpec,
    SlotAccounting, ValueKind, ValueMap, XmlBinding, XmlEmptyStyle,
};

pub const F_EXTENSION_PURPOSE: FieldId = FieldId("ConfigurationExtensionPurpose");
pub const F_KEEP_MAPPING: FieldId = FieldId("KeepMappingToExtendedConfigurationObjectsByIDs");
pub const F_NAME_PREFIX: FieldId = FieldId("NamePrefix");
pub const F_CONFIG_EXT_COMPAT_MODE: FieldId = FieldId("ConfigurationExtensionCompatibilityMode");
pub const F_WINDOW_MODE: FieldId = FieldId("MainClientApplicationWindowMode");
pub const F_WINDOW_INTERFACE: FieldId = FieldId("MainClientApplicationWindowInterfaceVariant");
pub const F_THEME: FieldId = FieldId("ClientApplicationTheme");
pub const F_DEFAULT_RUN_MODE: FieldId = FieldId("DefaultRunMode");
pub const F_USE_PURPOSES: FieldId = FieldId("UsePurposes");
pub use crate::basic_form::{USE_PURPOSE_VALUES, USE_PURPOSES_GUID};
pub const F_SCRIPT_VARIANT: FieldId = FieldId("ScriptVariant");
pub const F_DEFAULT_INTERFACE: FieldId = FieldId("DefaultInterface");
pub const MOBILE_URLS_SLOT: usize = 54;
pub const MOBILE_URL_MARKER: &str = "#";
pub const MOBILE_URL_REVISION: &str = "0";
pub const MOBILE_URL_ELEMENT: &str = "Value";
pub const MOBILE_URL_TYPE: &str = "app:MobileApplicationURL";
pub const MOBILE_URL_CLASS_ID: &str = "75978d46-0060-4051-9c7e-ee13dd829d2b";
pub const F_RESTRICTION_ROLES: FieldId = FieldId("StandaloneConfigurationRestrictionRoles");
pub const F_APPEARANCE_TEMPLATE: FieldId = FieldId("DefaultReportAppearanceTemplate");
pub const F_ADDITIONAL_DICTIONARIES: FieldId = FieldId("AdditionalFullTextSearchDictionaries");
pub const F_DEFAULT_ROLES: FieldId = FieldId("DefaultRoles");
pub const F_VENDOR: FieldId = FieldId("Vendor");
pub const F_VERSION: FieldId = FieldId("Version");
pub const F_UPDATE_CATALOG_ADDRESS: FieldId = FieldId("UpdateCatalogAddress");
pub const F_INCLUDE_HELP_IN_CONTENTS: FieldId = FieldId("IncludeHelpInContents");
pub const F_USE_MANAGED_IN_ORDINARY: FieldId = FieldId("UseManagedFormInOrdinaryApplication");
pub const F_USE_ORDINARY_IN_MANAGED: FieldId = FieldId("UseOrdinaryFormInManagedApplication");
pub const F_COMMON_SETTINGS_STORAGE: FieldId = FieldId("CommonSettingsStorage");
pub const F_REPORTS_USER_SETTINGS_STORAGE: FieldId = FieldId("ReportsUserSettingsStorage");
pub const F_REPORTS_VARIANTS_STORAGE: FieldId = FieldId("ReportsVariantsStorage");
pub const F_FORM_DATA_SETTINGS_STORAGE: FieldId = FieldId("FormDataSettingsStorage");
pub const F_DYNAMIC_LISTS_STORAGE: FieldId = FieldId("DynamicListsUserSettingsStorage");
pub const F_URL_STORAGE: FieldId = FieldId("URLExternalDataStorage");
pub const F_DYNAMIC_LIST_FORM: FieldId = FieldId("DefaultDynamicListSettingsForm");
pub const F_HISTORY_FORM: FieldId = FieldId("DefaultDataHistoryChangeHistoryForm");
pub const F_VERSION_FORM: FieldId = FieldId("DefaultDataHistoryVersionDataForm");
pub const F_DIFFERENCES_FORM: FieldId = FieldId("DefaultDataHistoryVersionDifferencesForm");
pub const F_USERS_CHOICE_FORM: FieldId = FieldId("DefaultCollaborationSystemUsersChoiceForm");
pub const AUXILIARY_FORMS: [FieldId; 8] = [
    FieldId("AuxiliaryReportForm"),
    FieldId("AuxiliaryReportVariantForm"),
    FieldId("AuxiliaryReportSettingsForm"),
    FieldId("AuxiliaryDynamicListSettingsForm"),
    FieldId("AuxiliaryDataHistoryChangeHistoryForm"),
    FieldId("AuxiliaryDataHistoryVersionDataForm"),
    FieldId("AuxiliaryDataHistoryVersionDifferencesForm"),
    FieldId("AuxiliaryCollaborationSystemUsersChoiceForm"),
];
pub const F_DEFAULT_REPORT_FORM: FieldId = FieldId("DefaultReportForm");
pub const F_DEFAULT_REPORT_VARIANT_FORM: FieldId = FieldId("DefaultReportVariantForm");
pub const F_DEFAULT_REPORT_SETTINGS_FORM: FieldId = FieldId("DefaultReportSettingsForm");
pub const DEFAULT_SEARCH_FORM_GUID: &str = "5e3c8a23-7453-4785-a338-2c0d78700e74";
pub const F_DEFAULT_SEARCH_FORM: FieldId = FieldId("DefaultSearchForm");
pub const F_CONTENT: FieldId = FieldId("Content");
pub const DEFAULT_STYLE_GUID: &str = "ac8f7099-e6c4-4a11-aa97-26105d03cfbc";
pub const F_DEFAULT_STYLE: FieldId = FieldId("DefaultStyle");
pub const F_DEFAULT_LANGUAGE: FieldId = FieldId("DefaultLanguage");
pub const F_BRIEF_INFORMATION: FieldId = FieldId("BriefInformation");
pub const F_DETAILED_INFORMATION: FieldId = FieldId("DetailedInformation");
pub const F_COPYRIGHT: FieldId = FieldId("Copyright");
pub const F_VENDOR_INFO_ADDRESS: FieldId = FieldId("VendorInformationAddress");
pub const F_CONFIG_INFO_ADDRESS: FieldId = FieldId("ConfigurationInformationAddress");
pub const F_DATA_LOCK_CONTROL_MODE: FieldId = FieldId("DataLockControlMode");
pub const F_BINARY_DATA_STORAGE_MODE: FieldId = FieldId("BinaryDataStorageMode");
pub const F_BINARY_DATA_BLOCK_STORAGE_USE_MODE: FieldId = FieldId("BinaryDataBlockStorageUseMode");
pub const F_OBJECT_AUTONUMERATION_MODE: FieldId = FieldId("ObjectAutonumerationMode");
pub const F_MODALITY_USE_MODE: FieldId = FieldId("ModalityUseMode");
pub const F_SYNC_CALL_USE_MODE: FieldId =
    FieldId("SynchronousPlatformExtensionAndAddInCallUseMode");
pub const F_INTERFACE_COMPAT_MODE: FieldId = FieldId("InterfaceCompatibilityMode");
pub const F_COMPATIBILITY_MODE: FieldId = FieldId("CompatibilityMode");
// 8.5.1 (XML 2.21 / rev 76) delta fields:
pub const F_CAPTION: FieldId = FieldId("Caption");
pub const F_SHORT_CAPTION: FieldId = FieldId("ShortCaption");
pub const F_WINDOWS_OPEN_VARIANT: FieldId = FieldId("ClientApplicationWindowsOpenVariant");
pub const F_INTERFACE_MIGRATION: FieldId = FieldId("Version85InterfaceMigrationMode");

/// The two physical coordinates have only been observed together. Keep the
/// XML identifiers separate without assigning either one an unproven slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowMigration {
    pub window: &'static str,
    pub migration: &'static str,
    pub code: i64,
}

impl WindowMigration {
    pub const TABS: Self = Self {
        window: "OpenDataInTabs",
        migration: "Use",
        code: 0,
    };
    pub const DIALOGS: Self = Self {
        window: "OpenDataInDialogs",
        migration: "DontUse",
        code: 1,
    };

    /// Only V79 projects two missing properties as Dialogs. An explicit
    /// empty element still takes the individual XML fallback on both profiles.
    pub fn from_xml(
        profile: ProfileId,
        window: Option<&str>,
        migration: Option<&str>,
    ) -> Option<Self> {
        match profile {
            ProfileId::V8_3_27 => return None,
            ProfileId::V8_5_4 if window.is_none() && migration.is_none() => {
                return Some(Self::DIALOGS);
            }
            ProfileId::V8_5_1 | ProfileId::V8_5_4 => {}
        }
        let window = window
            .filter(|s| !s.is_empty())
            .unwrap_or(Self::TABS.window);
        let migration = migration
            .filter(|s| !s.is_empty())
            .unwrap_or(Self::TABS.migration);
        [Self::TABS, Self::DIALOGS]
            .into_iter()
            .find(|pair| pair.window == window && pair.migration == migration)
    }

    pub fn from_stored(first: &str, second: &str) -> Option<Self> {
        match (first, second) {
            ("0", "0") => Some(Self::TABS),
            ("1", "1") => Some(Self::DIALOGS),
            _ => None,
        }
    }
}

// 8.5.4 (XML 2.22 / rev 79) tail properties:
pub const F_DEFAULT_EXTENSION_PROPERTY_CHECK_ACTION: FieldId =
    FieldId("DefaultExtensionPropertyCheckAction");
pub const F_ACTION_ON_EXTENDED_OBJECTS_MISSING: FieldId =
    FieldId("ActionOnExtendedConfigurationObjectsMissing");
pub const F_TYPE_REDUCTION_BY_CONFIGURATION_EXTENSION_MODE: FieldId =
    FieldId("TypeReductionByConfigurationExtensionMode");
pub const F_DYNAMIC_DATA_RESTRUCTURING_USE_MODE: FieldId =
    FieldId("DynamicDataRestructuringUseMode");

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

pub static BINARY_DATA_STORAGE_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("DontUse"),
        edt: Some("DontUse"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Use"),
        edt: Some("Use"),
    },
]);

pub static BINARY_DATA_BLOCK_STORAGE_USE_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Use"),
        edt: Some("Use"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("DontUse"),
        edt: Some("DontUse"),
    },
]);

pub static DYNAMIC_DATA_RESTRUCTURING_USE_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Use"),
        edt: Some("Use"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("DontUse"),
        edt: Some("DontUse"),
    },
]);

pub static TYPE_REDUCTION_BY_CONFIGURATION_EXTENSION_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("TransformValues"),
        edt: Some("TransformValues"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("DeleteData"),
        edt: Some("DeleteData"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("Deny"),
        edt: Some("Deny"),
    },
]);

/// Wire keys in `Configuration` V79 slot 78 (`ActionOnExtendedConfigurationObjectsMissing`),
/// ordered as stored in the brace map (`103..=100`), with their Designer XML element names
/// and measured 8.5.4 default wire codes (`Error=0`, `Warning=1`, `Ignore=2`, `Auto=3`).
pub const EXTENDED_OBJECTS_MISSING_WIRE_SLOTS: &[(i64, &str, i64)] = &[
    (103, "ExtendedObject", 0),
    (102, "CheckedObject", 0),
    (101, "NotifiedObject", 1),
    (100, "AdoptedObject", 1),
];

/// XML child order inside `<ActionOnExtendedConfigurationObjectsMissing>` (`100..=103`).
pub const EXTENDED_OBJECTS_MISSING_XML_ORDER: &[(i64, &str)] = &[
    (100, "AdoptedObject"),
    (101, "NotifiedObject"),
    (102, "CheckedObject"),
    (103, "ExtendedObject"),
];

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
        brace: "3,5",
        xml: Some("Version8_5"),
        edt: Some("Version8_5"),
    },
    EnumEntry {
        brace: "3,6",
        xml: Some("Version8_5EnableTaxi"),
        edt: Some("Version8_5EnableTaxi"),
    },
]);

pub static EXTENSION_PURPOSE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Patch"),
        edt: Some("Patch"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Customization"),
        edt: Some("Customization"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("AddOn"),
        edt: Some("AddOn"),
    },
]);

// Ordinary roots and extensions share the three stored run modes.
const ORDINARY: EnumEntry = EnumEntry {
    brace: "0",
    xml: Some("OrdinaryApplication"),
    edt: Some("OrdinaryApplication"),
};
const MANAGED: EnumEntry = EnumEntry {
    brace: "1",
    xml: Some("ManagedApplication"),
    edt: Some("ManagedApplication"),
};

// The mobile value is evidenced only on extension reads. The ordinary
// reader and the descriptor writer both require this smaller vocabulary.
pub const ROOT_STORED_PURPOSES: ValueMap =
    ValueMap::new(&[crate::basic_form::PLATFORM_APPLICATION]);

pub const MAIN_RUN_MODES: ValueMap = ValueMap::new(&[
    ORDINARY,
    MANAGED,
    EnumEntry {
        brace: "2",
        xml: Some("Auto"),
        edt: Some("Auto"),
    },
]);

pub static DEFAULT_RUN_MODE_VALUES: ValueMap = MAIN_RUN_MODES;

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

const fn designer_option(brace: &'static str, xml: &'static str) -> EnumEntry {
    EnumEntry {
        brace,
        xml: Some(xml),
        edt: None,
    }
}

/// Base descriptor codes. The service version row instead uses the
/// compatibility mode's packed number, including 80214 for Version8_2_16.
pub static ROOT_COMPATIBILITY_SENTINELS: ValueMap = ValueMap::new(&[
    designer_option("2", "Version8_2_13"),
    designer_option("0", "Version8_2_16"),
]);

static WINDOW_MODES: ValueMap = ValueMap::new(&[
    designer_option("0", "Normal"),
    designer_option("1", "Workplace"),
    designer_option("2", "FullscreenWorkplace"),
    designer_option("3", "Kiosk"),
    designer_option("4", "EmbeddedWorkplace"),
]);
static WINDOW_INTERFACES: ValueMap = ValueMap::new(&[
    designer_option("0", "NavigationLeft"),
    designer_option("1", "NavigationTop"),
]);
static THEMES: ValueMap = ValueMap::new(&[
    designer_option("0", "Auto"),
    designer_option("1", "Light"),
    designer_option("2", "Dark"),
]);

const NIL: &str = "00000000-0000-0000-0000-000000000000";

/// Complete 61-slot accounting for `Configuration` rev `68` (`8.3.27`).
const SLOTS_V68: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,                                 // 0: 68
    SlotAccounting::WrappedHeader,                               // 1: header
    SlotAccounting::Field(F_NAME_PREFIX),                        // 2
    SlotAccounting::Field(F_SCRIPT_VARIANT),                     // 3
    SlotAccounting::Field(F_DETAILED_INFORMATION),               // 4
    SlotAccounting::Field(F_BRIEF_INFORMATION),                  // 5
    SlotAccounting::Field(F_COPYRIGHT),                          // 6
    SlotAccounting::Field(F_VENDOR_INFO_ADDRESS),                // 7
    SlotAccounting::Field(F_CONFIG_INFO_ADDRESS),                // 8
    SlotAccounting::Field(F_DEFAULT_STYLE),                      // 9
    SlotAccounting::Field(F_DEFAULT_LANGUAGE),                   // 10
    SlotAccounting::Field(F_DEFAULT_INTERFACE),                  // 11
    SlotAccounting::DeferredUnmodeled,                           // 12: first default role mirror
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),           // 13
    SlotAccounting::Field(F_VENDOR),                             // 14
    SlotAccounting::Field(F_VERSION),                            // 15
    SlotAccounting::Field(F_UPDATE_CATALOG_ADDRESS),             // 16
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),             // 17
    SlotAccounting::Field(F_ADDITIONAL_DICTIONARIES),            // 18
    SlotAccounting::Field(F_OBJECT_AUTONUMERATION_MODE),         // 19
    SlotAccounting::IgnoredWithDefault("{0,0}"),                 // 20
    SlotAccounting::Field(F_DEFAULT_RUN_MODE),                   // 21
    SlotAccounting::Field(F_COMMON_SETTINGS_STORAGE),            // 22
    SlotAccounting::Field(F_REPORTS_USER_SETTINGS_STORAGE),      // 23
    SlotAccounting::Field(F_REPORTS_VARIANTS_STORAGE),           // 24
    SlotAccounting::Field(F_FORM_DATA_SETTINGS_STORAGE),         // 25
    SlotAccounting::Field(F_COMPATIBILITY_MODE),                 // 26
    SlotAccounting::Field(F_CONTENT),                            // 27
    SlotAccounting::Field(F_USE_MANAGED_IN_ORDINARY),            // 28
    SlotAccounting::Field(F_USE_ORDINARY_IN_MANAGED),            // 29
    SlotAccounting::Field(F_DEFAULT_REPORT_FORM),                // 30
    SlotAccounting::Field(F_DEFAULT_REPORT_VARIANT_FORM),        // 31
    SlotAccounting::Field(F_DEFAULT_REPORT_SETTINGS_FORM),       // 32
    SlotAccounting::Field(F_USE_PURPOSES),                       // 33
    SlotAccounting::Field(F_DYNAMIC_LISTS_STORAGE),              // 34
    SlotAccounting::Field(F_DYNAMIC_LIST_FORM),                  // 35
    SlotAccounting::Field(F_MODALITY_USE_MODE),                  // 36
    SlotAccounting::Field(F_DEFAULT_SEARCH_FORM),                // 37
    SlotAccounting::Field(F_INTERFACE_COMPAT_MODE),              // 38
    SlotAccounting::Field(F_DEFAULT_ROLES),                      // 39
    SlotAccounting::DeferredUnmodeled,                           // 40
    SlotAccounting::Field(F_SYNC_CALL_USE_MODE),                 // 41
    SlotAccounting::DeferredUnmodeled,                           // 42
    SlotAccounting::Field(F_CONFIG_EXT_COMPAT_MODE),             // 43
    SlotAccounting::Field(F_EXTENSION_PURPOSE),                  // 44
    SlotAccounting::Field(F_WINDOW_MODE),                        // 45
    SlotAccounting::Field(F_HISTORY_FORM),                       // 46
    SlotAccounting::Field(F_VERSION_FORM),                       // 47
    SlotAccounting::Field(F_DIFFERENCES_FORM),                   // 48
    SlotAccounting::Field(F_KEEP_MAPPING),                       // 49
    SlotAccounting::Field(F_USERS_CHOICE_FORM),                  // 50
    SlotAccounting::DeferredUnmodeled,                           // 51
    SlotAccounting::Field(F_RESTRICTION_ROLES),                  // 52
    SlotAccounting::DeferredUnmodeled, // 53: UsedMobileApplicationFunctionalities
    SlotAccounting::DeferredUnmodeled, // 54: MobileApplicationURLs
    SlotAccounting::Field(F_URL_STORAGE), // 55
    SlotAccounting::Field(F_APPEARANCE_TEMPLATE), // 56
    SlotAccounting::Field(F_BINARY_DATA_STORAGE_MODE), // 57
    SlotAccounting::IgnoredWithDefault("1"), // 58
    SlotAccounting::DeferredUnmodeled, // 59: AllowedIncomingShareRequestTypes
    SlotAccounting::Field(F_BINARY_DATA_BLOCK_STORAGE_USE_MODE), // 60
];

/// Older compatibility on 8.3.27 omits the terminal V68 flag.
pub const V67: RevisionSpec = RevisionSpec {
    revision_tag: "67",
    arity: 60,
    slots: SLOTS_V68.split_at(60).0,
};

// All newer layouts share the complete V68 prefix. The interface
// mode gains a second coordinate in V76, with no change to the first.
const SLOTS_V76: &[SlotAccounting] = &{
    let mut slots = [SlotAccounting::DeferredUnmodeled; 77];
    slots
        .split_at_mut(SLOTS_V68.len())
        .0
        .copy_from_slice(SLOTS_V68);
    slots[61] = SlotAccounting::IgnoredWithDefault("0");
    slots[63] = SlotAccounting::Field(F_THEME);
    slots[66] = SlotAccounting::Field(F_WINDOW_INTERFACE);
    let mut index = 69;
    while index < slots.len() {
        slots[index] = SlotAccounting::Field(AUXILIARY_FORMS[index - 69]);
        index += 1;
    }
    slots[62] = SlotAccounting::FieldPairSecond(F_INTERFACE_COMPAT_MODE);
    slots[64] = SlotAccounting::Field(F_CAPTION);
    slots[65] = SlotAccounting::Field(F_SHORT_CAPTION);
    slots
};

// 8.5.4.2072 adds four physical option fields, verified by the root
// envelope codec. They have no additional Designer XML properties.
const SLOTS_V79: &[SlotAccounting] = &{
    let mut slots = [SlotAccounting::DeferredUnmodeled; 81];
    slots
        .split_at_mut(SLOTS_V76.len())
        .0
        .copy_from_slice(SLOTS_V76);
    slots
};

pub const V76: RevisionSpec = RevisionSpec {
    revision_tag: "76",
    arity: SLOTS_V76.len(),
    slots: SLOTS_V76,
};

pub const V79: RevisionSpec = RevisionSpec {
    revision_tag: "79",
    arity: SLOTS_V79.len(),
    slots: SLOTS_V79,
};

/// Declared Designer default of a Configuration field: its value kind and XML
/// text, or `None` when the schema declares none.
pub fn field_default(id: FieldId) -> Option<(ValueKind, &'static str)> {
    let spec = FIELDS_V8_3_27.iter().find(|spec| spec.id == id)?;
    Some((spec.value_kind, spec.xml.default_xml?))
}

/// Default brace text of a Configuration field's declared Designer default.
pub fn field_default_brace(id: FieldId) -> Option<&'static str> {
    let spec = FIELDS_V8_3_27.iter().find(|spec| spec.id == id)?;
    match spec.value_kind {
        ValueKind::Bool => match spec.xml.default_xml? {
            "true" => Some("1"),
            "false" => Some("0"),
            _ => None,
        },
        ValueKind::Int | ValueKind::UInt | ValueKind::Str => spec.xml.default_xml,
        ValueKind::Enum(map) => map.from_xml(spec.xml.default_xml).map(|entry| entry.brace),
        _ => None,
    }
}

/// How a slot appended by a historical Configuration prefix is projected.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HistoricalPrefixTailValue {
    /// Copy the configuration compatibility field into the extension mode.
    CopyCompatibility,
    /// Literal brace field.
    Literal(&'static str),
    /// Declared default of a schema field.
    FieldDefault(FieldId),
    /// Canonical permission flags computed from the projected permissions.
    PermissionFlags,
    /// Canonical functionality table computed from the projected used set.
    FunctionalityTable,
}

/// Tail slots missing from a measured pre-V68 Configuration prefix, in slot
/// order, derived from the V68 schema slots and schema-owned defaults.
pub fn historical_prefix_tail(tag: &str, arity: usize) -> Option<Vec<HistoricalPrefixTailValue>> {
    if !matches!(
        (tag, arity),
        ("49", 43)
            | ("50", 44)
            | ("52", 46)
            | ("53", 49)
            | ("56", 52)
            | ("59", 53)
            | ("62", 55)
            | ("63", 56)
            | ("64", 57)
            | ("66", 59)
    ) || arity > SLOTS_V68.len()
    {
        return None;
    }
    let mut tail = Vec::with_capacity(SLOTS_V68.len() - arity);
    for (index, slot) in SLOTS_V68.iter().enumerate().skip(arity) {
        let value = match (index, slot) {
            (_, SlotAccounting::IgnoredWithDefault(raw)) => HistoricalPrefixTailValue::Literal(raw),
            (_, SlotAccounting::Field(id)) if *id == F_CONFIG_EXT_COMPAT_MODE => {
                HistoricalPrefixTailValue::CopyCompatibility
            }
            (_, SlotAccounting::Field(id)) if *id == F_EXTENSION_PURPOSE => {
                HistoricalPrefixTailValue::Literal("1")
            }
            (_, SlotAccounting::Field(id)) if *id == F_KEEP_MAPPING => {
                HistoricalPrefixTailValue::Literal("1")
            }
            (_, SlotAccounting::Field(id))
                if *id == F_BINARY_DATA_STORAGE_MODE
                    || *id == F_BINARY_DATA_BLOCK_STORAGE_USE_MODE
                    || *id == F_WINDOW_MODE =>
            {
                HistoricalPrefixTailValue::FieldDefault(*id)
            }
            (
                _,
                SlotAccounting::Field(
                    F_HISTORY_FORM | F_VERSION_FORM | F_DIFFERENCES_FORM | F_USERS_CHOICE_FORM
                    | F_URL_STORAGE,
                ),
            ) => HistoricalPrefixTailValue::Literal(NIL),
            (51, SlotAccounting::DeferredUnmodeled) => HistoricalPrefixTailValue::PermissionFlags,
            (_, SlotAccounting::Field(F_RESTRICTION_ROLES)) => {
                HistoricalPrefixTailValue::Literal("{0,0}")
            }
            (_, SlotAccounting::Field(F_APPEARANCE_TEMPLATE)) => {
                HistoricalPrefixTailValue::Literal("\"\"")
            }
            (53, SlotAccounting::DeferredUnmodeled) => {
                HistoricalPrefixTailValue::FunctionalityTable
            }
            (MOBILE_URLS_SLOT | 59, SlotAccounting::DeferredUnmodeled) => {
                HistoricalPrefixTailValue::Literal("{0}")
            }
            _ => return None,
        };
        tail.push(value);
    }
    Some(tail)
}

/// The primary prefix lives in slot 2. Extension descriptors also store
/// the effective prefix in the dedicated extension portion of the tuple.
pub const EXTENSION_NAME_PREFIX_SLOT: usize = 42;

/// Primary coordinate in the shared layout. A caller reading an older
/// revision must still check for presence of the requested member.
pub fn property_slot(id: FieldId) -> Option<usize> {
    SLOTS_V79
        .iter()
        .position(|s| *s == SlotAccounting::Field(id))
}

const fn configuration_block(
    xml: &'static str,
    edt: &'static str,
    guid: &'static str,
) -> TransientField {
    TransientField {
        id: FieldId(xml),
        property_id: Some(guid),
        edt_tag: edt,
        xml_tag: Some(xml),
    }
}

/// Concrete class and inherited header from EDT `MdClass.xcore`.
pub const CONFIGURATION: ClassSchema = ClassSchema {
    class: MdClass::Configuration,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: FIELDS_V8_3_27,
    transient: &[
        configuration_block(
            "CommandInterface",
            "commandInterface",
            "7f676314-716a-4d54-8335-a71a3857b21c",
        ),
        configuration_block(
            "MainSectionCommandInterface",
            "mainSectionCommandInterface",
            "9dfcabbf-6a7a-48aa-8721-df5e78b367c6",
        ),
        configuration_block(
            "ClientApplicationInterface",
            "clientApplicationInterface",
            "e90d4b34-b805-46bb-8468-3e247df53c38",
        ),
        configuration_block(
            "ManagedApplicationModule",
            "managedApplicationModule",
            "d22e852a-cf8a-4f77-8ccb-3548e7792bea",
        ),
        configuration_block(
            "SessionModule",
            "sessionModule",
            "9b7bbbae-9771-46f2-9e4d-2489e0ffc702",
        ),
        configuration_block(
            "ExternalConnectionModule",
            "externalConnectionModule",
            "a4a9c1e2-1e54-4c7f-af06-4ca341198fac",
        ),
        configuration_block(
            "OrdinaryApplicationModule",
            "ordinaryApplicationModule",
            "a78d9ce3-4e0c-48d5-9863-ae7342eedf94",
        ),
        configuration_block("Splash", "splash", "d98a8e01-7219-41ce-9f23-dada0860b9bf"),
        configuration_block(
            "HomePageWorkArea",
            "homePageWorkArea",
            "740eb5f6-e214-4e30-aefa-f15bab91c688",
        ),
        configuration_block("Logo", "logo", "3035a9db-d6b2-450e-8b22-4430577f8dab"),
    ],
    produced_types: &[],
    // Root classes live in the seven section rosters in `configuration_root`.
    // The entries refer to separate rows, so there are no inline children.
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

const fn reference(
    id: FieldId,
    guid: &'static str,
    edt: &'static str,
    kind: &'static str,
) -> FieldSpec {
    FieldSpec {
        id,
        property_id: Some(guid),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRef {
            expected_kind: Some(kind),
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: id.0,
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: edt,
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    }
}

// Measured Designer fields. No EDT binding or extension property ID
// is inferred from the storage slot.
const fn designer_field(id: FieldId, value_kind: ValueKind) -> FieldSpec {
    FieldSpec {
        id,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: id.0,
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: None,
        si: None,
    }
}

const fn root_reference(id: FieldId, kind: &'static str) -> FieldSpec {
    designer_field(
        id,
        ValueKind::DesignTimeRef {
            expected_kind: Some(kind),
        },
    )
}

const fn designer_enum(
    id: FieldId,
    values: &'static ValueMap,
    default: &'static str,
    profile: ProfileId,
) -> FieldSpec {
    let mut field = designer_field(id, ValueKind::Enum(values));
    field.min_profile = profile;
    field.xml.default_xml = Some(default);
    field
}

const FIELDS_V8_3_27: &[FieldSpec] = &[
    FieldSpec {
        id: F_EXTENSION_PURPOSE,
        property_id: Some("67363886-e95e-403b-9127-82cf64183fab"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&EXTENSION_PURPOSE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "ConfigurationExtensionPurpose",
            namespace: None,
            empty_style: XmlEmptyStyle::OmitWhenEmpty,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "configurationExtensionPurpose",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_KEEP_MAPPING,
        property_id: Some("47f509d7-3ba3-46c8-8fd8-fbeb3662c0d9"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "KeepMappingToExtendedConfigurationObjectsByIDs",
            namespace: None,
            empty_style: XmlEmptyStyle::OmitWhenEmpty,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "keepMappingToExtendedConfigurationObjectsByIDs",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_NAME_PREFIX,
        property_id: Some("52547ac3-1dff-4930-88b8-7419997945ba"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("c79cb2e3-6fa1-446a-97f6-68b4742480b5"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::VersionToken,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("c6c6cdec-9de1-431f-b17a-e442eebf86c1"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&DEFAULT_RUN_MODE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        id: F_USE_PURPOSES,
        property_id: Some(USE_PURPOSES_GUID),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::EnumList(&USE_PURPOSE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "UsePurposes",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "usePurposes",
            implicit_default: None,
            list_mode: EdtListMode::RepeatedSibling,
        }),
        si: None,
    },
    FieldSpec {
        id: F_SCRIPT_VARIANT,
        property_id: Some("2b144fd9-4ab7-4f9e-a5a9-753d43a9840e"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&SCRIPT_VARIANT_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("6a447e3f-d9d7-4c97-a239-87e3fe6d8055"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRefList {
            expected_kind: Some("Role"),
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("c5f8bc62-5534-499e-ac1a-d7d043df2a9e"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("b8c86b25-2e11-4be1-9cd3-9a9cd6ae0f7a"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("b95a55fd-5334-45a9-8189-fdcbb6d71ade"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("1f2b167a-25fe-4f47-8710-933567dfa7d9"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("da451f2d-2b84-4c22-a1b4-f3ff02bc87a7"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("fe4e2ec0-716b-42ab-a1c4-dfa8dd242b3d"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
    designer_field(
        F_ADDITIONAL_DICTIONARIES,
        ValueKind::DesignTimeRefList {
            expected_kind: Some("CommonTemplate|Constant"),
        },
    ),
    reference(
        F_COMMON_SETTINGS_STORAGE,
        "982ff47a-aba8-41b2-aedb-cde5e10291a2",
        "commonSettingsStorage",
        "SettingsStorage",
    ),
    reference(
        F_REPORTS_USER_SETTINGS_STORAGE,
        "932a87cf-144c-449f-970f-19835d547068",
        "reportsUserSettingsStorage",
        "SettingsStorage",
    ),
    reference(
        F_REPORTS_VARIANTS_STORAGE,
        "ce176ad6-af25-4ec7-a660-750772e493ff",
        "reportsVariantsStorage",
        "SettingsStorage",
    ),
    reference(
        F_FORM_DATA_SETTINGS_STORAGE,
        "7afdfce2-d83a-4762-b863-06f720de2d86",
        "formDataSettingsStorage",
        "SettingsStorage",
    ),
    root_reference(F_DYNAMIC_LISTS_STORAGE, "SettingsStorage"),
    root_reference(F_URL_STORAGE, "SettingsStorage"),
    FieldSpec {
        id: F_CONTENT,
        property_id: Some("c6690627-40cf-4741-8719-4e7feb832b84"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRefList {
            expected_kind: None,
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
    reference(
        F_DEFAULT_REPORT_FORM,
        "3858755b-07b8-4c0b-a7b1-b013192a5863",
        "defaultReportForm",
        "CommonForm",
    ),
    reference(
        F_DEFAULT_REPORT_VARIANT_FORM,
        "700a5dda-3341-45c2-974e-3c8bfb318228",
        "defaultReportVariantForm",
        "CommonForm",
    ),
    reference(
        F_DEFAULT_REPORT_SETTINGS_FORM,
        "a78774fa-ae3b-4450-a0d1-22d5654af1bb",
        "defaultReportSettingsForm",
        "CommonForm",
    ),
    designer_field(F_APPEARANCE_TEMPLATE, ValueKind::Str),
    root_reference(F_DYNAMIC_LIST_FORM, "CommonForm"),
    reference(
        F_DEFAULT_SEARCH_FORM,
        DEFAULT_SEARCH_FORM_GUID,
        "defaultSearchForm",
        "CommonForm",
    ),
    root_reference(F_HISTORY_FORM, "CommonForm"),
    root_reference(F_VERSION_FORM, "CommonForm"),
    root_reference(F_DIFFERENCES_FORM, "CommonForm"),
    root_reference(F_USERS_CHOICE_FORM, "CommonForm"),
    designer_field(
        F_RESTRICTION_ROLES,
        ValueKind::DesignTimeRefList {
            expected_kind: Some("Role"),
        },
    ),
    designer_enum(F_WINDOW_MODE, &WINDOW_MODES, "Normal", ProfileId::V8_3_27),
    designer_field(
        F_DEFAULT_INTERFACE,
        ValueKind::DesignTimeRef {
            expected_kind: Some("Interface"),
        },
    ),
    reference(F_DEFAULT_STYLE, DEFAULT_STYLE_GUID, "defaultStyle", "Style"),
    reference(
        F_DEFAULT_LANGUAGE,
        "15e3462b-bc9b-40cd-9d9f-dc0922f84560",
        "defaultLanguage",
        "Language",
    ),
    FieldSpec {
        id: F_BRIEF_INFORMATION,
        property_id: Some("12fce844-eac7-4413-8235-19256a766f21"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("a91a4a6e-0268-4ee2-b48c-9986c8c1dbd9"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("876bcf1c-e28d-4749-8619-6138739eb433"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("cc298508-6a00-422b-a1a0-e2fb933fb408"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("2efeb7da-4876-464e-9b46-fe7fd5554a8e"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("eb610a9d-686b-4e90-8629-8713c914aa2d"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&DATA_LOCK_CONTROL_MODE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        id: F_BINARY_DATA_STORAGE_MODE,
        property_id: Some("e20689a6-b18e-43af-8490-49476b8f216e"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&BINARY_DATA_STORAGE_MODE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "BinaryDataStorageMode",
            namespace: None,
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: Some("DontUse"),
        },
        edt: Some(EdtBinding {
            tag: "binaryDataStorageMode",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_BINARY_DATA_BLOCK_STORAGE_USE_MODE,
        property_id: Some("26af5caf-772e-478e-9fe5-156642df6d53"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&BINARY_DATA_BLOCK_STORAGE_USE_MODE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "BinaryDataBlockStorageUseMode",
            namespace: None,
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: Some("DontUse"),
        },
        edt: Some(EdtBinding {
            tag: "binaryDataBlockStorageUseMode",
            implicit_default: Some("DontUse"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_OBJECT_AUTONUMERATION_MODE,
        property_id: Some("74fc3305-e7f0-4389-918e-f74a105d316c"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&OBJECT_AUTONUMERATION_MODE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("3a5cca5c-0675-43df-80ca-2cf5163335f2"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&MODALITY_USE_MODE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("94f2cd02-0fa8-4468-9bba-69e6ef9c4245"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&SYNC_CALL_USE_MODE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("cbd1f1ed-72d3-4da3-bd02-c643d9595b7d"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&INTERFACE_COMPAT_MODE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("161bc4c0-4cc0-4382-a045-f58f25e24783"),
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::VersionToken,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

const fn auxiliary_form(id: FieldId) -> DeltaField {
    let mut spec = root_reference(id, "CommonForm");
    spec.min_profile = ProfileId::V8_5_1;
    DeltaField {
        spec,
        xml_anchor: OrderAnchor::Before(F_WINDOW_MODE.0),
        edt_anchor: None,
    }
}

const DELTA_V8_5_1_FIELDS: &[DeltaField] = &[
    auxiliary_form(AUXILIARY_FORMS[0]),
    auxiliary_form(AUXILIARY_FORMS[1]),
    auxiliary_form(AUXILIARY_FORMS[2]),
    auxiliary_form(AUXILIARY_FORMS[3]),
    auxiliary_form(AUXILIARY_FORMS[4]),
    auxiliary_form(AUXILIARY_FORMS[5]),
    auxiliary_form(AUXILIARY_FORMS[6]),
    auxiliary_form(AUXILIARY_FORMS[7]),
    DeltaField {
        spec: designer_enum(
            F_WINDOW_INTERFACE,
            &WINDOW_INTERFACES,
            "NavigationLeft",
            ProfileId::V8_5_1,
        ),
        xml_anchor: OrderAnchor::Before(F_WINDOW_MODE.0),
        edt_anchor: None,
    },
    DeltaField {
        spec: designer_enum(F_THEME, &THEMES, "Auto", ProfileId::V8_5_1),
        xml_anchor: OrderAnchor::Before(F_WINDOW_MODE.0),
        edt_anchor: None,
    },
    DeltaField {
        spec: FieldSpec {
            id: F_CAPTION,
            property_id: Some("4d8ee908-bd04-4026-8060-55223e2e7743"),
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Localized,
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::RecordField,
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
            property_id: Some("f514ae41-2bf3-4c6b-b1d1-ca69450facbc"),
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Localized,
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::RecordField,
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
    property_id: Some("cbd1f1ed-72d3-4da3-bd02-c643d9595b7d"),
    since: crate::SchemaRevision::V3,
    value_kind: ValueKind::Enum(&INTERFACE_COMPAT_MODE_VALUES_V8_5_1),
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::TuplePair(38, 62),
    xml: XmlBinding {
        tag: "InterfaceCompatibilityMode",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: Some("TaxiEnableVersion8_2"),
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
        revision_override: Some(V76),
        added_fields: DELTA_V8_5_1_FIELDS,
        override_fields: DELTA_V8_5_1_OVERRIDES,
        compatibility_rules: &[],
    },
    ProfileDelta {
        profile: ProfileId::V8_5_4,
        revision_override: Some(V79),
        added_fields: &[],
        override_fields: &[],
        compatibility_rules: DELTA_V8_5_4_RULES,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_migration_distinguishes_absence_from_explicit_values() {
        use ProfileId::{V8_3_27, V8_5_1, V8_5_4};
        use WindowMigration as Pair;
        assert_eq!(Pair::from_xml(V8_3_27, None, None), None);
        assert_eq!(Pair::from_xml(V8_5_1, None, None), Some(Pair::TABS));
        assert_eq!(Pair::from_xml(V8_5_4, None, None), Some(Pair::DIALOGS));
        for profile in [V8_5_1, V8_5_4] {
            assert_eq!(Pair::from_xml(profile, Some(""), None), Some(Pair::TABS));
            assert_eq!(Pair::from_xml(profile, None, Some("DontUse")), None);
            for (window, migration, code) in [
                ("OpenDataInTabs", "Use", "0"),
                ("OpenDataInDialogs", "DontUse", "1"),
            ] {
                let pair = Pair::from_xml(profile, Some(window), Some(migration)).unwrap();
                assert_eq!(pair.code.to_string(), code);
                assert_eq!(Pair::from_stored(code, code), Some(pair));
            }
        }
        for (first, second) in [("0", "1"), ("1", "0"), ("2", "2")] {
            assert_eq!(Pair::from_stored(first, second), None);
        }
    }
}
