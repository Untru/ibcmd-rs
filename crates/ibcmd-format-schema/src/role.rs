//! Declarative schema for `ObjectKind::Role` across Brace, Designer XML, and EDT `.mdo`.

use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec, ObjectKind,
    ProfileDelta, ProfileId, RevisionSpec, SlotAccounting, ValueKind, XmlBinding, XmlEmptyStyle,
};

pub const F_NAME: FieldId = FieldId("Role.Name");
pub const F_SYNONYM: FieldId = FieldId("Role.Synonym");
pub const F_COMMENT: FieldId = FieldId("Role.Comment");

const FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_NAME,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::HeaderName,
        xml: XmlBinding {
            tag: "Name",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "name",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_SYNONYM,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::HeaderSynonym,
        xml: XmlBinding {
            tag: "Synonym",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "synonym",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_COMMENT,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::HeaderComment,
        xml: XmlBinding {
            tag: "Comment",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "comment",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

/// Inner payload `{6, <header>, 1, 0, 0}` inside `{1, <payload>, 0}`.
const REV_6_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::ConstDefault("1"),
    SlotAccounting::ConstDefault("0"),
    SlotAccounting::ConstDefault("0"),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Role,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "6",
        arity: 5,
        slots: REV_6_SLOTS,
    },
    fields: FIELDS,
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
