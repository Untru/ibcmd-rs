//! Abstract base classes and shared fields for the 1C register family
//! (`BasicRegister`, `RegisterAttribute`, `RegisterDimension`, `RegisterResource`).
//!
//! Mirrors EDT 2026.1 `MdClass.xcore`:
//! - `abstract class BasicRegister extends MdObject`
//! - `abstract class RegisterAttribute extends BasicFeature`
//! - `abstract class RegisterDimension extends BasicFeature`
//! - `abstract class RegisterResource extends BasicFeature`
//!
//! All shared fields (`UseStandardCommands`, `DefaultListForm`, `AuxiliaryListForm`,
//! `StandardAttributes`, `DataLockControlMode`, `FullTextSearch`, presentations,
//! `Indexing`, etc.) reuse the exact `FieldSpec` constants from `basic_db_object`
//! and `basic_feature` with zero `@MdProperty` UUID duplication.

use crate::basic_db_object::{
    AUXILIARY_LIST_FORM_FIELD, DATA_LOCK_CONTROL_MODE_FIELD, DEFAULT_LIST_FORM_FIELD,
    EDIT_TYPE_VALUES, EXPLANATION_FIELD, EXTENDED_LIST_PRESENTATION_FIELD, FULL_TEXT_SEARCH_FIELD,
    INCLUDE_HELP_IN_CONTENTS_FIELD, LIST_PRESENTATION_FIELD, STANDARD_ATTRIBUTES_FIELD,
    USE_STANDARD_COMMANDS_FIELD, bool_field, enum_field, localized_field,
};
use crate::basic_feature::{
    FULL_TEXT_SEARCH_FIELD as FEATURE_FULL_TEXT_SEARCH_FIELD, INDEXING_FIELD,
};
use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BraceSlot, EdtBinding, EdtListMode, EnumEntry, FieldId, FieldSpec, ProfileId, SchemaRevision,
    ValueKind, ValueMap, XmlBinding, XmlEmptyStyle,
};

// ---------------------------------------------------------------------------
// Shared register enumerations and reusable field specs
// ---------------------------------------------------------------------------

/// `BinaryDataStorageLocationUse` (since 8.3.26): `0` means absent in Designer XML,
/// `1` means explicit `DontUse`.
pub const BINARY_DATA_STORAGE_LOCATION_USE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some(""),
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("DontUse"),
        edt: Some("DontUse"),
    },
]);

pub const F_DENY_INCOMPLETE_VALUES: FieldId = FieldId("RegisterDimension.DenyIncompleteValues");
pub const F_BINARY_DATA_STORAGE_LOCATION_USE: FieldId =
    FieldId("RegisterAttribute.BinaryDataStorageLocationUse");
pub const F_BINARY_DATA_STORAGE_LOCATION_USE_FIELD: FieldId =
    FieldId("BasicFeature.BinaryDataStorageLocationUseField");
pub const F_ENABLE_TOTALS_SPLITTING: FieldId = FieldId("BasicRegister.EnableTotalsSplitting");
pub const F_RECORD_PRESENTATION: FieldId = FieldId("BasicRegister.RecordPresentation");
pub const F_EXTENDED_RECORD_PRESENTATION: FieldId =
    FieldId("BasicRegister.ExtendedRecordPresentation");
pub const F_EDIT_TYPE: FieldId = FieldId("BasicRegister.EditType");

pub const BINARY_DATA_STORAGE_LOCATION_USE_FIELD: FieldSpec = FieldSpec {
    id: F_BINARY_DATA_STORAGE_LOCATION_USE,
    property_id: Some("43ac5d7b-7d0e-41fc-b62b-2f9e1294cce0"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::Enum(&BINARY_DATA_STORAGE_LOCATION_USE_VALUES),
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "BinaryDataStorageLocationUse",
        namespace: None,
        empty_style: XmlEmptyStyle::OmitWhenDefault,
        default_xml: Some(""),
    },
    edt: Some(EdtBinding {
        tag: "binaryDataStorageLocationUse",
        implicit_default: Some(""),
        list_mode: EdtListMode::None,
    }),
    si: None,
};

/// The optional MdObject reference following the storage-use enumeration.
pub const STORAGE_LOCATION_REFERENCE: FieldSpec = FieldSpec {
    id: F_BINARY_DATA_STORAGE_LOCATION_USE_FIELD,
    property_id: Some("5a78d87a-1b1d-4145-ad00-62891d1eadb1"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::WrappedDesignTimeRef {
        expected_kind: None,
    },
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "BinaryDataStorageLocationUseField",
        namespace: None,
        empty_style: XmlEmptyStyle::OmitWhenDefault,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "binaryDataStorageLocationUseField",
        implicit_default: Some(""),
        list_mode: EdtListMode::None,
    }),
    si: None,
};

pub const ENABLE_TOTALS_SPLITTING_FIELD: FieldSpec = bool_field(
    F_ENABLE_TOTALS_SPLITTING,
    "9c703426-16bd-4e3f-8dd5-0591a614e6de",
    "EnableTotalsSplitting",
    "enableTotalsSplitting",
    "true",
    "false",
);

pub const RECORD_PRESENTATION_FIELD: FieldSpec = localized_field(
    F_RECORD_PRESENTATION,
    "b2f35c4e-8ffd-4e78-bb87-f7a7f14916e3",
    "RecordPresentation",
    "recordPresentation",
);

pub const EXTENDED_RECORD_PRESENTATION_FIELD: FieldSpec = localized_field(
    F_EXTENDED_RECORD_PRESENTATION,
    "efb47759-ee9f-4a50-b774-e4722073df6e",
    "ExtendedRecordPresentation",
    "extendedRecordPresentation",
);

pub const EDIT_TYPE_FIELD: FieldSpec = enum_field(
    F_EDIT_TYPE,
    "267add9b-837b-42d9-992d-374a808fd94d",
    &EDIT_TYPE_VALUES,
    "EditType",
    "editType",
    "InList",
    "InList",
);

// ---------------------------------------------------------------------------
// Abstract class schemas (`MdClass.xcore` lines 1208-1241)
// ---------------------------------------------------------------------------

const BASIC_REGISTER_FIELDS: &[FieldSpec] = &[
    USE_STANDARD_COMMANDS_FIELD,
    DEFAULT_LIST_FORM_FIELD,
    AUXILIARY_LIST_FORM_FIELD,
    INCLUDE_HELP_IN_CONTENTS_FIELD,
    STANDARD_ATTRIBUTES_FIELD,
    DATA_LOCK_CONTROL_MODE_FIELD,
    FULL_TEXT_SEARCH_FIELD,
    LIST_PRESENTATION_FIELD,
    EXTENDED_LIST_PRESENTATION_FIELD,
    EXPLANATION_FIELD,
];

/// `abstract class BasicRegister extends MdObject` (`MdClass.xcore`).
pub const BASIC_REGISTER: ClassSchema = ClassSchema {
    class: MdClass::BasicRegister,
    parents: &[MdClass::MdObject],
    is_abstract: true,
    header: None,
    fields: BASIC_REGISTER_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("BasicRegister.RecordSetModule"),
            property_id: Some("9f36fd70-4bf4-47f6-b235-935f73aab43f"),
            edt_tag: "recordSetModule",
            xml_tag: Some("RecordSetModule"),
        },
        TransientField {
            id: FieldId("BasicRegister.ManagerModule"),
            property_id: Some("d1b64a2c-8078-4982-8190-8f81aefda192"),
            edt_tag: "managerModule",
            xml_tag: Some("ManagerModule"),
        },
        TransientField {
            id: FieldId("BasicRegister.Help"),
            property_id: Some("038b5c85-fb1c-4082-9c4c-e69f8928bf3a"),
            edt_tag: "help",
            xml_tag: Some("Help"),
        },
        TransientField {
            id: FieldId("BasicRegister.SuppressObject"),
            property_id: Some("df090bd2-f7e0-4c4c-bdb6-8b01bd2d6565"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

const REGISTER_ATTRIBUTE_FIELDS: &[FieldSpec] = &[
    INDEXING_FIELD,
    FEATURE_FULL_TEXT_SEARCH_FIELD,
    BINARY_DATA_STORAGE_LOCATION_USE_FIELD,
];

/// `abstract class RegisterAttribute extends BasicFeature` (`MdClass.xcore`).
pub const REGISTER_ATTRIBUTE: ClassSchema = ClassSchema {
    class: MdClass::RegisterAttribute,
    parents: &[MdClass::BasicFeature],
    is_abstract: true,
    header: None,
    fields: REGISTER_ATTRIBUTE_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

const REGISTER_DIMENSION_FIELDS: &[FieldSpec] = &[
    bool_field(
        F_DENY_INCOMPLETE_VALUES,
        "3b7bfe00-0b71-11d6-a3c7-0050bae0a776",
        "DenyIncompleteValues",
        "denyIncompleteValues",
        "false",
        "false",
    ),
    INDEXING_FIELD,
    FEATURE_FULL_TEXT_SEARCH_FIELD,
];

/// `abstract class RegisterDimension extends BasicFeature` (`MdClass.xcore`).
pub const REGISTER_DIMENSION: ClassSchema = ClassSchema {
    class: MdClass::RegisterDimension,
    parents: &[MdClass::BasicFeature],
    is_abstract: true,
    header: None,
    fields: REGISTER_DIMENSION_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

const REGISTER_RESOURCE_FIELDS: &[FieldSpec] = &[FEATURE_FULL_TEXT_SEARCH_FIELD];

/// `abstract class RegisterResource extends BasicFeature` (`MdClass.xcore`).
pub const REGISTER_RESOURCE: ClassSchema = ClassSchema {
    class: MdClass::RegisterResource,
    parents: &[MdClass::BasicFeature],
    is_abstract: true,
    header: None,
    fields: REGISTER_RESOURCE_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

/// The wrapped header follows seven generated type pairs in every
/// `InformationRegister` owner revision.
pub const INFORMATION_REGISTER_HEADER_INDEX: usize = 15;

/// Classifies a register metadata owner record by its numeric revision code,
/// slot count, and wrapped-header slot index (`(kind_name, source_folder)`),
/// covering both current and historical revisions cleanly without colliding
/// with Wave-2 classes that share revision numbers (e.g. rev 21/22 Subsystem,
/// rev 26 DocumentJournal, rev 30 BusinessProcess, rev 32 ChartOfAccounts,
/// rev 33 Task).
pub fn owner_kind_and_folder(
    code: u32,
    arity: usize,
    header_index: Option<usize>,
) -> Option<(&'static str, &'static str)> {
    let tag = code.to_string();
    if header_index == Some(INFORMATION_REGISTER_HEADER_INDEX)
        && crate::information_register::is_known_owner_revision(&tag, arity)
    {
        return Some(("InformationRegister", "InformationRegisters"));
    }
    if header_index == Some(13)
        && crate::accumulation_register::is_known_owner_revision(&tag, arity)
    {
        return Some(("AccumulationRegister", "AccumulationRegisters"));
    }
    if matches!(
        (code, arity, header_index),
        (20, 29, Some(15)) | (21, 29, Some(15)) | (21, 30, Some(15)) | (22, 31, Some(16))
    ) && crate::accounting_register::is_known_owner_revision(&tag, arity)
    {
        return Some(("AccountingRegister", "AccountingRegisters"));
    }
    if header_index == Some(15) && crate::calculation_register::is_known_owner_revision(&tag, arity)
    {
        return Some(("CalculationRegister", "CalculationRegisters"));
    }
    None
}

/// Older records share their current generated-type prefix. Keep their actual
/// revision everywhere but the legacy generated-type index lookup.
pub fn generated_type_code(code: u32, arity: usize, header_index: Option<usize>) -> u32 {
    match owner_kind_and_folder(code, arity, header_index) {
        Some(("InformationRegister", _)) => 33,
        Some(("AccumulationRegister", _)) => 28,
        _ => code,
    }
}
