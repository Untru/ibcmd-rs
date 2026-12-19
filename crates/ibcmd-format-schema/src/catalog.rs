//! Declarative schema for `Catalog` core descriptor properties across
//! `8.3.27` (`2.20`), `8.5.1` (`2.21`), and `EDT`.

use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, EnumEntry, FieldId, FieldSpec,
    ObjectKind, ProfileDelta, ProfileId, RevisionSpec, SlotAccounting, ValueKind, ValueMap,
    XmlBinding, XmlEmptyStyle,
};

pub const F_NAME: FieldId = FieldId("Name");
pub const F_SYNONYM: FieldId = FieldId("Synonym");
pub const F_COMMENT: FieldId = FieldId("Comment");
pub const F_HIERARCHICAL: FieldId = FieldId("Hierarchical");
pub const F_HIERARCHY_TYPE: FieldId = FieldId("HierarchyType");
pub const F_LIMIT_LEVEL_COUNT: FieldId = FieldId("LimitLevelCount");
pub const F_LEVEL_COUNT: FieldId = FieldId("LevelCount");
pub const F_FOLDERS_ON_TOP: FieldId = FieldId("FoldersOnTop");
pub const F_USE_STANDARD_COMMANDS: FieldId = FieldId("UseStandardCommands");
pub const F_CODE_LENGTH: FieldId = FieldId("CodeLength");
pub const F_DESCRIPTION_LENGTH: FieldId = FieldId("DescriptionLength");
pub const F_CODE_TYPE: FieldId = FieldId("CodeType");
pub const F_CODE_ALLOWED_LENGTH: FieldId = FieldId("CodeAllowedLength");
pub const F_CODE_SERIES: FieldId = FieldId("CodeSeries");
pub const F_CHECK_UNIQUE: FieldId = FieldId("CheckUnique");
pub const F_AUTONUMBERING: FieldId = FieldId("Autonumbering");
pub const F_DEFAULT_PRESENTATION: FieldId = FieldId("DefaultPresentation");
pub const F_EDIT_TYPE: FieldId = FieldId("EditType");
pub const F_QUICK_CHOICE: FieldId = FieldId("QuickChoice");
pub const F_CHOICE_MODE: FieldId = FieldId("ChoiceMode");
pub const F_DATA_LOCK_CONTROL_MODE: FieldId = FieldId("DataLockControlMode");
pub const F_FULL_TEXT_SEARCH: FieldId = FieldId("FullTextSearch");
pub const F_DATA_HISTORY: FieldId = FieldId("DataHistory");

pub static HIERARCHY_TYPE_VALUES: ValueMap = ValueMap::new(&[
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

pub static CODE_TYPE_VALUES: ValueMap = ValueMap::new(&[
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

pub static ALLOWED_LENGTH_VALUES: ValueMap = ValueMap::new(&[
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

pub static CODE_SERIES_VALUES: ValueMap = ValueMap::new(&[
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

pub static DEFAULT_PRESENTATION_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("AsDescription"),
        edt: Some("AsDescription"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("AsCode"),
        edt: Some("AsCode"),
    },
]);

pub static EDIT_TYPE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("InDialog"),
        edt: Some("InDialog"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("InList"),
        edt: Some("InList"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("BothWays"),
        edt: Some("BothWays"),
    },
]);

pub static CHOICE_MODE_VALUES: ValueMap = ValueMap::new(&[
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

pub static DATA_LOCK_VALUES: ValueMap = ValueMap::new(&[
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
]);

pub static USE_DONT_USE_VALUES: ValueMap = ValueMap::new(&[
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

/// Phase-0 core Catalog descriptor subset (XML <-> IR <-> EDT parity).
const SLOTS_CORE: &[SlotAccounting] = &[SlotAccounting::RevisionTag, SlotAccounting::Header];

const FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_NAME,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::HeaderName,
        xml: XmlBinding {
            tag: "Name",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "name",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_SYNONYM,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::HeaderSynonym,
        xml: XmlBinding {
            tag: "Synonym",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "synonym",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_COMMENT,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::HeaderComment,
        xml: XmlBinding {
            tag: "Comment",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "comment",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_HIERARCHICAL,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "Hierarchical",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "hierarchical",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_HIERARCHY_TYPE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&HIERARCHY_TYPE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "HierarchyType",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("HierarchyFoldersAndItems"),
        },
        edt: Some(EdtBinding {
            tag: "hierarchyType",
            implicit_default: Some("HierarchyFoldersAndItems"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_LIMIT_LEVEL_COUNT,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "LimitLevelCount",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "limitLevelCount",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_LEVEL_COUNT,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Int,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "LevelCount",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("2"),
        },
        edt: Some(EdtBinding {
            tag: "levelCount",
            implicit_default: Some("2"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_FOLDERS_ON_TOP,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "FoldersOnTop",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("true"),
        },
        edt: Some(EdtBinding {
            tag: "foldersOnTop",
            implicit_default: Some("true"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_USE_STANDARD_COMMANDS,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "UseStandardCommands",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("true"),
        },
        edt: Some(EdtBinding {
            tag: "useStandardCommands",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_CODE_LENGTH,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Int,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "CodeLength",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("9"),
        },
        edt: Some(EdtBinding {
            tag: "codeLength",
            implicit_default: Some("0"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DESCRIPTION_LENGTH,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Int,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "DescriptionLength",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("25"),
        },
        edt: Some(EdtBinding {
            tag: "descriptionLength",
            implicit_default: Some("0"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_CODE_TYPE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&CODE_TYPE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "CodeType",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("String"),
        },
        edt: Some(EdtBinding {
            tag: "codeType",
            implicit_default: Some("Number"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_CODE_ALLOWED_LENGTH,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&ALLOWED_LENGTH_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "CodeAllowedLength",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("Variable"),
        },
        edt: Some(EdtBinding {
            tag: "codeAllowedLength",
            implicit_default: Some("Fixed"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_CODE_SERIES,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&CODE_SERIES_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "CodeSeries",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("WholeCatalog"),
        },
        edt: Some(EdtBinding {
            tag: "codeSeries",
            implicit_default: Some("WholeCatalog"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_CHECK_UNIQUE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "CheckUnique",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "checkUnique",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_AUTONUMBERING,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "Autonumbering",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "autonumbering",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DEFAULT_PRESENTATION,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&DEFAULT_PRESENTATION_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "DefaultPresentation",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("AsDescription"),
        },
        edt: Some(EdtBinding {
            tag: "defaultPresentation",
            implicit_default: Some("AsCode"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_EDIT_TYPE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&EDIT_TYPE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "EditType",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("InDialog"),
        },
        edt: Some(EdtBinding {
            tag: "editType",
            implicit_default: Some("InList"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_QUICK_CHOICE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "QuickChoice",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "quickChoice",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_CHOICE_MODE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&CHOICE_MODE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "ChoiceMode",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("BothWays"),
        },
        edt: Some(EdtBinding {
            tag: "choiceMode",
            implicit_default: Some("FromForm"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DATA_LOCK_CONTROL_MODE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&DATA_LOCK_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "DataLockControlMode",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("Managed"),
        },
        edt: Some(EdtBinding {
            tag: "dataLockControlMode",
            implicit_default: Some("Automatic"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_FULL_TEXT_SEARCH,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&USE_DONT_USE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "FullTextSearch",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("Use"),
        },
        edt: Some(EdtBinding {
            tag: "fullTextSearch",
            implicit_default: Some("DontUse"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DATA_HISTORY,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&USE_DONT_USE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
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
    },
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Catalog,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "48",
        arity: 2,
        slots: SLOTS_CORE,
    },
    fields: FIELDS,
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
