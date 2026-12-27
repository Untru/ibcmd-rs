//! Declarative format schema for `BusinessProcess` (`MdClass.xcore`).
//!
//! `class BusinessProcess extends BasicDbObject, SupportFilterCriterion,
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
    NUMBER_ALLOWED_LENGTH_FIELD, NUMBER_LENGTH_FIELD, NUMBER_PERIODICITY_VALUES,
    TEMPLATES_COLLECTION_CLASS, UPDATE_DATA_HISTORY_IMMEDIATELY_FIELD, bool_field, enum_field,
    ref_field,
};
use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
    TransientField,
};
use crate::{
    BaseObjectSchema, FieldId, FieldSpec, ObjectKind, ProducedTypeSpec, ProfileDelta, ProfileId,
    RevisionSpec, SlotAccounting,
};

pub const KIND: &str = "BusinessProcess";
pub const SOURCE_FOLDER: &str = "BusinessProcesses";
pub const CLASS_UUID: &str = "fcd3404e-1523-48ce-9bc0-ecdb822684a1";

pub const FORMS_COLLECTION_CLASS: &str = "3f7a8120-b71a-4265-98bf-4d9bc09b7719";
pub const COMMANDS_COLLECTION_CLASS: &str = "7a3e533c-f232-40d5-a932-6a311d2480bf";
pub const ATTRIBUTES_COLLECTION_CLASS: &str = "87c988de-ecbf-413b-87b0-b9516df05e28";
pub const TABULAR_SECTIONS_COLLECTION_CLASS: &str = "a3fe6537-d787-40f7-8a06-419d2f0c1cfd";

pub const F_NUMBER_TYPE: FieldId = FieldId("BusinessProcess.NumberType");
pub const F_CHECK_UNIQUE: FieldId = FieldId("BusinessProcess.CheckUnique");
pub const F_AUTONUMBERING: FieldId = FieldId("BusinessProcess.Autonumbering");
pub const F_NUMBER_PERIODICITY: FieldId = FieldId("BusinessProcess.NumberPeriodicity");
pub const F_TASK: FieldId = FieldId("BusinessProcess.Task");
pub const F_CREATE_TASK_IN_PRIVILEGED_MODE: FieldId =
    FieldId("BusinessProcess.CreateTaskInPrivilegedMode");

pub(crate) const TASK_FIELD: FieldSpec = ref_field(
    F_TASK,
    "e0084c38-04d3-4089-a4f0-40735edd1528",
    Some("Task"),
    "Task",
    "task",
);

const OWN_FIELDS: &[FieldSpec] = &[
    EDIT_TYPE_FIELD,
    DEFAULT_OBJECT_FORM_FIELD,
    DEFAULT_LIST_FORM_FIELD,
    DEFAULT_CHOICE_FORM_FIELD,
    AUXILIARY_OBJECT_FORM_FIELD,
    AUXILIARY_LIST_FORM_FIELD,
    AUXILIARY_CHOICE_FORM_FIELD,
    CHOICE_HISTORY_ON_INPUT_FIELD,
    enum_field(
        F_NUMBER_TYPE,
        "6bf0e946-bc0a-4c14-ae2a-ef91a97130e6",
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
        "true",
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
        F_NUMBER_PERIODICITY,
        "52fd6c27-ff2f-4fc9-88c4-706b1788d3c2",
        &NUMBER_PERIODICITY_VALUES,
        "NumberPeriodicity",
        "numberPeriodicity",
        "Nonperiodical",
        "Nonperiodical",
    ),
    TASK_FIELD,
    bool_field(
        F_CREATE_TASK_IN_PRIVILEGED_MODE,
        "02d45043-49d5-4de9-bc4e-9dce8415e464",
        "CreateTaskInPrivilegedMode",
        "createTaskInPrivilegedMode",
        "true",
        "false",
    ),
    UPDATE_DATA_HISTORY_IMMEDIATELY_FIELD,
    EXECUTE_AFTER_WRITE_DATA_HISTORY_FIELD,
];

pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Object",
        designer_type_prefix: "BusinessProcessObject",
        edt_tag: "objectType",
    },
    ProducedTypeSpec {
        category: "Ref",
        designer_type_prefix: "BusinessProcessRef",
        edt_tag: "refType",
    },
    ProducedTypeSpec {
        category: "Selection",
        designer_type_prefix: "BusinessProcessSelection",
        edt_tag: "selectionType",
    },
    ProducedTypeSpec {
        category: "List",
        designer_type_prefix: "BusinessProcessList",
        edt_tag: "listType",
    },
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "BusinessProcessManager",
        edt_tag: "managerType",
    },
    ProducedTypeSpec {
        category: "RoutePointRef",
        designer_type_prefix: "BusinessProcessRoutePointRef",
        edt_tag: "routePointRef",
    },
];

pub const STANDARD_ATTRIBUTES: &[(&str, i64)] = &[
    ("Started", -9),
    ("HeadTask", -8),
    ("Completed", -7),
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
    F_EDIT_TYPE,
    F_INPUT_BY_STRING,
    F_CREATE_ON_INPUT,
    F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING,
    F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING,
    F_FULL_TEXT_SEARCH_ON_INPUT_BY_STRING,
    F_DEFAULT_OBJECT_FORM,
    F_DEFAULT_LIST_FORM,
    F_DEFAULT_CHOICE_FORM,
    F_AUXILIARY_OBJECT_FORM,
    F_AUXILIARY_LIST_FORM,
    F_AUXILIARY_CHOICE_FORM,
    F_CHOICE_HISTORY_ON_INPUT,
    F_NUMBER_TYPE,
    F_NUMBER_LENGTH,
    F_NUMBER_ALLOWED_LENGTH,
    F_CHECK_UNIQUE,
    F_STANDARD_ATTRIBUTES,
    F_CHARACTERISTICS,
    F_AUTONUMBERING,
    F_BASED_ON,
    F_NUMBER_PERIODICITY,
    F_TASK,
    F_CREATE_TASK_IN_PRIVILEGED_MODE,
    F_DATA_LOCK_FIELDS,
    F_DATA_LOCK_CONTROL_MODE,
    F_INCLUDE_HELP_IN_CONTENTS,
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

pub const BUSINESS_PROCESS: ClassSchema = ClassSchema {
    class: MdClass::BusinessProcess,
    parents: &[
        MdClass::BasicDbObject,
        MdClass::DataHistorySupport,
        MdClass::AdditionalIndexesContainer,
    ],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[TransientField {
        id: FieldId("BusinessProcess.Flowchart"),
        property_id: Some("db3ee9cf-18c2-46b9-baed-8774629bae57"),
        edt_tag: "flowchart",
        xml_tag: Some("Flowchart"),
    }],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(XML_ORDER),
    edt_order: None,
};

/// Wire revision 30 (49 slots).
const OWNER_REV_30_SLOTS: &[SlotAccounting] = &[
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
    SlotAccounting::GeneratedTypeId("RoutePointRef"),                     // 13
    SlotAccounting::GeneratedValueId("RoutePointRef"),                    // 14
    SlotAccounting::Field(F_BASED_ON),                                    // 15
    SlotAccounting::Field(F_NUMBER_TYPE),                                 // 16
    SlotAccounting::Field(F_NUMBER_PERIODICITY),                          // 17
    SlotAccounting::Field(F_NUMBER_LENGTH),                               // 18
    SlotAccounting::Field(F_CHECK_UNIQUE),                                // 19
    SlotAccounting::Field(F_AUTONUMBERING),                               // 20
    SlotAccounting::Field(F_EDIT_TYPE),                                   // 21
    SlotAccounting::Field(F_DEFAULT_OBJECT_FORM),                         // 22
    SlotAccounting::Field(F_DEFAULT_LIST_FORM),                           // 23
    SlotAccounting::Field(F_DEFAULT_CHOICE_FORM),                         // 24
    SlotAccounting::Field(F_TASK),                                        // 25
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),                    // 26
    SlotAccounting::Field(F_INPUT_BY_STRING),                             // 27
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),                      // 28
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),                            // 29
    SlotAccounting::Field(F_STANDARD_ATTRIBUTES),                         // 30
    SlotAccounting::Field(F_CREATE_TASK_IN_PRIVILEGED_MODE),              // 31
    SlotAccounting::Field(F_AUXILIARY_OBJECT_FORM),                       // 32
    SlotAccounting::Field(F_AUXILIARY_LIST_FORM),                         // 33
    SlotAccounting::Field(F_AUXILIARY_CHOICE_FORM),                       // 34
    SlotAccounting::Field(F_OBJECT_PRESENTATION),                         // 35
    SlotAccounting::Field(F_EXTENDED_OBJECT_PRESENTATION),                // 36
    SlotAccounting::Field(F_LIST_PRESENTATION),                           // 37
    SlotAccounting::Field(F_EXTENDED_LIST_PRESENTATION),                  // 38
    SlotAccounting::Field(F_EXPLANATION),                                 // 39
    SlotAccounting::Field(F_NUMBER_ALLOWED_LENGTH),                       // 40
    SlotAccounting::Field(F_CHARACTERISTICS),                             // 41
    SlotAccounting::Field(F_CREATE_ON_INPUT),                             // 42
    SlotAccounting::Field(F_DATA_LOCK_FIELDS),                            // 43
    SlotAccounting::FieldGroup(INPUT_MODES_GROUP),                        // 44
    SlotAccounting::Field(F_CHOICE_HISTORY_ON_INPUT),                     // 45
    SlotAccounting::Field(F_DATA_HISTORY),                                // 46
    SlotAccounting::Field(F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE), // 47
    SlotAccounting::Field(F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING), // 48
];

/// Declarative owner revisions: current 30 (49 slots), historical 29
/// (47 slots, pre-data-history flags) and 28 (46 slots, pre-`DataHistory`).
pub const OWNER_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "30",
        arity: 49,
        slots: OWNER_REV_30_SLOTS,
    },
    RevisionSpec {
        revision_tag: "29",
        arity: 47,
        slots: OWNER_REV_30_SLOTS.split_at(47).0,
    },
    RevisionSpec {
        revision_tag: "28",
        arity: 46,
        slots: OWNER_REV_30_SLOTS.split_at(46).0,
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
        kind: DbCollectionKind::Forms(ObjectKind::BusinessProcessForm),
    },
    DbCollectionSpec {
        class_uuid: COMMANDS_COLLECTION_CLASS,
        xml_tag: "Command",
        kind: DbCollectionKind::Commands {
            kind: ObjectKind::BusinessProcessCommand,
            owner_wrapper: true,
        },
    },
    DbCollectionSpec {
        class_uuid: ATTRIBUTES_COLLECTION_CLASS,
        xml_tag: "Attribute",
        kind: DbCollectionKind::Attributes(ObjectKind::BusinessProcessAttribute),
    },
    DbCollectionSpec {
        class_uuid: TABULAR_SECTIONS_COLLECTION_CLASS,
        xml_tag: "TabularSection",
        kind: DbCollectionKind::TabularSections(ObjectKind::BusinessProcessTabularSection),
    },
];

pub const CHILD_XML_ORDER: &[&str] =
    &["Attribute", "TabularSection", "Form", "Template", "Command"];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::BusinessProcess,
    base_profile: ProfileId::V8_3_27,
    revision: OWNER_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
