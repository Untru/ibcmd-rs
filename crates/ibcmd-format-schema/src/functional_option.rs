//! Declarative format schema for `FunctionalOption` (`FunctionalOption extends MdObject`).
//!
//! Native brace row:
//! `{1, {2, <md_header>, <Location>, {0, N, {"#", 3ea29ea5-..., {0, {"#", 157fa490-..., {1, <uuid>}}}}...}, <PrivilegedGetMode>}, 0}`.

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec, ObjectKind,
    ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting, ValueKind, XmlBinding,
    XmlEmptyStyle,
};

pub const KIND: &str = "FunctionalOption";
pub const CLASS_ID: &str = "af547940-3268-434f-a3e7-e47d6d2638c3";
pub const CONTENT_ITEM_TYPE: &str = "3ea29ea5-66f6-4e3b-8595-d8940db766a2";

pub const F_LOCATION: FieldId = FieldId("FunctionalOption.Location");
pub const F_PRIVILEGED_GET_MODE: FieldId = FieldId("FunctionalOption.PrivilegedGetMode");
pub const F_CONTENT: FieldId = FieldId("FunctionalOption.Content");

const OWN_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_LOCATION,
        property_id: Some("98eafc16-765b-49e5-95c7-1f2a20625a01"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRef {
            expected_kind: None,
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Location",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "location",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_PRIVILEGED_GET_MODE,
        property_id: Some("2cb2a601-2817-4d6a-838c-a9caf79e4f47"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "PrivilegedGetMode",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "privilegedGetMode",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_CONTENT,
        property_id: Some("93a0e223-71ec-4c9d-8020-a62842ce0560"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::FunctionalOptionContent,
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
];

pub const FUNCTIONAL_OPTION: ClassSchema = ClassSchema {
    class: MdClass::FunctionalOption,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[TransientField {
        id: FieldId("FunctionalOption.SuppressObject"),
        property_id: Some("86b141c2-b7e6-45d1-8c62-a792fb6c249d"),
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
    SlotAccounting::Field(F_LOCATION),
    SlotAccounting::Field(F_CONTENT),
    SlotAccounting::Field(F_PRIVILEGED_GET_MODE),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::FunctionalOption,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "2",
        arity: 5,
        slots: SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
