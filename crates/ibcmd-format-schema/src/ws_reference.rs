//! Declarative schema and class model for `WSReference` metadata objects.
//!
//! EDT class hierarchy (`MdClass.xcore`): `WSReference extends MdObject`.
//! Carries a `Manager` produced type (`WSReferenceManager.<Name>`) and
//! `LocationURL` stored in brace as `{"LocationURL", 0}`.
//!
//! Stored brace row: `{1,{2,{"LocationURL",0},<header>,<type_id>,<value_id>},0}`.

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec, ObjectKind,
    ProducedTypeSpec, ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting,
    ValueKind, XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "WSReference";
pub const SOURCE_FOLDER: &str = "WSReferences";

pub const RECORD_REVISION_TAG: &str = "2";

/// Uncontrolled property defaults the adopted-object encoder writes when the
/// source XML omitted them (measured in 8.3.27.2214).
pub const ADOPTED_DEFAULT_PROPERTIES: &[(&str, &str)] = &[("LocationURL", "")];

pub const F_LOCATION_URL: FieldId = FieldId("WSReference.LocationURL");

const OWN_FIELDS: &[FieldSpec] = &[FieldSpec {
    id: F_LOCATION_URL,
    property_id: Some("ee439090-8334-44a0-8269-28a0d1f02071"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::WrappedStr {
        trailing_const: "0",
    },
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "LocationURL",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "locationURL",
        implicit_default: Some(""),
        list_mode: EdtListMode::None,
    }),
    si: None,
}];

const PRODUCED_TYPES: &[ProducedTypeSpec] = &[ProducedTypeSpec {
    category: "Manager",
    designer_type_prefix: "WSReferenceManager",
    edt_tag: "managerType",
}];

pub const WS_REFERENCE: ClassSchema = ClassSchema {
    class: MdClass::WSReference,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("WSReference.WSDefinitions"),
            property_id: Some("c33c1fd7-071a-442d-af52-f4bb13eff423"),
            edt_tag: "wsDefinitions",
            xml_tag: None,
        },
        TransientField {
            id: FieldId("WSReference.SuppressObject"),
            property_id: Some("53e82891-5a3e-4346-8f8c-e2040b5dec90"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

const REV_2_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Field(F_LOCATION_URL),
    SlotAccounting::Header,
    SlotAccounting::GeneratedTypeId("Manager"),
    SlotAccounting::GeneratedValueId("Manager"),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::WSReference,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: RECORD_REVISION_TAG,
        arity: 5,
        slots: REV_2_SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
