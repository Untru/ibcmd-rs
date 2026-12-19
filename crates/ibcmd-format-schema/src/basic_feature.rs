//! Declarative class hierarchy and wire revisions for attribute-like metadata
//! children (`BasicFeature`, `DbObjectAttribute`, `HierarchicalDbObjectAttribute`,
//! `TabularSectionAttribute`, `CatalogAttribute`, `DocumentAttribute`).
//!
//! Mirrors EDT 2026.1 `MdClass.xcore`:
//! - `abstract class BasicFeature extends MdObject`
//! - `abstract class DbObjectAttribute extends BasicFeature`
//! - `abstract class HierarchicalDbObjectAttribute extends DbObjectAttribute`
//! - `class TabularSectionAttribute extends BasicFeature, DataHistorySupport`
//! - `class CatalogAttribute extends HierarchicalDbObjectAttribute, DataHistorySupport`
//! - `class DocumentAttribute extends DbObjectAttribute, DataHistorySupport`
//!
//! The shared `{27, {2, <header>, <Type>}, ...}` body (and historical `{25,...}`
//! 21-member body) is declared once here; concrete attribute classes declare
//! only their own wrapper slots and historical wrapper revisions (`3`/`4`/`5`/`6`
//! for DB attributes, `6`/`7`/`8` for tabular-section attributes).

use crate::basic_db_object::{
    CHOICE_HISTORY_ON_INPUT_FIELD, F_CHOICE_HISTORY_ON_INPUT, F_DATA_HISTORY, USE_DONT_USE_VALUES,
    bool_field, enum_field, localized_field, ref_field,
};
use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, EnumEntry, FieldId, FieldSpec,
    ObjectKind, ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting, ValueKind,
    ValueMap, XmlBinding, XmlEmptyStyle,
};

// ---------------------------------------------------------------------------
// Feature enumerations (measured wire codes <-> Designer XML <-> EDT)
// ---------------------------------------------------------------------------

/// `FillChecking` (`DontCheck` 0, `ShowError` 1).
pub const FILL_CHECKING_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("DontCheck"),
        edt: Some("DontCheck"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("ShowError"),
        edt: Some("ShowError"),
    },
]);

/// `FoldersAndItemsUse` (`Items` 0, `Folders` 1, `FoldersAndItems` 2).
pub const CHOICE_FOLDERS_AND_ITEMS_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Items"),
        edt: Some("Items"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Folders"),
        edt: Some("Folders"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("FoldersAndItems"),
        edt: Some("FoldersAndItems"),
    },
]);

/// `UseQuickChoice` (`DontUse` 0, `Use` 1, `Auto` 2).
pub const QUICK_CHOICE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("DontUse"),
        edt: Some("DontUse"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Use"),
        edt: Some("Use"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("Auto"),
        edt: Some("Auto"),
    },
]);

/// `Indexing` (`DontIndex` 0, `Index` 1, `IndexWithAdditionalOrder` 2).
pub const INDEXING_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("DontIndex"),
        edt: Some("DontIndex"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Index"),
        edt: Some("Index"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("IndexWithAdditionalOrder"),
        edt: Some("IndexWithAdditionalOrder"),
    },
]);

/// `AttributeUse` (`ForItem` 0, `ForFolder` 1, `ForFolderAndItem` 2).
pub const ATTRIBUTE_USE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("ForItem"),
        edt: Some("ForItem"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("ForFolder"),
        edt: Some("ForFolder"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("ForFolderAndItem"),
        edt: Some("ForFolderAndItem"),
    },
]);

/// `TypeReductionMode` (`TransformValues` 0, `DeleteData` 1, `Deny` 2).
pub const TYPE_REDUCTION_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("TransformValues"),
        edt: Some("TransformValues"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("DeleteData"),
        edt: Some("DeleteData"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("Deny"),
        edt: Some("Deny"),
    },
]);

// ---------------------------------------------------------------------------
// `BasicFeature` fields (`MdClass.xcore` lines 1044-1089)
// ---------------------------------------------------------------------------

pub const F_TYPE: FieldId = FieldId("BasicFeature.Type");
pub const F_PASSWORD_MODE: FieldId = FieldId("BasicFeature.PasswordMode");
pub const F_FORMAT: FieldId = FieldId("BasicFeature.Format");
pub const F_EDIT_FORMAT: FieldId = FieldId("BasicFeature.EditFormat");
pub const F_TOOL_TIP: FieldId = FieldId("BasicFeature.ToolTip");
pub const F_MARK_NEGATIVES: FieldId = FieldId("BasicFeature.MarkNegatives");
pub const F_MASK: FieldId = FieldId("BasicFeature.Mask");
pub const F_MULTI_LINE: FieldId = FieldId("BasicFeature.MultiLine");
pub const F_EXTENDED_EDIT: FieldId = FieldId("BasicFeature.ExtendedEdit");
pub const F_MIN_VALUE: FieldId = FieldId("BasicFeature.MinValue");
pub const F_MAX_VALUE: FieldId = FieldId("BasicFeature.MaxValue");
pub const F_FILL_CHECKING: FieldId = FieldId("BasicFeature.FillChecking");
pub const F_CHOICE_FOLDERS_AND_ITEMS: FieldId = FieldId("BasicFeature.ChoiceFoldersAndItems");
pub const F_CHOICE_PARAMETER_LINKS: FieldId = FieldId("BasicFeature.ChoiceParameterLinks");
pub const F_CHOICE_PARAMETERS: FieldId = FieldId("BasicFeature.ChoiceParameters");
pub const F_QUICK_CHOICE: FieldId = FieldId("BasicFeature.QuickChoice");
pub const F_CREATE_ON_INPUT: FieldId = FieldId("BasicFeature.CreateOnInput");
pub const F_CHOICE_FORM: FieldId = FieldId("BasicFeature.ChoiceForm");
pub const F_LINK_BY_TYPE: FieldId = FieldId("BasicFeature.LinkByType");

// `DbObjectAttribute` fields
pub const F_FILL_FROM_FILLING_VALUE: FieldId = FieldId("DbObjectAttribute.FillFromFillingValue");
pub const F_FILL_VALUE: FieldId = FieldId("DbObjectAttribute.FillValue");
pub const F_INDEXING: FieldId = FieldId("DbObjectAttribute.Indexing");
pub const F_FULL_TEXT_SEARCH: FieldId = FieldId("DbObjectAttribute.FullTextSearch");

// `HierarchicalDbObjectAttribute` fields
pub const F_USE: FieldId = FieldId("HierarchicalDbObjectAttribute.Use");

// `AddressingAttribute` fields
pub const F_ADDRESSING_DIMENSION: FieldId = FieldId("AddressingAttribute.AddressingDimension");

pub const TYPE_FIELD: FieldSpec = FieldSpec {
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
};

const BASIC_FEATURE_FIELDS: &[FieldSpec] = &[
    TYPE_FIELD,
    bool_field(
        F_PASSWORD_MODE,
        "90ae4b5d-e0fd-49ef-a008-d67c1e75038c",
        "PasswordMode",
        "passwordMode",
        "false",
        "false",
    ),
    localized_field(
        F_FORMAT,
        "580c29e2-8af4-4258-882a-7cf8073e61c8",
        "Format",
        "format",
    ),
    localized_field(
        F_EDIT_FORMAT,
        "88149a78-9448-4767-867b-0e650d165d2e",
        "EditFormat",
        "editFormat",
    ),
    localized_field(
        F_TOOL_TIP,
        "4690ff70-e3fa-4914-9127-6a9acc5fc949",
        "ToolTip",
        "toolTip",
    ),
    bool_field(
        F_MARK_NEGATIVES,
        "b02800e9-a8d1-42ab-9a12-f673e92be968",
        "MarkNegatives",
        "markNegatives",
        "false",
        "false",
    ),
    FieldSpec {
        id: F_MASK,
        property_id: Some("f49e4ced-4033-4e6c-8755-9fbaaccd6078"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Mask",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "mask",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    bool_field(
        F_MULTI_LINE,
        "2bbba66b-fabf-4863-8ba3-54b3c64c896e",
        "MultiLine",
        "multiLine",
        "false",
        "false",
    ),
    bool_field(
        F_EXTENDED_EDIT,
        "4de03908-56f4-4396-a61e-17253afca9ac",
        "ExtendedEdit",
        "extendedEdit",
        "false",
        "false",
    ),
    FieldSpec {
        id: F_MIN_VALUE,
        property_id: Some("c65a541f-0b91-4f33-bc88-fbaaa57f9992"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::TypedValue,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "MinValue",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "minValue",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_MAX_VALUE,
        property_id: Some("3eaf5a8b-06d6-47b0-ac7d-a9698247f499"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::TypedValue,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "MaxValue",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "maxValue",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    enum_field(
        F_FILL_CHECKING,
        "2723eb98-b4c1-498a-a6f3-70444757902f",
        &FILL_CHECKING_VALUES,
        "FillChecking",
        "fillChecking",
        "DontCheck",
        "DontCheck",
    ),
    enum_field(
        F_CHOICE_FOLDERS_AND_ITEMS,
        "c421d5c6-dcd9-4e28-9a35-0b2f4d66bef0",
        &CHOICE_FOLDERS_AND_ITEMS_VALUES,
        "ChoiceFoldersAndItems",
        "choiceFoldersAndItems",
        "Items",
        "Items",
    ),
    FieldSpec {
        id: F_CHOICE_PARAMETER_LINKS,
        property_id: Some("e3da683b-c54a-457a-a243-b9b4f9bf76dd"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::ChoiceParameterLinks,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "ChoiceParameterLinks",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "choiceParameterLinks",
            implicit_default: None,
            list_mode: EdtListMode::RepeatedSibling,
        }),
        si: None,
    },
    FieldSpec {
        id: F_CHOICE_PARAMETERS,
        property_id: Some("fcf503b8-1c06-454a-970c-06413e64aee5"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::ChoiceParameters,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "ChoiceParameters",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "choiceParameters",
            implicit_default: None,
            list_mode: EdtListMode::RepeatedSibling,
        }),
        si: None,
    },
    enum_field(
        F_QUICK_CHOICE,
        "6e3a1131-37a3-4da5-8895-572d9d0c9db6",
        &QUICK_CHOICE_VALUES,
        "QuickChoice",
        "quickChoice",
        "Auto",
        "Auto",
    ),
    enum_field(
        F_CREATE_ON_INPUT,
        "33c74a4d-561f-4bc0-9eaa-8d21c893c0a9",
        &crate::basic_db_object::CREATE_ON_INPUT_VALUES,
        "CreateOnInput",
        "createOnInput",
        "Auto",
        "Auto",
    ),
    ref_field(
        F_CHOICE_FORM,
        "6c4f7074-e7d4-48eb-b31b-132873666262",
        None,
        "ChoiceForm",
        "choiceForm",
    ),
    FieldSpec {
        id: F_LINK_BY_TYPE,
        property_id: Some("1183c14f-f814-49c6-9233-a3c26b3f64cf"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::LinkByType,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "LinkByType",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "linkByType",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

pub const FILL_FROM_FILLING_VALUE_FIELD: FieldSpec = bool_field(
    F_FILL_FROM_FILLING_VALUE,
    "2c8143d5-4248-4c43-8bfb-307c0be2e415",
    "FillFromFillingValue",
    "fillFromFillingValue",
    "false",
    "false",
);

pub const FILL_VALUE_FIELD: FieldSpec = FieldSpec {
    id: F_FILL_VALUE,
    property_id: Some("e6b3f5f3-bdf3-4ad0-bc60-7323b3feb208"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::TypedValue,
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "FillValue",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "fillValue",
        implicit_default: None,
        list_mode: EdtListMode::None,
    }),
    si: None,
};

pub const INDEXING_FIELD: FieldSpec = enum_field(
    F_INDEXING,
    "a93a67a0-1955-11d6-a3c7-0050bae0a776",
    &INDEXING_VALUES,
    "Indexing",
    "indexing",
    "DontIndex",
    "DontIndex",
);

pub const FULL_TEXT_SEARCH_FIELD: FieldSpec = enum_field(
    F_FULL_TEXT_SEARCH,
    "d4232326-022b-421e-b6d3-88e418f74327",
    &USE_DONT_USE_VALUES,
    "FullTextSearch",
    "fullTextSearch",
    "Use",
    "DontUse",
);

const DB_OBJECT_ATTRIBUTE_FIELDS: &[FieldSpec] = &[
    FILL_FROM_FILLING_VALUE_FIELD,
    FILL_VALUE_FIELD,
    INDEXING_FIELD,
    FULL_TEXT_SEARCH_FIELD,
];

const HIERARCHICAL_DB_OBJECT_ATTRIBUTE_FIELDS: &[FieldSpec] = &[enum_field(
    F_USE,
    "37f2fa99-b276-11d4-9435-004095e12fc7",
    &ATTRIBUTE_USE_VALUES,
    "Use",
    "use",
    "ForItem",
    "ForItem",
)];

const TABULAR_SECTION_ATTRIBUTE_OWN_FIELDS: &[FieldSpec] = &[
    CHOICE_HISTORY_ON_INPUT_FIELD,
    INDEXING_FIELD,
    FULL_TEXT_SEARCH_FIELD,
];

const CONCRETE_DB_ATTRIBUTE_OWN_FIELDS: &[FieldSpec] = &[CHOICE_HISTORY_ON_INPUT_FIELD];

// ---------------------------------------------------------------------------
// Designer XML emission orders
// ---------------------------------------------------------------------------

const CATALOG_ATTRIBUTE_XML_ORDER: &[FieldId] = &[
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
    F_USE,
    F_INDEXING,
    F_FULL_TEXT_SEARCH,
    F_DATA_HISTORY,
];

const DOCUMENT_ATTRIBUTE_XML_ORDER: &[FieldId] = &[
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
    F_FULL_TEXT_SEARCH,
    F_DATA_HISTORY,
];

const TABULAR_SECTION_ATTRIBUTE_XML_ORDER: &[FieldId] = &[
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
    F_FULL_TEXT_SEARCH,
    F_DATA_HISTORY,
];

/// `ChartOfCharacteristicTypesAttribute`: `Indexing` precedes `Use` in XML.
const CCT_ATTRIBUTE_XML_ORDER: &[FieldId] = &[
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
    F_USE,
    F_FULL_TEXT_SEARCH,
    F_DATA_HISTORY,
];

/// `AccountingFlag` & `ExtDimensionAccountingFlag`.
const ACCOUNTING_FLAG_XML_ORDER: &[FieldId] = &[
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
    F_DATA_HISTORY,
];

/// `AddressingAttribute` on `Task`.
const ADDRESSING_ATTRIBUTE_XML_ORDER: &[FieldId] = &[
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
    F_ADDRESSING_DIMENSION,
    F_FULL_TEXT_SEARCH,
    F_DATA_HISTORY,
];

/// `ReportAttribute` & `DataProcessorAttribute` (no fill fields, no tail).
const BARE_ROOT_ATTRIBUTE_XML_ORDER: &[FieldId] = &[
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
];

/// `ReportTabularSectionAttribute` & `DataProcessorTabularSectionAttribute` (has fill fields, no tail).
const BARE_TS_ATTRIBUTE_XML_ORDER: &[FieldId] = &[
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
];

const FILL_AND_CHOICE_HISTORY_FIELDS: &[FieldSpec] = &[
    bool_field(
        F_FILL_FROM_FILLING_VALUE,
        "2c8143d5-4248-4c43-8bfb-307c0be2e415",
        "FillFromFillingValue",
        "fillFromFillingValue",
        "false",
        "false",
    ),
    FieldSpec {
        id: F_FILL_VALUE,
        property_id: Some("e6b3f5f3-bdf3-4ad0-bc60-7323b3feb208"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::TypedValue,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "FillValue",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: None,
        si: None,
    },
    CHOICE_HISTORY_ON_INPUT_FIELD,
];

const ADDRESSING_ATTRIBUTE_OWN_FIELDS: &[FieldSpec] = &[
    bool_field(
        F_FILL_FROM_FILLING_VALUE,
        "2c8143d5-4248-4c43-8bfb-307c0be2e415",
        "FillFromFillingValue",
        "fillFromFillingValue",
        "false",
        "false",
    ),
    FieldSpec {
        id: F_FILL_VALUE,
        property_id: Some("e6b3f5f3-bdf3-4ad0-bc60-7323b3feb208"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::TypedValue,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "FillValue",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: None,
        si: None,
    },
    CHOICE_HISTORY_ON_INPUT_FIELD,
    enum_field(
        F_INDEXING,
        "a93a67a0-1955-11d6-a3c7-0050bae0a776",
        &INDEXING_VALUES,
        "Indexing",
        "indexing",
        "DontIndex",
        "DontIndex",
    ),
    ref_field(
        F_ADDRESSING_DIMENSION,
        "5448b2cc-2952-4876-878f-5c418068bc31",
        None,
        "AddressingDimension",
        "addressingDimension",
    ),
    enum_field(
        F_FULL_TEXT_SEARCH,
        "d4232326-022b-421e-b6d3-88e418f74327",
        &USE_DONT_USE_VALUES,
        "FullTextSearch",
        "fullTextSearch",
        "Use",
        "Use",
    ),
];

// ---------------------------------------------------------------------------
// ClassSchema hierarchy
// ---------------------------------------------------------------------------

/// `abstract class BasicFeature extends MdObject` (`MdClass.xcore`).
pub const BASIC_FEATURE: ClassSchema = ClassSchema {
    class: MdClass::BasicFeature,
    parents: &[MdClass::MdObject],
    is_abstract: true,
    header: None,
    fields: BASIC_FEATURE_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

/// `abstract class DbObjectAttribute extends BasicFeature` (`MdClass.xcore`).
pub const DB_OBJECT_ATTRIBUTE: ClassSchema = ClassSchema {
    class: MdClass::DbObjectAttribute,
    parents: &[MdClass::BasicFeature],
    is_abstract: true,
    header: None,
    fields: DB_OBJECT_ATTRIBUTE_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

/// `abstract class HierarchicalDbObjectAttribute extends DbObjectAttribute` (`MdClass.xcore`).
pub const HIERARCHICAL_DB_OBJECT_ATTRIBUTE: ClassSchema = ClassSchema {
    class: MdClass::HierarchicalDbObjectAttribute,
    parents: &[MdClass::DbObjectAttribute],
    is_abstract: true,
    header: None,
    fields: HIERARCHICAL_DB_OBJECT_ATTRIBUTE_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

/// `class TabularSectionAttribute extends BasicFeature, DataHistorySupport` (`MdClass.xcore`).
pub const TABULAR_SECTION_ATTRIBUTE: ClassSchema = ClassSchema {
    class: MdClass::TabularSectionAttribute,
    parents: &[MdClass::BasicFeature, MdClass::DataHistorySupport],
    is_abstract: false,
    header: None,
    fields: TABULAR_SECTION_ATTRIBUTE_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(TABULAR_SECTION_ATTRIBUTE_XML_ORDER),
    edt_order: None,
};

/// `class CatalogAttribute extends HierarchicalDbObjectAttribute, DataHistorySupport`.
pub const CATALOG_ATTRIBUTE: ClassSchema = ClassSchema {
    class: MdClass::CatalogAttribute,
    parents: &[
        MdClass::HierarchicalDbObjectAttribute,
        MdClass::DataHistorySupport,
    ],
    is_abstract: false,
    header: None,
    fields: CONCRETE_DB_ATTRIBUTE_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(CATALOG_ATTRIBUTE_XML_ORDER),
    edt_order: None,
};

/// `class DocumentAttribute extends DbObjectAttribute, DataHistorySupport`.
pub const DOCUMENT_ATTRIBUTE: ClassSchema = ClassSchema {
    class: MdClass::DocumentAttribute,
    parents: &[MdClass::DbObjectAttribute, MdClass::DataHistorySupport],
    is_abstract: false,
    header: None,
    fields: CONCRETE_DB_ATTRIBUTE_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(DOCUMENT_ATTRIBUTE_XML_ORDER),
    edt_order: None,
};

const fn db_plain_attribute_class(class: MdClass) -> ClassSchema {
    ClassSchema {
        class,
        parents: &[MdClass::DbObjectAttribute, MdClass::DataHistorySupport],
        is_abstract: false,
        header: None,
        fields: CONCRETE_DB_ATTRIBUTE_OWN_FIELDS,
        transient: &[],
        produced_types: &[],
        inline_children: &[],
        xml_order: Some(DOCUMENT_ATTRIBUTE_XML_ORDER),
        edt_order: None,
    }
}

pub const EXCHANGE_PLAN_ATTRIBUTE: ClassSchema =
    db_plain_attribute_class(MdClass::ExchangePlanAttribute);

pub const CHART_OF_CHARACTERISTIC_TYPES_ATTRIBUTE: ClassSchema = ClassSchema {
    class: MdClass::ChartOfCharacteristicTypesAttribute,
    parents: &[
        MdClass::HierarchicalDbObjectAttribute,
        MdClass::DataHistorySupport,
    ],
    is_abstract: false,
    header: None,
    fields: CONCRETE_DB_ATTRIBUTE_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(CCT_ATTRIBUTE_XML_ORDER),
    edt_order: None,
};

pub const CHART_OF_ACCOUNTS_ATTRIBUTE: ClassSchema =
    db_plain_attribute_class(MdClass::ChartOfAccountsAttribute);

pub const ACCOUNTING_FLAG: ClassSchema = ClassSchema {
    class: MdClass::AccountingFlag,
    parents: &[MdClass::BasicFeature, MdClass::DataHistorySupport],
    is_abstract: false,
    header: None,
    fields: FILL_AND_CHOICE_HISTORY_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(ACCOUNTING_FLAG_XML_ORDER),
    edt_order: None,
};

pub const EXT_DIMENSION_ACCOUNTING_FLAG: ClassSchema = ClassSchema {
    class: MdClass::ExtDimensionAccountingFlag,
    parents: &[MdClass::BasicFeature, MdClass::DataHistorySupport],
    is_abstract: false,
    header: None,
    fields: FILL_AND_CHOICE_HISTORY_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(ACCOUNTING_FLAG_XML_ORDER),
    edt_order: None,
};

pub const CHART_OF_CALCULATION_TYPES_ATTRIBUTE: ClassSchema =
    db_plain_attribute_class(MdClass::ChartOfCalculationTypesAttribute);

pub const BUSINESS_PROCESS_ATTRIBUTE: ClassSchema =
    db_plain_attribute_class(MdClass::BusinessProcessAttribute);

pub const TASK_ATTRIBUTE: ClassSchema = db_plain_attribute_class(MdClass::TaskAttribute);

pub const ADDRESSING_ATTRIBUTE: ClassSchema = ClassSchema {
    class: MdClass::AddressingAttribute,
    parents: &[MdClass::BasicFeature, MdClass::DataHistorySupport],
    is_abstract: false,
    header: None,
    fields: ADDRESSING_ATTRIBUTE_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(ADDRESSING_ATTRIBUTE_XML_ORDER),
    edt_order: None,
};

pub const REPORT_ATTRIBUTE: ClassSchema = ClassSchema {
    class: MdClass::ReportAttribute,
    parents: &[MdClass::BasicFeature],
    is_abstract: false,
    header: None,
    fields: CONCRETE_DB_ATTRIBUTE_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(BARE_ROOT_ATTRIBUTE_XML_ORDER),
    edt_order: None,
};

pub const REPORT_TABULAR_SECTION_ATTRIBUTE: ClassSchema = ClassSchema {
    class: MdClass::ReportTabularSectionAttribute,
    parents: &[MdClass::BasicFeature],
    is_abstract: false,
    header: None,
    fields: FILL_AND_CHOICE_HISTORY_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(BARE_TS_ATTRIBUTE_XML_ORDER),
    edt_order: None,
};

pub const DATA_PROCESSOR_ATTRIBUTE: ClassSchema = ClassSchema {
    class: MdClass::DataProcessorAttribute,
    parents: &[MdClass::BasicFeature],
    is_abstract: false,
    header: None,
    fields: CONCRETE_DB_ATTRIBUTE_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(BARE_ROOT_ATTRIBUTE_XML_ORDER),
    edt_order: None,
};

pub const DATA_PROCESSOR_TABULAR_SECTION_ATTRIBUTE: ClassSchema = ClassSchema {
    class: MdClass::DataProcessorTabularSectionAttribute,
    parents: &[MdClass::BasicFeature],
    is_abstract: false,
    header: None,
    fields: FILL_AND_CHOICE_HISTORY_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(BARE_TS_ATTRIBUTE_XML_ORDER),
    edt_order: None,
};

// ---------------------------------------------------------------------------
// Shared attribute body revisions (`{27, {2, header, Type}, ...}` / `{25, ...}`)
// ---------------------------------------------------------------------------

/// Shared `{27, {2, header, Type}, ...}` body (23 slots).
pub const BODY_REV_27_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput, // `{2, <header>, <Type>}` decoded as header + F_TYPE
    SlotAccounting::Field(F_PASSWORD_MODE),
    SlotAccounting::Field(F_FORMAT),
    SlotAccounting::Field(F_TOOL_TIP),
    SlotAccounting::Field(F_MARK_NEGATIVES),
    SlotAccounting::Field(F_MASK),
    SlotAccounting::Field(F_MULTI_LINE),
    SlotAccounting::Field(F_MIN_VALUE),
    SlotAccounting::Field(F_MAX_VALUE),
    SlotAccounting::Field(F_CHOICE_FOLDERS_AND_ITEMS),
    SlotAccounting::Field(F_CHOICE_FORM),
    SlotAccounting::Field(F_QUICK_CHOICE),
    SlotAccounting::Field(F_FILL_CHECKING),
    SlotAccounting::Field(F_CHOICE_PARAMETER_LINKS),
    SlotAccounting::Field(F_LINK_BY_TYPE),
    SlotAccounting::Field(F_CHOICE_PARAMETERS),
    SlotAccounting::Field(F_EXTENDED_EDIT),
    SlotAccounting::Field(F_EDIT_FORMAT),
    SlotAccounting::Field(F_FILL_VALUE),
    SlotAccounting::Field(F_FILL_FROM_FILLING_VALUE),
    SlotAccounting::Field(F_CREATE_ON_INPUT),
    SlotAccounting::Field(F_CHOICE_HISTORY_ON_INPUT),
];

/// Historical `{25, ...}` body (21 slots: omits `CreateOnInput` and `ChoiceHistoryOnInput`).
pub const BODY_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "27",
        arity: 23,
        slots: BODY_REV_27_SLOTS,
    },
    RevisionSpec {
        revision_tag: "25",
        arity: 21,
        slots: BODY_REV_27_SLOTS.split_at(21).0,
    },
];

/// Looks up a shared attribute body revision by `(tag, arity)`.
pub fn attribute_body_revision(tag: &str, arity: usize) -> Option<&'static RevisionSpec> {
    BODY_REVISIONS
        .iter()
        .find(|spec| spec.revision_tag == tag && spec.arity == arity)
}

// ---------------------------------------------------------------------------
// Wire wrapper revisions (declarative historical & modern decoding)
// ---------------------------------------------------------------------------

/// `CatalogAttribute` wrapper `{6, body, indexing, use, fts, data_history, 0, {1,<nil>}}`
/// (8.3.27+) and historical `{5,...}` / `{4,...}` (6 slots) and `{3,...}` (5 slots,
/// omitted `DataHistory` defaults to `Use`).
const CATALOG_ATTR_REV_6_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput, // body `{27,...}` decoded via BasicFeature body codec
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_USE),
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_DATA_HISTORY),
    SlotAccounting::ConstDefault("0"),
    SlotAccounting::ConstDefault("{1,00000000-0000-0000-0000-000000000000}"),
];

const CATALOG_ATTR_REV_5_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_USE),
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_DATA_HISTORY),
];

const CATALOG_ATTR_REV_3_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_USE),
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),
];

pub const CATALOG_ATTRIBUTE_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "6",
        arity: 8,
        slots: CATALOG_ATTR_REV_6_SLOTS,
    },
    RevisionSpec {
        revision_tag: "5",
        arity: 6,
        slots: CATALOG_ATTR_REV_5_SLOTS,
    },
    RevisionSpec {
        revision_tag: "4",
        arity: 6,
        slots: CATALOG_ATTR_REV_5_SLOTS,
    },
    RevisionSpec {
        revision_tag: "3",
        arity: 5,
        slots: CATALOG_ATTR_REV_3_SLOTS,
    },
];

/// `DocumentAttribute` wrapper `{6, body, indexing, fts, data_history, 0, {1,<nil>}}`
/// (8.3.27+) and historical `{5,...}` / `{4,...}` (5 slots) and `{3,...}` (4 slots,
/// omitted `DataHistory` defaults to `Use`).
const DOCUMENT_ATTR_REV_6_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_DATA_HISTORY),
    SlotAccounting::ConstDefault("0"),
    SlotAccounting::ConstDefault("{1,00000000-0000-0000-0000-000000000000}"),
];

const DOCUMENT_ATTR_REV_5_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_DATA_HISTORY),
];

const DOCUMENT_ATTR_REV_3_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),
];

pub const DOCUMENT_ATTRIBUTE_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "6",
        arity: 7,
        slots: DOCUMENT_ATTR_REV_6_SLOTS,
    },
    RevisionSpec {
        revision_tag: "5",
        arity: 5,
        slots: DOCUMENT_ATTR_REV_5_SLOTS,
    },
    RevisionSpec {
        revision_tag: "4",
        arity: 5,
        slots: DOCUMENT_ATTR_REV_5_SLOTS,
    },
    RevisionSpec {
        revision_tag: "3",
        arity: 4,
        slots: DOCUMENT_ATTR_REV_3_SLOTS,
    },
];

/// `TabularSectionAttribute` wrapper `{8, body, indexing, fts, data_history}`
/// and historical `{7,...}` (5 slots) and `{6,...}` (4 slots, omitted `DataHistory`
/// defaults to `Use`).
const TS_ATTR_REV_8_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_DATA_HISTORY),
];

const TS_ATTR_REV_6_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),
];

pub const TABULAR_SECTION_ATTRIBUTE_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "8",
        arity: 5,
        slots: TS_ATTR_REV_8_SLOTS,
    },
    RevisionSpec {
        revision_tag: "7",
        arity: 5,
        slots: TS_ATTR_REV_8_SLOTS,
    },
    RevisionSpec {
        revision_tag: "6",
        arity: 4,
        slots: TS_ATTR_REV_6_SLOTS,
    },
];

/// Plain DB attribute wrapper with modern tag `"4"`, legacy `"3"`, historical `"2"`
/// (`ExchangePlanAttribute`, `ChartOfCalculationTypesAttribute`).
pub const PLAIN_ATTR_4_3_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "4",
        arity: 7,
        slots: DOCUMENT_ATTR_REV_6_SLOTS,
    },
    RevisionSpec {
        revision_tag: "3",
        arity: 5,
        slots: DOCUMENT_ATTR_REV_5_SLOTS,
    },
    RevisionSpec {
        revision_tag: "2",
        arity: 4,
        slots: DOCUMENT_ATTR_REV_3_SLOTS,
    },
];

/// Plain DB attribute wrapper with modern tag `"3"`, legacy `"2"`, historical `"1"`
/// (`ChartOfAccountsAttribute`, `BusinessProcessAttribute`, `TaskAttribute`).
pub const PLAIN_ATTR_3_2_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "3",
        arity: 7,
        slots: DOCUMENT_ATTR_REV_6_SLOTS,
    },
    RevisionSpec {
        revision_tag: "2",
        arity: 5,
        slots: DOCUMENT_ATTR_REV_5_SLOTS,
    },
    RevisionSpec {
        revision_tag: "1",
        arity: 4,
        slots: DOCUMENT_ATTR_REV_3_SLOTS,
    },
];

/// Hierarchical DB attribute wrapper with modern tag `"3"`, legacy `"2"`, historical `"1"`
/// (`ChartOfCharacteristicTypesAttribute`).
pub const HIERARCHICAL_ATTR_3_2_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "3",
        arity: 8,
        slots: CATALOG_ATTR_REV_6_SLOTS,
    },
    RevisionSpec {
        revision_tag: "2",
        arity: 6,
        slots: CATALOG_ATTR_REV_5_SLOTS,
    },
    RevisionSpec {
        revision_tag: "1",
        arity: 5,
        slots: CATALOG_ATTR_REV_3_SLOTS,
    },
];

const FLAG_ATTR_REV_6_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_DATA_HISTORY),
];

const FLAG_ATTR_REV_5_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
];

/// `AccountingFlag` and `ExtDimensionAccountingFlag` wrapper `{6, body, DataHistory}`.
pub const ACCOUNTING_FLAG_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "6",
        arity: 3,
        slots: FLAG_ATTR_REV_6_SLOTS,
    },
    RevisionSpec {
        revision_tag: "5",
        arity: 2,
        slots: FLAG_ATTR_REV_5_SLOTS,
    },
];

const ADDRESSING_ATTR_REV_4_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_ADDRESSING_DIMENSION),
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_DATA_HISTORY),
];

const ADDRESSING_ATTR_REV_3_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_ADDRESSING_DIMENSION),
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),
];

/// `AddressingAttribute` wrapper `{4, body, Indexing, AddressingDimension, FTS, DataHistory}`
/// and historical `{3, ...}` (5 slots, omits `DataHistory` -> defaults to `Use`).
pub const ADDRESSING_ATTRIBUTE_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "4",
        arity: 6,
        slots: ADDRESSING_ATTR_REV_4_SLOTS,
    },
    RevisionSpec {
        revision_tag: "3",
        arity: 5,
        slots: ADDRESSING_ATTR_REV_3_SLOTS,
    },
];

const BARE_ATTR_REV_0_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
];

/// Bare attribute wrapper `{0, body}` (`ReportAttribute`, `DataProcessorAttribute`,
/// `ReportTabularSectionAttribute`, `DataProcessorTabularSectionAttribute`).
pub const BARE_ATTRIBUTE_REVISIONS: &[RevisionSpec] = &[RevisionSpec {
    revision_tag: "0",
    arity: 2,
    slots: BARE_ATTR_REV_0_SLOTS,
}];

/// Looks up the matching attribute wrapper revision for `(kind, tag, arity)`.
pub fn attribute_wrapper_revision(
    kind: ObjectKind,
    tag: &str,
    arity: usize,
) -> Option<&'static RevisionSpec> {
    attribute_wrapper_revisions(kind)?
        .iter()
        .find(|spec| spec.revision_tag == tag && spec.arity == arity)
}

pub fn attribute_wrapper_revisions(kind: ObjectKind) -> Option<&'static [RevisionSpec]> {
    Some(match kind {
        ObjectKind::CatalogAttribute => CATALOG_ATTRIBUTE_REVISIONS,
        ObjectKind::DocumentAttribute => DOCUMENT_ATTRIBUTE_REVISIONS,
        ObjectKind::TabularSectionAttribute => TABULAR_SECTION_ATTRIBUTE_REVISIONS,
        ObjectKind::ExchangePlanAttribute | ObjectKind::ChartOfCalculationTypesAttribute => {
            PLAIN_ATTR_4_3_REVISIONS
        }
        ObjectKind::ChartOfCharacteristicTypesAttribute => HIERARCHICAL_ATTR_3_2_REVISIONS,
        ObjectKind::ChartOfAccountsAttribute
        | ObjectKind::BusinessProcessAttribute
        | ObjectKind::TaskAttribute => PLAIN_ATTR_3_2_REVISIONS,
        ObjectKind::AccountingFlag | ObjectKind::ExtDimensionAccountingFlag => {
            ACCOUNTING_FLAG_REVISIONS
        }
        ObjectKind::AddressingAttribute => ADDRESSING_ATTRIBUTE_REVISIONS,
        ObjectKind::ReportAttribute
        | ObjectKind::ReportTabularSectionAttribute
        | ObjectKind::DataProcessorAttribute
        | ObjectKind::DataProcessorTabularSectionAttribute => BARE_ATTRIBUTE_REVISIONS,
        ObjectKind::InformationRegisterResource => crate::information_register::RESOURCE_REVISIONS,
        ObjectKind::InformationRegisterAttribute => {
            crate::information_register::ATTRIBUTE_REVISIONS
        }
        ObjectKind::InformationRegisterDimension => {
            crate::information_register::DIMENSION_REVISIONS
        }
        ObjectKind::AccumulationRegisterResource => {
            crate::accumulation_register::RESOURCE_REVISIONS
        }
        ObjectKind::AccumulationRegisterAttribute => {
            crate::accumulation_register::ATTRIBUTE_REVISIONS
        }
        ObjectKind::AccumulationRegisterDimension => {
            crate::accumulation_register::DIMENSION_REVISIONS
        }
        ObjectKind::AccountingRegisterDimension => crate::accounting_register::DIMENSION_REVISIONS,
        ObjectKind::AccountingRegisterResource => crate::accounting_register::RESOURCE_REVISIONS,
        ObjectKind::AccountingRegisterAttribute => crate::accounting_register::ATTRIBUTE_REVISIONS,
        ObjectKind::CalculationRegisterResource => crate::calculation_register::RESOURCE_REVISIONS,
        ObjectKind::CalculationRegisterAttribute => {
            crate::calculation_register::ATTRIBUTE_REVISIONS
        }
        ObjectKind::CalculationRegisterDimension => {
            crate::calculation_register::DIMENSION_REVISIONS
        }
        ObjectKind::ExternalDataSourceFunction => {
            std::slice::from_ref(&crate::external_data_source::FUNCTION_BASE.revision)
        }
        ObjectKind::ExternalDataSourceField => crate::external_data_source::FIELD_REVISIONS,
        ObjectKind::ExternalDataSourceCubeDimension => {
            crate::external_data_source::CUBE_DIMENSION_REVISIONS
        }
        ObjectKind::ExternalDataSourceCubeResource => {
            crate::external_data_source::CUBE_RESOURCE_REVISIONS
        }
        _ => return None,
    })
}

const fn attr_base(kind: ObjectKind, revision: RevisionSpec) -> BaseObjectSchema {
    BaseObjectSchema {
        kind,
        base_profile: ProfileId::V8_3_27,
        revision,
        fields: &[],
        child_collection_class: None,
        child_xml_tag: None,
        child_edt_tag: None,
    }
}

pub const CATALOG_ATTRIBUTE_BASE: BaseObjectSchema =
    attr_base(ObjectKind::CatalogAttribute, CATALOG_ATTRIBUTE_REVISIONS[0]);
pub const DOCUMENT_ATTRIBUTE_BASE: BaseObjectSchema = attr_base(
    ObjectKind::DocumentAttribute,
    DOCUMENT_ATTRIBUTE_REVISIONS[0],
);
pub const TABULAR_SECTION_ATTRIBUTE_BASE: BaseObjectSchema = attr_base(
    ObjectKind::TabularSectionAttribute,
    TABULAR_SECTION_ATTRIBUTE_REVISIONS[0],
);
pub const EXCHANGE_PLAN_ATTRIBUTE_BASE: BaseObjectSchema = attr_base(
    ObjectKind::ExchangePlanAttribute,
    PLAIN_ATTR_4_3_REVISIONS[0],
);
pub const CHART_OF_CHARACTERISTIC_TYPES_ATTRIBUTE_BASE: BaseObjectSchema = attr_base(
    ObjectKind::ChartOfCharacteristicTypesAttribute,
    HIERARCHICAL_ATTR_3_2_REVISIONS[0],
);
pub const CHART_OF_ACCOUNTS_ATTRIBUTE_BASE: BaseObjectSchema = attr_base(
    ObjectKind::ChartOfAccountsAttribute,
    PLAIN_ATTR_3_2_REVISIONS[0],
);
pub const ACCOUNTING_FLAG_BASE: BaseObjectSchema =
    attr_base(ObjectKind::AccountingFlag, ACCOUNTING_FLAG_REVISIONS[0]);
pub const EXT_DIMENSION_ACCOUNTING_FLAG_BASE: BaseObjectSchema = attr_base(
    ObjectKind::ExtDimensionAccountingFlag,
    ACCOUNTING_FLAG_REVISIONS[0],
);
pub const CHART_OF_CALCULATION_TYPES_ATTRIBUTE_BASE: BaseObjectSchema = attr_base(
    ObjectKind::ChartOfCalculationTypesAttribute,
    PLAIN_ATTR_4_3_REVISIONS[0],
);
pub const BUSINESS_PROCESS_ATTRIBUTE_BASE: BaseObjectSchema = attr_base(
    ObjectKind::BusinessProcessAttribute,
    PLAIN_ATTR_3_2_REVISIONS[0],
);
pub const TASK_ATTRIBUTE_BASE: BaseObjectSchema =
    attr_base(ObjectKind::TaskAttribute, PLAIN_ATTR_3_2_REVISIONS[0]);
pub const ADDRESSING_ATTRIBUTE_BASE: BaseObjectSchema = attr_base(
    ObjectKind::AddressingAttribute,
    ADDRESSING_ATTRIBUTE_REVISIONS[0],
);
pub const REPORT_ATTRIBUTE_BASE: BaseObjectSchema =
    attr_base(ObjectKind::ReportAttribute, BARE_ATTRIBUTE_REVISIONS[0]);
pub const REPORT_TABULAR_SECTION_ATTRIBUTE_BASE: BaseObjectSchema = attr_base(
    ObjectKind::ReportTabularSectionAttribute,
    BARE_ATTRIBUTE_REVISIONS[0],
);
pub const DATA_PROCESSOR_ATTRIBUTE_BASE: BaseObjectSchema = attr_base(
    ObjectKind::DataProcessorAttribute,
    BARE_ATTRIBUTE_REVISIONS[0],
);
pub const DATA_PROCESSOR_TABULAR_SECTION_ATTRIBUTE_BASE: BaseObjectSchema = attr_base(
    ObjectKind::DataProcessorTabularSectionAttribute,
    BARE_ATTRIBUTE_REVISIONS[0],
);

pub const EMPTY_DELTAS: &[ProfileDelta] = &[];
