//! Declarative format schema for `FunctionalOptionsParameter`
//! (`FunctionalOptionsParameter extends MdObject`).
//!
//! Native brace row:
//! `{1, {0, <md_header>, <Use>}, 0}` where `<Use>` is `{0}` when empty or
//! `{0, N, {"#", 157fa490-..., {1, <uuid>}}...}` when non-empty.

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec, ObjectKind,
    ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting, ValueKind, XmlBinding,
    XmlEmptyStyle,
};

pub const KIND: &str = "FunctionalOptionsParameter";
pub const CLASS_ID: &str = "30d554db-541e-4f62-8970-a1c6dcfeb2bc";

pub const F_USE: FieldId = FieldId("FunctionalOptionsParameter.Use");

const OWN_FIELDS: &[FieldSpec] = &[FieldSpec {
    id: F_USE,
    property_id: Some("326fef5e-7e6d-4604-98ae-da47cc22d546"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::CompactDesignTimeRefList {
        expected_kind: None,
    },
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "Use",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "use",
        implicit_default: None,
        list_mode: EdtListMode::RepeatedSibling,
    }),
    si: None,
}];

pub const FUNCTIONAL_OPTIONS_PARAMETER: ClassSchema = ClassSchema {
    class: MdClass::FunctionalOptionsParameter,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[TransientField {
        id: FieldId("FunctionalOptionsParameter.SuppressObject"),
        property_id: Some("b9f06fd4-62d4-4e80-a9a1-56e4a4818d94"),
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
    SlotAccounting::Field(F_USE),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::FunctionalOptionsParameter,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "0",
        arity: 3,
        slots: SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
