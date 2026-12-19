//! Declarative format schema for `EventSubscription` (`EventSubscription extends MdObject`).
//!
//! Native brace row:
//! `{1, {1, <md_header>, <Source>, "<Event>_<Событие>", <handler_module>, "<method>"}, 0}`.

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec, ObjectKind,
    ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting, ValueKind, XmlBinding,
    XmlEmptyStyle,
};

pub const KIND: &str = "EventSubscription";
pub const CLASS_ID: &str = "4e828da6-0f44-4b5b-b1c0-a2b3cfe7bdcc";

/// Maps a native bilingual wire event name to its canonical English XML/EDT name.
pub fn xml_event_name(native: &str) -> &str {
    native
        .split_once('_')
        .map_or(native, |(english, _)| english)
}

pub const F_SOURCE: FieldId = FieldId("EventSubscription.Source");
pub const F_EVENT: FieldId = FieldId("EventSubscription.Event");
pub const F_HANDLER: FieldId = FieldId("EventSubscription.Handler");

const OWN_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_SOURCE,
        property_id: Some("41721fe8-6dcb-4585-9ec2-5577d430cf6b"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::TypeDescription,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Source",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "source",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_EVENT,
        property_id: Some("51207ec7-9107-453a-a578-18f72ab0ca73"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::EventName,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Event",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "event",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_HANDLER,
        property_id: Some("b80eafc1-8ceb-4613-9bf0-5a5ae1cf10d8"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Handler,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Handler",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "handler",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

pub const EVENT_SUBSCRIPTION: ClassSchema = ClassSchema {
    class: MdClass::EventSubscription,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[TransientField {
        id: FieldId("EventSubscription.SuppressObject"),
        property_id: Some("8176f4ed-8ac0-4c13-b020-881d0f921ed3"),
        edt_tag: "suppressObject",
        xml_tag: None,
    }],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

const SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_SOURCE),
    SlotAccounting::Field(F_EVENT),
    SlotAccounting::HandlerModule(F_HANDLER),
    SlotAccounting::HandlerMethod(F_HANDLER),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::EventSubscription,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "1",
        arity: 6,
        slots: SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
