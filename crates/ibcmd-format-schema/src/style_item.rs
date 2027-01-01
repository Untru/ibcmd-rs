//! Declarative schema and class model for `StyleItem` metadata objects.
//!
//! EDT class hierarchy (`MdClass.xcore`): `StyleItem extends MdObject`.
//! Stored descriptor row: `{1,{3,<Type>,<Value>,<header>},0}`, where `<header>`
//! accepts V0–V3 on read and emits canonical V3 on write, and `<Value>` wraps
//! a typed color (`{3,...}` on 8.3.27, `{4,...}` including `pal:` on 8.5.1+),
//! font (`{7,...}` on 8.3.27, `{8,...}` on 8.5.1+), or border (`{3,...}`).

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, EnumEntry, FieldId, FieldSpec,
    ObjectKind, ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting, ValueKind,
    ValueMap, XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "StyleItem";
pub const SOURCE_FOLDER: &str = "StyleItems";

/// Revision tag of the `StyleItem` descriptor record body.
pub const RECORD_REVISION_TAG: &str = "3";

/// Typed payload class UUIDs inside `StyleItem.Value` (`{"#",<uuid>,...}`).
pub const COLOR_TYPE_UUID: &str = "9cd510c7-abfc-11d4-9434-004095e12fc7";
pub const FONT_TYPE_UUID: &str = "9cd510c8-abfc-11d4-9434-004095e12fc7";
pub const BORDER_TYPE_UUID: &str = "4d10ca00-111a-4d43-9c96-92cd773716de";

/// Packed WindowsFont, StyleItem and AutoFont rows carry six optional
/// members and a scale bit. The marker and scale slots are unconditional.
pub const FONT_SCALE_MASK: i64 = 1 << 9;
pub const PACKED_FONT_MASK: i64 = 0x3f | FONT_SCALE_MASK;
pub const FONT_LINE_HEIGHT_MASK: i64 = 1 << 8;

/// Revision seven may use a zero mask only with the full absolute-font
/// layout, including the face, unit and scale. Writers still emit 575.
pub fn matches_zero_mask_absolute_font<'a>(
    fields: impl ExactSizeIterator<Item = Option<&'a str>>,
) -> bool {
    matches_absolute_font_layout(fields, "7", "0", 19)
}

/// Revision eight adds bit 256 to mask 575 for explicit `lineHeight="0"`.
/// Only zero after scale is evidenced. Native XML omits the attribute.
pub fn matches_extended_absolute_font<'a>(
    fields: impl ExactSizeIterator<Item = Option<&'a str>>,
) -> bool {
    matches_absolute_font_layout(fields, "8", "831", 20)
}

fn matches_absolute_font_layout<'a>(
    fields: impl ExactSizeIterator<Item = Option<&'a str>>,
    revision: &str,
    mask: &str,
    arity: usize,
) -> bool {
    fields.len() == arity
        && fields.enumerate().all(|(index, atom)| match index {
            0 => atom == Some(revision),
            2 => atom == Some(mask),
            1 | 4..=6 | 11..=15 | 19 => atom == Some("0"),
            17 => atom == Some("1"),
            // Height, weight, flags, face and scale have typed readers.
            3 | 7..=10 | 16 | 18 => true,
            _ => false,
        })
}

/// Default appearance UUID carried by border tuples.
pub const DEFAULT_APPEARANCE_UUID: &str = "48312c09-257f-4b29-b280-284dd89efc1e";

pub const F_TYPE: FieldId = FieldId("StyleItem.Type");
pub const F_VALUE: FieldId = FieldId("StyleItem.Value");
pub const F_APPEARANCE_ITEM: FieldId = FieldId("StyleItem.appearanceItem");
pub const F_SUPPRESS_OBJECT: FieldId = FieldId("StyleItem.suppressObject");

/// `StyleElementType` enumeration from `MdClass.xcore`.
pub const STYLE_ELEMENT_TYPE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Color"),
        edt: Some("Color"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Font"),
        edt: Some("Font"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("Border"),
        edt: Some("Border"),
    },
]);

const TYPE_FIELD: FieldSpec = FieldSpec {
    id: F_TYPE,
    property_id: Some("1ab4ba03-e4e6-4bf0-93e9-fcc28cc67567"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::Enum(&STYLE_ELEMENT_TYPE_VALUES),
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "Type",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: Some("Color"),
    },
    edt: Some(EdtBinding {
        tag: "type",
        implicit_default: Some("Color"),
        list_mode: EdtListMode::None,
    }),
    si: None,
};

const VALUE_FIELD: FieldSpec = FieldSpec {
    id: F_VALUE,
    property_id: Some("36e0f718-e0ba-4369-af8b-aff9a4ad7a35"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::StyleValue,
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "Value",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "value",
        implicit_default: None,
        list_mode: EdtListMode::None,
    }),
    si: None,
};

const OWN_FIELDS: &[FieldSpec] = &[TYPE_FIELD, VALUE_FIELD];

/// Class descriptor: `StyleItem extends MdObject`.
pub const STYLE_ITEM: ClassSchema = ClassSchema {
    class: MdClass::StyleItem,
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

/// Inner payload `{3,<Type>,<Value>,<header>}`.
const REV_3_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Field(F_TYPE),
    SlotAccounting::Field(F_VALUE),
    SlotAccounting::Header,
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::StyleItem,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: RECORD_REVISION_TAG,
        arity: 4,
        slots: REV_3_SLOTS,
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
    fn style_item_class_has_single_field_source_and_uuids() {
        assert_eq!(STYLE_ITEM.parents, &[MdClass::MdObject]);
        assert_eq!(STYLE_ITEM.fields.len(), 2);
        assert!(BASE.fields.is_empty());
        let resolved = crate::ResolvedSchema::resolve(ObjectKind::StyleItem, ProfileId::V8_5_1);
        assert_eq!(resolved.fields.len(), 5 + OWN_FIELDS.len());
        assert_eq!(
            resolved
                .field_by_property_id("1ab4ba03-e4e6-4bf0-93e9-fcc28cc67567")
                .map(|f| f.id),
            Some(F_TYPE)
        );
        assert_eq!(
            resolved
                .field_by_property_id("36e0f718-e0ba-4369-af8b-aff9a4ad7a35")
                .map(|f| f.id),
            Some(F_VALUE)
        );
    }
}
