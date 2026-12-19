//! Declarative format schema for `SessionParameter` (`SessionParameter extends MdObject`).
//!
//! Native brace row: `{1, {1, {2, <md_header>, <Type>}}, 0}`.

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec, ObjectKind,
    ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting, ValueKind, XmlBinding,
    XmlEmptyStyle,
};

pub const KIND: &str = "SessionParameter";
pub const CLASS_ID: &str = "24c43748-c938-45d0-8d14-01424a72b11e";

pub const F_TYPE: FieldId = FieldId("SessionParameter.Type");

const OWN_FIELDS: &[FieldSpec] = &[FieldSpec {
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
}];

pub const SESSION_PARAMETER: ClassSchema = ClassSchema {
    class: MdClass::SessionParameter,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[TransientField {
        id: FieldId("SessionParameter.SuppressObject"),
        property_id: Some("4d1b0184-469e-448f-83f4-f8e967a48825"),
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
    SlotAccounting::TypedHeader(F_TYPE),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::SessionParameter,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "1",
        arity: 2,
        slots: SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
