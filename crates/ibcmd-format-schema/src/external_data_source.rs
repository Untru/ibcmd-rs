//! Declarative `ClassSchema` and versioned wire layout for `ExternalDataSource`
//! and its full child hierarchy:
//! - `ExternalDataSource` (`Function`, `Table`, `Cube`)
//! - `ExternalDataSourceFunction`
//! - `ExternalDataSourceTable` (`Field`, `TableForm`, `TableCommand`, `Template`)
//! - `ExternalDataSourceField`
//! - `ExternalDataSourceCube` (`DimensionTable`, `Dimension`, `Resource`, `CubeForm`, `CubeCommand`, `Template`)
//! - `ExternalDataSourceCubeDimension`
//! - `ExternalDataSourceCubeResource`
//! - `ExternalDataSourceCubeDimensionTable` (`Field`, `DimensionTableForm`, `DimensionTableCommand`, `Template`)
//!
//! Mirrors EDT 2026.1 `MdClass.xcore` lines 3688-4100 with `@MdProperty` UUIDs
//! on every field and zero copy-paste of shared `BasicDbObject`/`BasicFeature`
//! fields.

use crate::basic_db_object::{
    BASED_ON_FIELD, CHARACTERISTICS_FIELD, CHOICE_DATA_GET_MODE_FIELD,
    CHOICE_HISTORY_ON_INPUT_FIELD, CREATE_ON_INPUT_FIELD, DATA_LOCK_CONTROL_MODE_FIELD,
    DATA_LOCK_CONTROL_MODE_VALUES, DATA_LOCK_FIELDS_FIELD, DEFAULT_CHOICE_FORM_FIELD,
    DEFAULT_LIST_FORM_FIELD, DEFAULT_OBJECT_FORM_FIELD, DbCollectionKind, DbCollectionSpec,
    EXPLANATION_FIELD, EXTENDED_LIST_PRESENTATION_FIELD, EXTENDED_OBJECT_PRESENTATION_FIELD,
    F_BASED_ON, F_CHARACTERISTICS, F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING,
    F_CHOICE_HISTORY_ON_INPUT, F_CREATE_ON_INPUT, F_DATA_LOCK_CONTROL_MODE, F_DATA_LOCK_FIELDS,
    F_DEFAULT_CHOICE_FORM, F_DEFAULT_LIST_FORM, F_DEFAULT_OBJECT_FORM, F_EXPLANATION,
    F_EXTENDED_LIST_PRESENTATION, F_EXTENDED_OBJECT_PRESENTATION, F_INCLUDE_HELP_IN_CONTENTS,
    F_INPUT_BY_STRING, F_LIST_PRESENTATION, F_OBJECT_PRESENTATION,
    F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING, F_USE_STANDARD_COMMANDS,
    INCLUDE_HELP_IN_CONTENTS_FIELD, INPUT_BY_STRING_FIELD, LIST_PRESENTATION_FIELD,
    OBJECT_PRESENTATION_FIELD, SEARCH_STRING_MODE_FIELD, TEMPLATES_COLLECTION_CLASS,
    USE_STANDARD_COMMANDS_FIELD, bool_field, enum_field, ref_field, str_field, uint_field,
};
use crate::basic_feature::{
    F_CHOICE_FOLDERS_AND_ITEMS, F_CHOICE_FORM, F_CHOICE_PARAMETER_LINKS, F_CHOICE_PARAMETERS,
    F_CREATE_ON_INPUT as F_FEATURE_CREATE_ON_INPUT, F_EDIT_FORMAT, F_EXTENDED_EDIT,
    F_FILL_CHECKING, F_FILL_FROM_FILLING_VALUE, F_FILL_VALUE, F_FORMAT, F_LINK_BY_TYPE,
    F_MARK_NEGATIVES, F_MASK, F_MAX_VALUE, F_MIN_VALUE, F_MULTI_LINE, F_PASSWORD_MODE,
    F_QUICK_CHOICE, F_TOOL_TIP, F_TYPE, FILL_FROM_FILLING_VALUE_FIELD, FILL_VALUE_FIELD,
};
use crate::basic_form::{
    EXTERNAL_DATA_SOURCE_CUBE_FORM_CLASS, EXTERNAL_DATA_SOURCE_DIMENSION_TABLE_FORM_CLASS,
    EXTERNAL_DATA_SOURCE_TABLE_FORM_CLASS,
};
use crate::basic_register::{
    EDIT_TYPE_FIELD, EXTENDED_RECORD_PRESENTATION_FIELD, F_EDIT_TYPE,
    F_EXTENDED_RECORD_PRESENTATION, F_RECORD_PRESENTATION, RECORD_PRESENTATION_FIELD,
};
use crate::common_command::{
    EXTERNAL_DATA_SOURCE_CUBE_COMMAND_CLASS, EXTERNAL_DATA_SOURCE_DIMENSION_TABLE_COMMAND_CLASS,
    EXTERNAL_DATA_SOURCE_TABLE_COMMAND_CLASS,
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

// ---------------------------------------------------------------------------
// Platform class UUIDs (`MdClass.xcore`)
// ---------------------------------------------------------------------------

pub const EXTERNAL_DATA_SOURCE_CLASS: &str = "5274d9fc-9c3a-4a71-8f5e-a0db8ab23de5";

/// Uncontrolled property defaults the adopted-object encoder writes when the
/// source XML omitted them (measured in 8.3.27.2214).
pub const ADOPTED_DEFAULT_PROPERTIES: &[(&str, &str)] =
    &[("Synonym", ""), ("DataLockControlMode", "Automatic")];
pub const TABLE_CLASS: &str = "e3403acd-1c95-421b-87e4-4dfa29d38b52";
pub const FIELD_CLASS: &str = "c7075688-01c1-41ba-bd1c-1023c8189079";
pub const CUBE_CLASS: &str = "2bb208ca-e441-4023-9ab9-32a7807a85d0";
pub const DIMENSION_TABLE_CLASS: &str = "631411f3-8c65-4066-a78f-57a72e015c1c";
pub const CUBE_DIMENSION_CLASS: &str = "7374aaf6-fe8c-4bba-8574-2075a293f0b6";
pub const CUBE_RESOURCE_CLASS: &str = "cead2290-2080-4077-a57b-73051d618683";
pub const FUNCTION_CLASS: &str = "a98a108a-49a0-4dcf-bfd0-aa4b89eeb3f5";

// ---------------------------------------------------------------------------
// Enumerations
// ---------------------------------------------------------------------------

/// `ExternalDataSourceTableType` (`Table` 0, `Expression` 1).
pub const TABLE_TYPE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Table"),
        edt: Some("Table"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Expression"),
        edt: Some("Expression"),
    },
]);

/// `ExternalDataSourceTableDataType` (`ObjectData` 0, `NonobjectData` 1).
pub const TABLE_DATA_TYPE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("ObjectData"),
        edt: Some("ObjectData"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("NonobjectData"),
        edt: Some("NonobjectData"),
    },
]);

/// `TransactionsIsolationLevel` (`Auto` 0 .. `Serializable` 4).
pub const TRANSACTIONS_ISOLATION_LEVEL_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Auto"),
        edt: Some("Auto"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("ReadUncommitted"),
        edt: Some("ReadUncommitted"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("ReadCommitted"),
        edt: Some("ReadCommitted"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("RepeatableRead"),
        edt: Some("RepeatableRead"),
    },
    EnumEntry {
        brace: "4",
        xml: Some("Serializable"),
        edt: Some("Serializable"),
    },
]);

/// `Table` search-modes 2-field group `{SearchStringMode, 2, ChoiceDataGetMode}`.
pub const TABLE_SEARCH_MODES_GROUP: &[FieldId] = &[
    F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING,
    F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING,
];

// ---------------------------------------------------------------------------
// Root `ExternalDataSource`
// ---------------------------------------------------------------------------

pub const F_EDS_DATA_LOCK_CONTROL_MODE: FieldId = FieldId("ExternalDataSource.DataLockControlMode");

const EDS_OWN_FIELDS: &[FieldSpec] = &[enum_field(
    F_EDS_DATA_LOCK_CONTROL_MODE,
    "e62bec13-4f7e-45ab-adba-b1348364bb48",
    &DATA_LOCK_CONTROL_MODE_VALUES,
    "DataLockControlMode",
    "dataLockControlMode",
    "Managed",
    "Automatic",
)];

const EDS_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_EDS_DATA_LOCK_CONTROL_MODE,
];

pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "ExternalDataSourceManager",
        edt_tag: "managerType",
    },
    ProducedTypeSpec {
        category: "TablesManager",
        designer_type_prefix: "ExternalDataSourceTablesManager",
        edt_tag: "tablesManagerType",
    },
    ProducedTypeSpec {
        category: "CubesManager",
        designer_type_prefix: "ExternalDataSourceCubesManager",
        edt_tag: "cubesManagerType",
    },
];

pub const EXTERNAL_DATA_SOURCE: ClassSchema = ClassSchema {
    class: MdClass::ExternalDataSource,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: EDS_OWN_FIELDS,
    transient: &[TransientField {
        id: FieldId("ExternalDataSource.SuppressObject"),
        property_id: Some("a8f3f746-c15c-4bc3-970f-4d8c80a97577"),
        edt_tag: "suppressObject",
        xml_tag: None,
    }],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(EDS_XML_ORDER),
    edt_order: None,
};

pub const REV_2_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::WrappedHeader,
    SlotAccounting::GeneratedTypeId("Manager"),
    SlotAccounting::GeneratedValueId("Manager"),
    SlotAccounting::GeneratedTypeId("TablesManager"),
    SlotAccounting::GeneratedValueId("TablesManager"),
    SlotAccounting::GeneratedTypeId("CubesManager"),
    SlotAccounting::GeneratedValueId("CubesManager"),
    SlotAccounting::ConstDefault("0"),
    SlotAccounting::Field(F_EDS_DATA_LOCK_CONTROL_MODE),
];

pub const OWNER_REVISIONS: &[RevisionSpec] = &[RevisionSpec {
    revision_tag: "2",
    arity: 10,
    slots: REV_2_SLOTS,
}];

/// Stored collections on `ExternalDataSource` `{1, <owner>, 3, ...}` (UUID-sorted).
pub const COLLECTIONS: &[DbCollectionSpec] = &[
    DbCollectionSpec {
        class_uuid: CUBE_CLASS,
        xml_tag: "Cube",
        kind: DbCollectionKind::OwnedRefs {
            kind: ObjectKind::ExternalDataSourceCube,
            xml_tag: "Cube",
        },
    },
    DbCollectionSpec {
        class_uuid: FUNCTION_CLASS,
        xml_tag: "Function",
        kind: DbCollectionKind::Attributes(ObjectKind::ExternalDataSourceFunction),
    },
    DbCollectionSpec {
        class_uuid: TABLE_CLASS,
        xml_tag: "Table",
        kind: DbCollectionKind::OwnedRefs {
            kind: ObjectKind::ExternalDataSourceTable,
            xml_tag: "Table",
        },
    },
];

pub const CHILD_XML_ORDER: &[&str] = &["Table", "Cube", "Function"];

// ---------------------------------------------------------------------------
// `ExternalDataSourceFunction`
// ---------------------------------------------------------------------------

pub const F_RETURN_VALUE: FieldId = FieldId("ExternalDataSourceFunction.ReturnValue");
pub const F_FUNCTION_EXPRESSION: FieldId =
    FieldId("ExternalDataSourceFunction.ExpressionInDataSource");

const FUNCTION_OWN_FIELDS: &[FieldSpec] = &[
    bool_field(
        F_RETURN_VALUE,
        "1a732a15-aa56-46ed-a102-352eb30cd90c",
        "ReturnValue",
        "returnValue",
        "false",
        "false",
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
    FieldSpec {
        id: F_FUNCTION_EXPRESSION,
        property_id: Some("e02e90ab-b2ad-45c6-9025-907785e83212"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "ExpressionInDataSource",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "expressionInDataSource",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

const FUNCTION_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_RETURN_VALUE,
    F_TYPE,
    F_FUNCTION_EXPRESSION,
];

pub const EXTERNAL_DATA_SOURCE_FUNCTION: ClassSchema = ClassSchema {
    class: MdClass::ExternalDataSourceFunction,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: FUNCTION_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(FUNCTION_XML_ORDER),
    edt_order: None,
};

pub const FUNCTION_REV_0_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput, // `{27, {2, header, Type}, ...}` body
    SlotAccounting::Field(F_RETURN_VALUE),
    SlotAccounting::Field(F_FUNCTION_EXPRESSION),
];

// ---------------------------------------------------------------------------
// `ExternalDataSourceTable`
// ---------------------------------------------------------------------------

pub const F_TABLE_TYPE: FieldId = FieldId("ExternalDataSourceTable.TableType");
pub const F_TABLE_NAME_IN_DATA_SOURCE: FieldId =
    FieldId("ExternalDataSourceTable.NameInDataSource");
pub const F_TABLE_EXPRESSION_IN_DATA_SOURCE: FieldId =
    FieldId("ExternalDataSourceTable.ExpressionInDataSource");
pub const F_TABLE_DATA_TYPE: FieldId = FieldId("ExternalDataSourceTable.TableDataType");
pub const F_KEY_FIELDS: FieldId = FieldId("ExternalDataSourceTable.KeyFields");
pub const F_TABLE_PRESENTATION_FIELD: FieldId =
    FieldId("ExternalDataSourceTable.PresentationField");
pub const F_PARENT_FIELD: FieldId = FieldId("ExternalDataSourceTable.ParentField");
pub const F_UNFILLED_PARENT_VALUE: FieldId = FieldId("ExternalDataSourceTable.UnfilledParentValue");
pub const F_EDS_QUICK_CHOICE: FieldId = FieldId("ExternalDataSource.QuickChoice");
pub const F_EDS_DEFAULT_RECORD_FORM: FieldId = FieldId("ExternalDataSource.DefaultRecordForm");
pub const F_TABLE_READ_ONLY: FieldId = FieldId("ExternalDataSourceTable.ReadOnly");
pub const F_TRANSACTIONS_ISOLATION_LEVEL: FieldId =
    FieldId("ExternalDataSourceTable.TransactionsIsolationLevel");
pub const F_DATA_VERSION_FIELD: FieldId = FieldId("ExternalDataSourceTable.DataVersionField");

const UNFILLED_PARENT_VALUE_FIELD: FieldSpec = FieldSpec {
    id: F_UNFILLED_PARENT_VALUE,
    property_id: Some("f2b51318-20cc-4aa2-8193-0aad9c6efe27"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::TypedValue,
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "UnfilledParentValue",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "unfilledParentValue",
        implicit_default: None,
        list_mode: EdtListMode::None,
    }),
    si: None,
};

const EDS_QUICK_CHOICE_FIELD: FieldSpec = bool_field(
    F_EDS_QUICK_CHOICE,
    "1b3ecd33-43d7-45e4-a012-776d95785465",
    "QuickChoice",
    "quickChoice",
    "false",
    "false",
);

const EDS_DEFAULT_RECORD_FORM_FIELD: FieldSpec = ref_field(
    F_EDS_DEFAULT_RECORD_FORM,
    "eb69bd85-1628-4846-8279-fade997cbcde",
    None,
    "DefaultRecordForm",
    "defaultRecordForm",
);

const TABLE_OWN_FIELDS: &[FieldSpec] = &[
    enum_field(
        F_TABLE_TYPE,
        "4b8645b1-82ab-4b77-bdd2-47705b455eca",
        &TABLE_TYPE_VALUES,
        "TableType",
        "tableType",
        "Table",
        "Table",
    ),
    str_field(
        F_TABLE_NAME_IN_DATA_SOURCE,
        "80d8c15a-41c3-4ce7-bfb3-4f1aede2649b",
        "NameInDataSource",
        "nameInDataSource",
    ),
    FieldSpec {
        id: F_TABLE_EXPRESSION_IN_DATA_SOURCE,
        property_id: Some("e17188af-805e-4eb5-8a77-b5b296a79007"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "ExpressionInDataSource",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "expressionInDataSource",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    enum_field(
        F_TABLE_DATA_TYPE,
        "14c0a585-f30b-428b-8ed3-9c6563826997",
        &TABLE_DATA_TYPE_VALUES,
        "TableDataType",
        "tableDataType",
        "NonobjectData",
        "NonobjectData",
    ),
    FieldSpec {
        id: F_KEY_FIELDS,
        property_id: Some("9a526d8b-ceb4-41b6-89cd-83ae835d870b"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::FieldRefList,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "KeyFields",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "keyFields",
            implicit_default: None,
            list_mode: EdtListMode::RepeatedSibling,
        }),
        si: None,
    },
    ref_field(
        F_TABLE_PRESENTATION_FIELD,
        "b5937463-8629-4b26-b4ee-7914d9ac1d82",
        None,
        "PresentationField",
        "presentationField",
    ),
    ref_field(
        F_PARENT_FIELD,
        "74ec4e99-d43b-4889-b56e-dc3397d39714",
        None,
        "ParentField",
        "parentField",
    ),
    UNFILLED_PARENT_VALUE_FIELD,
    CHARACTERISTICS_FIELD,
    USE_STANDARD_COMMANDS_FIELD,
    EDS_QUICK_CHOICE_FIELD,
    INPUT_BY_STRING_FIELD,
    CREATE_ON_INPUT_FIELD,
    SEARCH_STRING_MODE_FIELD,
    CHOICE_DATA_GET_MODE_FIELD,
    CHOICE_HISTORY_ON_INPUT_FIELD,
    DEFAULT_OBJECT_FORM_FIELD,
    EDS_DEFAULT_RECORD_FORM_FIELD,
    DEFAULT_LIST_FORM_FIELD,
    DEFAULT_CHOICE_FORM_FIELD,
    OBJECT_PRESENTATION_FIELD,
    EXTENDED_OBJECT_PRESENTATION_FIELD,
    RECORD_PRESENTATION_FIELD,
    EXTENDED_RECORD_PRESENTATION_FIELD,
    LIST_PRESENTATION_FIELD,
    EXTENDED_LIST_PRESENTATION_FIELD,
    EXPLANATION_FIELD,
    INCLUDE_HELP_IN_CONTENTS_FIELD,
    bool_field(
        F_TABLE_READ_ONLY,
        "a57d5e9c-3d4d-4824-a8e0-168f2137385f",
        "ReadOnly",
        "readOnly",
        "false",
        "false",
    ),
    enum_field(
        F_TRANSACTIONS_ISOLATION_LEVEL,
        "13b847d2-79e2-43cf-aa06-0c04e47c1ea9",
        &TRANSACTIONS_ISOLATION_LEVEL_VALUES,
        "TransactionsIsolationLevel",
        "transactionsIsolationLevel",
        "Auto",
        "Auto",
    ),
    ref_field(
        F_DATA_VERSION_FIELD,
        "68f69f70-8d34-4ec7-a0d2-c02daaae6e83",
        None,
        "DataVersionField",
        "dataVersionField",
    ),
    EDIT_TYPE_FIELD,
    BASED_ON_FIELD,
    DATA_LOCK_FIELDS_FIELD,
    DATA_LOCK_CONTROL_MODE_FIELD,
];

const TABLE_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_TABLE_TYPE,
    F_TABLE_NAME_IN_DATA_SOURCE,
    F_TABLE_EXPRESSION_IN_DATA_SOURCE,
    F_TABLE_DATA_TYPE,
    F_KEY_FIELDS,
    F_TABLE_PRESENTATION_FIELD,
    F_PARENT_FIELD,
    F_UNFILLED_PARENT_VALUE,
    F_CHARACTERISTICS,
    F_USE_STANDARD_COMMANDS,
    F_EDS_QUICK_CHOICE,
    F_INPUT_BY_STRING,
    F_CREATE_ON_INPUT,
    F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING,
    F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING,
    F_CHOICE_HISTORY_ON_INPUT,
    F_DEFAULT_OBJECT_FORM,
    F_EDS_DEFAULT_RECORD_FORM,
    F_DEFAULT_LIST_FORM,
    F_DEFAULT_CHOICE_FORM,
    F_OBJECT_PRESENTATION,
    F_EXTENDED_OBJECT_PRESENTATION,
    F_RECORD_PRESENTATION,
    F_EXTENDED_RECORD_PRESENTATION,
    F_LIST_PRESENTATION,
    F_EXTENDED_LIST_PRESENTATION,
    F_EXPLANATION,
    F_INCLUDE_HELP_IN_CONTENTS,
    F_TABLE_READ_ONLY,
    F_TRANSACTIONS_ISOLATION_LEVEL,
    F_DATA_VERSION_FIELD,
    F_EDIT_TYPE,
    F_BASED_ON,
    F_DATA_LOCK_FIELDS,
    F_DATA_LOCK_CONTROL_MODE,
];

pub const TABLE_PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "ExternalDataSourceTableManager",
        edt_tag: "managerType",
    },
    ProducedTypeSpec {
        category: "Object",
        designer_type_prefix: "ExternalDataSourceTableObject",
        edt_tag: "objectType",
    },
    ProducedTypeSpec {
        category: "Ref",
        designer_type_prefix: "ExternalDataSourceTableRef",
        edt_tag: "refType",
    },
    ProducedTypeSpec {
        category: "List",
        designer_type_prefix: "ExternalDataSourceTableList",
        edt_tag: "listType",
    },
    ProducedTypeSpec {
        category: "Record",
        designer_type_prefix: "ExternalDataSourceTableRecord",
        edt_tag: "recordType",
    },
    ProducedTypeSpec {
        category: "RecordSet",
        designer_type_prefix: "ExternalDataSourceTableRecordSet",
        edt_tag: "recordSetType",
    },
    ProducedTypeSpec {
        category: "RecordKey",
        designer_type_prefix: "ExternalDataSourceTableRecordKey",
        edt_tag: "recordKeyType",
    },
    ProducedTypeSpec {
        category: "RecordManager",
        designer_type_prefix: "ExternalDataSourceTableRecordManager",
        edt_tag: "recordManagerType",
    },
];

pub const EXTERNAL_DATA_SOURCE_TABLE: ClassSchema = ClassSchema {
    class: MdClass::ExternalDataSourceTable,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: TABLE_OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("ExternalDataSourceTable.ObjectModule"),
            property_id: Some("a637f77f-3840-441d-a1c3-699c8c5cb7e0"),
            edt_tag: "objectModule",
            xml_tag: Some("ObjectModule"),
        },
        TransientField {
            id: FieldId("ExternalDataSourceTable.RecordSetModule"),
            property_id: Some("9f36fd70-4bf4-47f6-b235-935f73aab43f"),
            edt_tag: "recordSetModule",
            xml_tag: Some("RecordSetModule"),
        },
        TransientField {
            id: FieldId("ExternalDataSourceTable.ManagerModule"),
            property_id: Some("d1b64a2c-8078-4982-8190-8f81aefda192"),
            edt_tag: "managerModule",
            xml_tag: Some("ManagerModule"),
        },
        TransientField {
            id: FieldId("ExternalDataSourceTable.Help"),
            property_id: Some("038b5c85-fb1c-4082-9c4c-e69f8928bf3a"),
            edt_tag: "help",
            xml_tag: Some("Help"),
        },
        TransientField {
            id: FieldId("ExternalDataSourceTable.SuppressObject"),
            property_id: Some("9487f217-9a90-4fa1-b71f-e011d970802b"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: TABLE_PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(TABLE_XML_ORDER),
    edt_order: None,
};

pub const TABLE_REV_11_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::WrappedHeader,
    SlotAccounting::GeneratedTypeId("Manager"),
    SlotAccounting::GeneratedValueId("Manager"),
    SlotAccounting::GeneratedTypeId("RecordSet"),
    SlotAccounting::GeneratedValueId("RecordSet"),
    SlotAccounting::GeneratedTypeId("Record"),
    SlotAccounting::GeneratedValueId("Record"),
    SlotAccounting::GeneratedTypeId("RecordKey"),
    SlotAccounting::GeneratedValueId("RecordKey"),
    SlotAccounting::GeneratedTypeId("Object"),
    SlotAccounting::GeneratedValueId("Object"),
    SlotAccounting::GeneratedTypeId("Ref"),
    SlotAccounting::GeneratedValueId("Ref"),
    SlotAccounting::GeneratedTypeId("List"),
    SlotAccounting::GeneratedValueId("List"),
    SlotAccounting::Field(F_TABLE_DATA_TYPE),
    SlotAccounting::Field(F_TABLE_NAME_IN_DATA_SOURCE),
    SlotAccounting::Field(F_KEY_FIELDS),
    SlotAccounting::Field(F_TABLE_PRESENTATION_FIELD),
    SlotAccounting::Field(F_EDS_QUICK_CHOICE),
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),
    SlotAccounting::Field(F_DEFAULT_CHOICE_FORM),
    SlotAccounting::Field(F_DEFAULT_LIST_FORM),
    SlotAccounting::Field(F_EDS_DEFAULT_RECORD_FORM),
    SlotAccounting::Field(F_DEFAULT_OBJECT_FORM),
    SlotAccounting::Field(F_RECORD_PRESENTATION),
    SlotAccounting::Field(F_EXTENDED_RECORD_PRESENTATION),
    SlotAccounting::Field(F_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXTENDED_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXPLANATION),
    SlotAccounting::Field(F_CHARACTERISTICS),
    SlotAccounting::Field(F_INPUT_BY_STRING),
    SlotAccounting::Field(F_OBJECT_PRESENTATION),
    SlotAccounting::Field(F_EXTENDED_OBJECT_PRESENTATION),
    SlotAccounting::GeneratedTypeId("RecordManager"),
    SlotAccounting::GeneratedValueId("RecordManager"),
    SlotAccounting::Field(F_PARENT_FIELD),
    SlotAccounting::Field(F_UNFILLED_PARENT_VALUE),
    SlotAccounting::Field(F_CREATE_ON_INPUT),
    SlotAccounting::FieldGroup(TABLE_SEARCH_MODES_GROUP),
    SlotAccounting::Field(F_CHOICE_HISTORY_ON_INPUT),
    SlotAccounting::Field(F_TABLE_TYPE),
    SlotAccounting::Field(F_TABLE_EXPRESSION_IN_DATA_SOURCE),
    SlotAccounting::Field(F_TABLE_READ_ONLY),
    SlotAccounting::Field(F_TRANSACTIONS_ISOLATION_LEVEL),
    SlotAccounting::Field(F_DATA_VERSION_FIELD),
    SlotAccounting::Field(F_EDIT_TYPE),
    SlotAccounting::Field(F_BASED_ON),
    SlotAccounting::Field(F_DATA_LOCK_FIELDS),
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),
];

pub const TABLE_OWNER_REVISIONS: &[RevisionSpec] = &[RevisionSpec {
    revision_tag: "11",
    arity: 52,
    slots: TABLE_REV_11_SLOTS,
}];

pub const TABLE_COLLECTIONS: &[DbCollectionSpec] = &[
    DbCollectionSpec {
        class_uuid: EXTERNAL_DATA_SOURCE_TABLE_FORM_CLASS,
        xml_tag: "Form",
        kind: DbCollectionKind::Forms(ObjectKind::ExternalDataSourceTableForm),
    },
    DbCollectionSpec {
        class_uuid: TEMPLATES_COLLECTION_CLASS,
        xml_tag: "Template",
        kind: DbCollectionKind::Templates,
    },
    DbCollectionSpec {
        class_uuid: EXTERNAL_DATA_SOURCE_TABLE_COMMAND_CLASS,
        xml_tag: "Command",
        kind: DbCollectionKind::Commands {
            kind: ObjectKind::ExternalDataSourceTableCommand,
            owner_wrapper: true,
        },
    },
    DbCollectionSpec {
        class_uuid: FIELD_CLASS,
        xml_tag: "Field",
        kind: DbCollectionKind::Attributes(ObjectKind::ExternalDataSourceField),
    },
];

pub const TABLE_CHILD_XML_ORDER: &[&str] = &["Field", "Form", "Command", "Template"];

// ---------------------------------------------------------------------------
// `ExternalDataSourceField`
// ---------------------------------------------------------------------------

pub const F_FIELD_NAME_IN_DATA_SOURCE: FieldId =
    FieldId("ExternalDataSourceField.NameInDataSource");
pub const F_FIELD_READ_ONLY: FieldId = FieldId("ExternalDataSourceField.ReadOnly");
pub const F_FIELD_ALLOW_NULL: FieldId = FieldId("ExternalDataSourceField.AllowNull");

const FIELD_OWN_FIELDS: &[FieldSpec] = &[
    FILL_FROM_FILLING_VALUE_FIELD,
    FILL_VALUE_FIELD,
    CHOICE_HISTORY_ON_INPUT_FIELD,
    str_field(
        F_FIELD_NAME_IN_DATA_SOURCE,
        "11490fb7-6ac9-4045-bb2f-0d32ba506d9e",
        "NameInDataSource",
        "nameInDataSource",
    ),
    bool_field(
        F_FIELD_READ_ONLY,
        "9ca892ac-d677-4705-b723-51e8fc422545",
        "ReadOnly",
        "readOnly",
        "false",
        "false",
    ),
    bool_field(
        F_FIELD_ALLOW_NULL,
        "32ed47af-caf6-46db-b4a1-f2654a02bf52",
        "AllowNull",
        "allowNull",
        "false",
        "false",
    ),
];

const FIELD_XML_ORDER: &[FieldId] = &[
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
    F_CHOICE_PARAMETER_LINKS,
    F_CHOICE_PARAMETERS,
    F_QUICK_CHOICE,
    F_FEATURE_CREATE_ON_INPUT,
    F_CHOICE_HISTORY_ON_INPUT,
    F_CHOICE_FORM,
    F_FIELD_NAME_IN_DATA_SOURCE,
    F_FIELD_READ_ONLY,
    F_FIELD_ALLOW_NULL,
];

pub const EXTERNAL_DATA_SOURCE_FIELD: ClassSchema = ClassSchema {
    class: MdClass::ExternalDataSourceField,
    parents: &[MdClass::BasicFeature],
    is_abstract: false,
    header: None,
    fields: FIELD_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(FIELD_XML_ORDER),
    edt_order: None,
};

const FIELD_REV_1_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_FIELD_NAME_IN_DATA_SOURCE),
    SlotAccounting::Field(F_FIELD_READ_ONLY),
    SlotAccounting::Field(F_FIELD_ALLOW_NULL),
];

pub const FIELD_REVISIONS: &[RevisionSpec] = &[RevisionSpec {
    revision_tag: "1",
    arity: 5,
    slots: FIELD_REV_1_SLOTS,
}];

// ---------------------------------------------------------------------------
// `ExternalDataSourceCube`, `CubeDimension`, `CubeResource`
// ---------------------------------------------------------------------------

pub const F_CUBE_NAME_IN_DATA_SOURCE: FieldId = FieldId("ExternalDataSourceCube.NameInDataSource");
pub const F_RESOURCE_NAME_IN_DATA_SOURCE: FieldId =
    FieldId("ExternalDataSourceCubeResource.NameInDataSource");

const CUBE_OWN_FIELDS: &[FieldSpec] = &[
    str_field(
        F_CUBE_NAME_IN_DATA_SOURCE,
        "9f862ca1-da81-44f0-bd9e-b945fb90349d",
        "NameInDataSource",
        "nameInDataSource",
    ),
    CHARACTERISTICS_FIELD,
    USE_STANDARD_COMMANDS_FIELD,
    EDS_DEFAULT_RECORD_FORM_FIELD,
    DEFAULT_LIST_FORM_FIELD,
    RECORD_PRESENTATION_FIELD,
    EXTENDED_RECORD_PRESENTATION_FIELD,
    LIST_PRESENTATION_FIELD,
    EXTENDED_LIST_PRESENTATION_FIELD,
    EXPLANATION_FIELD,
    INCLUDE_HELP_IN_CONTENTS_FIELD,
];

const CUBE_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_CUBE_NAME_IN_DATA_SOURCE,
    F_CHARACTERISTICS,
    F_USE_STANDARD_COMMANDS,
    F_EDS_DEFAULT_RECORD_FORM,
    F_DEFAULT_LIST_FORM,
    F_RECORD_PRESENTATION,
    F_EXTENDED_RECORD_PRESENTATION,
    F_LIST_PRESENTATION,
    F_EXTENDED_LIST_PRESENTATION,
    F_EXPLANATION,
    F_INCLUDE_HELP_IN_CONTENTS,
];

pub const CUBE_PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "ExternalDataSourceCubeManager",
        edt_tag: "managerType",
    },
    ProducedTypeSpec {
        category: "List",
        designer_type_prefix: "ExternalDataSourceCubeList",
        edt_tag: "listType",
    },
    ProducedTypeSpec {
        category: "RecordSet",
        designer_type_prefix: "ExternalDataSourceCubeRecordSet",
        edt_tag: "recordSetType",
    },
    ProducedTypeSpec {
        category: "Record",
        designer_type_prefix: "ExternalDataSourceCubeRecord",
        edt_tag: "recordType",
    },
    ProducedTypeSpec {
        category: "RecordKey",
        designer_type_prefix: "ExternalDataSourceCubeRecordKey",
        edt_tag: "recordKeyType",
    },
    ProducedTypeSpec {
        category: "RecordManager",
        designer_type_prefix: "ExternalDataSourceCubeRecordManager",
        edt_tag: "recordManagerType",
    },
    ProducedTypeSpec {
        category: "DimensionTables",
        designer_type_prefix: "ExternalDataSourceCubeDimensionsTablesManager",
        edt_tag: "dimensionTablesType",
    },
];

pub const EXTERNAL_DATA_SOURCE_CUBE: ClassSchema = ClassSchema {
    class: MdClass::ExternalDataSourceCube,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: CUBE_OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("ExternalDataSourceCube.RecordSetModule"),
            property_id: Some("9f36fd70-4bf4-47f6-b235-935f73aab43f"),
            edt_tag: "recordSetModule",
            xml_tag: Some("RecordSetModule"),
        },
        TransientField {
            id: FieldId("ExternalDataSourceCube.ManagerModule"),
            property_id: Some("d1b64a2c-8078-4982-8190-8f81aefda192"),
            edt_tag: "managerModule",
            xml_tag: Some("ManagerModule"),
        },
        TransientField {
            id: FieldId("ExternalDataSourceCube.Help"),
            property_id: Some("038b5c85-fb1c-4082-9c4c-e69f8928bf3a"),
            edt_tag: "help",
            xml_tag: Some("Help"),
        },
        TransientField {
            id: FieldId("ExternalDataSourceCube.SuppressObject"),
            property_id: Some("310e2734-9c9a-4140-b2f6-8f0eca0ef0a4"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: CUBE_PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(CUBE_XML_ORDER),
    edt_order: None,
};

pub const CUBE_REV_0_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::WrappedHeader,
    SlotAccounting::GeneratedTypeId("Manager"),
    SlotAccounting::GeneratedValueId("Manager"),
    SlotAccounting::GeneratedTypeId("RecordSet"),
    SlotAccounting::GeneratedValueId("RecordSet"),
    SlotAccounting::GeneratedTypeId("Record"),
    SlotAccounting::GeneratedValueId("Record"),
    SlotAccounting::GeneratedTypeId("RecordKey"),
    SlotAccounting::GeneratedValueId("RecordKey"),
    SlotAccounting::GeneratedTypeId("List"),
    SlotAccounting::GeneratedValueId("List"),
    SlotAccounting::GeneratedTypeId("DimensionTables"),
    SlotAccounting::GeneratedValueId("DimensionTables"),
    SlotAccounting::Field(F_CUBE_NAME_IN_DATA_SOURCE),
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),
    SlotAccounting::Field(F_DEFAULT_LIST_FORM),
    SlotAccounting::Field(F_EDS_DEFAULT_RECORD_FORM),
    SlotAccounting::Field(F_RECORD_PRESENTATION),
    SlotAccounting::Field(F_EXTENDED_RECORD_PRESENTATION),
    SlotAccounting::Field(F_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXTENDED_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXPLANATION),
    SlotAccounting::Field(F_CHARACTERISTICS),
    SlotAccounting::GeneratedTypeId("RecordManager"),
    SlotAccounting::GeneratedValueId("RecordManager"),
];

pub const CUBE_OWNER_REVISIONS: &[RevisionSpec] = &[RevisionSpec {
    revision_tag: "0",
    arity: 27,
    slots: CUBE_REV_0_SLOTS,
}];

pub const CUBE_COLLECTIONS: &[DbCollectionSpec] = &[
    DbCollectionSpec {
        class_uuid: EXTERNAL_DATA_SOURCE_CUBE_FORM_CLASS,
        xml_tag: "Form",
        kind: DbCollectionKind::Forms(ObjectKind::ExternalDataSourceCubeForm),
    },
    DbCollectionSpec {
        class_uuid: TEMPLATES_COLLECTION_CLASS,
        xml_tag: "Template",
        kind: DbCollectionKind::Templates,
    },
    DbCollectionSpec {
        class_uuid: EXTERNAL_DATA_SOURCE_CUBE_COMMAND_CLASS,
        xml_tag: "Command",
        kind: DbCollectionKind::Commands {
            kind: ObjectKind::ExternalDataSourceCubeCommand,
            owner_wrapper: true,
        },
    },
    DbCollectionSpec {
        class_uuid: DIMENSION_TABLE_CLASS,
        xml_tag: "DimensionTable",
        kind: DbCollectionKind::OwnedRefs {
            kind: ObjectKind::ExternalDataSourceCubeDimensionTable,
            xml_tag: "DimensionTable",
        },
    },
    DbCollectionSpec {
        class_uuid: CUBE_DIMENSION_CLASS,
        xml_tag: "Dimension",
        kind: DbCollectionKind::Attributes(ObjectKind::ExternalDataSourceCubeDimension),
    },
    DbCollectionSpec {
        class_uuid: CUBE_RESOURCE_CLASS,
        xml_tag: "Resource",
        kind: DbCollectionKind::Attributes(ObjectKind::ExternalDataSourceCubeResource),
    },
];

pub const CUBE_CHILD_XML_ORDER: &[&str] = &[
    "DimensionTable",
    "Dimension",
    "Resource",
    "Form",
    "Command",
    "Template",
];

// `ExternalDataSourceCubeDimension`
const CUBE_DIM_OWN_FIELDS: &[FieldSpec] = &[
    FILL_FROM_FILLING_VALUE_FIELD,
    FILL_VALUE_FIELD,
    CHOICE_HISTORY_ON_INPUT_FIELD,
];

const CUBE_DIM_XML_ORDER: &[FieldId] = &[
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
    F_FEATURE_CREATE_ON_INPUT,
    F_CHOICE_FORM,
    F_LINK_BY_TYPE,
    F_CHOICE_HISTORY_ON_INPUT,
];

pub const EXTERNAL_DATA_SOURCE_CUBE_DIMENSION: ClassSchema = ClassSchema {
    class: MdClass::ExternalDataSourceCubeDimension,
    parents: &[MdClass::BasicFeature],
    is_abstract: false,
    header: None,
    fields: CUBE_DIM_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(CUBE_DIM_XML_ORDER),
    edt_order: None,
};

const CUBE_DIM_REV_27_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
];

pub const CUBE_DIMENSION_REVISIONS: &[RevisionSpec] = &[RevisionSpec {
    revision_tag: "27",
    arity: 2,
    slots: CUBE_DIM_REV_27_SLOTS,
}];

// `ExternalDataSourceCubeResource`
const CUBE_RES_OWN_FIELDS: &[FieldSpec] = &[str_field(
    F_RESOURCE_NAME_IN_DATA_SOURCE,
    "8e4b201d-2411-4536-b40d-62d7d4028cde",
    "NameInDataSource",
    "nameInDataSource",
)];

const CUBE_RES_XML_ORDER: &[FieldId] = &[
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
    F_CHOICE_PARAMETER_LINKS,
    F_CHOICE_PARAMETERS,
    F_QUICK_CHOICE,
    F_CHOICE_FORM,
    F_EXTENDED_EDIT,
    F_RESOURCE_NAME_IN_DATA_SOURCE,
];

pub const EXTERNAL_DATA_SOURCE_CUBE_RESOURCE: ClassSchema = ClassSchema {
    class: MdClass::ExternalDataSourceCubeResource,
    parents: &[MdClass::BasicFeature],
    is_abstract: false,
    header: None,
    fields: CUBE_RES_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(CUBE_RES_XML_ORDER),
    edt_order: None,
};

const CUBE_RES_REV_0_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_RESOURCE_NAME_IN_DATA_SOURCE),
];

pub const CUBE_RESOURCE_REVISIONS: &[RevisionSpec] = &[RevisionSpec {
    revision_tag: "0",
    arity: 3,
    slots: CUBE_RES_REV_0_SLOTS,
}];

// ---------------------------------------------------------------------------
// `ExternalDataSourceCubeDimensionTable`
// ---------------------------------------------------------------------------

pub const F_DIM_TABLE_NAME_IN_DATA_SOURCE: FieldId =
    FieldId("ExternalDataSourceCubeDimensionTable.NameInDataSource");
pub const F_DIM_TABLE_PRESENTATION_FIELD: FieldId =
    FieldId("ExternalDataSourceCubeDimensionTable.PresentationField");
pub const F_HIERARCHY_NAME_IN_DATA_SOURCE: FieldId =
    FieldId("ExternalDataSourceCubeDimensionTable.HierarchyNameInDataSource");
pub const F_LEVEL_NUMBER: FieldId = FieldId("ExternalDataSourceCubeDimensionTable.LevelNumber");
pub const F_DIM_TABLE_HIERARCHICAL: FieldId =
    FieldId("ExternalDataSourceCubeDimensionTable.Hierarchical");

const DIM_TABLE_OWN_FIELDS: &[FieldSpec] = &[
    str_field(
        F_DIM_TABLE_NAME_IN_DATA_SOURCE,
        "8d13725e-bf6f-4cee-9add-cc60ed338079",
        "NameInDataSource",
        "nameInDataSource",
    ),
    ref_field(
        F_DIM_TABLE_PRESENTATION_FIELD,
        "489424a7-3c35-4603-b7ab-db2f0d94b108",
        None,
        "PresentationField",
        "presentationField",
    ),
    str_field(
        F_HIERARCHY_NAME_IN_DATA_SOURCE,
        "d3a4b6ee-f394-4fbd-87d9-2b7635d83edf",
        "HierarchyNameInDataSource",
        "hierarchyNameInDataSource",
    ),
    uint_field(
        F_LEVEL_NUMBER,
        "147b7839-a578-4721-8679-9e3a66518461",
        "LevelNumber",
        "levelNumber",
        "0",
        "0",
    ),
    bool_field(
        F_DIM_TABLE_HIERARCHICAL,
        "c5e68bcb-2df3-45fd-8b55-65dbe3f6b054",
        "Hierarchical",
        "hierarchical",
        "false",
        "false",
    ),
    UNFILLED_PARENT_VALUE_FIELD,
    USE_STANDARD_COMMANDS_FIELD,
    EDS_QUICK_CHOICE_FIELD,
    DEFAULT_OBJECT_FORM_FIELD,
    DEFAULT_LIST_FORM_FIELD,
    DEFAULT_CHOICE_FORM_FIELD,
    OBJECT_PRESENTATION_FIELD,
    EXTENDED_OBJECT_PRESENTATION_FIELD,
    LIST_PRESENTATION_FIELD,
    EXTENDED_LIST_PRESENTATION_FIELD,
    EXPLANATION_FIELD,
    INCLUDE_HELP_IN_CONTENTS_FIELD,
];

const DIM_TABLE_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_DIM_TABLE_NAME_IN_DATA_SOURCE,
    F_DIM_TABLE_PRESENTATION_FIELD,
    F_HIERARCHY_NAME_IN_DATA_SOURCE,
    F_LEVEL_NUMBER,
    F_DIM_TABLE_HIERARCHICAL,
    F_UNFILLED_PARENT_VALUE,
    F_USE_STANDARD_COMMANDS,
    F_EDS_QUICK_CHOICE,
    F_DEFAULT_OBJECT_FORM,
    F_DEFAULT_LIST_FORM,
    F_DEFAULT_CHOICE_FORM,
    F_OBJECT_PRESENTATION,
    F_EXTENDED_OBJECT_PRESENTATION,
    F_LIST_PRESENTATION,
    F_EXTENDED_LIST_PRESENTATION,
    F_EXPLANATION,
    F_INCLUDE_HELP_IN_CONTENTS,
];

pub const DIM_TABLE_PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "ExternalDataSourceCubeDimensionTableManager",
        edt_tag: "managerType",
    },
    ProducedTypeSpec {
        category: "Object",
        designer_type_prefix: "ExternalDataSourceCubeDimensionTableObject",
        edt_tag: "objectType",
    },
    ProducedTypeSpec {
        category: "Ref",
        designer_type_prefix: "ExternalDataSourceCubeDimensionTableRef",
        edt_tag: "refType",
    },
    ProducedTypeSpec {
        category: "List",
        designer_type_prefix: "ExternalDataSourceCubeDimensionTableList",
        edt_tag: "listType",
    },
];

pub const EXTERNAL_DATA_SOURCE_CUBE_DIMENSION_TABLE: ClassSchema = ClassSchema {
    class: MdClass::ExternalDataSourceCubeDimensionTable,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: DIM_TABLE_OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("ExternalDataSourceCubeDimensionTable.ObjectModule"),
            property_id: Some("a637f77f-3840-441d-a1c3-699c8c5cb7e0"),
            edt_tag: "objectModule",
            xml_tag: Some("ObjectModule"),
        },
        TransientField {
            id: FieldId("ExternalDataSourceCubeDimensionTable.ManagerModule"),
            property_id: Some("d1b64a2c-8078-4982-8190-8f81aefda192"),
            edt_tag: "managerModule",
            xml_tag: Some("ManagerModule"),
        },
        TransientField {
            id: FieldId("ExternalDataSourceCubeDimensionTable.Help"),
            property_id: Some("038b5c85-fb1c-4082-9c4c-e69f8928bf3a"),
            edt_tag: "help",
            xml_tag: Some("Help"),
        },
        TransientField {
            id: FieldId("ExternalDataSourceCubeDimensionTable.SuppressObject"),
            property_id: Some("f80d1e2f-18ec-44f9-8d91-f32a031968a0"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: DIM_TABLE_PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(DIM_TABLE_XML_ORDER),
    edt_order: None,
};

pub const DIM_TABLE_REV_0_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::WrappedHeader,
    SlotAccounting::GeneratedTypeId("Manager"),
    SlotAccounting::GeneratedValueId("Manager"),
    SlotAccounting::GeneratedTypeId("Object"),
    SlotAccounting::GeneratedValueId("Object"),
    SlotAccounting::GeneratedTypeId("Ref"),
    SlotAccounting::GeneratedValueId("Ref"),
    SlotAccounting::GeneratedTypeId("List"),
    SlotAccounting::GeneratedValueId("List"),
    SlotAccounting::Field(F_DEFAULT_CHOICE_FORM),
    SlotAccounting::Field(F_DEFAULT_LIST_FORM),
    SlotAccounting::Field(F_DEFAULT_OBJECT_FORM),
    SlotAccounting::Field(F_DIM_TABLE_NAME_IN_DATA_SOURCE),
    SlotAccounting::IgnoredWithoutOutput, // internal MEMBER_UNIQUE_NAME typed ref
    SlotAccounting::Field(F_DIM_TABLE_PRESENTATION_FIELD),
    SlotAccounting::Field(F_EDS_QUICK_CHOICE),
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),
    SlotAccounting::Field(F_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXTENDED_LIST_PRESENTATION),
    SlotAccounting::Field(F_OBJECT_PRESENTATION),
    SlotAccounting::Field(F_EXTENDED_OBJECT_PRESENTATION),
    SlotAccounting::ConstDefault("{0,{0}}"),
    SlotAccounting::Field(F_EXPLANATION),
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),
    SlotAccounting::ConstDefault("{0,{0}}"),
    SlotAccounting::Field(F_HIERARCHY_NAME_IN_DATA_SOURCE),
    SlotAccounting::Field(F_LEVEL_NUMBER),
    SlotAccounting::IgnoredWithoutOutput, // internal PARENT_UNIQUE_NAME ref
    SlotAccounting::Field(F_UNFILLED_PARENT_VALUE),
    SlotAccounting::Field(F_DIM_TABLE_HIERARCHICAL),
    SlotAccounting::IgnoredWithoutOutput, // internal MEMBER_UNIQUE_NAME field definition
    SlotAccounting::IgnoredWithoutOutput, // internal PARENT_UNIQUE_NAME field definition
];

pub const DIM_TABLE_OWNER_REVISIONS: &[RevisionSpec] = &[RevisionSpec {
    revision_tag: "0",
    arity: 33,
    slots: DIM_TABLE_REV_0_SLOTS,
}];

pub const DIM_TABLE_COLLECTIONS: &[DbCollectionSpec] = &[
    DbCollectionSpec {
        class_uuid: EXTERNAL_DATA_SOURCE_DIMENSION_TABLE_FORM_CLASS,
        xml_tag: "Form",
        kind: DbCollectionKind::Forms(ObjectKind::ExternalDataSourceDimensionTableForm),
    },
    DbCollectionSpec {
        class_uuid: TEMPLATES_COLLECTION_CLASS,
        xml_tag: "Template",
        kind: DbCollectionKind::Templates,
    },
    DbCollectionSpec {
        class_uuid: EXTERNAL_DATA_SOURCE_DIMENSION_TABLE_COMMAND_CLASS,
        xml_tag: "Command",
        kind: DbCollectionKind::Commands {
            kind: ObjectKind::ExternalDataSourceDimensionTableCommand,
            owner_wrapper: true,
        },
    },
    DbCollectionSpec {
        class_uuid: FIELD_CLASS,
        xml_tag: "Field",
        kind: DbCollectionKind::Attributes(ObjectKind::ExternalDataSourceField),
    },
];

pub const DIM_TABLE_CHILD_XML_ORDER: &[&str] = &["Field", "Form", "Command", "Template"];

// ---------------------------------------------------------------------------
// BaseObjectSchemas
// ---------------------------------------------------------------------------

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::ExternalDataSource,
    base_profile: ProfileId::V8_3_27,
    revision: OWNER_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const FUNCTION_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::ExternalDataSourceFunction,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "0",
        arity: 4,
        slots: FUNCTION_REV_0_SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const TABLE_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::ExternalDataSourceTable,
    base_profile: ProfileId::V8_3_27,
    revision: TABLE_OWNER_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const FIELD_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::ExternalDataSourceField,
    base_profile: ProfileId::V8_3_27,
    revision: FIELD_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const CUBE_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::ExternalDataSourceCube,
    base_profile: ProfileId::V8_3_27,
    revision: CUBE_OWNER_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const CUBE_DIMENSION_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::ExternalDataSourceCubeDimension,
    base_profile: ProfileId::V8_3_27,
    revision: CUBE_DIMENSION_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const CUBE_RESOURCE_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::ExternalDataSourceCubeResource,
    base_profile: ProfileId::V8_3_27,
    revision: CUBE_RESOURCE_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DIMENSION_TABLE_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::ExternalDataSourceCubeDimensionTable,
    base_profile: ProfileId::V8_3_27,
    revision: DIM_TABLE_OWNER_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
