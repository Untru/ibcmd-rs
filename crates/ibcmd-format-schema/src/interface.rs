//! Declarative schema and class model for legacy `Interface` metadata objects.
//!
//! EDT class hierarchy (`MdClass.xcore`): `Interface extends MdObject`.
//! Stored descriptor row: `{1,{7,<switchable_code>,<header>,1},0}`, where the
//! wire flag is inverted (`0` = `true`, `1` = `false`).

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, EnumEntry, FieldId, FieldSpec,
    ObjectKind, ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting, ValueKind,
    ValueMap, XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "Interface";
pub const SOURCE_FOLDER: &str = "Interfaces";

/// Revision tag of the `Interface` descriptor record body.
pub const RECORD_REVISION_TAG: &str = "7";

/// Uncontrolled property defaults the adopted-object encoder writes when the
/// source XML omitted them (measured in 8.3.27.2214: wire flag `0` = `true`).
pub const ADOPTED_DEFAULT_PROPERTIES: &[(&str, &str)] = &[("Synonym", ""), ("Switchable", "true")];

pub fn is_adopted_belonging(value: Option<&str>) -> bool {
    value == Some("Adopted")
}

pub fn is_adopted_child_element(name: &str, empty_attrs_and_text: bool) -> bool {
    name == "Properties" || (name == "InternalInfo" && empty_attrs_and_text)
}

pub fn is_adopted_property_element(name: &str) -> bool {
    matches!(
        name,
        "ObjectBelonging"
            | "Name"
            | "Synonym"
            | "Comment"
            | "ExtendedConfigurationObject"
            | "ActionOnConfigurationObjectMissing"
            | "Switchable"
    )
}

pub const F_SWITCHABLE: FieldId = FieldId("Interface.Switchable");
pub const F_INTERFACE: FieldId = FieldId("Interface.interface");

/// Inverted boolean wire mapping (`0` = `true`, `1` = `false`).
pub const SWITCHABLE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("true"),
        edt: Some("true"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("false"),
        edt: Some("false"),
    },
]);

const SWITCHABLE_FIELD: FieldSpec = FieldSpec {
    id: F_SWITCHABLE,
    property_id: Some("294048e0-d1f1-11d5-a3c1-0050bae0a776"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::Enum(&SWITCHABLE_VALUES),
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "Switchable",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: Some("false"),
    },
    edt: Some(EdtBinding {
        tag: "switchable",
        implicit_default: Some("false"),
        list_mode: EdtListMode::None,
    }),
    si: None,
};

const OWN_FIELDS: &[FieldSpec] = &[SWITCHABLE_FIELD];

/// Class descriptor: `Interface extends MdObject`.
pub const INTERFACE: ClassSchema = ClassSchema {
    class: MdClass::Interface,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[TransientField {
        id: F_INTERFACE,
        property_id: Some("e14360bb-c165-49e7-a9bf-5d78c3c66a63"),
        edt_tag: "interface",
        xml_tag: None,
    }],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

/// Inner payload `{7,<Switchable>,<header>,1}`.
const REV_7_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Field(F_SWITCHABLE),
    SlotAccounting::Header,
    SlotAccounting::ConstDefault("1"),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Interface,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: RECORD_REVISION_TAG,
        arity: 4,
        slots: REV_7_SLOTS,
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
    fn interface_class_models_inverted_switchable_and_uuid() {
        assert_eq!(INTERFACE.parents, &[MdClass::MdObject]);
        assert_eq!(INTERFACE.fields.len(), 1);
        assert!(BASE.fields.is_empty());
        assert_eq!(SWITCHABLE_VALUES.from_brace("0").unwrap().xml, Some("true"));
        assert_eq!(
            SWITCHABLE_VALUES.from_brace("1").unwrap().xml,
            Some("false")
        );
        assert!(SWITCHABLE_VALUES.from_brace("2").is_none());
        let resolved = crate::ResolvedSchema::resolve(ObjectKind::Interface, ProfileId::V8_3_27);
        assert_eq!(resolved.fields.len(), 5 + OWN_FIELDS.len());
        assert_eq!(
            resolved
                .field_by_property_id("294048e0-d1f1-11d5-a3c1-0050bae0a776")
                .map(|f| f.id),
            Some(F_SWITCHABLE)
        );
    }
}
