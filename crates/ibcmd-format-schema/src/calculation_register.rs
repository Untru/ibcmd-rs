//! Declarative `ClassSchema` and versioned wire layout for `CalculationRegister`,
//! its child classes (`CalculationRegisterResource`,
//! `CalculationRegisterAttribute`, `CalculationRegisterDimension`), and nested
//! `Recalculation` -> `RecalculationDimension`.
//!
//! EDT class hierarchy (`MdClass.xcore`):
//! - `CalculationRegister extends BasicRegister, AdditionalIndexesContainer`
//! - `CalculationRegisterResource extends RegisterResource`
//! - `CalculationRegisterAttribute extends RegisterAttribute`
//! - `CalculationRegisterDimension extends RegisterDimension`
//! - `Recalculation extends MdObject`
//! - `RecalculationDimension extends MdObject`

use crate::basic_db_object::{
    CHOICE_HISTORY_ON_INPUT_FIELD, DATA_LOCK_CONTROL_MODE_FIELD, DbCollectionKind,
    DbCollectionSpec, F_AUXILIARY_LIST_FORM, F_CHOICE_HISTORY_ON_INPUT, F_DATA_LOCK_CONTROL_MODE,
    F_DEFAULT_LIST_FORM, F_EXPLANATION, F_EXTENDED_LIST_PRESENTATION, F_FULL_TEXT_SEARCH,
    F_INCLUDE_HELP_IN_CONTENTS, F_LIST_PRESENTATION, F_STANDARD_ATTRIBUTES,
    F_USE_STANDARD_COMMANDS, TEMPLATES_COLLECTION_CLASS, bool_field, enum_field, ref_field,
    ref_list_field,
};
use crate::basic_feature::{
    F_CHOICE_FOLDERS_AND_ITEMS, F_CHOICE_FORM, F_CHOICE_PARAMETER_LINKS, F_CHOICE_PARAMETERS,
    F_CREATE_ON_INPUT, F_EDIT_FORMAT, F_EXTENDED_EDIT, F_FILL_CHECKING, F_FORMAT,
    F_FULL_TEXT_SEARCH as F_FEATURE_FULL_TEXT_SEARCH, F_INDEXING, F_LINK_BY_TYPE, F_MARK_NEGATIVES,
    F_MASK, F_MAX_VALUE, F_MIN_VALUE, F_MULTI_LINE, F_PASSWORD_MODE, F_QUICK_CHOICE, F_TOOL_TIP,
    F_TYPE,
};
use crate::basic_form::CALCULATION_REGISTER_FORM_CLASS;
use crate::basic_register::{F_BINARY_DATA_STORAGE_LOCATION_USE, F_DENY_INCOMPLETE_VALUES};
use crate::common_command::CALCULATION_REGISTER_COMMAND_CLASS;
use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
    TransientField,
};
use crate::{
    BaseObjectSchema, EnumEntry, FieldId, FieldSpec, ObjectKind, ProducedTypeSpec, ProfileDelta,
    ProfileId, RevisionSpec, SlotAccounting, ValueMap,
};

/// `CalculationRegister` metadata class UUID (`MdClass.xcore`).
pub const CALCULATION_REGISTER_CLASS: &str = "f2de87a8-64e5-45eb-a22d-b3aedab050e7";
/// `CalculationRegisterAttribute` collection class UUID.
pub const CALCULATION_REGISTER_ATTRIBUTE_CLASS: &str = "1b304502-2216-440b-960f-60decd04bb5d";
/// `Recalculation` collection class UUID.
pub const RECALCULATION_CLASS: &str = "274bf899-db0e-4df6-8ab5-67bf6371ec0b";
/// `RecalculationDimension` collection class UUID.
pub const RECALCULATION_DIMENSION_CLASS: &str = "3c456b74-4ea5-4b22-a957-e9fad9133b54";
/// `CalculationRegisterResource` collection class UUID.
pub const CALCULATION_REGISTER_RESOURCE_CLASS: &str = "702b33ad-843e-41aa-8064-112cd38cc92c";
/// `CalculationRegisterDimension` collection class UUID.
pub const CALCULATION_REGISTER_DIMENSION_CLASS: &str = "b12fc850-8210-43c8-ae05-89567e698fbb";

// ---------------------------------------------------------------------------
// CalculationRegister enumerations & fields
// ---------------------------------------------------------------------------

/// `CalculationRegisterPeriodicity` (`Year` 0, `Quarter` 1, `Month` 2, `Day` 3).
pub const PERIODICITY_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Year"),
        edt: Some("Year"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Quarter"),
        edt: Some("Quarter"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("Month"),
        edt: Some("Month"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("Day"),
        edt: Some("Day"),
    },
]);

pub const F_PERIODICITY: FieldId = FieldId("CalculationRegister.Periodicity");
pub const F_ACTION_PERIOD: FieldId = FieldId("CalculationRegister.ActionPeriod");
pub const F_BASE_PERIOD: FieldId = FieldId("CalculationRegister.BasePeriod");
pub const F_SCHEDULE: FieldId = FieldId("CalculationRegister.Schedule");
pub const F_SCHEDULE_VALUE: FieldId = FieldId("CalculationRegister.ScheduleValue");
pub const F_SCHEDULE_DATE: FieldId = FieldId("CalculationRegister.ScheduleDate");
pub const F_CHART_OF_CALCULATION_TYPES: FieldId =
    FieldId("CalculationRegister.ChartOfCalculationTypes");

// Child-specific fields
pub const F_BASE_DIMENSION: FieldId = FieldId("CalculationRegisterDimension.BaseDimension");
pub const F_SCHEDULE_LINK: FieldId = FieldId("CalculationRegisterChild.ScheduleLink");

// RecalculationDimension fields
pub const F_REGISTER_DIMENSION: FieldId = FieldId("RecalculationDimension.RegisterDimension");
pub const F_LEADING_REGISTER_DATA: FieldId = FieldId("RecalculationDimension.LeadingRegisterData");

const CALCULATION_REGISTER_OWN_FIELDS: &[FieldSpec] = &[
    enum_field(
        F_PERIODICITY,
        "a49c7a4a-8cb5-4f8b-a034-4e8f257ada40",
        &PERIODICITY_VALUES,
        "Periodicity",
        "periodicity",
        "Month",
        "Month",
    ),
    bool_field(
        F_ACTION_PERIOD,
        "cab8b8ca-b4ad-476e-aaaf-097b3426002e",
        "ActionPeriod",
        "actionPeriod",
        "false",
        "false",
    ),
    bool_field(
        F_BASE_PERIOD,
        "3d2ad396-87e5-4c1a-a3c1-66d613ff19af",
        "BasePeriod",
        "basePeriod",
        "false",
        "false",
    ),
    ref_field(
        F_SCHEDULE,
        "d35dfaf3-843a-4745-b0fe-d47d325573a8",
        Some("InformationRegister"),
        "Schedule",
        "schedule",
    ),
    ref_field(
        F_SCHEDULE_VALUE,
        "942f4471-e1cd-4bcf-8206-ff65bd4737cb",
        None,
        "ScheduleValue",
        "scheduleValue",
    ),
    ref_field(
        F_SCHEDULE_DATE,
        "c2cf06ca-3429-48c0-a02d-0df4330f6e1e",
        None,
        "ScheduleDate",
        "scheduleDate",
    ),
    ref_field(
        F_CHART_OF_CALCULATION_TYPES,
        "c62fbafa-5e5d-47e7-a2a4-a90eb55bcdfd",
        Some("ChartOfCalculationTypes"),
        "ChartOfCalculationTypes",
        "chartOfCalculationTypes",
    ),
];

/// Exact Designer XML `<Properties>` emission order for `CalculationRegister`.
const CALCULATION_REGISTER_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_USE_STANDARD_COMMANDS,
    F_DEFAULT_LIST_FORM,
    F_AUXILIARY_LIST_FORM,
    F_PERIODICITY,
    F_ACTION_PERIOD,
    F_BASE_PERIOD,
    F_SCHEDULE,
    F_SCHEDULE_VALUE,
    F_SCHEDULE_DATE,
    F_CHART_OF_CALCULATION_TYPES,
    F_INCLUDE_HELP_IN_CONTENTS,
    F_STANDARD_ATTRIBUTES,
    F_DATA_LOCK_CONTROL_MODE,
    F_FULL_TEXT_SEARCH,
    F_LIST_PRESENTATION,
    F_EXTENDED_LIST_PRESENTATION,
    F_EXPLANATION,
];

/// `CalculationRegister extends BasicRegister, AdditionalIndexesContainer`.
pub const CALCULATION_REGISTER: ClassSchema = ClassSchema {
    class: MdClass::CalculationRegister,
    parents: &[MdClass::BasicRegister, MdClass::AdditionalIndexesContainer],
    is_abstract: false,
    header: None,
    fields: CALCULATION_REGISTER_OWN_FIELDS,
    transient: &[],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(CALCULATION_REGISTER_XML_ORDER),
    edt_order: None,
};

// ---------------------------------------------------------------------------
// Owner wire revisions (`21`)
// ---------------------------------------------------------------------------

pub const REV_21_SLOTS: &[SlotAccounting] = &[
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
    SlotAccounting::GeneratedTypeId("Recalcs"),
    SlotAccounting::GeneratedValueId("Recalcs"),
    SlotAccounting::WrappedHeader,
    SlotAccounting::Field(F_PERIODICITY),
    SlotAccounting::Field(F_ACTION_PERIOD),
    SlotAccounting::Field(F_BASE_PERIOD),
    SlotAccounting::Field(F_SCHEDULE),
    SlotAccounting::Field(F_SCHEDULE_VALUE),
    SlotAccounting::Field(F_SCHEDULE_DATE),
    SlotAccounting::Field(F_CHART_OF_CALCULATION_TYPES),
    SlotAccounting::Field(F_DEFAULT_LIST_FORM),
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_STANDARD_ATTRIBUTES),
    SlotAccounting::Field(F_AUXILIARY_LIST_FORM),
    SlotAccounting::Field(F_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXTENDED_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXPLANATION),
];

pub const OWNER_REVISIONS: &[RevisionSpec] = &[RevisionSpec {
    revision_tag: "21",
    arity: 33,
    slots: REV_21_SLOTS,
}];

pub fn owner_revision(tag: &str, arity: usize) -> Option<&'static RevisionSpec> {
    OWNER_REVISIONS
        .iter()
        .find(|spec| spec.revision_tag == tag && spec.arity == arity)
}

pub fn is_known_owner_revision(tag: &str, arity: usize) -> bool {
    owner_revision(tag, arity).is_some()
}

/// Stored collections on a `CalculationRegister` row `{1, <owner>, 7, ...}` (UUID-sorted).
pub const COLLECTIONS: &[DbCollectionSpec] = &[
    DbCollectionSpec {
        class_uuid: CALCULATION_REGISTER_ATTRIBUTE_CLASS,
        xml_tag: "Attribute",
        kind: DbCollectionKind::Attributes(ObjectKind::CalculationRegisterAttribute),
    },
    DbCollectionSpec {
        class_uuid: RECALCULATION_CLASS,
        xml_tag: "Recalculation",
        kind: DbCollectionKind::OwnedRefs {
            kind: ObjectKind::Recalculation,
            xml_tag: "Recalculation",
        },
    },
    DbCollectionSpec {
        class_uuid: TEMPLATES_COLLECTION_CLASS,
        xml_tag: "Template",
        kind: DbCollectionKind::Templates,
    },
    DbCollectionSpec {
        class_uuid: CALCULATION_REGISTER_RESOURCE_CLASS,
        xml_tag: "Resource",
        kind: DbCollectionKind::Attributes(ObjectKind::CalculationRegisterResource),
    },
    DbCollectionSpec {
        class_uuid: CALCULATION_REGISTER_FORM_CLASS,
        xml_tag: "Form",
        kind: DbCollectionKind::Forms(ObjectKind::CalculationRegisterForm),
    },
    DbCollectionSpec {
        class_uuid: CALCULATION_REGISTER_COMMAND_CLASS,
        xml_tag: "Command",
        kind: DbCollectionKind::Commands {
            kind: ObjectKind::CalculationRegisterCommand,
            owner_wrapper: false,
        },
    },
    DbCollectionSpec {
        class_uuid: CALCULATION_REGISTER_DIMENSION_CLASS,
        xml_tag: "Dimension",
        kind: DbCollectionKind::Attributes(ObjectKind::CalculationRegisterDimension),
    },
];

pub const CHILD_XML_ORDER: &[&str] = &[
    "Resource",
    "Attribute",
    "Dimension",
    "Recalculation",
    "Form",
    "Template",
    "Command",
];

pub const STANDARD_ATTRIBUTES: &[(&str, i64)] = &[
    ("RegistrationPeriod", -13),
    ("ReversingEntry", -11),
    ("Active", -10),
    ("EndOfBasePeriod", -9),
    ("BegOfBasePeriod", -8),
    ("EndOfActionPeriod", -7),
    ("BegOfActionPeriod", -6),
    ("ActionPeriod", -5),
    ("CalculationType", -4),
    ("LineNumber", -3),
    ("Recorder", -2),
];

pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Record",
        designer_type_prefix: "CalculationRegisterRecord",
        edt_tag: "recordType",
    },
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "CalculationRegisterManager",
        edt_tag: "managerType",
    },
    ProducedTypeSpec {
        category: "Selection",
        designer_type_prefix: "CalculationRegisterSelection",
        edt_tag: "selectionType",
    },
    ProducedTypeSpec {
        category: "List",
        designer_type_prefix: "CalculationRegisterList",
        edt_tag: "listType",
    },
    ProducedTypeSpec {
        category: "RecordSet",
        designer_type_prefix: "CalculationRegisterRecordSet",
        edt_tag: "recordSetType",
    },
    ProducedTypeSpec {
        category: "RecordKey",
        designer_type_prefix: "CalculationRegisterRecordKey",
        edt_tag: "recordKeyType",
    },
    ProducedTypeSpec {
        category: "Recalcs",
        designer_type_prefix: "RecalculationsManager",
        edt_tag: "recalcsType",
    },
];

// ---------------------------------------------------------------------------
// Child ClassSchemas (`Resource`, `Attribute`, `Dimension`)
// ---------------------------------------------------------------------------

const SCHEDULE_LINK_FIELD: FieldSpec = ref_field(
    F_SCHEDULE_LINK,
    "66a5007c-20ab-414d-8b80-85633984c81c",
    None,
    "ScheduleLink",
    "scheduleLink",
);

const CALC_RESOURCE_OWN_FIELDS: &[FieldSpec] = &[CHOICE_HISTORY_ON_INPUT_FIELD];

const CALC_ATTRIBUTE_OWN_FIELDS: &[FieldSpec] =
    &[CHOICE_HISTORY_ON_INPUT_FIELD, SCHEDULE_LINK_FIELD];

const CALC_DIMENSION_OWN_FIELDS: &[FieldSpec] = &[
    CHOICE_HISTORY_ON_INPUT_FIELD,
    bool_field(
        F_BASE_DIMENSION,
        "f644328f-a0f3-4e3f-bd12-f9a7ce004cb4",
        "BaseDimension",
        "baseDimension",
        "false",
        "false",
    ),
    SCHEDULE_LINK_FIELD,
];

const CALC_RESOURCE_XML_ORDER: &[FieldId] = &[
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
    F_FILL_CHECKING,
    F_CHOICE_FOLDERS_AND_ITEMS,
    F_CHOICE_PARAMETER_LINKS,
    F_CHOICE_PARAMETERS,
    F_QUICK_CHOICE,
    F_CREATE_ON_INPUT,
    F_CHOICE_FORM,
    F_LINK_BY_TYPE,
    F_CHOICE_HISTORY_ON_INPUT,
    F_FEATURE_FULL_TEXT_SEARCH,
];

const CALC_ATTRIBUTE_XML_ORDER: &[FieldId] = &[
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
    F_FILL_CHECKING,
    F_CHOICE_FOLDERS_AND_ITEMS,
    F_CHOICE_PARAMETER_LINKS,
    F_CHOICE_PARAMETERS,
    F_QUICK_CHOICE,
    F_CREATE_ON_INPUT,
    F_CHOICE_FORM,
    F_LINK_BY_TYPE,
    F_CHOICE_HISTORY_ON_INPUT,
    F_SCHEDULE_LINK,
    F_INDEXING,
    F_FEATURE_FULL_TEXT_SEARCH,
    F_BINARY_DATA_STORAGE_LOCATION_USE,
];

const CALC_DIMENSION_XML_ORDER: &[FieldId] = &[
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
    F_FILL_CHECKING,
    F_CHOICE_FOLDERS_AND_ITEMS,
    F_CHOICE_PARAMETER_LINKS,
    F_CHOICE_PARAMETERS,
    F_QUICK_CHOICE,
    F_CREATE_ON_INPUT,
    F_CHOICE_FORM,
    F_LINK_BY_TYPE,
    F_CHOICE_HISTORY_ON_INPUT,
    F_DENY_INCOMPLETE_VALUES,
    F_BASE_DIMENSION,
    F_SCHEDULE_LINK,
    F_INDEXING,
    F_FEATURE_FULL_TEXT_SEARCH,
];

pub const CALCULATION_REGISTER_RESOURCE: ClassSchema = ClassSchema {
    class: MdClass::CalculationRegisterResource,
    parents: &[MdClass::RegisterResource],
    is_abstract: false,
    header: None,
    fields: CALC_RESOURCE_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(CALC_RESOURCE_XML_ORDER),
    edt_order: None,
};

pub const CALCULATION_REGISTER_ATTRIBUTE: ClassSchema = ClassSchema {
    class: MdClass::CalculationRegisterAttribute,
    parents: &[MdClass::RegisterAttribute],
    is_abstract: false,
    header: None,
    fields: CALC_ATTRIBUTE_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(CALC_ATTRIBUTE_XML_ORDER),
    edt_order: None,
};

pub const CALCULATION_REGISTER_DIMENSION: ClassSchema = ClassSchema {
    class: MdClass::CalculationRegisterDimension,
    parents: &[MdClass::RegisterDimension],
    is_abstract: false,
    header: None,
    fields: CALC_DIMENSION_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(CALC_DIMENSION_XML_ORDER),
    edt_order: None,
};

// Child wrapper revisions
const CALC_RES_REV_4_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_FEATURE_FULL_TEXT_SEARCH),
];

pub const RESOURCE_REVISIONS: &[RevisionSpec] = &[RevisionSpec {
    revision_tag: "4",
    arity: 3,
    slots: CALC_RES_REV_4_SLOTS,
}];

const CALC_ATTR_REV_3_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_SCHEDULE_LINK),
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_FEATURE_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_BINARY_DATA_STORAGE_LOCATION_USE),
    SlotAccounting::ConstDefault("{1,00000000-0000-0000-0000-000000000000}"),
];

const CALC_ATTR_REV_2_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_SCHEDULE_LINK),
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_FEATURE_FULL_TEXT_SEARCH),
];

pub const ATTRIBUTE_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "3",
        arity: 7,
        slots: CALC_ATTR_REV_3_SLOTS,
    },
    RevisionSpec {
        revision_tag: "2",
        arity: 5,
        slots: CALC_ATTR_REV_2_SLOTS,
    },
];

const CALC_DIM_REV_5_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_DENY_INCOMPLETE_VALUES),
    SlotAccounting::Field(F_BASE_DIMENSION),
    SlotAccounting::Field(F_SCHEDULE_LINK),
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_FEATURE_FULL_TEXT_SEARCH),
];

pub const DIMENSION_REVISIONS: &[RevisionSpec] = &[RevisionSpec {
    revision_tag: "5",
    arity: 7,
    slots: CALC_DIM_REV_5_SLOTS,
}];

// ---------------------------------------------------------------------------
// `Recalculation` and `RecalculationDimension`
// ---------------------------------------------------------------------------

const RECALCULATION_OWN_FIELDS: &[FieldSpec] = &[DATA_LOCK_CONTROL_MODE_FIELD];

const RECALCULATION_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_DATA_LOCK_CONTROL_MODE,
];

pub const RECALCULATION_PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Record",
        designer_type_prefix: "RecalculationRecord",
        edt_tag: "recordType",
    },
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "RecalculationManager",
        edt_tag: "managerType",
    },
    ProducedTypeSpec {
        category: "RecordSet",
        designer_type_prefix: "RecalculationRecordSet",
        edt_tag: "recordSetType",
    },
];

pub const RECALCULATION: ClassSchema = ClassSchema {
    class: MdClass::Recalculation,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: RECALCULATION_OWN_FIELDS,
    transient: &[TransientField {
        id: FieldId("Recalculation.RecordSetModule"),
        property_id: Some("9f36fd70-4bf4-47f6-b235-935f73aab43f"),
        edt_tag: "recordSetModule",
        xml_tag: Some("RecordSetModule"),
    }],
    produced_types: RECALCULATION_PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(RECALCULATION_XML_ORDER),
    edt_order: None,
};

pub const RECALCULATION_REV_4_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::GeneratedTypeId("Record"),
    SlotAccounting::GeneratedValueId("Record"),
    SlotAccounting::GeneratedTypeId("Manager"),
    SlotAccounting::GeneratedValueId("Manager"),
    SlotAccounting::GeneratedTypeId("RecordSet"),
    SlotAccounting::GeneratedValueId("RecordSet"),
    SlotAccounting::WrappedHeader,
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),
];

/// `Recalculation` owner revisions: `4` (9 slots) and historical `3` (8 slots,
/// omits `DataLockControlMode` -> `Automatic`).
pub const RECALCULATION_OWNER_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "4",
        arity: 9,
        slots: RECALCULATION_REV_4_SLOTS,
    },
    RevisionSpec {
        revision_tag: "3",
        arity: 8,
        slots: RECALCULATION_REV_4_SLOTS.split_at(8).0,
    },
];

pub const RECALCULATION_COLLECTIONS: &[DbCollectionSpec] = &[DbCollectionSpec {
    class_uuid: RECALCULATION_DIMENSION_CLASS,
    xml_tag: "Dimension",
    kind: DbCollectionKind::SimpleInline(ObjectKind::RecalculationDimension),
}];

pub const RECALCULATION_CHILD_XML_ORDER: &[&str] = &["Dimension"];

const RECALCULATION_DIM_OWN_FIELDS: &[FieldSpec] = &[
    ref_field(
        F_REGISTER_DIMENSION,
        "b0be9e71-8a25-4390-9a27-a8fd312f89be",
        None,
        "RegisterDimension",
        "registerDimension",
    ),
    ref_list_field(
        F_LEADING_REGISTER_DATA,
        "eabc7d68-dae9-4ea8-8297-570c818cd862",
        None,
        "LeadingRegisterData",
        "leadingRegisterData",
    ),
];

const RECALCULATION_DIM_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_REGISTER_DIMENSION,
    F_LEADING_REGISTER_DATA,
];

pub const RECALCULATION_DIMENSION: ClassSchema = ClassSchema {
    class: MdClass::RecalculationDimension,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: RECALCULATION_DIM_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(RECALCULATION_DIM_XML_ORDER),
    edt_order: None,
};

pub const RECALCULATION_DIM_REV_1_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_REGISTER_DIMENSION),
    SlotAccounting::Field(F_LEADING_REGISTER_DATA),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::CalculationRegister,
    base_profile: ProfileId::V8_3_27,
    revision: OWNER_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const RESOURCE_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::CalculationRegisterResource,
    base_profile: ProfileId::V8_3_27,
    revision: RESOURCE_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const ATTRIBUTE_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::CalculationRegisterAttribute,
    base_profile: ProfileId::V8_3_27,
    revision: ATTRIBUTE_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DIMENSION_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::CalculationRegisterDimension,
    base_profile: ProfileId::V8_3_27,
    revision: DIMENSION_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const RECALCULATION_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Recalculation,
    base_profile: ProfileId::V8_3_27,
    revision: RECALCULATION_OWNER_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const RECALCULATION_DIMENSION_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::RecalculationDimension,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "1",
        arity: 4,
        slots: RECALCULATION_DIM_REV_1_SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
