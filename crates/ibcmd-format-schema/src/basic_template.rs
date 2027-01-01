//! Declarative descriptor-only class hierarchy for `BasicTemplate` and owned
//! `Template` (`MdClass.xcore`).
//!
//! Template bodies (MXL / DCS / binary payloads) are out of scope here; this
//! module models only the metadata descriptor record (revisions 2 and 3).

use crate::basic_db_object::{TEMPLATES_COLLECTION_CLASS, enum_field};
use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
    TransientField,
};
use crate::{
    BaseObjectSchema, DeltaField, EnumEntry, FieldId, FieldSpec, ObjectKind, OrderAnchor,
    ProfileDelta, ProfileId, RevisionSpec, SlotAccounting, ValueMap,
};

/// Platform class UUID of owned `Template` collections.
pub const TEMPLATE_CLASS: &str = TEMPLATES_COLLECTION_CLASS;

/// Template types that affect reference discovery are also used by the export index.
pub const SPREADSHEET_DOCUMENT: &str = "SpreadsheetDocument";
pub const DATA_COMPOSITION_SCHEMA: &str = "DataCompositionSchema";

/// `TemplateType` (`SpreadsheetDocument` 0 .. `AddIn` 9).
pub const TEMPLATE_TYPE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some(SPREADSHEET_DOCUMENT),
        edt: Some(SPREADSHEET_DOCUMENT),
    },
    EnumEntry {
        brace: "1",
        xml: Some("BinaryData"),
        edt: Some("BinaryData"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("ActiveDocument"),
        edt: Some("ActiveDocument"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("HTMLDocument"),
        edt: Some("HTMLDocument"),
    },
    EnumEntry {
        brace: "4",
        xml: Some("TextDocument"),
        edt: Some("TextDocument"),
    },
    EnumEntry {
        brace: "5",
        xml: Some("GeographicalSchema"),
        edt: Some("GeographicalSchema"),
    },
    EnumEntry {
        brace: "6",
        xml: Some(DATA_COMPOSITION_SCHEMA),
        edt: Some(DATA_COMPOSITION_SCHEMA),
    },
    EnumEntry {
        brace: "7",
        xml: Some("DataCompositionAppearanceTemplate"),
        edt: Some("DataCompositionAppearanceTemplate"),
    },
    EnumEntry {
        brace: "8",
        xml: Some("GraphicalSchema"),
        edt: Some("GraphicalSchema"),
    },
    EnumEntry {
        brace: "9",
        xml: Some("AddIn"),
        edt: Some("AddIn"),
    },
]);

pub const F_TEMPLATE_TYPE: FieldId = FieldId("BasicTemplate.TemplateType");

pub const F_TEMPLATE: FieldId = FieldId("BasicTemplate.template");
pub const F_SUPPRESS_OBJECT: FieldId = FieldId("BasicTemplate.suppressObject");
const BASIC_TEMPLATE_FIELDS: &[FieldSpec] = &[enum_field(
    F_TEMPLATE_TYPE,
    "84bb2ea5-9bcf-47e8-9d48-1b72249944a9",
    &TEMPLATE_TYPE_VALUES,
    "TemplateType",
    "templateType",
    SPREADSHEET_DOCUMENT,
    SPREADSHEET_DOCUMENT,
)];

const BASIC_TEMPLATE_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_TEMPLATE_TYPE,
];

/// `abstract class BasicTemplate extends MdObject` (descriptor only).
pub const BASIC_TEMPLATE: ClassSchema = ClassSchema {
    class: MdClass::BasicTemplate,
    parents: &[MdClass::MdObject],
    is_abstract: true,
    header: None,
    fields: BASIC_TEMPLATE_FIELDS,
    transient: &[
        TransientField {
            id: F_TEMPLATE,
            property_id: Some("8eb4fad1-1fa6-403e-970f-2c12dbb43e23"),
            edt_tag: "template",
            xml_tag: Some("Template"),
        },
        TransientField {
            id: F_SUPPRESS_OBJECT,
            property_id: Some("07aa73ed-9e65-49c1-a6ca-f852cbb72b3f"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(BASIC_TEMPLATE_XML_ORDER),
    edt_order: None,
};

/// `class Template extends BasicTemplate` (descriptor only).
pub const TEMPLATE: ClassSchema = ClassSchema {
    class: MdClass::Template,
    parents: &[MdClass::BasicTemplate],
    is_abstract: false,
    header: None,
    fields: &[],
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

/// Owned template record `{2, <TemplateType>, <header>}`.
const OWNED_REV_2_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Field(F_TEMPLATE_TYPE),
    SlotAccounting::Header,
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Template,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "2",
        arity: 3,
        slots: OWNED_REV_2_SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

/// 8.5.4 adds the same action as CommonTemplate rev 5, with the owned
/// descriptor's type still preceding its header.
pub const REV_3_SPEC: RevisionSpec = RevisionSpec {
    revision_tag: "3",
    arity: 4,
    slots: &[
        SlotAccounting::RevisionTag,
        SlotAccounting::Field(F_TEMPLATE_TYPE),
        SlotAccounting::Header,
        SlotAccounting::Field(crate::md_object::F_ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR),
    ],
};

const RECORD_REVISIONS: &[RevisionSpec] = &[BASE.revision, REV_3_SPEC];

pub fn record_revision(tag: &str) -> Option<&'static RevisionSpec> {
    RECORD_REVISIONS
        .iter()
        .find(|spec| spec.revision_tag == tag)
}

pub const DELTAS: &[ProfileDelta] = &[ProfileDelta {
    profile: ProfileId::V8_5_4,
    revision_override: Some(REV_3_SPEC),
    added_fields: &[DeltaField {
        spec: crate::md_object::ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR_FIELD,
        xml_anchor: OrderAnchor::After("TemplateType"),
        edt_anchor: None,
    }],
    override_fields: &[],
    compatibility_rules: &[],
}];
