//! Declarative format schema for `ChartOfAccounts` (`MdClass.xcore`).
//!
//! `class ChartOfAccounts extends BasicDbObject, CatalogOwner, SupportFilterCriterion,
//!  StandardTabularPartSource, DataHistorySupport, AdditionalIndexesContainer`

use crate::basic_db_object::{
    AUXILIARY_CHOICE_FORM_FIELD, AUXILIARY_LIST_FORM_FIELD, AUXILIARY_OBJECT_FORM_FIELD,
    CHOICE_HISTORY_ON_INPUT_FIELD, CHOICE_MODE_FIELD, DEFAULT_CHOICE_FORM_FIELD,
    DEFAULT_LIST_FORM_FIELD, DEFAULT_OBJECT_FORM_FIELD, DEFAULT_PRESENTATION_VALUES,
    DbCollectionKind, DbCollectionSpec, EDIT_TYPE_FIELD, EXECUTE_AFTER_WRITE_DATA_HISTORY_FIELD,
    F_AUXILIARY_CHOICE_FORM, F_AUXILIARY_LIST_FORM, F_AUXILIARY_OBJECT_FORM, F_BASED_ON,
    F_CHARACTERISTICS, F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING, F_CHOICE_HISTORY_ON_INPUT,
    F_CHOICE_MODE, F_CREATE_ON_INPUT, F_DATA_HISTORY, F_DATA_LOCK_CONTROL_MODE, F_DATA_LOCK_FIELDS,
    F_DEFAULT_CHOICE_FORM, F_DEFAULT_LIST_FORM, F_DEFAULT_OBJECT_FORM, F_EDIT_TYPE,
    F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING, F_EXPLANATION,
    F_EXTENDED_LIST_PRESENTATION, F_EXTENDED_OBJECT_PRESENTATION, F_FULL_TEXT_SEARCH,
    F_FULL_TEXT_SEARCH_ON_INPUT_BY_STRING, F_INCLUDE_HELP_IN_CONTENTS, F_INPUT_BY_STRING,
    F_LIST_PRESENTATION, F_OBJECT_PRESENTATION, F_PREDEFINED_DATA_UPDATE, F_QUICK_CHOICE,
    F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING, F_STANDARD_ATTRIBUTES, F_STANDARD_TABULAR_SECTIONS,
    F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE, F_USE_STANDARD_COMMANDS, INPUT_MODES_GROUP,
    PREDEFINED_DATA_UPDATE_FIELD, QUICK_CHOICE_FIELD, STANDARD_TABULAR_SECTIONS_FIELD,
    StandardTabularSectionSpec, TEMPLATES_COLLECTION_CLASS, UPDATE_DATA_HISTORY_IMMEDIATELY_FIELD,
    bool_field, enum_field, int_field, ref_field, str_field,
};
use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
    TransientField,
};
use crate::{
    BaseObjectSchema, EnumEntry, FieldId, FieldSpec, ObjectKind, ProducedTypeSpec, ProfileDelta,
    ProfileId, RevisionSpec, SlotAccounting, ValueMap,
};

pub const KIND: &str = "ChartOfAccounts";
pub const SOURCE_FOLDER: &str = "ChartsOfAccounts";
pub const CLASS_UUID: &str = "238e7e88-3c5f-48b2-8a3b-81ebbecb20ed";

pub const COMMANDS_COLLECTION_CLASS: &str = "0df30176-6865-4787-9fc8-609eb144174f";
pub const TABULAR_SECTIONS_COLLECTION_CLASS: &str = "4c7fec95-d1bd-4508-8a01-f1db090d9af8";
pub const FORMS_COLLECTION_CLASS: &str = "5372e285-03db-4f8c-8565-fe56f1aea40e";
pub const ATTRIBUTES_COLLECTION_CLASS: &str = "6e65cbf5-daa8-4d8d-bef8-59723f4e5777";
pub const ACCOUNTING_FLAGS_COLLECTION_CLASS: &str = "78bd1243-c4df-46c3-8138-e147465cb9a4";
pub const EXT_DIMENSION_ACCOUNTING_FLAGS_COLLECTION_CLASS: &str =
    "c70ca527-5042-4cad-a315-dcb4007e32a3";

/// `CharOfAccountCodeSeries` (`WholeChartOfAccounts` 0, `WithinSubordination` 1).
pub const CODE_SERIES_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("WholeChartOfAccounts"),
        edt: Some("WholeChartOfAccounts"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("WithinSubordination"),
        edt: Some("WithinSubordination"),
    },
]);

pub const F_EXT_DIMENSION_TYPES: FieldId = FieldId("ChartOfAccounts.ExtDimensionTypes");
pub const F_MAX_EXT_DIMENSION_COUNT: FieldId = FieldId("ChartOfAccounts.MaxExtDimensionCount");
pub const F_CODE_MASK: FieldId = FieldId("ChartOfAccounts.CodeMask");
pub const F_CODE_LENGTH: FieldId = FieldId("ChartOfAccounts.CodeLength");
pub const F_DESCRIPTION_LENGTH: FieldId = FieldId("ChartOfAccounts.DescriptionLength");
pub const F_CODE_SERIES: FieldId = FieldId("ChartOfAccounts.CodeSeries");
pub const F_CHECK_UNIQUE: FieldId = FieldId("ChartOfAccounts.CheckUnique");
pub const F_DEFAULT_PRESENTATION: FieldId = FieldId("ChartOfAccounts.DefaultPresentation");
pub const F_AUTO_ORDER_BY_CODE: FieldId = FieldId("ChartOfAccounts.AutoOrderByCode");
pub const F_ORDER_LENGTH: FieldId = FieldId("ChartOfAccounts.OrderLength");

const OWN_FIELDS: &[FieldSpec] = &[
    ref_field(
        F_EXT_DIMENSION_TYPES,
        "9f661c27-0d81-4c62-8cd7-244ddc08bbcb",
        Some("ChartOfCharacteristicTypes"),
        "ExtDimensionTypes",
        "extDimensionTypes",
    ),
    int_field(
        F_MAX_EXT_DIMENSION_COUNT,
        "0ed584f0-f683-4c88-a705-9542c1297359",
        "MaxExtDimensionCount",
        "maxExtDimensionCount",
        "0",
        "0",
    ),
    str_field(
        F_CODE_MASK,
        "1233a6f9-2930-4655-a070-09f3d2142c47",
        "CodeMask",
        "codeMask",
    ),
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
        F_CODE_SERIES,
        "269d93bb-9157-4c18-919e-0c21b649596a",
        &CODE_SERIES_VALUES,
        "CodeSeries",
        "codeSeries",
        "WholeChartOfAccounts",
        "WholeChartOfAccounts",
    ),
    bool_field(
        F_CHECK_UNIQUE,
        "b69601f1-4cf6-11d4-9415-008048da11f9",
        "CheckUnique",
        "checkUnique",
        "false",
        "false",
    ),
    enum_field(
        F_DEFAULT_PRESENTATION,
        "ca303338-c5be-449c-9936-7f80a2ce2544",
        &DEFAULT_PRESENTATION_VALUES,
        "DefaultPresentation",
        "defaultPresentation",
        "AsCode",
        "AsCode",
    ),
    STANDARD_TABULAR_SECTIONS_FIELD,
    PREDEFINED_DATA_UPDATE_FIELD,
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
    bool_field(
        F_AUTO_ORDER_BY_CODE,
        "5d4adc0c-c59d-4ce5-aa4b-87db885f5d51",
        "AutoOrderByCode",
        "autoOrderByCode",
        "false",
        "false",
    ),
    int_field(
        F_ORDER_LENGTH,
        "a68050bb-abb0-4f4a-93b0-7512211e20e1",
        "OrderLength",
        "orderLength",
        "5",
        "5",
    ),
    UPDATE_DATA_HISTORY_IMMEDIATELY_FIELD,
    EXECUTE_AFTER_WRITE_DATA_HISTORY_FIELD,
];

pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Object",
        designer_type_prefix: "ChartOfAccountsObject",
        edt_tag: "objectType",
    },
    ProducedTypeSpec {
        category: "Ref",
        designer_type_prefix: "ChartOfAccountsRef",
        edt_tag: "refType",
    },
    ProducedTypeSpec {
        category: "Selection",
        designer_type_prefix: "ChartOfAccountsSelection",
        edt_tag: "selectionType",
    },
    ProducedTypeSpec {
        category: "List",
        designer_type_prefix: "ChartOfAccountsList",
        edt_tag: "listType",
    },
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "ChartOfAccountsManager",
        edt_tag: "managerType",
    },
    ProducedTypeSpec {
        category: "ExtDimensionTypes",
        designer_type_prefix: "ChartOfAccountsExtDimensionTypes",
        edt_tag: "extDimensionTypes",
    },
    ProducedTypeSpec {
        category: "ExtDimensionTypesRow",
        designer_type_prefix: "ChartOfAccountsExtDimensionTypesRow",
        edt_tag: "extDimensionTypesRow",
    },
];

pub const STANDARD_ATTRIBUTES: &[(&str, i64)] = &[
    ("PredefinedDataName", -28),
    ("Order", -17),
    ("OffBalance", -11),
    ("Type", -10),
    ("Description", -8),
    ("Code", -7),
    ("Parent", -6),
    ("Predefined", -5),
    ("DeletionMark", -4),
    ("Ref", -2),
];

pub const STANDARD_TABULAR_SECTIONS: &[StandardTabularSectionSpec] =
    &[StandardTabularSectionSpec {
        name: "ExtDimensionTypes",
        marker: -12,
        attribute_codes: &[
            ("TurnoversOnly", -15),
            ("Predefined", -14),
            ("ExtDimensionType", -13),
            ("LineNumber", -12),
        ],
    }];

const XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_USE_STANDARD_COMMANDS,
    F_INCLUDE_HELP_IN_CONTENTS,
    F_BASED_ON,
    F_EXT_DIMENSION_TYPES,
    F_MAX_EXT_DIMENSION_COUNT,
    F_CODE_MASK,
    F_CODE_LENGTH,
    F_DESCRIPTION_LENGTH,
    F_CODE_SERIES,
    F_CHECK_UNIQUE,
    F_DEFAULT_PRESENTATION,
    F_STANDARD_ATTRIBUTES,
    F_CHARACTERISTICS,
    F_STANDARD_TABULAR_SECTIONS,
    F_PREDEFINED_DATA_UPDATE,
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
    F_AUTO_ORDER_BY_CODE,
    F_ORDER_LENGTH,
    F_DATA_LOCK_FIELDS,
    F_DATA_LOCK_CONTROL_MODE,
    F_FULL_TEXT_SEARCH,
    F_DATA_HISTORY,
    F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE,
    F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING,
    F_OBJECT_PRESENTATION,
    F_EXTENDED_OBJECT_PRESENTATION,
    F_LIST_PRESENTATION,
    F_EXTENDED_LIST_PRESENTATION,
    F_EXPLANATION,
];

pub const CHART_OF_ACCOUNTS: ClassSchema = ClassSchema {
    class: MdClass::ChartOfAccounts,
    parents: &[
        MdClass::BasicDbObject,
        MdClass::DataHistorySupport,
        MdClass::AdditionalIndexesContainer,
    ],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[TransientField {
        id: FieldId("ChartOfAccounts.Predefined"),
        property_id: Some("f440939a-f130-413b-9c9a-2b18c4af69c6"),
        edt_tag: "predefined",
        xml_tag: Some("Predefined"),
    }],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(XML_ORDER),
    edt_order: None,
};

/// Wire revision 32 (57 slots).
const OWNER_REV_32_SLOTS: &[SlotAccounting] = &[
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
    SlotAccounting::GeneratedTypeId("ExtDimensionTypes"),                 // 11
    SlotAccounting::GeneratedValueId("ExtDimensionTypes"),                // 12
    SlotAccounting::GeneratedTypeId("ExtDimensionTypesRow"),              // 13
    SlotAccounting::GeneratedValueId("ExtDimensionTypesRow"),             // 14
    SlotAccounting::WrappedHeader,                                        // 15
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),                       // 16
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),                    // 17
    SlotAccounting::Field(F_BASED_ON),                                    // 18
    SlotAccounting::Field(F_EXT_DIMENSION_TYPES),                         // 19
    SlotAccounting::Field(F_MAX_EXT_DIMENSION_COUNT),                     // 20
    SlotAccounting::Field(F_CODE_MASK),                                   // 21
    SlotAccounting::Field(F_CODE_LENGTH),                                 // 22
    SlotAccounting::Field(F_DESCRIPTION_LENGTH),                          // 23
    SlotAccounting::Field(F_AUTO_ORDER_BY_CODE),                          // 24
    SlotAccounting::Field(F_ORDER_LENGTH),                                // 25
    SlotAccounting::Field(F_DEFAULT_PRESENTATION),                        // 26
    SlotAccounting::Field(F_EDIT_TYPE),                                   // 27
    SlotAccounting::Field(F_DEFAULT_OBJECT_FORM),                         // 28
    SlotAccounting::Field(F_DEFAULT_LIST_FORM),                           // 29
    SlotAccounting::Field(F_DEFAULT_CHOICE_FORM),                         // 30
    SlotAccounting::Field(F_CHOICE_MODE),                                 // 31
    SlotAccounting::Field(F_QUICK_CHOICE),                                // 32
    SlotAccounting::Field(F_INPUT_BY_STRING),                             // 33
    SlotAccounting::Field(F_CHECK_UNIQUE),                                // 34
    SlotAccounting::Field(F_CODE_SERIES),                                 // 35
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),                      // 36
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),                            // 37
    SlotAccounting::Field(F_STANDARD_ATTRIBUTES),                         // 38
    SlotAccounting::Field(F_STANDARD_TABULAR_SECTIONS),                   // 39
    SlotAccounting::Field(F_AUXILIARY_OBJECT_FORM),                       // 40
    SlotAccounting::Field(F_AUXILIARY_LIST_FORM),                         // 41
    SlotAccounting::Field(F_AUXILIARY_CHOICE_FORM),                       // 42
    SlotAccounting::Field(F_OBJECT_PRESENTATION),                         // 43
    SlotAccounting::Field(F_EXTENDED_OBJECT_PRESENTATION),                // 44
    SlotAccounting::Field(F_LIST_PRESENTATION),                           // 45
    SlotAccounting::Field(F_EXTENDED_LIST_PRESENTATION),                  // 46
    SlotAccounting::Field(F_EXPLANATION),                                 // 47
    SlotAccounting::Field(F_CHARACTERISTICS),                             // 48
    SlotAccounting::Field(F_CREATE_ON_INPUT),                             // 49
    SlotAccounting::Field(F_DATA_LOCK_FIELDS),                            // 50
    SlotAccounting::Field(F_PREDEFINED_DATA_UPDATE),                      // 51
    SlotAccounting::FieldGroup(INPUT_MODES_GROUP),                        // 52
    SlotAccounting::Field(F_CHOICE_HISTORY_ON_INPUT),                     // 53
    SlotAccounting::Field(F_DATA_HISTORY),                                // 54
    SlotAccounting::Field(F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE), // 55
    SlotAccounting::Field(F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING), // 56
];

pub const OWNER_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "32",
        arity: 57,
        slots: OWNER_REV_32_SLOTS,
    },
    RevisionSpec {
        revision_tag: "31",
        arity: 55,
        slots: OWNER_REV_32_SLOTS.split_at(55).0,
    },
    RevisionSpec {
        revision_tag: "30",
        arity: 54,
        slots: OWNER_REV_32_SLOTS.split_at(54).0,
    },
];

pub const COLLECTIONS: &[DbCollectionSpec] = &[
    DbCollectionSpec {
        class_uuid: COMMANDS_COLLECTION_CLASS,
        xml_tag: "Command",
        kind: DbCollectionKind::Commands {
            kind: ObjectKind::ChartOfAccountsCommand,
            owner_wrapper: true,
        },
    },
    DbCollectionSpec {
        class_uuid: TEMPLATES_COLLECTION_CLASS,
        xml_tag: "Template",
        kind: DbCollectionKind::Templates,
    },
    DbCollectionSpec {
        class_uuid: TABULAR_SECTIONS_COLLECTION_CLASS,
        xml_tag: "TabularSection",
        kind: DbCollectionKind::TabularSections(ObjectKind::ChartOfAccountsTabularSection),
    },
    DbCollectionSpec {
        class_uuid: FORMS_COLLECTION_CLASS,
        xml_tag: "Form",
        kind: DbCollectionKind::Forms(ObjectKind::ChartOfAccountsForm),
    },
    DbCollectionSpec {
        class_uuid: ATTRIBUTES_COLLECTION_CLASS,
        xml_tag: "Attribute",
        kind: DbCollectionKind::Attributes(ObjectKind::ChartOfAccountsAttribute),
    },
    DbCollectionSpec {
        class_uuid: ACCOUNTING_FLAGS_COLLECTION_CLASS,
        xml_tag: "AccountingFlag",
        kind: DbCollectionKind::Attributes(ObjectKind::AccountingFlag),
    },
    DbCollectionSpec {
        class_uuid: EXT_DIMENSION_ACCOUNTING_FLAGS_COLLECTION_CLASS,
        xml_tag: "ExtDimensionAccountingFlag",
        kind: DbCollectionKind::Attributes(ObjectKind::ExtDimensionAccountingFlag),
    },
];

pub const CHILD_XML_ORDER: &[&str] = &[
    "Attribute",
    "TabularSection",
    "AccountingFlag",
    "ExtDimensionAccountingFlag",
    "Form",
    "Template",
    "Command",
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::ChartOfAccounts,
    base_profile: ProfileId::V8_3_27,
    revision: OWNER_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
