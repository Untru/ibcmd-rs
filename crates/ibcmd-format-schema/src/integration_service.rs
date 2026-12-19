//! Declarative schema and class model for `IntegrationService` and its nested
//! `IntegrationServiceChannel` children.
//!
//! EDT class hierarchy (`MdClass.xcore`):
//! - `IntegrationService extends MdObject` (owns `IntegrationServiceChannel`
//!   collection `acb7e81f-...` and `Manager` produced type)
//! - `IntegrationServiceChannel extends MdObject` (owns `Manager` produced type)

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, EnumEntry, FieldId, FieldSpec,
    InlineChildCollectionSpec, ObjectKind, ProducedTypeSpec, ProfileDelta, ProfileId, RevisionSpec,
    SchemaRevision, SlotAccounting, ValueKind, ValueMap, XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "IntegrationService";
pub const SOURCE_FOLDER: &str = "IntegrationServices";
pub const CHANNEL_KIND: &str = "IntegrationServiceChannel";

pub const RECORD_REVISION_TAG: &str = "0";
pub const CHANNEL_REVISION_TAG: &str = "1";

/// `@MdClass(^id = "acb7e81f-0637-4ebd-88ff-954ba075ae51")`.
pub const INTEGRATION_CHANNELS_COLLECTION_ID: &str = "acb7e81f-0637-4ebd-88ff-954ba075ae51";

/// `IntegrationServiceChannelMessageDirection`.
pub const MESSAGE_DIRECTION_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Send"),
        edt: Some("Send"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Receive"),
        edt: Some("Receive"),
    },
]);

// ---------------------------------------------------------------------------
// IntegrationService
// ---------------------------------------------------------------------------

pub const F_EXTERNAL_INTEGRATION_SERVICE_ADDRESS: FieldId =
    FieldId("IntegrationService.ExternalIntegrationServiceAddress");

const OWN_FIELDS: &[FieldSpec] = &[FieldSpec {
    id: F_EXTERNAL_INTEGRATION_SERVICE_ADDRESS,
    property_id: Some("e900510e-70d1-4b2f-85ef-e8fe1e37f497"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::Str,
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "ExternalIntegrationServiceAddress",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "externalIntegrationServiceAddress",
        implicit_default: Some(""),
        list_mode: EdtListMode::None,
    }),
    si: None,
}];

const SERVICE_PRODUCED_TYPES: &[ProducedTypeSpec] = &[ProducedTypeSpec {
    category: "Manager",
    designer_type_prefix: "IntegrationServiceManager",
    edt_tag: "managerType",
}];

const SERVICE_CHILDREN: &[InlineChildCollectionSpec] = &[InlineChildCollectionSpec {
    kind: ObjectKind::IntegrationServiceChannel,
    collection_class: INTEGRATION_CHANNELS_COLLECTION_ID,
    xml_tag: CHANNEL_KIND,
    edt_tag: "integrationServiceChannels",
}];

pub const INTEGRATION_SERVICE: ClassSchema = ClassSchema {
    class: MdClass::IntegrationService,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("IntegrationService.Module"),
            property_id: Some("d5963243-262e-4398-b4d7-fb16d06484f6"),
            edt_tag: "module",
            xml_tag: Some("Module"),
        },
        TransientField {
            id: FieldId("IntegrationService.SuppressObject"),
            property_id: Some("7956be58-0ffa-4435-ad3c-3fcffbf9c4eb"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: SERVICE_PRODUCED_TYPES,
    inline_children: SERVICE_CHILDREN,
    xml_order: None,
    edt_order: None,
};

const REV_0_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::GeneratedTypeId("Manager"),
    SlotAccounting::GeneratedValueId("Manager"),
    SlotAccounting::Field(F_EXTERNAL_INTEGRATION_SERVICE_ADDRESS),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::IntegrationService,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: RECORD_REVISION_TAG,
        arity: 5,
        slots: REV_0_SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];

// ---------------------------------------------------------------------------
// IntegrationServiceChannel (`IntegrationService.IntegrationServiceChannel`)
// ---------------------------------------------------------------------------

pub const F_CHANNEL_EXTERNAL_NAME: FieldId =
    FieldId("IntegrationServiceChannel.ExternalIntegrationServiceChannelName");
pub const F_CHANNEL_MESSAGE_DIRECTION: FieldId =
    FieldId("IntegrationServiceChannel.MessageDirection");
pub const F_CHANNEL_RECEIVE_MESSAGE_PROCESSING: FieldId =
    FieldId("IntegrationServiceChannel.ReceiveMessageProcessing");
pub const F_CHANNEL_TRANSACTIONED: FieldId = FieldId("IntegrationServiceChannel.Transactioned");

const CHANNEL_OWN_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_CHANNEL_EXTERNAL_NAME,
        property_id: Some("41046bf7-ae10-490c-9f4a-5c1ffe33f40a"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "ExternalIntegrationServiceChannelName",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "externalIntegrationServiceChannelName",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_CHANNEL_MESSAGE_DIRECTION,
        property_id: Some("9356cb0f-d2e1-4a45-b438-37c76de00e23"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&MESSAGE_DIRECTION_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "MessageDirection",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("Send"),
        },
        edt: Some(EdtBinding {
            tag: "messageDirection",
            implicit_default: Some("Send"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_CHANNEL_RECEIVE_MESSAGE_PROCESSING,
        property_id: Some("8a054f40-1922-4331-9c14-8dfc07f2e860"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "ReceiveMessageProcessing",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "receiveMessageProcessing",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_CHANNEL_TRANSACTIONED,
        property_id: Some("b9460636-d17c-437e-b82a-e56c91a302bc"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Transactioned",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "transactioned",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

const CHANNEL_PRODUCED_TYPES: &[ProducedTypeSpec] = &[ProducedTypeSpec {
    category: "Manager",
    designer_type_prefix: "IntegrationServiceChannelManager",
    edt_tag: "managerType",
}];

pub const INTEGRATION_SERVICE_CHANNEL: ClassSchema = ClassSchema {
    class: MdClass::IntegrationServiceChannel,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: CHANNEL_OWN_FIELDS,
    transient: &[],
    produced_types: CHANNEL_PRODUCED_TYPES,
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

const CHANNEL_REV_1_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::GeneratedTypeId("Manager"),
    SlotAccounting::GeneratedValueId("Manager"),
    SlotAccounting::Field(F_CHANNEL_EXTERNAL_NAME),
    SlotAccounting::Field(F_CHANNEL_RECEIVE_MESSAGE_PROCESSING),
    SlotAccounting::Field(F_CHANNEL_MESSAGE_DIRECTION),
    SlotAccounting::Field(F_CHANNEL_TRANSACTIONED),
];

pub const CHANNEL_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::IntegrationServiceChannel,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: CHANNEL_REVISION_TAG,
        arity: 8,
        slots: CHANNEL_REV_1_SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const CHANNEL_DELTAS: &[ProfileDelta] = &[];
