//! Declarative schema and class model for `CommonPicture` metadata objects.
//!
//! EDT class hierarchy (`MdClass.xcore`): `CommonPicture extends MdObject, PictureDef`.
//! The descriptor carries header fields plus `AvailabilityForChoice` and
//! `AvailabilityForAppearance`; the image payload lives separately in `<uuid>.0`
//! / `Ext/Picture.*`.
//!
//! Stored descriptor revisions:
//! - rev `3` (historical, decode-only): `{1,{3,<header>},0}` — omits the two
//!   availability flags, which default to `false` via `decode_tuple_with_revision`.
//! - rev `4` (canonical): `{1,{4,<header>,<choice>,<appearance>},0}`.

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec, ObjectKind,
    ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting, ValueKind, XmlBinding,
    XmlEmptyStyle,
};

pub const KIND: &str = "CommonPicture";
pub const SOURCE_FOLDER: &str = "CommonPictures";

/// Canonical revision tag of the `CommonPicture` descriptor record body.
pub const RECORD_REVISION_TAG: &str = "4";

pub const F_AVAILABILITY_FOR_CHOICE: FieldId = FieldId("CommonPicture.AvailabilityForChoice");
pub const F_AVAILABILITY_FOR_APPEARANCE: FieldId =
    FieldId("CommonPicture.AvailabilityForAppearance");
pub const F_PICTURE: FieldId = FieldId("CommonPicture.picture");
pub const F_SUPPRESS_OBJECT: FieldId = FieldId("CommonPicture.suppressObject");

const fn bool_field(
    id: FieldId,
    property_id: &'static str,
    xml_tag: &'static str,
    edt_tag: &'static str,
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
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: edt_tag,
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    }
}

const AVAILABILITY_FOR_CHOICE_FIELD: FieldSpec = bool_field(
    F_AVAILABILITY_FOR_CHOICE,
    "475defa1-3251-4561-b313-24639a93ed63",
    "AvailabilityForChoice",
    "availabilityForChoice",
);

const AVAILABILITY_FOR_APPEARANCE_FIELD: FieldSpec = bool_field(
    F_AVAILABILITY_FOR_APPEARANCE,
    "02f3f4dd-36ab-4fd0-a714-1f48d478e678",
    "AvailabilityForAppearance",
    "availabilityForAppearance",
);

const OWN_FIELDS: &[FieldSpec] = &[
    AVAILABILITY_FOR_CHOICE_FIELD,
    AVAILABILITY_FOR_APPEARANCE_FIELD,
];

/// Class descriptor: `CommonPicture extends MdObject`.
pub const COMMON_PICTURE: ClassSchema = ClassSchema {
    class: MdClass::CommonPicture,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[
        TransientField {
            id: F_PICTURE,
            property_id: Some("02f3f4dd-36ab-4fd0-a714-1f48d478e678"),
            edt_tag: "picture",
            xml_tag: Some("Picture"),
        },
        TransientField {
            id: F_SUPPRESS_OBJECT,
            property_id: Some("d25915ea-d47b-46e8-b1e7-a505cbed2195"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

/// Historical rev `3` payload `{3,<header>}` (decode-only; omits the two flags).
const REV_3_SLOTS: &[SlotAccounting] = &[SlotAccounting::RevisionTag, SlotAccounting::Header];

/// Canonical rev `4` payload `{4,<header>,<AvailabilityForChoice>,<AvailabilityForAppearance>}`.
const REV_4_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_AVAILABILITY_FOR_CHOICE),
    SlotAccounting::Field(F_AVAILABILITY_FOR_APPEARANCE),
];

pub const REV_3_SPEC: RevisionSpec = RevisionSpec {
    revision_tag: "3",
    arity: 2,
    slots: REV_3_SLOTS,
};

pub const REV_4_SPEC: RevisionSpec = RevisionSpec {
    revision_tag: RECORD_REVISION_TAG,
    arity: 4,
    slots: REV_4_SLOTS,
};

/// All supported `CommonPicture` record revisions (historical rev `3` and canonical rev `4`).
pub const RECORD_REVISIONS: &[RevisionSpec] = &[REV_3_SPEC, REV_4_SPEC];

/// Looks up a `CommonPicture` record revision by its wire tag.
pub fn record_revision(tag: &str) -> Option<&'static RevisionSpec> {
    RECORD_REVISIONS
        .iter()
        .find(|spec| spec.revision_tag == tag)
}

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::CommonPicture,
    base_profile: ProfileId::V8_3_27,
    revision: REV_4_SPEC,
    // Fields come from the EDT class hierarchy in `ResolvedSchema::resolve`.
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_picture_class_declares_rev3_and_rev4_revisions() {
        assert_eq!(COMMON_PICTURE.parents, &[MdClass::MdObject]);
        assert_eq!(COMMON_PICTURE.fields.len(), 2);
        assert!(BASE.fields.is_empty());
        assert_eq!(record_revision("3"), Some(&REV_3_SPEC));
        assert_eq!(record_revision("4"), Some(&REV_4_SPEC));
        assert_eq!(record_revision("5"), None);
        let resolved =
            crate::ResolvedSchema::resolve(ObjectKind::CommonPicture, ProfileId::V8_3_27);
        assert_eq!(resolved.fields.len(), 5 + OWN_FIELDS.len());
        assert_eq!(
            resolved
                .field_by_property_id("475defa1-3251-4561-b313-24639a93ed63")
                .map(|f| f.id),
            Some(F_AVAILABILITY_FOR_CHOICE)
        );
        assert_eq!(
            resolved
                .field_by_property_id("02f3f4dd-36ab-4fd0-a714-1f48d478e678")
                .map(|f| f.id),
            Some(F_AVAILABILITY_FOR_APPEARANCE)
        );
    }
}
