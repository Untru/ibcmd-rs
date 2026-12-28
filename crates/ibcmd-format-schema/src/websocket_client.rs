//! Declarative schema and class model for `WebSocketClient` metadata objects.
//!
//! EDT class hierarchy (`MdClass.xcore`): `WebSocketClient extends MdObject`.
//! Stored brace row:
//! `{1,{0,<header>,predefined,"serverURL","user","password",{N,"k","v"...},useOSProxy,useOSAuthentication,timeout,autoConnect},0}`.

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec, ObjectKind,
    ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting, ValueKind, XmlBinding,
    XmlEmptyStyle,
};

pub const KIND: &str = "WebSocketClient";
pub const SOURCE_FOLDER: &str = "WebSocketClients";

pub const RECORD_REVISION_TAG: &str = "0";

/// Uncontrolled property defaults the adopted-object encoder writes when the
/// source XML omitted them (measured in 8.3.27.2214).
pub const ADOPTED_DEFAULT_PROPERTIES: &[(&str, &str)] = &[
    ("Predefined", "false"),
    ("AutoConnect", "false"),
    ("ServerURL", ""),
    ("User", ""),
    ("Password", ""),
    ("Headers", ""),
    ("UseOSProxy", "false"),
    ("UseOSAuthentication", "false"),
    ("Timeout", "30"),
];

pub const F_PREDEFINED: FieldId = FieldId("WebSocketClient.Predefined");
pub const F_AUTO_CONNECT: FieldId = FieldId("WebSocketClient.AutoConnect");
pub const F_SERVER_URL: FieldId = FieldId("WebSocketClient.ServerURL");
pub const F_USER: FieldId = FieldId("WebSocketClient.User");
pub const F_PASSWORD: FieldId = FieldId("WebSocketClient.Password");
pub const F_HEADERS: FieldId = FieldId("WebSocketClient.Headers");
pub const F_USE_OS_PROXY: FieldId = FieldId("WebSocketClient.UseOSProxy");
pub const F_USE_OS_AUTHENTICATION: FieldId = FieldId("WebSocketClient.UseOSAuthentication");
pub const F_TIMEOUT: FieldId = FieldId("WebSocketClient.Timeout");

const fn bool_field(
    id: FieldId,
    property_id: &'static str,
    xml_tag: &'static str,
    edt_tag: &'static str,
) -> FieldSpec {
    FieldSpec {
        id,
        property_id: Some(property_id),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: xml_tag,
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: edt_tag,
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    }
}

const fn str_field(
    id: FieldId,
    property_id: &'static str,
    xml_tag: &'static str,
    edt_tag: &'static str,
) -> FieldSpec {
    FieldSpec {
        id,
        property_id: Some(property_id),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: xml_tag,
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: edt_tag,
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    }
}

const OWN_FIELDS: &[FieldSpec] = &[
    bool_field(
        F_PREDEFINED,
        "936dde56-19be-4920-b47c-365b19e54500",
        "Predefined",
        "predefined",
    ),
    bool_field(
        F_AUTO_CONNECT,
        "88f198f5-2bbe-4383-a95b-77e0ea2c1920",
        "AutoConnect",
        "autoConnect",
    ),
    str_field(
        F_SERVER_URL,
        "4cdd958b-bdd6-4499-a349-674a5a514c5c",
        "ServerURL",
        "serverURL",
    ),
    str_field(
        F_USER,
        "2fa51bc5-fbd1-4294-baf0-7f5c3ba7ce2f",
        "User",
        "user",
    ),
    str_field(
        F_PASSWORD,
        "a55d20a7-521a-4809-9aaa-e6af353e746e",
        "Password",
        "password",
    ),
    FieldSpec {
        id: F_HEADERS,
        property_id: Some("2d94a662-470e-4390-a402-cf93371267df"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::KeyValueStringList,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Headers",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "headers",
            implicit_default: None,
            list_mode: EdtListMode::RepeatedSibling,
        }),
        si: None,
    },
    bool_field(
        F_USE_OS_PROXY,
        "6b25825a-792a-4378-bbdd-02db80db9bbf",
        "UseOSProxy",
        "useOSProxy",
    ),
    bool_field(
        F_USE_OS_AUTHENTICATION,
        "fddabaf4-ac47-4492-be60-0410b7580b3b",
        "UseOSAuthentication",
        "useOSAuthentication",
    ),
    FieldSpec {
        id: F_TIMEOUT,
        property_id: Some("854859fa-91f9-4b12-805b-6caaf7111a93"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::UInt,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Timeout",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("30"),
        },
        edt: Some(EdtBinding {
            tag: "timeout",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

pub const WEB_SOCKET_CLIENT: ClassSchema = ClassSchema {
    class: MdClass::WebSocketClient,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("WebSocketClient.Module"),
            property_id: Some("d5963243-262e-4398-b4d7-fb16d06484f6"),
            edt_tag: "module",
            xml_tag: Some("Module"),
        },
        TransientField {
            id: FieldId("WebSocketClient.SuppressObject"),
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

const REV_0_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_PREDEFINED),
    SlotAccounting::Field(F_SERVER_URL),
    SlotAccounting::Field(F_USER),
    SlotAccounting::Field(F_PASSWORD),
    SlotAccounting::Field(F_HEADERS),
    SlotAccounting::Field(F_USE_OS_PROXY),
    SlotAccounting::Field(F_USE_OS_AUTHENTICATION),
    SlotAccounting::Field(F_TIMEOUT),
    SlotAccounting::Field(F_AUTO_CONNECT),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::WebSocketClient,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: RECORD_REVISION_TAG,
        arity: 11,
        slots: REV_0_SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
