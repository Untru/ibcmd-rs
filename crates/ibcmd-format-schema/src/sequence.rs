//! Declarative format schema for `Sequence` (`Sequence extends MdObject`) and
//! its inline child `SequenceDimension` (`SequenceDimension extends MdObject`).
//!
//! Native brace row:
//! - Current rev `6` (12 slots):
//!   `{1, {6, <Record ids>, <Manager ids>, <RecordSet ids>, {0, <md_header>}, Documents, RegisterRecords, MoveBoundaryOnPosting, DataLockControlMode}, 1, {437488c0-..., N, <dim>...}}`
//! - Historical rev `5` (12 slots):
//!   Same slot layout as rev `6`: the platform re-serializes both revisions
//!   from the same properties, and every slot including `DataLockControlMode`
//!   is present in old rows.
//! - Inline dimension:
//!   `{{0, {2, <dim_header>, <Type>}, DocumentMap, RegisterRecordsMap}, 0}`.

use crate::basic_db_object::DATA_LOCK_CONTROL_MODE_VALUES;
use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, EnumEntry, FieldId, FieldSpec,
    InlineChildCollectionSpec, ObjectKind, ProducedTypeSpec, ProfileDelta, ProfileId, RevisionSpec,
    SchemaRevision, SlotAccounting, ValueKind, ValueMap, XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "Sequence";
pub const CLASS_ID: &str = "bc587f20-35d9-11d6-a3c7-0050bae0a776";
pub const DIMENSIONS_COLLECTION_ID: &str = "437488c0-35e2-11d6-a3c7-0050bae0a776";

pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Record",
        designer_type_prefix: "SequenceRecord",
        edt_tag: "recordType",
    },
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "SequenceManager",
        edt_tag: "managerType",
    },
    ProducedTypeSpec {
        category: "RecordSet",
        designer_type_prefix: "SequenceRecordSet",
        edt_tag: "recordSetType",
    },
];

pub const INLINE_CHILDREN: &[InlineChildCollectionSpec] = &[InlineChildCollectionSpec {
    kind: ObjectKind::SequenceDimension,
    collection_class: DIMENSIONS_COLLECTION_ID,
    xml_tag: "Dimension",
    edt_tag: "dimensions",
}];

pub const MOVE_BOUNDARY_ON_POSTING_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Move"),
        edt: Some("Move"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("DontMove"),
        edt: Some("DontMove"),
    },
]);

pub const F_MOVE_BOUNDARY_ON_POSTING: FieldId = FieldId("Sequence.MoveBoundaryOnPosting");
pub const F_DOCUMENTS: FieldId = FieldId("Sequence.Documents");
pub const F_REGISTER_RECORDS: FieldId = FieldId("Sequence.RegisterRecords");
pub const F_DATA_LOCK_CONTROL_MODE: FieldId = FieldId("Sequence.DataLockControlMode");

const OWN_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_MOVE_BOUNDARY_ON_POSTING,
        property_id: Some("02f5a809-5b35-456d-a0cd-2e51c5673962"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&MOVE_BOUNDARY_ON_POSTING_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "MoveBoundaryOnPosting",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("Move"),
        },
        edt: Some(EdtBinding {
            tag: "moveBoundaryOnPosting",
            implicit_default: Some("Move"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DOCUMENTS,
        property_id: Some("ab36f2a0-35eb-11d6-a3c7-0050bae0a776"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRefList {
            expected_kind: None,
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Documents",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "documents",
            implicit_default: None,
            list_mode: EdtListMode::RepeatedSibling,
        }),
        si: None,
    },
    FieldSpec {
        id: F_REGISTER_RECORDS,
        property_id: Some("c4b08de0-35eb-11d6-a3c7-0050bae0a776"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRefList {
            expected_kind: None,
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "RegisterRecords",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "registerRecords",
            implicit_default: None,
            list_mode: EdtListMode::RepeatedSibling,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DATA_LOCK_CONTROL_MODE,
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

pub const SEQUENCE: ClassSchema = ClassSchema {
    class: MdClass::Sequence,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("Sequence.RecordSetModule"),
            property_id: Some("9f36fd70-4bf4-47f6-b235-935f73aab43f"),
            edt_tag: "recordSetModule",
            xml_tag: Some("RecordSetModule"),
        },
        TransientField {
            id: FieldId("Sequence.SuppressObject"),
            property_id: Some("88fdf8e2-650c-42fa-8cfc-b2c0dda747ec"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: PRODUCED_TYPES,
    inline_children: INLINE_CHILDREN,
    xml_order: None,
    edt_order: None,
};

/// Historical revision `5` (12 slots): identical slot layout to rev `6`.
/// The platform only changes the revision tag and nested header revision.
pub const REV_5_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::GeneratedTypeId("Record"),
    SlotAccounting::GeneratedValueId("Record"),
    SlotAccounting::GeneratedTypeId("Manager"),
    SlotAccounting::GeneratedValueId("Manager"),
    SlotAccounting::GeneratedTypeId("RecordSet"),
    SlotAccounting::GeneratedValueId("RecordSet"),
    SlotAccounting::WrappedHeader,
    SlotAccounting::Field(F_DOCUMENTS),
    SlotAccounting::Field(F_REGISTER_RECORDS),
    SlotAccounting::Field(F_MOVE_BOUNDARY_ON_POSTING),
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),
];

pub const REV_5_SPEC: RevisionSpec = RevisionSpec {
    revision_tag: "5",
    arity: 12,
    slots: REV_5_SLOTS,
};

/// Current revision `6` (12 slots).
const REV_6_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::GeneratedTypeId("Record"),
    SlotAccounting::GeneratedValueId("Record"),
    SlotAccounting::GeneratedTypeId("Manager"),
    SlotAccounting::GeneratedValueId("Manager"),
    SlotAccounting::GeneratedTypeId("RecordSet"),
    SlotAccounting::GeneratedValueId("RecordSet"),
    SlotAccounting::WrappedHeader,
    SlotAccounting::Field(F_DOCUMENTS),
    SlotAccounting::Field(F_REGISTER_RECORDS),
    SlotAccounting::Field(F_MOVE_BOUNDARY_ON_POSTING),
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),
];

const REV_6_SPEC: RevisionSpec = RevisionSpec {
    revision_tag: "6",
    arity: 12,
    slots: REV_6_SLOTS,
};

/// Declarative owner revisions: current 6 and historical 5; both use the same
/// 12-slot layout and differ only in the revision tag and nested header.
pub const OWNER_REVISIONS: &[RevisionSpec] = &[REV_6_SPEC, REV_5_SPEC];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Sequence,
    base_profile: ProfileId::V8_3_27,
    revision: REV_6_SPEC,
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
// SequenceDimension (`437488c0-35e2-11d6-a3c7-0050bae0a776`)
// ---------------------------------------------------------------------------

pub const F_DIM_TYPE: FieldId = FieldId("SequenceDimension.Type");
pub const F_DIM_DOCUMENT_MAP: FieldId = FieldId("SequenceDimension.DocumentMap");
pub const F_DIM_REGISTER_RECORDS_MAP: FieldId = FieldId("SequenceDimension.RegisterRecordsMap");

const DIMENSION_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_DIM_TYPE,
        property_id: Some("b1053250-abe6-11d4-9434-004095e12fc7"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::TypeDescription,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Type",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "type",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DIM_DOCUMENT_MAP,
        property_id: Some("c74a4ec0-35ef-11d6-a3c7-0050bae0a776"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRefList {
            expected_kind: None,
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "DocumentMap",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "documentMap",
            implicit_default: None,
            list_mode: EdtListMode::RepeatedSibling,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DIM_REGISTER_RECORDS_MAP,
        property_id: Some("d9e30cc0-35ef-11d6-a3c7-0050bae0a776"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRefList {
            expected_kind: None,
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "RegisterRecordsMap",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "registerRecordsMap",
            implicit_default: None,
            list_mode: EdtListMode::RepeatedSibling,
        }),
        si: None,
    },
];

pub const SEQUENCE_DIMENSION: ClassSchema = ClassSchema {
    class: MdClass::SequenceDimension,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: DIMENSION_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

const DIMENSION_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::TypedHeader(F_DIM_TYPE),
    SlotAccounting::Field(F_DIM_DOCUMENT_MAP),
    SlotAccounting::Field(F_DIM_REGISTER_RECORDS_MAP),
];

pub const DIMENSION_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::SequenceDimension,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "0",
        arity: 4,
        slots: DIMENSION_SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DIMENSION_DELTAS: &[ProfileDelta] = &[];
