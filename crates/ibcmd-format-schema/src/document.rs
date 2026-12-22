//! Declarative `ClassSchema` and versioned wire layout for `Document`.
//!
//! EDT class hierarchy (`MdClass.xcore`):
//! `Document extends BasicDbObject, DataHistorySupport, AdditionalIndexesContainer`.
//!
//! All shared DB-object properties (`StandardAttributes`, `Characteristics`,
//! `InputByString`, `DataLockFields`, presentations, data history, etc.) are
//! inherited from `BasicDbObject` and `DataHistorySupport` via
//! `ClassSchema::parents` with zero duplication.
//!
//! Historical owner revisions (`34`, `37`, `38`, `40`) are modeled
//! declaratively here so `ibcmd-ir` decodes them without string-rewriting
//! passes in `ibcmd-dump`.

use crate::basic_db_object::{
    ALLOWED_LENGTH_VALUES, AUXILIARY_CHOICE_FORM_FIELD, AUXILIARY_LIST_FORM_FIELD,
    AUXILIARY_OBJECT_FORM_FIELD, CHOICE_HISTORY_ON_INPUT_FIELD, CODE_NUMBER_TYPE_VALUES,
    DEFAULT_CHOICE_FORM_FIELD, DEFAULT_LIST_FORM_FIELD, DEFAULT_OBJECT_FORM_FIELD,
    DbCollectionKind, DbCollectionSpec, EXECUTE_AFTER_WRITE_DATA_HISTORY_FIELD,
    F_AUXILIARY_CHOICE_FORM, F_AUXILIARY_LIST_FORM, F_AUXILIARY_OBJECT_FORM, F_BASED_ON,
    F_CHARACTERISTICS, F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING, F_CHOICE_HISTORY_ON_INPUT,
    F_CREATE_ON_INPUT, F_DATA_LOCK_FIELDS, F_DEFAULT_CHOICE_FORM, F_DEFAULT_LIST_FORM,
    F_DEFAULT_OBJECT_FORM, F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING, F_EXPLANATION,
    F_EXTENDED_LIST_PRESENTATION, F_EXTENDED_OBJECT_PRESENTATION,
    F_FULL_TEXT_SEARCH_ON_INPUT_BY_STRING, F_INCLUDE_HELP_IN_CONTENTS, F_INPUT_BY_STRING,
    F_LIST_PRESENTATION, F_OBJECT_PRESENTATION, F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING,
    F_STANDARD_ATTRIBUTES, F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE, INPUT_MODES_GROUP,
    TEMPLATES_COLLECTION_CLASS, UPDATE_DATA_HISTORY_IMMEDIATELY_FIELD, bool_field, enum_field,
    int_field, ref_field, ref_list_field,
};
use crate::basic_form::DOCUMENT_FORM_CLASS;
use crate::common_command::DOCUMENT_COMMAND_CLASS;
use crate::md_object::{ClassSchema, F_EXTENDED_OBJECT, F_OBJECT_BELONGING, MdClass};
use crate::{
    BaseObjectSchema, EnumEntry, FieldId, FieldSpec, ObjectKind, ProducedTypeSpec, ProfileDelta,
    ProfileId, RevisionSpec, SlotAccounting, ValueMap,
};

pub use crate::basic_db_object::{
    F_DATA_HISTORY, F_DATA_LOCK_CONTROL_MODE, F_FULL_TEXT_SEARCH, F_USE_STANDARD_COMMANDS,
};
pub use crate::md_object::{F_COMMENT, F_NAME, F_SYNONYM};

/// `Document` metadata class UUID (`MdClass.xcore`).
pub const DOCUMENT_CLASS: &str = "061d872a-5787-460e-95ac-ed74ea3a3e84";
/// `DocumentAttribute` collection class UUID.
pub const DOCUMENT_ATTRIBUTE_CLASS: &str = "45e46cbc-3e24-4165-8b7b-cc98a6f80211";
/// `DocumentTabularSection` collection class UUID.
pub const DOCUMENT_TABULAR_SECTION_CLASS: &str = "21c53e09-8950-4b5e-a6a0-1054f1bbc274";

// ---------------------------------------------------------------------------
// Document-specific enumerations
// ---------------------------------------------------------------------------

/// `DocumentNumberPeriodicity` (`Nonperiodical` 0 .. `Day` 4).
pub const NUMBER_PERIODICITY_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Nonperiodical"),
        edt: Some("Nonperiodical"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Year"),
        edt: Some("Year"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("Quarter"),
        edt: Some("Quarter"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("Month"),
        edt: Some("Month"),
    },
    EnumEntry {
        brace: "4",
        xml: Some("Day"),
        edt: Some("Day"),
    },
]);

/// `Posting` / `RealTimePosting` (`Allow` 0, `Deny` 1).
pub const POSTING_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Allow"),
        edt: Some("Allow"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Deny"),
        edt: Some("Deny"),
    },
]);

/// `RegisterRecordsDeletion` (`AutoDelete` 0, `AutoDeleteOff` 1, `AutoDeleteOnUnpost` 2).
pub const REGISTER_RECORDS_DELETION_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("AutoDelete"),
        edt: Some("AutoDelete"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("AutoDeleteOff"),
        edt: Some("AutoDeleteOff"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("AutoDeleteOnUnpost"),
        edt: Some("AutoDeleteOnUnpost"),
    },
]);

/// `RegisterRecordsWritingOnPost` (`WriteSelected` 0, `WriteModified` 1).
pub const REGISTER_RECORDS_WRITING_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("WriteSelected"),
        edt: Some("WriteSelected"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("WriteModified"),
        edt: Some("WriteModified"),
    },
]);

/// `SequenceFilling` (`AutoFill` 0, `AutoFillOff` 1).
pub const SEQUENCE_FILLING_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("AutoFill"),
        edt: Some("AutoFill"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("AutoFillOff"),
        edt: Some("AutoFillOff"),
    },
]);

// ---------------------------------------------------------------------------
// Own field IDs (`MdClass.xcore` lines 1603-1656)
// ---------------------------------------------------------------------------

pub const F_NUMERATOR: FieldId = FieldId("Document.Numerator");
pub const F_NUMBER_TYPE: FieldId = FieldId("Document.NumberType");
pub const F_NUMBER_LENGTH: FieldId = FieldId("Document.NumberLength");
pub const F_NUMBER_ALLOWED_LENGTH: FieldId = FieldId("Document.NumberAllowedLength");
pub const F_NUMBER_PERIODICITY: FieldId = FieldId("Document.NumberPeriodicity");
pub const F_CHECK_UNIQUE: FieldId = FieldId("Document.CheckUnique");
pub const F_AUTONUMBERING: FieldId = FieldId("Document.Autonumbering");
pub const F_POSTING: FieldId = FieldId("Document.Posting");
pub const F_REAL_TIME_POSTING: FieldId = FieldId("Document.RealTimePosting");
pub const F_REGISTER_RECORDS_DELETION: FieldId = FieldId("Document.RegisterRecordsDeletion");
pub const F_REGISTER_RECORDS_WRITING_ON_POST: FieldId =
    FieldId("Document.RegisterRecordsWritingOnPost");
pub const F_SEQUENCE_FILLING: FieldId = FieldId("Document.SequenceFilling");
pub const F_REGISTER_RECORDS: FieldId = FieldId("Document.RegisterRecords");
pub const F_POST_IN_PRIVILEGED_MODE: FieldId = FieldId("Document.PostInPrivilegedMode");
pub const F_UNPOST_IN_PRIVILEGED_MODE: FieldId = FieldId("Document.UnpostInPrivilegedMode");

const DOCUMENT_OWN_FIELDS: &[FieldSpec] = &[
    ref_field(
        F_NUMERATOR,
        "216e0434-4ec5-4d1b-8e60-643d982d5fd9",
        None,
        "Numerator",
        "numerator",
    ),
    enum_field(
        F_NUMBER_TYPE,
        "60643a07-120a-4a63-9dba-67369c0f0145",
        &CODE_NUMBER_TYPE_VALUES,
        "NumberType",
        "numberType",
        "String",
        "String",
    ),
    int_field(
        F_NUMBER_LENGTH,
        "490eb6bd-24c4-4943-82aa-d0c4b666861b",
        "NumberLength",
        "numberLength",
        "9",
        "0",
    ),
    enum_field(
        F_NUMBER_ALLOWED_LENGTH,
        "c6c9689d-2978-42e8-863f-0280c6a85b56",
        &ALLOWED_LENGTH_VALUES,
        "NumberAllowedLength",
        "numberAllowedLength",
        "Variable",
        "Fixed",
    ),
    enum_field(
        F_NUMBER_PERIODICITY,
        "67ebd6e9-d0ad-4b29-8d2b-3bfec03ff2cb",
        &NUMBER_PERIODICITY_VALUES,
        "NumberPeriodicity",
        "numberPeriodicity",
        "Nonperiodical",
        "Nonperiodical",
    ),
    bool_field(
        F_CHECK_UNIQUE,
        "8336a121-59b3-427d-8e49-1c813662a550",
        "CheckUnique",
        "checkUnique",
        "false",
        "false",
    ),
    bool_field(
        F_AUTONUMBERING,
        "05720713-cc30-4c4e-a417-87b1676d8d85",
        "Autonumbering",
        "autonumbering",
        "true",
        "false",
    ),
    DEFAULT_OBJECT_FORM_FIELD,
    DEFAULT_LIST_FORM_FIELD,
    DEFAULT_CHOICE_FORM_FIELD,
    AUXILIARY_OBJECT_FORM_FIELD,
    AUXILIARY_LIST_FORM_FIELD,
    AUXILIARY_CHOICE_FORM_FIELD,
    enum_field(
        F_POSTING,
        "68548ca0-1f29-11d6-a3c7-0050bae0a776",
        &POSTING_VALUES,
        "Posting",
        "posting",
        "Allow",
        "Allow",
    ),
    enum_field(
        F_REAL_TIME_POSTING,
        "6c363173-16b4-4fe9-93d9-c2c4193e4065",
        &POSTING_VALUES,
        "RealTimePosting",
        "realTimePosting",
        "Allow",
        "Allow",
    ),
    enum_field(
        F_REGISTER_RECORDS_DELETION,
        "cb89c6e0-1f2a-11d6-a3c7-0050bae0a776",
        &REGISTER_RECORDS_DELETION_VALUES,
        "RegisterRecordsDeletion",
        "registerRecordsDeletion",
        "AutoDeleteOnUnpost",
        "AutoDelete",
    ),
    enum_field(
        F_REGISTER_RECORDS_WRITING_ON_POST,
        "ffb10f15-34c5-4e17-846c-aa3415eb0f96",
        &REGISTER_RECORDS_WRITING_VALUES,
        "RegisterRecordsWritingOnPost",
        "registerRecordsWritingOnPost",
        "WriteSelected",
        "WriteSelected",
    ),
    enum_field(
        F_SEQUENCE_FILLING,
        "78019747-bba9-4901-9e02-3646ae7a0424",
        &SEQUENCE_FILLING_VALUES,
        "SequenceFilling",
        "sequenceFilling",
        "AutoFill",
        "AutoFill",
    ),
    ref_list_field(
        F_REGISTER_RECORDS,
        "aa7de5c0-0f31-11d6-a3c7-0050bae0a776",
        None,
        "RegisterRecords",
        "registerRecords",
    ),
    bool_field(
        F_POST_IN_PRIVILEGED_MODE,
        "99d272f6-0aeb-4743-9295-3aa0b2c27356",
        "PostInPrivilegedMode",
        "postInPrivilegedMode",
        "true",
        "false",
    ),
    bool_field(
        F_UNPOST_IN_PRIVILEGED_MODE,
        "14076db5-1fdc-4ba4-b9f1-9714c8363c89",
        "UnpostInPrivilegedMode",
        "unpostInPrivilegedMode",
        "true",
        "false",
    ),
    CHOICE_HISTORY_ON_INPUT_FIELD,
    UPDATE_DATA_HISTORY_IMMEDIATELY_FIELD,
    EXECUTE_AFTER_WRITE_DATA_HISTORY_FIELD,
];

/// Exact Designer XML `<Properties>` emission order for `Document`.
const DOCUMENT_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_USE_STANDARD_COMMANDS,
    F_NUMERATOR,
    F_NUMBER_TYPE,
    F_NUMBER_LENGTH,
    F_NUMBER_ALLOWED_LENGTH,
    F_NUMBER_PERIODICITY,
    F_CHECK_UNIQUE,
    F_AUTONUMBERING,
    F_STANDARD_ATTRIBUTES,
    F_CHARACTERISTICS,
    F_BASED_ON,
    F_INPUT_BY_STRING,
    F_CREATE_ON_INPUT,
    F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING,
    F_FULL_TEXT_SEARCH_ON_INPUT_BY_STRING,
    F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING,
    F_DEFAULT_OBJECT_FORM,
    F_DEFAULT_LIST_FORM,
    F_DEFAULT_CHOICE_FORM,
    F_AUXILIARY_OBJECT_FORM,
    F_AUXILIARY_LIST_FORM,
    F_AUXILIARY_CHOICE_FORM,
    F_POSTING,
    F_REAL_TIME_POSTING,
    F_REGISTER_RECORDS_DELETION,
    F_REGISTER_RECORDS_WRITING_ON_POST,
    F_SEQUENCE_FILLING,
    F_REGISTER_RECORDS,
    F_POST_IN_PRIVILEGED_MODE,
    F_UNPOST_IN_PRIVILEGED_MODE,
    F_INCLUDE_HELP_IN_CONTENTS,
    F_DATA_LOCK_FIELDS,
    F_DATA_LOCK_CONTROL_MODE,
    F_FULL_TEXT_SEARCH,
    F_OBJECT_PRESENTATION,
    F_EXTENDED_OBJECT_PRESENTATION,
    F_LIST_PRESENTATION,
    F_EXTENDED_LIST_PRESENTATION,
    F_EXPLANATION,
    F_CHOICE_HISTORY_ON_INPUT,
    F_DATA_HISTORY,
    F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE,
    F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING,
];

/// `Document extends BasicDbObject, DataHistorySupport, AdditionalIndexesContainer`.
pub const DOCUMENT: ClassSchema = ClassSchema {
    class: MdClass::Document,
    parents: &[
        MdClass::BasicDbObject,
        MdClass::DataHistorySupport,
        MdClass::AdditionalIndexesContainer,
    ],
    is_abstract: false,
    header: None,
    fields: DOCUMENT_OWN_FIELDS,
    transient: &[],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(DOCUMENT_XML_ORDER),
    edt_order: None,
};

// ---------------------------------------------------------------------------
// Wire owner record revisions (`40`, `38`, `37`, `34`)
// ---------------------------------------------------------------------------

/// Current `Document` owner tuple: revision `40`, 53 slots.
pub const REV_40_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::GeneratedTypeId("Object"),
    SlotAccounting::GeneratedValueId("Object"),
    SlotAccounting::GeneratedTypeId("Ref"),
    SlotAccounting::GeneratedValueId("Ref"),
    SlotAccounting::GeneratedTypeId("Selection"),
    SlotAccounting::GeneratedValueId("Selection"),
    SlotAccounting::GeneratedTypeId("List"),
    SlotAccounting::GeneratedValueId("List"),
    SlotAccounting::WrappedHeader,
    SlotAccounting::Field(F_NUMERATOR),
    SlotAccounting::Field(F_NUMBER_TYPE),
    SlotAccounting::Field(F_NUMBER_LENGTH),
    SlotAccounting::Field(F_NUMBER_PERIODICITY),
    SlotAccounting::Field(F_CHECK_UNIQUE),
    SlotAccounting::Field(F_AUTONUMBERING),
    SlotAccounting::Field(F_DEFAULT_OBJECT_FORM),
    SlotAccounting::Field(F_DEFAULT_LIST_FORM),
    SlotAccounting::Field(F_DEFAULT_CHOICE_FORM),
    SlotAccounting::Field(F_POSTING),
    SlotAccounting::Field(F_REGISTER_RECORDS_DELETION),
    SlotAccounting::Field(F_REAL_TIME_POSTING),
    SlotAccounting::Field(F_BASED_ON),
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),
    SlotAccounting::Field(F_REGISTER_RECORDS),
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),
    SlotAccounting::GeneratedTypeId("Manager"),
    SlotAccounting::GeneratedValueId("Manager"),
    SlotAccounting::Field(F_SEQUENCE_FILLING),
    SlotAccounting::Field(F_INPUT_BY_STRING),
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_STANDARD_ATTRIBUTES),
    SlotAccounting::Field(F_POST_IN_PRIVILEGED_MODE),
    SlotAccounting::Field(F_UNPOST_IN_PRIVILEGED_MODE),
    SlotAccounting::Field(F_AUXILIARY_OBJECT_FORM),
    SlotAccounting::Field(F_AUXILIARY_LIST_FORM),
    SlotAccounting::Field(F_AUXILIARY_CHOICE_FORM),
    SlotAccounting::Field(F_OBJECT_PRESENTATION),
    SlotAccounting::Field(F_EXTENDED_OBJECT_PRESENTATION),
    SlotAccounting::Field(F_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXTENDED_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXPLANATION),
    SlotAccounting::Field(F_REGISTER_RECORDS_WRITING_ON_POST),
    SlotAccounting::Field(F_NUMBER_ALLOWED_LENGTH),
    SlotAccounting::Field(F_CHARACTERISTICS),
    SlotAccounting::Field(F_CREATE_ON_INPUT),
    SlotAccounting::Field(F_DATA_LOCK_FIELDS),
    SlotAccounting::FieldGroup(INPUT_MODES_GROUP),
    SlotAccounting::Field(F_CHOICE_HISTORY_ON_INPUT),
    SlotAccounting::Field(F_DATA_HISTORY),
    SlotAccounting::Field(F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE),
    SlotAccounting::Field(F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING),
];

/// Every known `Document` owner tuple revision (current + historical).
pub const OWNER_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "40",
        arity: 53,
        slots: REV_40_SLOTS,
    },
    RevisionSpec {
        revision_tag: "39",
        arity: 51,
        slots: REV_40_SLOTS.split_at(51).0,
    },
    RevisionSpec {
        revision_tag: "38",
        arity: 51,
        slots: REV_40_SLOTS.split_at(51).0,
    },
    RevisionSpec {
        revision_tag: "37",
        arity: 50,
        slots: REV_40_SLOTS.split_at(50).0,
    },
    RevisionSpec {
        revision_tag: "34",
        arity: 46,
        slots: REV_40_SLOTS.split_at(46).0,
    },
];

/// Looks up a known `Document` owner revision by `(tag, arity)`.
pub fn owner_revision(tag: &str, arity: usize) -> Option<&'static RevisionSpec> {
    OWNER_REVISIONS
        .iter()
        .find(|spec| spec.revision_tag == tag && spec.arity == arity)
}

/// Returns whether `(tag, arity)` is a recognized `Document` owner record.
pub fn is_known_owner_revision(tag: &str, arity: usize) -> bool {
    owner_revision(tag, arity).is_some()
}

/// Stored collections on a `Document` row `{1, <owner>, 5, <collections>...}` (UUID-sorted).
pub const COLLECTIONS: &[DbCollectionSpec] = &[
    DbCollectionSpec {
        class_uuid: DOCUMENT_TABULAR_SECTION_CLASS,
        xml_tag: "TabularSection",
        kind: DbCollectionKind::TabularSections(ObjectKind::DocumentTabularSection),
    },
    DbCollectionSpec {
        class_uuid: TEMPLATES_COLLECTION_CLASS,
        xml_tag: "Template",
        kind: DbCollectionKind::Templates,
    },
    DbCollectionSpec {
        class_uuid: DOCUMENT_ATTRIBUTE_CLASS,
        xml_tag: "Attribute",
        kind: DbCollectionKind::Attributes(ObjectKind::DocumentAttribute),
    },
    DbCollectionSpec {
        class_uuid: DOCUMENT_COMMAND_CLASS,
        xml_tag: "Command",
        kind: DbCollectionKind::Commands {
            kind: ObjectKind::DocumentCommand,
            owner_wrapper: true,
        },
    },
    DbCollectionSpec {
        class_uuid: DOCUMENT_FORM_CLASS,
        xml_tag: "Form",
        kind: DbCollectionKind::Forms(ObjectKind::DocumentForm),
    },
];

/// Designer XML `<ChildObjects>` emission order for `Document`.
pub const CHILD_XML_ORDER: &[&str] =
    &["Attribute", "Form", "TabularSection", "Template", "Command"];

/// Standard attribute wire markers for `Document`.
pub const STANDARD_ATTRIBUTES: &[(&str, i64)] = &[
    ("Posted", -7),
    ("Ref", -5),
    ("DeletionMark", -4),
    ("Date", -3),
    ("Number", -2),
];

/// Generated types emitted in `<InternalInfo>` / `<producedTypes>` for `Document`.
pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Object",
        designer_type_prefix: "DocumentObject",
        edt_tag: "objectType",
    },
    ProducedTypeSpec {
        category: "Ref",
        designer_type_prefix: "DocumentRef",
        edt_tag: "refType",
    },
    ProducedTypeSpec {
        category: "Selection",
        designer_type_prefix: "DocumentSelection",
        edt_tag: "selectionType",
    },
    ProducedTypeSpec {
        category: "List",
        designer_type_prefix: "DocumentList",
        edt_tag: "listType",
    },
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "DocumentManager",
        edt_tag: "managerType",
    },
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Document,
    base_profile: ProfileId::V8_3_27,
    revision: OWNER_REVISIONS[0],
    // Fields come from the EDT class hierarchy in `ResolvedSchema::resolve`.
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
