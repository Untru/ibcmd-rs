//! Declarative `ClassSchema` and versioned wire layout for `AccountingRegister`
//! and its child classes (`AccountingRegisterDimension`,
//! `AccountingRegisterResource`, `AccountingRegisterAttribute`).
//!
//! EDT class hierarchy (`MdClass.xcore`):
//! - `AccountingRegister extends BasicRegister, AdditionalIndexesContainer`
//! - `AccountingRegisterDimension extends RegisterDimension`
//! - `AccountingRegisterResource extends RegisterResource`
//! - `AccountingRegisterAttribute extends RegisterAttribute`
//!
//! Supports owner revisions `21` (30 slots), `22` (31 slots, emitted when
//! `PeriodAdjustmentLength > 0`), and historical `20` (29 slots, omits
//! `PeriodAdjustmentLength`).

use crate::basic_db_object::{
    CHOICE_HISTORY_ON_INPUT_FIELD, DbCollectionKind, DbCollectionSpec, F_AUXILIARY_LIST_FORM,
    F_CHOICE_HISTORY_ON_INPUT, F_DATA_LOCK_CONTROL_MODE, F_DEFAULT_LIST_FORM, F_EXPLANATION,
    F_EXTENDED_LIST_PRESENTATION, F_FULL_TEXT_SEARCH, F_INCLUDE_HELP_IN_CONTENTS,
    F_LIST_PRESENTATION, F_STANDARD_ATTRIBUTES, F_USE_STANDARD_COMMANDS,
    TEMPLATES_COLLECTION_CLASS, bool_field, int_field, ref_field,
};
use crate::basic_feature::{
    F_CHOICE_FOLDERS_AND_ITEMS, F_CHOICE_FORM, F_CHOICE_PARAMETER_LINKS, F_CHOICE_PARAMETERS,
    F_CREATE_ON_INPUT, F_EDIT_FORMAT, F_EXTENDED_EDIT, F_FILL_CHECKING, F_FORMAT,
    F_FULL_TEXT_SEARCH as F_FEATURE_FULL_TEXT_SEARCH, F_INDEXING, F_LINK_BY_TYPE, F_MARK_NEGATIVES,
    F_MASK, F_MAX_VALUE, F_MIN_VALUE, F_MULTI_LINE, F_PASSWORD_MODE, F_QUICK_CHOICE, F_TOOL_TIP,
    F_TYPE,
};
use crate::basic_form::ACCOUNTING_REGISTER_FORM_CLASS;
use crate::basic_register::{
    ENABLE_TOTALS_SPLITTING_FIELD, F_BINARY_DATA_STORAGE_LOCATION_USE, F_DENY_INCOMPLETE_VALUES,
    F_ENABLE_TOTALS_SPLITTING,
};
use crate::common_command::ACCOUNTING_REGISTER_COMMAND_CLASS;
use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
};
use crate::{
    BaseObjectSchema, FieldId, FieldSpec, ObjectKind, ProducedTypeSpec, ProfileDelta, ProfileId,
    RevisionSpec, SlotAccounting,
};

/// `AccountingRegister` metadata class UUID (`MdClass.xcore`).
pub const ACCOUNTING_REGISTER_CLASS: &str = "2deed9b8-0056-4ffe-a473-c20a6c32a0bc";
/// `AccountingRegisterDimension` collection class UUID.
pub const ACCOUNTING_REGISTER_DIMENSION_CLASS: &str = "35b63b9d-0adf-4625-a047-10ae874c19a3";
/// `AccountingRegisterResource` collection class UUID.
pub const ACCOUNTING_REGISTER_RESOURCE_CLASS: &str = "63405499-7491-4ce3-ac72-43433cbe4112";
/// `AccountingRegisterAttribute` collection class UUID.
pub const ACCOUNTING_REGISTER_ATTRIBUTE_CLASS: &str = "9d28ee33-9c7e-4a1b-8f13-50aa9b36607b";

/// Standard-attribute class UUID for `ExtDimensionN` (`{N-1, <class>}`).
pub const EXT_DIMENSION_STANDARD_CLASS: &str = "91162600-3161-4326-89a0-4a7cecd5092a";
/// Standard-attribute class UUID for `ExtDimensionTypeN` (`{N-1, <class>}`).
pub const EXT_DIMENSION_TYPE_STANDARD_CLASS: &str = "b3b48b29-d652-47ab-9d21-7e06768c31b5";

// ---------------------------------------------------------------------------
// Own field IDs (`MdClass.xcore` lines 4390-4475)
// ---------------------------------------------------------------------------

pub const F_CHART_OF_ACCOUNTS: FieldId = FieldId("AccountingRegister.ChartOfAccounts");
pub const F_CORRESPONDENCE: FieldId = FieldId("AccountingRegister.Correspondence");
pub const F_PERIOD_ADJUSTMENT_LENGTH: FieldId =
    FieldId("AccountingRegister.PeriodAdjustmentLength");

// Child-specific fields
pub const F_BALANCE: FieldId = FieldId("AccountingRegisterChild.Balance");
pub const F_ACCOUNTING_FLAG: FieldId = FieldId("AccountingRegisterChild.AccountingFlag");
pub const F_EXT_DIMENSION_ACCOUNTING_FLAG: FieldId =
    FieldId("AccountingRegisterResource.ExtDimensionAccountingFlag");

const ACCOUNTING_REGISTER_OWN_FIELDS: &[FieldSpec] = &[
    ref_field(
        F_CHART_OF_ACCOUNTS,
        "49a60f90-8cea-4f00-b542-d284509e6eee",
        Some("ChartOfAccounts"),
        "ChartOfAccounts",
        "chartOfAccounts",
    ),
    bool_field(
        F_CORRESPONDENCE,
        "48a45237-e4f6-4b7a-91d7-c63bc5d023d5",
        "Correspondence",
        "correspondence",
        "false",
        "false",
    ),
    int_field(
        F_PERIOD_ADJUSTMENT_LENGTH,
        "f232967b-c621-455e-a842-8a1c3e91f797",
        "PeriodAdjustmentLength",
        "periodAdjustmentLength",
        "0",
        "0",
    ),
    ENABLE_TOTALS_SPLITTING_FIELD,
];

/// Exact Designer XML `<Properties>` emission order for `AccountingRegister`.
const ACCOUNTING_REGISTER_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_USE_STANDARD_COMMANDS,
    F_INCLUDE_HELP_IN_CONTENTS,
    F_CHART_OF_ACCOUNTS,
    F_CORRESPONDENCE,
    F_PERIOD_ADJUSTMENT_LENGTH,
    F_DEFAULT_LIST_FORM,
    F_AUXILIARY_LIST_FORM,
    F_STANDARD_ATTRIBUTES,
    F_DATA_LOCK_CONTROL_MODE,
    F_ENABLE_TOTALS_SPLITTING,
    F_FULL_TEXT_SEARCH,
    F_LIST_PRESENTATION,
    F_EXTENDED_LIST_PRESENTATION,
    F_EXPLANATION,
];

/// `AccountingRegister extends BasicRegister, AdditionalIndexesContainer`.
pub const ACCOUNTING_REGISTER: ClassSchema = ClassSchema {
    class: MdClass::AccountingRegister,
    parents: &[MdClass::BasicRegister, MdClass::AdditionalIndexesContainer],
    is_abstract: false,
    header: None,
    fields: ACCOUNTING_REGISTER_OWN_FIELDS,
    transient: &[],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(ACCOUNTING_REGISTER_XML_ORDER),
    edt_order: None,
};

// ---------------------------------------------------------------------------
// Owner wire revisions (`21`, `22`, `20`)
// ---------------------------------------------------------------------------

pub const REV_21_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::GeneratedTypeId("Record"),
    SlotAccounting::GeneratedValueId("Record"),
    SlotAccounting::GeneratedTypeId("ExtDimensions"),
    SlotAccounting::GeneratedValueId("ExtDimensions"),
    SlotAccounting::GeneratedTypeId("RecordSet"),
    SlotAccounting::GeneratedValueId("RecordSet"),
    SlotAccounting::GeneratedTypeId("RecordKey"),
    SlotAccounting::GeneratedValueId("RecordKey"),
    SlotAccounting::GeneratedTypeId("Selection"),
    SlotAccounting::GeneratedValueId("Selection"),
    SlotAccounting::GeneratedTypeId("List"),
    SlotAccounting::GeneratedValueId("List"),
    SlotAccounting::GeneratedTypeId("Manager"),
    SlotAccounting::GeneratedValueId("Manager"),
    SlotAccounting::WrappedHeader,
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),
    SlotAccounting::Field(F_CHART_OF_ACCOUNTS),
    SlotAccounting::Field(F_DEFAULT_LIST_FORM),
    SlotAccounting::Field(F_CORRESPONDENCE),
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_ENABLE_TOTALS_SPLITTING),
    SlotAccounting::Field(F_STANDARD_ATTRIBUTES),
    SlotAccounting::Field(F_AUXILIARY_LIST_FORM),
    SlotAccounting::Field(F_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXTENDED_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXPLANATION),
    SlotAccounting::Field(F_PERIOD_ADJUSTMENT_LENGTH),
];

/// Revision `22` (31 slots): prepends a second `"22"` constant before the
/// generated-type pairs when `PeriodAdjustmentLength > 0`.
pub const REV_22_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::ConstDefault("22"),
    SlotAccounting::GeneratedTypeId("Record"),
    SlotAccounting::GeneratedValueId("Record"),
    SlotAccounting::GeneratedTypeId("ExtDimensions"),
    SlotAccounting::GeneratedValueId("ExtDimensions"),
    SlotAccounting::GeneratedTypeId("RecordSet"),
    SlotAccounting::GeneratedValueId("RecordSet"),
    SlotAccounting::GeneratedTypeId("RecordKey"),
    SlotAccounting::GeneratedValueId("RecordKey"),
    SlotAccounting::GeneratedTypeId("Selection"),
    SlotAccounting::GeneratedValueId("Selection"),
    SlotAccounting::GeneratedTypeId("List"),
    SlotAccounting::GeneratedValueId("List"),
    SlotAccounting::GeneratedTypeId("Manager"),
    SlotAccounting::GeneratedValueId("Manager"),
    SlotAccounting::WrappedHeader,
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),
    SlotAccounting::Field(F_CHART_OF_ACCOUNTS),
    SlotAccounting::Field(F_DEFAULT_LIST_FORM),
    SlotAccounting::Field(F_CORRESPONDENCE),
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),
    SlotAccounting::Field(F_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_ENABLE_TOTALS_SPLITTING),
    SlotAccounting::Field(F_STANDARD_ATTRIBUTES),
    SlotAccounting::Field(F_AUXILIARY_LIST_FORM),
    SlotAccounting::Field(F_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXTENDED_LIST_PRESENTATION),
    SlotAccounting::Field(F_EXPLANATION),
    SlotAccounting::Field(F_PERIOD_ADJUSTMENT_LENGTH),
];

pub const OWNER_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "21",
        arity: 30,
        slots: REV_21_SLOTS,
    },
    RevisionSpec {
        revision_tag: "21",
        arity: 29,
        slots: REV_21_SLOTS.split_at(29).0,
    },
    RevisionSpec {
        revision_tag: "22",
        arity: 31,
        slots: REV_22_SLOTS,
    },
    RevisionSpec {
        revision_tag: "20",
        arity: 29,
        slots: REV_21_SLOTS.split_at(29).0,
    },
];

pub fn owner_revision(tag: &str, arity: usize) -> Option<&'static RevisionSpec> {
    OWNER_REVISIONS
        .iter()
        .find(|spec| spec.revision_tag == tag && spec.arity == arity)
}

pub fn is_known_owner_revision(tag: &str, arity: usize) -> bool {
    owner_revision(tag, arity).is_some()
}

/// Stored collections on an `AccountingRegister` row `{1, <owner>, 6, ...}` (UUID-sorted).
pub const COLLECTIONS: &[DbCollectionSpec] = &[
    DbCollectionSpec {
        class_uuid: ACCOUNTING_REGISTER_DIMENSION_CLASS,
        xml_tag: "Dimension",
        kind: DbCollectionKind::Attributes(ObjectKind::AccountingRegisterDimension),
    },
    DbCollectionSpec {
        class_uuid: TEMPLATES_COLLECTION_CLASS,
        xml_tag: "Template",
        kind: DbCollectionKind::Templates,
    },
    DbCollectionSpec {
        class_uuid: ACCOUNTING_REGISTER_RESOURCE_CLASS,
        xml_tag: "Resource",
        kind: DbCollectionKind::Attributes(ObjectKind::AccountingRegisterResource),
    },
    DbCollectionSpec {
        class_uuid: ACCOUNTING_REGISTER_COMMAND_CLASS,
        xml_tag: "Command",
        kind: DbCollectionKind::Commands {
            kind: ObjectKind::AccountingRegisterCommand,
            owner_wrapper: false,
        },
    },
    DbCollectionSpec {
        class_uuid: ACCOUNTING_REGISTER_ATTRIBUTE_CLASS,
        xml_tag: "Attribute",
        kind: DbCollectionKind::Attributes(ObjectKind::AccountingRegisterAttribute),
    },
    DbCollectionSpec {
        class_uuid: ACCOUNTING_REGISTER_FORM_CLASS,
        xml_tag: "Form",
        kind: DbCollectionKind::Forms(ObjectKind::AccountingRegisterForm),
    },
];

/// Designer XML `<ChildObjects>` emission order for `AccountingRegister` (`Dimension` first).
pub const CHILD_XML_ORDER: &[&str] = &[
    "Dimension",
    "Resource",
    "Attribute",
    "Form",
    "Template",
    "Command",
];

pub const STANDARD_ATTRIBUTES: &[(&str, i64)] = &[
    ("PeriodAdjustment", -30),
    ("Account", -10),
    ("RecordType", -9),
    ("Active", -5),
    ("LineNumber", -4),
    ("Recorder", -3),
    ("Period", -2),
];

pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Record",
        designer_type_prefix: "AccountingRegisterRecord",
        edt_tag: "recordType",
    },
    ProducedTypeSpec {
        category: "ExtDimensions",
        designer_type_prefix: "AccountingRegisterExtDimensions",
        edt_tag: "extDimensionsType",
    },
    ProducedTypeSpec {
        category: "RecordSet",
        designer_type_prefix: "AccountingRegisterRecordSet",
        edt_tag: "recordSetType",
    },
    ProducedTypeSpec {
        category: "RecordKey",
        designer_type_prefix: "AccountingRegisterRecordKey",
        edt_tag: "recordKeyType",
    },
    ProducedTypeSpec {
        category: "Selection",
        designer_type_prefix: "AccountingRegisterSelection",
        edt_tag: "selectionType",
    },
    ProducedTypeSpec {
        category: "List",
        designer_type_prefix: "AccountingRegisterList",
        edt_tag: "listType",
    },
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "AccountingRegisterManager",
        edt_tag: "managerType",
    },
];

// ---------------------------------------------------------------------------
// Child ClassSchemas (`Dimension`, `Resource`, `Attribute`)
// ---------------------------------------------------------------------------

const BALANCE_FIELD: FieldSpec = bool_field(
    F_BALANCE,
    "3ea6b350-4e3e-431e-a01b-42c34ee6d55c",
    "Balance",
    "balance",
    "false",
    "false",
);

const ACCOUNTING_FLAG_FIELD: FieldSpec = ref_field(
    F_ACCOUNTING_FLAG,
    "2f25653c-d863-4f59-8030-e94a5edba14e",
    None,
    "AccountingFlag",
    "accountingFlag",
);

const EXT_DIMENSION_ACCOUNTING_FLAG_FIELD: FieldSpec = ref_field(
    F_EXT_DIMENSION_ACCOUNTING_FLAG,
    "d7229e32-fef1-414b-a772-4bb4969c20d6",
    None,
    "ExtDimensionAccountingFlag",
    "extDimensionAccountingFlag",
);

const ACCT_DIMENSION_OWN_FIELDS: &[FieldSpec] = &[
    CHOICE_HISTORY_ON_INPUT_FIELD,
    BALANCE_FIELD,
    ACCOUNTING_FLAG_FIELD,
];

const ACCT_RESOURCE_OWN_FIELDS: &[FieldSpec] = &[
    CHOICE_HISTORY_ON_INPUT_FIELD,
    BALANCE_FIELD,
    ACCOUNTING_FLAG_FIELD,
    EXT_DIMENSION_ACCOUNTING_FLAG_FIELD,
];

const ACCT_ATTRIBUTE_OWN_FIELDS: &[FieldSpec] = &[CHOICE_HISTORY_ON_INPUT_FIELD];

const ACCT_DIMENSION_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_TYPE,
    F_PASSWORD_MODE,
    F_FORMAT,
    F_EDIT_FORMAT,
    F_TOOL_TIP,
    F_MARK_NEGATIVES,
    F_MASK,
    F_MULTI_LINE,
    F_EXTENDED_EDIT,
    F_MIN_VALUE,
    F_MAX_VALUE,
    F_FILL_CHECKING,
    F_CHOICE_FOLDERS_AND_ITEMS,
    F_CHOICE_PARAMETER_LINKS,
    F_CHOICE_PARAMETERS,
    F_QUICK_CHOICE,
    F_CREATE_ON_INPUT,
    F_CHOICE_FORM,
    F_LINK_BY_TYPE,
    F_CHOICE_HISTORY_ON_INPUT,
    F_BALANCE,
    F_ACCOUNTING_FLAG,
    F_DENY_INCOMPLETE_VALUES,
    F_INDEXING,
    F_FEATURE_FULL_TEXT_SEARCH,
];

const ACCT_RESOURCE_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_TYPE,
    F_PASSWORD_MODE,
    F_FORMAT,
    F_EDIT_FORMAT,
    F_TOOL_TIP,
    F_MARK_NEGATIVES,
    F_MASK,
    F_MULTI_LINE,
    F_EXTENDED_EDIT,
    F_MIN_VALUE,
    F_MAX_VALUE,
    F_FILL_CHECKING,
    F_CHOICE_FOLDERS_AND_ITEMS,
    F_CHOICE_PARAMETER_LINKS,
    F_CHOICE_PARAMETERS,
    F_QUICK_CHOICE,
    F_CREATE_ON_INPUT,
    F_CHOICE_FORM,
    F_LINK_BY_TYPE,
    F_CHOICE_HISTORY_ON_INPUT,
    F_BALANCE,
    F_ACCOUNTING_FLAG,
    F_EXT_DIMENSION_ACCOUNTING_FLAG,
    F_FEATURE_FULL_TEXT_SEARCH,
];

const ACCT_ATTRIBUTE_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_TYPE,
    F_PASSWORD_MODE,
    F_FORMAT,
    F_EDIT_FORMAT,
    F_TOOL_TIP,
    F_MARK_NEGATIVES,
    F_MASK,
    F_MULTI_LINE,
    F_EXTENDED_EDIT,
    F_MIN_VALUE,
    F_MAX_VALUE,
    F_FILL_CHECKING,
    F_CHOICE_FOLDERS_AND_ITEMS,
    F_CHOICE_PARAMETER_LINKS,
    F_CHOICE_PARAMETERS,
    F_QUICK_CHOICE,
    F_CREATE_ON_INPUT,
    F_CHOICE_FORM,
    F_LINK_BY_TYPE,
    F_CHOICE_HISTORY_ON_INPUT,
    F_INDEXING,
    F_FEATURE_FULL_TEXT_SEARCH,
    F_BINARY_DATA_STORAGE_LOCATION_USE,
];

pub const ACCOUNTING_REGISTER_DIMENSION: ClassSchema = ClassSchema {
    class: MdClass::AccountingRegisterDimension,
    parents: &[MdClass::RegisterDimension],
    is_abstract: false,
    header: None,
    fields: ACCT_DIMENSION_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(ACCT_DIMENSION_XML_ORDER),
    edt_order: None,
};

pub const ACCOUNTING_REGISTER_RESOURCE: ClassSchema = ClassSchema {
    class: MdClass::AccountingRegisterResource,
    parents: &[MdClass::RegisterResource],
    is_abstract: false,
    header: None,
    fields: ACCT_RESOURCE_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(ACCT_RESOURCE_XML_ORDER),
    edt_order: None,
};

pub const ACCOUNTING_REGISTER_ATTRIBUTE: ClassSchema = ClassSchema {
    class: MdClass::AccountingRegisterAttribute,
    parents: &[MdClass::RegisterAttribute],
    is_abstract: false,
    header: None,
    fields: ACCT_ATTRIBUTE_OWN_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(ACCT_ATTRIBUTE_XML_ORDER),
    edt_order: None,
};

// ---------------------------------------------------------------------------
// Child wrapper revisions
// ---------------------------------------------------------------------------

const ACCT_DIM_REV_6_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_BALANCE),
    SlotAccounting::Field(F_ACCOUNTING_FLAG),
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_DENY_INCOMPLETE_VALUES),
    SlotAccounting::Field(F_FEATURE_FULL_TEXT_SEARCH),
];

pub const DIMENSION_REVISIONS: &[RevisionSpec] = &[RevisionSpec {
    revision_tag: "6",
    arity: 7,
    slots: ACCT_DIM_REV_6_SLOTS,
}];

const ACCT_RES_REV_2_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_BALANCE),
    SlotAccounting::Field(F_ACCOUNTING_FLAG),
    SlotAccounting::Field(F_EXT_DIMENSION_ACCOUNTING_FLAG),
    SlotAccounting::Field(F_FEATURE_FULL_TEXT_SEARCH),
];

pub const RESOURCE_REVISIONS: &[RevisionSpec] = &[RevisionSpec {
    revision_tag: "2",
    arity: 6,
    slots: ACCT_RES_REV_2_SLOTS,
}];

const ACCT_ATTR_REV_3_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_FEATURE_FULL_TEXT_SEARCH),
    SlotAccounting::Field(F_BINARY_DATA_STORAGE_LOCATION_USE),
    SlotAccounting::ConstDefault("{1,00000000-0000-0000-0000-000000000000}"),
];

const ACCT_ATTR_REV_2_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_INDEXING),
    SlotAccounting::Field(F_FEATURE_FULL_TEXT_SEARCH),
];

pub const ATTRIBUTE_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "3",
        arity: 6,
        slots: ACCT_ATTR_REV_3_SLOTS,
    },
    RevisionSpec {
        revision_tag: "2",
        arity: 4,
        slots: ACCT_ATTR_REV_2_SLOTS,
    },
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::AccountingRegister,
    base_profile: ProfileId::V8_3_27,
    revision: OWNER_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DIMENSION_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::AccountingRegisterDimension,
    base_profile: ProfileId::V8_3_27,
    revision: DIMENSION_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const RESOURCE_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::AccountingRegisterResource,
    base_profile: ProfileId::V8_3_27,
    revision: RESOURCE_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const ATTRIBUTE_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::AccountingRegisterAttribute,
    base_profile: ProfileId::V8_3_27,
    revision: ATTRIBUTE_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const DELTAS: &[ProfileDelta] = &[];
