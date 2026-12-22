//! Declarative format schema for `ExchangePlan` (`MdClass.xcore`).
//!
//! `class ExchangePlan extends BasicDbObject, CatalogOwner, SupportFilterCriterion,
//!  DataHistorySupport, AdditionalIndexesContainer`

use crate::basic_db_object::{
    AUXILIARY_CHOICE_FORM_FIELD, AUXILIARY_LIST_FORM_FIELD, AUXILIARY_OBJECT_FORM_FIELD,
    CHOICE_HISTORY_ON_INPUT_FIELD, CHOICE_MODE_FIELD, CODE_ALLOWED_LENGTH_FIELD,
    DEFAULT_CHOICE_FORM_FIELD, DEFAULT_LIST_FORM_FIELD, DEFAULT_OBJECT_FORM_FIELD,
    DEFAULT_PRESENTATION_VALUES, DbCollectionKind, DbCollectionSpec, EDIT_TYPE_FIELD,
    EXECUTE_AFTER_WRITE_DATA_HISTORY_FIELD, F_AUXILIARY_CHOICE_FORM, F_AUXILIARY_LIST_FORM,
    F_AUXILIARY_OBJECT_FORM, F_BASED_ON, F_CHARACTERISTICS,
    F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING, F_CHOICE_HISTORY_ON_INPUT, F_CHOICE_MODE,
    F_CODE_ALLOWED_LENGTH, F_CREATE_ON_INPUT, F_DATA_HISTORY, F_DATA_LOCK_CONTROL_MODE,
    F_DATA_LOCK_FIELDS, F_DEFAULT_CHOICE_FORM, F_DEFAULT_LIST_FORM, F_DEFAULT_OBJECT_FORM,
    F_EDIT_TYPE, F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING, F_EXPLANATION,
    F_EXTENDED_LIST_PRESENTATION, F_EXTENDED_OBJECT_PRESENTATION, F_FULL_TEXT_SEARCH,
    F_FULL_TEXT_SEARCH_ON_INPUT_BY_STRING, F_INCLUDE_HELP_IN_CONTENTS, F_INPUT_BY_STRING,
    F_LIST_PRESENTATION, F_OBJECT_PRESENTATION, F_QUICK_CHOICE,
    F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING, F_STANDARD_ATTRIBUTES,
    F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE, F_USE_STANDARD_COMMANDS, INPUT_MODES_GROUP,
    QUICK_CHOICE_FIELD, TEMPLATES_COLLECTION_CLASS, UPDATE_DATA_HISTORY_IMMEDIATELY_FIELD,
    bool_field, enum_field, int_field,
};
use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
    TransientField,
};
use crate::{
    BaseObjectSchema, FieldId, FieldSpec, ObjectKind, ProducedTypeSpec, ProfileDelta, ProfileId,
    RevisionSpec, SlotAccounting,
};

pub const KIND: &str = "ExchangePlan";
pub const SOURCE_FOLDER: &str = "ExchangePlans";
pub const CLASS_UUID: &str = "857c4a91-e5f4-4fac-86ec-787626f1c108";

pub const ATTRIBUTES_COLLECTION_CLASS: &str = "1a1b4fea-e093-470d-94ff-1d2f16cda2ab";
pub const TABULAR_SECTIONS_COLLECTION_CLASS: &str = "52293f4b-f98c-43ea-a80f-41047ae7ab58";
pub const FORMS_COLLECTION_CLASS: &str = "87c509ab-3d38-4d67-b379-aca796298578";
pub const COMMANDS_COLLECTION_CLASS: &str = "d5207c64-11d5-4d46-bba2-55b7b07ff4eb";

pub const F_CODE_LENGTH: FieldId = FieldId("ExchangePlan.CodeLength");
pub const F_DESCRIPTION_LENGTH: FieldId = FieldId("ExchangePlan.DescriptionLength");
pub const F_DEFAULT_PRESENTATION: FieldId = FieldId("ExchangePlan.DefaultPresentation");
pub const F_DISTRIBUTED_INFO_BASE: FieldId = FieldId("ExchangePlan.DistributedInfoBase");
pub const F_INCLUDE_CONFIGURATION_EXTENSIONS: FieldId =
    FieldId("ExchangePlan.IncludeConfigurationExtensions");

const OWN_FIELDS: &[FieldSpec] = &[
    int_field(
        F_CODE_LENGTH,
        "10a89e58-99bd-4f95-9a1f-5cf708839f4e",
        "CodeLength",
        "codeLength",
        "9",
        "9",
    ),
    CODE_ALLOWED_LENGTH_FIELD,
    int_field(
        F_DESCRIPTION_LENGTH,
        "0312e6ae-6614-4843-8724-a1becd1110d1",
        "DescriptionLength",
        "descriptionLength",
        "25",
        "25",
    ),
    enum_field(
        F_DEFAULT_PRESENTATION,
        "c88bacb0-b8a0-49cc-a0bd-459b2b3eff98",
        &DEFAULT_PRESENTATION_VALUES,
        "DefaultPresentation",
        "defaultPresentation",
        "AsDescription",
        "AsDescription",
    ),
    EDIT_TYPE_FIELD,
    QUICK_CHOICE_FIELD,
    CHOICE_MODE_FIELD,
    DEFAULT_OBJECT_FORM_FIELD,
    DEFAULT_LIST_FORM_FIELD,
    DEFAULT_CHOICE_FORM_FIELD,
    AUXILIARY_OBJECT_FORM_FIELD,
    AUXILIARY_LIST_FORM_FIELD,
    AUXILIARY_CHOICE_FORM_FIELD,
    bool_field(
        F_DISTRIBUTED_INFO_BASE,
        "df7a9d73-67e5-4d7b-900a-3e7fb9fab533",
        "DistributedInfoBase",
        "distributedInfoBase",
        "false",
        "false",
    ),
    bool_field(
        F_INCLUDE_CONFIGURATION_EXTENSIONS,
        "ab86f950-e041-41ac-bef6-037d15829b51",
        "IncludeConfigurationExtensions",
        "includeConfigurationExtensions",
        "false",
        "false",
    ),
    CHOICE_HISTORY_ON_INPUT_FIELD,
    UPDATE_DATA_HISTORY_IMMEDIATELY_FIELD,
    EXECUTE_AFTER_WRITE_DATA_HISTORY_FIELD,
];

pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Object",
        designer_type_prefix: "ExchangePlanObject",
        edt_tag: "objectType",
    },
    ProducedTypeSpec {
        category: "Ref",
        designer_type_prefix: "ExchangePlanRef",
        edt_tag: "refType",
    },
    ProducedTypeSpec {
        category: "Selection",
        designer_type_prefix: "ExchangePlanSelection",
        edt_tag: "selectionType",
    },
    ProducedTypeSpec {
        category: "List",
        designer_type_prefix: "ExchangePlanList",
        edt_tag: "listType",
    },
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "ExchangePlanManager",
        edt_tag: "managerType",
    },
];

pub const STANDARD_ATTRIBUTES: &[(&str, i64)] = &[
    ("ExchangeDate", -14),
    ("ThisNode", -13),
    ("ReceivedNo", -10),
    ("SentNo", -9),
    ("Ref", -6),
    ("DeletionMark", -4),
    ("Description", -3),
    ("Code", -2),
];

const XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_USE_STANDARD_COMMANDS,
    F_CODE_LENGTH,
    F_CODE_ALLOWED_LENGTH,
    F_DESCRIPTION_LENGTH,
    F_DEFAULT_PRESENTATION,
    F_EDIT_TYPE,
    F_QUICK_CHOICE,
    F_CHOICE_MODE,
    F_INPUT_BY_STRING,
    F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING,
    F_FULL_TEXT_SEARCH_ON_INPUT_BY_STRING,
    F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING,
    F_DEFAULT_OBJECT_FORM,
    F_DEFAULT_LIST_FORM,
    F_DEFAULT_CHOICE_FORM,
    F_AUXILIARY_OBJECT_FORM,
    F_AUXILIARY_LIST_FORM,
    F_AUXILIARY_CHOICE_FORM,
    F_STANDARD_ATTRIBUTES,
    F_CHARACTERISTICS,
    F_BASED_ON,
    F_DISTRIBUTED_INFO_BASE,
    F_INCLUDE_CONFIGURATION_EXTENSIONS,
    F_CREATE_ON_INPUT,
    F_CHOICE_HISTORY_ON_INPUT,
    F_INCLUDE_HELP_IN_CONTENTS,
    F_DATA_LOCK_FIELDS,
    F_DATA_LOCK_CONTROL_MODE,
    F_FULL_TEXT_SEARCH,
    F_OBJECT_PRESENTATION,
    F_EXTENDED_OBJECT_PRESENTATION,
    F_LIST_PRESENTATION,
    F_EXTENDED_LIST_PRESENTATION,
    F_EXPLANATION,
    F_DATA_HISTORY,
    F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE,
    F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING,
];

/// Repeated EDT entries between DescriptionLength and DefaultPresentation.
/// The plan's owner record does not contain this external property.
pub const CONTENT: TransientField = TransientField {
    id: FieldId("ExchangePlan.Content"),
    property_id: Some("ee705b5d-dd16-46e4-b613-3a7edba5ba84"),
    edt_tag: "content",
    xml_tag: Some("Content"),
};

pub const EXCHANGE_PLAN: ClassSchema = ClassSchema {
    class: MdClass::ExchangePlan,
    parents: &[
        MdClass::BasicDbObject,
        MdClass::DataHistorySupport,
        MdClass::AdditionalIndexesContainer,
    ],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[CONTENT],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(XML_ORDER),
    edt_order: None,
};

/// Wire revision 37 (51 slots, 8.3.27+).
const OWNER_REV_37_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,                                          // 0
    SlotAccounting::GeneratedTypeId("Object"),                            // 1
    SlotAccounting::GeneratedValueId("Object"),                           // 2
    SlotAccounting::GeneratedTypeId("Ref"),                               // 3
    SlotAccounting::GeneratedValueId("Ref"),                              // 4
    SlotAccounting::GeneratedTypeId("Selection"),                         // 5
    SlotAccounting::GeneratedValueId("Selection"),                        // 6
    SlotAccounting::GeneratedTypeId("List"),                              // 7
    SlotAccounting::GeneratedValueId("List"),                             // 8
    SlotAccounting::GeneratedTypeId("Manager"),                           // 9
    SlotAccounting::GeneratedValueId("Manager"),                          // 10
    SlotAccounting::ThisNode,                                             // 11
    SlotAccounting::Header,                                               // 12
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),                       // 13
    SlotAccounting::Field(F_DEFAULT_OBJECT_FORM),                         // 14
    SlotAccounting::Field(F_CODE_LENGTH),                                 // 15
    SlotAccounting::ConstDefault("0"),                                    // 16
    SlotAccounting::Field(F_DESCRIPTION_LENGTH),                          // 17
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),                    // 18
    SlotAccounting::Field(F_DEFAULT_LIST_FORM),                           // 19
    SlotAccounting::Field(F_DEFAULT_CHOICE_FORM),                         // 20
    SlotAccounting::Field(F_EDIT_TYPE),                                   // 21
    SlotAccounting::Field(F_CHOICE_MODE),                                 // 22
    SlotAccounting::Field(F_QUICK_CHOICE),                                // 23
    SlotAccounting::Field(F_BASED_ON),                                    // 24
    SlotAccounting::Field(F_DEFAULT_PRESENTATION),                        // 25
    SlotAccounting::Field(F_DISTRIBUTED_INFO_BASE),                       // 26
    SlotAccounting::Field(F_INPUT_BY_STRING),                             // 27
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),                      // 28
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),                            // 29
    SlotAccounting::Field(F_STANDARD_ATTRIBUTES),                         // 30
    SlotAccounting::Field(F_AUXILIARY_OBJECT_FORM),                       // 31
    SlotAccounting::Field(F_AUXILIARY_LIST_FORM),                         // 32
    SlotAccounting::Field(F_AUXILIARY_CHOICE_FORM),                       // 33
    SlotAccounting::Field(F_OBJECT_PRESENTATION),                         // 34
    SlotAccounting::Field(F_EXTENDED_OBJECT_PRESENTATION),                // 35
    SlotAccounting::Field(F_LIST_PRESENTATION),                           // 36
    SlotAccounting::Field(F_EXTENDED_LIST_PRESENTATION),                  // 37
    SlotAccounting::Field(F_EXPLANATION),                                 // 38
    SlotAccounting::Field(F_CODE_ALLOWED_LENGTH),                         // 39
    SlotAccounting::Field(F_CHARACTERISTICS),                             // 40
    SlotAccounting::Field(F_CREATE_ON_INPUT),                             // 41
    SlotAccounting::Field(F_DATA_LOCK_FIELDS),                            // 42
    SlotAccounting::FieldGroup(INPUT_MODES_GROUP),                        // 43
    SlotAccounting::Field(F_CHOICE_HISTORY_ON_INPUT),                     // 44
    SlotAccounting::Field(F_INCLUDE_CONFIGURATION_EXTENSIONS),            // 45
    SlotAccounting::Field(F_DATA_HISTORY),                                // 46
    SlotAccounting::Field(F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE), // 47
    SlotAccounting::Field(F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING), // 48
    SlotAccounting::ConstDefault("0"),                                    // 49
    SlotAccounting::ConstDefault("1"),                                    // 50
];

/// Declarative owner revisions: current 37 (51 slots), legacy 36 (50 slots),
/// historical 35 (49 slots), 34 (47 slots, pre-data-history write flags),
/// 33 (46 slots, pre-`DataHistory`), 32 (45 slots,
/// pre-`IncludeConfigurationExtensions`). Every older row is the matching
/// prefix of the current slot layout; the platform appends new properties at
/// the tail.
pub const OWNER_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "37",
        arity: 51,
        slots: OWNER_REV_37_SLOTS,
    },
    RevisionSpec {
        revision_tag: "36",
        arity: 50,
        slots: OWNER_REV_37_SLOTS.split_at(50).0,
    },
    RevisionSpec {
        revision_tag: "35",
        arity: 49,
        slots: OWNER_REV_37_SLOTS.split_at(49).0,
    },
    RevisionSpec {
        revision_tag: "34",
        arity: 47,
        slots: OWNER_REV_37_SLOTS.split_at(47).0,
    },
    RevisionSpec {
        revision_tag: "33",
        arity: 46,
        slots: OWNER_REV_37_SLOTS.split_at(46).0,
    },
    RevisionSpec {
        revision_tag: "32",
        arity: 45,
        slots: OWNER_REV_37_SLOTS.split_at(45).0,
    },
];

/// Older stored plans predate the version floor required for full descriptor
/// decoding. Keep only the identity prefix available for name indexing.
pub fn identity_only_slots(tag: &str, arity: usize) -> Option<&'static [SlotAccounting]> {
    if !matches!((tag, arity), ("31", 45)) {
        return None;
    }
    let header = OWNER_REV_37_SLOTS
        .iter()
        .position(|slot| matches!(slot, SlotAccounting::Header))?;
    OWNER_REV_37_SLOTS.get(..=header)
}

/// UUID-sorted collections on an `ExchangePlan` row.
pub const COLLECTIONS: &[DbCollectionSpec] = &[
    DbCollectionSpec {
        class_uuid: ATTRIBUTES_COLLECTION_CLASS,
        xml_tag: "Attribute",
        kind: DbCollectionKind::Attributes(ObjectKind::ExchangePlanAttribute),
    },
    DbCollectionSpec {
        class_uuid: TEMPLATES_COLLECTION_CLASS,
        xml_tag: "Template",
        kind: DbCollectionKind::Templates,
    },
    DbCollectionSpec {
        class_uuid: TABULAR_SECTIONS_COLLECTION_CLASS,
        xml_tag: "TabularSection",
        kind: DbCollectionKind::TabularSections(ObjectKind::ExchangePlanTabularSection),
    },
    DbCollectionSpec {
        class_uuid: FORMS_COLLECTION_CLASS,
        xml_tag: "Form",
        kind: DbCollectionKind::Forms(ObjectKind::ExchangePlanForm),
    },
    DbCollectionSpec {
        class_uuid: COMMANDS_COLLECTION_CLASS,
        xml_tag: "Command",
        kind: DbCollectionKind::Commands {
            kind: ObjectKind::ExchangePlanCommand,
            owner_wrapper: true,
        },
    },
];

pub const CHILD_XML_ORDER: &[&str] =
    &["Attribute", "TabularSection", "Form", "Template", "Command"];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::ExchangePlan,
    base_profile: ProfileId::V8_3_27,
    revision: OWNER_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
