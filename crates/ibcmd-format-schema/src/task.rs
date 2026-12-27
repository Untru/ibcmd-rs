//! Declarative format schema for `Task` (`MdClass.xcore`).
//!
//! `class Task extends BasicDbObject, SupportFilterCriterion,
//!  DataHistorySupport, AdditionalIndexesContainer`

use crate::basic_db_object::{
    AUXILIARY_CHOICE_FORM_FIELD, AUXILIARY_LIST_FORM_FIELD, AUXILIARY_OBJECT_FORM_FIELD,
    CHOICE_HISTORY_ON_INPUT_FIELD, CODE_NUMBER_TYPE_VALUES, DEFAULT_CHOICE_FORM_FIELD,
    DEFAULT_LIST_FORM_FIELD, DEFAULT_OBJECT_FORM_FIELD, DbCollectionKind, DbCollectionSpec,
    EDIT_TYPE_FIELD, EXECUTE_AFTER_WRITE_DATA_HISTORY_FIELD, F_AUXILIARY_CHOICE_FORM,
    F_AUXILIARY_LIST_FORM, F_AUXILIARY_OBJECT_FORM, F_BASED_ON, F_CHARACTERISTICS,
    F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING, F_CHOICE_HISTORY_ON_INPUT, F_CREATE_ON_INPUT,
    F_DATA_HISTORY, F_DATA_LOCK_CONTROL_MODE, F_DATA_LOCK_FIELDS, F_DEFAULT_CHOICE_FORM,
    F_DEFAULT_LIST_FORM, F_DEFAULT_OBJECT_FORM, F_EDIT_TYPE,
    F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING, F_EXPLANATION,
    F_EXTENDED_LIST_PRESENTATION, F_EXTENDED_OBJECT_PRESENTATION, F_FULL_TEXT_SEARCH,
    F_FULL_TEXT_SEARCH_ON_INPUT_BY_STRING, F_INCLUDE_HELP_IN_CONTENTS, F_INPUT_BY_STRING,
    F_LIST_PRESENTATION, F_NUMBER_ALLOWED_LENGTH, F_NUMBER_LENGTH, F_OBJECT_PRESENTATION,
    F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING, F_STANDARD_ATTRIBUTES,
    F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE, F_USE_STANDARD_COMMANDS, INPUT_MODES_GROUP,
    NUMBER_ALLOWED_LENGTH_FIELD, NUMBER_LENGTH_FIELD, TEMPLATES_COLLECTION_CLASS,
    UPDATE_DATA_HISTORY_IMMEDIATELY_FIELD, bool_field, enum_field, int_field, ref_field,
};
use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
};
use crate::{
    BaseObjectSchema, EnumEntry, FieldId, FieldSpec, ObjectKind, ProducedTypeSpec, ProfileDelta,
    ProfileId, RevisionSpec, SlotAccounting, ValueMap,
};

pub const KIND: &str = "Task";
pub const SOURCE_FOLDER: &str = "Tasks";
pub const CLASS_UUID: &str = "3e63355c-1378-4953-be9b-1deb5fb6bec5";

pub const FORMS_COLLECTION_CLASS: &str = "3f58cbfb-4172-4e54-be49-561a579bb38b";
pub const ATTRIBUTES_COLLECTION_CLASS: &str = "8ddfb495-c5fc-46b9-bdc5-bcf58341bff0";
pub const ADDRESSING_ATTRIBUTES_COLLECTION_CLASS: &str = "e97c0570-251c-4566-b0f1-10686820f143";
pub const TABULAR_SECTIONS_COLLECTION_CLASS: &str = "ee865d4b-a458-48a0-b38f-5a26898feeb0";
pub const COMMANDS_COLLECTION_CLASS: &str = "f27c2152-a2c9-4c30-adb1-130f5eb2590f";

/// `TaskNumberAutoPrefix` (`BusinessProcessNumber` 0, `DontUse` 1).
pub const TASK_NUMBER_AUTO_PREFIX_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("BusinessProcessNumber"),
        edt: Some("BusinessProcessNumber"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("DontUse"),
        edt: Some("DontUse"),
    },
]);

/// `TaskMainPresentation` (`AsNumber` 0, `AsDescription` 1).
pub const TASK_DEFAULT_PRESENTATION_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("AsNumber"),
        edt: Some("AsNumber"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("AsDescription"),
        edt: Some("AsDescription"),
    },
]);

pub const F_NUMBER_TYPE: FieldId = FieldId("Task.NumberType");
pub const F_CHECK_UNIQUE: FieldId = FieldId("Task.CheckUnique");
pub const F_AUTONUMBERING: FieldId = FieldId("Task.Autonumbering");
pub const F_TASK_NUMBER_AUTO_PREFIX: FieldId = FieldId("Task.TaskNumberAutoPrefix");
pub const F_DESCRIPTION_LENGTH: FieldId = FieldId("Task.DescriptionLength");
pub const F_ADDRESSING: FieldId = FieldId("Task.Addressing");
pub const F_MAIN_ADDRESSING_ATTRIBUTE: FieldId = FieldId("Task.MainAddressingAttribute");
pub const F_CURRENT_PERFORMER: FieldId = FieldId("Task.CurrentPerformer");
pub const F_DEFAULT_PRESENTATION: FieldId = FieldId("Task.DefaultPresentation");

pub(crate) const DESCRIPTION_LENGTH_FIELD: FieldSpec = int_field(
    F_DESCRIPTION_LENGTH,
    "37f2fa9f-b276-11d4-9435-004095e12fc7",
    "DescriptionLength",
    "descriptionLength",
    "25",
    "25",
);
pub(crate) const MAIN_ADDRESSING_ATTRIBUTE_FIELD: FieldSpec = ref_field(
    F_MAIN_ADDRESSING_ATTRIBUTE,
    "6ac2b7da-1ae1-4c98-9cc9-45415e84ac92",
    None,
    "MainAddressingAttribute",
    "mainAddressingAttribute",
);

const OWN_FIELDS: &[FieldSpec] = &[
    enum_field(
        F_NUMBER_TYPE,
        "069171dd-c9aa-4c92-99a0-dd54e2ab3df7",
        &CODE_NUMBER_TYPE_VALUES,
        "NumberType",
        "numberType",
        "String",
        "String",
    ),
    NUMBER_LENGTH_FIELD,
    NUMBER_ALLOWED_LENGTH_FIELD,
    bool_field(
        F_CHECK_UNIQUE,
        "8336a121-59b3-427d-8e49-1c813662a550",
        "CheckUnique",
        "checkUnique",
        "false",
        "false",
    ),
    bool_field(
        F_AUTONUMBERING,
        "05720713-cc30-4c4e-a417-87b1676d8d85",
        "Autonumbering",
        "autonumbering",
        "true",
        "false",
    ),
    enum_field(
        F_TASK_NUMBER_AUTO_PREFIX,
        "4299d32f-a415-498a-85bf-a20c8b1200d1",
        &TASK_NUMBER_AUTO_PREFIX_VALUES,
        "TaskNumberAutoPrefix",
        "taskNumberAutoPrefix",
        "DontUse",
        "DontUse",
    ),
    DESCRIPTION_LENGTH_FIELD,
    ref_field(
        F_ADDRESSING,
        "ecd25ed0-49f3-4efc-accc-aef0ad1da2fe",
        Some("InformationRegister"),
        "Addressing",
        "addressing",
    ),
    MAIN_ADDRESSING_ATTRIBUTE_FIELD,
    ref_field(
        F_CURRENT_PERFORMER,
        "d7bee74f-4650-4970-a96a-e11b9adfaa7d",
        Some("SessionParameter"),
        "CurrentPerformer",
        "currentPerformer",
    ),
    enum_field(
        F_DEFAULT_PRESENTATION,
        "24b70491-8b78-43ad-a6bb-5b33cc0fe5f0",
        &TASK_DEFAULT_PRESENTATION_VALUES,
        "DefaultPresentation",
        "defaultPresentation",
        "AsDescription",
        "AsDescription",
    ),
    EDIT_TYPE_FIELD,
    DEFAULT_OBJECT_FORM_FIELD,
    DEFAULT_LIST_FORM_FIELD,
    DEFAULT_CHOICE_FORM_FIELD,
    AUXILIARY_OBJECT_FORM_FIELD,
    AUXILIARY_LIST_FORM_FIELD,
    AUXILIARY_CHOICE_FORM_FIELD,
    CHOICE_HISTORY_ON_INPUT_FIELD,
    UPDATE_DATA_HISTORY_IMMEDIATELY_FIELD,
    EXECUTE_AFTER_WRITE_DATA_HISTORY_FIELD,
];

pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Object",
        designer_type_prefix: "TaskObject",
        edt_tag: "objectType",
    },
    ProducedTypeSpec {
        category: "Ref",
        designer_type_prefix: "TaskRef",
        edt_tag: "refType",
    },
    ProducedTypeSpec {
        category: "Selection",
        designer_type_prefix: "TaskSelection",
        edt_tag: "selectionType",
    },
    ProducedTypeSpec {
        category: "List",
        designer_type_prefix: "TaskList",
        edt_tag: "listType",
    },
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "TaskManager",
        edt_tag: "managerType",
    },
];

pub const STANDARD_ATTRIBUTES: &[(&str, i64)] = &[
    ("Executed", -10),
    ("Description", -9),
    ("RoutePoint", -8),
    ("BusinessProcess", -7),
    ("Ref", -5),
    ("DeletionMark", -4),
    ("Date", -3),
    ("Number", -2),
];

const XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_USE_STANDARD_COMMANDS,
    F_NUMBER_TYPE,
    F_NUMBER_LENGTH,
    F_NUMBER_ALLOWED_LENGTH,
    F_CHECK_UNIQUE,
    F_AUTONUMBERING,
    F_TASK_NUMBER_AUTO_PREFIX,
    F_DESCRIPTION_LENGTH,
    F_ADDRESSING,
    F_MAIN_ADDRESSING_ATTRIBUTE,
    F_CURRENT_PERFORMER,
    F_BASED_ON,
    F_STANDARD_ATTRIBUTES,
    F_CHARACTERISTICS,
    F_DEFAULT_PRESENTATION,
    F_EDIT_TYPE,
    F_INPUT_BY_STRING,
    F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING,
    F_FULL_TEXT_SEARCH_ON_INPUT_BY_STRING,
    F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING,
    F_CREATE_ON_INPUT,
    F_DEFAULT_OBJECT_FORM,
    F_DEFAULT_LIST_FORM,
    F_DEFAULT_CHOICE_FORM,
    F_AUXILIARY_OBJECT_FORM,
    F_AUXILIARY_LIST_FORM,
    F_AUXILIARY_CHOICE_FORM,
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

pub const TASK: ClassSchema = ClassSchema {
    class: MdClass::Task,
    parents: &[
        MdClass::BasicDbObject,
        MdClass::DataHistorySupport,
        MdClass::AdditionalIndexesContainer,
    ],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(XML_ORDER),
    edt_order: None,
};

/// Wire revision 33 (52 slots). Slots 13 and 14 are dormant reserved UUIDs
/// (nil in almost all rows, non-nil in some CF rows without XML output).
const OWNER_REV_33_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,                                          // 0
    SlotAccounting::Header,                                               // 1
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),                       // 2
    SlotAccounting::GeneratedTypeId("Object"),                            // 3
    SlotAccounting::GeneratedValueId("Object"),                           // 4
    SlotAccounting::GeneratedTypeId("Ref"),                               // 5
    SlotAccounting::GeneratedValueId("Ref"),                              // 6
    SlotAccounting::GeneratedTypeId("Selection"),                         // 7
    SlotAccounting::GeneratedValueId("Selection"),                        // 8
    SlotAccounting::GeneratedTypeId("List"),                              // 9
    SlotAccounting::GeneratedValueId("List"),                             // 10
    SlotAccounting::GeneratedTypeId("Manager"),                           // 11
    SlotAccounting::GeneratedValueId("Manager"),                          // 12
    SlotAccounting::NilUuidDefault,                                       // 13
    SlotAccounting::NilUuidDefault,                                       // 14
    SlotAccounting::Field(F_DEFAULT_OBJECT_FORM),                         // 15
    SlotAccounting::Field(F_DEFAULT_LIST_FORM),                           // 16
    SlotAccounting::Field(F_DEFAULT_CHOICE_FORM),                         // 17
    SlotAccounting::Field(F_NUMBER_TYPE),                                 // 18
    SlotAccounting::Field(F_NUMBER_LENGTH),                               // 19
    SlotAccounting::Field(F_CHECK_UNIQUE),                                // 20
    SlotAccounting::Field(F_AUTONUMBERING),                               // 21
    SlotAccounting::Field(F_DESCRIPTION_LENGTH),                          // 22
    SlotAccounting::Field(F_EDIT_TYPE),                                   // 23
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),                    // 24
    SlotAccounting::Field(F_ADDRESSING),                                  // 25
    SlotAccounting::Field(F_MAIN_ADDRESSING_ATTRIBUTE),                   // 26
    SlotAccounting::Field(F_DEFAULT_PRESENTATION),                        // 27
    SlotAccounting::Field(F_INPUT_BY_STRING),                             // 28
    SlotAccounting::Field(F_CURRENT_PERFORMER),                           // 29
    SlotAccounting::Field(F_BASED_ON),                                    // 30
    SlotAccounting::Field(F_TASK_NUMBER_AUTO_PREFIX),                     // 31
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),                            // 32
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),                      // 33
    SlotAccounting::Field(F_STANDARD_ATTRIBUTES),                         // 34
    SlotAccounting::Field(F_AUXILIARY_OBJECT_FORM),                       // 35
    SlotAccounting::Field(F_AUXILIARY_LIST_FORM),                         // 36
    SlotAccounting::Field(F_AUXILIARY_CHOICE_FORM),                       // 37
    SlotAccounting::Field(F_OBJECT_PRESENTATION),                         // 38
    SlotAccounting::Field(F_EXTENDED_OBJECT_PRESENTATION),                // 39
    SlotAccounting::Field(F_LIST_PRESENTATION),                           // 40
    SlotAccounting::Field(F_EXTENDED_LIST_PRESENTATION),                  // 41
    SlotAccounting::Field(F_EXPLANATION),                                 // 42
    SlotAccounting::Field(F_NUMBER_ALLOWED_LENGTH),                       // 43
    SlotAccounting::Field(F_CHARACTERISTICS),                             // 44
    SlotAccounting::Field(F_CREATE_ON_INPUT),                             // 45
    SlotAccounting::Field(F_DATA_LOCK_FIELDS),                            // 46
    SlotAccounting::FieldGroup(INPUT_MODES_GROUP),                        // 47
    SlotAccounting::Field(F_CHOICE_HISTORY_ON_INPUT),                     // 48
    SlotAccounting::Field(F_DATA_HISTORY),                                // 49
    SlotAccounting::Field(F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE), // 50
    SlotAccounting::Field(F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING), // 51
];

pub const OWNER_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "33",
        arity: 52,
        slots: OWNER_REV_33_SLOTS,
    },
    RevisionSpec {
        revision_tag: "32",
        arity: 50,
        slots: OWNER_REV_33_SLOTS.split_at(50).0,
    },
    RevisionSpec {
        revision_tag: "31",
        arity: 49,
        slots: OWNER_REV_33_SLOTS.split_at(49).0,
    },
];

pub const COLLECTIONS: &[DbCollectionSpec] = &[
    DbCollectionSpec {
        class_uuid: TEMPLATES_COLLECTION_CLASS,
        xml_tag: "Template",
        kind: DbCollectionKind::Templates,
    },
    DbCollectionSpec {
        class_uuid: FORMS_COLLECTION_CLASS,
        xml_tag: "Form",
        kind: DbCollectionKind::Forms(ObjectKind::TaskForm),
    },
    DbCollectionSpec {
        class_uuid: ATTRIBUTES_COLLECTION_CLASS,
        xml_tag: "Attribute",
        kind: DbCollectionKind::Attributes(ObjectKind::TaskAttribute),
    },
    DbCollectionSpec {
        class_uuid: ADDRESSING_ATTRIBUTES_COLLECTION_CLASS,
        xml_tag: "AddressingAttribute",
        kind: DbCollectionKind::Attributes(ObjectKind::AddressingAttribute),
    },
    DbCollectionSpec {
        class_uuid: TABULAR_SECTIONS_COLLECTION_CLASS,
        xml_tag: "TabularSection",
        kind: DbCollectionKind::TabularSections(ObjectKind::TaskTabularSection),
    },
    DbCollectionSpec {
        class_uuid: COMMANDS_COLLECTION_CLASS,
        xml_tag: "Command",
        kind: DbCollectionKind::Commands {
            kind: ObjectKind::TaskCommand,
            owner_wrapper: true,
        },
    },
];

pub const CHILD_XML_ORDER: &[&str] = &[
    "Attribute",
    "TabularSection",
    "Form",
    "AddressingAttribute",
    "Template",
    "Command",
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Task,
    base_profile: ProfileId::V8_3_27,
    revision: OWNER_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
