//! Declarative `ClassSchema` and versioned wire layout for `InformationRegister`
//! and its child classes (`InformationRegisterResource`,
//! `InformationRegisterAttribute`, `InformationRegisterDimension`).
//!
//! EDT class hierarchy (`MdClass.xcore`):
//! - `InformationRegister extends BasicRegister, DataHistorySupport, AdditionalIndexesContainer`
//! - `InformationRegisterResource extends RegisterResource, DataHistorySupport`
//! - `InformationRegisterAttribute extends RegisterAttribute, DataHistorySupport`
//! - `InformationRegisterDimension extends RegisterDimension, DataHistorySupport`
//!
//! Historical owner revisions (`27`, `29`, `30`, `32`, `33`) and child wrapper
//! revisions (`5`/`6`/`7`/`8` resource, `2`/`3`/`4`/`5` attribute, `6`/`9`/`10`
//! dimension) are modeled declaratively here so `ibcmd-ir` decodes them without
//! string-rewriting upgraders.

use crate::basic_db_object::{
    CHOICE_HISTORY_ON_INPUT_FIELD, DbCollectionKind, DbCollectionSpec,
    EXECUTE_AFTER_WRITE_DATA_HISTORY_FIELD, F_AUXILIARY_LIST_FORM, F_CHOICE_HISTORY_ON_INPUT,
    F_DATA_HISTORY, F_DATA_LOCK_CONTROL_MODE, F_DEFAULT_LIST_FORM,
    F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING, F_EXPLANATION,
    F_EXTENDED_LIST_PRESENTATION, F_FULL_TEXT_SEARCH, F_INCLUDE_HELP_IN_CONTENTS,
    F_LIST_PRESENTATION, F_STANDARD_ATTRIBUTES, F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE,
    F_USE_STANDARD_COMMANDS, TEMPLATES_COLLECTION_CLASS, UPDATE_DATA_HISTORY_IMMEDIATELY_FIELD,
    bool_field, enum_field, ref_field,
};
use crate::basic_feature::{
    F_CHOICE_FOLDERS_AND_ITEMS, F_CHOICE_FORM, F_CHOICE_PARAMETER_LINKS, F_CHOICE_PARAMETERS,
    F_CREATE_ON_INPUT, F_EDIT_FORMAT, F_EXTENDED_EDIT, F_FILL_CHECKING, F_FILL_FROM_FILLING_VALUE,
    F_FILL_VALUE, F_FORMAT, F_FULL_TEXT_SEARCH as F_FEATURE_FULL_TEXT_SEARCH, F_INDEXING,
    F_LINK_BY_TYPE, F_MARK_NEGATIVES, F_MASK, F_MAX_VALUE, F_MIN_VALUE, F_MULTI_LINE,
    F_PASSWORD_MODE, F_QUICK_CHOICE, F_TOOL_TIP, F_TYPE, FILL_FROM_FILLING_VALUE_FIELD,
    FILL_VALUE_FIELD, INDEXING_FIELD, TYPE_REDUCTION_MODE_VALUES,
};
use crate::basic_form::INFORMATION_REGISTER_FORM_CLASS;
use crate::basic_register::{
    BINARY_DATA_STORAGE_LOCATION_USE_FIELD, EDIT_TYPE_FIELD, EXTENDED_RECORD_PRESENTATION_FIELD,
    F_BINARY_DATA_STORAGE_LOCATION_USE, F_BINARY_DATA_STORAGE_LOCATION_USE_FIELD,
    F_DENY_INCOMPLETE_VALUES, F_EDIT_TYPE, F_EXTENDED_RECORD_PRESENTATION, F_RECORD_PRESENTATION,
    RECORD_PRESENTATION_FIELD, STORAGE_LOCATION_REFERENCE,
};
use crate::common_command::INFORMATION_REGISTER_COMMAND_CLASS;
use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
};
use crate::{
    BaseObjectSchema, EnumEntry, FieldId, FieldSpec, ObjectKind, ProducedTypeSpec, ProfileDelta,
    ProfileId, RevisionSpec, SlotAccounting, ValueMap,
};

/// `InformationRegister` metadata class UUID (`MdClass.xcore`).
pub const INFORMATION_REGISTER_CLASS: &str = "13134201-f60b-11d5-a3c7-0050bae0a776";
/// `InformationRegisterResource` collection class UUID.
pub const INFORMATION_REGISTER_RESOURCE_CLASS: &str = "13134202-f60b-11d5-a3c7-0050bae0a776";
/// `InformationRegisterDimension` collection class UUID.
pub const INFORMATION_REGISTER_DIMENSION_CLASS: &str = "13134203-f60b-11d5-a3c7-0050bae0a776";
/// `InformationRegisterAttribute` collection class UUID.
pub const INFORMATION_REGISTER_ATTRIBUTE_CLASS: &str = "a2207540-1400-11d6-a3c7-0050bae0a776";

// ---------------------------------------------------------------------------
// InformationRegister enumerations
// ---------------------------------------------------------------------------

/// `InformationRegisterPeriodicity` (`Nonperiodical` 0 .. `RecorderPosition` 6).
pub const PERIODICITY_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Nonperiodical"),
        edt: Some("Nonperiodical"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Year"),
        edt: Some("Year"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("Quarter"),
        edt: Some("Quarter"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("Month"),
        edt: Some("Month"),
    },
    EnumEntry {
        brace: "4",
        xml: Some("Day"),
        edt: Some("Day"),
    },
    EnumEntry {
        brace: "5",
        xml: Some("Second"),
        edt: Some("Second"),
    },
    EnumEntry {
        brace: "6",
        xml: Some("RecorderPosition"),
        edt: Some("RecorderPosition"),
    },
]);

/// `RegisterWriteMode` (`Independent` 0, `RecorderSubordinate` 1).
pub const WRITE_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Independent"),
        edt: Some("Independent"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("RecorderSubordinate"),
        edt: Some("RecorderSubordinate"),
    },
]);

// ---------------------------------------------------------------------------
// Own field IDs (`MdClass.xcore` lines 1925-2040)
// ---------------------------------------------------------------------------

pub const F_DEFAULT_RECORD_FORM: FieldId = FieldId("InformationRegister.DefaultRecordForm");
pub const F_AUXILIARY_RECORD_FORM: FieldId = FieldId("InformationRegister.AuxiliaryRecordForm");
pub const F_PERIODICITY: FieldId = FieldId("InformationRegister.InformationRegisterPeriodicity");
pub const F_WRITE_MODE: FieldId = FieldId("InformationRegister.WriteMode");
pub const F_MAIN_FILTER_ON_PERIOD: FieldId = FieldId("InformationRegister.MainFilterOnPeriod");
pub const F_ENABLE_TOTALS_SLICE_FIRST: FieldId =
    FieldId("InformationRegister.EnableTotalsSliceFirst");
pub const F_ENABLE_TOTALS_SLICE_LAST: FieldId =
    FieldId("InformationRegister.EnableTotalsSliceLast");

// Dimension-specific fields
pub const F_MASTER: FieldId = FieldId("InformationRegisterDimension.Master");
pub const F_MAIN_FILTER: FieldId = FieldId("InformationRegisterDimension.MainFilter");
pub const F_TYPE_REDUCTION_MODE: FieldId =
    FieldId("InformationRegisterDimension.TypeReductionMode");

const INFORMATION_REGISTER_OWN_FIELDS: &[FieldSpec] = &[
    EDIT_TYPE_FIELD,
    ref_field(
        F_DEFAULT_RECORD_FORM,
        "353c5ce0-0b3c-11d6-a3c7-0050bae0a776",
        None,
        "DefaultRecordForm",
        "defaultRecordForm",
    ),
    ref_field(
        F_AUXILIARY_RECORD_FORM,
        "5b0405ec-b187-4828-a005-f15921422b2b",
        None,
        "AuxiliaryRecordForm",
        "auxiliaryRecordForm",
    ),
    enum_field(
        F_PERIODICITY,
        "13134205-f60b-11d5-a3c7-0050bae0a776",
        &PERIODICITY_VALUES,
        "InformationRegisterPeriodicity",
        "informationRegisterPeriodicity",
        "Nonperiodical",
        "Nonperiodical",
    ),
    enum_field(
        F_WRITE_MODE,
        "09c412e0-0f30-11d6-a3c7-0050bae0a776",
        &WRITE_MODE_VALUES,
        "WriteMode",
        "writeMode",
        "Independent",
        "Independent",
    ),
    bool_field(
        F_MAIN_FILTER_ON_PERIOD,
        "6e4cd931-ddd4-4f35-86d7-88c59f3e26e7",
        "MainFilterOnPeriod",
        "mainFilterOnPeriod",
        "false",
        "false",
    ),
    bool_field(
        F_ENABLE_TOTALS_SLICE_FIRST,
        "d200da23-b24d-4d2d-8601-d5fdfa61e245",
        "EnableTotalsSliceFirst",
        "enableTotalsSliceFirst",
        "false",
        "false",
    ),
    bool_field(
        F_ENABLE_TOTALS_SLICE_LAST,
        "382758de-f473-4894-b7a6-1a9418d8646e",
        "EnableTotalsSliceLast",
        "enableTotalsSliceLast",
        "false",
        "false",
    ),
    RECORD_PRESENTATION_FIELD,
    EXTENDED_RECORD_PRESENTATION_FIELD,
    UPDATE_DATA_HISTORY_IMMEDIATELY_FIELD,
    EXECUTE_AFTER_WRITE_DATA_HISTORY_FIELD,
];

/// Exact Designer XML `<Properties>` emission order for `InformationRegister`.
const INFORMATION_REGISTER_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_USE_STANDARD_COMMANDS,
    F_EDIT_TYPE,
    F_DEFAULT_RECORD_FORM,
    F_DEFAULT_LIST_FORM,
    F_AUXILIARY_RECORD_FORM,
    F_AUXILIARY_LIST_FORM,
    F_STANDARD_ATTRIBUTES,
    F_PERIODICITY,
    F_WRITE_MODE,
    F_MAIN_FILTER_ON_PERIOD,
    F_INCLUDE_HELP_IN_CONTENTS,
    F_DATA_LOCK_CONTROL_MODE,
    F_FULL_TEXT_SEARCH,
    F_ENABLE_TOTALS_SLICE_FIRST,
    F_ENABLE_TOTALS_SLICE_LAST,
    F_RECORD_PRESENTATION,
    F_EXTENDED_RECORD_PRESENTATION,
    F_LIST_PRESENTATION,
    F_EXTENDED_LIST_PRESENTATION,
    F_EXPLANATION,
    F_DATA_HISTORY,
    F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE,
    F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING,
];

/// `InformationRegister extends BasicRegister, DataHistorySupport, AdditionalIndexesContainer`.
pub const INFORMATION_REGISTER: ClassSchema = ClassSchema {
    class: MdClass::InformationRegister,
    parents: &[
        MdClass::BasicRegister,
        MdClass::DataHistorySupport,
        MdClass::AdditionalIndexesContainer,
    ],
    is_abstract: false,
    header: None,
    fields: INFORMATION_REGISTER_OWN_FIELDS,
    transient: &[],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(INFORMATION_REGISTER_XML_ORDER),
    edt_order: None,
};

// ---------------------------------------------------------------------------
// Owner wire revisions (`33`, `32`, `30`, `29`, `27`)
// ---------------------------------------------------------------------------

/// Current `InformationRegister` owner tuple: revision `33`, 39 slots.
pub const REV_33_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::GeneratedTypeId("Record"),
    SlotAccounting::GeneratedValueId("Record"),
    SlotAccounting::GeneratedTypeId("Manager"),
    SlotAccounting::GeneratedValueId("Manager"),
    SlotAccounting::GeneratedTypeId("Selection"),
    SlotAccounting::GeneratedValueId("Selection"),
    SlotAccounting::GeneratedTypeId("List"),
    SlotAccounting::GeneratedValueId("List"),
    SlotAccounting::GeneratedTypeId("RecordSet"),
    SlotAccounting::GeneratedValueId("RecordSet"),
    SlotAccounting::GeneratedTypeId("RecordKey"),
    SlotAccounting::GeneratedValueId("RecordKey"),
    SlotAccounting::GeneratedTypeId("RecordManager"),
    SlotAccounting::GeneratedValueId("RecordManager"),
    SlotAccounting::WrappedHeader,
    SlotAccounting::Field(F_DEFAULT_RECORD_FORM),
    SlotAccounting::Field(F_DEFAULT_LIST_FORM),
    SlotAccounting::Field(F_PERIODICITY),
    SlotAccounting::Field(F_WRITE_MODE),
    SlotAccounting::Field(F_EDIT_TYPE),
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),
    SlotAccounting::Field(F_MAIN_FILTER_ON_PERIOD),
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_STANDARD_ATTRIBUTES),
    SlotAccounting::Field(F_AUXILIARY_RECORD_FORM),
    SlotAccounting::Field(F_AUXILIARY_LIST_FORM),
    SlotAccounting::Field(F_RECORD_PRESENTATION),
    SlotAccounting::Field(F_EXTENDED_RECORD_PRESENTATION),
    SlotAccounting::Field(F_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXTENDED_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXPLANATION),
    SlotAccounting::Field(F_ENABLE_TOTALS_SLICE_LAST),
    SlotAccounting::Field(F_ENABLE_TOTALS_SLICE_FIRST),
    SlotAccounting::Field(F_DATA_HISTORY),
    SlotAccounting::Field(F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE),
    SlotAccounting::Field(F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING),
];

/// Every known `InformationRegister` owner tuple revision (current + historical).
pub const OWNER_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "33",
        arity: 39,
        slots: REV_33_SLOTS,
    },
    RevisionSpec {
        revision_tag: "32",
        arity: 37,
        slots: REV_33_SLOTS.split_at(37).0,
    },
    RevisionSpec {
        revision_tag: "30",
        arity: 37,
        slots: REV_33_SLOTS.split_at(37).0,
    },
    RevisionSpec {
        revision_tag: "29",
        arity: 36,
        slots: REV_33_SLOTS.split_at(36).0,
    },
    RevisionSpec {
        revision_tag: "27",
        arity: 34,
        slots: REV_33_SLOTS.split_at(34).0,
    },
];

pub fn owner_revision(tag: &str, arity: usize) -> Option<&'static RevisionSpec> {
    OWNER_REVISIONS
        .iter()
        .find(|spec| spec.revision_tag == tag && spec.arity == arity)
}

pub fn is_known_owner_revision(tag: &str, arity: usize) -> bool {
    owner_revision(tag, arity).is_some()
}

/// Stored collections on an `InformationRegister` row `{1, <owner>, 6, ...}` (UUID-sorted).
pub const COLLECTIONS: &[DbCollectionSpec] = &[
    DbCollectionSpec {
        class_uuid: INFORMATION_REGISTER_RESOURCE_CLASS,
        xml_tag: "Resource",
        kind: DbCollectionKind::Attributes(ObjectKind::InformationRegisterResource),
    },
    DbCollectionSpec {
        class_uuid: INFORMATION_REGISTER_DIMENSION_CLASS,
        xml_tag: "Dimension",
        kind: DbCollectionKind::Attributes(ObjectKind::InformationRegisterDimension),
    },
    DbCollectionSpec {
        class_uuid: INFORMATION_REGISTER_FORM_CLASS,
        xml_tag: "Form",
        kind: DbCollectionKind::Forms(ObjectKind::InformationRegisterForm),
    },
    DbCollectionSpec {
        class_uuid: TEMPLATES_COLLECTION_CLASS,
        xml_tag: "Template",
        kind: DbCollectionKind::Templates,
    },
    DbCollectionSpec {
        class_uuid: INFORMATION_REGISTER_ATTRIBUTE_CLASS,
        xml_tag: "Attribute",
        kind: DbCollectionKind::Attributes(ObjectKind::InformationRegisterAttribute),
    },
    DbCollectionSpec {
        class_uuid: INFORMATION_REGISTER_COMMAND_CLASS,
        xml_tag: "Command",
        kind: DbCollectionKind::Commands {
            kind: ObjectKind::InformationRegisterCommand,
            owner_wrapper: false,
        },
    },
];

/// Designer XML `<ChildObjects>` emission order for `InformationRegister`.
pub const CHILD_XML_ORDER: &[&str] = &[
    "Resource",
    "Attribute",
    "Dimension",
    "Form",
    "Template",
    "Command",
];

/// Standard attribute wire markers for `InformationRegister`.
pub const STANDARD_ATTRIBUTES: &[(&str, i64)] = &[
    ("Active", -5),
    ("LineNumber", -4),
    ("Recorder", -3),
    ("Period", -2),
];

/// Generated types emitted in `<InternalInfo>` / `<producedTypes>` for `InformationRegister`.
pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Record",
        designer_type_prefix: "InformationRegisterRecord",
        edt_tag: "recordType",
    },
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "InformationRegisterManager",
        edt_tag: "managerType",
    },
    ProducedTypeSpec {
        category: "Selection",
        designer_type_prefix: "InformationRegisterSelection",
        edt_tag: "selectionType",
    },
    ProducedTypeSpec {
        category: "List",
        designer_type_prefix: "InformationRegisterList",
        edt_tag: "listType",
    },
    ProducedTypeSpec {
        category: "RecordSet",
        designer_type_prefix: "InformationRegisterRecordSet",
        edt_tag: "recordSetType",
    },
    ProducedTypeSpec {
        category: "RecordKey",
        designer_type_prefix: "InformationRegisterRecordKey",
        edt_tag: "recordKeyType",
    },
    ProducedTypeSpec {
        category: "RecordManager",
        designer_type_prefix: "InformationRegisterRecordManager",
        edt_tag: "recordManagerType",
    },
];

// ---------------------------------------------------------------------------
// Child ClassSchemas (`Resource`, `Attribute`, `Dimension`)
// ---------------------------------------------------------------------------

const IR_RESOURCE_OWN_FIELDS: &[FieldSpec] = &[
    FILL_FROM_FILLING_VALUE_FIELD,
    FILL_VALUE_FIELD,
    CHOICE_HISTORY_ON_INPUT_FIELD,
    INDEXING_FIELD,
    BINARY_DATA_STORAGE_LOCATION_USE_FIELD,
    STORAGE_LOCATION_REFERENCE,
];

const IR_ATTRIBUTE_OWN_FIELDS: &[FieldSpec] = &[
    FILL_FROM_FILLING_VALUE_FIELD,
    FILL_VALUE_FIELD,
    CHOICE_HISTORY_ON_INPUT_FIELD,
];

pub(crate) const MASTER_FIELD: FieldSpec = bool_field(
    F_MASTER,
    "25160ea0-0ab1-11d6-a3c7-0050bae0a776",
    "Master",
    "master",
    "false",
    "false",
);

const IR_DIMENSION_OWN_FIELDS: &[FieldSpec] = &[
    FILL_FROM_FILLING_VALUE_FIELD,
    FILL_VALUE_FIELD,
    CHOICE_HISTORY_ON_INPUT_FIELD,
    MASTER_FIELD,
    bool_field(
        F_MAIN_FILTER,
        "4125495d-294b-4cf7-85d3-0809d578fe07",
        "MainFilter",
        "mainFilter",
        "false",
        "false",
    ),
    enum_field(
        F_TYPE_REDUCTION_MODE,
        "3b10624f-1e3d-495d-8093-25225efc5313",
        &TYPE_REDUCTION_MODE_VALUES,
        "TypeReductionMode",
        "typeReductionMode",
        "TransformValues",
        "TransformValues",
    ),
];

const IR_RESOURCE_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_TYPE,
    F_PASSWORD_MODE,
    F_FORMAT,
    F_EDIT_FORMAT,
    F_TOOL_TIP,
    F_MARK_NEGATIVES,
    F_MASK,
    F_MULTI_LINE,
    F_EXTENDED_EDIT,
    F_MIN_VALUE,
    F_MAX_VALUE,
    F_FILL_FROM_FILLING_VALUE,
    F_FILL_VALUE,
    F_FILL_CHECKING,
    F_CHOICE_FOLDERS_AND_ITEMS,
    F_CHOICE_PARAMETER_LINKS,
    F_CHOICE_PARAMETERS,
    F_QUICK_CHOICE,
    F_CREATE_ON_INPUT,
    F_CHOICE_FORM,
    F_LINK_BY_TYPE,
    F_CHOICE_HISTORY_ON_INPUT,
    F_INDEXING,
    F_FEATURE_FULL_TEXT_SEARCH,
    F_DATA_HISTORY,
    F_BINARY_DATA_STORAGE_LOCATION_USE,
    F_BINARY_DATA_STORAGE_LOCATION_USE_FIELD,
];

// Only Resource has a measured non-nil reference in the last wrapper slot.
const IR_ATTRIBUTE_XML_ORDER: &[FieldId] = IR_RESOURCE_XML_ORDER.split_last().unwrap().1;

const IR_DIMENSION_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_TYPE,
    F_PASSWORD_MODE,
    F_FORMAT,
    F_EDIT_FORMAT,
    F_TOOL_TIP,
    F_MARK_NEGATIVES,
    F_MASK,
    F_MULTI_LINE,
    F_EXTENDED_EDIT,
    F_MIN_VALUE,
    F_MAX_VALUE,
    F_FILL_FROM_FILLING_VALUE,
    F_FILL_VALUE,
    F_FILL_CHECKING,
    F_CHOICE_FOLDERS_AND_ITEMS,
    F_CHOICE_PARAMETER_LINKS,
    F_CHOICE_PARAMETERS,
    F_QUICK_CHOICE,
    F_CREATE_ON_INPUT,
    F_CHOICE_FORM,
    F_LINK_BY_TYPE,
    F_CHOICE_HISTORY_ON_INPUT,
    F_MASTER,
    F_MAIN_FILTER,
    F_DENY_INCOMPLETE_VALUES,
    F_INDEXING,
    F_FEATURE_FULL_TEXT_SEARCH,
    F_DATA_HISTORY,
    F_TYPE_REDUCTION_MODE,
];

pub const INFORMATION_REGISTER_RESOURCE: ClassSchema = ClassSchema {
    class: MdClass::InformationRegisterResource,
    parents: &[MdClass::RegisterResource, MdClass::DataHistorySupport],
    is_abstract: false,
    header: None,
    fields: IR_RESOURCE_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(IR_RESOURCE_XML_ORDER),
    edt_order: None,
};

pub const INFORMATION_REGISTER_ATTRIBUTE: ClassSchema = ClassSchema {
    class: MdClass::InformationRegisterAttribute,
    parents: &[MdClass::RegisterAttribute, MdClass::DataHistorySupport],
    is_abstract: false,
    header: None,
    fields: IR_ATTRIBUTE_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(IR_ATTRIBUTE_XML_ORDER),
    edt_order: None,
};

pub const INFORMATION_REGISTER_DIMENSION: ClassSchema = ClassSchema {
    class: MdClass::InformationRegisterDimension,
    parents: &[MdClass::RegisterDimension, MdClass::DataHistorySupport],
    is_abstract: false,
    header: None,
    fields: IR_DIMENSION_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(IR_DIMENSION_XML_ORDER),
    edt_order: None,
};

// ---------------------------------------------------------------------------
// Child wrapper revisions (modern 8.3.25+ and historical)
// ---------------------------------------------------------------------------

const IR_RESOURCE_MODERN_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::AttributeBody,
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_FEATURE_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_DATA_HISTORY),
    SlotAccounting::Field(F_BINARY_DATA_STORAGE_LOCATION_USE),
    SlotAccounting::Field(F_BINARY_DATA_STORAGE_LOCATION_USE_FIELD),
];

const IR_PLAIN_MODERN_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::AttributeBody,
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_FEATURE_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_DATA_HISTORY),
    SlotAccounting::Field(F_BINARY_DATA_STORAGE_LOCATION_USE),
    SlotAccounting::ConstDefault("{1,00000000-0000-0000-0000-000000000000}"),
];

const IR_PLAIN_LEGACY_5_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::AttributeBody,
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_FEATURE_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_DATA_HISTORY),
];

const IR_PLAIN_LEGACY_4_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::AttributeBody,
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_FEATURE_FULL_TEXT_SEARCH),
];

/// `InformationRegisterResource` wrapper revisions: `8` (modern, 7 slots),
/// `7`/`6` (legacy, 5 slots), `5` (historical, 4 slots; omitted `DataHistory` = `Use`).
pub const RESOURCE_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "8",
        arity: 7,
        slots: IR_RESOURCE_MODERN_SLOTS,
    },
    RevisionSpec {
        revision_tag: "7",
        arity: 5,
        slots: IR_PLAIN_LEGACY_5_SLOTS,
    },
    RevisionSpec {
        revision_tag: "6",
        arity: 5,
        slots: IR_PLAIN_LEGACY_5_SLOTS,
    },
    RevisionSpec {
        revision_tag: "5",
        arity: 4,
        slots: IR_PLAIN_LEGACY_4_SLOTS,
    },
];

/// `InformationRegisterAttribute` wrapper revisions: `5` (modern, 7 slots),
/// `4`/`3` (legacy, 5 slots), `2` (historical, 4 slots; omitted `DataHistory` = `Use`).
pub const ATTRIBUTE_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "5",
        arity: 7,
        slots: IR_PLAIN_MODERN_SLOTS,
    },
    RevisionSpec {
        revision_tag: "4",
        arity: 5,
        slots: IR_PLAIN_LEGACY_5_SLOTS,
    },
    RevisionSpec {
        revision_tag: "3",
        arity: 5,
        slots: IR_PLAIN_LEGACY_5_SLOTS,
    },
    RevisionSpec {
        revision_tag: "2",
        arity: 4,
        slots: IR_PLAIN_LEGACY_4_SLOTS,
    },
];

const IR_DIM_REV_10_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::AttributeBody,
    SlotAccounting::Field(F_MASTER),
    SlotAccounting::Field(F_DENY_INCOMPLETE_VALUES),
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_MAIN_FILTER),
    SlotAccounting::Field(F_FEATURE_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_DATA_HISTORY),
    SlotAccounting::Field(F_TYPE_REDUCTION_MODE),
];

/// `InformationRegisterDimension` wrapper revisions: `10` (modern, 9 slots),
/// `9` (legacy, 8 slots; omitted `TypeReductionMode` = `TransformValues`),
/// `6` (historical, 7 slots; omitted `DataHistory` = `Use`, `TypeReductionMode` = `TransformValues`).
pub const DIMENSION_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "10",
        arity: 9,
        slots: IR_DIM_REV_10_SLOTS,
    },
    RevisionSpec {
        revision_tag: "9",
        arity: 8,
        slots: IR_DIM_REV_10_SLOTS.split_at(8).0,
    },
    RevisionSpec {
        revision_tag: "6",
        arity: 7,
        slots: IR_DIM_REV_10_SLOTS.split_at(7).0,
    },
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::InformationRegister,
    base_profile: ProfileId::V8_3_27,
    revision: OWNER_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const RESOURCE_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::InformationRegisterResource,
    base_profile: ProfileId::V8_3_27,
    revision: RESOURCE_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const ATTRIBUTE_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::InformationRegisterAttribute,
    base_profile: ProfileId::V8_3_27,
    revision: ATTRIBUTE_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DIMENSION_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::InformationRegisterDimension,
    base_profile: ProfileId::V8_3_27,
    revision: DIMENSION_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
