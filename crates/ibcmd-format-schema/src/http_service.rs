//! Declarative schema and class model for `HTTPService` and its nested
//! `URLTemplate` → `Method` children.
//!
//! EDT class hierarchy (`MdClass.xcore`):
//! - `HTTPService extends MdObject` (owns `URLTemplate` collection `ec6896c2-...`)
//! - `URLTemplate extends MdObject` (owns `Method` collection `21c96ea8-...`)
//! - `Method extends MdObject`

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::web_service::SESSION_REUSE_MODE_VALUES;
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, EnumEntry, FieldId, FieldSpec,
    InlineChildCollectionSpec, ObjectKind, ProfileDelta, ProfileId, RevisionSpec, SchemaRevision,
    SlotAccounting, ValueKind, ValueMap, XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "HTTPService";
pub const SOURCE_FOLDER: &str = "HTTPServices";
pub const URL_TEMPLATE_KIND: &str = "URLTemplate";
pub const METHOD_KIND: &str = "Method";

pub const RECORD_REVISION_TAG: &str = "2";
pub const URL_TEMPLATE_REVISION_TAG: &str = "0";
pub const METHOD_REVISION_TAG: &str = "0";

/// `@MdClass(^id = "ec6896c2-9b28-42d8-9140-48491146b8ea")`.
pub const HTTP_URL_TEMPLATES_COLLECTION_ID: &str = "ec6896c2-9b28-42d8-9140-48491146b8ea";
/// `@MdClass(^id = "21c96ea8-c8fc-424a-a0b4-e1ffb2fa1a73")`.
pub const HTTP_METHODS_COLLECTION_ID: &str = "21c96ea8-c8fc-424a-a0b4-e1ffb2fa1a73";

/// `HTTPMethod` (`HTTPService.URLTemplate.Method`).
pub const HTTP_METHOD_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("CONNECT"),
        edt: Some("CONNECT"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("COPY"),
        edt: Some("COPY"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("DELETE"),
        edt: Some("DELETE"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("GET"),
        edt: Some("GET"),
    },
    EnumEntry {
        brace: "4",
        xml: Some("HEAD"),
        edt: Some("HEAD"),
    },
    EnumEntry {
        brace: "5",
        xml: Some("LOCK"),
        edt: Some("LOCK"),
    },
    EnumEntry {
        brace: "6",
        xml: Some("MERGE"),
        edt: Some("MERGE"),
    },
    EnumEntry {
        brace: "7",
        xml: Some("MKCOL"),
        edt: Some("MKCOL"),
    },
    EnumEntry {
        brace: "8",
        xml: Some("MOVE"),
        edt: Some("MOVE"),
    },
    EnumEntry {
        brace: "9",
        xml: Some("OPTIONS"),
        edt: Some("OPTIONS"),
    },
    EnumEntry {
        brace: "10",
        xml: Some("PATCH"),
        edt: Some("PATCH"),
    },
    EnumEntry {
        brace: "11",
        xml: Some("POST"),
        edt: Some("POST"),
    },
    EnumEntry {
        brace: "12",
        xml: Some("PROPFIND"),
        edt: Some("PROPFIND"),
    },
    EnumEntry {
        brace: "13",
        xml: Some("PROPPATCH"),
        edt: Some("PROPPATCH"),
    },
    EnumEntry {
        brace: "14",
        xml: Some("PUT"),
        edt: Some("PUT"),
    },
    EnumEntry {
        brace: "15",
        xml: Some("TRACE"),
        edt: Some("TRACE"),
    },
    EnumEntry {
        brace: "16",
        xml: Some("UNLOCK"),
        edt: Some("UNLOCK"),
    },
    EnumEntry {
        brace: "1000",
        xml: Some("Any"),
        edt: Some("Any"),
    },
]);

// ---------------------------------------------------------------------------
// HTTPService
// ---------------------------------------------------------------------------

pub const F_ROOT_URL: FieldId = FieldId("HTTPService.RootURL");
pub const F_REUSE_SESSIONS: FieldId = FieldId("HTTPService.ReuseSessions");
pub const F_SESSION_MAX_AGE: FieldId = FieldId("HTTPService.SessionMaxAge");

const OWN_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_ROOT_URL,
        property_id: Some("4ffaf6d7-3efc-4211-aa30-f0a301ce1032"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "RootURL",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "rootURL",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_REUSE_SESSIONS,
        property_id: Some("e1d1cc9f-5e20-4065-9205-c502efb5f8ec"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&SESSION_REUSE_MODE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "ReuseSessions",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("DontUse"),
        },
        edt: Some(EdtBinding {
            tag: "reuseSessions",
            implicit_default: Some("DontUse"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_SESSION_MAX_AGE,
        property_id: Some("d58dbde9-0ae8-406f-a288-13c7a5670dd6"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::UInt,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "SessionMaxAge",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("20"),
        },
        edt: Some(EdtBinding {
            tag: "sessionMaxAge",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

const HTTP_SERVICE_CHILDREN: &[InlineChildCollectionSpec] = &[InlineChildCollectionSpec {
    kind: ObjectKind::URLTemplate,
    collection_class: HTTP_URL_TEMPLATES_COLLECTION_ID,
    xml_tag: URL_TEMPLATE_KIND,
    edt_tag: "urlTemplates",
}];

pub const HTTP_SERVICE: ClassSchema = ClassSchema {
    class: MdClass::HTTPService,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("HTTPService.Module"),
            property_id: Some("d5963243-262e-4398-b4d7-fb16d06484f6"),
            edt_tag: "module",
            xml_tag: Some("Module"),
        },
        TransientField {
            id: FieldId("HTTPService.SuppressObject"),
            property_id: Some("eb11a897-26fd-468b-80b6-73719eb70ff4"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: &[],
    inline_children: HTTP_SERVICE_CHILDREN,
    xml_order: None,
    edt_order: None,
};

const REV_2_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Field(F_ROOT_URL),
    SlotAccounting::Header,
    SlotAccounting::Field(F_REUSE_SESSIONS),
    SlotAccounting::Field(F_SESSION_MAX_AGE),
];

const REV_2_SPEC: RevisionSpec = RevisionSpec {
    revision_tag: RECORD_REVISION_TAG,
    arity: 5,
    slots: REV_2_SLOTS,
};

/// Historical revision `1` (3 slots): omits `ReuseSessions` and
/// `SessionMaxAge`, which project to their declarative defaults.
const REV_1_SLOTS: &[SlotAccounting] = REV_2_SLOTS.split_at(3).0;

const REV_1_SPEC: RevisionSpec = RevisionSpec {
    revision_tag: "1",
    arity: 3,
    slots: REV_1_SLOTS,
};

/// Declarative owner revisions: current 2 (5 slots) and historical 1
/// (3 slots, the layout prefix without the session properties).
pub const OWNER_REVISIONS: &[RevisionSpec] = &[REV_2_SPEC, REV_1_SPEC];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::HTTPService,
    base_profile: ProfileId::V8_3_27,
    revision: REV_2_SPEC,
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub fn record_revision(tag: &str, arity: usize) -> Option<&'static RevisionSpec> {
    OWNER_REVISIONS
        .iter()
        .find(|spec| spec.revision_tag == tag && spec.arity == arity)
}

pub const DELTAS: &[ProfileDelta] = &[];

// ---------------------------------------------------------------------------
// URLTemplate (`HTTPService.URLTemplate`)
// ---------------------------------------------------------------------------

pub const F_TEMPLATE: FieldId = FieldId("URLTemplate.Template");

const URL_TEMPLATE_OWN_FIELDS: &[FieldSpec] = &[FieldSpec {
    id: F_TEMPLATE,
    property_id: Some("f6d1e9d1-96c6-400e-8d19-1f291c7c0d2f"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::Str,
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "Template",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "template",
        implicit_default: None,
        list_mode: EdtListMode::None,
    }),
    si: None,
}];

const URL_TEMPLATE_CHILDREN: &[InlineChildCollectionSpec] = &[InlineChildCollectionSpec {
    kind: ObjectKind::HTTPServiceMethod,
    collection_class: HTTP_METHODS_COLLECTION_ID,
    xml_tag: METHOD_KIND,
    edt_tag: "methods",
}];

pub const URL_TEMPLATE: ClassSchema = ClassSchema {
    class: MdClass::URLTemplate,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: URL_TEMPLATE_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: URL_TEMPLATE_CHILDREN,
    xml_order: None,
    edt_order: None,
};

const URL_TEMPLATE_REV_0_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Field(F_TEMPLATE),
    SlotAccounting::Header,
];

pub const URL_TEMPLATE_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::URLTemplate,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: URL_TEMPLATE_REVISION_TAG,
        arity: 3,
        slots: URL_TEMPLATE_REV_0_SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const URL_TEMPLATE_DELTAS: &[ProfileDelta] = &[];

// ---------------------------------------------------------------------------
// Method (`HTTPService.URLTemplate.Method`)
// ---------------------------------------------------------------------------

pub const F_HTTP_METHOD: FieldId = FieldId("Method.HTTPMethod");
pub const F_HANDLER: FieldId = FieldId("Method.Handler");

const METHOD_OWN_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_HTTP_METHOD,
        property_id: Some("45489a64-d58a-4697-b850-8ad18b9bf83a"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&HTTP_METHOD_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "HTTPMethod",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("GET"),
        },
        edt: Some(EdtBinding {
            tag: "httpMethod",
            implicit_default: Some("GET"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_HANDLER,
        property_id: Some("550dafce-92ea-4a3f-9cf9-2382a8c5fc55"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Str,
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
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

pub const METHOD: ClassSchema = ClassSchema {
    class: MdClass::HTTPServiceMethod,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: METHOD_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

const METHOD_REV_0_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Field(F_HANDLER),
    SlotAccounting::Field(F_HTTP_METHOD),
    SlotAccounting::Header,
];

pub const METHOD_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::HTTPServiceMethod,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: METHOD_REVISION_TAG,
        arity: 4,
        slots: METHOD_REV_0_SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const METHOD_DELTAS: &[ProfileDelta] = &[];
