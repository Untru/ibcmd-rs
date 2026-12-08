//! Declarative schema for `ObjectKind::CommonModule` across Brace, Designer XML, and EDT `.mdo`.

use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, EnumEntry, FieldId, FieldSpec,
    ObjectKind, ProfileDelta, ProfileId, RevisionSpec, SlotAccounting, ValueKind, ValueMap,
    XmlBinding, XmlEmptyStyle,
};

pub const F_NAME: FieldId = FieldId("CommonModule.Name");
pub const F_SYNONYM: FieldId = FieldId("CommonModule.Synonym");
pub const F_COMMENT: FieldId = FieldId("CommonModule.Comment");
pub const F_GLOBAL: FieldId = FieldId("CommonModule.Global");
pub const F_CLIENT_MANAGED_APPLICATION: FieldId = FieldId("CommonModule.ClientManagedApplication");
pub const F_SERVER: FieldId = FieldId("CommonModule.Server");
pub const F_EXTERNAL_CONNECTION: FieldId = FieldId("CommonModule.ExternalConnection");
pub const F_CLIENT_ORDINARY_APPLICATION: FieldId =
    FieldId("CommonModule.ClientOrdinaryApplication");
pub const F_SERVER_CALL: FieldId = FieldId("CommonModule.ServerCall");
pub const F_PRIVILEGED: FieldId = FieldId("CommonModule.Privileged");
pub const F_RETURN_VALUES_REUSE: FieldId = FieldId("CommonModule.ReturnValuesReuse");

pub const RETURN_VALUES_REUSE: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("DontUse"),
        edt: Some("DontUse"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("DuringRequest"),
        edt: Some("DuringRequest"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("DuringSession"),
        edt: Some("DuringSession"),
    },
]);

const fn bool_field(
    id: FieldId,
    slot: usize,
    xml_tag: &'static str,
    edt_tag: &'static str,
) -> FieldSpec {
    FieldSpec {
        id,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(slot),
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

const FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_NAME,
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
    bool_field(F_GLOBAL, 6, "Global", "global"),
    bool_field(
        F_CLIENT_MANAGED_APPLICATION,
        7,
        "ClientManagedApplication",
        "clientManagedApplication",
    ),
    bool_field(F_SERVER, 3, "Server", "server"),
    bool_field(
        F_EXTERNAL_CONNECTION,
        4,
        "ExternalConnection",
        "externalConnection",
    ),
    bool_field(
        F_CLIENT_ORDINARY_APPLICATION,
        2,
        "ClientOrdinaryApplication",
        "clientOrdinaryApplication",
    ),
    bool_field(F_SERVER_CALL, 9, "ServerCall", "serverCall"),
    bool_field(F_PRIVILEGED, 5, "Privileged", "privileged"),
    FieldSpec {
        id: F_RETURN_VALUES_REUSE,
        value_kind: ValueKind::Enum(&RETURN_VALUES_REUSE),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(8),
        xml: XmlBinding {
            tag: "ReturnValuesReuse",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("DontUse"),
        },
        edt: Some(EdtBinding {
            tag: "returnValuesReuse",
            implicit_default: Some("DontUse"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

/// Inner payload `{12,<header>,ordinary,server,external,privileged,global,managed,reuse,server_call}`.
const REV_12_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_CLIENT_ORDINARY_APPLICATION),
    SlotAccounting::Field(F_SERVER),
    SlotAccounting::Field(F_EXTERNAL_CONNECTION),
    SlotAccounting::Field(F_PRIVILEGED),
    SlotAccounting::Field(F_GLOBAL),
    SlotAccounting::Field(F_CLIENT_MANAGED_APPLICATION),
    SlotAccounting::Field(F_RETURN_VALUES_REUSE),
    SlotAccounting::Field(F_SERVER_CALL),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::CommonModule,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "12",
        arity: 10,
        slots: REV_12_SLOTS,
    },
    fields: FIELDS,
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
