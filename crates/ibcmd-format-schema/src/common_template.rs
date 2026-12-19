//! Declarative schema and class model for `CommonTemplate` metadata objects.
//!
//! EDT class hierarchy (`MdClass.xcore`):
//! `BasicTemplate extends MdObject` -> `CommonTemplate extends BasicTemplate`.
//! Only the descriptor (`TemplateType` + `MdObject` header) is modeled here;
//! template bodies (`<uuid>.0` / `Ext/Template.*`) live outside the descriptor.
//!
//! Stored descriptor revisions:
//! - rev `4` (8.3.27 / 8.5.1 canonical): `{1,{4,<header>,<TemplateType>},0}`
//! - rev `5` (8.5.4): `{1,{5,<header>,<TemplateType>,1},0}`

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, EnumEntry, FieldId, FieldSpec,
    ObjectKind, ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting, ValueKind,
    ValueMap, XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "CommonTemplate";
pub const SOURCE_FOLDER: &str = "CommonTemplates";

/// Canonical revision tag of the `CommonTemplate` descriptor record body.
pub const RECORD_REVISION_TAG: &str = "4";

pub const F_TEMPLATE_TYPE: FieldId = FieldId("BasicTemplate.TemplateType");
pub const F_TEMPLATE: FieldId = FieldId("BasicTemplate.template");
pub const F_SUPPRESS_OBJECT: FieldId = FieldId("BasicTemplate.suppressObject");

/// Closed `TemplateType` enumeration matching `MdClass.xcore` and 1C wire codes.
pub const TEMPLATE_TYPE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("SpreadsheetDocument"),
        edt: Some("SpreadsheetDocument"),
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
        xml: Some("DataCompositionSchema"),
        edt: Some("DataCompositionSchema"),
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

const TEMPLATE_TYPE_FIELD: FieldSpec = FieldSpec {
    id: F_TEMPLATE_TYPE,
    property_id: Some("84bb2ea5-9bcf-47e8-9d48-1b72249944a9"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::Enum(&TEMPLATE_TYPE_VALUES),
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "TemplateType",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: Some("SpreadsheetDocument"),
    },
    edt: Some(EdtBinding {
        tag: "templateType",
        implicit_default: Some("SpreadsheetDocument"),
        list_mode: EdtListMode::None,
    }),
    si: None,
};

/// Abstract base `BasicTemplate extends MdObject`.
pub const BASIC_TEMPLATE: ClassSchema = ClassSchema {
    class: MdClass::BasicTemplate,
    parents: &[MdClass::MdObject],
    is_abstract: true,
    header: None,
    fields: &[TEMPLATE_TYPE_FIELD],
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
    xml_order: None,
    edt_order: None,
};

/// Concrete `CommonTemplate extends BasicTemplate`.
pub const COMMON_TEMPLATE: ClassSchema = ClassSchema {
    class: MdClass::CommonTemplate,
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

/// Canonical rev `4` payload `{4,<header>,<TemplateType>}`.
const REV_4_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_TEMPLATE_TYPE),
];

/// Platform 8.5.4 rev `5` payload `{5,<header>,<TemplateType>,1}`.
const REV_5_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_TEMPLATE_TYPE),
    SlotAccounting::ConstDefault("1"),
];

pub const REV_4_SPEC: RevisionSpec = RevisionSpec {
    revision_tag: RECORD_REVISION_TAG,
    arity: 3,
    slots: REV_4_SLOTS,
};

pub const REV_5_SPEC: RevisionSpec = RevisionSpec {
    revision_tag: "5",
    arity: 4,
    slots: REV_5_SLOTS,
};

pub const RECORD_REVISIONS: &[RevisionSpec] = &[REV_4_SPEC, REV_5_SPEC];

pub fn record_revision(tag: &str) -> Option<&'static RevisionSpec> {
    RECORD_REVISIONS
        .iter()
        .find(|spec| spec.revision_tag == tag)
}

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::CommonTemplate,
    base_profile: ProfileId::V8_3_27,
    revision: REV_4_SPEC,
    // Fields come from the EDT class hierarchy in `ResolvedSchema::resolve`.
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_template_inherits_basic_template_and_md_object() {
        assert_eq!(COMMON_TEMPLATE.parents, &[MdClass::BasicTemplate]);
        assert!(COMMON_TEMPLATE.fields.is_empty());
        assert!(BASE.fields.is_empty());
        let resolved =
            crate::ResolvedSchema::resolve(ObjectKind::CommonTemplate, ProfileId::V8_3_27);
        assert_eq!(resolved.fields.len(), 6);
        assert_eq!(
            resolved
                .field_by_property_id("84bb2ea5-9bcf-47e8-9d48-1b72249944a9")
                .map(|f| f.id),
            Some(F_TEMPLATE_TYPE)
        );
        assert_eq!(TEMPLATE_TYPE_VALUES.entries.len(), 10);
        assert_eq!(record_revision("4"), Some(&REV_4_SPEC));
        assert_eq!(record_revision("5"), Some(&REV_5_SPEC));
    }
}
