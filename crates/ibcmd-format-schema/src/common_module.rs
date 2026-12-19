//! Declarative schema and class model for `CommonModule` metadata objects.
//!
//! This module is the single source of truth for the `CommonModule` class:
//! the class inherits `MdObject` header fields from `md_object` and declares
//! only its own properties. The brace/XML/EDT wire layout references the same
//! `FieldSpec` constants; there is no second flat property table.

use crate::md_object::{ClassSchema, MdClass};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, EnumEntry, FieldId, FieldSpec,
    ObjectKind, ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting, ValueKind,
    ValueMap, XmlBinding, XmlEmptyStyle,
};

/// Metadata kind and source folder of `CommonModule`.
pub const KIND: &str = "CommonModule";
pub const SOURCE_FOLDER: &str = "CommonModules";

/// Revision tag of the `CommonModule` descriptor record body.
pub const RECORD_REVISION_TAG: &str = "12";

/// Properties omitted from the adopted-object XML projection.
pub const ADOPTED_OMITTED_PROPERTIES: &[&str] = &["Privileged"];

/// Default property values that must still be serialized on adopted objects
/// even when the source XML omitted them.
pub const ADOPTED_DEFAULT_PROPERTIES: &[(&str, &str)] = &[("ReturnValuesReuse", "DontUse")];

pub const F_GLOBAL: FieldId = FieldId("CommonModule.Global");
pub const F_CLIENT_MANAGED_APPLICATION: FieldId = FieldId("CommonModule.ClientManagedApplication");
pub const F_SERVER: FieldId = FieldId("CommonModule.Server");
pub const F_EXTERNAL_CONNECTION: FieldId = FieldId("CommonModule.ExternalConnection");
pub const F_CLIENT_ORDINARY_APPLICATION: FieldId =
    FieldId("CommonModule.ClientOrdinaryApplication");
pub const F_SERVER_CALL: FieldId = FieldId("CommonModule.ServerCall");
pub const F_PRIVILEGED: FieldId = FieldId("CommonModule.Privileged");
pub const F_RETURN_VALUES_REUSE: FieldId = FieldId("CommonModule.ReturnValuesReuse");

pub const RETURN_VALUES_REUSE: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("DontUse"),
        edt: Some("DontUse"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("DuringRequest"),
        edt: Some("DuringRequest"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("DuringSession"),
        edt: Some("DuringSession"),
    },
]);

const fn bool_field(
    id: FieldId,
    slot: usize,
    xml_tag: &'static str,
    edt_tag: &'static str,
) -> FieldSpec {
    FieldSpec {
        id,
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(slot),
        xml: XmlBinding {
            tag: xml_tag,
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: edt_tag,
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    }
}

const GLOBAL_FIELD: FieldSpec = bool_field(F_GLOBAL, 6, "Global", "global");
const CLIENT_MANAGED_APPLICATION_FIELD: FieldSpec = bool_field(
    F_CLIENT_MANAGED_APPLICATION,
    7,
    "ClientManagedApplication",
    "clientManagedApplication",
);
const SERVER_FIELD: FieldSpec = bool_field(F_SERVER, 3, "Server", "server");
const EXTERNAL_CONNECTION_FIELD: FieldSpec = bool_field(
    F_EXTERNAL_CONNECTION,
    4,
    "ExternalConnection",
    "externalConnection",
);
const CLIENT_ORDINARY_APPLICATION_FIELD: FieldSpec = bool_field(
    F_CLIENT_ORDINARY_APPLICATION,
    2,
    "ClientOrdinaryApplication",
    "clientOrdinaryApplication",
);
const SERVER_CALL_FIELD: FieldSpec = bool_field(F_SERVER_CALL, 9, "ServerCall", "serverCall");
const PRIVILEGED_FIELD: FieldSpec = bool_field(F_PRIVILEGED, 5, "Privileged", "privileged");

const RETURN_VALUES_REUSE_FIELD: FieldSpec = FieldSpec {
    id: F_RETURN_VALUES_REUSE,
    since: SchemaRevision::V3,
    value_kind: ValueKind::Enum(&RETURN_VALUES_REUSE),
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::Tuple(8),
    xml: XmlBinding {
        tag: "ReturnValuesReuse",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: Some("DontUse"),
    },
    edt: Some(EdtBinding {
        tag: "returnValuesReuse",
        implicit_default: Some("DontUse"),
        list_mode: EdtListMode::None,
    }),
    si: None,
};

/// Own persisted fields of `CommonModule`; header fields are inherited from
/// `MdObject`.
const OWN_FIELDS: &[FieldSpec] = &[
    GLOBAL_FIELD,
    CLIENT_MANAGED_APPLICATION_FIELD,
    SERVER_FIELD,
    EXTERNAL_CONNECTION_FIELD,
    CLIENT_ORDINARY_APPLICATION_FIELD,
    SERVER_CALL_FIELD,
    PRIVILEGED_FIELD,
    RETURN_VALUES_REUSE_FIELD,
];

/// Class descriptor: `CommonModule extends MdObject`.
pub const COMMON_MODULE: ClassSchema = ClassSchema {
    class: MdClass::CommonModule,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[],
    xml_order: None,
    edt_order: None,
};

/// Inner payload `{12,<header>,ordinary,server,external,privileged,global,managed,reuse,server_call}`.
const REV_12_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_CLIENT_ORDINARY_APPLICATION),
    SlotAccounting::Field(F_SERVER),
    SlotAccounting::Field(F_EXTERNAL_CONNECTION),
    SlotAccounting::Field(F_PRIVILEGED),
    SlotAccounting::Field(F_GLOBAL),
    SlotAccounting::Field(F_CLIENT_MANAGED_APPLICATION),
    SlotAccounting::Field(F_RETURN_VALUES_REUSE),
    SlotAccounting::Field(F_SERVER_CALL),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::CommonModule,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: RECORD_REVISION_TAG,
        arity: 10,
        slots: REV_12_SLOTS,
    },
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
    fn common_module_class_has_single_field_source() {
        assert_eq!(COMMON_MODULE.parents, &[MdClass::MdObject]);
        assert_eq!(COMMON_MODULE.fields.len(), 8);
        assert!(BASE.fields.is_empty());
        let resolved = crate::ResolvedSchema::resolve(ObjectKind::CommonModule, ProfileId::V8_3_27);
        assert_eq!(resolved.fields.len(), 5 + OWN_FIELDS.len());
        for own in OWN_FIELDS {
            assert!(resolved.field(own.id).is_some());
        }
        assert_eq!(RECORD_REVISION_TAG, "12");
    }
}
