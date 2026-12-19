//! Declarative format schema for `DataProcessor` and `ExternalDataProcessor`
//! (`MdClass.xcore`).
//!
//! - `class DataProcessor extends MdObject, FieldSource, StandardCommandSource`
//! - `class ExternalDataProcessor extends MdObject, FieldSource`
//!
//! Managed form bodies and template bodies are out of scope; this module models
//! the object descriptor records (`DataProcessor` rev 16/17,
//! `ExternalDataProcessor` rev 4).

use crate::basic_db_object::{
    AUXILIARY_FORM_FIELD, DEFAULT_FORM_FIELD, DbCollectionKind, DbCollectionSpec,
    EXPLANATION_FIELD, EXTENDED_PRESENTATION_FIELD, F_AUXILIARY_FORM, F_DEFAULT_FORM,
    F_EXPLANATION, F_EXTENDED_PRESENTATION, F_INCLUDE_HELP_IN_CONTENTS, F_USE_STANDARD_COMMANDS,
    INCLUDE_HELP_IN_CONTENTS_FIELD, TEMPLATES_COLLECTION_CLASS, USE_STANDARD_COMMANDS_FIELD,
};
use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
    TransientField,
};
use crate::{
    BaseObjectSchema, FieldId, FieldSpec, ObjectKind, ProducedTypeSpec, ProfileDelta, ProfileId,
    RevisionSpec, SlotAccounting,
};

pub const KIND: &str = "DataProcessor";
pub const SOURCE_FOLDER: &str = "DataProcessors";
pub const CLASS_UUID: &str = "bf845118-327b-4682-b5c6-285d2a0eb296";

pub const EXTERNAL_KIND: &str = "ExternalDataProcessor";
pub const EXTERNAL_CLASS_UUID: &str = "c3831ec8-d8d5-4f93-8a22-f9bfae07327f";

pub const TABULAR_SECTIONS_COLLECTION_CLASS: &str = "2bcef0d1-0981-11d6-b9b8-0050bae0a95d";
pub const COMMANDS_COLLECTION_CLASS: &str = "45556acb-826a-4f73-898a-6025fc9536e1";
pub const FORMS_COLLECTION_CLASS: &str = "d5b0e5ed-256d-401c-9c36-f630cafd8a62";
pub const ATTRIBUTES_COLLECTION_CLASS: &str = "ec6bb5e5-b7a8-4d75-bec9-658107a699cf";

const SHARED_FIELDS: &[FieldSpec] = &[DEFAULT_FORM_FIELD, AUXILIARY_FORM_FIELD];

const OWN_FIELDS: &[FieldSpec] = &[
    USE_STANDARD_COMMANDS_FIELD,
    DEFAULT_FORM_FIELD,
    AUXILIARY_FORM_FIELD,
    INCLUDE_HELP_IN_CONTENTS_FIELD,
    EXTENDED_PRESENTATION_FIELD,
    EXPLANATION_FIELD,
];

pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Object",
        designer_type_prefix: "DataProcessorObject",
        edt_tag: "objectType",
    },
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "DataProcessorManager",
        edt_tag: "managerType",
    },
];

pub const EXTERNAL_PRODUCED_TYPES: &[ProducedTypeSpec] = &[ProducedTypeSpec {
    category: "Object",
    designer_type_prefix: "ExternalDataProcessorObject",
    edt_tag: "objectType",
}];

const XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_USE_STANDARD_COMMANDS,
    F_DEFAULT_FORM,
    F_AUXILIARY_FORM,
    F_INCLUDE_HELP_IN_CONTENTS,
    F_EXTENDED_PRESENTATION,
    F_EXPLANATION,
];

const EXTERNAL_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_DEFAULT_FORM,
    F_AUXILIARY_FORM,
];

pub const DATA_PROCESSOR: ClassSchema = ClassSchema {
    class: MdClass::DataProcessor,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("DataProcessor.ObjectModule"),
            property_id: Some("a637f77f-3840-441d-a1c3-699c8c5cb7e0"),
            edt_tag: "objectModule",
            xml_tag: Some("ObjectModule"),
        },
        TransientField {
            id: FieldId("DataProcessor.ManagerModule"),
            property_id: Some("d1b64a2c-8078-4982-8190-8f81aefda192"),
            edt_tag: "managerModule",
            xml_tag: Some("ManagerModule"),
        },
        TransientField {
            id: FieldId("DataProcessor.Help"),
            property_id: Some("038b5c85-fb1c-4082-9c4c-e69f8928bf3a"),
            edt_tag: "help",
            xml_tag: Some("Help"),
        },
    ],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(XML_ORDER),
    edt_order: None,
};

pub const EXTERNAL_DATA_PROCESSOR: ClassSchema = ClassSchema {
    class: MdClass::ExternalDataProcessor,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: SHARED_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("ExternalDataProcessor.ObjectModule"),
            property_id: Some("a637f77f-3840-441d-a1c3-699c8c5cb7e0"),
            edt_tag: "objectModule",
            xml_tag: Some("ObjectModule"),
        },
        TransientField {
            id: FieldId("ExternalDataProcessor.Help"),
            property_id: Some("038b5c85-fb1c-4082-9c4c-e69f8928bf3a"),
            edt_tag: "help",
            xml_tag: Some("Help"),
        },
    ],
    produced_types: EXTERNAL_PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(EXTERNAL_XML_ORDER),
    edt_order: None,
};

/// Wire revision 17 (12 slots) and historical revision 16 (12 slots, identical layout).
const OWNER_REV_17_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,                       // 0
    SlotAccounting::GeneratedTypeId("Object"),         // 1
    SlotAccounting::GeneratedValueId("Object"),        // 2
    SlotAccounting::WrappedHeader,                     // 3
    SlotAccounting::Field(F_DEFAULT_FORM),             // 4
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),    // 5
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS), // 6
    SlotAccounting::GeneratedTypeId("Manager"),        // 7
    SlotAccounting::GeneratedValueId("Manager"),       // 8
    SlotAccounting::Field(F_AUXILIARY_FORM),           // 9
    SlotAccounting::Field(F_EXTENDED_PRESENTATION),    // 10
    SlotAccounting::Field(F_EXPLANATION),              // 11
];

pub const OWNER_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "17",
        arity: 12,
        slots: OWNER_REV_17_SLOTS,
    },
    RevisionSpec {
        revision_tag: "16",
        arity: 12,
        slots: OWNER_REV_17_SLOTS,
    },
];

/// ExternalDataProcessor main-row header: rev 4 (7 slots).
const EXTERNAL_REV_4_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,                // 0
    SlotAccounting::GeneratedTypeId("Object"),  // 1
    SlotAccounting::GeneratedValueId("Object"), // 2
    SlotAccounting::WrappedHeader,              // 3
    SlotAccounting::Field(F_DEFAULT_FORM),      // 4
    SlotAccounting::ConstDefault("\"\""),       // 5
    SlotAccounting::Field(F_AUXILIARY_FORM),    // 6
];

pub const EXTERNAL_OWNER_REVISIONS: &[RevisionSpec] = &[RevisionSpec {
    revision_tag: "4",
    arity: 7,
    slots: EXTERNAL_REV_4_SLOTS,
}];

pub const COLLECTIONS: &[DbCollectionSpec] = &[
    DbCollectionSpec {
        class_uuid: TABULAR_SECTIONS_COLLECTION_CLASS,
        xml_tag: "TabularSection",
        kind: DbCollectionKind::TabularSections(ObjectKind::DataProcessorTabularSection),
    },
    DbCollectionSpec {
        class_uuid: TEMPLATES_COLLECTION_CLASS,
        xml_tag: "Template",
        kind: DbCollectionKind::Templates,
    },
    DbCollectionSpec {
        class_uuid: COMMANDS_COLLECTION_CLASS,
        xml_tag: "Command",
        kind: DbCollectionKind::Commands {
            kind: ObjectKind::DataProcessorCommand,
            owner_wrapper: false,
        },
    },
    DbCollectionSpec {
        class_uuid: FORMS_COLLECTION_CLASS,
        xml_tag: "Form",
        kind: DbCollectionKind::Forms(ObjectKind::DataProcessorForm),
    },
    DbCollectionSpec {
        class_uuid: ATTRIBUTES_COLLECTION_CLASS,
        xml_tag: "Attribute",
        kind: DbCollectionKind::Attributes(ObjectKind::DataProcessorAttribute),
    },
];

pub const EXTERNAL_COLLECTIONS: &[DbCollectionSpec] = &[
    COLLECTIONS[0],
    COLLECTIONS[1],
    COLLECTIONS[3],
    COLLECTIONS[4],
];

pub const CHILD_XML_ORDER: &[&str] =
    &["Attribute", "TabularSection", "Form", "Template", "Command"];
pub const EXTERNAL_CHILD_XML_ORDER: &[&str] = &["Attribute", "TabularSection", "Form", "Template"];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::DataProcessor,
    base_profile: ProfileId::V8_3_27,
    revision: OWNER_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const EXTERNAL_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::ExternalDataProcessor,
    base_profile: ProfileId::V8_3_27,
    revision: EXTERNAL_OWNER_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
