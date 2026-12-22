//! Declarative format schema for `Constant`
//! (`Constant extends BasicFeature, DataHistorySupport`).
//!
//! Native brace row:
//! - Current rev `16` (17 slots):
//!   `{1, {16, <attribute_body_27>, <Manager ids>, <ValueManager ids>, DataLockControlMode, UseStandardCommands, ExtendedPresentation, Explanation, DefaultForm, <ignored_slot_11=0>, DataHistory, <ValueKey ids>, UpdateDataHistoryImmediatelyAfterWrite, ExecuteAfterWriteDataHistoryVersionProcessing}, 0}`
//! - Historical rev `14` (12 slots):
//!   Omits `DataHistory`, `ValueKey`, `UpdateDataHistoryImmediatelyAfterWrite`, and
//!   `ExecuteAfterWriteDataHistoryVersionProcessing`. Decodable to canonical IR via
//!   `decode_tuple_with_revision`, while 8.3.27 export fails closed on rev 14 because
//!   `ConstantValueKey` is absent.

use crate::basic_db_object::{
    CHOICE_HISTORY_ON_INPUT_FIELD, DATA_LOCK_CONTROL_MODE_VALUES, F_CHOICE_HISTORY_ON_INPUT,
    F_DATA_HISTORY,
};
use crate::basic_feature::{
    F_CHOICE_FOLDERS_AND_ITEMS, F_CHOICE_FORM, F_CHOICE_PARAMETER_LINKS, F_CHOICE_PARAMETERS,
    F_EDIT_FORMAT, F_EXTENDED_EDIT, F_FILL_CHECKING, F_FORMAT, F_LINK_BY_TYPE, F_MARK_NEGATIVES,
    F_MASK, F_MAX_VALUE, F_MIN_VALUE, F_MULTI_LINE, F_PASSWORD_MODE, F_QUICK_CHOICE, F_TOOL_TIP,
    F_TYPE,
};
use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
    TransientField,
};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec, ObjectKind,
    ProducedTypeSpec, ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting,
    ValueKind, XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "Constant";
pub const CLASS_ID: &str = "0195e80c-b157-11d4-9435-004095e12fc7";

pub const PRODUCED_TYPES: &[ProducedTypeSpec] = &[
    ProducedTypeSpec {
        category: "Manager",
        designer_type_prefix: "ConstantManager",
        edt_tag: "managerType",
    },
    ProducedTypeSpec {
        category: "ValueManager",
        designer_type_prefix: "ConstantValueManager",
        edt_tag: "valueManagerType",
    },
    ProducedTypeSpec {
        category: "ValueKey",
        designer_type_prefix: "ConstantValueKey",
        edt_tag: "valueKeyType",
    },
];

pub const F_USE_STANDARD_COMMANDS: FieldId = FieldId("Constant.UseStandardCommands");
pub const F_DEFAULT_FORM: FieldId = FieldId("Constant.DefaultForm");
pub const F_EXTENDED_PRESENTATION: FieldId = FieldId("Constant.ExtendedPresentation");
pub const F_EXPLANATION: FieldId = FieldId("Constant.Explanation");
pub const F_DATA_LOCK_CONTROL_MODE: FieldId = FieldId("Constant.DataLockControlMode");
pub const F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE: FieldId =
    FieldId("Constant.UpdateDataHistoryImmediatelyAfterWrite");
pub const F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING: FieldId =
    FieldId("Constant.ExecuteAfterWriteDataHistoryVersionProcessing");

const OWN_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_USE_STANDARD_COMMANDS,
        property_id: Some("d7be18bc-9899-48dd-8100-92dafc4dedea"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "UseStandardCommands",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "useStandardCommands",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_DEFAULT_FORM,
        property_id: Some("3e8c558e-64b4-405d-8ad3-7faf63b866ba"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRef {
            expected_kind: None,
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "DefaultForm",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "defaultForm",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_EXTENDED_PRESENTATION,
        property_id: Some("c9ba86bf-a1e7-440f-9450-adb61f886f88"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "ExtendedPresentation",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "extendedPresentation",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_EXPLANATION,
        property_id: Some("719346a1-02d5-4311-a141-4d22470a7ac3"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Explanation",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "explanation",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    CHOICE_HISTORY_ON_INPUT_FIELD,
    FieldSpec {
        id: F_DATA_LOCK_CONTROL_MODE,
        property_id: Some("09c14dad-bd23-4d30-9c09-20ca3e5cd9f0"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&DATA_LOCK_CONTROL_MODE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "DataLockControlMode",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("Automatic"),
        },
        edt: Some(EdtBinding {
            tag: "dataLockControlMode",
            implicit_default: Some("Automatic"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE,
        property_id: Some("0912c390-3c7e-4de9-abd0-f9c9cb19f0e6"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "UpdateDataHistoryImmediatelyAfterWrite",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "updateDataHistoryImmediatelyAfterWrite",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING,
        property_id: Some("c4986a1c-1315-4f86-9587-f1d116329b58"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "ExecuteAfterWriteDataHistoryVersionProcessing",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "executeAfterWriteDataHistoryVersionProcessing",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

const XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_TYPE,
    F_USE_STANDARD_COMMANDS,
    F_DEFAULT_FORM,
    F_EXTENDED_PRESENTATION,
    F_EXPLANATION,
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
    F_CHOICE_FORM,
    F_LINK_BY_TYPE,
    F_CHOICE_HISTORY_ON_INPUT,
    F_DATA_LOCK_CONTROL_MODE,
    F_DATA_HISTORY,
    F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE,
    F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING,
];

const EDT_ORDER: &[FieldId] = &[
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_OBJECT_BELONGING,
    F_EXTENDED_OBJECT,
    F_TYPE,
    F_USE_STANDARD_COMMANDS,
    F_DEFAULT_FORM,
    F_EXTENDED_PRESENTATION,
    F_EXPLANATION,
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
    F_CHOICE_FORM,
    F_LINK_BY_TYPE,
    F_CHOICE_HISTORY_ON_INPUT,
    F_DATA_LOCK_CONTROL_MODE,
    F_DATA_HISTORY,
    F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE,
    F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING,
];

pub const CONSTANT: ClassSchema = ClassSchema {
    class: MdClass::Constant,
    parents: &[MdClass::BasicFeature, MdClass::DataHistorySupport],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("Constant.ValueManagerModule"),
            property_id: Some("3e58c91f-9aaa-4f42-8999-4baf33907b75"),
            edt_tag: "valueManagerModule",
            xml_tag: Some("ValueManagerModule"),
        },
        TransientField {
            id: FieldId("Constant.ManagerModule"),
            property_id: Some("d1b64a2c-8078-4982-8190-8f81aefda192"),
            edt_tag: "managerModule",
            xml_tag: Some("ManagerModule"),
        },
        TransientField {
            id: FieldId("Constant.SuppressObject"),
            property_id: Some("2369431b-faf8-4eb6-983c-bb60488af161"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: PRODUCED_TYPES,
    inline_children: &[],
    xml_order: Some(XML_ORDER),
    edt_order: Some(EDT_ORDER),
};

/// The carrier has no Designer XML property. Preserve it from the active
/// descriptor when staging an incremental patch.
pub const UNREPRESENTED_SLOT: usize = 11;

/// Historical revision `14` (12 slots, pre-`DataHistory` and pre-`ValueKey`).
pub const REV_14_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::AttributeBody,
    SlotAccounting::GeneratedTypeId("Manager"),
    SlotAccounting::GeneratedValueId("Manager"),
    SlotAccounting::GeneratedTypeId("ValueManager"),
    SlotAccounting::GeneratedValueId("ValueManager"),
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),
    SlotAccounting::Field(F_EXTENDED_PRESENTATION),
    SlotAccounting::Field(F_EXPLANATION),
    SlotAccounting::Field(F_DEFAULT_FORM),
    SlotAccounting::IgnoredWithDefault("0"),
];

pub const REV_14_SPEC: RevisionSpec = RevisionSpec {
    revision_tag: "14",
    arity: 12,
    slots: REV_14_SLOTS,
};

/// Historical revision `15` (15 slots): carries `DataHistory` and the
/// `ValueKey` generated-type ids, but predates the two trailing data-history
/// flags added in revision 16.
const REV_15_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::AttributeBody,
    SlotAccounting::GeneratedTypeId("Manager"),
    SlotAccounting::GeneratedValueId("Manager"),
    SlotAccounting::GeneratedTypeId("ValueManager"),
    SlotAccounting::GeneratedValueId("ValueManager"),
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),
    SlotAccounting::Field(F_EXTENDED_PRESENTATION),
    SlotAccounting::Field(F_EXPLANATION),
    SlotAccounting::Field(F_DEFAULT_FORM),
    SlotAccounting::IgnoredWithDefault("0"),
    SlotAccounting::Field(F_DATA_HISTORY),
    SlotAccounting::GeneratedTypeId("ValueKey"),
    SlotAccounting::GeneratedValueId("ValueKey"),
];

pub const REV_15_SPEC: RevisionSpec = RevisionSpec {
    revision_tag: "15",
    arity: 15,
    slots: REV_15_SLOTS,
};

/// Current revision `16` (17 slots).
const REV_16_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::AttributeBody,
    SlotAccounting::GeneratedTypeId("Manager"),
    SlotAccounting::GeneratedValueId("Manager"),
    SlotAccounting::GeneratedTypeId("ValueManager"),
    SlotAccounting::GeneratedValueId("ValueManager"),
    SlotAccounting::Field(F_DATA_LOCK_CONTROL_MODE),
    SlotAccounting::Field(F_USE_STANDARD_COMMANDS),
    SlotAccounting::Field(F_EXTENDED_PRESENTATION),
    SlotAccounting::Field(F_EXPLANATION),
    SlotAccounting::Field(F_DEFAULT_FORM),
    SlotAccounting::IgnoredWithDefault("0"),
    SlotAccounting::Field(F_DATA_HISTORY),
    SlotAccounting::GeneratedTypeId("ValueKey"),
    SlotAccounting::GeneratedValueId("ValueKey"),
    SlotAccounting::Field(F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE),
    SlotAccounting::Field(F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Constant,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "16",
        arity: 17,
        slots: REV_16_SLOTS,
    },
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub fn record_revision(tag: &str, arity: usize) -> Option<&'static RevisionSpec> {
    [&BASE.revision, &REV_15_SPEC, &REV_14_SPEC]
        .into_iter()
        .find(|spec| spec.revision_tag == tag && spec.arity == arity)
}

pub const DELTAS: &[ProfileDelta] = &[];
