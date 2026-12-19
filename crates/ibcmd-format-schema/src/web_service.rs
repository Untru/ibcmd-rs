//! Declarative schema and class model for `WebService` and its nested
//! `Operation` → `Parameter` children.
//!
//! EDT class hierarchy (`MdClass.xcore`):
//! - `WebService extends MdObject` (owns `Operation` collection `36186084-...`)
//! - `Operation extends MdObject` (owns `Parameter` collection `b78a00b2-...`)
//! - `Parameter extends MdObject`
//!
//! Historical wire revisions for `WebService`:
//! - rev `3` (8.2, 6 members): `{3,"Namespace",<header>,{0,N,<pkg refs>},"descriptor",{M,"ns"...}}`
//!   — omits `ReuseSessions` (defaults to `DontUse`) and `SessionMaxAge` (defaults to `20`).
//! - rev `4` (8.3+, 8 members): appends `ReuseSessions` and `SessionMaxAge`.

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, EnumEntry, FieldId, FieldSpec,
    InlineChildCollectionSpec, ObjectKind, ProfileDelta, ProfileId, RevisionSpec, SchemaRevision,
    SlotAccounting, ValueKind, ValueMap, XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "WebService";
pub const SOURCE_FOLDER: &str = "WebServices";
pub const OPERATION_KIND: &str = "Operation";
pub const PARAMETER_KIND: &str = "Parameter";

pub const RECORD_REVISION_TAG: &str = "4";
pub const OPERATION_REVISION_TAG: &str = "1";
pub const PARAMETER_REVISION_TAG: &str = "0";

/// `@MdClass(^id = "36186084-c23a-43bd-876c-a3a8ba1a9622")`.
pub const WEB_OPERATIONS_COLLECTION_ID: &str = "36186084-c23a-43bd-876c-a3a8ba1a9622";
/// `@MdClass(^id = "b78a00b2-2260-4ef5-a70c-17889cfee695")`.
pub const WEB_PARAMETERS_COLLECTION_ID: &str = "b78a00b2-2260-4ef5-a70c-17889cfee695";

// ---------------------------------------------------------------------------
// Shared enumerations
// ---------------------------------------------------------------------------

/// `SessionReuseMode` (shared by `WebService` and `HTTPService`).
pub const SESSION_REUSE_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("DontUse"),
        edt: Some("DontUse"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Use"),
        edt: Some("Use"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("AutoUse"),
        edt: Some("AutoUse"),
    },
]);

/// `TransferDirection` (`WebService.Operation.Parameter`).
pub const TRANSFER_DIRECTION_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("In"),
        edt: Some("In"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Out"),
        edt: Some("Out"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("InOut"),
        edt: Some("InOut"),
    },
]);

/// `DefaultDataLockControlMode` (`WebService.Operation`).
pub const DATA_LOCK_CONTROL_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Automatic"),
        edt: Some("Automatic"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Managed"),
        edt: Some("Managed"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("AutomaticAndManaged"),
        edt: Some("AutomaticAndManaged"),
    },
]);

// ---------------------------------------------------------------------------
// WebService
// ---------------------------------------------------------------------------

pub const F_NAMESPACE: FieldId = FieldId("WebService.Namespace");
pub const F_XDTO_PACKAGES: FieldId = FieldId("WebService.XDTOPackages");
pub const F_DESCRIPTOR_FILE_NAME: FieldId = FieldId("WebService.DescriptorFileName");
pub const F_REUSE_SESSIONS: FieldId = FieldId("WebService.ReuseSessions");
pub const F_SESSION_MAX_AGE: FieldId = FieldId("WebService.SessionMaxAge");

const OWN_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_NAMESPACE,
        property_id: Some("c8a6c337-57d5-479f-84c5-76c73e6761ee"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Namespace",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "namespace",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_XDTO_PACKAGES,
        property_id: Some("804f486d-b754-4e21-8afa-0b0bf51098f5"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::XdtoPackageList,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "XDTOPackages",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "xdtoPackages",
            implicit_default: None,
            list_mode: EdtListMode::RepeatedSibling,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DESCRIPTOR_FILE_NAME,
        property_id: Some("2d15f3d3-9c28-4a47-8d76-2ca859b04f54"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "DescriptorFileName",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "descriptorFileName",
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

const WEB_SERVICE_CHILDREN: &[InlineChildCollectionSpec] = &[InlineChildCollectionSpec {
    kind: ObjectKind::WebServiceOperation,
    collection_class: WEB_OPERATIONS_COLLECTION_ID,
    xml_tag: OPERATION_KIND,
    edt_tag: "operations",
}];

pub const WEB_SERVICE: ClassSchema = ClassSchema {
    class: MdClass::WebService,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("WebService.Module"),
            property_id: Some("d5963243-262e-4398-b4d7-fb16d06484f6"),
            edt_tag: "module",
            xml_tag: Some("Module"),
        },
        TransientField {
            id: FieldId("WebService.SuppressObject"),
            property_id: Some("a603f492-fcad-4136-aa63-b64ee18990a7"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: &[],
    inline_children: WEB_SERVICE_CHILDREN,
    xml_order: None,
    edt_order: None,
};

/// Historical rev `3` (8.2, 6 members: omits `ReuseSessions` and `SessionMaxAge`).
pub const REV_3_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Field(F_NAMESPACE),
    SlotAccounting::Header,
    SlotAccounting::Field(F_XDTO_PACKAGES),
    SlotAccounting::Field(F_DESCRIPTOR_FILE_NAME),
    SlotAccounting::FieldPairSecond(F_XDTO_PACKAGES),
];

/// Current rev `4` (8.3+, 8 members).
const REV_4_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Field(F_NAMESPACE),
    SlotAccounting::Header,
    SlotAccounting::Field(F_XDTO_PACKAGES),
    SlotAccounting::Field(F_DESCRIPTOR_FILE_NAME),
    SlotAccounting::FieldPairSecond(F_XDTO_PACKAGES),
    SlotAccounting::Field(F_REUSE_SESSIONS),
    SlotAccounting::Field(F_SESSION_MAX_AGE),
];

/// Observed `WebService` owner record revisions in ascending order.
pub const RECORD_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "3",
        arity: 6,
        slots: REV_3_SLOTS,
    },
    RevisionSpec {
        revision_tag: RECORD_REVISION_TAG,
        arity: 8,
        slots: REV_4_SLOTS,
    },
];

pub fn record_revision(tag: &str, arity: usize) -> Option<&'static RevisionSpec> {
    RECORD_REVISIONS
        .iter()
        .find(|spec| spec.revision_tag == tag && spec.arity == arity)
}

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::WebService,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: RECORD_REVISION_TAG,
        arity: 8,
        slots: REV_4_SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];

// ---------------------------------------------------------------------------
// Operation (`WebService.Operation`)
// ---------------------------------------------------------------------------

pub const F_OP_RETURNING_VALUE_TYPE: FieldId = FieldId("Operation.XDTOReturningValueType");
pub const F_OP_NILLABLE: FieldId = FieldId("Operation.Nillable");
pub const F_OP_TRANSACTIONED: FieldId = FieldId("Operation.Transactioned");
pub const F_OP_PROCEDURE_NAME: FieldId = FieldId("Operation.ProcedureName");
pub const F_OP_DATA_LOCK_CONTROL_MODE: FieldId = FieldId("Operation.DataLockControlMode");

const OPERATION_OWN_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_OP_RETURNING_VALUE_TYPE,
        property_id: Some("4f239ce7-e38f-4ee4-95bc-8a48f81eae85"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::XdtoQName { designer_depth: 6 },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "XDTOReturningValueType",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "xdtoReturningValueType",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_OP_NILLABLE,
        property_id: Some("924dfdc9-b8da-4b1f-a631-57a8a6c05e65"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Nillable",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "nillable",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_OP_TRANSACTIONED,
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
    FieldSpec {
        id: F_OP_PROCEDURE_NAME,
        property_id: Some("35c0830c-c0cc-462a-ab18-9ddc77f18703"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "ProcedureName",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "procedureName",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_OP_DATA_LOCK_CONTROL_MODE,
        property_id: Some("09c14dad-bd23-4d30-9c09-20ca3e5cd9f0"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&DATA_LOCK_CONTROL_MODE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "DataLockControlMode",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("Automatic"),
        },
        edt: Some(EdtBinding {
            tag: "dataLockControlMode",
            implicit_default: Some("Automatic"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

const OPERATION_CHILDREN: &[InlineChildCollectionSpec] = &[InlineChildCollectionSpec {
    kind: ObjectKind::WebServiceParameter,
    collection_class: WEB_PARAMETERS_COLLECTION_ID,
    xml_tag: PARAMETER_KIND,
    edt_tag: "parameters",
}];

pub const OPERATION: ClassSchema = ClassSchema {
    class: MdClass::WebServiceOperation,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OPERATION_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: OPERATION_CHILDREN,
    xml_order: None,
    edt_order: None,
};

const OPERATION_REV_1_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_OP_RETURNING_VALUE_TYPE),
    SlotAccounting::Field(F_OP_NILLABLE),
    SlotAccounting::Field(F_OP_TRANSACTIONED),
    SlotAccounting::Field(F_OP_PROCEDURE_NAME),
    SlotAccounting::Field(F_OP_DATA_LOCK_CONTROL_MODE),
];

pub const OPERATION_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::WebServiceOperation,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: OPERATION_REVISION_TAG,
        arity: 7,
        slots: OPERATION_REV_1_SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const OPERATION_DELTAS: &[ProfileDelta] = &[];

// ---------------------------------------------------------------------------
// Parameter (`WebService.Operation.Parameter`)
// ---------------------------------------------------------------------------

pub const F_PARAM_VALUE_TYPE: FieldId = FieldId("Parameter.XDTOValueType");
pub const F_PARAM_NILLABLE: FieldId = FieldId("Parameter.Nillable");
pub const F_PARAM_TRANSFER_DIRECTION: FieldId = FieldId("Parameter.TransferDirection");

const PARAMETER_OWN_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_PARAM_VALUE_TYPE,
        property_id: Some("2690bd62-1aef-4aed-ae0f-6b399f4a119c"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::XdtoQName { designer_depth: 8 },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "XDTOValueType",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "xdtoValueType",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_PARAM_NILLABLE,
        property_id: Some("924dfdc9-b8da-4b1f-a631-57a8a6c05e65"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Nillable",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "nillable",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_PARAM_TRANSFER_DIRECTION,
        property_id: Some("be1baeb7-4753-4fb7-94eb-f18117735764"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&TRANSFER_DIRECTION_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "TransferDirection",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("In"),
        },
        edt: Some(EdtBinding {
            tag: "transferDirection",
            implicit_default: Some("In"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

pub const PARAMETER: ClassSchema = ClassSchema {
    class: MdClass::WebServiceParameter,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: PARAMETER_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

const PARAMETER_REV_0_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_PARAM_VALUE_TYPE),
    SlotAccounting::Field(F_PARAM_NILLABLE),
    SlotAccounting::Field(F_PARAM_TRANSFER_DIRECTION),
];

pub const PARAMETER_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::WebServiceParameter,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: PARAMETER_REVISION_TAG,
        arity: 5,
        slots: PARAMETER_REV_0_SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const PARAMETER_DELTAS: &[ProfileDelta] = &[];
