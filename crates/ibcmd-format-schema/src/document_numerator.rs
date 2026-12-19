//! Declarative format schema for `DocumentNumerator` (`DocumentNumerator extends MdObject`).
//!
//! Native brace row:
//! `{1, {3, <md_header>, NumberType, NumberLength, NumberPeriodicity, CheckUnique, NumberAllowedLength}, 0}`.

use crate::basic_db_object::{ALLOWED_LENGTH_VALUES, CODE_NUMBER_TYPE_VALUES};
use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, EnumEntry, FieldId, FieldSpec,
    ObjectKind, ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting, ValueKind,
    ValueMap, XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "DocumentNumerator";
pub const CLASS_ID: &str = "36a8e346-9aaa-4af9-bdbd-83be3c177977";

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

pub const F_NUMBER_TYPE: FieldId = FieldId("DocumentNumerator.NumberType");
pub const F_NUMBER_LENGTH: FieldId = FieldId("DocumentNumerator.NumberLength");
pub const F_NUMBER_ALLOWED_LENGTH: FieldId = FieldId("DocumentNumerator.NumberAllowedLength");
pub const F_NUMBER_PERIODICITY: FieldId = FieldId("DocumentNumerator.NumberPeriodicity");
pub const F_CHECK_UNIQUE: FieldId = FieldId("DocumentNumerator.CheckUnique");

const OWN_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_NUMBER_TYPE,
        property_id: Some("60643a07-120a-4a63-9dba-67369c0f0145"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&CODE_NUMBER_TYPE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "NumberType",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("String"),
        },
        edt: Some(EdtBinding {
            tag: "numberType",
            implicit_default: Some("String"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_NUMBER_LENGTH,
        property_id: Some("490eb6bd-24c4-4943-82aa-d0c4b666861b"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Int,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "NumberLength",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("0"),
        },
        edt: Some(EdtBinding {
            tag: "numberLength",
            implicit_default: Some("0"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_NUMBER_ALLOWED_LENGTH,
        property_id: Some("c6c9689d-2978-42e8-863f-0280c6a85b56"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&ALLOWED_LENGTH_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "NumberAllowedLength",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("Variable"),
        },
        edt: Some(EdtBinding {
            tag: "numberAllowedLength",
            implicit_default: Some("Variable"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_NUMBER_PERIODICITY,
        property_id: Some("67ebd6e9-d0ad-4b29-8d2b-3bfec03ff2cb"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&NUMBER_PERIODICITY_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "NumberPeriodicity",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("Nonperiodical"),
        },
        edt: Some(EdtBinding {
            tag: "numberPeriodicity",
            implicit_default: Some("Nonperiodical"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_CHECK_UNIQUE,
        property_id: Some("8336a121-59b3-427d-8e49-1c813662a550"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
];

pub const DOCUMENT_NUMERATOR: ClassSchema = ClassSchema {
    class: MdClass::DocumentNumerator,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[TransientField {
        id: FieldId("DocumentNumerator.SuppressObject"),
        property_id: Some("ee6100d1-e7b6-4a5d-9297-eb5cb4ddd0a5"),
        edt_tag: "suppressObject",
        xml_tag: None,
    }],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

const SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_NUMBER_TYPE),
    SlotAccounting::Field(F_NUMBER_LENGTH),
    SlotAccounting::Field(F_NUMBER_PERIODICITY),
    SlotAccounting::Field(F_CHECK_UNIQUE),
    SlotAccounting::Field(F_NUMBER_ALLOWED_LENGTH),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::DocumentNumerator,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "3",
        arity: 7,
        slots: SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
