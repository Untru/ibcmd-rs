//! Adopted-object state policy. The class schema owns the GUIDs; this
//! allowlist defines which fields or blocks have an evidenced XML projection.

use crate::{
    FieldSpec, ObjectKind, ProfileId, ResolvedSchema, basic_db_object as db, business_process,
    md_object, task,
};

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

pub const TYPE_PROPERTY: &str = field_guid(&crate::basic_feature::TYPE_FIELD);
pub const SYNONYM_PROPERTY: &str = field_guid(&md_object::SYNONYM_FIELD);
pub const EXTENDED_OBJECT_PROPERTY: &str = field_guid(&md_object::EXTENDED_OBJECT_FIELD);
/// A controlled ExtendedConfigurationObject immediately follows this member
/// of the adopted object's Properties block, before kind-specific properties.
pub const EXTENDED_OBJECT_PREDECESSOR: &str = "Comment";
/// XML state spelling for a V4 manual-check header property.
pub const CHECKED_MANUAL_STATE: &str = "CheckedManual";

/// A recorded scalar has an unambiguous GUID and check value. Only type
/// properties also have a measured projection of a widened value.
pub fn is_manual_check_property(meaning: Meaning) -> bool {
    matches!(
        meaning,
        Meaning::Property(_)
            | Meaning::PropertyWithState(_)
            | Meaning::Multi("Type" | "CommandParameterType")
    )
}

/// These transient members carry checks in the header without a scalar XML
/// value. Other classes share the GUIDs but have no measured module checks.
pub fn checked_block(element: &str, meaning: Meaning) -> bool {
    matches!(
        (element, meaning),
        (
            "Catalog" | "Document" | "Report",
            Meaning::Block("ObjectModule" | "ManagerModule")
        )
    ) || matches!(meaning, Meaning::Block(name) if common_form_body(element, name))
}

/// A checked CommonForm link has an XML state. Its controlled Form
/// block is always rendered as Extended, including manual checks.
pub fn checked_common_form_link(element: &str, meaning: Meaning) -> bool {
    element == "CommonForm" && meaning == Meaning::ExtendedObject
}

pub fn common_form_body(element: &str, name: &str) -> bool {
    element == "CommonForm" && name == "Form"
}

pub fn is_check_state(state: &str) -> bool {
    matches!(state, "Notify" | CHECKED_MANUAL_STATE)
}

/// Whether this Designer XML element is a form descriptor that carries the
/// trailing `ActionOnConfigurationExtensionChangeError`.
pub fn is_form_element(element: &str) -> bool {
    matches!(element, "Form" | "CommonForm")
}

/// Whether this designer XML element/tag pair is the template type property
/// that precedes the trailing change-error action.
pub fn is_template_type_element(element: &str, tag: &str) -> bool {
    element == "CommonTemplate" && tag == "TemplateType"
}

/// Whether an XML document root declares Designer XML 2.22.
pub fn is_xml_2_22_document(xml: &str) -> bool {
    let version = ProfileId::V8_5_4.xml_version();
    let marker = format!("version=\"{version}\"");
    xml.lines()
        .find(|line| line.contains("MetaDataObject"))
        .is_some_and(|line| line.contains(&marker))
}

pub fn action_on_configuration_object_missing_xml_line(
    pad: &str,
    action: crate::md_object::ActionOnConfigurationObjectMissing,
) -> String {
    let tag = crate::md_object::ACTION_ON_CONFIGURATION_OBJECT_MISSING_FIELD
        .xml
        .tag;
    format!("{pad}<{tag}>{}</{tag}>", action.xml_name())
}

pub fn action_on_configuration_extension_change_error_xml_line(
    pad: &str,
    action: crate::md_object::ActionOnConfigurationExtensionChangeError,
) -> String {
    let tag = crate::md_object::ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR_FIELD
        .xml
        .tag;
    format!("{pad}<{tag}>{}</{tag}>", action.xml_name())
}

pub const EXTENSION_DEFAULT_SEARCH_FORM_PROPERTY: &str =
    crate::configuration::DEFAULT_SEARCH_FORM_GUID;
pub const EXTENSION_DEFAULT_STYLE_PROPERTY: &str = crate::configuration::DEFAULT_STYLE_GUID;
pub const CONSTANT_DEFAULT_FORM_PROPERTY: &str = field_guid(&db::DEFAULT_FORM_FIELD);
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

/// Known `(element, property)` pairs verified in Designer 8.3.27.2342 for
/// uncontrolled state `0` (`STATE_NOT_CONTROLLED`), where Designer emits the
/// same object XML as when the property entry is absent. Controlled states
/// (`2`/`3`) remain fail-closed until verified against Designer XML output.
const UNCONTROLLED_ONLY_RULES: &[(&[&str], &str)] = &[
    (&["CommonPicture"], "AvailabilityForChoice"),
    (
        &[
            "Document",
            "AccumulationRegister",
            "BusinessProcess",
            "Catalog",
            "Enum",
            "InformationRegister",
        ],
        "AuxiliaryListForm",
    ),
    (
        &["BusinessProcess", "Catalog", "Document", "Enum"],
        "AuxiliaryChoiceForm",
    ),
    (
        &["BusinessProcess", "Catalog", "Document"],
        "AuxiliaryObjectForm",
    ),
    (&["DataProcessor", "Report"], "AuxiliaryForm"),
    (&["Dimension"], "Master"),
    (&["BusinessProcess"], "NumberAllowedLength"),
    (&["CommonTemplate"], "TemplateType"),
    (&["Report"], "AuxiliarySettingsForm"),
    (&["Subsystem"], "Picture"),
    (&["BusinessProcess"], "DefaultObjectForm"),
    (&["BusinessProcess", "Enum"], "DefaultListForm"),
    (&["BusinessProcess", "Enum"], "DefaultChoiceForm"),
    (&["InformationRegister"], "AuxiliaryRecordForm"),
];

// #1341: measured header-only control with no MdClass.xcore field.
const COMMON_PICTURE_UNCONTROLLED: &str = "d44b8a1c-43c9-408d-a415-861b6f9005f5";

/// Whether `(element, guid)` may appear in an adopted header with state 0
/// (`STATE_NOT_CONTROLLED`).
pub fn allows_uncontrolled_property(element: &str, guid: &str) -> bool {
    if let Some(found) = meaning_for_state(element, guid, 0) {
        return allows_uncontrolled(found);
    }
    if element == "CommonPicture" && guid.eq_ignore_ascii_case(COMMON_PICTURE_UNCONTROLLED) {
        return true;
    }
    property_by_guid(element, guid).is_some_and(|field| {
        UNCONTROLLED_ONLY_RULES
            .iter()
            .any(|(elements, name)| elements.contains(&element) && field.xml.tag == *name)
    })
}

/// Whether an adopted default-form property written empty (`<Prop/>`) omits
/// `<xr:PropertyState>Extended</xr:PropertyState>` even when its stored
/// adoption header has state 3.
pub fn suppresses_empty_extended_state(element: &str, name: &str) -> bool {
    matches!(
        (element, name),
        ("Constant" | "DataProcessor", "DefaultForm")
            | (
                "ChartOfCharacteristicTypes",
                "DefaultFolderForm" | "DefaultFolderChoiceForm"
            )
    )
}

#[derive(Clone, Copy)]
enum PropertyStates {
    Standard,
    RecordedOnly,
    RecordedOrExtended,
    UncontrolledOrExtended,
}

impl PropertyStates {
    fn allows(self, state: u8) -> bool {
        match self {
            Self::Standard => true,
            Self::RecordedOnly => state == 2,
            Self::RecordedOrExtended => matches!(state, 2 | 3),
            Self::UncontrolledOrExtended => matches!(state, 0 | 3),
        }
    }

    fn implicit_state(self) -> u8 {
        match self {
            Self::Standard | Self::RecordedOnly | Self::RecordedOrExtended => 2,
            Self::UncontrolledOrExtended => 3,
        }
    }
}

struct PropertyRule {
    elements: &'static [&'static str],
    meaning: Meaning,
    states: PropertyStates,
}

const fn rule(elements: &'static [&'static str], meaning: Meaning) -> PropertyRule {
    PropertyRule {
        elements,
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
        rule(&["Configuration"], Property("DefaultSearchForm")),
        rule(&["Configuration"], Property("DefaultStyle")),
        rule(&["AccumulationRegister"], Property("RegisterType")),
        rule(
            &["Catalog", "ChartOfAccounts", "ChartOfCharacteristicTypes"],
            PropertyWithState("CodeLength"),
        ),
        rule(&["Catalog"], Property("CodeType")),
        rule(
            &["Catalog", "ChartOfAccounts", "ChartOfCharacteristicTypes"],
            PropertyWithState("DescriptionLength"),
        ),
        rule(
            &["Catalog", "ExchangePlan", "ChartOfCharacteristicTypes"],
            Property("CodeAllowedLength"),
        ),
        rule(&["Catalog"], Property("Owners")),
        rule(&["Catalog"], Property("Hierarchical")),
        rule(&["Catalog"], Property("HierarchyType")),
        rule(
            &[
                "Catalog",
                "ChartOfCharacteristicTypes",
                "ChartOfAccounts",
                "ChartOfCalculationTypes",
            ],
            Block("Predefined"),
        ),
        rule(&["ExchangePlan"], Block("Content")),
        rule(&["ExchangePlan"], PropertyWithState("CodeLength")),
        rule(&["ExchangePlan"], PropertyWithState("DescriptionLength")),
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
            Block("ManagerModule"),
        ),
        rule(&["Command", "CommonCommand"], Block("CommandModule")),
        rule(
            &["Catalog", "Document", "ExchangePlan"],
            PropertyWithState("DefaultObjectForm"),
        ),
        rule(
            &["Catalog", "ChartOfCharacteristicTypes"],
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
            PropertyWithState("DefaultListForm"),
        ),
        rule(
            &["Catalog", "Document"],
            PropertyWithState("DefaultChoiceForm"),
        ),
        rule(
            &["Catalog", "ChartOfCharacteristicTypes"],
            PropertyWithState("DefaultFolderChoiceForm"),
        ),
        rule(
            &["InformationRegister"],
            PropertyWithState("DefaultRecordForm"),
        ),
        rule(
            &["Constant", "DataProcessor"],
            PropertyWithState("DefaultForm"),
        ),
        rule(&["Report"], Property("DefaultForm")),
        rule(&["Report"], Property("DefaultSettingsForm")),
        rule(&["Report"], Property("DefaultVariantForm")),
        rule(&["Constant"], Block("ValueManagerModule")),
        rule(&["FunctionalOption"], Property("Location")),
        rule(&["FunctionalOption"], PropertyWithState("Content")),
        PropertyRule {
            elements: &["CommonAttribute"],
            meaning: PropertyWithState("Content"),
            states: PropertyStates::RecordedOrExtended,
        },
        rule(&["CommandGroup"], Property("Category")),
        PropertyRule {
            elements: &["Document"],
            meaning: Property("Numerator"),
            states: RecordedOnly,
        },
        rule(&["Document"], Property("NumberType")),
        rule(
            &["Document", "Task", "BusinessProcess", "DocumentNumerator"],
            PropertyWithState("NumberLength"),
        ),
        rule(&["Document"], Property("NumberAllowedLength")),
        rule(&["Form", "CommonForm"], Block("Form")),
        rule(&["Form", "CommonForm"], Property("FormType")),
        rule(&["EventSubscription"], Property("Source")),
        rule(&["FilterCriterion"], Property("Content")),
        rule(&["StyleItem"], Property("Value")),
        rule(&["CommonModule"], Property("ReturnValuesReuse")),
        rule(&["CommonCommand", "Command"], Property("Group")),
        rule(&["Command", "CommonCommand"], Multi("CommandParameterType")),
        rule(&["CommonForm", "Report"], Property("ExtendedPresentation")),
        rule(
            &["CommonForm", "Catalog", "Report"],
            Property("Explanation"),
        ),
        rule(&["Catalog"], Property("ObjectPresentation")),
        rule(&["Catalog"], Property("ExtendedObjectPresentation")),
        rule(&["Catalog"], Property("ListPresentation")),
        rule(&["Catalog"], Property("ExtendedListPresentation")),
        rule(&["Dimension", "Resource"], Property("Balance")),
        rule(&["Attribute"], Property("Format")),
        rule(&["Attribute"], Property("EditFormat")),
        rule(&["Attribute"], Property("ToolTip")),
        rule(&["Attribute"], Property("ChoiceForm")),
        rule(
            &["Command", "CommonCommand", "CommandGroup"],
            Property("Picture"),
        ),
        rule(&["CommonPicture"], Block("Picture")),
        rule(&["Template", "CommonTemplate"], Block("Template")),
        rule(&["XDTOPackage"], Property("Namespace")),
        rule(&["XDTOPackage"], Block("Package")),
        rule(&["Report"], Property("MainDataCompositionSchema")),
        rule(
            &["CommonModule", "HTTPService", "WebService"],
            Block("Module"),
        ),
        rule(&["CommonModule"], Property("Global")),
        rule(&["CommonModule"], Property("ClientManagedApplication")),
        rule(&["CommonModule"], Property("Server")),
        rule(&["CommonModule"], Property("ExternalConnection")),
        rule(&["CommonModule"], Property("ClientOrdinaryApplication")),
        rule(&["CommonModule"], Property("ServerCall")),
        rule(
            &[
                "InformationRegister",
                "AccumulationRegister",
                "AccountingRegister",
            ],
            Block("RecordSetModule"),
        ),
        rule(&["InformationRegister"], Property("WriteMode")),
        rule(
            &["InformationRegister"],
            Property("InformationRegisterPeriodicity"),
        ),
        rule(&["Language"], Property("LanguageCode")),
        rule(&["Role"], Block("Rights")),
        rule(&["StyleItem"], Property("Type")),
        rule(&["Subsystem"], Property("Content")),
        rule(&["Subsystem", "Configuration"], Block("CommandInterface")),
        rule(&["Configuration"], Block("MainSectionCommandInterface")),
        rule(&["Configuration"], Block("ClientApplicationInterface")),
        rule(&["Configuration"], Property("DefaultLanguage")),
        rule(&["Configuration"], Property("DefaultRoles")),
        rule(&["Configuration"], Block("ManagedApplicationModule")),
        rule(&["Configuration"], Block("SessionModule")),
        rule(&["Configuration"], Block("ExternalConnectionModule")),
        rule(&["Configuration"], Block("OrdinaryApplicationModule")),
        rule(&["Configuration"], Property("ModalityUseMode")),
        rule(&["Configuration"], Property("CompatibilityMode")),
        rule(&["Table"], Property("ExpressionInDataSource")),
        rule(&["Configuration"], Block("Splash")),
        rule(&["Configuration"], Block("HomePageWorkArea")),
        rule(&["Configuration"], Block("Logo")),
        rule(&["Configuration"], Property("DefaultRunMode")),
        rule(&["Configuration"], Property("UsePurposes")),
        rule(&["Configuration"], Property("InterfaceCompatibilityMode")),
    ]
};

// The CFE header carries the Designer element name, not its owner. Select
// a concrete representative for inherited tags and disambiguate metadata
// tables from form controls. Dimension.Master belongs to an information
// register, while Dimension.Balance belongs to an accounting register.
fn adopted_kinds(element: &str) -> impl Iterator<Item = ObjectKind> {
    let kind = match element {
        "Attribute" => Some(ObjectKind::CatalogAttribute),
        "Form" | "CommonForm" => Some(ObjectKind::CatalogForm),
        "Command" => Some(ObjectKind::CatalogCommand),
        "Dimension" => Some(ObjectKind::AccountingRegisterDimension),
        "Resource" => Some(ObjectKind::AccountingRegisterResource),
        "Table" => Some(ObjectKind::ExternalDataSourceTable),
        _ => ObjectKind::ALL
            .iter()
            .copied()
            .find(|kind| kind.xml_name() == element),
    };
    kind.into_iter()
        .chain((element == "Dimension").then_some(ObjectKind::InformationRegisterDimension))
}

// CommonForm has no dedicated ObjectKind yet. Its two presentation fields
// use the same definitions as other metadata objects, outside BasicForm.
fn extra_fields(element: &str) -> &'static [FieldSpec] {
    match element {
        "CommonForm" => &[db::EXTENDED_PRESENTATION_FIELD, db::EXPLANATION_FIELD],
        _ => &[],
    }
}

// The public header API has no profile. These controls have the same
// @MdProperty IDs on all supported profiles (checked below).
fn property_by_guid(element: &str, guid: &str) -> Option<&'static FieldSpec> {
    adopted_kinds(element)
        .find_map(|kind| {
            ResolvedSchema::resolve_cached(kind, ProfileId::V8_3_27).field_by_property_id(guid)
        })
        .or_else(|| {
            extra_fields(element)
                .iter()
                .find(|field| field_guid(field).eq_ignore_ascii_case(guid))
        })
}

fn property_guid(element: &str, name: &str, profile: ProfileId) -> Option<&'static str> {
    adopted_kinds(element)
        .find_map(|kind| ResolvedSchema::resolve_cached(kind, profile).field_by_xml(name))
        .or_else(|| {
            extra_fields(element)
                .iter()
                .find(|field| field.xml.tag == name)
        })
        .and_then(|field| field.property_id)
}

// InternalInfo blocks are transient class members, not persisted fields.
// Some (e.g. XDTOPackage.Package) have no standalone XML tag.
fn block_guid(class: md_object::MdClass, name: &str) -> Option<&'static str> {
    let schema = md_object::class_schema(class)?;
    schema
        .transient
        .iter()
        .find(|field| {
            field.xml_tag.map_or_else(
                || field.edt_tag.eq_ignore_ascii_case(name),
                |tag| tag == name,
            )
        })
        .and_then(|field| field.property_id)
        .or_else(|| {
            schema
                .parents
                .iter()
                .find_map(|&parent| block_guid(parent, name))
        })
}

impl PropertyRule {
    fn name(&self) -> Option<&'static str> {
        match self.meaning {
            Meaning::Property(name)
            | Meaning::PropertyWithState(name)
            | Meaning::Block(name)
            | Meaning::Multi(name) => Some(name),
            Meaning::ExtendedObject | Meaning::Hidden(_) | Meaning::Group(_) => None,
        }
    }

    fn guid(&self, element: &str, profile: ProfileId) -> Option<&'static str> {
        if let Meaning::Block(name) = self.meaning {
            return adopted_kinds(element)
                .filter_map(crate::class_for_kind)
                .find_map(|class| block_guid(class, name));
        }
        property_guid(element, self.name()?, profile)
    }
}

/// The meaning of property `guid` on an element called `element`, if known.
pub fn meaning(element: &str, guid: &str) -> Option<Meaning> {
    lookup(element, guid, None)
}

/// Measured with both empty and named references. The per-class lookup
/// still decides which of these properties the owner actually has.
pub fn checked_default_form(element: &str, name: &str) -> bool {
    name.starts_with("Default")
        && matches!(
            element,
            "Catalog" | "Document" | "InformationRegister" | "ExchangePlan" | "Report"
        )
        && extended_state_rank(name) != usize::MAX
}

/// Look up a header entry without widening the states verified for its class.
pub fn meaning_for_state(element: &str, guid: &str, state: u8) -> Option<Meaning> {
    let meaning = lookup(element, guid, Some(state))?;
    // The reference itself survives state 3. Only checks print a state.
    Some(match (state, meaning) {
        (4, Meaning::Property(name)) if checked_default_form(element, name) => {
            Meaning::PropertyWithState(name)
        }
        (3, Meaning::PropertyWithState(name)) if checked_default_form(element, name) => {
            Meaning::Property(name)
        }
        _ => meaning,
    })
}

fn lookup(element: &str, guid: &str, state: Option<u8>) -> Option<Meaning> {
    if guid.eq_ignore_ascii_case(EXTENDED_OBJECT_PROPERTY) {
        return Some(Meaning::ExtendedObject);
    }
    if is_type_property(guid) {
        return Some(Meaning::Multi("Type"));
    }
    if guid.eq_ignore_ascii_case(SYNONYM_PROPERTY) {
        return Some(
            if element == "CommonModule"
                || (state == Some(4) && matches!(element, "TabularSection" | "EnumValue"))
            {
                Meaning::PropertyWithState("Synonym")
            } else {
                Meaning::Property("Synonym")
            },
        );
    }

    let property = property_by_guid(element, guid);
    ELEMENT_RULES
        .iter()
        .filter(|entry| entry.elements.contains(&element))
        .find(|entry| match entry.meaning {
            // CommonPicture.Picture shares its GUID with AvailabilityForAppearance.
            // Only the explicitly verified block has a controlled projection.
            Meaning::Block(_) => entry
                .guid(element, ProfileId::V8_3_27)
                .is_some_and(|id| id.eq_ignore_ascii_case(guid)),
            _ => property.is_some_and(|field| entry.name() == Some(field.xml.tag)),
        })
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
        "Bot" => crate::bot::ADOPTED_DEFAULT_PROPERTIES,
        "CommonModule" => crate::common_module::ADOPTED_DEFAULT_PROPERTIES,
        // Owned commands get their defaults in encode_owned_command_item.
        // Only a CommonCommand has its own IncludeHelpInContents property.
        "CommonCommand" => crate::common_command::ADOPTED_DEFAULT_PROPERTIES,
        "CommandGroup" => crate::command_group::ADOPTED_DEFAULT_PROPERTIES,
        "ExternalDataSource" => crate::external_data_source::ADOPTED_DEFAULT_PROPERTIES,
        "Interface" => crate::interface::ADOPTED_DEFAULT_PROPERTIES,
        "PaletteColor" => crate::palette_color::ADOPTED_DEFAULT_PROPERTIES,
        "Queue" => crate::queue::ADOPTED_DEFAULT_PROPERTIES,
        "Subsystem" => crate::subsystem::ADOPTED_DEFAULT_PROPERTIES,
        "WSReference" => crate::ws_reference::ADOPTED_DEFAULT_PROPERTIES,
        "WebSocketClient" => crate::websocket_client::ADOPTED_DEFAULT_PROPERTIES,
        _ => &[],
    }
}

/// State order for blocks without a Designer property position and for
/// Extended entries. Shared by the header projection and the EDT adapter.
pub const EXTENDED_STATE_ORDER: &[&str] = &[
    "Synonym",
    "CodeLength",
    "DescriptionLength",
    "NumberLength",
    "Predefined",
    "Module",
    "ObjectModule",
    "RecordSetModule",
    "DefaultForm",
    "DefaultSettingsForm",
    "DefaultVariantForm",
    "ValueManagerModule",
    "ManagerModule",
    "DefaultObjectForm",
    "DefaultFolderForm",
    "DefaultRecordForm",
    "DefaultListForm",
    "DefaultChoiceForm",
    "DefaultFolderChoiceForm",
    "Form",
    "Template",
    "Picture",
    "Package",
    "CommandInterface",
    "CommandModule",
    "Content",
    "Rights",
    "MainSectionCommandInterface",
];

/// Position of `name` in [`EXTENDED_STATE_ORDER`], or `usize::MAX` if unlisted.
pub fn extended_state_rank(name: &str) -> usize {
    EXTENDED_STATE_ORDER
        .iter()
        .position(|known| *known == name)
        .unwrap_or(usize::MAX)
}

/// On measured owners put default forms just after Predefined, before
/// either module. Keep the original positions for other classes.
pub fn state_order_key(element: &str, name: &str, state: &str) -> (bool, usize, usize) {
    let rank = extended_state_rank(name);
    if checked_default_form(element, name) {
        (false, extended_state_rank("Predefined"), rank)
    } else {
        (state == "MultiState", rank, 0)
    }
}

/// Whether `guid` is evidenced to carry adoption state `4` (`Notify`) in an
/// `MdObjectHeader` without knowing the owning element kind.
pub fn guid_allows_notify(guid: &str) -> bool {
    if guid.eq_ignore_ascii_case(EXTENDED_OBJECT_PROPERTY)
        || guid.eq_ignore_ascii_case(SYNONYM_PROPERTY)
    {
        return true;
    }
    if guid_for("EventSubscription", "Source")
        .is_some_and(|source| source.eq_ignore_ascii_case(guid))
    {
        return true;
    }
    ELEMENT_RULES.iter().any(|entry| {
        entry.states.allows(4)
            && entry.elements.iter().any(|element| {
                (matches!(entry.meaning, Meaning::PropertyWithState(_))
                    || matches!(entry.meaning, Meaning::Property(name) if checked_default_form(element, name))
                    || checked_block(element, entry.meaning))
                    && entry
                    .guid(element, ProfileId::V8_3_27)
                    .is_some_and(|id| id.eq_ignore_ascii_case(guid))
            })
    })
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
    if let Some(found) = ELEMENT_RULES
        .iter()
        .find(|entry| entry.elements.contains(&element) && entry.name() == Some(name))
    {
        return Some((
            found.guid(element, ProfileId::V8_3_27)?,
            found.states.implicit_state(),
        ));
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
    fn numerator_is_a_recorded_document_reference_only() {
        let guid = "216e0434-4ec5-4d1b-8e60-643d982d5fd9";
        assert_eq!(control_for_xml("Document", "Numerator"), Some((guid, 2)));
        assert_eq!(
            meaning_for_state("Document", guid, 2),
            Some(Meaning::Property("Numerator"))
        );
        for state in [0, 1, 3, 4] {
            assert_eq!(meaning_for_state("Document", guid, state), None);
        }
        assert_eq!(meaning_for_state("DocumentNumerator", guid, 2), None);
    }

    #[test]
    fn adopted_header_resolves_schema_guids_without_widening_states() {
        for &profile in ProfileId::ALL {
            let catalog = ResolvedSchema::resolve_cached(ObjectKind::Catalog, profile);
            let guid = "37F2FA9D-B276-11D4-9435-004095E12FC7";
            let field = catalog.field_by_property_id(guid).unwrap();
            assert_eq!(
                meaning_for_state("Catalog", guid, 2),
                Some(Meaning::PropertyWithState("CodeLength"))
            );
            assert!(guid_allows_notify(guid));
            assert!(!guid_allows_notify(
                guid_for("CommonModule", "Server").unwrap()
            ));
            assert_eq!(guid_for("Catalog", "CodeLength"), field.property_id);
            assert_eq!(meaning_for_state("Language", guid, 2), None);

            let auxiliary = catalog.field_by_xml("AuxiliaryListForm").unwrap();
            let guid = auxiliary.property_id.unwrap().to_ascii_uppercase();
            assert!(allows_uncontrolled_property("Catalog", &guid));
            assert!(!allows_uncontrolled_property("Language", &guid));
            assert_eq!(meaning_for_state("Catalog", &guid, 2), None);
            assert_eq!(meaning_for_state("Catalog", &guid, 3), None);
            assert_eq!(guid_for("Catalog", "AuxiliaryListForm"), None);
        }

        let guid = field_guid(&task::DESCRIPTION_LENGTH_FIELD).to_ascii_uppercase();
        assert_eq!(
            meaning_for_state("Task", &guid, 2),
            Some(Meaning::Property("DescriptionLength"))
        );
        assert_eq!(meaning_for_state("Task", &guid, 3), None);
        assert!(!allows_uncontrolled_property("Task", &guid));
        assert!(allows_uncontrolled_property(
            "Catalog",
            &EXTENDED_OBJECT_PROPERTY.to_ascii_uppercase()
        ));
    }

    #[test]
    fn common_attribute_content_is_a_controlled_composition() {
        let guid = "964e62d0-81d1-45c8-a45c-41c7923e0ef5";
        assert_eq!(guid_for("CommonAttribute", "Content"), Some(guid));
        assert_eq!(
            meaning_for_state("CommonAttribute", guid, 3),
            Some(Meaning::PropertyWithState("Content"))
        );
        assert_eq!(meaning_for_state("FunctionalOption", guid, 3), None);
        assert!(!guid_allows_notify(guid));
        assert_eq!(meaning_for_state("CommonAttribute", guid, 0), None);
    }

    #[test]
    fn every_non_group_rule_round_trips_bidirectionally() {
        for entry in ELEMENT_RULES {
            for &element in entry.elements {
                let name = entry.name().unwrap();
                let guid = guid_for(element, name).unwrap_or_else(|| panic!("{element}.{name}"));
                for &profile in ProfileId::ALL {
                    assert_eq!(
                        entry.guid(element, profile),
                        Some(guid),
                        "{profile:?}: {element}.{name}"
                    );
                }
                assert_eq!(
                    meaning(element, guid),
                    Some(entry.meaning),
                    "{element}.{name} {guid}"
                );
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
        for &(elements, name) in UNCONTROLLED_ONLY_RULES {
            for &element in elements {
                let guid = property_guid(element, name, ProfileId::V8_3_27)
                    .unwrap_or_else(|| panic!("{element}.{name}"));
                for &profile in ProfileId::ALL {
                    assert_eq!(property_guid(element, name, profile), Some(guid));
                }
                assert_eq!(meaning(element, guid), None, "{element}.{name} {guid}");
                assert!(
                    allows_uncontrolled_property(element, guid),
                    "{element}.{name} {guid}"
                );
                assert!(!allows_uncontrolled_property("Language", guid), "{guid}");
            }
        }
        assert!(allows_uncontrolled_property(
            "CommonPicture",
            COMMON_PICTURE_UNCONTROLLED
        ));
        assert_eq!(meaning("CommonPicture", COMMON_PICTURE_UNCONTROLLED), None);
        assert!(!allows_uncontrolled_property(
            "Language",
            COMMON_PICTURE_UNCONTROLLED
        ));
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
