//! Single bidirectional schema table for adopted-object property UUIDs in 1C
//! configuration extensions (`Meaning` <-> property GUID).
//!
//! Replaces the previously duplicated `meaning()` match and `guid_for::IDS`
//! table in `ibcmd-dump/src/mssql_dump/extension/properties.rs`.

use crate::{FieldSpec, basic_db_object as db, business_process, information_register, task};

const fn field_guid(field: &FieldSpec) -> &'static str {
    field.property_id.expect("adopted field must have a GUID")
}

/// What an id in an adopted header stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meaning {
    /// An ordinary property printed in `<Properties>`.
    Property(&'static str),
    /// A value that also carries an `Extended` state when overridden.
    PropertyWithState(&'static str),
    /// A module, form, rights, or command-interface block printed under `<InternalInfo>`.
    Block(&'static str),
    /// A property the extension can add values to (`MultiState` or ordinary).
    Multi(&'static str),
    /// `ExtendedConfigurationObject`.
    ExtendedObject,
    /// An overridden block the platform lists in the header with no XML form.
    Hidden(&'static str),
    /// One member of a property group that always appears whole.
    Group(&'static str),
}

pub const TYPE_PROPERTY: &str = "b1053250-abe6-11d4-9434-004095e12fc7";
pub const SYNONYM_PROPERTY: &str = "cf4abea3-37b2-11d4-940f-008048da11f9";
pub const EXTENDED_OBJECT_PROPERTY: &str = "9595ddd6-e72c-47ad-a156-672db811628c";
/// A controlled ExtendedConfigurationObject immediately follows this member
/// of the adopted object's Properties block, before kind-specific properties.
pub const EXTENDED_OBJECT_PREDECESSOR: &str = "Comment";

pub const EXTENSION_DEFAULT_SEARCH_FORM_PROPERTY: &str = "5e3c8a23-7453-4785-a338-2c0d78700e74";
pub const EXTENSION_DEFAULT_STYLE_PROPERTY: &str = "ac8f7099-e6c4-4a11-aa97-26105d03cfbc";
pub const CONSTANT_DEFAULT_FORM_PROPERTY: &str = "3e8c558e-64b4-405d-8ad3-7faf63b866ba";
pub const INFORMATION_REGISTER_DEFAULT_LIST_FORM_PROPERTY: &str =
    field_guid(&db::DEFAULT_LIST_FORM_FIELD);

pub fn is_type_property(guid: &str) -> bool {
    guid.eq_ignore_ascii_case(TYPE_PROPERTY)
}

/// Whether a property or block may appear in an adopted header with state 0
/// (`STATE_NOT_CONTROLLED`) without overriding the base object or contributing
/// an `xr:PropertyState` or `<ExtendedConfigurationObject>`.
pub fn allows_uncontrolled(meaning: Meaning) -> bool {
    matches!(
        meaning,
        Meaning::Property(_)
            | Meaning::PropertyWithState(_)
            | Meaning::Multi(_)
            | Meaning::ExtendedObject
            | Meaning::Block("Template")
    )
}

struct UncontrolledPropertyRule {
    elements: &'static [&'static str],
    guid: &'static str,
}

const fn uncontrolled_rule(
    elements: &'static [&'static str],
    guid: &'static str,
) -> UncontrolledPropertyRule {
    UncontrolledPropertyRule { elements, guid }
}

/// Known `(element, guid)` pairs verified in Designer 8.3.27.2342 for
/// uncontrolled state `0` (`STATE_NOT_CONTROLLED`), where Designer emits the
/// same object XML as when the property entry is absent. Controlled states
/// (`2`/`3`) remain fail-closed until verified against Designer XML output.
const UNCONTROLLED_ONLY_RULES: &[UncontrolledPropertyRule] = &[
    // CommonPicture.AvailabilityForChoice
    uncontrolled_rule(&["CommonPicture"], "475defa1-3251-4561-b313-24639a93ed63"),
    uncontrolled_rule(&["CommonPicture"], "d44b8a1c-43c9-408d-a415-861b6f9005f5"),
    uncontrolled_rule(
        &[
            "Document",
            "AccumulationRegister",
            "BusinessProcess",
            "Catalog",
            "Enum",
            "InformationRegister",
        ],
        field_guid(&db::AUXILIARY_LIST_FORM_FIELD),
    ),
    uncontrolled_rule(
        &["BusinessProcess", "Catalog", "Document", "Enum"],
        field_guid(&db::AUXILIARY_CHOICE_FORM_FIELD),
    ),
    uncontrolled_rule(
        &["BusinessProcess", "Catalog", "Document"],
        field_guid(&db::AUXILIARY_OBJECT_FORM_FIELD),
    ),
    uncontrolled_rule(
        &["DataProcessor", "Report"],
        field_guid(&db::AUXILIARY_FORM_FIELD),
    ),
    uncontrolled_rule(
        &["Dimension"],
        field_guid(&information_register::MASTER_FIELD),
    ),
    uncontrolled_rule(
        &["BusinessProcess"],
        field_guid(&db::NUMBER_ALLOWED_LENGTH_FIELD),
    ),
    // CommonTemplate.TemplateType (always printed regardless of state 0)
    uncontrolled_rule(&["CommonTemplate"], "84bb2ea5-9bcf-47e8-9d48-1b72249944a9"),
    // Report.AuxiliarySettingsForm
    uncontrolled_rule(&["Report"], "4f4cf10a-99fa-4139-9a31-731e409d3a9e"),
    // Subsystem.Picture
    uncontrolled_rule(&["Subsystem"], "58e51e5d-aee0-41ea-89c0-b0962a74d237"),
    // BusinessProcess.DefaultObjectForm
    uncontrolled_rule(&["BusinessProcess"], "b69601f3-4cf6-11d4-9415-008048da11f9"),
    uncontrolled_rule(
        &["BusinessProcess", "Enum"],
        field_guid(&db::DEFAULT_LIST_FORM_FIELD),
    ),
    uncontrolled_rule(
        &["BusinessProcess", "Enum"],
        field_guid(&db::DEFAULT_CHOICE_FORM_FIELD),
    ),
    // InformationRegister.AuxiliaryRecordForm
    uncontrolled_rule(
        &["InformationRegister"],
        "5b0405ec-b187-4828-a005-f15921422b2b",
    ),
];

/// Whether `(element, guid)` may appear in an adopted header with state 0
/// (`STATE_NOT_CONTROLLED`).
pub fn allows_uncontrolled_property(element: &str, guid: &str) -> bool {
    if let Some(found) = meaning_for_state(element, guid, 0) {
        return allows_uncontrolled(found);
    }
    UNCONTROLLED_ONLY_RULES
        .iter()
        .any(|entry| entry.guid == guid && entry.elements.contains(&element))
}

/// Whether an adopted default-form property written empty (`<Prop/>`) omits
/// `<xr:PropertyState>Extended</xr:PropertyState>` even when its stored
/// adoption header has state 3.
pub fn suppresses_empty_extended_state(element: &str, name: &str) -> bool {
    matches!(
        (element, name),
        ("Constant" | "DataProcessor", "DefaultForm")
            | ("InformationRegister", "DefaultListForm")
            | (
                "Catalog" | "ChartOfCharacteristicTypes",
                "DefaultFolderForm" | "DefaultFolderChoiceForm"
            )
    )
}

#[derive(Clone, Copy)]
enum PropertyStates {
    Standard,
    RecordedOnly,
    UncontrolledOrExtended,
}

impl PropertyStates {
    fn allows(self, state: u8) -> bool {
        match self {
            Self::Standard => true,
            Self::RecordedOnly => state == 2,
            Self::UncontrolledOrExtended => matches!(state, 0 | 3),
        }
    }

    fn implicit_state(self) -> u8 {
        match self {
            Self::Standard | Self::RecordedOnly => 2,
            Self::UncontrolledOrExtended => 3,
        }
    }
}

struct PropertyRule {
    elements: &'static [&'static str],
    guid: &'static str,
    meaning: Meaning,
    states: PropertyStates,
}

const fn rule(
    elements: &'static [&'static str],
    guid: &'static str,
    meaning: Meaning,
) -> PropertyRule {
    PropertyRule {
        elements,
        guid,
        meaning,
        states: PropertyStates::Standard,
    }
}

const fn field_rule(
    elements: &'static [&'static str],
    field: &FieldSpec,
    states: PropertyStates,
) -> PropertyRule {
    PropertyRule {
        elements,
        guid: field_guid(field),
        meaning: Meaning::Property(field.xml.tag),
        states,
    }
}

const ELEMENT_RULES: &[PropertyRule] = {
    use Meaning::{Block, Multi, Property, PropertyWithState};
    use PropertyStates::{RecordedOnly, UncontrolledOrExtended};
    &[
        // Designer 8.3.27.2342 (#1366, #1370) writes these controls as
        // ordinary elements, including the two empty extended forms.
        field_rule(
            &["Catalog"],
            &db::AUXILIARY_FOLDER_FORM_FIELD,
            UncontrolledOrExtended,
        ),
        field_rule(
            &["Catalog"],
            &db::AUXILIARY_FOLDER_CHOICE_FORM_FIELD,
            UncontrolledOrExtended,
        ),
        field_rule(&["Task"], &task::DESCRIPTION_LENGTH_FIELD, RecordedOnly),
        field_rule(
            &["Task"],
            &task::MAIN_ADDRESSING_ATTRIBUTE_FIELD,
            RecordedOnly,
        ),
        field_rule(
            &["BusinessProcess"],
            &business_process::TASK_FIELD,
            RecordedOnly,
        ),
        rule(
            &["Configuration"],
            EXTENSION_DEFAULT_SEARCH_FORM_PROPERTY,
            Property("DefaultSearchForm"),
        ),
        rule(
            &["Configuration"],
            EXTENSION_DEFAULT_STYLE_PROPERTY,
            Property("DefaultStyle"),
        ),
        rule(
            &["AccumulationRegister"],
            "bd533460-4001-11d6-a3c7-0050bae0a776",
            Property("RegisterType"),
        ),
        rule(
            &["Catalog", "ChartOfAccounts", "ChartOfCharacteristicTypes"],
            "37f2fa9d-b276-11d4-9435-004095e12fc7",
            Property("CodeLength"),
        ),
        rule(
            &["Catalog"],
            "37f2fa9e-b276-11d4-9435-004095e12fc7",
            Property("CodeType"),
        ),
        rule(
            &["Catalog", "ChartOfAccounts", "ChartOfCharacteristicTypes"],
            "37f2fa9f-b276-11d4-9435-004095e12fc7",
            Property("DescriptionLength"),
        ),
        rule(
            &["Catalog", "ExchangePlan", "ChartOfCharacteristicTypes"],
            "bf9cc511-eb2a-48b6-a666-7afb78b83f36",
            Property("CodeAllowedLength"),
        ),
        rule(
            &["Catalog"],
            "b69601f0-4cf6-11d4-9415-008048da11f9",
            Property("Owners"),
        ),
        rule(
            &["Catalog"],
            "b0ec341d-eede-4bb4-b303-ed50020b4c7f",
            Property("Hierarchical"),
        ),
        rule(
            &["Catalog"],
            "a865d4e5-8584-4894-8e49-4b4206f98f5a",
            Property("HierarchyType"),
        ),
        rule(
            &[
                "Catalog",
                "ChartOfCharacteristicTypes",
                "ChartOfAccounts",
                "ChartOfCalculationTypes",
            ],
            "f440939a-f130-413b-9c9a-2b18c4af69c6",
            Block("Predefined"),
        ),
        rule(
            &["ExchangePlan"],
            "ee705b5d-dd16-46e4-b613-3a7edba5ba84",
            Block("Content"),
        ),
        rule(
            &["ExchangePlan"],
            "10a89e58-99bd-4f95-9a1f-5cf708839f4e",
            Property("CodeLength"),
        ),
        rule(
            &["ExchangePlan"],
            "0312e6ae-6614-4843-8724-a1becd1110d1",
            Property("DescriptionLength"),
        ),
        rule(
            &[
                "Catalog",
                "Document",
                "Report",
                "DataProcessor",
                "ExchangePlan",
                "BusinessProcess",
                "Task",
                "ChartOfCharacteristicTypes",
                "ChartOfAccounts",
                "ChartOfCalculationTypes",
            ],
            "a637f77f-3840-441d-a1c3-699c8c5cb7e0",
            Block("ObjectModule"),
        ),
        rule(
            &[
                "Catalog",
                "Document",
                "Report",
                "DataProcessor",
                "Enum",
                "Constant",
                "InformationRegister",
                "AccumulationRegister",
                "AccountingRegister",
                "ExchangePlan",
                "ChartOfCharacteristicTypes",
                "ChartOfAccounts",
                "BusinessProcess",
                "Task",
            ],
            "d1b64a2c-8078-4982-8190-8f81aefda192",
            Block("ManagerModule"),
        ),
        rule(
            &["Command", "CommonCommand"],
            "078a6af8-d22c-4248-9c33-7e90075a3d2c",
            Block("CommandModule"),
        ),
        rule(
            &["Catalog", "Document", "ExchangePlan"],
            "b69601f3-4cf6-11d4-9415-008048da11f9",
            PropertyWithState("DefaultObjectForm"),
        ),
        rule(
            &["Catalog", "ChartOfCharacteristicTypes"],
            "b69601f4-4cf6-11d4-9415-008048da11f9",
            PropertyWithState("DefaultFolderForm"),
        ),
        rule(
            &[
                "Catalog",
                "Document",
                "InformationRegister",
                "AccumulationRegister",
                "ExchangePlan",
            ],
            INFORMATION_REGISTER_DEFAULT_LIST_FORM_PROPERTY,
            PropertyWithState("DefaultListForm"),
        ),
        rule(
            &["Catalog", "Document"],
            field_guid(&db::DEFAULT_CHOICE_FORM_FIELD),
            PropertyWithState("DefaultChoiceForm"),
        ),
        rule(
            &["Catalog", "ChartOfCharacteristicTypes"],
            "2b191b80-4ada-11d6-a3c9-0050bae0a776",
            PropertyWithState("DefaultFolderChoiceForm"),
        ),
        rule(
            &["InformationRegister"],
            "353c5ce0-0b3c-11d6-a3c7-0050bae0a776",
            PropertyWithState("DefaultRecordForm"),
        ),
        rule(
            &["Constant", "DataProcessor"],
            CONSTANT_DEFAULT_FORM_PROPERTY,
            PropertyWithState("DefaultForm"),
        ),
        rule(
            &["Report"],
            CONSTANT_DEFAULT_FORM_PROPERTY,
            Property("DefaultForm"),
        ),
        rule(
            &["Report"],
            "60b51f1c-0ba8-4004-bfe3-430bd20b68a8",
            Property("DefaultSettingsForm"),
        ),
        rule(
            &["Report"],
            "1021f579-255c-47c6-a880-01bfd163449e",
            Property("DefaultVariantForm"),
        ),
        rule(
            &["Constant"],
            "3e58c91f-9aaa-4f42-8999-4baf33907b75",
            Block("ValueManagerModule"),
        ),
        rule(
            &["FunctionalOption"],
            "98eafc16-765b-49e5-95c7-1f2a20625a01",
            Property("Location"),
        ),
        rule(
            &["FunctionalOption"],
            "93a0e223-71ec-4c9d-8020-a62842ce0560",
            PropertyWithState("Content"),
        ),
        rule(
            &["CommandGroup"],
            "a6284a90-aa5c-4d44-80e6-b7d30b01ae78",
            Property("Category"),
        ),
        rule(
            &["Document"],
            "60643a07-120a-4a63-9dba-67369c0f0145",
            Property("NumberType"),
        ),
        rule(
            &["Document", "Task", "BusinessProcess", "DocumentNumerator"],
            "490eb6bd-24c4-4943-82aa-d0c4b666861b",
            Property("NumberLength"),
        ),
        rule(
            &["Document"],
            field_guid(&db::NUMBER_ALLOWED_LENGTH_FIELD),
            Property("NumberAllowedLength"),
        ),
        rule(
            &["Form", "CommonForm"],
            "32e087ab-1491-49b6-aba7-43571b41ac2b",
            Block("Form"),
        ),
        rule(
            &["Form", "CommonForm"],
            "e3331ed0-3854-478d-b6b5-4f14acdd6edb",
            Property("FormType"),
        ),
        rule(
            &["EventSubscription"],
            "41721fe8-6dcb-4585-9ec2-5577d430cf6b",
            Property("Source"),
        ),
        rule(
            &["FilterCriterion"],
            "e1e8ea40-0906-11d6-a3c7-0050bae0a776",
            Property("Content"),
        ),
        rule(
            &["StyleItem"],
            "36e0f718-e0ba-4369-af8b-aff9a4ad7a35",
            Property("Value"),
        ),
        rule(
            &["CommonModule"],
            "07ddee68-6fc0-4b88-9616-7792446d12b8",
            Property("ReturnValuesReuse"),
        ),
        rule(
            &["CommonCommand", "Command"],
            "482411f7-457f-4889-a7c9-9adbfb1c7bd4",
            Property("Group"),
        ),
        rule(
            &["Command", "CommonCommand"],
            "7d14f63a-87e8-4188-a28b-02da93f6bcbd",
            Multi("CommandParameterType"),
        ),
        rule(
            &["CommonForm", "Report"],
            "c9ba86bf-a1e7-440f-9450-adb61f886f88",
            Property("ExtendedPresentation"),
        ),
        rule(
            &["CommonForm", "Catalog", "Report"],
            "719346a1-02d5-4311-a141-4d22470a7ac3",
            Property("Explanation"),
        ),
        rule(
            &["Catalog"],
            "d79e10d1-ebb6-46c3-a053-55c3b7248b7e",
            Property("ObjectPresentation"),
        ),
        rule(
            &["Catalog"],
            "3613fe2b-442b-4723-a0dd-4bad030dcfa5",
            Property("ExtendedObjectPresentation"),
        ),
        rule(
            &["Catalog"],
            "b894dce6-9f10-45d6-958f-45993525a044",
            Property("ListPresentation"),
        ),
        rule(
            &["Catalog"],
            "97f5ad64-29e4-410f-8ead-ec0dd5c5e58d",
            Property("ExtendedListPresentation"),
        ),
        rule(
            &["Dimension", "Resource"],
            "3ea6b350-4e3e-431e-a01b-42c34ee6d55c",
            Property("Balance"),
        ),
        rule(
            &["Attribute"],
            "580c29e2-8af4-4258-882a-7cf8073e61c8",
            Property("Format"),
        ),
        rule(
            &["Attribute"],
            "88149a78-9448-4767-867b-0e650d165d2e",
            Property("EditFormat"),
        ),
        rule(
            &["Attribute"],
            "4690ff70-e3fa-4914-9127-6a9acc5fc949",
            Property("ToolTip"),
        ),
        rule(
            &["Attribute"],
            "6c4f7074-e7d4-48eb-b31b-132873666262",
            Property("ChoiceForm"),
        ),
        rule(
            &["Command", "CommonCommand", "CommandGroup"],
            "58e51e5d-aee0-41ea-89c0-b0962a74d237",
            Property("Picture"),
        ),
        rule(
            &["CommonPicture"],
            "02f3f4dd-36ab-4fd0-a714-1f48d478e678",
            Block("Picture"),
        ),
        rule(
            &["Template", "CommonTemplate"],
            "8eb4fad1-1fa6-403e-970f-2c12dbb43e23",
            Block("Template"),
        ),
        rule(
            &["XDTOPackage"],
            "c8a6c337-57d5-479f-84c5-76c73e6761ee",
            Property("Namespace"),
        ),
        rule(
            &["XDTOPackage"],
            "2153da00-9515-40fd-b57e-39adf28c839f",
            Block("Package"),
        ),
        rule(
            &["Report"],
            "43678597-7217-4072-81e0-568f44ff6f3d",
            Property("MainDataCompositionSchema"),
        ),
        rule(
            &["CommonModule", "HTTPService", "WebService"],
            "d5963243-262e-4398-b4d7-fb16d06484f6",
            Block("Module"),
        ),
        rule(
            &["CommonModule"],
            "7dbb2bc7-6bae-4b81-91cb-681317272a0b",
            Property("Global"),
        ),
        rule(
            &["CommonModule"],
            "74ce8a02-abd2-46a6-8544-8cfbb4e8c6e0",
            Property("ClientManagedApplication"),
        ),
        rule(
            &["CommonModule"],
            "6275a02e-96f0-4347-975a-2d661e6a0675",
            Property("Server"),
        ),
        rule(
            &["CommonModule"],
            "d12660a6-7298-4ae2-a332-b95a6459a280",
            Property("ExternalConnection"),
        ),
        rule(
            &["CommonModule"],
            "436af77a-e846-4084-818b-740a3378518e",
            Property("ClientOrdinaryApplication"),
        ),
        rule(
            &["CommonModule"],
            "c474bab9-d13a-4fbd-bfb0-9214d6dc2fde",
            Property("ServerCall"),
        ),
        rule(
            &[
                "InformationRegister",
                "AccumulationRegister",
                "AccountingRegister",
            ],
            "9f36fd70-4bf4-47f6-b235-935f73aab43f",
            Block("RecordSetModule"),
        ),
        rule(
            &["InformationRegister"],
            "09c412e0-0f30-11d6-a3c7-0050bae0a776",
            Property("WriteMode"),
        ),
        rule(
            &["InformationRegister"],
            "13134205-f60b-11d5-a3c7-0050bae0a776",
            Property("InformationRegisterPeriodicity"),
        ),
        rule(
            &["Language"],
            "4b2a2bcf-a845-41ba-a03d-05b09a2c6c11",
            Property("LanguageCode"),
        ),
        rule(
            &["Role"],
            "3245b9fe-57f9-43dc-9c11-030f0617ce16",
            Block("Rights"),
        ),
        rule(
            &["StyleItem"],
            "1ab4ba03-e4e6-4bf0-93e9-fcc28cc67567",
            Property("Type"),
        ),
        rule(
            &["Subsystem"],
            "c6690627-40cf-4741-8719-4e7feb832b84",
            Property("Content"),
        ),
        rule(
            &["Subsystem", "Configuration"],
            "7f676314-716a-4d54-8335-a71a3857b21c",
            Block("CommandInterface"),
        ),
        rule(
            &["Configuration"],
            "9dfcabbf-6a7a-48aa-8721-df5e78b367c6",
            Block("MainSectionCommandInterface"),
        ),
        rule(
            &["Configuration"],
            "e90d4b34-b805-46bb-8468-3e247df53c38",
            Block("ClientApplicationInterface"),
        ),
        rule(
            &["Configuration"],
            "15e3462b-bc9b-40cd-9d9f-dc0922f84560",
            Property("DefaultLanguage"),
        ),
        rule(
            &["Configuration"],
            "6a447e3f-d9d7-4c97-a239-87e3fe6d8055",
            Property("DefaultRoles"),
        ),
        rule(
            &["Configuration"],
            "d22e852a-cf8a-4f77-8ccb-3548e7792bea",
            Block("ManagedApplicationModule"),
        ),
        rule(
            &["Configuration"],
            "9b7bbbae-9771-46f2-9e4d-2489e0ffc702",
            Block("SessionModule"),
        ),
        rule(
            &["Configuration"],
            "a4a9c1e2-1e54-4c7f-af06-4ca341198fac",
            Block("ExternalConnectionModule"),
        ),
        rule(
            &["Configuration"],
            "a78d9ce3-4e0c-48d5-9863-ae7342eedf94",
            Block("OrdinaryApplicationModule"),
        ),
        rule(
            &["Configuration"],
            "3a5cca5c-0675-43df-80ca-2cf5163335f2",
            Property("ModalityUseMode"),
        ),
        rule(
            &["Configuration"],
            "161bc4c0-4cc0-4382-a045-f58f25e24783",
            Property("CompatibilityMode"),
        ),
        rule(
            &["Table"],
            "e17188af-805e-4eb5-8a77-b5b296a79007",
            Property("ExpressionInDataSource"),
        ),
        rule(
            &["Configuration"],
            "d98a8e01-7219-41ce-9f23-dada0860b9bf",
            Block("Splash"),
        ),
        rule(
            &["Configuration"],
            "740eb5f6-e214-4e30-aefa-f15bab91c688",
            Block("HomePageWorkArea"),
        ),
        rule(
            &["Configuration"],
            "3035a9db-d6b2-450e-8b22-4430577f8dab",
            Block("Logo"),
        ),
        rule(
            &["Configuration"],
            "c6c6cdec-9de1-431f-b17a-e442eebf86c1",
            Property("DefaultRunMode"),
        ),
        rule(
            &["Configuration"],
            "da648ef9-2f12-418f-8e2f-8956bc10a66f",
            Property("UsePurposes"),
        ),
        rule(
            &["Configuration"],
            "cbd1f1ed-72d3-4da3-bd02-c643d9595b7d",
            Property("InterfaceCompatibilityMode"),
        ),
    ]
};

/// The meaning of property `guid` on an element called `element`, if known.
pub fn meaning(element: &str, guid: &str) -> Option<Meaning> {
    lookup(element, guid, None)
}

/// Look up a header entry without widening the states verified for its class.
pub fn meaning_for_state(element: &str, guid: &str, state: u8) -> Option<Meaning> {
    lookup(element, guid, Some(state))
}

fn lookup(element: &str, guid: &str, state: Option<u8>) -> Option<Meaning> {
    match guid {
        EXTENDED_OBJECT_PROPERTY => return Some(Meaning::ExtendedObject),
        TYPE_PROPERTY => return Some(Meaning::Multi("Type")),
        SYNONYM_PROPERTY if element == "CommonModule" => {
            return Some(Meaning::PropertyWithState("Synonym"));
        }
        SYNONYM_PROPERTY => return Some(Meaning::Property("Synonym")),
        _ => {}
    }
    ELEMENT_RULES
        .iter()
        .find(|entry| entry.guid == guid && entry.elements.contains(&element))
        .filter(|entry| state.is_none_or(|s| entry.states.allows(s)))
        .map(|entry| entry.meaning)
}

/// A borrowed tabular section inherits precision when its header has no
/// control for that property. An unknown control prevents that conclusion.
pub fn tabular_section_inherits_line_number_length<'a>(
    controlled_properties: impl IntoIterator<Item = &'a str>,
) -> bool {
    let element = "TabularSection";
    let length = guid_for(element, "LineNumberLength");
    controlled_properties
        .into_iter()
        .all(|guid| Some(guid) != length && meaning(element, guid).is_some())
}

/// Properties the platform prints for every adopted object of a kind beside
/// the ones listed in its adoption header (without adding a property GUID to
/// the header).
pub fn always_printed_properties(element: &str) -> &'static [&'static str] {
    match element {
        "Document" => &["RegisterRecords"],
        "Subsystem" => &["Content"],
        "Template" | "CommonTemplate" => &["TemplateType"],
        _ => &[],
    }
}

/// `xr:PropertyState` entries the platform prints for every adopted object of a
/// kind even when the corresponding block GUID is absent from its adoption
/// header.
pub fn always_printed_states(element: &str) -> &'static [(&'static str, &'static str)] {
    match element {
        "Subsystem" => &[("CommandInterface", "Extended")],
        _ => &[],
    }
}

/// Uncontrolled properties the platform omits from an adopted object's XML
/// projection even when the source declared them.
pub fn adopted_omitted_properties(element: &str) -> &'static [&'static str] {
    match element {
        "Catalog" => &["FoldersOnTop"],
        "CommonModule" => crate::common_module::ADOPTED_OMITTED_PROPERTIES,
        _ => &[],
    }
}

/// Uncontrolled property defaults the adopted-object encoder still writes
/// when the source XML omitted them.
pub fn adopted_default_properties(element: &str) -> &'static [(&'static str, &'static str)] {
    match element {
        "CommonModule" => crate::common_module::ADOPTED_DEFAULT_PROPERTIES,
        // Owned commands get their defaults in encode_owned_command_item.
        // Only a CommonCommand has its own IncludeHelpInContents property.
        "CommonCommand" => crate::common_command::ADOPTED_DEFAULT_PROPERTIES,
        "CommandGroup" => crate::command_group::ADOPTED_DEFAULT_PROPERTIES,
        _ => &[],
    }
}

/// Inverse of [`meaning`]: resolves `(element, property_or_block_name)` back to its GUID.
pub fn guid_for(element: &str, name: &str) -> Option<&'static str> {
    control_for_xml(element, name).map(|(guid, _)| guid)
}

/// The GUID and native state of an XML property without an explicit xr:PropertyState.
pub fn control_for_xml(element: &str, name: &str) -> Option<(&'static str, u8)> {
    if name == "ExtendedConfigurationObject" {
        return Some((EXTENDED_OBJECT_PROPERTY, 2));
    }
    if name == "Synonym" {
        return Some((SYNONYM_PROPERTY, 2));
    }
    // Check element-specific rules first (e.g. StyleItem "Type" has its own GUID
    // `1ab4ba03-...`, whereas generic "Type" is `TYPE_PROPERTY`).
    if let Some(found) = ELEMENT_RULES.iter().find(|entry| {
        entry.elements.contains(&element)
            && matches!(
                entry.meaning,
                Meaning::Property(v)
                    | Meaning::PropertyWithState(v)
                    | Meaning::Block(v)
                    | Meaning::Multi(v)
                if v == name
            )
    }) {
        return Some((found.guid, found.states.implicit_state()));
    }
    if name == "Type" {
        return Some((TYPE_PROPERTY, 2));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_non_group_rule_round_trips_bidirectionally() {
        for entry in ELEMENT_RULES {
            for &element in entry.elements {
                assert_eq!(meaning(element, entry.guid), Some(entry.meaning));
                match entry.meaning {
                    Meaning::Property(name)
                    | Meaning::PropertyWithState(name)
                    | Meaning::Block(name)
                    | Meaning::Multi(name) => {
                        assert_eq!(
                            guid_for(element, name),
                            Some(entry.guid),
                            "{element}.{name}"
                        );
                    }
                    Meaning::ExtendedObject => {
                        assert_eq!(
                            guid_for(element, "ExtendedConfigurationObject"),
                            Some(entry.guid)
                        );
                    }
                    Meaning::Group(_) | Meaning::Hidden(_) => {}
                }
            }
        }
        // StyleItem.Type must resolve to its dedicated GUID rather than generic TYPE_PROPERTY.
        assert_eq!(
            guid_for("StyleItem", "Type"),
            Some("1ab4ba03-e4e6-4bf0-93e9-fcc28cc67567")
        );
        assert_eq!(guid_for("Attribute", "Type"), Some(TYPE_PROPERTY));
        assert_eq!(guid_for("Catalog", "Synonym"), Some(SYNONYM_PROPERTY));
        assert_eq!(
            guid_for("Catalog", "ExtendedConfigurationObject"),
            Some(EXTENDED_OBJECT_PROPERTY)
        );
        assert_eq!(always_printed_properties("Template"), &["TemplateType"]);
        assert_eq!(
            always_printed_properties("CommonTemplate"),
            &["TemplateType"]
        );
        assert_eq!(always_printed_properties("Document"), &["RegisterRecords"]);
        assert_eq!(always_printed_properties("Subsystem"), &["Content"]);
        assert_eq!(
            always_printed_states("Subsystem"),
            &[("CommandInterface", "Extended")]
        );
        assert!(always_printed_states("Catalog").is_empty());
        assert_eq!(adopted_omitted_properties("Catalog"), &["FoldersOnTop"]);
        assert_eq!(adopted_omitted_properties("CommonModule"), &["Privileged"]);
        assert_eq!(
            adopted_default_properties("CommonModule"),
            &[("ReturnValuesReuse", "DontUse")]
        );
    }

    #[test]
    fn uncontrolled_rules_are_disjoint_and_fail_closed_for_unknown_pairs() {
        for entry in UNCONTROLLED_ONLY_RULES {
            for &element in entry.elements {
                assert_eq!(
                    meaning(element, entry.guid),
                    None,
                    "UNCONTROLLED_ONLY_RULES entry overlaps ELEMENT_RULES: {element} {}",
                    entry.guid
                );
                assert!(
                    allows_uncontrolled_property(element, entry.guid),
                    "{element} {}",
                    entry.guid
                );
                assert!(
                    !allows_uncontrolled_property("Language", entry.guid),
                    "wrong element accepted for {}",
                    entry.guid
                );
            }
        }
        assert!(allows_uncontrolled(Meaning::Multi("Type")));
        assert!(allows_uncontrolled(Meaning::Multi("CommandParameterType")));
        assert!(allows_uncontrolled(Meaning::ExtendedObject));
        assert!(allows_uncontrolled(Meaning::Block("Template")));
        assert!(!allows_uncontrolled(Meaning::Block("Module")));
        assert!(!allows_uncontrolled(Meaning::Hidden("X")));
        assert!(!allows_uncontrolled(Meaning::Group("X")));
        assert!(allows_uncontrolled_property(
            "Catalog",
            EXTENDED_OBJECT_PROPERTY
        ));
        assert!(allows_uncontrolled_property("DefinedType", TYPE_PROPERTY));
        assert!(!allows_uncontrolled_property(
            "CommonModule",
            "d5963243-262e-4398-b4d7-fb16d06484f6"
        ));
        assert!(!allows_uncontrolled_property(
            "Catalog",
            "00000000-1111-2222-3333-444444444444"
        ));
    }
}
