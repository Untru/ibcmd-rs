//! Declarative schema and class model for `Role` metadata objects.
//!
//! EDT class hierarchy (`MdClass.xcore`): `Role extends MdObject`.
//! All persisted descriptor fields are inherited from `MdObject`; `rights` and
//! `suppressObject` are transient `@ExternalProperty` fields (rights live in
//! `<uuid>.0` / `Ext/Rights.xml`).
//!
//! The stored descriptor row is `{1,{6,<header>,b1,b2,b3},0}`.
//!
//! Revision `6` is unchanged from 8.3.27 through 8.5.4. The three trailing
//! values are platform-internal booleans, not metadata properties and not
//! part of Designer XML or EDT. The 8.3.27 and 8.5.4 readers accept all three
//! from revision `6` (older revisions defaulted the third one). The canonical
//! writer defaults are `1,0,0`; non-default triples decoded from stored rows
//! are preserved in [`F_ROLE_INTERNAL_FLAG_1`], [`F_ROLE_INTERNAL_FLAG_2`],
//! and [`F_ROLE_INTERNAL_FLAG_3`] so a row round-trips without losing them.

use crate::md_object::{ClassSchema, MdClass, TransientField};
pub use crate::md_object::{F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM};
use crate::{
    BaseObjectSchema, BraceSlot, FieldId, FieldSpec, ObjectKind, ProfileDelta, ProfileId,
    RevisionSpec, SchemaRevision, SlotAccounting, ValueKind, XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "Role";
pub const SOURCE_FOLDER: &str = "Roles";

/// Revision tag of the `Role` descriptor record body.
pub const RECORD_REVISION_TAG: &str = "6";

pub const F_ROLE_RIGHTS: FieldId = FieldId("Role.rights");
pub const F_ROLE_SUPPRESS_OBJECT: FieldId = FieldId("Role.suppressObject");

/// Platform-internal revision-6 booleans after the header. They have no
/// metadata property name, XML tag, or EDT binding; they are only carried so
/// stored Role rows with non-default values round-trip exactly.
pub const F_ROLE_INTERNAL_FLAG_1: FieldId = FieldId("Role.internalFlag1");
pub const F_ROLE_INTERNAL_FLAG_2: FieldId = FieldId("Role.internalFlag2");
pub const F_ROLE_INTERNAL_FLAG_3: FieldId = FieldId("Role.internalFlag3");

const fn internal_flag_field(id: FieldId, xml_tag: &'static str) -> FieldSpec {
    FieldSpec {
        id,
        property_id: None,
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: xml_tag,
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: None,
        si: None,
    }
}

const INTERNAL_FLAG_FIELDS: &[FieldSpec] = &[
    internal_flag_field(F_ROLE_INTERNAL_FLAG_1, "RoleInternalFlag1"),
    internal_flag_field(F_ROLE_INTERNAL_FLAG_2, "RoleInternalFlag2"),
    internal_flag_field(F_ROLE_INTERNAL_FLAG_3, "RoleInternalFlag3"),
];

/// Designer XML properties of `Role` are exclusively the inherited
/// `MdObject` fields; the internal revision-6 flags are never XML properties.
const ROLE_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
];

/// EDT `.mdo` properties of `Role` are exclusively the inherited `MdObject`
/// fields; the internal revision-6 flags are never EDT properties.
const ROLE_EDT_ORDER: &[FieldId] = &[
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_OBJECT_BELONGING,
    F_EXTENDED_OBJECT,
];

/// Class descriptor: `Role extends MdObject`.
pub const ROLE: ClassSchema = ClassSchema {
    class: MdClass::Role,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: INTERNAL_FLAG_FIELDS,
    transient: &[
        TransientField {
            id: F_ROLE_RIGHTS,
            property_id: Some("3245b9fe-57f9-43dc-9c11-030f0617ce16"),
            edt_tag: "rights",
            xml_tag: Some("Rights"),
        },
        TransientField {
            id: F_ROLE_SUPPRESS_OBJECT,
            property_id: Some("495795cf-08ed-4bce-a9cf-04aa58335631"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(ROLE_XML_ORDER),
    edt_order: Some(ROLE_EDT_ORDER),
};

/// Revision-6 inner payload `{6,<header>,b1,b2,b3}`. All three trailing
/// values are booleans written and read by the platform on revision 6; the
/// canonical defaults are `1,0,0` and non-default stored triples are carried
/// through the hidden Role fields by the row codec.
const REV_6_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::IgnoredWithDefault("1"),
    SlotAccounting::IgnoredWithDefault("0"),
    SlotAccounting::IgnoredWithDefault("0"),
];

pub const REV_6_SPEC: RevisionSpec = RevisionSpec {
    revision_tag: RECORD_REVISION_TAG,
    arity: 5,
    slots: REV_6_SLOTS,
};

/// Trailing revision-6 flags in wire order with their canonical defaults.
pub const INTERNAL_FLAGS: [(FieldId, bool); 3] = [
    (F_ROLE_INTERNAL_FLAG_1, true),
    (F_ROLE_INTERNAL_FLAG_2, false),
    (F_ROLE_INTERNAL_FLAG_3, false),
];
pub const INTERNAL_FLAGS_START: usize = REV_6_SPEC.arity - INTERNAL_FLAGS.len();

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Role,
    base_profile: ProfileId::V8_3_27,
    revision: REV_6_SPEC,
    // Fields come from the EDT class hierarchy in `ResolvedSchema::resolve`.
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

/// `Role` revision 6 and its three trailing booleans are identical across
/// `8.3.27`, `8.5.1`, and `8.5.4`; only the shared MdObject header changes.
pub const DELTAS: &[ProfileDelta] = &[];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_class_inherits_md_object_and_marks_rights_transient() {
        assert_eq!(ROLE.parents, &[MdClass::MdObject]);
        assert_eq!(ROLE.fields.len(), 3);
        assert!(BASE.fields.is_empty());
        let transient: Vec<(&str, Option<&str>, Option<&str>)> = ROLE
            .transient
            .iter()
            .map(|f| (f.edt_tag, f.xml_tag, f.property_id))
            .collect();
        assert_eq!(
            transient,
            vec![
                (
                    "rights",
                    Some("Rights"),
                    Some("3245b9fe-57f9-43dc-9c11-030f0617ce16"),
                ),
                (
                    "suppressObject",
                    None,
                    Some("495795cf-08ed-4bce-a9cf-04aa58335631"),
                ),
            ]
        );
        let resolved = crate::ResolvedSchema::resolve(ObjectKind::Role, ProfileId::V8_3_27);
        assert_eq!(resolved.fields.len(), 5 + ROLE.fields.len());
        assert_eq!(
            resolved
                .xml_fields_in_order()
                .iter()
                .map(|f| f.xml.tag)
                .collect::<Vec<_>>(),
            vec![
                "ObjectBelonging",
                "Name",
                "Synonym",
                "Comment",
                "ExtendedConfigurationObject"
            ]
        );
        assert!(
            resolved
                .xml_fields_in_order()
                .iter()
                .all(|f| !f.xml.tag.starts_with("RoleInternalFlag"))
        );
        for tag in [
            "RoleInternalFlag1",
            "RoleInternalFlag2",
            "RoleInternalFlag3",
        ] {
            assert!(resolved.field_by_xml(tag).is_none(), "{tag}");
        }
        assert_eq!(resolved.revision.arity, 5);
        assert_eq!(resolved.revision.revision_tag, "6");
        for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1, ProfileId::V8_5_4] {
            let resolved = crate::ResolvedSchema::resolve(ObjectKind::Role, profile);
            assert_eq!(resolved.revision.revision_tag, "6");
            assert_eq!(resolved.revision.arity, 5);
            assert_eq!(resolved.revision.slots, REV_6_SPEC.slots);
            assert!(
                resolved
                    .xml_fields_in_order()
                    .iter()
                    .all(|f| !f.xml.tag.starts_with("RoleInternalFlag"))
            );
            assert!(
                resolved
                    .edt_fields_in_order()
                    .iter()
                    .all(|f| f.edt.is_some() && !f.id.0.starts_with("Role.internalFlag"))
            );
        }
    }
}
