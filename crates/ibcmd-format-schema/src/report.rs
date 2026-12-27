//! Declarative format schema for `Report` and `ExternalReport` (`MdClass.xcore`).
//!
//! - `class Report extends MdObject, FieldSource, StandardCommandSource`
//! - `class ExternalReport extends MdObject, FieldSource`
//!
//! Managed form bodies and DCS template bodies are out of scope; this module
//! models the object descriptor records (`Report` rev 19/20, `ExternalReport`
//! rev 4/5).

use crate::basic_db_object::{
    AUXILIARY_FORM_FIELD, DEFAULT_FORM_FIELD, DbCollectionKind, DbCollectionSpec,
    EXPLANATION_FIELD, EXTENDED_PRESENTATION_FIELD, F_AUXILIARY_FORM, F_DEFAULT_FORM,
    F_EXPLANATION, F_EXTENDED_PRESENTATION, F_INCLUDE_HELP_IN_CONTENTS, F_USE_STANDARD_COMMANDS,
    INCLUDE_HELP_IN_CONTENTS_FIELD, TEMPLATES_COLLECTION_CLASS, USE_STANDARD_COMMANDS_FIELD,
    ref_field,
};
use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
    TransientField,
};
use crate::{
    BaseObjectSchema, DeltaField, FieldId, FieldSpec, ObjectKind, OrderAnchor, ProducedTypeSpec,
    ProfileDelta, ProfileId, RevisionSpec, SlotAccounting,
};

pub const KIND: &str = "Report";
pub const SOURCE_FOLDER: &str = "Reports";
pub const CLASS_UUID: &str = "631b75a0-29e2-11d6-a3c7-0050bae0a776";

pub const EXTERNAL_KIND: &str = "ExternalReport";
pub const EXTERNAL_CLASS_UUID: &str = "e41aff26-25cf-4bb6-b6c1-3f478a75f374";

pub const ATTRIBUTES_COLLECTION_CLASS: &str = "7e7123e0-29e2-11d6-a3c7-0050bae0a776";
pub const FORMS_COLLECTION_CLASS: &str = "a3b368c0-29e2-11d6-a3c7-0050bae0a776";
pub const TABULAR_SECTIONS_COLLECTION_CLASS: &str = "b077d780-29e2-11d6-a3c7-0050bae0a776";
pub const TABULAR_SECTION_ATTRIBUTES_COLLECTION_CLASS: &str =
    "c339c860-29e2-11d6-a3c7-0050bae0a776";
pub const COMMANDS_COLLECTION_CLASS: &str = "e7ff38c0-ec3c-47a0-ae90-20c73ca72246";

pub const F_MAIN_DATA_COMPOSITION_SCHEMA: FieldId = FieldId("Report.MainDataCompositionSchema");
pub const F_MAIN_ANALYTICS_SYSTEM_SCHEMA: FieldId = FieldId("Report.MainAnalyticsSystemSchema");
pub const F_DEFAULT_SETTINGS_FORM: FieldId = FieldId("Report.DefaultSettingsForm");
pub const F_AUXILIARY_SETTINGS_FORM: FieldId = FieldId("Report.AuxiliarySettingsForm");
pub const F_DEFAULT_VARIANT_FORM: FieldId = FieldId("Report.DefaultVariantForm");
pub const F_AUXILIARY_VARIANT_FORM: FieldId = FieldId("Report.AuxiliaryVariantForm");
pub const F_VARIANTS_STORAGE: FieldId = FieldId("Report.VariantsStorage");
pub const F_SETTINGS_STORAGE: FieldId = FieldId("Report.SettingsStorage");

pub const AUXILIARY_VARIANT_FORM_FIELD: FieldSpec = FieldSpec {
    min_profile: ProfileId::V8_5_1,
    ..ref_field(
        F_AUXILIARY_VARIANT_FORM,
        "1831ac47-f9ec-4720-919a-480f5a5c874d",
        None,
        "AuxiliaryVariantForm",
        "auxiliaryVariantForm",
    )
};

pub const MAIN_ANALYTICS_SYSTEM_SCHEMA_FIELD: FieldSpec = FieldSpec {
    id: F_MAIN_ANALYTICS_SYSTEM_SCHEMA,
    property_id: None,
    since: crate::SchemaRevision::V3,
    value_kind: crate::ValueKind::DesignTimeRef {
        expected_kind: None,
    },
    min_profile: ProfileId::V8_5_4,
    brace: crate::BraceSlot::RecordField,
    xml: crate::XmlBinding {
        tag: "MainAnalyticsSystemSchema",
        namespace: None,
        empty_style: crate::XmlEmptyStyle::SelfClosing,
        default_xml: None,
    },
    edt: Some(crate::EdtBinding {
        tag: "mainAnalyticsSystemSchema",
        implicit_default: None,
        list_mode: crate::EdtListMode::None,
    }),
    si: None,
};

const REPORT_SHARED_FIELDS: &[FieldSpec] = &[
    DEFAULT_FORM_FIELD,
    AUXILIARY_FORM_FIELD,
    ref_field(
        F_MAIN_DATA_COMPOSITION_SCHEMA,
        "43678597-7217-4072-81e0-568f44ff6f3d",
        None,
        "MainDataCompositionSchema",
        "mainDataCompositionSchema",
    ),
    ref_field(
        F_DEFAULT_SETTINGS_FORM,
        "60b51f1c-0ba8-4004-bfe3-430bd20b68a8",
        None,
        "DefaultSettingsForm",
        "defaultSettingsForm",
    ),
    ref_field(
        F_AUXILIARY_SETTINGS_FORM,
        "4f4cf10a-99fa-4139-9a31-731e409d3a9e",
        None,
        "AuxiliarySettingsForm",
        "auxiliarySettingsForm",
    ),
    ref_field(
        F_DEFAULT_VARIANT_FORM,
        "1021f579-255c-47c6-a880-01bfd163449e",
        None,
        "DefaultVariantForm",
        "defaultVariantForm",
    ),
    ref_field(
        F_VARIANTS_STORAGE,
        "70b23efb-6bc8-4d80-b36f-466417e36014",
        Some("SettingsStorage"),
        "VariantsStorage",
        "variantsStorage",
    ),
    ref_field(
        F_SETTINGS_STORAGE,
        "df9755ae-d8fb-48b6-80fa-ec97cb875921",
        Some("SettingsStorage"),
        "SettingsStorage",
        "settingsStorage",
    ),
];

const REPORT_OWN_FIELDS: &[FieldSpec] = &[
    USE_STANDARD_COMMANDS_FIELD,
    REPORT_SHARED_FIELDS[0],
    REPORT_SHARED_FIELDS[1],
    REPORT_SHARED_FIELDS[2],
    REPORT_SHARED_FIELDS[3],
    REPORT_SHARED_FIELDS[4],
    REPORT_SHARED_FIELDS[5],
    REPORT_SHARED_FIELDS[6],
    REPORT_SHARED_FIELDS[7],
    INCLUDE_HELP_IN_CONTENTS_FIELD,
    EXTENDED_PRESENTATION_FIELD,
    EXPLANATION_FIELD,
];

pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Object",
        designer_type_prefix: "ReportObject",
        edt_tag: "objectType",
    },
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "ReportManager",
        edt_tag: "managerType",
    },
];

pub const EXTERNAL_PRODUCED_TYPES: &[ProducedTypeSpec] = &[ProducedTypeSpec {
    category: "Object",
    designer_type_prefix: "ExternalReportObject",
    edt_tag: "objectType",
}];

const REPORT_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_USE_STANDARD_COMMANDS,
    F_DEFAULT_FORM,
    F_AUXILIARY_FORM,
    F_MAIN_DATA_COMPOSITION_SCHEMA,
    F_DEFAULT_SETTINGS_FORM,
    F_AUXILIARY_SETTINGS_FORM,
    F_DEFAULT_VARIANT_FORM,
    F_VARIANTS_STORAGE,
    F_SETTINGS_STORAGE,
    F_INCLUDE_HELP_IN_CONTENTS,
    F_EXTENDED_PRESENTATION,
    F_EXPLANATION,
];

const EXTERNAL_REPORT_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_DEFAULT_FORM,
    F_AUXILIARY_FORM,
    F_MAIN_DATA_COMPOSITION_SCHEMA,
    F_DEFAULT_SETTINGS_FORM,
    F_AUXILIARY_SETTINGS_FORM,
    F_DEFAULT_VARIANT_FORM,
    F_VARIANTS_STORAGE,
    F_SETTINGS_STORAGE,
];

pub const REPORT: ClassSchema = ClassSchema {
    class: MdClass::Report,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: REPORT_OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("Report.ObjectModule"),
            property_id: Some("a637f77f-3840-441d-a1c3-699c8c5cb7e0"),
            edt_tag: "objectModule",
            xml_tag: Some("ObjectModule"),
        },
        TransientField {
            id: FieldId("Report.ManagerModule"),
            property_id: Some("d1b64a2c-8078-4982-8190-8f81aefda192"),
            edt_tag: "managerModule",
            xml_tag: Some("ManagerModule"),
        },
        TransientField {
            id: FieldId("Report.Help"),
            property_id: Some("038b5c85-fb1c-4082-9c4c-e69f8928bf3a"),
            edt_tag: "help",
            xml_tag: Some("Help"),
        },
    ],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(REPORT_XML_ORDER),
    edt_order: None,
};

pub const EXTERNAL_REPORT: ClassSchema = ClassSchema {
    class: MdClass::ExternalReport,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: REPORT_SHARED_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("ExternalReport.ObjectModule"),
            property_id: Some("a637f77f-3840-441d-a1c3-699c8c5cb7e0"),
            edt_tag: "objectModule",
            xml_tag: Some("ObjectModule"),
        },
        TransientField {
            id: FieldId("ExternalReport.Help"),
            property_id: Some("038b5c85-fb1c-4082-9c4c-e69f8928bf3a"),
            edt_tag: "help",
            xml_tag: Some("Help"),
        },
    ],
    produced_types: EXTERNAL_PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(EXTERNAL_REPORT_XML_ORDER),
    edt_order: None,
};

/// Wire revision 21 (20 slots, 8.5.4), revision 20 (19 slots, 8.5.1) and revision 19 (18 slots, 8.3.27).
const OWNER_REV_21_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,                           // 0
    SlotAccounting::GeneratedTypeId("Object"),             // 1
    SlotAccounting::GeneratedValueId("Object"),            // 2
    SlotAccounting::WrappedHeader,                         // 3
    SlotAccounting::Field(F_DEFAULT_FORM),                 // 4
    SlotAccounting::Field(F_MAIN_DATA_COMPOSITION_SCHEMA), // 5
    SlotAccounting::Field(F_DEFAULT_SETTINGS_FORM),        // 6
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),        // 7
    SlotAccounting::Field(F_VARIANTS_STORAGE),             // 8
    SlotAccounting::Field(F_SETTINGS_STORAGE),             // 9
    SlotAccounting::Field(F_DEFAULT_VARIANT_FORM),         // 10
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),     // 11
    SlotAccounting::GeneratedTypeId("Manager"),            // 12
    SlotAccounting::GeneratedValueId("Manager"),           // 13
    SlotAccounting::Field(F_AUXILIARY_FORM),               // 14
    SlotAccounting::Field(F_EXTENDED_PRESENTATION),        // 15
    SlotAccounting::Field(F_EXPLANATION),                  // 16
    SlotAccounting::Field(F_AUXILIARY_SETTINGS_FORM),      // 17
    SlotAccounting::Field(F_AUXILIARY_VARIANT_FORM),       // 18 (since 8.5.1)
    SlotAccounting::Field(F_MAIN_ANALYTICS_SYSTEM_SCHEMA), // 19 (since 8.5.4)
];

pub const OWNER_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "21",
        arity: 20,
        slots: OWNER_REV_21_SLOTS,
    },
    RevisionSpec {
        revision_tag: "20",
        arity: 19,
        slots: OWNER_REV_21_SLOTS.split_at(19).0,
    },
    RevisionSpec {
        revision_tag: "19",
        arity: 18,
        slots: OWNER_REV_21_SLOTS.split_at(18).0,
    },
];

/// ExternalReport main-row header: rev 5 (14 slots, 8.5.1+) and rev 4 (13 slots, 8.3.27).
const EXTERNAL_REV_5_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,                           // 0
    SlotAccounting::GeneratedTypeId("Object"),             // 1
    SlotAccounting::GeneratedValueId("Object"),            // 2
    SlotAccounting::WrappedHeader,                         // 3
    SlotAccounting::Field(F_DEFAULT_FORM),                 // 4
    SlotAccounting::Field(F_MAIN_DATA_COMPOSITION_SCHEMA), // 5
    SlotAccounting::Field(F_DEFAULT_SETTINGS_FORM),        // 6
    SlotAccounting::Field(F_VARIANTS_STORAGE),             // 7
    SlotAccounting::Field(F_SETTINGS_STORAGE),             // 8
    SlotAccounting::Field(F_DEFAULT_VARIANT_FORM),         // 9
    SlotAccounting::ConstDefault("\"\""),                  // 10
    SlotAccounting::Field(F_AUXILIARY_FORM),               // 11
    SlotAccounting::Field(F_AUXILIARY_SETTINGS_FORM),      // 12
    SlotAccounting::Field(F_AUXILIARY_VARIANT_FORM),       // 13 (since 8.5.1)
];

pub const EXTERNAL_OWNER_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "5",
        arity: 14,
        slots: EXTERNAL_REV_5_SLOTS,
    },
    RevisionSpec {
        revision_tag: "4",
        arity: 13,
        slots: EXTERNAL_REV_5_SLOTS.split_at(13).0,
    },
];

pub const COLLECTIONS: &[DbCollectionSpec] = &[
    DbCollectionSpec {
        class_uuid: TEMPLATES_COLLECTION_CLASS,
        xml_tag: "Template",
        kind: DbCollectionKind::Templates,
    },
    DbCollectionSpec {
        class_uuid: ATTRIBUTES_COLLECTION_CLASS,
        xml_tag: "Attribute",
        kind: DbCollectionKind::Attributes(ObjectKind::ReportAttribute),
    },
    DbCollectionSpec {
        class_uuid: FORMS_COLLECTION_CLASS,
        xml_tag: "Form",
        kind: DbCollectionKind::Forms(ObjectKind::ReportForm),
    },
    DbCollectionSpec {
        class_uuid: TABULAR_SECTIONS_COLLECTION_CLASS,
        xml_tag: "TabularSection",
        kind: DbCollectionKind::TabularSections(ObjectKind::ReportTabularSection),
    },
    DbCollectionSpec {
        class_uuid: COMMANDS_COLLECTION_CLASS,
        xml_tag: "Command",
        kind: DbCollectionKind::Commands {
            kind: ObjectKind::ReportCommand,
            owner_wrapper: false,
        },
    },
];

pub const EXTERNAL_COLLECTIONS: &[DbCollectionSpec] = &[
    COLLECTIONS[0],
    COLLECTIONS[1],
    COLLECTIONS[2],
    COLLECTIONS[3],
];

pub const CHILD_XML_ORDER: &[&str] =
    &["Attribute", "TabularSection", "Form", "Template", "Command"];
pub const EXTERNAL_CHILD_XML_ORDER: &[&str] = &["Attribute", "TabularSection", "Form", "Template"];

const V8_5_1_ADDED: &[DeltaField] = &[DeltaField {
    spec: AUXILIARY_VARIANT_FORM_FIELD,
    xml_anchor: OrderAnchor::After("DefaultVariantForm"),
    edt_anchor: Some(OrderAnchor::After("defaultVariantForm")),
}];

const V8_5_4_ADDED: &[DeltaField] = &[DeltaField {
    spec: MAIN_ANALYTICS_SYSTEM_SCHEMA_FIELD,
    xml_anchor: OrderAnchor::After("MainDataCompositionSchema"),
    edt_anchor: Some(OrderAnchor::After("mainDataCompositionSchema")),
}];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Report,
    base_profile: ProfileId::V8_3_27,
    revision: OWNER_REVISIONS[2],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[
    ProfileDelta {
        profile: ProfileId::V8_5_1,
        revision_override: Some(OWNER_REVISIONS[1]),
        added_fields: V8_5_1_ADDED,
        override_fields: &[],
        compatibility_rules: &[],
    },
    ProfileDelta {
        profile: ProfileId::V8_5_4,
        revision_override: Some(OWNER_REVISIONS[0]),
        added_fields: V8_5_4_ADDED,
        override_fields: &[],
        compatibility_rules: &[],
    },
];

pub const EXTERNAL_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::ExternalReport,
    base_profile: ProfileId::V8_3_27,
    revision: EXTERNAL_OWNER_REVISIONS[1],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const EXTERNAL_DELTAS: &[ProfileDelta] = &[ProfileDelta {
    profile: ProfileId::V8_5_1,
    revision_override: Some(EXTERNAL_OWNER_REVISIONS[0]),
    added_fields: V8_5_1_ADDED,
    override_fields: &[],
    compatibility_rules: &[],
}];
