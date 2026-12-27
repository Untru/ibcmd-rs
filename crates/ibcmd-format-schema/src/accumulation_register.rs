//! Declarative `ClassSchema` and versioned wire layout for `AccumulationRegister`
//! and its child classes (`AccumulationRegisterResource`,
//! `AccumulationRegisterAttribute`, `AccumulationRegisterDimension`).
//!
//! EDT class hierarchy (`MdClass.xcore`):
//! - `AccumulationRegister extends BasicRegister, AdditionalIndexesContainer`
//! - `AccumulationRegisterResource extends RegisterResource`
//! - `AccumulationRegisterAttribute extends RegisterAttribute`
//! - `AccumulationRegisterDimension extends RegisterDimension`

use crate::basic_db_object::{
    CHOICE_HISTORY_ON_INPUT_FIELD, DbCollectionKind, DbCollectionSpec, F_AUXILIARY_LIST_FORM,
    F_CHOICE_HISTORY_ON_INPUT, F_DATA_LOCK_CONTROL_MODE, F_DEFAULT_LIST_FORM, F_EXPLANATION,
    F_EXTENDED_LIST_PRESENTATION, F_FULL_TEXT_SEARCH, F_INCLUDE_HELP_IN_CONTENTS,
    F_LIST_PRESENTATION, F_STANDARD_ATTRIBUTES, F_USE_STANDARD_COMMANDS,
    TEMPLATES_COLLECTION_CLASS, bool_field, enum_field,
};
use crate::basic_feature::{
    F_CHOICE_FOLDERS_AND_ITEMS, F_CHOICE_FORM, F_CHOICE_PARAMETER_LINKS, F_CHOICE_PARAMETERS,
    F_CREATE_ON_INPUT, F_EDIT_FORMAT, F_EXTENDED_EDIT, F_FILL_CHECKING, F_FORMAT,
    F_FULL_TEXT_SEARCH as F_FEATURE_FULL_TEXT_SEARCH, F_INDEXING, F_LINK_BY_TYPE, F_MARK_NEGATIVES,
    F_MASK, F_MAX_VALUE, F_MIN_VALUE, F_MULTI_LINE, F_PASSWORD_MODE, F_QUICK_CHOICE, F_TOOL_TIP,
    F_TYPE,
};
use crate::basic_form::ACCUMULATION_REGISTER_FORM_CLASS;
use crate::basic_register::{
    ENABLE_TOTALS_SPLITTING_FIELD, F_BINARY_DATA_STORAGE_LOCATION_USE, F_DENY_INCOMPLETE_VALUES,
    F_ENABLE_TOTALS_SPLITTING,
};
use crate::common_command::ACCUMULATION_REGISTER_COMMAND_CLASS;
use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
    TransientField,
};
use crate::{
    BaseObjectSchema, EnumEntry, FieldId, FieldSpec, ObjectKind, ProducedTypeSpec, ProfileDelta,
    ProfileId, RevisionSpec, SlotAccounting, ValueMap,
};

/// `AccumulationRegister` metadata class UUID (`MdClass.xcore`).
pub const ACCUMULATION_REGISTER_CLASS: &str = "b64d9a40-1642-11d6-a3c7-0050bae0a776";
/// `AccumulationRegisterResource` collection class UUID.
pub const ACCUMULATION_REGISTER_RESOURCE_CLASS: &str = "b64d9a41-1642-11d6-a3c7-0050bae0a776";
/// `AccumulationRegisterAttribute` collection class UUID.
pub const ACCUMULATION_REGISTER_ATTRIBUTE_CLASS: &str = "b64d9a42-1642-11d6-a3c7-0050bae0a776";
/// `AccumulationRegisterDimension` collection class UUID.
pub const ACCUMULATION_REGISTER_DIMENSION_CLASS: &str = "b64d9a43-1642-11d6-a3c7-0050bae0a776";

// ---------------------------------------------------------------------------
// AccumulationRegister enumerations & fields
// ---------------------------------------------------------------------------

/// `AccumulationRegisterType` (`Balance` 0, `Turnovers` 1).
pub const REGISTER_TYPE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Balance"),
        edt: Some("Balance"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Turnovers"),
        edt: Some("Turnovers"),
    },
]);

pub const F_REGISTER_TYPE: FieldId = FieldId("AccumulationRegister.RegisterType");
pub const F_USE_IN_TOTALS: FieldId = FieldId("AccumulationRegisterDimension.UseInTotals");

const ACCUMULATION_REGISTER_OWN_FIELDS: &[FieldSpec] = &[
    enum_field(
        F_REGISTER_TYPE,
        "bd533460-4001-11d6-a3c7-0050bae0a776",
        &REGISTER_TYPE_VALUES,
        "RegisterType",
        "registerType",
        "Balance",
        "Balance",
    ),
    ENABLE_TOTALS_SPLITTING_FIELD,
];

/// Exact Designer XML `<Properties>` emission order for `AccumulationRegister`.
const ACCUMULATION_REGISTER_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_USE_STANDARD_COMMANDS,
    F_DEFAULT_LIST_FORM,
    F_AUXILIARY_LIST_FORM,
    F_REGISTER_TYPE,
    F_INCLUDE_HELP_IN_CONTENTS,
    F_STANDARD_ATTRIBUTES,
    F_DATA_LOCK_CONTROL_MODE,
    F_FULL_TEXT_SEARCH,
    F_ENABLE_TOTALS_SPLITTING,
    F_LIST_PRESENTATION,
    F_EXTENDED_LIST_PRESENTATION,
    F_EXPLANATION,
];

/// `AccumulationRegister extends BasicRegister, AdditionalIndexesContainer`.
pub const ACCUMULATION_REGISTER: ClassSchema = ClassSchema {
    class: MdClass::AccumulationRegister,
    parents: &[MdClass::BasicRegister, MdClass::AdditionalIndexesContainer],
    is_abstract: false,
    header: None,
    fields: ACCUMULATION_REGISTER_OWN_FIELDS,
    transient: &[TransientField {
        id: FieldId("AccumulationRegister.Aggregates"),
        property_id: Some("04e7c33a-87b9-429a-a8d7-49d2e7d7c298"),
        edt_tag: "aggregates",
        xml_tag: Some("Aggregates"),
    }],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(ACCUMULATION_REGISTER_XML_ORDER),
    edt_order: None,
};

// ---------------------------------------------------------------------------
// Owner wire revisions (`28`, `26`)
// ---------------------------------------------------------------------------

pub const REV_28_SLOTS: &[SlotAccounting] = &[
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
    SlotAccounting::WrappedHeader,
    SlotAccounting::Field(F_DEFAULT_LIST_FORM),
    SlotAccounting::Field(F_REGISTER_TYPE),
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_ENABLE_TOTALS_SPLITTING),
    SlotAccounting::Field(F_STANDARD_ATTRIBUTES),
    SlotAccounting::Field(F_AUXILIARY_LIST_FORM),
    SlotAccounting::Field(F_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXTENDED_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXPLANATION),
];

pub const OWNER_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "28",
        arity: 26,
        slots: REV_28_SLOTS,
    },
    RevisionSpec {
        revision_tag: "26",
        arity: 26,
        slots: REV_28_SLOTS,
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

/// Stored collections on an `AccumulationRegister` row `{1, <owner>, 6, ...}` (UUID-sorted).
pub const COLLECTIONS: &[DbCollectionSpec] = &[
    DbCollectionSpec {
        class_uuid: TEMPLATES_COLLECTION_CLASS,
        xml_tag: "Template",
        kind: DbCollectionKind::Templates,
    },
    DbCollectionSpec {
        class_uuid: ACCUMULATION_REGISTER_COMMAND_CLASS,
        xml_tag: "Command",
        kind: DbCollectionKind::Commands {
            kind: ObjectKind::AccumulationRegisterCommand,
            owner_wrapper: false,
        },
    },
    DbCollectionSpec {
        class_uuid: ACCUMULATION_REGISTER_RESOURCE_CLASS,
        xml_tag: "Resource",
        kind: DbCollectionKind::Attributes(ObjectKind::AccumulationRegisterResource),
    },
    DbCollectionSpec {
        class_uuid: ACCUMULATION_REGISTER_ATTRIBUTE_CLASS,
        xml_tag: "Attribute",
        kind: DbCollectionKind::Attributes(ObjectKind::AccumulationRegisterAttribute),
    },
    DbCollectionSpec {
        class_uuid: ACCUMULATION_REGISTER_DIMENSION_CLASS,
        xml_tag: "Dimension",
        kind: DbCollectionKind::Attributes(ObjectKind::AccumulationRegisterDimension),
    },
    DbCollectionSpec {
        class_uuid: ACCUMULATION_REGISTER_FORM_CLASS,
        xml_tag: "Form",
        kind: DbCollectionKind::Forms(ObjectKind::AccumulationRegisterForm),
    },
];

pub const CHILD_XML_ORDER: &[&str] = &[
    "Resource",
    "Attribute",
    "Dimension",
    "Form",
    "Template",
    "Command",
];

pub const STANDARD_ATTRIBUTES: &[(&str, i64)] = &[
    ("RecordType", -9),
    ("Active", -5),
    ("LineNumber", -4),
    ("Recorder", -3),
    ("Period", -2),
];

pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Record",
        designer_type_prefix: "AccumulationRegisterRecord",
        edt_tag: "recordType",
    },
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "AccumulationRegisterManager",
        edt_tag: "managerType",
    },
    ProducedTypeSpec {
        category: "Selection",
        designer_type_prefix: "AccumulationRegisterSelection",
        edt_tag: "selectionType",
    },
    ProducedTypeSpec {
        category: "List",
        designer_type_prefix: "AccumulationRegisterList",
        edt_tag: "listType",
    },
    ProducedTypeSpec {
        category: "RecordSet",
        designer_type_prefix: "AccumulationRegisterRecordSet",
        edt_tag: "recordSetType",
    },
    ProducedTypeSpec {
        category: "RecordKey",
        designer_type_prefix: "AccumulationRegisterRecordKey",
        edt_tag: "recordKeyType",
    },
];

// ---------------------------------------------------------------------------
// Child ClassSchemas (`Resource`, `Attribute`, `Dimension`)
// ---------------------------------------------------------------------------

const CHOICE_HISTORY_ONLY: &[FieldSpec] = &[CHOICE_HISTORY_ON_INPUT_FIELD];

const ACCUM_DIMENSION_OWN_FIELDS: &[FieldSpec] = &[
    CHOICE_HISTORY_ON_INPUT_FIELD,
    bool_field(
        F_USE_IN_TOTALS,
        "3af11bfd-c4f3-43b9-9ef1-6f4c1310e6dd",
        "UseInTotals",
        "useInTotals",
        "true",
        "true",
    ),
];

const ACCUM_RESOURCE_XML_ORDER: &[FieldId] = &[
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

const ACCUM_ATTRIBUTE_XML_ORDER: &[FieldId] = &[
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
    F_INDEXING,
    F_FEATURE_FULL_TEXT_SEARCH,
    F_BINARY_DATA_STORAGE_LOCATION_USE,
];

const ACCUM_DIMENSION_XML_ORDER: &[FieldId] = &[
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
    F_INDEXING,
    F_FEATURE_FULL_TEXT_SEARCH,
    F_USE_IN_TOTALS,
];

pub const ACCUMULATION_REGISTER_RESOURCE: ClassSchema = ClassSchema {
    class: MdClass::AccumulationRegisterResource,
    parents: &[MdClass::RegisterResource],
    is_abstract: false,
    header: None,
    fields: CHOICE_HISTORY_ONLY,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(ACCUM_RESOURCE_XML_ORDER),
    edt_order: None,
};

pub const ACCUMULATION_REGISTER_ATTRIBUTE: ClassSchema = ClassSchema {
    class: MdClass::AccumulationRegisterAttribute,
    parents: &[MdClass::RegisterAttribute],
    is_abstract: false,
    header: None,
    fields: CHOICE_HISTORY_ONLY,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(ACCUM_ATTRIBUTE_XML_ORDER),
    edt_order: None,
};

pub const ACCUMULATION_REGISTER_DIMENSION: ClassSchema = ClassSchema {
    class: MdClass::AccumulationRegisterDimension,
    parents: &[MdClass::RegisterDimension],
    is_abstract: false,
    header: None,
    fields: ACCUM_DIMENSION_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(ACCUM_DIMENSION_XML_ORDER),
    edt_order: None,
};

// ---------------------------------------------------------------------------
// Child wrapper revisions
// ---------------------------------------------------------------------------

const ACCUM_RESOURCE_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_FEATURE_FULL_TEXT_SEARCH),
];

// Both resource wrappers store FullTextSearch in the same slot. Keep the
// current writer revision first and admit the stored revision without retagging.
pub const RESOURCE_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "5",
        arity: ACCUM_RESOURCE_SLOTS.len(),
        slots: ACCUM_RESOURCE_SLOTS,
    },
    RevisionSpec {
        revision_tag: "4",
        arity: ACCUM_RESOURCE_SLOTS.len(),
        slots: ACCUM_RESOURCE_SLOTS,
    },
];

const ACCUM_ATTR_REV_4_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_FEATURE_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_BINARY_DATA_STORAGE_LOCATION_USE),
    SlotAccounting::ConstDefault("{1,00000000-0000-0000-0000-000000000000}"),
];

const ACCUM_ATTR_REV_3_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_FEATURE_FULL_TEXT_SEARCH),
];

pub const ATTRIBUTE_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "4",
        arity: 6,
        slots: ACCUM_ATTR_REV_4_SLOTS,
    },
    RevisionSpec {
        revision_tag: "3",
        arity: 4,
        slots: ACCUM_ATTR_REV_3_SLOTS,
    },
    RevisionSpec {
        revision_tag: "2",
        arity: ACCUM_ATTR_REV_3_SLOTS.len(),
        slots: ACCUM_ATTR_REV_3_SLOTS,
    },
];

const ACCUM_DIM_REV_8_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_DENY_INCOMPLETE_VALUES),
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_FEATURE_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_USE_IN_TOTALS),
];

/// Only the measured revision 6 tuple is interchangeable with revision 8.
/// In particular a stored final zero still exported UseInTotals=true on 8.3.27.
pub fn measured_dimension_flag(revision: &str, field: FieldId) -> Option<&'static str> {
    if revision != "6" {
        return None;
    }
    match field {
        F_DENY_INCOMPLETE_VALUES | F_INDEXING => Some("0"),
        F_FEATURE_FULL_TEXT_SEARCH | F_USE_IN_TOTALS => Some("1"),
        _ => None,
    }
}

pub const DIMENSION_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "8",
        arity: 6,
        slots: ACCUM_DIM_REV_8_SLOTS,
    },
    RevisionSpec {
        revision_tag: "6",
        arity: ACCUM_DIM_REV_8_SLOTS.len(),
        slots: ACCUM_DIM_REV_8_SLOTS,
    },
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::AccumulationRegister,
    base_profile: ProfileId::V8_3_27,
    revision: OWNER_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const RESOURCE_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::AccumulationRegisterResource,
    base_profile: ProfileId::V8_3_27,
    revision: RESOURCE_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const ATTRIBUTE_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::AccumulationRegisterAttribute,
    base_profile: ProfileId::V8_3_27,
    revision: ATTRIBUTE_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DIMENSION_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::AccumulationRegisterDimension,
    base_profile: ProfileId::V8_3_27,
    revision: DIMENSION_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
