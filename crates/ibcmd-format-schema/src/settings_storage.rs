//! Declarative format schema for `SettingsStorage` (`SettingsStorage extends MdObject`).
//!
//! Native brace row:
//! `{1, {2, {0, <md_header>}, <Manager TypeId>, <Manager ValueId>, DefaultLoadForm, DefaultSaveForm, AuxiliaryLoadForm, AuxiliarySaveForm}, 2, {3daea016-..., <templates>}, {b8533c0c-..., <forms>}}`.

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec, ObjectKind,
    ProducedTypeSpec, ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting,
    ValueKind, XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "SettingsStorage";
pub const CLASS_ID: &str = "46b4cd97-fd13-4eaa-aba2-3bddd7699218";
pub const TEMPLATES_COLLECTION_ID: &str = "3daea016-69b7-4ed4-9453-127911372fe6";
pub const FORMS_COLLECTION_ID: &str = "b8533c0c-2342-4db3-91a2-c2b08cbf6b23";

pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[ProducedTypeSpec {
    category: "Manager",
    designer_type_prefix: "SettingsStorageManager",
    edt_tag: "managerType",
}];

pub const F_DEFAULT_SAVE_FORM: FieldId = FieldId("SettingsStorage.DefaultSaveForm");
pub const F_DEFAULT_LOAD_FORM: FieldId = FieldId("SettingsStorage.DefaultLoadForm");
pub const F_AUXILIARY_SAVE_FORM: FieldId = FieldId("SettingsStorage.AuxiliarySaveForm");
pub const F_AUXILIARY_LOAD_FORM: FieldId = FieldId("SettingsStorage.AuxiliaryLoadForm");

const OWN_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_DEFAULT_SAVE_FORM,
        property_id: Some("f5094eee-42ee-4e29-8536-a6f06f20b66a"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRef {
            expected_kind: None,
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "DefaultSaveForm",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "defaultSaveForm",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DEFAULT_LOAD_FORM,
        property_id: Some("48fe5600-73bd-42d1-9c4f-de6647049f4a"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRef {
            expected_kind: None,
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "DefaultLoadForm",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "defaultLoadForm",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_AUXILIARY_SAVE_FORM,
        property_id: Some("7cb99c54-28fe-422e-9c07-1262b43e3bf4"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRef {
            expected_kind: None,
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "AuxiliarySaveForm",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "auxiliarySaveForm",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_AUXILIARY_LOAD_FORM,
        property_id: Some("8993266c-719b-4ad0-ae5f-b86bd62a09c6"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRef {
            expected_kind: None,
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "AuxiliaryLoadForm",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "auxiliaryLoadForm",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

pub const SETTINGS_STORAGE: ClassSchema = ClassSchema {
    class: MdClass::SettingsStorage,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("SettingsStorage.ManagerModule"),
            property_id: Some("0c8cad23-bf8c-468e-b49e-12f1927c048b"),
            edt_tag: "managerModule",
            xml_tag: Some("ManagerModule"),
        },
        TransientField {
            id: FieldId("SettingsStorage.SuppressObject"),
            property_id: Some("8f2de2ee-c1b1-4832-b675-75c9f07c01f7"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

const SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::WrappedHeader,
    SlotAccounting::GeneratedTypeId("Manager"),
    SlotAccounting::GeneratedValueId("Manager"),
    SlotAccounting::Field(F_DEFAULT_LOAD_FORM),
    SlotAccounting::Field(F_DEFAULT_SAVE_FORM),
    SlotAccounting::Field(F_AUXILIARY_LOAD_FORM),
    SlotAccounting::Field(F_AUXILIARY_SAVE_FORM),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::SettingsStorage,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "2",
        arity: 8,
        slots: SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
