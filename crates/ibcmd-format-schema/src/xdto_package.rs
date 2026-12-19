//! Declarative schema and class model for `XDTOPackage` metadata objects.
//!
//! EDT class hierarchy (`MdClass.xcore`): `XDTOPackage extends MdObject`.
//! Header fields are inherited from `MdObject`; the class declares only its
//! own `Namespace` property and marks `package` and `suppressObject` transient.
//!
//! Stored brace row: `{1,{1,<header>,"Namespace"},0}`.

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec, ObjectKind,
    ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting, ValueKind, XmlBinding,
    XmlEmptyStyle,
};

pub const KIND: &str = "XDTOPackage";
pub const SOURCE_FOLDER: &str = "XDTOPackages";

/// Revision tag of the `XDTOPackage` descriptor record body.
pub const RECORD_REVISION_TAG: &str = "1";

pub const F_NAMESPACE: FieldId = FieldId("XDTOPackage.Namespace");

const NAMESPACE_FIELD: FieldSpec = FieldSpec {
    id: F_NAMESPACE,
    property_id: Some("c8a6c337-57d5-479f-84c5-76c73e6761ee"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::Str,
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "Namespace",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "namespace",
        implicit_default: None,
        list_mode: EdtListMode::None,
    }),
    si: None,
};

const OWN_FIELDS: &[FieldSpec] = &[NAMESPACE_FIELD];

/// Class descriptor: `XDTOPackage extends MdObject`.
pub const XDTO_PACKAGE: ClassSchema = ClassSchema {
    class: MdClass::XDTOPackage,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("XDTOPackage.Package"),
            property_id: Some("2153da00-9515-40fd-b57e-39adf28c839f"),
            edt_tag: "package",
            xml_tag: None,
        },
        TransientField {
            id: FieldId("XDTOPackage.SuppressObject"),
            property_id: Some("016263ac-789f-431e-bcb7-dc44a8bd05a3"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

/// Inner payload `{1,<header>,"Namespace"}`.
const REV_1_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_NAMESPACE),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::XDTOPackage,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: RECORD_REVISION_TAG,
        arity: 3,
        slots: REV_1_SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
