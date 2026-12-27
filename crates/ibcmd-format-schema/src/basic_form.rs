//! Declarative descriptor-only class hierarchy for `BasicForm`, `CatalogForm`,
//! and `DocumentForm` (`MdClass.xcore`).
//!
//! Managed form bodies (`Ext/Form.xml`) are out of scope here; this module
//! models only the metadata descriptor record (`{12|13|14|15, <header>, ...}`).

use crate::basic_db_object::{bool_field, enum_field};
use crate::md_object::{
    ClassSchema, F_ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR, F_COMMENT, F_EXTENDED_OBJECT,
    F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass, TransientField,
};
use crate::{
    BaseObjectSchema, BraceSlot, DeltaField, EdtBinding, EdtListMode, EnumEntry, FieldId,
    FieldSpec, ObjectKind, OrderAnchor, ProfileDelta, ProfileId, RevisionSpec, SchemaRevision,
    SlotAccounting, ValueKind, ValueMap, XmlBinding, XmlEmptyStyle,
};

/// XML property carried by the CommonForm wrapper's commands atom.
pub const COMMON_FORM_COMMANDS: &str = "UseStandardCommands";

/// CommonForm wraps the BasicForm descriptor with its own properties.
/// A command index consumes this prefix. Full descriptors also require an empty tail.
pub struct CommonFormWrapper<'a, T> {
    pub record: &'a T,
    pub presentation: &'a T,
    pub explanation: &'a T,
    pub commands: &'a T,
    pub tail: &'a [T],
}

pub fn common_form_wrapper<T>(
    fields: &[T],
    atom: impl FnOnce(&T) -> Option<&str>,
) -> Option<CommonFormWrapper<'_, T>> {
    let [tag, record, presentation, explanation, commands, tail @ ..] = fields else {
        return None;
    };
    (atom(tag)? == "4").then_some(CommonFormWrapper {
        record,
        presentation,
        explanation,
        commands,
        tail,
    })
}

/// Platform class UUID of `CatalogForm` collection.
pub const CATALOG_FORM_CLASS: &str = "fdf816d2-1ead-11d5-b975-0050bae0a95d";

/// Platform class UUID of `DocumentForm` collection.
pub const DOCUMENT_FORM_CLASS: &str = "fb880e93-47d7-4127-9357-a20e69c17545";

/// Platform class UUID of `InformationRegisterForm` collection.
pub const INFORMATION_REGISTER_FORM_CLASS: &str = "13134204-f60b-11d5-a3c7-0050bae0a776";

/// Platform class UUID of `AccumulationRegisterForm` collection.
pub const ACCUMULATION_REGISTER_FORM_CLASS: &str = "b64d9a44-1642-11d6-a3c7-0050bae0a776";

/// Platform class UUID of `AccountingRegisterForm` collection.
pub const ACCOUNTING_REGISTER_FORM_CLASS: &str = "d3b5d6eb-4ea2-4610-a3e2-624d4e815934";

/// Platform class UUID of `CalculationRegisterForm` collection.
pub const CALCULATION_REGISTER_FORM_CLASS: &str = "a2cb086c-db98-43e4-a1a9-0760ab048f8d";

/// Platform class UUID of `TableForm` (`ExternalDataSourceTableForm`) collection.
pub const EXTERNAL_DATA_SOURCE_TABLE_FORM_CLASS: &str = "17816ebc-4068-496e-adc4-8879945a832f";

/// Platform class UUID of `CubeForm` (`ExternalDataSourceCubeForm`) collection.
pub const EXTERNAL_DATA_SOURCE_CUBE_FORM_CLASS: &str = "3448e506-5add-4fce-a604-7305466b2d8e";

/// Platform class UUID of `DimensionTableForm` collection.
pub const EXTERNAL_DATA_SOURCE_DIMENSION_TABLE_FORM_CLASS: &str =
    "2367cec0-5648-49d7-95f0-76d387653517";

/// Typed-value class UUID for `ApplicationUsePurpose` entries in `{N,{"#",<class>,<code>}...}`.
pub use crate::configuration_root::USE_PURPOSE_CLASS_ID as USE_PURPOSE_CLASS;

pub const MANAGED_FORM: EnumEntry = EnumEntry {
    brace: "1",
    xml: Some("Managed"),
    edt: Some("Managed"),
};

pub const ORDINARY_FORM: EnumEntry = EnumEntry {
    brace: "0",
    xml: Some("Ordinary"),
    edt: Some("Ordinary"),
};

/// `FormType` (`Ordinary` 0, `Managed` 1).
pub const FORM_TYPE_VALUES: ValueMap = ValueMap::new(&[ORDINARY_FORM, MANAGED_FORM]);

pub(crate) const PLATFORM_APPLICATION: EnumEntry = EnumEntry {
    brace: "1",
    xml: Some("PlatformApplication"),
    edt: Some("PersonalComputer"),
};

/// `ApplicationUsePurpose` (`PlatformApplication` 1, `MobilePlatformApplication` 2).
pub const USE_PURPOSE_VALUES: ValueMap = ValueMap::new(&[
    PLATFORM_APPLICATION,
    EnumEntry {
        brace: "2",
        xml: Some("MobilePlatformApplication"),
        edt: Some("MobileDevice"),
    },
]);

/// `FormPreferableInterface` (`UseInInterfaceCompatibilityMode`, since 8.5.1).
pub const INTERFACE_COMPATIBILITY_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Any"),
        edt: Some("Any"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Taxi"),
        edt: Some("Taxi"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("Version85"),
        edt: Some("Version85"),
    },
]);

pub const F_FORM_TYPE: FieldId = FieldId("BasicForm.FormType");
pub const F_INCLUDE_HELP_IN_CONTENTS: FieldId = FieldId("BasicForm.IncludeHelpInContents");
pub const F_USE_PURPOSES: FieldId = FieldId("BasicForm.UsePurposes");
pub const USE_PURPOSES_GUID: &str = "da648ef9-2f12-418f-8e2f-8956bc10a66f";
pub const F_USE_IN_INTERFACE_COMPATIBILITY_MODE: FieldId =
    FieldId("BasicForm.UseInInterfaceCompatibilityMode");

const BASIC_FORM_FIELDS: &[FieldSpec] = &[
    enum_field(
        F_FORM_TYPE,
        "e3331ed0-3854-478d-b6b5-4f14acdd6edb",
        &FORM_TYPE_VALUES,
        "FormType",
        "formType",
        "Managed",
        "Managed",
    ),
    bool_field(
        F_INCLUDE_HELP_IN_CONTENTS,
        "1f2b167a-25fe-4f47-8710-933567dfa7d9",
        "IncludeHelpInContents",
        "includeHelpInContents",
        "false",
        "false",
    ),
    FieldSpec {
        id: F_USE_PURPOSES,
        property_id: Some(USE_PURPOSES_GUID),
        since: SchemaRevision::V3,
        value_kind: ValueKind::EnumList(&USE_PURPOSE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "UsePurposes",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "usePurposes",
            implicit_default: None,
            list_mode: EdtListMode::RepeatedSibling,
        }),
        si: None,
    },
];

const V8_5_1_INTERFACE_MODE_FIELD: FieldSpec = FieldSpec {
    min_profile: ProfileId::V8_5_1,
    ..enum_field(
        F_USE_IN_INTERFACE_COMPATIBILITY_MODE,
        "c137bf33-c377-41a9-a131-f0c6ef763891",
        &INTERFACE_COMPATIBILITY_MODE_VALUES,
        "UseInInterfaceCompatibilityMode",
        "useInInterfaceCompatibilityMode",
        "Any",
        "Any",
    )
};

const BASIC_FORM_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_FORM_TYPE,
    F_INCLUDE_HELP_IN_CONTENTS,
    F_USE_PURPOSES,
];

/// `abstract class BasicForm extends MdObject` (descriptor only).
pub const BASIC_FORM: ClassSchema = ClassSchema {
    class: MdClass::BasicForm,
    parents: &[MdClass::MdObject],
    is_abstract: true,
    header: None,
    fields: BASIC_FORM_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("BasicForm.Form"),
            property_id: Some("32e087ab-1491-49b6-aba7-43571b41ac2b"),
            edt_tag: "form",
            xml_tag: Some("Form"),
        },
        TransientField {
            id: FieldId("BasicForm.Help"),
            property_id: Some("038b5c85-fb1c-4082-9c4c-e69f8928bf3a"),
            edt_tag: "help",
            xml_tag: Some("Help"),
        },
        TransientField {
            id: FieldId("BasicForm.SuppressObject"),
            property_id: Some("00146f2b-297f-48f4-a024-3cbe4bf05120"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(BASIC_FORM_XML_ORDER),
    edt_order: None,
};

/// `class CatalogForm extends BasicForm` (descriptor only).
pub const CATALOG_FORM: ClassSchema = ClassSchema {
    class: MdClass::CatalogForm,
    parents: &[MdClass::BasicForm],
    is_abstract: false,
    header: None,
    fields: &[],
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

/// `class DocumentForm extends BasicForm` (descriptor only).
pub const DOCUMENT_FORM: ClassSchema = form_subclass(MdClass::DocumentForm);
pub const EXCHANGE_PLAN_FORM: ClassSchema = form_subclass(MdClass::ExchangePlanForm);
pub const CHART_OF_CHARACTERISTIC_TYPES_FORM: ClassSchema =
    form_subclass(MdClass::ChartOfCharacteristicTypesForm);
pub const CHART_OF_ACCOUNTS_FORM: ClassSchema = form_subclass(MdClass::ChartOfAccountsForm);
pub const CHART_OF_CALCULATION_TYPES_FORM: ClassSchema =
    form_subclass(MdClass::ChartOfCalculationTypesForm);
pub const BUSINESS_PROCESS_FORM: ClassSchema = form_subclass(MdClass::BusinessProcessForm);
pub const TASK_FORM: ClassSchema = form_subclass(MdClass::TaskForm);
pub const ENUM_FORM: ClassSchema = form_subclass(MdClass::EnumForm);
pub const DOCUMENT_JOURNAL_FORM: ClassSchema = form_subclass(MdClass::DocumentJournalForm);
pub const REPORT_FORM: ClassSchema = form_subclass(MdClass::ReportForm);
pub const DATA_PROCESSOR_FORM: ClassSchema = form_subclass(MdClass::DataProcessorForm);

const fn form_subclass(class: MdClass) -> ClassSchema {
    ClassSchema {
        class,
        parents: &[MdClass::BasicForm],
        is_abstract: false,
        header: None,
        fields: &[],
        transient: &[],
        produced_types: &[],
        inline_children: &[],
        xml_order: None,
        edt_order: None,
    }
}

const fn owned_form_class(class: MdClass) -> ClassSchema {
    ClassSchema {
        class,
        parents: &[MdClass::BasicForm],
        is_abstract: false,
        header: None,
        fields: &[],
        transient: &[],
        produced_types: &[],
        inline_children: &[],
        xml_order: None,
        edt_order: None,
    }
}

pub const INFORMATION_REGISTER_FORM: ClassSchema =
    owned_form_class(MdClass::InformationRegisterForm);
pub const ACCUMULATION_REGISTER_FORM: ClassSchema =
    owned_form_class(MdClass::AccumulationRegisterForm);
pub const ACCOUNTING_REGISTER_FORM: ClassSchema = owned_form_class(MdClass::AccountingRegisterForm);
pub const CALCULATION_REGISTER_FORM: ClassSchema =
    owned_form_class(MdClass::CalculationRegisterForm);
pub const EXTERNAL_DATA_SOURCE_TABLE_FORM: ClassSchema =
    owned_form_class(MdClass::ExternalDataSourceTableForm);
pub const EXTERNAL_DATA_SOURCE_CUBE_FORM: ClassSchema =
    owned_form_class(MdClass::ExternalDataSourceCubeForm);
pub const EXTERNAL_DATA_SOURCE_DIMENSION_TABLE_FORM: ClassSchema =
    owned_form_class(MdClass::ExternalDataSourceDimensionTableForm);

const REV_13_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),
    SlotAccounting::Field(F_FORM_TYPE),
    SlotAccounting::Field(F_USE_PURPOSES),
];

const REV_14_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),
    SlotAccounting::Field(F_FORM_TYPE),
    SlotAccounting::Field(F_USE_PURPOSES),
    SlotAccounting::Field(F_USE_IN_INTERFACE_COMPATIBILITY_MODE),
];

const REV_15_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),
    SlotAccounting::Field(F_FORM_TYPE),
    SlotAccounting::Field(F_USE_PURPOSES),
    SlotAccounting::Field(F_USE_IN_INTERFACE_COMPATIBILITY_MODE),
    SlotAccounting::Field(F_ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR),
];

/// Five-field records found with a separate presentation in older wrappers.
pub const LEGACY_FORM_TAG: &str = "12";
pub const BASE_FORM_TAG: &str = "13";

pub const FORM_DESCRIPTOR_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "15",
        arity: 7,
        slots: REV_15_SLOTS,
    },
    RevisionSpec {
        revision_tag: "14",
        arity: 6,
        slots: REV_14_SLOTS,
    },
    // A wrapped rev-14 record can omit the trailing mode, which implies Any.
    // Writers always emit the mode for this revision.
    RevisionSpec {
        revision_tag: "14",
        arity: REV_13_SLOTS.len(),
        slots: REV_13_SLOTS,
    },
    RevisionSpec {
        revision_tag: BASE_FORM_TAG,
        arity: 5,
        slots: REV_13_SLOTS,
    },
    RevisionSpec {
        revision_tag: LEGACY_FORM_TAG,
        arity: 5,
        slots: REV_13_SLOTS,
    },
];

pub fn form_descriptor_revision(tag: &str, arity: usize) -> Option<&'static RevisionSpec> {
    FORM_DESCRIPTOR_REVISIONS
        .iter()
        .find(|spec| spec.revision_tag == tag && spec.arity == arity)
}

const V8_5_1_ADDED: &[DeltaField] = &[DeltaField {
    spec: V8_5_1_INTERFACE_MODE_FIELD,
    xml_anchor: OrderAnchor::After("UsePurposes"),
    edt_anchor: Some(OrderAnchor::After("usePurposes")),
}];

pub const DELTAS: &[ProfileDelta] = &[
    ProfileDelta {
        profile: ProfileId::V8_5_1,
        revision_override: Some(RevisionSpec {
            revision_tag: "14",
            arity: 6,
            slots: REV_14_SLOTS,
        }),
        added_fields: V8_5_1_ADDED,
        override_fields: &[],
        compatibility_rules: &[],
    },
    ProfileDelta {
        profile: ProfileId::V8_5_4,
        revision_override: Some(RevisionSpec {
            revision_tag: "15",
            arity: 7,
            slots: REV_15_SLOTS,
        }),
        added_fields: &[DeltaField {
            spec: crate::md_object::ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR_FIELD,
            xml_anchor: OrderAnchor::After("ActionOnConfigurationObjectMissing"),
            edt_anchor: None,
        }],
        override_fields: &[],
        compatibility_rules: &[],
    },
];

const fn form_base(kind: ObjectKind) -> BaseObjectSchema {
    BaseObjectSchema {
        kind,
        base_profile: ProfileId::V8_3_27,
        revision: RevisionSpec {
            revision_tag: BASE_FORM_TAG,
            arity: 5,
            slots: REV_13_SLOTS,
        },
        fields: &[],
        child_collection_class: None,
        child_xml_tag: None,
        child_edt_tag: None,
    }
}

pub const FORM_DESCRIPTOR_BASE: BaseObjectSchema = form_base(ObjectKind::FormDescriptor);
pub const CATALOG_FORM_BASE: BaseObjectSchema = form_base(ObjectKind::CatalogForm);
pub const DOCUMENT_FORM_BASE: BaseObjectSchema = form_base(ObjectKind::DocumentForm);
pub const EXCHANGE_PLAN_FORM_BASE: BaseObjectSchema = form_base(ObjectKind::ExchangePlanForm);
pub const CHART_OF_CHARACTERISTIC_TYPES_FORM_BASE: BaseObjectSchema =
    form_base(ObjectKind::ChartOfCharacteristicTypesForm);
pub const CHART_OF_ACCOUNTS_FORM_BASE: BaseObjectSchema =
    form_base(ObjectKind::ChartOfAccountsForm);
pub const CHART_OF_CALCULATION_TYPES_FORM_BASE: BaseObjectSchema =
    form_base(ObjectKind::ChartOfCalculationTypesForm);
pub const BUSINESS_PROCESS_FORM_BASE: BaseObjectSchema = form_base(ObjectKind::BusinessProcessForm);
pub const TASK_FORM_BASE: BaseObjectSchema = form_base(ObjectKind::TaskForm);
pub const ENUM_FORM_BASE: BaseObjectSchema = form_base(ObjectKind::EnumForm);
pub const DOCUMENT_JOURNAL_FORM_BASE: BaseObjectSchema = form_base(ObjectKind::DocumentJournalForm);
pub const REPORT_FORM_BASE: BaseObjectSchema = form_base(ObjectKind::ReportForm);
pub const DATA_PROCESSOR_FORM_BASE: BaseObjectSchema = form_base(ObjectKind::DataProcessorForm);
pub const INFORMATION_REGISTER_FORM_BASE: BaseObjectSchema =
    form_base(ObjectKind::InformationRegisterForm);
pub const ACCUMULATION_REGISTER_FORM_BASE: BaseObjectSchema =
    form_base(ObjectKind::AccumulationRegisterForm);
pub const ACCOUNTING_REGISTER_FORM_BASE: BaseObjectSchema =
    form_base(ObjectKind::AccountingRegisterForm);
pub const CALCULATION_REGISTER_FORM_BASE: BaseObjectSchema =
    form_base(ObjectKind::CalculationRegisterForm);
pub const EXTERNAL_DATA_SOURCE_TABLE_FORM_BASE: BaseObjectSchema =
    form_base(ObjectKind::ExternalDataSourceTableForm);
pub const EXTERNAL_DATA_SOURCE_CUBE_FORM_BASE: BaseObjectSchema =
    form_base(ObjectKind::ExternalDataSourceCubeForm);
pub const EXTERNAL_DATA_SOURCE_DIMENSION_TABLE_FORM_BASE: BaseObjectSchema =
    form_base(ObjectKind::ExternalDataSourceDimensionTableForm);
