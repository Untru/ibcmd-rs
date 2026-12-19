//! Declarative format schema for `DefinedType` (`DefinedType extends MdObject`).
//!
//! Native brace row: `{1, {0, <TypeId>, <ValueId>, <md_header>, <Type>}, 0}`.

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec, ObjectKind,
    ProducedTypeSpec, ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting,
    ValueKind, XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "DefinedType";
pub const CLASS_ID: &str = "c045099e-13b9-4fb6-9d50-fca00202971e";

pub const F_TYPE: FieldId = FieldId("DefinedType.Type");

pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[ProducedTypeSpec {
    category: "DefinedType",
    designer_type_prefix: "DefinedType",
    edt_tag: "containerType",
}];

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

pub const DEFINED_TYPE: ClassSchema = ClassSchema {
    class: MdClass::DefinedType,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[TransientField {
        id: FieldId("DefinedType.SuppressObject"),
        property_id: Some("ace17c92-e171-4855-b3d8-ba1a07d01416"),
        edt_tag: "suppressObject",
        xml_tag: None,
    }],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

const SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::GeneratedTypeId("DefinedType"),
    SlotAccounting::GeneratedValueId("DefinedType"),
    SlotAccounting::Header,
    SlotAccounting::Field(F_TYPE),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::DefinedType,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "0",
        arity: 5,
        slots: SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
