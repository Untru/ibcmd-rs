//! Declarative schema and class model for `PaletteColor` metadata objects
//! (1C:Enterprise 8.5.1+ / Designer XML 2.21+).
//!
//! EDT class hierarchy (`MdClass.xcore`): `PaletteColor extends MdObject`.
//! Stored descriptor row: `{1,{0,<header>,<color>},0}` where `<color>` is
//! emitted in the 8.5.1 revision-4 color tuple `{4,<space>,{...},<kind>}`.

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec, ObjectKind,
    ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting, ValueKind, XmlBinding,
    XmlEmptyStyle,
};

pub const KIND: &str = "PaletteColor";
pub const SOURCE_FOLDER: &str = "PaletteColors";

/// Revision tag of the `PaletteColor` descriptor record body.
pub const RECORD_REVISION_TAG: &str = "0";

/// Uncontrolled property defaults the adopted-object encoder writes when the
/// source XML omitted them (measured in 8.5.4.2072: `{4,0,{0},0}` = `#000000`).
pub const ADOPTED_DEFAULT_PROPERTIES: &[(&str, &str)] = &[("Color", "#000000")];

pub const F_COLOR: FieldId = FieldId("PaletteColor.Color");
pub const F_APPEARANCE_ITEM: FieldId = FieldId("PaletteColor.appearanceItem");
pub const F_SUPPRESS_OBJECT: FieldId = FieldId("PaletteColor.suppressObject");

const COLOR_FIELD: FieldSpec = FieldSpec {
    id: F_COLOR,
    property_id: Some("5b5f30c1-e15a-4dc1-a417-396952425286"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::Color,
    min_profile: ProfileId::V8_5_1,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "Color",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "color",
        implicit_default: None,
        list_mode: EdtListMode::None,
    }),
    si: None,
};

const OWN_FIELDS: &[FieldSpec] = &[COLOR_FIELD];

/// Class descriptor: `PaletteColor extends MdObject` (since 8.5.1).
pub const PALETTE_COLOR: ClassSchema = ClassSchema {
    class: MdClass::PaletteColor,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[
        TransientField {
            id: F_APPEARANCE_ITEM,
            property_id: None,
            edt_tag: "appearanceItem",
            xml_tag: None,
        },
        TransientField {
            id: F_SUPPRESS_OBJECT,
            property_id: Some("d35bc40a-7611-43de-965d-31bb733d3070"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

/// Inner payload `{0,<header>,<color>}`.
const REV_0_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_COLOR),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::PaletteColor,
    base_profile: ProfileId::V8_5_1,
    revision: RevisionSpec {
        revision_tag: RECORD_REVISION_TAG,
        arity: 3,
        slots: REV_0_SLOTS,
    },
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
    fn palette_color_class_requires_v851_and_has_single_field_source() {
        assert_eq!(PALETTE_COLOR.parents, &[MdClass::MdObject]);
        assert_eq!(PALETTE_COLOR.fields.len(), 1);
        assert!(BASE.fields.is_empty());
        assert_eq!(BASE.base_profile, ProfileId::V8_5_1);
        let resolved = crate::ResolvedSchema::resolve(ObjectKind::PaletteColor, ProfileId::V8_5_1);
        assert_eq!(resolved.fields.len(), 5 + OWN_FIELDS.len());
        let color = resolved
            .field_by_property_id("5b5f30c1-e15a-4dc1-a417-396952425286")
            .expect("Color field");
        assert_eq!(color.id, F_COLOR);
        assert_eq!(color.min_profile, ProfileId::V8_5_1);
    }
}
