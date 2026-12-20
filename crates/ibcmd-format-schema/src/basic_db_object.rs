//! Abstract base classes and shared enums/fields for heavy 1C DB metadata objects
//! (`BasicDbObject`, `DataHistorySupport`, `AdditionalIndexesContainer`).
//!
//! Mirrors EDT 2026.1 `MdClass.xcore`:
//! - `BasicDbObject extends MdObject`
//! - `DataHistorySupport` (interface)
//! - `AdditionalIndexesContainer` (interface)
//!
//! Concrete DB metadata classes (`Catalog`, `Document`, and Wave 2 classes such
//! as `ExchangePlan`, `ChartOfCharacteristicTypes`, `ChartOfAccounts`,
//! `ChartOfCalculationTypes`, `BusinessProcess`, `Task`) inherit these fields
//! via `ClassSchema::parents` with zero duplication.

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BraceSlot, EdtBinding, EdtListMode, EnumEntry, FieldId, FieldSpec, ProfileId, SchemaRevision,
    ValueKind, ValueMap, XmlBinding, XmlEmptyStyle,
};

// ---------------------------------------------------------------------------
// Shared enumerations (measured wire codes <-> Designer XML <-> EDT)
// ---------------------------------------------------------------------------

/// `DefaultDataLockControlMode` (`BasicDbObject.dataLockControlMode`).
pub const DATA_LOCK_CONTROL_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Automatic"),
        edt: Some("Automatic"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Managed"),
        edt: Some("Managed"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("AutomaticAndManaged"),
        edt: Some("AutomaticAndManaged"),
    },
]);

/// `FullTextSearchUsing` / `DataHistoryUse` (`DontUse` 0, `Use` 1).
pub const USE_DONT_USE_VALUES: ValueMap = ValueMap::new(&[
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
]);

/// `CreateOnInput` (`Auto` 0, `DontUse` 1, `Use` 2).
pub const CREATE_ON_INPUT_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Auto"),
        edt: Some("Auto"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("DontUse"),
        edt: Some("DontUse"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("Use"),
        edt: Some("Use"),
    },
]);

/// `ChoiceHistoryOnInput` (`Auto` 0, `DontUse` 1).
pub const CHOICE_HISTORY_ON_INPUT_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Auto"),
        edt: Some("Auto"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("DontUse"),
        edt: Some("DontUse"),
    },
]);

/// `SearchStringModeOnInputByString` (`Begin` 1, `AnyPart` 2).
pub const SEARCH_STRING_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "1",
        xml: Some("Begin"),
        edt: Some("Begin"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("AnyPart"),
        edt: Some("AnyPart"),
    },
]);

/// `FullTextSearchOnInputByString` (`Use` 1, `DontUse` 2).
pub const FULL_TEXT_SEARCH_ON_INPUT_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "1",
        xml: Some("Use"),
        edt: Some("Use"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("DontUse"),
        edt: Some("DontUse"),
    },
]);

/// `ChoiceDataGetModeOnInputByString` (`Directly` 0, `Background` 1).
pub const CHOICE_DATA_GET_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Directly"),
        edt: Some("Directly"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Background"),
        edt: Some("Background"),
    },
]);

/// `AllowedLength` (`Fixed` 0, `Variable` 1).
pub const ALLOWED_LENGTH_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Fixed"),
        edt: Some("Fixed"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Variable"),
        edt: Some("Variable"),
    },
]);

/// `CatalogCodeType` / `DocumentNumberType` (`Number` 0, `String` 1).
pub const CODE_NUMBER_TYPE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Number"),
        edt: Some("Number"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("String"),
        edt: Some("String"),
    },
]);

/// `EditType` (`InList` 0, `InDialog` 1, `BothWays` 2).
pub const EDIT_TYPE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("InList"),
        edt: Some("InList"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("InDialog"),
        edt: Some("InDialog"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("BothWays"),
        edt: Some("BothWays"),
    },
]);

/// `ChoiceMode` (`FromForm` 0, `QuickChoice` 1, `BothWays` 2).
pub const CHOICE_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("FromForm"),
        edt: Some("FromForm"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("QuickChoice"),
        edt: Some("QuickChoice"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("BothWays"),
        edt: Some("BothWays"),
    },
]);

/// `CatalogMainPresentation` (`AsCode` 0, `AsDescription` 1).
pub const DEFAULT_PRESENTATION_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("AsCode"),
        edt: Some("AsCode"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("AsDescription"),
        edt: Some("AsDescription"),
    },
]);

/// `PredefinedDataUpdate` (`Auto` 0, `AutoUpdate` 1, `DontAutoUpdate` 2).
pub const PREDEFINED_DATA_UPDATE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Auto"),
        edt: Some("Auto"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("AutoUpdate"),
        edt: Some("AutoUpdate"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("DontAutoUpdate"),
        edt: Some("DontAutoUpdate"),
    },
]);

/// `DocumentNumberPeriodicity` / `BusinessProcessNumberPeriodicity`
/// (`Nonperiodical` 0, `Year` 1, `Quarter` 2, `Month` 3, `Day` 4).
pub const NUMBER_PERIODICITY_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Nonperiodical"),
        edt: Some("Nonperiodical"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Year"),
        edt: Some("Year"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("Quarter"),
        edt: Some("Quarter"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("Month"),
        edt: Some("Month"),
    },
    EnumEntry {
        brace: "4",
        xml: Some("Day"),
        edt: Some("Day"),
    },
]);

// ---------------------------------------------------------------------------
// `DataHistorySupport` interface (`MdClass.xcore`)
// ---------------------------------------------------------------------------

pub const F_DATA_HISTORY: FieldId = FieldId("DataHistorySupport.DataHistory");

pub const DATA_HISTORY_FIELD: FieldSpec = FieldSpec {
    id: F_DATA_HISTORY,
    property_id: Some("9288a8ed-b259-46d0-a8e3-70d87956ff2d"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::Enum(&USE_DONT_USE_VALUES),
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "DataHistory",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: Some("DontUse"),
    },
    edt: Some(EdtBinding {
        tag: "dataHistory",
        implicit_default: Some("DontUse"),
        list_mode: EdtListMode::None,
    }),
    si: None,
};

const DATA_HISTORY_SUPPORT_FIELDS: &[FieldSpec] = &[DATA_HISTORY_FIELD];

/// `interface DataHistorySupport` (`MdClass.xcore`).
pub const DATA_HISTORY_SUPPORT: ClassSchema = ClassSchema {
    class: MdClass::DataHistorySupport,
    parents: &[],
    is_abstract: true,
    header: None,
    fields: DATA_HISTORY_SUPPORT_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

/// `interface AdditionalIndexesContainer` (`MdClass.xcore`).
pub const ADDITIONAL_INDEXES_CONTAINER: ClassSchema = ClassSchema {
    class: MdClass::AdditionalIndexesContainer,
    parents: &[],
    is_abstract: true,
    header: None,
    fields: &[],
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

// ---------------------------------------------------------------------------
// `BasicDbObject` fields (`MdClass.xcore` lines 1119-1168)
// ---------------------------------------------------------------------------

pub const F_USE_STANDARD_COMMANDS: FieldId = FieldId("BasicDbObject.UseStandardCommands");
pub const F_INPUT_BY_STRING: FieldId = FieldId("BasicDbObject.InputByString");
pub const F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING: FieldId =
    FieldId("BasicDbObject.SearchStringModeOnInputByString");
pub const F_FULL_TEXT_SEARCH_ON_INPUT_BY_STRING: FieldId =
    FieldId("BasicDbObject.FullTextSearchOnInputByString");
pub const F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING: FieldId =
    FieldId("BasicDbObject.ChoiceDataGetModeOnInputByString");
pub const F_STANDARD_ATTRIBUTES: FieldId = FieldId("BasicDbObject.StandardAttributes");
pub const F_CHARACTERISTICS: FieldId = FieldId("BasicDbObject.Characteristics");
pub const F_BASED_ON: FieldId = FieldId("BasicDbObject.BasedOn");
pub const F_CREATE_ON_INPUT: FieldId = FieldId("BasicDbObject.CreateOnInput");
pub const F_INCLUDE_HELP_IN_CONTENTS: FieldId = FieldId("BasicDbObject.IncludeHelpInContents");
pub const F_DATA_LOCK_FIELDS: FieldId = FieldId("BasicDbObject.DataLockFields");
pub const F_DATA_LOCK_CONTROL_MODE: FieldId = FieldId("BasicDbObject.DataLockControlMode");
pub const F_FULL_TEXT_SEARCH: FieldId = FieldId("BasicDbObject.FullTextSearch");
pub const F_OBJECT_PRESENTATION: FieldId = FieldId("BasicDbObject.ObjectPresentation");
pub const F_EXTENDED_OBJECT_PRESENTATION: FieldId =
    FieldId("BasicDbObject.ExtendedObjectPresentation");
pub const F_LIST_PRESENTATION: FieldId = FieldId("BasicDbObject.ListPresentation");
pub const F_EXTENDED_LIST_PRESENTATION: FieldId = FieldId("BasicDbObject.ExtendedListPresentation");
pub const F_EXPLANATION: FieldId = FieldId("BasicDbObject.Explanation");

/// Shared `InputModes` 3-element brace group `{SearchStringMode, FullTextSearch, ChoiceDataGetMode}`.
pub const INPUT_MODES_GROUP: &[FieldId] = &[
    F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING,
    F_FULL_TEXT_SEARCH_ON_INPUT_BY_STRING,
    F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING,
];

// Shared reusable FieldSpecs for DB objects (used across Catalog, Document, Wave 2)
pub const F_CHOICE_HISTORY_ON_INPUT: FieldId = FieldId("BasicDbObject.ChoiceHistoryOnInput");
pub const F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE: FieldId =
    FieldId("BasicDbObject.UpdateDataHistoryImmediatelyAfterWrite");
pub const F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING: FieldId =
    FieldId("BasicDbObject.ExecuteAfterWriteDataHistoryVersionProcessing");
pub const F_DEFAULT_OBJECT_FORM: FieldId = FieldId("BasicDbObject.DefaultObjectForm");
pub const F_DEFAULT_FOLDER_FORM: FieldId = FieldId("BasicDbObject.DefaultFolderForm");
pub const F_DEFAULT_LIST_FORM: FieldId = FieldId("BasicDbObject.DefaultListForm");
pub const F_DEFAULT_CHOICE_FORM: FieldId = FieldId("BasicDbObject.DefaultChoiceForm");
pub const F_DEFAULT_FOLDER_CHOICE_FORM: FieldId = FieldId("BasicDbObject.DefaultFolderChoiceForm");
pub const F_AUXILIARY_OBJECT_FORM: FieldId = FieldId("BasicDbObject.AuxiliaryObjectForm");
pub const F_AUXILIARY_FOLDER_FORM: FieldId = FieldId("BasicDbObject.AuxiliaryFolderForm");
pub const F_AUXILIARY_LIST_FORM: FieldId = FieldId("BasicDbObject.AuxiliaryListForm");
pub const F_AUXILIARY_CHOICE_FORM: FieldId = FieldId("BasicDbObject.AuxiliaryChoiceForm");
pub const F_AUXILIARY_FOLDER_CHOICE_FORM: FieldId =
    FieldId("BasicDbObject.AuxiliaryFolderChoiceForm");
pub const F_DEFAULT_FORM: FieldId = FieldId("AppliedObject.DefaultForm");
pub const F_AUXILIARY_FORM: FieldId = FieldId("AppliedObject.AuxiliaryForm");
pub const F_EXTENDED_PRESENTATION: FieldId = FieldId("AppliedObject.ExtendedPresentation");
pub const F_STANDARD_TABULAR_SECTIONS: FieldId =
    FieldId("StandardTabularPartSource.StandardTabularSections");
pub const F_EDIT_TYPE: FieldId = FieldId("BasicDbObject.EditType");
pub const F_QUICK_CHOICE: FieldId = FieldId("BasicDbObject.QuickChoice");
pub const F_CHOICE_MODE: FieldId = FieldId("BasicDbObject.ChoiceMode");
pub const F_PREDEFINED_DATA_UPDATE: FieldId = FieldId("BasicDbObject.PredefinedDataUpdate");
pub const F_CODE_ALLOWED_LENGTH: FieldId = FieldId("BasicDbObject.CodeAllowedLength");
pub const F_NUMBER_LENGTH: FieldId = FieldId("BasicDbObject.NumberLength");
pub const F_NUMBER_ALLOWED_LENGTH: FieldId = FieldId("BasicDbObject.NumberAllowedLength");

pub const fn str_field(
    id: FieldId,
    property_id: &'static str,
    xml_tag: &'static str,
    edt_tag: &'static str,
) -> FieldSpec {
    FieldSpec {
        id,
        property_id: Some(property_id),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: xml_tag,
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: edt_tag,
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    }
}

pub const fn bool_field(
    id: FieldId,
    property_id: &'static str,
    xml_tag: &'static str,
    edt_tag: &'static str,
    default_xml: &'static str,
    edt_default: &'static str,
) -> FieldSpec {
    FieldSpec {
        id,
        property_id: Some(property_id),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: xml_tag,
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some(default_xml),
        },
        edt: Some(EdtBinding {
            tag: edt_tag,
            implicit_default: Some(edt_default),
            list_mode: EdtListMode::None,
        }),
        si: None,
    }
}

pub const fn uint_field(
    id: FieldId,
    property_id: &'static str,
    xml_tag: &'static str,
    edt_tag: &'static str,
    default_xml: &'static str,
    edt_default: &'static str,
) -> FieldSpec {
    FieldSpec {
        id,
        property_id: Some(property_id),
        since: SchemaRevision::V3,
        value_kind: ValueKind::UInt,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: xml_tag,
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some(default_xml),
        },
        edt: Some(EdtBinding {
            tag: edt_tag,
            implicit_default: Some(edt_default),
            list_mode: EdtListMode::None,
        }),
        si: None,
    }
}

pub const fn int_field(
    id: FieldId,
    property_id: &'static str,
    xml_tag: &'static str,
    edt_tag: &'static str,
    default_xml: &'static str,
    edt_default: &'static str,
) -> FieldSpec {
    FieldSpec {
        id,
        property_id: Some(property_id),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Int,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: xml_tag,
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some(default_xml),
        },
        edt: Some(EdtBinding {
            tag: edt_tag,
            implicit_default: Some(edt_default),
            list_mode: EdtListMode::None,
        }),
        si: None,
    }
}

pub const fn enum_field(
    id: FieldId,
    property_id: &'static str,
    values: &'static ValueMap,
    xml_tag: &'static str,
    edt_tag: &'static str,
    default_xml: &'static str,
    edt_default: &'static str,
) -> FieldSpec {
    FieldSpec {
        id,
        property_id: Some(property_id),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(values),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: xml_tag,
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some(default_xml),
        },
        edt: Some(EdtBinding {
            tag: edt_tag,
            implicit_default: Some(edt_default),
            list_mode: EdtListMode::None,
        }),
        si: None,
    }
}

pub const fn localized_field(
    id: FieldId,
    property_id: &'static str,
    xml_tag: &'static str,
    edt_tag: &'static str,
) -> FieldSpec {
    FieldSpec {
        id,
        property_id: Some(property_id),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: xml_tag,
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: edt_tag,
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    }
}

pub const fn ref_field(
    id: FieldId,
    property_id: &'static str,
    expected_kind: Option<&'static str>,
    xml_tag: &'static str,
    edt_tag: &'static str,
) -> FieldSpec {
    FieldSpec {
        id,
        property_id: Some(property_id),
        since: SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRef { expected_kind },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: xml_tag,
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: edt_tag,
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    }
}

pub const fn ref_list_field(
    id: FieldId,
    property_id: &'static str,
    expected_kind: Option<&'static str>,
    xml_tag: &'static str,
    edt_tag: &'static str,
) -> FieldSpec {
    FieldSpec {
        id,
        property_id: Some(property_id),
        since: SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRefList { expected_kind },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: xml_tag,
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: edt_tag,
            implicit_default: None,
            list_mode: EdtListMode::RepeatedSibling,
        }),
        si: None,
    }
}

pub const CHOICE_HISTORY_ON_INPUT_FIELD: FieldSpec = enum_field(
    F_CHOICE_HISTORY_ON_INPUT,
    "7ba608f2-e654-42a3-8885-334fe88ca910",
    &CHOICE_HISTORY_ON_INPUT_VALUES,
    "ChoiceHistoryOnInput",
    "choiceHistoryOnInput",
    "Auto",
    "Auto",
);

pub const UPDATE_DATA_HISTORY_IMMEDIATELY_FIELD: FieldSpec = bool_field(
    F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE,
    "0912c390-3c7e-4de9-abd0-f9c9cb19f0e6",
    "UpdateDataHistoryImmediatelyAfterWrite",
    "updateDataHistoryImmediatelyAfterWrite",
    "false",
    "false",
);

pub const EXECUTE_AFTER_WRITE_DATA_HISTORY_FIELD: FieldSpec = bool_field(
    F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING,
    "c4986a1c-1315-4f86-9587-f1d116329b58",
    "ExecuteAfterWriteDataHistoryVersionProcessing",
    "executeAfterWriteDataHistoryVersionProcessing",
    "false",
    "false",
);

pub const DEFAULT_OBJECT_FORM_FIELD: FieldSpec = ref_field(
    F_DEFAULT_OBJECT_FORM,
    "b69601f3-4cf6-11d4-9415-008048da11f9",
    None,
    "DefaultObjectForm",
    "defaultObjectForm",
);

pub const DEFAULT_LIST_FORM_FIELD: FieldSpec = ref_field(
    F_DEFAULT_LIST_FORM,
    "b69601f5-4cf6-11d4-9415-008048da11f9",
    None,
    "DefaultListForm",
    "defaultListForm",
);

pub const DEFAULT_CHOICE_FORM_FIELD: FieldSpec = ref_field(
    F_DEFAULT_CHOICE_FORM,
    "b69601f6-4cf6-11d4-9415-008048da11f9",
    None,
    "DefaultChoiceForm",
    "defaultChoiceForm",
);

pub const AUXILIARY_OBJECT_FORM_FIELD: FieldSpec = ref_field(
    F_AUXILIARY_OBJECT_FORM,
    "98388ad1-7b6f-4049-bfdb-02b3e3789cdc",
    None,
    "AuxiliaryObjectForm",
    "auxiliaryObjectForm",
);

pub const AUXILIARY_LIST_FORM_FIELD: FieldSpec = ref_field(
    F_AUXILIARY_LIST_FORM,
    "367b60f5-2ad5-4399-a6b0-3dd8e4ac3650",
    None,
    "AuxiliaryListForm",
    "auxiliaryListForm",
);

pub const AUXILIARY_CHOICE_FORM_FIELD: FieldSpec = ref_field(
    F_AUXILIARY_CHOICE_FORM,
    "4f0c02fe-c9da-4f51-ae93-e69119d4eb2c",
    None,
    "AuxiliaryChoiceForm",
    "auxiliaryChoiceForm",
);

pub const DEFAULT_FOLDER_FORM_FIELD: FieldSpec = ref_field(
    F_DEFAULT_FOLDER_FORM,
    "b69601f4-4cf6-11d4-9415-008048da11f9",
    None,
    "DefaultFolderForm",
    "defaultFolderForm",
);

pub const DEFAULT_FOLDER_CHOICE_FORM_FIELD: FieldSpec = ref_field(
    F_DEFAULT_FOLDER_CHOICE_FORM,
    "2b191b80-4ada-11d6-a3c9-0050bae0a776",
    None,
    "DefaultFolderChoiceForm",
    "defaultFolderChoiceForm",
);

pub const AUXILIARY_FOLDER_FORM_FIELD: FieldSpec = ref_field(
    F_AUXILIARY_FOLDER_FORM,
    "53c0f725-cc2e-4a43-a19b-3740401a996b",
    None,
    "AuxiliaryFolderForm",
    "auxiliaryFolderForm",
);

pub const AUXILIARY_FOLDER_CHOICE_FORM_FIELD: FieldSpec = ref_field(
    F_AUXILIARY_FOLDER_CHOICE_FORM,
    "8c626437-9d8e-44dc-b70d-fc827b097643",
    None,
    "AuxiliaryFolderChoiceForm",
    "auxiliaryFolderChoiceForm",
);

pub const DEFAULT_FORM_FIELD: FieldSpec = ref_field(
    F_DEFAULT_FORM,
    "3e8c558e-64b4-405d-8ad3-7faf63b866ba",
    None,
    "DefaultForm",
    "defaultForm",
);

pub const AUXILIARY_FORM_FIELD: FieldSpec = ref_field(
    F_AUXILIARY_FORM,
    "2b017861-cb7f-449d-812a-3bd6a81b0177",
    None,
    "AuxiliaryForm",
    "auxiliaryForm",
);

pub const EXTENDED_PRESENTATION_FIELD: FieldSpec = localized_field(
    F_EXTENDED_PRESENTATION,
    "c9ba86bf-a1e7-440f-9450-adb61f886f88",
    "ExtendedPresentation",
    "extendedPresentation",
);

pub const STANDARD_TABULAR_SECTIONS_FIELD: FieldSpec = FieldSpec {
    id: F_STANDARD_TABULAR_SECTIONS,
    property_id: Some("28db313d-dbc2-4b83-8c4a-d2aeee708062"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::StandardTabularSections,
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "StandardTabularSections",
        namespace: None,
        empty_style: XmlEmptyStyle::OmitWhenEmpty,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "standardTabularSections",
        implicit_default: None,
        list_mode: EdtListMode::RepeatedSibling,
    }),
    si: None,
};

pub const USE_STANDARD_COMMANDS_FIELD: FieldSpec = bool_field(
    F_USE_STANDARD_COMMANDS,
    "d7be18bc-9899-48dd-8100-92dafc4dedea",
    "UseStandardCommands",
    "useStandardCommands",
    "true",
    "false",
);

pub const STANDARD_ATTRIBUTES_FIELD: FieldSpec = FieldSpec {
    id: F_STANDARD_ATTRIBUTES,
    property_id: Some("03f171e8-326f-41c6-9fa5-932a0b12cddf"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::StandardAttributes,
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "StandardAttributes",
        namespace: None,
        empty_style: XmlEmptyStyle::OmitWhenEmpty,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "standardAttributes",
        implicit_default: None,
        list_mode: EdtListMode::RepeatedSibling,
    }),
    si: None,
};

pub const CHARACTERISTICS_FIELD: FieldSpec = FieldSpec {
    id: F_CHARACTERISTICS,
    property_id: Some("97fc573f-64e4-46df-b464-077a96d76122"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::Characteristics,
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "Characteristics",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "characteristics",
        implicit_default: None,
        list_mode: EdtListMode::RepeatedSibling,
    }),
    si: None,
};

pub const INCLUDE_HELP_IN_CONTENTS_FIELD: FieldSpec = bool_field(
    F_INCLUDE_HELP_IN_CONTENTS,
    "1f2b167a-25fe-4f47-8710-933567dfa7d9",
    "IncludeHelpInContents",
    "includeHelpInContents",
    "false",
    "false",
);

pub const LIST_PRESENTATION_FIELD: FieldSpec = localized_field(
    F_LIST_PRESENTATION,
    "b894dce6-9f10-45d6-958f-45993525a044",
    "ListPresentation",
    "listPresentation",
);

pub const EXTENDED_LIST_PRESENTATION_FIELD: FieldSpec = localized_field(
    F_EXTENDED_LIST_PRESENTATION,
    "97f5ad64-29e4-410f-8ead-ec0dd5c5e58d",
    "ExtendedListPresentation",
    "extendedListPresentation",
);

pub const EXPLANATION_FIELD: FieldSpec = localized_field(
    F_EXPLANATION,
    "719346a1-02d5-4311-a141-4d22470a7ac3",
    "Explanation",
    "explanation",
);

pub const EDIT_TYPE_FIELD: FieldSpec = enum_field(
    F_EDIT_TYPE,
    "267add9b-837b-42d9-992d-374a808fd94d",
    &EDIT_TYPE_VALUES,
    "EditType",
    "editType",
    "InDialog",
    "InDialog",
);

pub const QUICK_CHOICE_FIELD: FieldSpec = bool_field(
    F_QUICK_CHOICE,
    "1b3ecd33-43d7-45e4-a012-776d95785465",
    "QuickChoice",
    "quickChoice",
    "true",
    "false",
);

pub const CHOICE_MODE_FIELD: FieldSpec = enum_field(
    F_CHOICE_MODE,
    "cab319ad-716c-4d9e-9240-639aab7e9a0c",
    &CHOICE_MODE_VALUES,
    "ChoiceMode",
    "choiceMode",
    "BothWays",
    "BothWays",
);

pub const PREDEFINED_DATA_UPDATE_FIELD: FieldSpec = enum_field(
    F_PREDEFINED_DATA_UPDATE,
    "e0f7a40c-d85a-468b-a598-d816bef1bb6c",
    &PREDEFINED_DATA_UPDATE_VALUES,
    "PredefinedDataUpdate",
    "predefinedDataUpdate",
    "Auto",
    "Auto",
);

pub const CODE_ALLOWED_LENGTH_FIELD: FieldSpec = enum_field(
    F_CODE_ALLOWED_LENGTH,
    "bf9cc511-eb2a-48b6-a666-7afb78b83f36",
    &ALLOWED_LENGTH_VALUES,
    "CodeAllowedLength",
    "codeAllowedLength",
    "Variable",
    "Variable",
);

pub const NUMBER_LENGTH_FIELD: FieldSpec = int_field(
    F_NUMBER_LENGTH,
    "490eb6bd-24c4-4943-82aa-d0c4b666861b",
    "NumberLength",
    "numberLength",
    "9",
    "9",
);

pub const NUMBER_ALLOWED_LENGTH_FIELD: FieldSpec = enum_field(
    F_NUMBER_ALLOWED_LENGTH,
    "c6c9689d-2978-42e8-863f-0280c6a85b56",
    &ALLOWED_LENGTH_VALUES,
    "NumberAllowedLength",
    "numberAllowedLength",
    "Variable",
    "Variable",
);

pub const INPUT_BY_STRING_FIELD: FieldSpec = FieldSpec {
    id: F_INPUT_BY_STRING,
    property_id: Some("b28cb2f0-9b2a-4784-bd09-2cb60497027f"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::FieldRefList,
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "InputByString",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "inputByString",
        implicit_default: None,
        list_mode: EdtListMode::RepeatedSibling,
    }),
    si: None,
};

pub const SEARCH_STRING_MODE_FIELD: FieldSpec = enum_field(
    F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING,
    "5bd5743d-bf9a-43bc-b7a9-c1a0b5984f78",
    &SEARCH_STRING_MODE_VALUES,
    "SearchStringModeOnInputByString",
    "searchStringModeOnInputByString",
    "Begin",
    "Begin",
);

pub const FULL_TEXT_SEARCH_ON_INPUT_FIELD: FieldSpec = enum_field(
    F_FULL_TEXT_SEARCH_ON_INPUT_BY_STRING,
    "9221cdfb-8935-49e7-9b1a-0b24d205297c",
    &FULL_TEXT_SEARCH_ON_INPUT_VALUES,
    "FullTextSearchOnInputByString",
    "fullTextSearchOnInputByString",
    "DontUse",
    "DontUse",
);

pub const CHOICE_DATA_GET_MODE_FIELD: FieldSpec = enum_field(
    F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING,
    "d80df833-0fcb-49e6-91c9-dda7ea01c2a5",
    &CHOICE_DATA_GET_MODE_VALUES,
    "ChoiceDataGetModeOnInputByString",
    "choiceDataGetModeOnInputByString",
    "Directly",
    "Directly",
);

pub const BASED_ON_FIELD: FieldSpec = ref_list_field(
    F_BASED_ON,
    "a1f564fd-c8e2-4aea-9e6e-2ee5fd5c2ed4",
    None,
    "BasedOn",
    "basedOn",
);

pub const CREATE_ON_INPUT_FIELD: FieldSpec = enum_field(
    F_CREATE_ON_INPUT,
    "33c74a4d-561f-4bc0-9eaa-8d21c893c0a9",
    &CREATE_ON_INPUT_VALUES,
    "CreateOnInput",
    "createOnInput",
    "Use",
    "Auto",
);

pub const DATA_LOCK_FIELDS_FIELD: FieldSpec = FieldSpec {
    id: F_DATA_LOCK_FIELDS,
    property_id: Some("130bff15-88ce-4f99-8610-abb4a300ebb0"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::FieldRefList,
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "DataLockFields",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "dataLockFields",
        implicit_default: None,
        list_mode: EdtListMode::RepeatedSibling,
    }),
    si: None,
};

pub const DATA_LOCK_CONTROL_MODE_FIELD: FieldSpec = enum_field(
    F_DATA_LOCK_CONTROL_MODE,
    "09c14dad-bd23-4d30-9c09-20ca3e5cd9f0",
    &DATA_LOCK_CONTROL_MODE_VALUES,
    "DataLockControlMode",
    "dataLockControlMode",
    "Managed",
    "Automatic",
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

pub const OBJECT_PRESENTATION_FIELD: FieldSpec = localized_field(
    F_OBJECT_PRESENTATION,
    "d79e10d1-ebb6-46c3-a053-55c3b7248b7e",
    "ObjectPresentation",
    "objectPresentation",
);

pub const EXTENDED_OBJECT_PRESENTATION_FIELD: FieldSpec = localized_field(
    F_EXTENDED_OBJECT_PRESENTATION,
    "3613fe2b-442b-4723-a0dd-4bad030dcfa5",
    "ExtendedObjectPresentation",
    "extendedObjectPresentation",
);

const BASIC_DB_OBJECT_FIELDS: &[FieldSpec] = &[
    USE_STANDARD_COMMANDS_FIELD,
    INPUT_BY_STRING_FIELD,
    SEARCH_STRING_MODE_FIELD,
    FULL_TEXT_SEARCH_ON_INPUT_FIELD,
    CHOICE_DATA_GET_MODE_FIELD,
    STANDARD_ATTRIBUTES_FIELD,
    CHARACTERISTICS_FIELD,
    BASED_ON_FIELD,
    CREATE_ON_INPUT_FIELD,
    INCLUDE_HELP_IN_CONTENTS_FIELD,
    DATA_LOCK_FIELDS_FIELD,
    DATA_LOCK_CONTROL_MODE_FIELD,
    FULL_TEXT_SEARCH_FIELD,
    OBJECT_PRESENTATION_FIELD,
    EXTENDED_OBJECT_PRESENTATION_FIELD,
    LIST_PRESENTATION_FIELD,
    EXTENDED_LIST_PRESENTATION_FIELD,
    EXPLANATION_FIELD,
];

/// `abstract class BasicDbObject extends MdObject` (`MdClass.xcore`).
pub const BASIC_DB_OBJECT: ClassSchema = ClassSchema {
    class: MdClass::BasicDbObject,
    parents: &[MdClass::MdObject],
    is_abstract: true,
    header: None,
    fields: BASIC_DB_OBJECT_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("BasicDbObject.ObjectModule"),
            property_id: Some("a637f77f-3840-441d-a1c3-699c8c5cb7e0"),
            edt_tag: "objectModule",
            xml_tag: Some("ObjectModule"),
        },
        TransientField {
            id: FieldId("BasicDbObject.ManagerModule"),
            property_id: Some("d1b64a2c-8078-4982-8190-8f81aefda192"),
            edt_tag: "managerModule",
            xml_tag: Some("ManagerModule"),
        },
        TransientField {
            id: FieldId("BasicDbObject.Help"),
            property_id: Some("038b5c85-fb1c-4082-9c4c-e69f8928bf3a"),
            edt_tag: "help",
            xml_tag: Some("Help"),
        },
        TransientField {
            id: FieldId("BasicDbObject.SuppressObject"),
            property_id: Some("05628bbc-2417-11eb-adc1-0242ac120002"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

// ---------------------------------------------------------------------------
// Reusable DB object collection descriptors
// ---------------------------------------------------------------------------

/// Declarative descriptor of one predefined standard tabular section on
/// `ChartOfAccounts` or `ChartOfCalculationTypes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StandardTabularSectionSpec {
    pub name: &'static str,
    pub marker: i64,
    pub attribute_codes: &'static [(&'static str, i64)],
}

/// Role of one child collection `{<class_uuid>, <count>, <items>...}` on a
/// heavy DB metadata object row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DbCollectionKind {
    /// Inline attribute children (`CatalogAttribute`, `DocumentAttribute`, `AccountingFlag`, `AddressingAttribute`, ...).
    Attributes(crate::ObjectKind),
    /// Inline tabular sections (`CatalogTabularSection`, `ReportTabularSection`, ...).
    TabularSections(crate::ObjectKind),
    /// Inline owned commands (`CatalogCommand`, `DocumentCommand`, ...).
    Commands {
        kind: crate::ObjectKind,
        owner_wrapper: bool,
    },
    /// Separately stored owned form descriptors listed by UUID.
    Forms(crate::ObjectKind),
    /// Separately stored owned template descriptors listed by UUID.
    Templates,
    /// Inline simple child records `{<record>, 0}` (e.g. `RecalculationDimension`,
    /// `ExternalDataSourceFunction`).
    SimpleInline(crate::ObjectKind),
    /// Separately stored owned child descriptors listed by UUID (e.g. `Recalculation`,
    /// `ExternalDataSourceTable`, `ExternalDataSourceCube`, `ExternalDataSourceCubeDimensionTable`).
    OwnedRefs {
        kind: crate::ObjectKind,
        xml_tag: &'static str,
    },
}

impl DbCollectionKind {
    pub const fn child_kind(self) -> crate::ObjectKind {
        match self {
            Self::Attributes(kind)
            | Self::TabularSections(kind)
            | Self::Forms(kind)
            | Self::SimpleInline(kind)
            | Self::OwnedRefs { kind, .. }
            | Self::Commands { kind, .. } => kind,
            Self::Templates => crate::ObjectKind::Template,
        }
    }

    pub const fn is_owned_ref(self) -> bool {
        matches!(
            self,
            Self::Forms(_) | Self::Templates | Self::OwnedRefs { .. }
        )
    }
}

/// One collection slot in `{1, <owner>, <N>, <collections>...}` (UUID-sorted).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DbCollectionSpec {
    pub class_uuid: &'static str,
    pub xml_tag: &'static str,
    pub kind: DbCollectionKind,
}

/// Platform class UUID of owned `Template` collections across all DB objects.
pub const TEMPLATES_COLLECTION_CLASS: &str = "3daea016-69b7-4ed4-9453-127911372fe6";

/// Platform class UUID of tabular-section `Attribute` collections.
pub const TS_ATTRIBUTES_COLLECTION_CLASS: &str = "888744e1-b616-11d4-9436-004095e12fc7";

/// Platform typed-value class UUID for a field reference (`InputByString`, `DataLockFields`).
pub const FIELD_REF_CLASS_ID: &str = "60ea359f-3a6e-48bb-8e71-d2a457572918";

/// Platform typed-value class UUID for a `Characteristic` entry.
pub const CHARACTERISTIC_CLASS_ID: &str = "fe839d42-d094-40ba-b903-75bccc21ba30";

/// Platform class UUID for a `StandardAttribute` entry.
pub const STANDARD_ATTRIBUTE_CLASS_ID: &str = "510405d3-2a0c-4fea-960a-7fee59b32f9b";

/// Platform class UUID for a localized string entry inside a property bag.
pub const LOCALIZED_STRING_CLASS_ID: &str = "87024738-fc2a-4436-ada1-df79d395c424";

/// Classifies a DB / applied metadata owner record by its numeric revision code
/// and slot count (`(kind_name, source_folder)`), covering both current and
/// historical revisions declared in `ibcmd-format-schema`.
pub fn owner_kind_and_folder(code: u32, arity: usize) -> Option<(&'static str, &'static str)> {
    owner_kind_and_folder_with_header(code, arity, None)
}

/// Like [`owner_kind_and_folder`], optionally disambiguating shared revision
/// codes using the 0-based slot index of the `{3,{1,0,<uuid>},...}` header.
pub fn owner_kind_and_folder_with_header(
    code: u32,
    arity: usize,
    header_index: Option<usize>,
) -> Option<(&'static str, &'static str)> {
    let tag = code.to_string();
    let header_matches = |revisions: &[crate::RevisionSpec]| -> bool {
        revisions.iter().any(|rev| {
            rev.revision_tag == tag
                && rev.arity == arity
                && match header_index {
                    None => true,
                    Some(idx) => matches!(
                        rev.slots.get(idx),
                        Some(crate::SlotAccounting::Header | crate::SlotAccounting::WrappedHeader)
                    ),
                }
        })
    };
    if header_matches(crate::document::OWNER_REVISIONS) {
        return Some(("Document", "Documents"));
    }
    if header_matches(crate::catalog::OWNER_REVISIONS) {
        return Some(("Catalog", "Catalogs"));
    }
    if header_matches(crate::exchange_plan::OWNER_REVISIONS)
        || header_index.is_some_and(|index| {
            matches!(
                crate::exchange_plan::identity_only_slots(&tag, arity)
                    .and_then(|slots| slots.get(index)),
                Some(crate::SlotAccounting::Header)
            )
        })
    {
        return Some((
            crate::exchange_plan::KIND,
            crate::exchange_plan::SOURCE_FOLDER,
        ));
    }
    if header_matches(crate::chart_of_characteristic_types::OWNER_REVISIONS) {
        return Some(("ChartOfCharacteristicTypes", "ChartsOfCharacteristicTypes"));
    }
    if header_matches(crate::chart_of_accounts::OWNER_REVISIONS) {
        return Some(("ChartOfAccounts", "ChartsOfAccounts"));
    }
    if header_matches(crate::chart_of_calculation_types::OWNER_REVISIONS) {
        return Some(("ChartOfCalculationTypes", "ChartsOfCalculationTypes"));
    }
    if header_matches(crate::business_process::OWNER_REVISIONS) {
        return Some(("BusinessProcess", "BusinessProcesses"));
    }
    if header_matches(crate::task::OWNER_REVISIONS) {
        return Some(("Task", "Tasks"));
    }
    if header_matches(crate::enum_object::OWNER_REVISIONS) {
        return Some(("Enum", "Enums"));
    }
    if header_matches(crate::document_journal::OWNER_REVISIONS) {
        return Some(("DocumentJournal", "DocumentJournals"));
    }
    if header_matches(crate::report::OWNER_REVISIONS) {
        return Some(("Report", "Reports"));
    }
    if header_matches(crate::data_processor::OWNER_REVISIONS) {
        return Some(("DataProcessor", "DataProcessors"));
    }
    None
}
