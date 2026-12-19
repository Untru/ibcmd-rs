//! Declarative format schema for `ScheduledJob` (`ScheduledJob extends MdObject`).
//!
//! Native brace row:
//! `{1, {2, <md_header>, "<Key>", "<Description>", <Use>, <Predefined>, <module_uuid>, "<method>", <RestartCountOnFailure>, <RestartIntervalOnFailure>}, 0}`.

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec, ObjectKind,
    ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting, ValueKind, XmlBinding,
    XmlEmptyStyle,
};

pub const KIND: &str = "ScheduledJob";
pub const CLASS_ID: &str = "11bdaf85-d5ad-4d91-bb24-aa0eee139052";

pub const F_METHOD_NAME: FieldId = FieldId("ScheduledJob.MethodName");
pub const F_DESCRIPTION: FieldId = FieldId("ScheduledJob.Description");
pub const F_KEY: FieldId = FieldId("ScheduledJob.Key");
pub const F_USE: FieldId = FieldId("ScheduledJob.Use");
pub const F_PREDEFINED: FieldId = FieldId("ScheduledJob.Predefined");
pub const F_RESTART_COUNT_ON_FAILURE: FieldId = FieldId("ScheduledJob.RestartCountOnFailure");
pub const F_RESTART_INTERVAL_ON_FAILURE: FieldId = FieldId("ScheduledJob.RestartIntervalOnFailure");

const OWN_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_METHOD_NAME,
        property_id: Some("84fe0d1a-994d-45ba-9285-cf45eb673132"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Handler,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "MethodName",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "methodName",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DESCRIPTION,
        property_id: Some("e37fc39f-6a18-4f1e-a3cc-8fb26fb80bd0"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Description",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "description",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_KEY,
        property_id: Some("5397f83c-1502-4b85-8737-0c4824fb8884"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Key",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "key",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_USE,
        property_id: Some("84add6a6-0384-4af6-8094-f5ec355d5cee"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Use",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "use",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_PREDEFINED,
        property_id: Some("07ea7a90-663a-48cc-a132-b2cd62dec212"),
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
        id: F_RESTART_COUNT_ON_FAILURE,
        property_id: Some("b33f19f8-5fe5-4559-89c6-31a873a3fd38"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Int,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "RestartCountOnFailure",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("0"),
        },
        edt: Some(EdtBinding {
            tag: "restartCountOnFailure",
            implicit_default: Some("0"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_RESTART_INTERVAL_ON_FAILURE,
        property_id: Some("dba7697a-4f98-4bf6-a8d6-c985a9004004"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Int,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "RestartIntervalOnFailure",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("0"),
        },
        edt: Some(EdtBinding {
            tag: "restartIntervalOnFailure",
            implicit_default: Some("0"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

pub const SCHEDULED_JOB: ClassSchema = ClassSchema {
    class: MdClass::ScheduledJob,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("ScheduledJob.Schedule"),
            property_id: Some("ae7c9d76-384b-4ad8-ae2e-9335eac74f26"),
            edt_tag: "schedule",
            xml_tag: None,
        },
        TransientField {
            id: FieldId("ScheduledJob.SuppressObject"),
            property_id: Some("ccfe19b6-416f-486f-89c5-4eca58de591e"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

const SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_KEY),
    SlotAccounting::Field(F_DESCRIPTION),
    SlotAccounting::Field(F_USE),
    SlotAccounting::Field(F_PREDEFINED),
    SlotAccounting::HandlerModule(F_METHOD_NAME),
    SlotAccounting::HandlerMethod(F_METHOD_NAME),
    SlotAccounting::Field(F_RESTART_COUNT_ON_FAILURE),
    SlotAccounting::Field(F_RESTART_INTERVAL_ON_FAILURE),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::ScheduledJob,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "2",
        arity: 10,
        slots: SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
