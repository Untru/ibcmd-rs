//! Declarative schema and class model for `Role` metadata objects.
//!
//! EDT class hierarchy (`MdClass.xcore`): `Role extends MdObject`.
//! All persisted descriptor fields are inherited from `MdObject`; `rights` and
//! `suppressObject` are transient `@ExternalProperty` fields (rights live in
//! `<uuid>.0` / `Ext/Rights.xml`).
//!
//! The stored descriptor row is `{1,{6,<header>,1,0,0},0}`.

use crate::md_object::{ClassSchema, MdClass, TransientField};
pub use crate::md_object::{F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM};
use crate::{
    BaseObjectSchema, FieldId, ObjectKind, ProfileDelta, ProfileId, RevisionSpec, SlotAccounting,
};

pub const KIND: &str = "Role";
pub const SOURCE_FOLDER: &str = "Roles";

/// Revision tag of the `Role` descriptor record body.
pub const RECORD_REVISION_TAG: &str = "6";

pub const F_ROLE_RIGHTS: FieldId = FieldId("Role.rights");
pub const F_ROLE_SUPPRESS_OBJECT: FieldId = FieldId("Role.suppressObject");

/// Class descriptor: `Role extends MdObject`.
pub const ROLE: ClassSchema = ClassSchema {
    class: MdClass::Role,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: &[],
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
    xml_order: None,
    edt_order: None,
};

/// Canonical inner payload `{6,<header>,1,0,0}` inside `{1,<payload>,0}`.
const REV_6_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::ConstDefault("1"),
    SlotAccounting::ConstDefault("0"),
    SlotAccounting::ConstDefault("0"),
];

/// Alternate observed inner payload `{6,<header>,1,0,1}` (decode-only).
const REV_6_ALT_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::ConstDefault("1"),
    SlotAccounting::ConstDefault("0"),
    SlotAccounting::ConstDefault("1"),
];

pub const REV_6_SPEC: RevisionSpec = RevisionSpec {
    revision_tag: RECORD_REVISION_TAG,
    arity: 5,
    slots: REV_6_SLOTS,
};

/// Observed historical/alternate trailing flag `1` in slot 4; canonical write
/// always emits `0`.
pub const REV_6_ALT_SPEC: RevisionSpec = RevisionSpec {
    revision_tag: RECORD_REVISION_TAG,
    arity: 5,
    slots: REV_6_ALT_SLOTS,
};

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

pub const DELTAS: &[ProfileDelta] = &[];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_class_inherits_md_object_and_marks_rights_transient() {
        assert_eq!(ROLE.parents, &[MdClass::MdObject]);
        assert!(ROLE.fields.is_empty());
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
        assert_eq!(resolved.fields.len(), 5);
    }
}
