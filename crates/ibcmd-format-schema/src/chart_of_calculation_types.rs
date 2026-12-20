//! Declarative format schema for `ChartOfCalculationTypes` (`MdClass.xcore`).
//!
//! `class ChartOfCalculationTypes extends BasicDbObject, CatalogOwner,
//!  SupportFilterCriterion, StandardTabularPartSource, DataHistorySupport,
//!  AdditionalIndexesContainer`

use crate::basic_db_object::{
    AUXILIARY_CHOICE_FORM_FIELD, AUXILIARY_LIST_FORM_FIELD, AUXILIARY_OBJECT_FORM_FIELD,
    CHOICE_HISTORY_ON_INPUT_FIELD, CHOICE_MODE_FIELD, CODE_ALLOWED_LENGTH_FIELD,
    CODE_NUMBER_TYPE_VALUES, DEFAULT_CHOICE_FORM_FIELD, DEFAULT_LIST_FORM_FIELD,
    DEFAULT_OBJECT_FORM_FIELD, DEFAULT_PRESENTATION_VALUES, DbCollectionKind, DbCollectionSpec,
    EDIT_TYPE_FIELD, EXECUTE_AFTER_WRITE_DATA_HISTORY_FIELD, F_AUXILIARY_CHOICE_FORM,
    F_AUXILIARY_LIST_FORM, F_AUXILIARY_OBJECT_FORM, F_BASED_ON, F_CHARACTERISTICS,
    F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING, F_CHOICE_HISTORY_ON_INPUT, F_CHOICE_MODE,
    F_CODE_ALLOWED_LENGTH, F_CREATE_ON_INPUT, F_DATA_HISTORY, F_DATA_LOCK_CONTROL_MODE,
    F_DATA_LOCK_FIELDS, F_DEFAULT_CHOICE_FORM, F_DEFAULT_LIST_FORM, F_DEFAULT_OBJECT_FORM,
    F_EDIT_TYPE, F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING, F_EXPLANATION,
    F_EXTENDED_LIST_PRESENTATION, F_EXTENDED_OBJECT_PRESENTATION, F_FULL_TEXT_SEARCH,
    F_FULL_TEXT_SEARCH_ON_INPUT_BY_STRING, F_INCLUDE_HELP_IN_CONTENTS, F_INPUT_BY_STRING,
    F_LIST_PRESENTATION, F_OBJECT_PRESENTATION, F_PREDEFINED_DATA_UPDATE, F_QUICK_CHOICE,
    F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING, F_STANDARD_ATTRIBUTES, F_STANDARD_TABULAR_SECTIONS,
    F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE, F_USE_STANDARD_COMMANDS, INPUT_MODES_GROUP,
    PREDEFINED_DATA_UPDATE_FIELD, QUICK_CHOICE_FIELD, STANDARD_TABULAR_SECTIONS_FIELD,
    StandardTabularSectionSpec, TEMPLATES_COLLECTION_CLASS, UPDATE_DATA_HISTORY_IMMEDIATELY_FIELD,
    bool_field, enum_field, int_field, ref_list_field,
};
use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
    TransientField,
};
use crate::{
    BaseObjectSchema, EnumEntry, FieldId, FieldSpec, ObjectKind, ProducedTypeSpec, ProfileDelta,
    ProfileId, RevisionSpec, SlotAccounting, ValueMap,
};

pub const KIND: &str = "ChartOfCalculationTypes";
pub const SOURCE_FOLDER: &str = "ChartsOfCalculationTypes";
pub const CLASS_UUID: &str = "30b100d6-b29f-47ac-aec7-cb8ca8a54767";

pub const TABULAR_SECTIONS_COLLECTION_CLASS: &str = "054aa8cf-faa6-4634-aef4-1087ca0d88fc";
pub const ATTRIBUTES_COLLECTION_CLASS: &str = "0dc22ad2-476a-4794-afae-cfa7ed251752";
pub const COMMANDS_COLLECTION_CLASS: &str = "2e90c75b-2f0c-4899-a7d4-5426eaefc96e";
pub const FORMS_COLLECTION_CLASS: &str = "a7f8f92a-7a4b-484b-937e-42d242e64144";

/// `ChartOfCalculationTypesBaseUse` (`DontUse` 0, `OnActionPeriod` 1, `OnRegistrationPeriod` 2).
pub const DEPENDENCE_ON_CALCULATION_TYPES_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("DontUse"),
        edt: Some("DontUse"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("OnActionPeriod"),
        edt: Some("OnActionPeriod"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("OnRegistrationPeriod"),
        edt: Some("OnRegistrationPeriod"),
    },
]);

pub const F_CODE_LENGTH: FieldId = FieldId("ChartOfCalculationTypes.CodeLength");
pub const F_DESCRIPTION_LENGTH: FieldId = FieldId("ChartOfCalculationTypes.DescriptionLength");
pub const F_CODE_TYPE: FieldId = FieldId("ChartOfCalculationTypes.CodeType");
pub const F_DEFAULT_PRESENTATION: FieldId = FieldId("ChartOfCalculationTypes.DefaultPresentation");
pub const F_DEPENDENCE_ON_CALCULATION_TYPES: FieldId =
    FieldId("ChartOfCalculationTypes.DependenceOnCalculationTypes");
pub const F_BASE_CALCULATION_TYPES: FieldId =
    FieldId("ChartOfCalculationTypes.BaseCalculationTypes");
pub const F_ACTION_PERIOD_USE: FieldId = FieldId("ChartOfCalculationTypes.ActionPeriodUse");

const OWN_FIELDS: &[FieldSpec] = &[
    int_field(
        F_CODE_LENGTH,
        "37f2fa9d-b276-11d4-9435-004095e12fc7",
        "CodeLength",
        "codeLength",
        "9",
        "9",
    ),
    int_field(
        F_DESCRIPTION_LENGTH,
        "37f2fa9f-b276-11d4-9435-004095e12fc7",
        "DescriptionLength",
        "descriptionLength",
        "25",
        "25",
    ),
    enum_field(
        F_CODE_TYPE,
        "0040f024-6db7-460b-baba-bf38860f8a6b",
        &CODE_NUMBER_TYPE_VALUES,
        "CodeType",
        "codeType",
        "String",
        "String",
    ),
    CODE_ALLOWED_LENGTH_FIELD,
    enum_field(
        F_DEFAULT_PRESENTATION,
        "231ac367-0abd-4874-a1c2-b96b314eca21",
        &DEFAULT_PRESENTATION_VALUES,
        "DefaultPresentation",
        "defaultPresentation",
        "AsDescription",
        "AsDescription",
    ),
    EDIT_TYPE_FIELD,
    QUICK_CHOICE_FIELD,
    CHOICE_MODE_FIELD,
    CHOICE_HISTORY_ON_INPUT_FIELD,
    DEFAULT_OBJECT_FORM_FIELD,
    DEFAULT_LIST_FORM_FIELD,
    DEFAULT_CHOICE_FORM_FIELD,
    AUXILIARY_OBJECT_FORM_FIELD,
    AUXILIARY_LIST_FORM_FIELD,
    AUXILIARY_CHOICE_FORM_FIELD,
    enum_field(
        F_DEPENDENCE_ON_CALCULATION_TYPES,
        "62e9b78b-2fa1-4984-bab6-1a90a69d2dee",
        &DEPENDENCE_ON_CALCULATION_TYPES_VALUES,
        "DependenceOnCalculationTypes",
        "dependenceOnCalculationTypes",
        "DontUse",
        "DontUse",
    ),
    ref_list_field(
        F_BASE_CALCULATION_TYPES,
        "6de17c14-70b9-4da1-966c-d0c61f5b81a5",
        Some("ChartOfCalculationTypes"),
        "BaseCalculationTypes",
        "baseCalculationTypes",
    ),
    bool_field(
        F_ACTION_PERIOD_USE,
        "d029903f-b2ae-4120-ae74-097811c24fc6",
        "ActionPeriodUse",
        "actionPeriodUse",
        "false",
        "false",
    ),
    STANDARD_TABULAR_SECTIONS_FIELD,
    PREDEFINED_DATA_UPDATE_FIELD,
    UPDATE_DATA_HISTORY_IMMEDIATELY_FIELD,
    EXECUTE_AFTER_WRITE_DATA_HISTORY_FIELD,
];

pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Object",
        designer_type_prefix: "ChartOfCalculationTypesObject",
        edt_tag: "objectType",
    },
    ProducedTypeSpec {
        category: "Ref",
        designer_type_prefix: "ChartOfCalculationTypesRef",
        edt_tag: "refType",
    },
    ProducedTypeSpec {
        category: "Selection",
        designer_type_prefix: "ChartOfCalculationTypesSelection",
        edt_tag: "selectionType",
    },
    ProducedTypeSpec {
        category: "List",
        designer_type_prefix: "ChartOfCalculationTypesList",
        edt_tag: "listType",
    },
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "ChartOfCalculationTypesManager",
        edt_tag: "managerType",
    },
    ProducedTypeSpec {
        category: "DisplacingCalculationTypes",
        designer_type_prefix: "DisplacingCalculationTypes",
        edt_tag: "displacingCalculationTypesType",
    },
    ProducedTypeSpec {
        category: "DisplacingCalculationTypesRow",
        designer_type_prefix: "DisplacingCalculationTypesRow",
        edt_tag: "displacingCalculationTypesRowType",
    },
    ProducedTypeSpec {
        category: "BaseCalculationTypes",
        designer_type_prefix: "BaseCalculationTypes",
        edt_tag: "baseCalculationTypesType",
    },
    ProducedTypeSpec {
        category: "BaseCalculationTypesRow",
        designer_type_prefix: "BaseCalculationTypesRow",
        edt_tag: "baseCalculationTypesRowType",
    },
    ProducedTypeSpec {
        category: "LeadingCalculationTypes",
        designer_type_prefix: "LeadingCalculationTypes",
        edt_tag: "leadingCalculationTypesType",
    },
    ProducedTypeSpec {
        category: "LeadingCalculationTypesRow",
        designer_type_prefix: "LeadingCalculationTypesRow",
        edt_tag: "leadingCalculationTypesRowType",
    },
];

pub const STANDARD_ATTRIBUTES: &[(&str, i64)] = &[
    ("PredefinedDataName", -11),
    ("Predefined", -8),
    ("Ref", -6),
    ("DeletionMark", -5),
    ("ActionPeriodIsBasic", -4),
    ("Description", -3),
    ("Code", -2),
];

const CALCULATION_TYPE_ROWS: &[(&str, i64)] = &[
    ("Predefined", -102),
    ("CalculationType", -101),
    ("LineNumber", -100),
];

pub const STANDARD_TABULAR_SECTIONS: &[StandardTabularSectionSpec] = &[
    StandardTabularSectionSpec {
        name: "LeadingCalculationTypes",
        marker: -30,
        attribute_codes: CALCULATION_TYPE_ROWS,
    },
    StandardTabularSectionSpec {
        name: "DisplacingCalculationTypes",
        marker: -20,
        attribute_codes: CALCULATION_TYPE_ROWS,
    },
    StandardTabularSectionSpec {
        name: "BaseCalculationTypes",
        marker: -10,
        attribute_codes: CALCULATION_TYPE_ROWS,
    },
];

const XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_USE_STANDARD_COMMANDS,
    F_CODE_LENGTH,
    F_DESCRIPTION_LENGTH,
    F_CODE_TYPE,
    F_CODE_ALLOWED_LENGTH,
    F_DEFAULT_PRESENTATION,
    F_EDIT_TYPE,
    F_QUICK_CHOICE,
    F_CHOICE_MODE,
    F_INPUT_BY_STRING,
    F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING,
    F_FULL_TEXT_SEARCH_ON_INPUT_BY_STRING,
    F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING,
    F_CREATE_ON_INPUT,
    F_CHOICE_HISTORY_ON_INPUT,
    F_DEFAULT_OBJECT_FORM,
    F_DEFAULT_LIST_FORM,
    F_DEFAULT_CHOICE_FORM,
    F_AUXILIARY_OBJECT_FORM,
    F_AUXILIARY_LIST_FORM,
    F_AUXILIARY_CHOICE_FORM,
    F_BASED_ON,
    F_DEPENDENCE_ON_CALCULATION_TYPES,
    F_BASE_CALCULATION_TYPES,
    F_ACTION_PERIOD_USE,
    F_STANDARD_ATTRIBUTES,
    F_CHARACTERISTICS,
    F_STANDARD_TABULAR_SECTIONS,
    F_PREDEFINED_DATA_UPDATE,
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

pub const CHART_OF_CALCULATION_TYPES: ClassSchema = ClassSchema {
    class: MdClass::ChartOfCalculationTypes,
    parents: &[
        MdClass::BasicDbObject,
        MdClass::DataHistorySupport,
        MdClass::AdditionalIndexesContainer,
    ],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[TransientField {
        id: FieldId("ChartOfCalculationTypes.Predefined"),
        property_id: Some("f440939a-f130-413b-9c9a-2b18c4af69c6"),
        edt_tag: "predefined",
        xml_tag: Some("Predefined"),
    }],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(XML_ORDER),
    edt_order: None,
};

/// Wire revision 35 (63 slots).
const OWNER_REV_35_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,                                          // 0
    SlotAccounting::WrappedHeader,                                        // 1
    SlotAccounting::GeneratedTypeId("Object"),                            // 2
    SlotAccounting::GeneratedValueId("Object"),                           // 3
    SlotAccounting::GeneratedTypeId("Ref"),                               // 4
    SlotAccounting::GeneratedValueId("Ref"),                              // 5
    SlotAccounting::GeneratedTypeId("Selection"),                         // 6
    SlotAccounting::GeneratedValueId("Selection"),                        // 7
    SlotAccounting::GeneratedTypeId("List"),                              // 8
    SlotAccounting::GeneratedValueId("List"),                             // 9
    SlotAccounting::GeneratedTypeId("Manager"),                           // 10
    SlotAccounting::GeneratedValueId("Manager"),                          // 11
    SlotAccounting::GeneratedTypeId("DisplacingCalculationTypes"),        // 12
    SlotAccounting::GeneratedValueId("DisplacingCalculationTypes"),       // 13
    SlotAccounting::GeneratedTypeId("DisplacingCalculationTypesRow"),     // 14
    SlotAccounting::GeneratedValueId("DisplacingCalculationTypesRow"),    // 15
    SlotAccounting::GeneratedTypeId("BaseCalculationTypes"),              // 16
    SlotAccounting::GeneratedValueId("BaseCalculationTypes"),             // 17
    SlotAccounting::GeneratedTypeId("BaseCalculationTypesRow"),           // 18
    SlotAccounting::GeneratedValueId("BaseCalculationTypesRow"),          // 19
    SlotAccounting::GeneratedTypeId("LeadingCalculationTypes"),           // 20
    SlotAccounting::GeneratedValueId("LeadingCalculationTypes"),          // 21
    SlotAccounting::GeneratedTypeId("LeadingCalculationTypesRow"),        // 22
    SlotAccounting::GeneratedValueId("LeadingCalculationTypesRow"),       // 23
    SlotAccounting::Field(F_EDIT_TYPE),                                   // 24
    SlotAccounting::Field(F_CODE_LENGTH),                                 // 25
    SlotAccounting::Field(F_CODE_TYPE),                                   // 26
    SlotAccounting::Field(F_DEPENDENCE_ON_CALCULATION_TYPES),             // 27
    SlotAccounting::Field(F_BASE_CALCULATION_TYPES),                      // 28
    SlotAccounting::Field(F_ACTION_PERIOD_USE),                           // 29
    SlotAccounting::Field(F_DESCRIPTION_LENGTH),                          // 30
    SlotAccounting::Field(F_DEFAULT_PRESENTATION),                        // 31
    SlotAccounting::Field(F_DEFAULT_OBJECT_FORM),                         // 32
    SlotAccounting::Field(F_DEFAULT_LIST_FORM),                           // 33
    SlotAccounting::Field(F_DEFAULT_CHOICE_FORM),                         // 34
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),                       // 35
    SlotAccounting::Field(F_BASED_ON),                                    // 36
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),                    // 37
    SlotAccounting::Field(F_CHOICE_MODE),                                 // 38
    SlotAccounting::Field(F_QUICK_CHOICE),                                // 39
    SlotAccounting::Field(F_INPUT_BY_STRING),                             // 40
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),                      // 41
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),                            // 42
    SlotAccounting::Field(F_STANDARD_ATTRIBUTES),                         // 43
    SlotAccounting::Field(F_STANDARD_TABULAR_SECTIONS),                   // 44
    SlotAccounting::Field(F_AUXILIARY_OBJECT_FORM),                       // 45
    SlotAccounting::Field(F_AUXILIARY_LIST_FORM),                         // 46
    SlotAccounting::Field(F_AUXILIARY_CHOICE_FORM),                       // 47
    SlotAccounting::Field(F_OBJECT_PRESENTATION),                         // 48
    SlotAccounting::Field(F_EXTENDED_OBJECT_PRESENTATION),                // 49
    SlotAccounting::Field(F_LIST_PRESENTATION),                           // 50
    SlotAccounting::Field(F_EXTENDED_LIST_PRESENTATION),                  // 51
    SlotAccounting::Field(F_EXPLANATION),                                 // 52
    SlotAccounting::Field(F_CODE_ALLOWED_LENGTH),                         // 53
    SlotAccounting::Field(F_CHARACTERISTICS),                             // 54
    SlotAccounting::Field(F_CREATE_ON_INPUT),                             // 55
    SlotAccounting::Field(F_DATA_LOCK_FIELDS),                            // 56
    SlotAccounting::Field(F_PREDEFINED_DATA_UPDATE),                      // 57
    SlotAccounting::FieldGroup(INPUT_MODES_GROUP),                        // 58
    SlotAccounting::Field(F_CHOICE_HISTORY_ON_INPUT),                     // 59
    SlotAccounting::Field(F_DATA_HISTORY),                                // 60
    SlotAccounting::Field(F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE), // 61
    SlotAccounting::Field(F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING), // 62
];

pub const OWNER_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "35",
        arity: 63,
        slots: OWNER_REV_35_SLOTS,
    },
    RevisionSpec {
        revision_tag: "34",
        arity: 61,
        slots: OWNER_REV_35_SLOTS.split_at(61).0,
    },
    RevisionSpec {
        revision_tag: "33",
        arity: 60,
        slots: OWNER_REV_35_SLOTS.split_at(60).0,
    },
];

pub const COLLECTIONS: &[DbCollectionSpec] = &[
    DbCollectionSpec {
        class_uuid: TABULAR_SECTIONS_COLLECTION_CLASS,
        xml_tag: "TabularSection",
        kind: DbCollectionKind::TabularSections(ObjectKind::ChartOfCalculationTypesTabularSection),
    },
    DbCollectionSpec {
        class_uuid: ATTRIBUTES_COLLECTION_CLASS,
        xml_tag: "Attribute",
        kind: DbCollectionKind::Attributes(ObjectKind::ChartOfCalculationTypesAttribute),
    },
    DbCollectionSpec {
        class_uuid: COMMANDS_COLLECTION_CLASS,
        xml_tag: "Command",
        kind: DbCollectionKind::Commands {
            kind: ObjectKind::ChartOfCalculationTypesCommand,
            owner_wrapper: true,
        },
    },
    DbCollectionSpec {
        class_uuid: TEMPLATES_COLLECTION_CLASS,
        xml_tag: "Template",
        kind: DbCollectionKind::Templates,
    },
    DbCollectionSpec {
        class_uuid: FORMS_COLLECTION_CLASS,
        xml_tag: "Form",
        kind: DbCollectionKind::Forms(ObjectKind::ChartOfCalculationTypesForm),
    },
];

pub const CHILD_XML_ORDER: &[&str] =
    &["Attribute", "TabularSection", "Form", "Template", "Command"];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::ChartOfCalculationTypes,
    base_profile: ProfileId::V8_3_27,
    revision: OWNER_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
