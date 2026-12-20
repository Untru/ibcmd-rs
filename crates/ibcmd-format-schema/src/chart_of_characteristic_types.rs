//! Declarative format schema for `ChartOfCharacteristicTypes` (`MdClass.xcore`).
//!
//! `class ChartOfCharacteristicTypes extends BasicDbObject, CatalogOwner,
//!  SupportFilterCriterion, DataHistorySupport, TypeDescriptionProvider,
//!  AdditionalIndexesContainer`

use crate::basic_db_object::{
    AUXILIARY_CHOICE_FORM_FIELD, AUXILIARY_FOLDER_CHOICE_FORM_FIELD, AUXILIARY_FOLDER_FORM_FIELD,
    AUXILIARY_LIST_FORM_FIELD, AUXILIARY_OBJECT_FORM_FIELD, CHOICE_HISTORY_ON_INPUT_FIELD,
    CHOICE_MODE_FIELD, CODE_ALLOWED_LENGTH_FIELD, DEFAULT_CHOICE_FORM_FIELD,
    DEFAULT_FOLDER_CHOICE_FORM_FIELD, DEFAULT_FOLDER_FORM_FIELD, DEFAULT_LIST_FORM_FIELD,
    DEFAULT_OBJECT_FORM_FIELD, DEFAULT_PRESENTATION_VALUES, DbCollectionKind, DbCollectionSpec,
    EDIT_TYPE_FIELD, EXECUTE_AFTER_WRITE_DATA_HISTORY_FIELD, F_AUXILIARY_CHOICE_FORM,
    F_AUXILIARY_FOLDER_CHOICE_FORM, F_AUXILIARY_FOLDER_FORM, F_AUXILIARY_LIST_FORM,
    F_AUXILIARY_OBJECT_FORM, F_BASED_ON, F_CHARACTERISTICS,
    F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING, F_CHOICE_HISTORY_ON_INPUT, F_CHOICE_MODE,
    F_CODE_ALLOWED_LENGTH, F_CREATE_ON_INPUT, F_DATA_HISTORY, F_DATA_LOCK_CONTROL_MODE,
    F_DATA_LOCK_FIELDS, F_DEFAULT_CHOICE_FORM, F_DEFAULT_FOLDER_CHOICE_FORM, F_DEFAULT_FOLDER_FORM,
    F_DEFAULT_LIST_FORM, F_DEFAULT_OBJECT_FORM, F_EDIT_TYPE,
    F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING, F_EXPLANATION,
    F_EXTENDED_LIST_PRESENTATION, F_EXTENDED_OBJECT_PRESENTATION, F_FULL_TEXT_SEARCH,
    F_FULL_TEXT_SEARCH_ON_INPUT_BY_STRING, F_INCLUDE_HELP_IN_CONTENTS, F_INPUT_BY_STRING,
    F_LIST_PRESENTATION, F_OBJECT_PRESENTATION, F_PREDEFINED_DATA_UPDATE, F_QUICK_CHOICE,
    F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING, F_STANDARD_ATTRIBUTES,
    F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE, F_USE_STANDARD_COMMANDS, INPUT_MODES_GROUP,
    PREDEFINED_DATA_UPDATE_FIELD, QUICK_CHOICE_FIELD, TEMPLATES_COLLECTION_CLASS,
    UPDATE_DATA_HISTORY_IMMEDIATELY_FIELD, bool_field, enum_field, int_field, ref_field,
};
use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
    TransientField,
};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, EnumEntry, FieldId, FieldSpec,
    ObjectKind, ProducedTypeSpec, ProfileDelta, ProfileId, RevisionSpec, SchemaRevision,
    SlotAccounting, ValueKind, ValueMap, XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "ChartOfCharacteristicTypes";
pub const SOURCE_FOLDER: &str = "ChartsOfCharacteristicTypes";
pub const CLASS_UUID: &str = "82a1b659-b220-4d94-a9bd-14d757b95a48";

pub const ATTRIBUTES_COLLECTION_CLASS: &str = "31182525-9346-4595-81f8-6f91a72ebe06";
pub const TABULAR_SECTIONS_COLLECTION_CLASS: &str = "54e36536-7863-42fd-bea3-c5edd3122fdc";
pub const COMMANDS_COLLECTION_CLASS: &str = "95b5e1d4-abfa-4a16-818d-a5b07b7d3f73";
pub const FORMS_COLLECTION_CLASS: &str = "eb2b78a8-40a6-4b7e-b1b3-6ca9966cbc94";

/// `CharacteristicKindCodesSeries` (`WholeCharacteristicKind` 0, `WithinSubordination` 1).
pub const CODE_SERIES_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("WholeCharacteristicKind"),
        edt: Some("WholeCharacteristicKind"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("WithinSubordination"),
        edt: Some("WithinSubordination"),
    },
]);

pub const F_CHARACTERISTIC_EXT_VALUES: FieldId =
    FieldId("ChartOfCharacteristicTypes.CharacteristicExtValues");
pub const F_TYPE: FieldId = FieldId("ChartOfCharacteristicTypes.Type");
pub const F_HIERARCHICAL: FieldId = FieldId("ChartOfCharacteristicTypes.Hierarchical");
pub const F_FOLDERS_ON_TOP: FieldId = FieldId("ChartOfCharacteristicTypes.FoldersOnTop");
pub const F_CODE_LENGTH: FieldId = FieldId("ChartOfCharacteristicTypes.CodeLength");
pub const F_DESCRIPTION_LENGTH: FieldId = FieldId("ChartOfCharacteristicTypes.DescriptionLength");
pub const F_CODE_SERIES: FieldId = FieldId("ChartOfCharacteristicTypes.CodeSeries");
pub const F_CHECK_UNIQUE: FieldId = FieldId("ChartOfCharacteristicTypes.CheckUnique");
pub const F_AUTONUMBERING: FieldId = FieldId("ChartOfCharacteristicTypes.Autonumbering");
pub const F_DEFAULT_PRESENTATION: FieldId =
    FieldId("ChartOfCharacteristicTypes.DefaultPresentation");

const OWN_FIELDS: &[FieldSpec] = &[
    ref_field(
        F_CHARACTERISTIC_EXT_VALUES,
        "c4815c10-b9a1-4144-81d3-51cb99120a8d",
        Some("Catalog"),
        "CharacteristicExtValues",
        "characteristicExtValues",
    ),
    FieldSpec {
        id: F_TYPE,
        property_id: Some("b1053250-abe6-11d4-9434-004095e12fc7"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::TypeDescription,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Type",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "type",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    bool_field(
        F_HIERARCHICAL,
        "b0ec341d-eede-4bb4-b303-ed50020b4c7f",
        "Hierarchical",
        "hierarchical",
        "false",
        "false",
    ),
    bool_field(
        F_FOLDERS_ON_TOP,
        "b69601f2-4cf6-11d4-9415-008048da11f9",
        "FoldersOnTop",
        "foldersOnTop",
        "true",
        "false",
    ),
    int_field(
        F_CODE_LENGTH,
        "37f2fa9d-b276-11d4-9435-004095e12fc7",
        "CodeLength",
        "codeLength",
        "9",
        "9",
    ),
    CODE_ALLOWED_LENGTH_FIELD,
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
        "ee20ef76-a524-4429-a738-450075908322",
        &CODE_SERIES_VALUES,
        "CodeSeries",
        "codeSeries",
        "WholeCharacteristicKind",
        "WholeCharacteristicKind",
    ),
    bool_field(
        F_CHECK_UNIQUE,
        "b69601f1-4cf6-11d4-9415-008048da11f9",
        "CheckUnique",
        "checkUnique",
        "false",
        "false",
    ),
    bool_field(
        F_AUTONUMBERING,
        "b1053251-abe6-11d4-9434-004095e12fc7",
        "Autonumbering",
        "autonumbering",
        "true",
        "false",
    ),
    enum_field(
        F_DEFAULT_PRESENTATION,
        "b316e935-1b20-4857-b29e-9b70684f9e83",
        &DEFAULT_PRESENTATION_VALUES,
        "DefaultPresentation",
        "defaultPresentation",
        "AsDescription",
        "AsDescription",
    ),
    PREDEFINED_DATA_UPDATE_FIELD,
    EDIT_TYPE_FIELD,
    QUICK_CHOICE_FIELD,
    CHOICE_MODE_FIELD,
    CHOICE_HISTORY_ON_INPUT_FIELD,
    DEFAULT_OBJECT_FORM_FIELD,
    DEFAULT_FOLDER_FORM_FIELD,
    DEFAULT_LIST_FORM_FIELD,
    DEFAULT_CHOICE_FORM_FIELD,
    DEFAULT_FOLDER_CHOICE_FORM_FIELD,
    AUXILIARY_OBJECT_FORM_FIELD,
    AUXILIARY_FOLDER_FORM_FIELD,
    AUXILIARY_LIST_FORM_FIELD,
    AUXILIARY_CHOICE_FORM_FIELD,
    AUXILIARY_FOLDER_CHOICE_FORM_FIELD,
    UPDATE_DATA_HISTORY_IMMEDIATELY_FIELD,
    EXECUTE_AFTER_WRITE_DATA_HISTORY_FIELD,
];

pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Object",
        designer_type_prefix: "ChartOfCharacteristicTypesObject",
        edt_tag: "objectType",
    },
    ProducedTypeSpec {
        category: "Ref",
        designer_type_prefix: "ChartOfCharacteristicTypesRef",
        edt_tag: "refType",
    },
    ProducedTypeSpec {
        category: "Selection",
        designer_type_prefix: "ChartOfCharacteristicTypesSelection",
        edt_tag: "selectionType",
    },
    ProducedTypeSpec {
        category: "List",
        designer_type_prefix: "ChartOfCharacteristicTypesList",
        edt_tag: "listType",
    },
    ProducedTypeSpec {
        category: "Characteristic",
        designer_type_prefix: "Characteristic",
        edt_tag: "containerType",
    },
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "ChartOfCharacteristicTypesManager",
        edt_tag: "managerType",
    },
];

pub const STANDARD_ATTRIBUTES: &[(&str, i64)] = &[
    ("PredefinedDataName", -14),
    ("ValueType", -11),
    ("Description", -9),
    ("Code", -8),
    ("IsFolder", -7),
    ("Parent", -6),
    ("Predefined", -5),
    ("DeletionMark", -4),
    ("Ref", -2),
];

const XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_USE_STANDARD_COMMANDS,
    F_INCLUDE_HELP_IN_CONTENTS,
    F_CHARACTERISTIC_EXT_VALUES,
    F_TYPE,
    F_HIERARCHICAL,
    F_FOLDERS_ON_TOP,
    F_CODE_LENGTH,
    F_CODE_ALLOWED_LENGTH,
    F_DESCRIPTION_LENGTH,
    F_CODE_SERIES,
    F_CHECK_UNIQUE,
    F_AUTONUMBERING,
    F_DEFAULT_PRESENTATION,
    F_STANDARD_ATTRIBUTES,
    F_CHARACTERISTICS,
    F_PREDEFINED_DATA_UPDATE,
    F_EDIT_TYPE,
    F_QUICK_CHOICE,
    F_CHOICE_MODE,
    F_INPUT_BY_STRING,
    F_CREATE_ON_INPUT,
    F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING,
    F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING,
    F_FULL_TEXT_SEARCH_ON_INPUT_BY_STRING,
    F_CHOICE_HISTORY_ON_INPUT,
    F_DEFAULT_OBJECT_FORM,
    F_DEFAULT_FOLDER_FORM,
    F_DEFAULT_LIST_FORM,
    F_DEFAULT_CHOICE_FORM,
    F_DEFAULT_FOLDER_CHOICE_FORM,
    F_AUXILIARY_OBJECT_FORM,
    F_AUXILIARY_FOLDER_FORM,
    F_AUXILIARY_LIST_FORM,
    F_AUXILIARY_CHOICE_FORM,
    F_AUXILIARY_FOLDER_CHOICE_FORM,
    F_BASED_ON,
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

pub const CHART_OF_CHARACTERISTIC_TYPES: ClassSchema = ClassSchema {
    class: MdClass::ChartOfCharacteristicTypes,
    parents: &[
        MdClass::BasicDbObject,
        MdClass::DataHistorySupport,
        MdClass::AdditionalIndexesContainer,
    ],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[TransientField {
        id: FieldId("ChartOfCharacteristicTypes.Predefined"),
        property_id: Some("f440939a-f130-413b-9c9a-2b18c4af69c6"),
        edt_tag: "predefined",
        xml_tag: Some("Predefined"),
    }],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(XML_ORDER),
    edt_order: None,
};

/// Wire revision 34 (59 slots).
const OWNER_REV_34_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,                                          // 0
    SlotAccounting::GeneratedTypeId("Object"),                            // 1
    SlotAccounting::GeneratedValueId("Object"),                           // 2
    SlotAccounting::GeneratedTypeId("Ref"),                               // 3
    SlotAccounting::GeneratedValueId("Ref"),                              // 4
    SlotAccounting::GeneratedTypeId("Selection"),                         // 5
    SlotAccounting::GeneratedValueId("Selection"),                        // 6
    SlotAccounting::GeneratedTypeId("List"),                              // 7
    SlotAccounting::GeneratedValueId("List"),                             // 8
    SlotAccounting::GeneratedTypeId("Characteristic"),                    // 9
    SlotAccounting::GeneratedValueId("Characteristic"),                   // 10
    SlotAccounting::GeneratedTypeId("Manager"),                           // 11
    SlotAccounting::GeneratedValueId("Manager"),                          // 12
    SlotAccounting::WrappedHeader,                                        // 13
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),                       // 14
    SlotAccounting::Field(F_BASED_ON),                                    // 15
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),                    // 16
    SlotAccounting::Field(F_CHARACTERISTIC_EXT_VALUES),                   // 17
    SlotAccounting::Field(F_TYPE),                                        // 18
    SlotAccounting::Field(F_HIERARCHICAL),                                // 19
    SlotAccounting::Field(F_FOLDERS_ON_TOP),                              // 20
    SlotAccounting::Field(F_CODE_LENGTH),                                 // 21
    SlotAccounting::Field(F_AUTONUMBERING),                               // 22
    SlotAccounting::Field(F_DESCRIPTION_LENGTH),                          // 23
    SlotAccounting::Field(F_DEFAULT_PRESENTATION),                        // 24
    SlotAccounting::Field(F_EDIT_TYPE),                                   // 25
    SlotAccounting::Field(F_DEFAULT_OBJECT_FORM),                         // 26
    SlotAccounting::Field(F_DEFAULT_FOLDER_FORM),                         // 27
    SlotAccounting::Field(F_DEFAULT_LIST_FORM),                           // 28
    SlotAccounting::Field(F_DEFAULT_CHOICE_FORM),                         // 29
    SlotAccounting::Field(F_DEFAULT_FOLDER_CHOICE_FORM),                  // 30
    SlotAccounting::Field(F_CHOICE_MODE),                                 // 31
    SlotAccounting::Field(F_QUICK_CHOICE),                                // 32
    SlotAccounting::Field(F_INPUT_BY_STRING),                             // 33
    SlotAccounting::Field(F_CHECK_UNIQUE),                                // 34
    SlotAccounting::Field(F_CODE_SERIES),                                 // 35
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),                      // 36
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),                            // 37
    SlotAccounting::Field(F_STANDARD_ATTRIBUTES),                         // 38
    SlotAccounting::Field(F_AUXILIARY_OBJECT_FORM),                       // 39
    SlotAccounting::Field(F_AUXILIARY_FOLDER_FORM),                       // 40
    SlotAccounting::Field(F_AUXILIARY_LIST_FORM),                         // 41
    SlotAccounting::Field(F_AUXILIARY_CHOICE_FORM),                       // 42
    SlotAccounting::Field(F_AUXILIARY_FOLDER_CHOICE_FORM),                // 43
    SlotAccounting::Field(F_OBJECT_PRESENTATION),                         // 44
    SlotAccounting::Field(F_EXTENDED_OBJECT_PRESENTATION),                // 45
    SlotAccounting::Field(F_LIST_PRESENTATION),                           // 46
    SlotAccounting::Field(F_EXTENDED_LIST_PRESENTATION),                  // 47
    SlotAccounting::Field(F_EXPLANATION),                                 // 48
    SlotAccounting::Field(F_CODE_ALLOWED_LENGTH),                         // 49
    SlotAccounting::Field(F_CHARACTERISTICS),                             // 50
    SlotAccounting::Field(F_CREATE_ON_INPUT),                             // 51
    SlotAccounting::Field(F_DATA_LOCK_FIELDS),                            // 52
    SlotAccounting::Field(F_PREDEFINED_DATA_UPDATE),                      // 53
    SlotAccounting::FieldGroup(INPUT_MODES_GROUP),                        // 54
    SlotAccounting::Field(F_CHOICE_HISTORY_ON_INPUT),                     // 55
    SlotAccounting::Field(F_DATA_HISTORY),                                // 56
    SlotAccounting::Field(F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE), // 57
    SlotAccounting::Field(F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING), // 58
];

/// Declarative owner revisions: current 34 (59 slots), historical 33 (57 slots),
/// historical 32 (56 slots).
pub const OWNER_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "34",
        arity: 59,
        slots: OWNER_REV_34_SLOTS,
    },
    RevisionSpec {
        revision_tag: "33",
        arity: 57,
        slots: OWNER_REV_34_SLOTS.split_at(57).0,
    },
    RevisionSpec {
        revision_tag: "32",
        arity: 56,
        slots: OWNER_REV_34_SLOTS.split_at(56).0,
    },
];

pub const COLLECTIONS: &[DbCollectionSpec] = &[
    DbCollectionSpec {
        class_uuid: ATTRIBUTES_COLLECTION_CLASS,
        xml_tag: "Attribute",
        kind: DbCollectionKind::Attributes(ObjectKind::ChartOfCharacteristicTypesAttribute),
    },
    DbCollectionSpec {
        class_uuid: TEMPLATES_COLLECTION_CLASS,
        xml_tag: "Template",
        kind: DbCollectionKind::Templates,
    },
    DbCollectionSpec {
        class_uuid: TABULAR_SECTIONS_COLLECTION_CLASS,
        xml_tag: "TabularSection",
        kind: DbCollectionKind::TabularSections(
            ObjectKind::ChartOfCharacteristicTypesTabularSection,
        ),
    },
    DbCollectionSpec {
        class_uuid: COMMANDS_COLLECTION_CLASS,
        xml_tag: "Command",
        kind: DbCollectionKind::Commands {
            kind: ObjectKind::ChartOfCharacteristicTypesCommand,
            owner_wrapper: true,
        },
    },
    DbCollectionSpec {
        class_uuid: FORMS_COLLECTION_CLASS,
        xml_tag: "Form",
        kind: DbCollectionKind::Forms(ObjectKind::ChartOfCharacteristicTypesForm),
    },
];

pub const CHILD_XML_ORDER: &[&str] =
    &["Attribute", "TabularSection", "Form", "Template", "Command"];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::ChartOfCharacteristicTypes,
    base_profile: ProfileId::V8_3_27,
    revision: OWNER_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
