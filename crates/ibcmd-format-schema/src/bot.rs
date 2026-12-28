//! Declarative schema and class model for `Bot` metadata objects.
//!
//! EDT class hierarchy (`MdClass.xcore`): `Bot extends MdObject`.
//! Stored brace row: `{1,{1,<header>,predefined,<picture>},0}`.

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec, ObjectKind,
    ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting, ValueKind, XmlBinding,
    XmlEmptyStyle,
};

pub const KIND: &str = "Bot";
pub const SOURCE_FOLDER: &str = "Bots";

pub const RECORD_REVISION_TAG: &str = "1";

/// Uncontrolled property defaults the adopted-object encoder writes when the
/// source XML omitted them (measured in 8.3.27.2214).
pub const ADOPTED_DEFAULT_PROPERTIES: &[(&str, &str)] = &[("Predefined", "true"), ("Picture", "")];

pub const F_PREDEFINED: FieldId = FieldId("Bot.Predefined");
pub const F_PICTURE: FieldId = FieldId("Bot.Picture");

const OWN_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_PREDEFINED,
        property_id: Some("9b7906a8-cb30-45b1-9fc7-426833c2f3ce"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Predefined",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "predefined",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_PICTURE,
        property_id: Some("58e51e5d-aee0-41ea-89c0-b0962a74d237"),
        since: SchemaRevision::V3,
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
        si: None,
    },
];

pub const BOT: ClassSchema = ClassSchema {
    class: MdClass::Bot,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("Bot.Module"),
            property_id: Some("d5963243-262e-4398-b4d7-fb16d06484f6"),
            edt_tag: "module",
            xml_tag: Some("Module"),
        },
        TransientField {
            id: FieldId("Bot.SuppressObject"),
            property_id: Some("aa12aafc-cb15-4421-b253-658d3fad5eca"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

const REV_1_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_PREDEFINED),
    SlotAccounting::Field(F_PICTURE),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Bot,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: RECORD_REVISION_TAG,
        arity: 4,
        slots: REV_1_SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
