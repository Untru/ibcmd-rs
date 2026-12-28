//! Declarative format schema for `Queue` metadata objects (1C:Enterprise 8.5.4 / XML 2.22).
//!
//! Stored descriptor row:
//! ```text
//! {1,
//!   {0, <Record TypeId>, <Record ValueId>, <Manager TypeId>, <Manager ValueId>,
//!     <V4 Header>, <Transactioned>, <ProcessingPortionSize>, <AutoProcessing>},
//!   2,
//!   {a6920727-2081-4d6f-a541-898249e20e25, <N>, {{0, {2, <Header>, <Type>}}, 0}...},
//!   {ea726175-fe9a-463c-a451-c28de8399970, <M>, {{0, {2, <Header>, <Type>}}, 0}...}
//! }
//! ```

use crate::basic_db_object::{DbCollectionKind, DbCollectionSpec};
use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
    TransientField,
};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec, ObjectKind,
    ProducedTypeSpec, ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting,
    ValueKind, XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "Queue";
pub const SOURCE_FOLDER: &str = "Queues";
pub const CLASS_UUID: &str = crate::configuration_root::QUEUE_CLASS_ID;

/// Uncontrolled property defaults the adopted-object encoder writes when the
/// source XML omitted them (measured in 8.5.4.2072: `1, 1000, 1`).
pub const ADOPTED_DEFAULT_PROPERTIES: &[(&str, &str)] = &[
    ("Transactioned", "true"),
    ("ProcessingPortionSize", "1000"),
    ("AutoProcessing", "true"),
];

pub const ATTRIBUTES_COLLECTION_CLASS: &str = "a6920727-2081-4d6f-a541-898249e20e25";
pub const DIMENSIONS_COLLECTION_CLASS: &str = "ea726175-fe9a-463c-a451-c28de8399970";

pub const F_TRANSACTIONED: FieldId = FieldId("Queue.Transactioned");
pub const F_PROCESSING_PORTION_SIZE: FieldId = FieldId("Queue.ProcessingPortionSize");
pub const F_AUTO_PROCESSING: FieldId = FieldId("Queue.AutoProcessing");

pub const F_ATTRIBUTE_TYPE: FieldId = FieldId("QueueAttribute.Type");
pub const F_DIMENSION_TYPE: FieldId = FieldId("QueueDimension.Type");

const OWN_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_TRANSACTIONED,
        property_id: None,
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_5_4,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Transactioned",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("true"),
        },
        edt: Some(EdtBinding {
            tag: "transactioned",
            implicit_default: Some("true"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_PROCESSING_PORTION_SIZE,
        property_id: None,
        since: SchemaRevision::V3,
        value_kind: ValueKind::UInt,
        min_profile: ProfileId::V8_5_4,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "ProcessingPortionSize",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("1000"),
        },
        edt: Some(EdtBinding {
            tag: "processingPortionSize",
            implicit_default: Some("1000"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_AUTO_PROCESSING,
        property_id: None,
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_5_4,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "AutoProcessing",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("true"),
        },
        edt: Some(EdtBinding {
            tag: "autoProcessing",
            implicit_default: Some("true"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Record",
        designer_type_prefix: "QueueMessage",
        edt_tag: "recordType",
    },
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "QueueManager",
        edt_tag: "managerType",
    },
];

const QUEUE_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_TRANSACTIONED,
    F_PROCESSING_PORTION_SIZE,
    F_AUTO_PROCESSING,
];

pub const QUEUE: ClassSchema = ClassSchema {
    class: MdClass::Queue,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[TransientField {
        id: FieldId("Queue.ManagerModule"),
        property_id: None,
        edt_tag: "managerModule",
        xml_tag: Some("ManagerModule"),
    }],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(QUEUE_XML_ORDER),
    edt_order: None,
};

const OWNER_REV_0_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,                      // 0: 0
    SlotAccounting::GeneratedTypeId("Record"),        // 1
    SlotAccounting::GeneratedValueId("Record"),       // 2
    SlotAccounting::GeneratedTypeId("Manager"),       // 3
    SlotAccounting::GeneratedValueId("Manager"),      // 4
    SlotAccounting::Header,                           // 5
    SlotAccounting::Field(F_TRANSACTIONED),           // 6
    SlotAccounting::Field(F_PROCESSING_PORTION_SIZE), // 7
    SlotAccounting::Field(F_AUTO_PROCESSING),         // 8
];

pub const OWNER_REVISIONS: &[RevisionSpec] = &[RevisionSpec {
    revision_tag: "0",
    arity: 9,
    slots: OWNER_REV_0_SLOTS,
}];

pub const COLLECTIONS: &[DbCollectionSpec] = &[
    DbCollectionSpec {
        class_uuid: ATTRIBUTES_COLLECTION_CLASS,
        xml_tag: "Attribute",
        kind: DbCollectionKind::SimpleInline(ObjectKind::QueueAttribute),
    },
    DbCollectionSpec {
        class_uuid: DIMENSIONS_COLLECTION_CLASS,
        xml_tag: "Dimension",
        kind: DbCollectionKind::SimpleInline(ObjectKind::QueueDimension),
    },
];

pub const CHILD_XML_ORDER: &[&str] = &["Dimension", "Attribute"];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Queue,
    base_profile: ProfileId::V8_5_4,
    revision: OWNER_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];

const fn type_field(id: FieldId) -> FieldSpec {
    FieldSpec {
        id,
        property_id: None,
        since: SchemaRevision::V3,
        value_kind: ValueKind::TypeDescription,
        min_profile: ProfileId::V8_5_4,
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
    }
}

const ATTRIBUTE_FIELDS: &[FieldSpec] = &[type_field(F_ATTRIBUTE_TYPE)];
const DIMENSION_FIELDS: &[FieldSpec] = &[type_field(F_DIMENSION_TYPE)];

const ATTRIBUTE_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_ATTRIBUTE_TYPE,
];

const DIMENSION_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_DIMENSION_TYPE,
];

pub const QUEUE_ATTRIBUTE: ClassSchema = ClassSchema {
    class: MdClass::QueueAttribute,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: ATTRIBUTE_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(ATTRIBUTE_XML_ORDER),
    edt_order: None,
};

pub const QUEUE_DIMENSION: ClassSchema = ClassSchema {
    class: MdClass::QueueDimension,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: DIMENSION_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(DIMENSION_XML_ORDER),
    edt_order: None,
};

const ATTRIBUTE_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::TypedHeader(F_ATTRIBUTE_TYPE),
];

const DIMENSION_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::TypedHeader(F_DIMENSION_TYPE),
];

pub const ATTRIBUTE_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::QueueAttribute,
    base_profile: ProfileId::V8_5_4,
    revision: RevisionSpec {
        revision_tag: "0",
        arity: 2,
        slots: ATTRIBUTE_SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const ATTRIBUTE_DELTAS: &[ProfileDelta] = &[];

pub const DIMENSION_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::QueueDimension,
    base_profile: ProfileId::V8_5_4,
    revision: RevisionSpec {
        revision_tag: "0",
        arity: 2,
        slots: DIMENSION_SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DIMENSION_DELTAS: &[ProfileDelta] = &[];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_schema_resolves_for_v854() {
        let resolved = crate::ResolvedSchema::resolve(ObjectKind::Queue, ProfileId::V8_5_4);
        assert_eq!(resolved.revision.revision_tag, "0");
        assert_eq!(resolved.revision.arity, 9);
        assert!(resolved.field(F_TRANSACTIONED).is_some());
        assert!(resolved.field(F_PROCESSING_PORTION_SIZE).is_some());
        assert!(resolved.field(F_AUTO_PROCESSING).is_some());

        let attr = crate::ResolvedSchema::resolve(ObjectKind::QueueAttribute, ProfileId::V8_5_4);
        assert_eq!(attr.revision.arity, 2);
        assert!(attr.field(F_ATTRIBUTE_TYPE).is_some());

        let dim = crate::ResolvedSchema::resolve(ObjectKind::QueueDimension, ProfileId::V8_5_4);
        assert_eq!(dim.revision.arity, 2);
        assert!(dim.field(F_DIMENSION_TYPE).is_some());
    }
}
