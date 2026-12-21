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

pub use crate::basic_template::{
    BASIC_TEMPLATE, F_SUPPRESS_OBJECT, F_TEMPLATE, F_TEMPLATE_TYPE, TEMPLATE_TYPE_VALUES,
};
use crate::md_object::{ClassSchema, MdClass};
use crate::{
    BaseObjectSchema, DeltaField, ObjectKind, OrderAnchor, ProfileDelta, ProfileId, RevisionSpec,
    SlotAccounting,
};
pub const KIND: &str = "CommonTemplate";
pub const SOURCE_FOLDER: &str = "CommonTemplates";

/// Canonical revision tag of the `CommonTemplate` descriptor record body.
pub const RECORD_REVISION_TAG: &str = "4";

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
    SlotAccounting::Field(crate::md_object::F_ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR),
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

pub const DELTAS: &[ProfileDelta] = &[ProfileDelta {
    profile: ProfileId::V8_5_4,
    revision_override: Some(REV_5_SPEC),
    added_fields: &[DeltaField {
        spec: crate::md_object::ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR_FIELD,
        xml_anchor: OrderAnchor::After("TemplateType"),
        edt_anchor: None,
    }],
    override_fields: &[],
    compatibility_rules: &[],
}];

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
