//! Declarative `ClassSchema` and versioned wire layout for `Catalog`.
//!
//! EDT class hierarchy (`MdClass.xcore`):
//! `Catalog extends BasicDbObject, DataHistorySupport, AdditionalIndexesContainer`.
//!
//! All shared DB-object properties (`StandardAttributes`, `Characteristics`,
//! `InputByString`, `DataLockFields`, presentations, data history, etc.) are
//! inherited from `BasicDbObject` and `DataHistorySupport` via
//! `ClassSchema::parents` with zero duplication.
//!
//! Historical owner revisions (`46`, `47`, `52`, `53`, `54`, `55`, `56`, `57`)
//! are modeled declaratively here so `ibcmd-ir` decodes them without
//! string-rewriting passes in `ibcmd-dump`.

use crate::basic_db_object::{
    ALLOWED_LENGTH_VALUES, AUXILIARY_CHOICE_FORM_FIELD, AUXILIARY_LIST_FORM_FIELD,
    AUXILIARY_OBJECT_FORM_FIELD, CHOICE_HISTORY_ON_INPUT_FIELD, CHOICE_MODE_VALUES,
    CODE_NUMBER_TYPE_VALUES, DEFAULT_CHOICE_FORM_FIELD, DEFAULT_LIST_FORM_FIELD,
    DEFAULT_OBJECT_FORM_FIELD, DEFAULT_PRESENTATION_VALUES, DbCollectionKind, DbCollectionSpec,
    EDIT_TYPE_VALUES, EXECUTE_AFTER_WRITE_DATA_HISTORY_FIELD, F_AUXILIARY_CHOICE_FORM,
    F_AUXILIARY_LIST_FORM, F_AUXILIARY_OBJECT_FORM, F_BASED_ON, F_CHARACTERISTICS,
    F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING, F_CHOICE_HISTORY_ON_INPUT, F_CREATE_ON_INPUT,
    F_DATA_LOCK_FIELDS, F_DEFAULT_CHOICE_FORM, F_DEFAULT_LIST_FORM, F_DEFAULT_OBJECT_FORM,
    F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING, F_EXPLANATION,
    F_EXTENDED_LIST_PRESENTATION, F_EXTENDED_OBJECT_PRESENTATION,
    F_FULL_TEXT_SEARCH_ON_INPUT_BY_STRING, F_INCLUDE_HELP_IN_CONTENTS, F_INPUT_BY_STRING,
    F_LIST_PRESENTATION, F_OBJECT_PRESENTATION, F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING,
    F_STANDARD_ATTRIBUTES, F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE, INPUT_MODES_GROUP,
    PREDEFINED_DATA_UPDATE_VALUES, TEMPLATES_COLLECTION_CLASS,
    UPDATE_DATA_HISTORY_IMMEDIATELY_FIELD, bool_field, enum_field, int_field, ref_field,
    ref_list_field,
};
use crate::basic_form::CATALOG_FORM_CLASS;
use crate::common_command::CATALOG_COMMAND_CLASS;
use crate::md_object::{
    ClassSchema, F_EXTENDED_OBJECT, F_OBJECT_BELONGING, MdClass, TransientField,
};
use crate::{
    BaseObjectSchema, EnumEntry, FieldId, FieldSpec, ObjectKind, ProducedTypeSpec, ProfileDelta,
    ProfileId, RevisionSpec, SlotAccounting, ValueMap,
};

// Re-export inherited field IDs used by callers and parity tests.
pub use crate::basic_db_object::{
    F_DATA_HISTORY, F_DATA_LOCK_CONTROL_MODE, F_FULL_TEXT_SEARCH, F_USE_STANDARD_COMMANDS,
};
pub use crate::md_object::{F_COMMENT, F_NAME, F_SYNONYM};

/// `Catalog` metadata class UUID (`MdClass.xcore`).
pub const CATALOG_CLASS: &str = "cf4abea6-37b2-11d4-940f-008048da11f9";
/// `CatalogAttribute` collection class UUID.
pub const CATALOG_ATTRIBUTE_CLASS: &str = "cf4abea7-37b2-11d4-940f-008048da11f9";
/// `CatalogTabularSection` collection class UUID.
pub const CATALOG_TABULAR_SECTION_CLASS: &str = "932159f9-95b2-4e76-a8dd-8849fe5c5ded";

// ---------------------------------------------------------------------------
// Catalog-specific enumerations
// ---------------------------------------------------------------------------

/// `HierarchyType` (`HierarchyFoldersAndItems` 0, `HierarchyOfItems` 1).
pub const HIERARCHY_TYPE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("HierarchyFoldersAndItems"),
        edt: Some("HierarchyFoldersAndItems"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("HierarchyOfItems"),
        edt: Some("HierarchyOfItems"),
    },
]);

/// `CatalogCodesSeries` (`WholeCatalog` 0, `WithinSubordination` 1, `WithinOwnerSubordination` 2).
pub const CODE_SERIES_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("WholeCatalog"),
        edt: Some("WholeCatalog"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("WithinSubordination"),
        edt: Some("WithinSubordination"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("WithinOwnerSubordination"),
        edt: Some("WithinOwnerSubordination"),
    },
]);

/// `SubordinationUse` (`ToItems` 0, `ToFolders` 1, `ToFoldersAndItems` 2).
pub const SUBORDINATION_USE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("ToItems"),
        edt: Some("ToItems"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("ToFolders"),
        edt: Some("ToFolders"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("ToFoldersAndItems"),
        edt: Some("ToFoldersAndItems"),
    },
]);

// ---------------------------------------------------------------------------
// Own field IDs (`MdClass.xcore` lines 1468-1539)
// ---------------------------------------------------------------------------

pub const F_HIERARCHICAL: FieldId = FieldId("Catalog.Hierarchical");
pub const F_HIERARCHY_TYPE: FieldId = FieldId("Catalog.HierarchyType");
pub const F_LIMIT_LEVEL_COUNT: FieldId = FieldId("Catalog.LimitLevelCount");
pub const F_LEVEL_COUNT: FieldId = FieldId("Catalog.LevelCount");
pub const F_FOLDERS_ON_TOP: FieldId = FieldId("Catalog.FoldersOnTop");
pub const F_OWNERS: FieldId = FieldId("Catalog.Owners");
pub const F_SUBORDINATION_USE: FieldId = FieldId("Catalog.SubordinationUse");
pub const F_CODE_LENGTH: FieldId = FieldId("Catalog.CodeLength");
pub const F_DESCRIPTION_LENGTH: FieldId = FieldId("Catalog.DescriptionLength");
pub const F_CODE_TYPE: FieldId = FieldId("Catalog.CodeType");
pub const F_CODE_ALLOWED_LENGTH: FieldId = FieldId("Catalog.CodeAllowedLength");
pub const F_CODE_SERIES: FieldId = FieldId("Catalog.CodeSeries");
pub const F_CHECK_UNIQUE: FieldId = FieldId("Catalog.CheckUnique");
pub const F_AUTONUMBERING: FieldId = FieldId("Catalog.Autonumbering");
pub const F_DEFAULT_PRESENTATION: FieldId = FieldId("Catalog.DefaultPresentation");
pub const F_PREDEFINED_DATA_UPDATE: FieldId = FieldId("Catalog.PredefinedDataUpdate");
pub const F_EDIT_TYPE: FieldId = FieldId("Catalog.EditType");
pub const F_QUICK_CHOICE: FieldId = FieldId("Catalog.QuickChoice");
pub const F_CHOICE_MODE: FieldId = FieldId("Catalog.ChoiceMode");
pub const F_DEFAULT_FOLDER_FORM: FieldId = FieldId("Catalog.DefaultFolderForm");
pub const F_DEFAULT_FOLDER_CHOICE_FORM: FieldId = FieldId("Catalog.DefaultFolderChoiceForm");
pub const F_AUXILIARY_FOLDER_FORM: FieldId = FieldId("Catalog.AuxiliaryFolderForm");
pub const F_AUXILIARY_FOLDER_CHOICE_FORM: FieldId = FieldId("Catalog.AuxiliaryFolderChoiceForm");

/// Ordinary Catalog scalars that must be supplied for a complete descriptor.
/// XML and EDT presentation defaults do not prove an omitted input value.
pub const EXPLICIT_SCALARS: &[FieldId] = &[
    F_CHECK_UNIQUE,
    F_AUTONUMBERING,
    F_CODE_LENGTH,
    F_LEVEL_COUNT,
];

const CATALOG_OWN_FIELDS: &[FieldSpec] = &[
    bool_field(
        F_HIERARCHICAL,
        "b0ec341d-eede-4bb4-b303-ed50020b4c7f",
        "Hierarchical",
        "hierarchical",
        "false",
        "false",
    ),
    enum_field(
        F_HIERARCHY_TYPE,
        "a865d4e5-8584-4894-8e49-4b4206f98f5a",
        &HIERARCHY_TYPE_VALUES,
        "HierarchyType",
        "hierarchyType",
        "HierarchyFoldersAndItems",
        "HierarchyFoldersAndItems",
    ),
    bool_field(
        F_LIMIT_LEVEL_COUNT,
        "c7e7487f-9a48-4be3-9252-d80619dd4dab",
        "LimitLevelCount",
        "limitLevelCount",
        "false",
        "false",
    ),
    int_field(
        F_LEVEL_COUNT,
        "cf4abea5-37b2-11d4-940f-008048da11f9",
        "LevelCount",
        "levelCount",
        "2",
        "2",
    ),
    bool_field(
        F_FOLDERS_ON_TOP,
        "b69601f2-4cf6-11d4-9415-008048da11f9",
        "FoldersOnTop",
        "foldersOnTop",
        "true",
        "true",
    ),
    ref_list_field(
        F_OWNERS,
        "b69601f0-4cf6-11d4-9415-008048da11f9",
        None,
        "Owners",
        "owners",
    ),
    enum_field(
        F_SUBORDINATION_USE,
        "d88cdc71-8447-43bf-b566-0b7a55472238",
        &SUBORDINATION_USE_VALUES,
        "SubordinationUse",
        "subordinationUse",
        "ToItems",
        "ToItems",
    ),
    int_field(
        F_CODE_LENGTH,
        "37f2fa9d-b276-11d4-9435-004095e12fc7",
        "CodeLength",
        "codeLength",
        "9",
        "0",
    ),
    int_field(
        F_DESCRIPTION_LENGTH,
        "37f2fa9f-b276-11d4-9435-004095e12fc7",
        "DescriptionLength",
        "descriptionLength",
        "25",
        "0",
    ),
    enum_field(
        F_CODE_TYPE,
        "37f2fa9e-b276-11d4-9435-004095e12fc7",
        &CODE_NUMBER_TYPE_VALUES,
        "CodeType",
        "codeType",
        "String",
        "Number",
    ),
    enum_field(
        F_CODE_ALLOWED_LENGTH,
        "bf9cc511-eb2a-48b6-a666-7afb78b83f36",
        &ALLOWED_LENGTH_VALUES,
        "CodeAllowedLength",
        "codeAllowedLength",
        "Variable",
        "Fixed",
    ),
    enum_field(
        F_CODE_SERIES,
        "ea6cbf20-3c58-4040-bd90-4ee8c5efa474",
        &CODE_SERIES_VALUES,
        "CodeSeries",
        "codeSeries",
        "WholeCatalog",
        "WholeCatalog",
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
        "false",
        "false",
    ),
    enum_field(
        F_DEFAULT_PRESENTATION,
        "9cd510cf-abfc-11d4-9434-004095e12fc7",
        &DEFAULT_PRESENTATION_VALUES,
        "DefaultPresentation",
        "defaultPresentation",
        "AsDescription",
        "AsCode",
    ),
    enum_field(
        F_PREDEFINED_DATA_UPDATE,
        "e0f7a40c-d85a-468b-a598-d816bef1bb6c",
        &PREDEFINED_DATA_UPDATE_VALUES,
        "PredefinedDataUpdate",
        "predefinedDataUpdate",
        "Auto",
        "Auto",
    ),
    enum_field(
        F_EDIT_TYPE,
        "267add9b-837b-42d9-992d-374a808fd94d",
        &EDIT_TYPE_VALUES,
        "EditType",
        "editType",
        "InDialog",
        "InList",
    ),
    bool_field(
        F_QUICK_CHOICE,
        "1b3ecd33-43d7-45e4-a012-776d95785465",
        "QuickChoice",
        "quickChoice",
        "false",
        "false",
    ),
    enum_field(
        F_CHOICE_MODE,
        "cab319ad-716c-4d9e-9240-639aab7e9a0c",
        &CHOICE_MODE_VALUES,
        "ChoiceMode",
        "choiceMode",
        "BothWays",
        "FromForm",
    ),
    DEFAULT_OBJECT_FORM_FIELD,
    ref_field(
        F_DEFAULT_FOLDER_FORM,
        "b69601f4-4cf6-11d4-9415-008048da11f9",
        None,
        "DefaultFolderForm",
        "defaultFolderForm",
    ),
    DEFAULT_LIST_FORM_FIELD,
    DEFAULT_CHOICE_FORM_FIELD,
    ref_field(
        F_DEFAULT_FOLDER_CHOICE_FORM,
        "2b191b80-4ada-11d6-a3c9-0050bae0a776",
        None,
        "DefaultFolderChoiceForm",
        "defaultFolderChoiceForm",
    ),
    AUXILIARY_OBJECT_FORM_FIELD,
    ref_field(
        F_AUXILIARY_FOLDER_FORM,
        "53c0f725-cc2e-4a43-a19b-3740401a996b",
        None,
        "AuxiliaryFolderForm",
        "auxiliaryFolderForm",
    ),
    AUXILIARY_LIST_FORM_FIELD,
    AUXILIARY_CHOICE_FORM_FIELD,
    ref_field(
        F_AUXILIARY_FOLDER_CHOICE_FORM,
        "8c626437-9d8e-44dc-b70d-fc827b097643",
        None,
        "AuxiliaryFolderChoiceForm",
        "auxiliaryFolderChoiceForm",
    ),
    CHOICE_HISTORY_ON_INPUT_FIELD,
    UPDATE_DATA_HISTORY_IMMEDIATELY_FIELD,
    EXECUTE_AFTER_WRITE_DATA_HISTORY_FIELD,
];

/// Exact Designer XML `<Properties>` emission order for `Catalog`.
const CATALOG_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_HIERARCHICAL,
    F_HIERARCHY_TYPE,
    F_LIMIT_LEVEL_COUNT,
    F_LEVEL_COUNT,
    F_FOLDERS_ON_TOP,
    F_USE_STANDARD_COMMANDS,
    F_OWNERS,
    F_SUBORDINATION_USE,
    F_CODE_LENGTH,
    F_DESCRIPTION_LENGTH,
    F_CODE_TYPE,
    F_CODE_ALLOWED_LENGTH,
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
    F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING,
    F_FULL_TEXT_SEARCH_ON_INPUT_BY_STRING,
    F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING,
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
    F_INCLUDE_HELP_IN_CONTENTS,
    F_BASED_ON,
    F_DATA_LOCK_FIELDS,
    F_DATA_LOCK_CONTROL_MODE,
    F_FULL_TEXT_SEARCH,
    F_OBJECT_PRESENTATION,
    F_EXTENDED_OBJECT_PRESENTATION,
    F_LIST_PRESENTATION,
    F_EXTENDED_LIST_PRESENTATION,
    F_EXPLANATION,
    F_CREATE_ON_INPUT,
    F_CHOICE_HISTORY_ON_INPUT,
    F_DATA_HISTORY,
    F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE,
    F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING,
];

/// `Catalog extends BasicDbObject, DataHistorySupport, AdditionalIndexesContainer`.
pub const CATALOG: ClassSchema = ClassSchema {
    class: MdClass::Catalog,
    parents: &[
        MdClass::BasicDbObject,
        MdClass::DataHistorySupport,
        MdClass::AdditionalIndexesContainer,
    ],
    is_abstract: false,
    header: None,
    fields: CATALOG_OWN_FIELDS,
    transient: &[TransientField {
        id: FieldId("Catalog.Predefined"),
        property_id: Some("f440939a-f130-413b-9c9a-2b18c4af69c6"),
        edt_tag: "predefined",
        xml_tag: None,
    }],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(CATALOG_XML_ORDER),
    edt_order: None,
};

// ---------------------------------------------------------------------------
// Wire owner record revisions (`57`, `56`, `55`, `54`, `53`, `52`, `47`, `46`)
// ---------------------------------------------------------------------------

/// Current `Catalog` owner tuple: revision `57` (8.3.27+/8.5.1) and `56` (8.3.24), 61 slots.
pub const REV_57_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::GeneratedTypeId("Object"),
    SlotAccounting::GeneratedValueId("Object"),
    SlotAccounting::GeneratedTypeId("Ref"),
    SlotAccounting::GeneratedValueId("Ref"),
    SlotAccounting::GeneratedTypeId("Selection"),
    SlotAccounting::GeneratedValueId("Selection"),
    SlotAccounting::GeneratedTypeId("List"),
    SlotAccounting::GeneratedValueId("List"),
    SlotAccounting::WrappedHeader,
    SlotAccounting::Field(F_LEVEL_COUNT),
    SlotAccounting::Field(F_EDIT_TYPE),
    SlotAccounting::Field(F_OWNERS),
    SlotAccounting::Field(F_FOLDERS_ON_TOP),
    SlotAccounting::Field(F_CHECK_UNIQUE),
    SlotAccounting::Field(F_AUTONUMBERING),
    SlotAccounting::Field(F_CODE_SERIES),
    SlotAccounting::Field(F_CODE_LENGTH),
    SlotAccounting::Field(F_CODE_TYPE),
    SlotAccounting::Field(F_DESCRIPTION_LENGTH),
    SlotAccounting::Field(F_DEFAULT_PRESENTATION),
    SlotAccounting::Field(F_DEFAULT_OBJECT_FORM),
    SlotAccounting::Field(F_DEFAULT_FOLDER_FORM),
    SlotAccounting::Field(F_DEFAULT_LIST_FORM),
    SlotAccounting::Field(F_DEFAULT_CHOICE_FORM),
    SlotAccounting::Field(F_DEFAULT_FOLDER_CHOICE_FORM),
    SlotAccounting::Field(F_AUXILIARY_OBJECT_FORM),
    SlotAccounting::Field(F_AUXILIARY_FOLDER_FORM),
    SlotAccounting::Field(F_AUXILIARY_LIST_FORM),
    SlotAccounting::Field(F_AUXILIARY_CHOICE_FORM),
    SlotAccounting::Field(F_AUXILIARY_FOLDER_CHOICE_FORM),
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),
    SlotAccounting::Field(F_BASED_ON),
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),
    SlotAccounting::GeneratedTypeId("Manager"),
    SlotAccounting::GeneratedValueId("Manager"),
    SlotAccounting::Field(F_HIERARCHY_TYPE),
    SlotAccounting::Field(F_HIERARCHICAL),
    SlotAccounting::Field(F_LIMIT_LEVEL_COUNT),
    SlotAccounting::Field(F_SUBORDINATION_USE),
    SlotAccounting::Field(F_CHOICE_MODE),
    SlotAccounting::Field(F_QUICK_CHOICE),
    SlotAccounting::Field(F_INPUT_BY_STRING),
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_STANDARD_ATTRIBUTES),
    SlotAccounting::Field(F_OBJECT_PRESENTATION),
    SlotAccounting::Field(F_EXTENDED_OBJECT_PRESENTATION),
    SlotAccounting::Field(F_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXTENDED_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXPLANATION),
    SlotAccounting::Field(F_CODE_ALLOWED_LENGTH),
    SlotAccounting::Field(F_CHARACTERISTICS),
    SlotAccounting::Field(F_CREATE_ON_INPUT),
    SlotAccounting::Field(F_DATA_LOCK_FIELDS),
    SlotAccounting::Field(F_PREDEFINED_DATA_UPDATE),
    SlotAccounting::FieldGroup(INPUT_MODES_GROUP),
    SlotAccounting::Field(F_CHOICE_HISTORY_ON_INPUT),
    SlotAccounting::Field(F_DATA_HISTORY),
    SlotAccounting::Field(F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE),
    SlotAccounting::Field(F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING),
];

/// Every known `Catalog` owner tuple revision (current + historical).
pub const OWNER_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "57",
        arity: 61,
        slots: REV_57_SLOTS,
    },
    RevisionSpec {
        revision_tag: "56",
        arity: 61,
        slots: REV_57_SLOTS,
    },
    RevisionSpec {
        revision_tag: "55",
        arity: 59,
        slots: REV_57_SLOTS.split_at(59).0,
    },
    RevisionSpec {
        revision_tag: "54",
        arity: 59,
        slots: REV_57_SLOTS.split_at(59).0,
    },
    RevisionSpec {
        revision_tag: "53",
        arity: 58,
        slots: REV_57_SLOTS.split_at(58).0,
    },
    RevisionSpec {
        revision_tag: "52",
        arity: 58,
        slots: REV_57_SLOTS.split_at(58).0,
    },
    RevisionSpec {
        revision_tag: "47",
        arity: 53,
        slots: REV_57_SLOTS.split_at(53).0,
    },
    RevisionSpec {
        revision_tag: "46",
        arity: 53,
        slots: REV_57_SLOTS.split_at(53).0,
    },
];

/// Looks up a known `Catalog` owner revision by `(tag, arity)`.
pub fn owner_revision(tag: &str, arity: usize) -> Option<&'static RevisionSpec> {
    OWNER_REVISIONS
        .iter()
        .find(|spec| spec.revision_tag == tag && spec.arity == arity)
}

/// Returns whether `(tag, arity)` is a recognized `Catalog` owner record.
pub fn is_known_owner_revision(tag: &str, arity: usize) -> bool {
    owner_revision(tag, arity).is_some()
}

/// Stored standalone catalog envelope `{tag, owner, count, collections...}`.
pub const ROW_TAG: &str = "1";

/// Stored collections on a `Catalog` row `{1, <owner>, 5, <collections>...}` (UUID-sorted).
pub const COLLECTIONS: &[DbCollectionSpec] = &[
    DbCollectionSpec {
        class_uuid: TEMPLATES_COLLECTION_CLASS,
        xml_tag: "Template",
        kind: DbCollectionKind::Templates,
    },
    DbCollectionSpec {
        class_uuid: CATALOG_COMMAND_CLASS,
        xml_tag: "Command",
        kind: DbCollectionKind::Commands {
            kind: ObjectKind::CatalogCommand,
            owner_wrapper: true,
        },
    },
    DbCollectionSpec {
        class_uuid: CATALOG_TABULAR_SECTION_CLASS,
        xml_tag: "TabularSection",
        kind: DbCollectionKind::TabularSections(ObjectKind::CatalogTabularSection),
    },
    DbCollectionSpec {
        class_uuid: CATALOG_ATTRIBUTE_CLASS,
        xml_tag: "Attribute",
        kind: DbCollectionKind::Attributes(ObjectKind::CatalogAttribute),
    },
    DbCollectionSpec {
        class_uuid: CATALOG_FORM_CLASS,
        xml_tag: "Form",
        kind: DbCollectionKind::Forms(ObjectKind::CatalogForm),
    },
];

/// Designer XML `<ChildObjects>` emission order for `Catalog`.
pub const CHILD_XML_ORDER: &[&str] =
    &["Attribute", "TabularSection", "Form", "Template", "Command"];

/// Standard attribute wire markers for `Catalog`.
pub const STANDARD_ATTRIBUTES: &[(&str, i64)] = &[
    ("PredefinedDataName", -13),
    ("Predefined", -10),
    ("Ref", -8),
    ("DeletionMark", -7),
    ("IsFolder", -6),
    ("Owner", -5),
    ("Parent", -4),
    ("Description", -3),
    ("Code", -2),
];

/// Generated types emitted in `<InternalInfo>` / `<producedTypes>` for `Catalog`.
pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Object",
        designer_type_prefix: "CatalogObject",
        edt_tag: "objectType",
    },
    ProducedTypeSpec {
        category: "Ref",
        designer_type_prefix: "CatalogRef",
        edt_tag: "refType",
    },
    ProducedTypeSpec {
        category: "Selection",
        designer_type_prefix: "CatalogSelection",
        edt_tag: "selectionType",
    },
    ProducedTypeSpec {
        category: "List",
        designer_type_prefix: "CatalogList",
        edt_tag: "listType",
    },
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "CatalogManager",
        edt_tag: "managerType",
    },
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Catalog,
    base_profile: ProfileId::V8_3_27,
    revision: OWNER_REVISIONS[0],
    // Fields come from the EDT class hierarchy in `ResolvedSchema::resolve`.
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
