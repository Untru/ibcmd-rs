//! Declarative format schema for `CommonAttribute`
//! (`CommonAttribute extends BasicFeature, DataHistorySupport`).
//!
//! Native brace row:
//! `{1, {5, <attribute_body_27>, <Content>, Indexing, FullTextSearch, DataSeparation, AutoUse, {1, DataSeparationValue}, {1, DataSeparationUse}, {1, ConditionalSeparation}, UsersSeparation, AuthenticationSeparation, SeparatedDataUse, ConfigurationExtensionsSeparation, DataHistory}, 0}`.

use crate::basic_db_object::{
    CHOICE_HISTORY_ON_INPUT_FIELD, F_CHOICE_HISTORY_ON_INPUT, F_DATA_HISTORY, USE_DONT_USE_VALUES,
};
use crate::basic_feature::{
    F_CHOICE_FOLDERS_AND_ITEMS, F_CHOICE_FORM, F_CHOICE_PARAMETER_LINKS, F_CHOICE_PARAMETERS,
    F_CREATE_ON_INPUT, F_EDIT_FORMAT, F_EXTENDED_EDIT, F_FILL_CHECKING, F_FILL_FROM_FILLING_VALUE,
    F_FILL_VALUE, F_FORMAT, F_LINK_BY_TYPE, F_MARK_NEGATIVES, F_MASK, F_MAX_VALUE, F_MIN_VALUE,
    F_MULTI_LINE, F_PASSWORD_MODE, F_QUICK_CHOICE, F_TOOL_TIP, F_TYPE,
    FILL_FROM_FILLING_VALUE_FIELD, FILL_VALUE_FIELD, INDEXING_VALUES,
};
use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
    TransientField,
};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, EnumEntry, FieldId, FieldSpec,
    ObjectKind, ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting, ValueKind,
    ValueMap, XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "CommonAttribute";
pub const CLASS_ID: &str = "15794563-ccec-41f6-a83c-ec5f7b9a5bc1";

/// `CommonAttributeUse` inside `CommonAttributeContentItem.use` (`Auto`=0, `Use`=1, `DontUse`=2).
pub const CONTENT_USE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Auto"),
        edt: Some("Auto"),
    },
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

/// `CommonAttributeAutoUse` (`Use`=0, `DontUse`=1).
pub const AUTO_USE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Use"),
        edt: Some("Use"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("DontUse"),
        edt: Some("DontUse"),
    },
]);

/// `CommonAttributeDataSeparation` (`Separate`=0, `DontUse`=1).
pub const DATA_SEPARATION_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Separate"),
        edt: Some("Separate"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("DontUse"),
        edt: Some("DontUse"),
    },
]);

/// `CommonAttributeSeparatedDataUse` (`Independently`=0, `IndependentlyAndSimultaneously`=1).
pub const SEPARATED_DATA_USE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Independently"),
        edt: Some("Independently"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("IndependentlyAndSimultaneously"),
        edt: Some("IndependentlyAndSimultaneously"),
    },
]);

/// `CommonAttributeSeparationPreference` (`DontUse`=0, `Separate`=1).
pub const SEPARATION_PREFERENCE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("DontUse"),
        edt: Some("DontUse"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Separate"),
        edt: Some("Separate"),
    },
]);

pub const F_CONTENT: FieldId = FieldId("CommonAttribute.Content");
pub const F_AUTO_USE: FieldId = FieldId("CommonAttribute.AutoUse");
pub const F_DATA_SEPARATION: FieldId = FieldId("CommonAttribute.DataSeparation");
pub const F_SEPARATED_DATA_USE: FieldId = FieldId("CommonAttribute.SeparatedDataUse");
pub const F_DATA_SEPARATION_VALUE: FieldId = FieldId("CommonAttribute.DataSeparationValue");
pub const F_DATA_SEPARATION_USE: FieldId = FieldId("CommonAttribute.DataSeparationUse");
pub const F_CONDITIONAL_SEPARATION: FieldId = FieldId("CommonAttribute.ConditionalSeparation");
pub const F_USERS_SEPARATION: FieldId = FieldId("CommonAttribute.UsersSeparation");
pub const F_AUTHENTICATION_SEPARATION: FieldId =
    FieldId("CommonAttribute.AuthenticationSeparation");
pub const F_CONFIGURATION_EXTENSIONS_SEPARATION: FieldId =
    FieldId("CommonAttribute.ConfigurationExtensionsSeparation");
pub const F_INDEXING: FieldId = FieldId("CommonAttribute.Indexing");
pub const F_FULL_TEXT_SEARCH: FieldId = FieldId("CommonAttribute.FullTextSearch");

const OWN_FIELDS: &[FieldSpec] = &[
    FILL_FROM_FILLING_VALUE_FIELD,
    FILL_VALUE_FIELD,
    CHOICE_HISTORY_ON_INPUT_FIELD,
    FieldSpec {
        id: F_CONTENT,
        property_id: Some("964e62d0-81d1-45c8-a45c-41c7923e0ef5"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::CommonAttributeContent,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Content",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "content",
            implicit_default: None,
            list_mode: EdtListMode::RepeatedSibling,
        }),
        si: None,
    },
    FieldSpec {
        id: F_AUTO_USE,
        property_id: Some("e481e723-7547-4017-9589-f208239231ff"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&AUTO_USE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "AutoUse",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("Use"),
        },
        edt: Some(EdtBinding {
            tag: "autoUse",
            implicit_default: Some("Use"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DATA_SEPARATION,
        property_id: Some("07d2661d-9884-4100-b9ac-f09cdebc1424"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&DATA_SEPARATION_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "DataSeparation",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("DontUse"),
        },
        edt: Some(EdtBinding {
            tag: "dataSeparation",
            implicit_default: Some("Separate"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_SEPARATED_DATA_USE,
        property_id: Some("6afd32d1-6c03-4ca8-ba49-a6df3d70c22b"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&SEPARATED_DATA_USE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "SeparatedDataUse",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("Independently"),
        },
        edt: Some(EdtBinding {
            tag: "separatedDataUse",
            implicit_default: Some("Independently"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DATA_SEPARATION_VALUE,
        property_id: Some("bbcc543c-59d7-4351-b352-089c023e133e"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::WrappedDesignTimeRef {
            expected_kind: None,
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "DataSeparationValue",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "dataSeparationValue",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DATA_SEPARATION_USE,
        property_id: Some("f43c643b-d769-4d4a-95cb-aac43a185205"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::WrappedDesignTimeRef {
            expected_kind: None,
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "DataSeparationUse",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "dataSeparationUse",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_CONDITIONAL_SEPARATION,
        property_id: Some("5dcc98dd-b3eb-4aa3-a856-4132c98c2ae3"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::WrappedDesignTimeRef {
            expected_kind: None,
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "ConditionalSeparation",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "conditionalSeparation",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_USERS_SEPARATION,
        property_id: Some("2c53666f-7e17-4191-a01c-e2bc04859960"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&SEPARATION_PREFERENCE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "UsersSeparation",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("DontUse"),
        },
        edt: Some(EdtBinding {
            tag: "usersSeparation",
            implicit_default: Some("Separate"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_AUTHENTICATION_SEPARATION,
        property_id: Some("a34bf27e-5104-46ca-b390-152693c0aabd"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&SEPARATION_PREFERENCE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "AuthenticationSeparation",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("DontUse"),
        },
        edt: Some(EdtBinding {
            tag: "authenticationSeparation",
            implicit_default: Some("Separate"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_CONFIGURATION_EXTENSIONS_SEPARATION,
        property_id: Some("5d8103d9-e769-4c28-8b0a-03710201b262"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&SEPARATION_PREFERENCE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "ConfigurationExtensionsSeparation",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("DontUse"),
        },
        edt: Some(EdtBinding {
            tag: "configurationExtensionsSeparation",
            implicit_default: Some("Separate"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_INDEXING,
        property_id: Some("a93a67a0-1955-11d6-a3c7-0050bae0a776"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&INDEXING_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Indexing",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("DontIndex"),
        },
        edt: Some(EdtBinding {
            tag: "indexing",
            implicit_default: Some("DontIndex"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_FULL_TEXT_SEARCH,
        property_id: Some("d4232326-022b-421e-b6d3-88e418f74327"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&USE_DONT_USE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "FullTextSearch",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("DontUse"),
        },
        edt: Some(EdtBinding {
            tag: "fullTextSearch",
            implicit_default: Some("DontUse"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

const XML_ORDER: &[FieldId] = &[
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
    F_CONTENT,
    F_AUTO_USE,
    F_DATA_SEPARATION,
    F_SEPARATED_DATA_USE,
    F_DATA_SEPARATION_VALUE,
    F_DATA_SEPARATION_USE,
    F_CONDITIONAL_SEPARATION,
    F_USERS_SEPARATION,
    F_AUTHENTICATION_SEPARATION,
    F_CONFIGURATION_EXTENSIONS_SEPARATION,
    F_INDEXING,
    F_FULL_TEXT_SEARCH,
    F_DATA_HISTORY,
];

const EDT_ORDER: &[FieldId] = &[
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_OBJECT_BELONGING,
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
    F_CONTENT,
    F_AUTO_USE,
    F_DATA_SEPARATION,
    F_SEPARATED_DATA_USE,
    F_DATA_SEPARATION_VALUE,
    F_DATA_SEPARATION_USE,
    F_CONDITIONAL_SEPARATION,
    F_USERS_SEPARATION,
    F_AUTHENTICATION_SEPARATION,
    F_CONFIGURATION_EXTENSIONS_SEPARATION,
    F_INDEXING,
    F_FULL_TEXT_SEARCH,
    F_DATA_HISTORY,
];

pub const COMMON_ATTRIBUTE: ClassSchema = ClassSchema {
    class: MdClass::CommonAttribute,
    parents: &[MdClass::BasicFeature, MdClass::DataHistorySupport],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[TransientField {
        id: FieldId("CommonAttribute.SuppressObject"),
        property_id: Some("467fa4e4-1779-4c1e-a0b1-d7f447e2d0e6"),
        edt_tag: "suppressObject",
        xml_tag: None,
    }],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(XML_ORDER),
    edt_order: Some(EDT_ORDER),
};

const SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::AttributeBody,
    SlotAccounting::Field(F_CONTENT),
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_DATA_SEPARATION),
    SlotAccounting::Field(F_AUTO_USE),
    SlotAccounting::Field(F_DATA_SEPARATION_VALUE),
    SlotAccounting::Field(F_DATA_SEPARATION_USE),
    SlotAccounting::Field(F_CONDITIONAL_SEPARATION),
    SlotAccounting::Field(F_USERS_SEPARATION),
    SlotAccounting::Field(F_AUTHENTICATION_SEPARATION),
    SlotAccounting::Field(F_SEPARATED_DATA_USE),
    SlotAccounting::Field(F_CONFIGURATION_EXTENSIONS_SEPARATION),
    SlotAccounting::Field(F_DATA_HISTORY),
];

/// Historical revision `3` (13 slots): ends at `SeparatedDataUse`; the
/// omitted extension separation and data-history fields project as
/// `Separate` and `Use` on the 8.3.27 reader.
const REV_3_SLOTS: &[SlotAccounting] = SLOTS.split_at(13).0;
/// Historical revision `4` (14 slots): adds `ConfigurationExtensionsSeparation`
/// and omits only `DataHistory`, which projects as `Use`.
const REV_4_SLOTS: &[SlotAccounting] = SLOTS.split_at(14).0;

pub const REV_3_SPEC: RevisionSpec = RevisionSpec {
    revision_tag: "3",
    arity: 13,
    slots: REV_3_SLOTS,
};

pub const REV_4_SPEC: RevisionSpec = RevisionSpec {
    revision_tag: "4",
    arity: 14,
    slots: REV_4_SLOTS,
};

const REV_5_SPEC: RevisionSpec = RevisionSpec {
    revision_tag: "5",
    arity: 15,
    slots: SLOTS,
};

/// Declarative owner revisions: current 5 (15 slots), historical 4 (14 slots)
/// and 3 (13 slots); the older rows are layout prefixes.
pub const OWNER_REVISIONS: &[RevisionSpec] = &[REV_5_SPEC, REV_4_SPEC, REV_3_SPEC];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::CommonAttribute,
    base_profile: ProfileId::V8_3_27,
    revision: REV_5_SPEC,
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub fn record_revision(tag: &str, arity: usize) -> Option<&'static RevisionSpec> {
    OWNER_REVISIONS
        .iter()
        .find(|spec| spec.revision_tag == tag && spec.arity == arity)
}

/// Values the platform gives fields omitted by historical CommonAttribute
/// revisions. Current rev 5 rows carry every field explicitly.
pub fn omitted_field_value(revision_tag: &str, field: FieldId) -> Option<&'static str> {
    match (revision_tag, field) {
        ("3", F_CONFIGURATION_EXTENSIONS_SEPARATION) => Some("Separate"),
        ("3" | "4", F_DATA_HISTORY) => Some("Use"),
        _ => None,
    }
}

pub const DELTAS: &[ProfileDelta] = &[];
