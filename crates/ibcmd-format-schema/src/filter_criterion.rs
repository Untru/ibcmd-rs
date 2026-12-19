//! Declarative format schema for `FilterCriterion` (`FilterCriterion extends MdObject`).
//!
//! Native brace row:
//! `{1, {14, <Manager ids>, <List ids>, {2, <md_header>, <Type>}, <Content>, <UseStandardCommands>, <DefaultForm>, <AuxiliaryForm>, <ListPresentation>, <ExtendedListPresentation>, <Explanation>}, 2, {00867c40-..., <forms>}, {23fa3b84-..., <commands>}}`.

use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
    TransientField,
};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec,
    InlineChildCollectionSpec, ObjectKind, ProducedTypeSpec, ProfileDelta, ProfileId, RevisionSpec,
    SchemaRevision, SlotAccounting, ValueKind, XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "FilterCriterion";
pub const CLASS_ID: &str = "3e7bfcc0-067d-11d6-a3c7-0050bae0a776";
pub const FORMS_COLLECTION_ID: &str = "00867c40-06b1-11d6-a3c7-0050bae0a776";
pub const COMMANDS_COLLECTION_ID: &str = "23fa3b84-220a-40e9-8331-e588bed87f7d";

pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "FilterCriterionManager",
        edt_tag: "managerType",
    },
    ProducedTypeSpec {
        category: "List",
        designer_type_prefix: "FilterCriterionList",
        edt_tag: "listType",
    },
];

pub const INLINE_CHILDREN: &[InlineChildCollectionSpec] = &[InlineChildCollectionSpec {
    kind: ObjectKind::FilterCriterionCommand,
    collection_class: COMMANDS_COLLECTION_ID,
    xml_tag: "Command",
    edt_tag: "commands",
}];

pub const F_TYPE: FieldId = FieldId("FilterCriterion.Type");
pub const F_USE_STANDARD_COMMANDS: FieldId = FieldId("FilterCriterion.UseStandardCommands");
pub const F_CONTENT: FieldId = FieldId("FilterCriterion.Content");
pub const F_DEFAULT_FORM: FieldId = FieldId("FilterCriterion.DefaultForm");
pub const F_AUXILIARY_FORM: FieldId = FieldId("FilterCriterion.AuxiliaryForm");
pub const F_LIST_PRESENTATION: FieldId = FieldId("FilterCriterion.ListPresentation");
pub const F_EXTENDED_LIST_PRESENTATION: FieldId =
    FieldId("FilterCriterion.ExtendedListPresentation");
pub const F_EXPLANATION: FieldId = FieldId("FilterCriterion.Explanation");

const OWN_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_TYPE,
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
        id: F_USE_STANDARD_COMMANDS,
        property_id: Some("d7be18bc-9899-48dd-8100-92dafc4dedea"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "UseStandardCommands",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "useStandardCommands",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_CONTENT,
        property_id: Some("e1e8ea40-0906-11d6-a3c7-0050bae0a776"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRefList {
            expected_kind: None,
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Content",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "content",
            implicit_default: None,
            list_mode: EdtListMode::RepeatedSibling,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DEFAULT_FORM,
        property_id: Some("3e8c558e-64b4-405d-8ad3-7faf63b866ba"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRef {
            expected_kind: None,
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "DefaultForm",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "defaultForm",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_AUXILIARY_FORM,
        property_id: Some("2b017861-cb7f-449d-812a-3bd6a81b0177"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRef {
            expected_kind: None,
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "AuxiliaryForm",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "auxiliaryForm",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_LIST_PRESENTATION,
        property_id: Some("b894dce6-9f10-45d6-958f-45993525a044"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "ListPresentation",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "listPresentation",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_EXTENDED_LIST_PRESENTATION,
        property_id: Some("97f5ad64-29e4-410f-8ead-ec0dd5c5e58d"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "ExtendedListPresentation",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "extendedListPresentation",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_EXPLANATION,
        property_id: Some("719346a1-02d5-4311-a141-4d22470a7ac3"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Explanation",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "explanation",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

const XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_TYPE,
    F_USE_STANDARD_COMMANDS,
    F_CONTENT,
    F_DEFAULT_FORM,
    F_AUXILIARY_FORM,
    F_LIST_PRESENTATION,
    F_EXTENDED_LIST_PRESENTATION,
    F_EXPLANATION,
];

pub const FILTER_CRITERION: ClassSchema = ClassSchema {
    class: MdClass::FilterCriterion,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("FilterCriterion.ManagerModule"),
            property_id: Some("d1b64a2c-8078-4982-8190-8f81aefda192"),
            edt_tag: "managerModule",
            xml_tag: Some("ManagerModule"),
        },
        TransientField {
            id: FieldId("FilterCriterion.SuppressObject"),
            property_id: Some("75c3a1bd-a970-4cfe-bcc8-3e7f94d3142d"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: PRODUCED_TYPES,
    inline_children: INLINE_CHILDREN,
    xml_order: Some(XML_ORDER),
    edt_order: None,
};

const SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::GeneratedTypeId("Manager"),
    SlotAccounting::GeneratedValueId("Manager"),
    SlotAccounting::GeneratedTypeId("List"),
    SlotAccounting::GeneratedValueId("List"),
    SlotAccounting::TypedHeader(F_TYPE),
    SlotAccounting::Field(F_CONTENT),
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),
    SlotAccounting::Field(F_DEFAULT_FORM),
    SlotAccounting::Field(F_AUXILIARY_FORM),
    SlotAccounting::Field(F_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXTENDED_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXPLANATION),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::FilterCriterion,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "14",
        arity: 13,
        slots: SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
