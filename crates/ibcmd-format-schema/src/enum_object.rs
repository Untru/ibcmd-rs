//! Declarative format schema for `Enum` and `EnumValue` (`MdClass.xcore`).
//!
//! - `class Enum extends MdObject, FieldSource, StandardCommandSource`
//! - `class EnumValue extends MdObject` (adds `Color` since 8.5.1)

use crate::basic_db_object::{
    AUXILIARY_CHOICE_FORM_FIELD, AUXILIARY_LIST_FORM_FIELD, CHARACTERISTICS_FIELD,
    CHOICE_HISTORY_ON_INPUT_FIELD, CHOICE_MODE_FIELD, DEFAULT_CHOICE_FORM_FIELD,
    DEFAULT_LIST_FORM_FIELD, DbCollectionKind, DbCollectionSpec, EXPLANATION_FIELD,
    EXTENDED_LIST_PRESENTATION_FIELD, F_AUXILIARY_CHOICE_FORM, F_AUXILIARY_LIST_FORM,
    F_CHARACTERISTICS, F_CHOICE_HISTORY_ON_INPUT, F_CHOICE_MODE, F_DEFAULT_CHOICE_FORM,
    F_DEFAULT_LIST_FORM, F_EXPLANATION, F_EXTENDED_LIST_PRESENTATION, F_LIST_PRESENTATION,
    F_QUICK_CHOICE, F_STANDARD_ATTRIBUTES, F_USE_STANDARD_COMMANDS, LIST_PRESENTATION_FIELD,
    QUICK_CHOICE_FIELD, STANDARD_ATTRIBUTES_FIELD, TEMPLATES_COLLECTION_CLASS,
    USE_STANDARD_COMMANDS_FIELD,
};
use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
    TransientField,
};
use crate::{
    BaseObjectSchema, BraceSlot, DeltaField, EdtBinding, EdtListMode, FieldId, FieldSpec,
    ObjectKind, OrderAnchor, ProducedTypeSpec, ProfileDelta, ProfileId, RevisionSpec,
    SchemaRevision, SlotAccounting, ValueKind, XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "Enum";
pub const SOURCE_FOLDER: &str = "Enums";
pub const CLASS_UUID: &str = "f6a80749-5ad7-400b-8519-39dc5dff2542";

pub const FORMS_COLLECTION_CLASS: &str = "33f2e54b-37ce-4a7a-a569-b648d7aa4634";
pub const COMMANDS_COLLECTION_CLASS: &str = "6d8d73a7-ba29-401d-9032-3872ec2d6433";
pub const ENUM_VALUES_COLLECTION_CLASS: &str = "bee0a08c-07eb-40c0-8544-5c364c171465";

pub const F_ENUM_VALUE_COLOR: FieldId = FieldId("EnumValue.Color");

pub const ENUM_VALUE_COLOR_FIELD: FieldSpec = FieldSpec {
    id: F_ENUM_VALUE_COLOR,
    property_id: Some("6961f891-c24e-414a-b297-3df444f0b29a"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::EnumValueColor,
    min_profile: ProfileId::V8_5_1,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "Color",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: Some("auto"),
    },
    edt: Some(EdtBinding {
        tag: "color",
        implicit_default: Some("auto"),
        list_mode: EdtListMode::None,
    }),
    si: None,
};

const ENUM_OWN_FIELDS: &[FieldSpec] = &[
    USE_STANDARD_COMMANDS_FIELD,
    STANDARD_ATTRIBUTES_FIELD,
    CHARACTERISTICS_FIELD,
    QUICK_CHOICE_FIELD,
    CHOICE_MODE_FIELD,
    DEFAULT_LIST_FORM_FIELD,
    DEFAULT_CHOICE_FORM_FIELD,
    AUXILIARY_LIST_FORM_FIELD,
    AUXILIARY_CHOICE_FORM_FIELD,
    LIST_PRESENTATION_FIELD,
    EXTENDED_LIST_PRESENTATION_FIELD,
    EXPLANATION_FIELD,
    CHOICE_HISTORY_ON_INPUT_FIELD,
];

pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Ref",
        designer_type_prefix: "EnumRef",
        edt_tag: "refType",
    },
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "EnumManager",
        edt_tag: "managerType",
    },
    ProducedTypeSpec {
        category: "List",
        designer_type_prefix: "EnumList",
        edt_tag: "listType",
    },
];

pub const STANDARD_ATTRIBUTES: &[(&str, i64)] = &[("Order", -3), ("Ref", -2)];

const XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_USE_STANDARD_COMMANDS,
    F_STANDARD_ATTRIBUTES,
    F_CHARACTERISTICS,
    F_QUICK_CHOICE,
    F_CHOICE_MODE,
    F_DEFAULT_LIST_FORM,
    F_DEFAULT_CHOICE_FORM,
    F_AUXILIARY_LIST_FORM,
    F_AUXILIARY_CHOICE_FORM,
    F_LIST_PRESENTATION,
    F_EXTENDED_LIST_PRESENTATION,
    F_EXPLANATION,
    F_CHOICE_HISTORY_ON_INPUT,
];

pub const ENUM: ClassSchema = ClassSchema {
    class: MdClass::Enum,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: ENUM_OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("Enum.ManagerModule"),
            property_id: Some("d1b64a2c-8078-4982-8190-8f81aefda192"),
            edt_tag: "managerModule",
            xml_tag: Some("ManagerModule"),
        },
        TransientField {
            id: FieldId("Enum.SuppressObject"),
            property_id: Some("311adbc5-6c3c-46db-8ef9-1e43d0221831"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(XML_ORDER),
    edt_order: None,
};

pub const ENUM_VALUE: ClassSchema = ClassSchema {
    class: MdClass::EnumValue,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: &[],
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

/// Wire revision 20 (21 slots).
const OWNER_REV_20_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,                         // 0
    SlotAccounting::GeneratedTypeId("Ref"),              // 1
    SlotAccounting::GeneratedValueId("Ref"),             // 2
    SlotAccounting::GeneratedTypeId("Manager"),          // 3
    SlotAccounting::GeneratedValueId("Manager"),         // 4
    SlotAccounting::WrappedHeader,                       // 5
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),      // 6
    SlotAccounting::GeneratedTypeId("List"),             // 7
    SlotAccounting::GeneratedValueId("List"),            // 8
    SlotAccounting::Field(F_DEFAULT_LIST_FORM),          // 9
    SlotAccounting::Field(F_DEFAULT_CHOICE_FORM),        // 10
    SlotAccounting::Field(F_CHOICE_MODE),                // 11
    SlotAccounting::Field(F_QUICK_CHOICE),               // 12
    SlotAccounting::Field(F_AUXILIARY_LIST_FORM),        // 13
    SlotAccounting::Field(F_AUXILIARY_CHOICE_FORM),      // 14
    SlotAccounting::Field(F_LIST_PRESENTATION),          // 15
    SlotAccounting::Field(F_EXTENDED_LIST_PRESENTATION), // 16
    SlotAccounting::Field(F_EXPLANATION),                // 17
    SlotAccounting::Field(F_STANDARD_ATTRIBUTES),        // 18
    SlotAccounting::Field(F_CHARACTERISTICS),            // 19
    SlotAccounting::Field(F_CHOICE_HISTORY_ON_INPUT),    // 20
];

/// Declarative owner revisions: current 20 (21 slots), historical 19 (20 slots),
/// historical 18 (19 slots).
pub const OWNER_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "20",
        arity: 21,
        slots: OWNER_REV_20_SLOTS,
    },
    RevisionSpec {
        revision_tag: "19",
        arity: 20,
        slots: OWNER_REV_20_SLOTS.split_at(20).0,
    },
    RevisionSpec {
        revision_tag: "18",
        arity: 19,
        slots: OWNER_REV_20_SLOTS.split_at(19).0,
    },
];

const ENUM_VALUE_REV_0_SLOTS: &[SlotAccounting] =
    &[SlotAccounting::RevisionTag, SlotAccounting::Header];

const ENUM_VALUE_REV_1_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_ENUM_VALUE_COLOR),
];

/// Declarative `EnumValue` record revisions: rev 1 (3 slots, 8.5.1+) and rev 0 (2 slots, 8.3.27).
pub const ENUM_VALUE_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "1",
        arity: 3,
        slots: ENUM_VALUE_REV_1_SLOTS,
    },
    RevisionSpec {
        revision_tag: "0",
        arity: 2,
        slots: ENUM_VALUE_REV_0_SLOTS,
    },
];

pub const COLLECTIONS: &[DbCollectionSpec] = &[
    DbCollectionSpec {
        class_uuid: FORMS_COLLECTION_CLASS,
        xml_tag: "Form",
        kind: DbCollectionKind::Forms(ObjectKind::EnumForm),
    },
    DbCollectionSpec {
        class_uuid: TEMPLATES_COLLECTION_CLASS,
        xml_tag: "Template",
        kind: DbCollectionKind::Templates,
    },
    DbCollectionSpec {
        class_uuid: COMMANDS_COLLECTION_CLASS,
        xml_tag: "Command",
        kind: DbCollectionKind::Commands {
            kind: ObjectKind::EnumCommand,
            owner_wrapper: true,
        },
    },
    DbCollectionSpec {
        class_uuid: ENUM_VALUES_COLLECTION_CLASS,
        xml_tag: "EnumValue",
        kind: DbCollectionKind::SimpleInline(ObjectKind::EnumValue),
    },
];

pub const CHILD_XML_ORDER: &[&str] = &["EnumValue", "Form", "Template", "Command"];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Enum,
    base_profile: ProfileId::V8_3_27,
    revision: OWNER_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];

pub const ENUM_VALUE_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::EnumValue,
    base_profile: ProfileId::V8_3_27,
    revision: ENUM_VALUE_REVISIONS[1],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

const ENUM_VALUE_V8_5_1_ADDED: &[DeltaField] = &[DeltaField {
    spec: ENUM_VALUE_COLOR_FIELD,
    xml_anchor: OrderAnchor::AtEnd,
    edt_anchor: Some(OrderAnchor::AtEnd),
}];

pub const ENUM_VALUE_DELTAS: &[ProfileDelta] = &[ProfileDelta {
    profile: ProfileId::V8_5_1,
    revision_override: Some(ENUM_VALUE_REVISIONS[0]),
    added_fields: ENUM_VALUE_V8_5_1_ADDED,
    override_fields: &[],
    compatibility_rules: &[],
}];
