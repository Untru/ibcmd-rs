//! Declarative schema and class model for `CommandGroup` metadata objects.
//!
//! EDT class hierarchy (`MdClass.xcore`): `CommandGroup extends MdObject,
//! mcore.CommandGroup`. The header fields are inherited from `MdObject`; the
//! class declares only its four own properties. Designer XML 2.20/2.21 and EDT
//! `.mdo` projections use the same `FieldSpec` table.
//!
//! The stored record is `{1,{3,<picture>,<category>,<representation>,
//! <tooltip>,{0},<header>},0}`. The nested picture uses the shared versioned
//! codec (`ibcmd_format_schema::picture`, revisions `3`/`4`).

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, EnumEntry, FieldId, FieldSpec,
    ObjectKind, ProfileDelta, ProfileId, RevisionSpec, SlotAccounting, ValueKind, ValueMap,
    XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "CommandGroup";
pub const SOURCE_FOLDER: &str = "CommandGroups";

/// Revision tag of the `CommandGroup` owner record.
pub const RECORD_REVISION_TAG: &str = "3";

/// Uncontrolled property defaults the adopted-object encoder writes when the
/// source XML omitted them.
pub const ADOPTED_DEFAULT_PROPERTIES: &[(&str, &str)] =
    &[("Representation", "Auto"), ("Category", "NavigationPanel")];

/// `ButtonRepresentation`, shared with `BasicCommand`.
pub use crate::common_command::REPRESENTATION_VALUES;

/// `CommandGroupCategory`. The brace code is the measured bitmask, not the
/// logical EDT enumeration ordinal.
pub const COMMAND_GROUP_CATEGORY_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "1",
        xml: Some("NavigationPanel"),
        edt: Some("NavigationPanel"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("FormNavigationPanel"),
        edt: Some("FormNavigationPanel"),
    },
    EnumEntry {
        brace: "4",
        xml: Some("ActionsPanel"),
        edt: Some("ActionsPanel"),
    },
    EnumEntry {
        brace: "8",
        xml: Some("FormCommandBar"),
        edt: Some("FormCommandBar"),
    },
]);

pub const F_REPRESENTATION: FieldId = FieldId("CommandGroup.Representation");
pub const F_TOOLTIP: FieldId = FieldId("CommandGroup.ToolTip");
pub const F_PICTURE: FieldId = FieldId("CommandGroup.Picture");
pub const F_CATEGORY: FieldId = FieldId("CommandGroup.Category");

const REPRESENTATION_FIELD: FieldSpec = FieldSpec {
    id: F_REPRESENTATION,
    property_id: Some("a5085b15-9218-4da8-b2e1-3c5d357b9f82"),
    since: crate::SchemaRevision::V3,
    value_kind: ValueKind::Enum(&REPRESENTATION_VALUES),
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "Representation",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: Some("Text"),
    },
    edt: Some(EdtBinding {
        tag: "representation",
        implicit_default: Some("Text"),
        list_mode: EdtListMode::None,
    }),
    si: Some(crate::SiProjection::Representation),
};

const TOOLTIP_FIELD: FieldSpec = FieldSpec {
    id: F_TOOLTIP,
    property_id: Some("4c3288f7-2704-4f31-9bf3-4b8e8e080682"),
    since: crate::SchemaRevision::V3,
    value_kind: ValueKind::Localized,
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "ToolTip",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "toolTip",
        implicit_default: None,
        list_mode: EdtListMode::None,
    }),
    si: Some(crate::SiProjection::ToolTip),
};

const PICTURE_FIELD: FieldSpec = FieldSpec {
    id: F_PICTURE,
    property_id: Some("58e51e5d-aee0-41ea-89c0-b0962a74d237"),
    since: crate::SchemaRevision::V3,
    value_kind: ValueKind::Picture,
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "Picture",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "picture",
        implicit_default: None,
        list_mode: EdtListMode::None,
    }),
    si: Some(crate::SiProjection::Picture),
};

const CATEGORY_FIELD: FieldSpec = FieldSpec {
    id: F_CATEGORY,
    property_id: Some("a6284a90-aa5c-4d44-80e6-b7d30b01ae78"),
    since: crate::SchemaRevision::V3,
    value_kind: ValueKind::Enum(&COMMAND_GROUP_CATEGORY_VALUES),
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "Category",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "category",
        implicit_default: Some("NavigationPanel"),
        list_mode: EdtListMode::None,
    }),
    si: Some(crate::SiProjection::Category),
};

/// Own persisted fields in Designer XML / EDT emission order; header fields
/// are inherited from `MdObject`.
const OWN_FIELDS: &[FieldSpec] = &[
    REPRESENTATION_FIELD,
    TOOLTIP_FIELD,
    PICTURE_FIELD,
    CATEGORY_FIELD,
];

/// Class descriptor: `CommandGroup extends MdObject`.
pub const COMMAND_GROUP: ClassSchema = ClassSchema {
    class: MdClass::CommandGroup,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[TransientField {
        id: FieldId("CommandGroup.SuppressObject"),
        property_id: Some("6d594db8-9d53-418f-88ba-606d022becab"),
        edt_tag: "suppressObject",
        xml_tag: None,
    }],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

/// Inner payload `{3,<picture>,<category>,<representation>,<tooltip>,{0},<header>}`.
const REV_3_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Field(F_PICTURE),
    SlotAccounting::Field(F_CATEGORY),
    SlotAccounting::Field(F_REPRESENTATION),
    SlotAccounting::Field(F_TOOLTIP),
    SlotAccounting::ConstDefault("{0}"),
    SlotAccounting::Header,
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::CommandGroup,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: RECORD_REVISION_TAG,
        arity: 7,
        slots: REV_3_SLOTS,
    },
    // Fields come from the EDT class hierarchy in `ResolvedSchema::resolve`.
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];

/// Native command group identities are reserved even in a closed configuration.
pub fn is_native_command_group_identity(id: &str) -> bool {
    crate::form_commands::COMMON_COMMAND_GROUPS
        .iter()
        .any(|(uuid, _)| *uuid == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ResolvedSchema;

    #[test]
    fn command_group_class_has_single_field_source_and_xml_order() {
        assert_eq!(COMMAND_GROUP.parents, &[MdClass::MdObject]);
        assert_eq!(COMMAND_GROUP.fields.len(), 4);
        assert!(BASE.fields.is_empty());
        let resolved = ResolvedSchema::resolve(ObjectKind::CommandGroup, ProfileId::V8_3_27);
        assert_eq!(resolved.fields.len(), 5 + OWN_FIELDS.len());
        let xml_order: Vec<&str> = resolved
            .xml_fields_in_order()
            .into_iter()
            .map(|field| field.xml.tag)
            .collect();
        assert_eq!(
            xml_order,
            vec![
                "ObjectBelonging",
                "Name",
                "Synonym",
                "Comment",
                "ExtendedConfigurationObject",
                "Representation",
                "ToolTip",
                "Picture",
                "Category",
            ]
        );
        assert_eq!(
            resolved.revision.slots,
            &[
                SlotAccounting::RevisionTag,
                SlotAccounting::Field(F_PICTURE),
                SlotAccounting::Field(F_CATEGORY),
                SlotAccounting::Field(F_REPRESENTATION),
                SlotAccounting::Field(F_TOOLTIP),
                SlotAccounting::ConstDefault("{0}"),
                SlotAccounting::Header,
            ]
        );
    }

    #[test]
    fn category_wire_values_are_the_measured_bitmask() {
        assert_eq!(
            COMMAND_GROUP_CATEGORY_VALUES
                .from_xml(Some("NavigationPanel"))
                .unwrap()
                .brace,
            "1"
        );
        assert_eq!(
            COMMAND_GROUP_CATEGORY_VALUES
                .from_xml(Some("FormNavigationPanel"))
                .unwrap()
                .brace,
            "2"
        );
        assert_eq!(
            COMMAND_GROUP_CATEGORY_VALUES
                .from_xml(Some("ActionsPanel"))
                .unwrap()
                .brace,
            "4"
        );
        assert_eq!(
            COMMAND_GROUP_CATEGORY_VALUES
                .from_xml(Some("FormCommandBar"))
                .unwrap()
                .brace,
            "8"
        );
    }
}
