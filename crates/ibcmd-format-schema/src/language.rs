//! Declarative schema for `Language` metadata objects.
//!
//! Designer stores each language in `Languages/<Name>.xml` (`<Language uuid="...">`),
//! while EDT embeds languages as repeated `<languages uuid="...">` children inside
//! `Configuration/Configuration.mdo`.

use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec, ObjectKind,
    ProfileDelta, ProfileId, RevisionSpec, SlotAccounting, ValueKind, XmlBinding, XmlEmptyStyle,
};

pub const F_NAME: FieldId = FieldId("Name");
pub const F_SYNONYM: FieldId = FieldId("Synonym");
pub const F_COMMENT: FieldId = FieldId("Comment");
pub const F_LANGUAGE_CODE: FieldId = FieldId("LanguageCode");

const SLOTS_V1: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_LANGUAGE_CODE),
];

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
    FieldSpec {
        id: F_LANGUAGE_CODE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(2),
        xml: XmlBinding {
            tag: "LanguageCode",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "languageCode",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Language,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "1",
        arity: 3,
        slots: SLOTS_V1,
    },
    fields: FIELDS,
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

/// `Language` wire layout is identical across `8.3.27`, `8.5.1`, and `8.5.4`.
pub const DELTAS: &[ProfileDelta] = &[];
