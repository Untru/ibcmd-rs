//! Declarative format schema for `DocumentJournal` and `Column` (`MdClass.xcore`).
//!
//! - `class DocumentJournal extends MdObject, FieldSource, StandardCommandSource,
//!    AdditionalIndexesContainer`
//! - `class Column extends MdObject`

use crate::basic_db_object::{
    AUXILIARY_FORM_FIELD, DEFAULT_FORM_FIELD, DbCollectionKind, DbCollectionSpec,
    EXPLANATION_FIELD, EXTENDED_LIST_PRESENTATION_FIELD, F_AUXILIARY_FORM, F_DEFAULT_FORM,
    F_EXPLANATION, F_EXTENDED_LIST_PRESENTATION, F_INCLUDE_HELP_IN_CONTENTS, F_LIST_PRESENTATION,
    F_STANDARD_ATTRIBUTES, F_USE_STANDARD_COMMANDS, INCLUDE_HELP_IN_CONTENTS_FIELD,
    LIST_PRESENTATION_FIELD, STANDARD_ATTRIBUTES_FIELD, TEMPLATES_COLLECTION_CLASS,
    USE_STANDARD_COMMANDS_FIELD, enum_field, ref_list_field,
};
use crate::basic_feature::INDEXING_VALUES;
use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
    TransientField,
};
use crate::{
    BaseObjectSchema, FieldId, FieldSpec, ObjectKind, ProducedTypeSpec, ProfileDelta, ProfileId,
    RevisionSpec, SlotAccounting,
};

pub const KIND: &str = "DocumentJournal";
pub const SOURCE_FOLDER: &str = "DocumentJournals";
pub const CLASS_UUID: &str = "4612bd75-71b7-4a5c-8cc5-2b0b65f9fa0d";

pub const COLUMNS_COLLECTION_CLASS: &str = "5aee69df-0513-4c6c-9815-103102471712";
pub const COMMANDS_COLLECTION_CLASS: &str = "a49a35ce-120a-4c80-8eea-b0618479cd70";
pub const FORMS_COLLECTION_CLASS: &str = "ec81ad10-ca07-11d5-b9a5-0050bae0a95d";

pub const F_REGISTERED_DOCUMENTS: FieldId = FieldId("DocumentJournal.RegisteredDocuments");

pub const F_COLUMN_INDEXING: FieldId = FieldId("DocumentJournalColumn.Indexing");
pub const F_COLUMN_REFERENCES: FieldId = FieldId("DocumentJournalColumn.References");

const OWN_FIELDS: &[FieldSpec] = &[
    DEFAULT_FORM_FIELD,
    AUXILIARY_FORM_FIELD,
    USE_STANDARD_COMMANDS_FIELD,
    ref_list_field(
        F_REGISTERED_DOCUMENTS,
        "ed852bb0-0b24-11d6-b9b8-0050bae0a95d",
        Some("Document"),
        "RegisteredDocuments",
        "registeredDocuments",
    ),
    INCLUDE_HELP_IN_CONTENTS_FIELD,
    STANDARD_ATTRIBUTES_FIELD,
    LIST_PRESENTATION_FIELD,
    EXTENDED_LIST_PRESENTATION_FIELD,
    EXPLANATION_FIELD,
];

const COLUMN_OWN_FIELDS: &[FieldSpec] = &[
    enum_field(
        F_COLUMN_INDEXING,
        "a93a67a0-1955-11d6-a3c7-0050bae0a776",
        &INDEXING_VALUES,
        "Indexing",
        "indexing",
        "DontIndex",
        "DontIndex",
    ),
    ref_list_field(
        F_COLUMN_REFERENCES,
        "0f1aacc0-7817-41c0-8f6f-609b13fdb337",
        None,
        "References",
        "references",
    ),
];

/// Generated types in Designer XML `<InternalInfo>` / EDT `<producedTypes>` order.
pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Selection",
        designer_type_prefix: "DocumentJournalSelection",
        edt_tag: "selectionType",
    },
    ProducedTypeSpec {
        category: "List",
        designer_type_prefix: "DocumentJournalList",
        edt_tag: "listType",
    },
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "DocumentJournalManager",
        edt_tag: "managerType",
    },
];

pub const STANDARD_ATTRIBUTES: &[(&str, i64)] = &[
    ("Type", -60003),
    ("Ref", -101),
    ("Date", -100),
    ("Posted", -7),
    ("DeletionMark", -4),
    ("Number", -2),
];

const XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_DEFAULT_FORM,
    F_AUXILIARY_FORM,
    F_USE_STANDARD_COMMANDS,
    F_REGISTERED_DOCUMENTS,
    F_INCLUDE_HELP_IN_CONTENTS,
    F_STANDARD_ATTRIBUTES,
    F_LIST_PRESENTATION,
    F_EXTENDED_LIST_PRESENTATION,
    F_EXPLANATION,
];

const COLUMN_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_COLUMN_INDEXING,
    F_COLUMN_REFERENCES,
];

pub const DOCUMENT_JOURNAL: ClassSchema = ClassSchema {
    class: MdClass::DocumentJournal,
    parents: &[MdClass::MdObject, MdClass::AdditionalIndexesContainer],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("DocumentJournal.Help"),
            property_id: Some("038b5c85-fb1c-4082-9c4c-e69f8928bf3a"),
            edt_tag: "help",
            xml_tag: Some("Help"),
        },
        TransientField {
            id: FieldId("DocumentJournal.ManagerModule"),
            property_id: Some("d1b64a2c-8078-4982-8190-8f81aefda192"),
            edt_tag: "managerModule",
            xml_tag: Some("ManagerModule"),
        },
    ],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(XML_ORDER),
    edt_order: None,
};

pub const DOCUMENT_JOURNAL_COLUMN: ClassSchema = ClassSchema {
    class: MdClass::DocumentJournalColumn,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: COLUMN_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(COLUMN_XML_ORDER),
    edt_order: None,
};

/// Wire revision 26 (17 slots) and historical revision 25 (17 slots, identical layout).
const OWNER_REV_26_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,                         // 0
    SlotAccounting::GeneratedTypeId("List"),             // 1
    SlotAccounting::GeneratedValueId("List"),            // 2
    SlotAccounting::WrappedHeader,                       // 3
    SlotAccounting::Field(F_DEFAULT_FORM),               // 4
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),      // 5
    SlotAccounting::Field(F_REGISTERED_DOCUMENTS),       // 6
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),   // 7
    SlotAccounting::GeneratedTypeId("Manager"),          // 8
    SlotAccounting::GeneratedValueId("Manager"),         // 9
    SlotAccounting::GeneratedTypeId("Selection"),        // 10
    SlotAccounting::GeneratedValueId("Selection"),       // 11
    SlotAccounting::Field(F_STANDARD_ATTRIBUTES),        // 12
    SlotAccounting::Field(F_AUXILIARY_FORM),             // 13
    SlotAccounting::Field(F_LIST_PRESENTATION),          // 14
    SlotAccounting::Field(F_EXTENDED_LIST_PRESENTATION), // 15
    SlotAccounting::Field(F_EXPLANATION),                // 16
];

pub const OWNER_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "26",
        arity: 17,
        slots: OWNER_REV_26_SLOTS,
    },
    RevisionSpec {
        revision_tag: "25",
        arity: 17,
        slots: OWNER_REV_26_SLOTS,
    },
];

/// Column record `{4, <header>, <References>, <Indexing>}` inside `{<record>, 0}`.
const COLUMN_REV_4_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_COLUMN_REFERENCES),
    SlotAccounting::Field(F_COLUMN_INDEXING),
];

pub const COLUMN_REVISIONS: &[RevisionSpec] = &[RevisionSpec {
    revision_tag: "4",
    arity: 4,
    slots: COLUMN_REV_4_SLOTS,
}];

pub const COLLECTIONS: &[DbCollectionSpec] = &[
    DbCollectionSpec {
        class_uuid: TEMPLATES_COLLECTION_CLASS,
        xml_tag: "Template",
        kind: DbCollectionKind::Templates,
    },
    DbCollectionSpec {
        class_uuid: COLUMNS_COLLECTION_CLASS,
        xml_tag: "Column",
        kind: DbCollectionKind::SimpleInline(ObjectKind::DocumentJournalColumn),
    },
    DbCollectionSpec {
        class_uuid: COMMANDS_COLLECTION_CLASS,
        xml_tag: "Command",
        kind: DbCollectionKind::Commands {
            kind: ObjectKind::DocumentJournalCommand,
            owner_wrapper: false,
        },
    },
    DbCollectionSpec {
        class_uuid: FORMS_COLLECTION_CLASS,
        xml_tag: "Form",
        kind: DbCollectionKind::Forms(ObjectKind::DocumentJournalForm),
    },
];

pub const CHILD_XML_ORDER: &[&str] = &["Column", "Form", "Template", "Command"];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::DocumentJournal,
    base_profile: ProfileId::V8_3_27,
    revision: OWNER_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const COLUMN_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::DocumentJournalColumn,
    base_profile: ProfileId::V8_3_27,
    revision: COLUMN_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
