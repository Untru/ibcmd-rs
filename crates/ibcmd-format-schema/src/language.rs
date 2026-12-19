//! Declarative schema and class model for `Language` metadata objects.
//!
//! EDT class hierarchy (`MdClass.xcore`): `Language extends MdObject`.
//! Designer stores each language in `Languages/<Name>.xml` (`<Language uuid="...">`),
//! while EDT embeds languages as repeated `<languages uuid="...">` children inside
//! `Configuration/Configuration.mdo`.
//!
//! The stored descriptor row is `{1,{0,<header>,"<LanguageCode>"},0}`.

use crate::md_object::{ClassSchema, MdClass};
pub use crate::md_object::{F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec, ObjectKind,
    ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting, ValueKind, XmlBinding,
    XmlEmptyStyle,
};

pub const KIND: &str = "Language";
pub const SOURCE_FOLDER: &str = "Languages";

/// Revision tag of the `Language` descriptor record body.
pub const RECORD_REVISION_TAG: &str = "0";

pub const F_LANGUAGE_CODE: FieldId = FieldId("Language.LanguageCode");

const LANGUAGE_CODE_FIELD: FieldSpec = FieldSpec {
    id: F_LANGUAGE_CODE,
    property_id: Some("4b2a2bcf-a845-41ba-a03d-05b09a2c6c11"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::Str,
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "LanguageCode",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "languageCode",
        implicit_default: None,
        list_mode: EdtListMode::None,
    }),
    si: None,
};

/// Own persisted fields of `Language`; header fields are inherited from `MdObject`.
const OWN_FIELDS: &[FieldSpec] = &[LANGUAGE_CODE_FIELD];

/// Class descriptor: `Language extends MdObject`.
pub const LANGUAGE: ClassSchema = ClassSchema {
    class: MdClass::Language,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

/// Inner payload `{0,<header>,"<LanguageCode>"}`.
const REV_0_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_LANGUAGE_CODE),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Language,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: RECORD_REVISION_TAG,
        arity: 3,
        slots: REV_0_SLOTS,
    },
    // Fields come from the EDT class hierarchy in `ResolvedSchema::resolve`.
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

/// `Language` wire layout is identical across `8.3.27`, `8.5.1`, and `8.5.4`.
pub const DELTAS: &[ProfileDelta] = &[];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_class_inherits_md_object_and_has_single_field_source() {
        assert_eq!(LANGUAGE.parents, &[MdClass::MdObject]);
        assert_eq!(LANGUAGE.fields.len(), 1);
        assert!(BASE.fields.is_empty());
        let resolved = crate::ResolvedSchema::resolve(ObjectKind::Language, ProfileId::V8_3_27);
        assert_eq!(resolved.fields.len(), 5 + OWN_FIELDS.len());
        assert_eq!(
            resolved
                .field_by_property_id("4b2a2bcf-a845-41ba-a03d-05b09a2c6c11")
                .map(|f| f.id),
            Some(F_LANGUAGE_CODE)
        );
        assert_eq!(RECORD_REVISION_TAG, "0");
    }
}
