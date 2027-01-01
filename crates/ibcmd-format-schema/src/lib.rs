//! Declarative, versioned format schemas for 1C:Enterprise metadata and forms.
//!
//! Architectural boundary (see issue #953):
//! - **One semantic domain model (`ibcmd-ir`)** holds the union of concepts across
//!   platform versions (`8.3.27`, `8.5.1`, `8.5.4`, ...).
//! - **Separate declarative version profiles (`ProfileId` + `ProfileDelta`)**
//!   describe each platform release's exact wire revisions, brace tuple slots,
//!   Designer XML tags/orders, EDT `.mdo`/`.form` tags/implicit defaults, and
//!   service-cache (`.si`) projections.
//!
//! Adding a new scalar/enum/reference property requires a single [`FieldSpec`]
//! entry here; every codec (`Brace`, `Designer XML`, `EDT`, `.si` projection,
//! and fail-closed cross-profile loss checking) consumes the resolved schema.

#![forbid(unsafe_code)]

pub mod accounting_register;
pub mod accumulation_register;
pub mod basic_db_object;
pub mod basic_feature;
pub mod basic_form;
pub mod basic_register;
pub mod basic_tabular_section;
pub mod basic_template;
pub mod bot;
pub mod builtin_types;
pub mod business_process;
pub mod calculation_register;
pub mod catalog;
pub mod chart_of_accounts;
pub mod chart_of_calculation_types;
pub mod chart_of_characteristic_types;
pub mod command_group;
pub mod command_interface;
pub mod commands;
pub mod common_attribute;
pub mod common_command;
pub mod common_module;
pub mod common_picture;
pub mod common_template;
pub mod configuration;
pub mod configuration_root;
pub mod constant;
pub mod data_processor;
pub mod defined_type;
pub mod document;
pub mod document_journal;
pub mod document_numerator;
pub mod edt;
pub mod enum_object;
pub mod event_subscription;
pub mod exchange_plan;
pub mod extension_properties;
pub mod external_data_source;
pub mod filter_criterion;
pub mod form;
pub mod form_commands;
pub mod form_events;
pub mod form_v85_rules;
pub mod form_v85_slots;
pub mod form_xml_order;
pub mod functional_option;
pub mod functional_options_parameter;
pub mod generated_types;
pub mod http_service;
pub mod information_register;
pub mod integration_service;
pub mod interface;
pub mod language;
pub mod md_object;
pub mod metadata_kind;
pub mod mxl;
pub mod palette_color;
pub mod picture;
pub mod pictures;
pub mod profiles;
pub mod queue;
pub mod report;
pub mod role;
pub mod role_rights;
pub mod scheduled_job;
pub mod sequence;
pub mod session_parameter;
pub mod settings_storage;
pub mod standard_attribute_bag;
pub mod style_item;
pub mod subsystem;
pub mod task;
pub mod web_service;
pub mod websocket_client;
pub mod ws_reference;
pub mod xdto_package;

use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;

/// Supported platform format profiles.
///
/// Each newer profile extends its parent via an explicit [`ProfileDelta`]
/// rather than duplicating unchanged schemas or chaining down-convert passes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProfileId {
    /// 1C:Enterprise 8.3.27 (Designer XML 2.20).
    V8_3_27,
    /// 1C:Enterprise 8.5.1 (Designer XML 2.21).
    V8_5_1,
    /// 1C:Enterprise 8.5.4 (Designer XML 2.22, scalability delta over 8.5.1).
    V8_5_4,
}

impl ProfileId {
    /// All declared profiles in ascending inheritance order.
    pub const ALL: &'static [ProfileId] =
        &[ProfileId::V8_3_27, ProfileId::V8_5_1, ProfileId::V8_5_4];

    /// Parent profile this profile inherits from, if any.
    pub const fn parent(self) -> Option<ProfileId> {
        match self {
            Self::V8_3_27 => None,
            Self::V8_5_1 => Some(Self::V8_3_27),
            Self::V8_5_4 => Some(Self::V8_5_1),
        }
    }

    /// Designer XML `version="..."` attribute for this profile.
    pub const fn xml_version(self) -> &'static str {
        match self {
            Self::V8_3_27 => "2.20",
            Self::V8_5_1 => "2.21",
            Self::V8_5_4 => "2.22",
        }
    }

    /// Maps a Designer XML `version="..."` attribute to its profile.
    pub fn from_xml_version(version: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|profile| profile.xml_version() == version)
    }

    /// Profiles with stored ordinary owner edits checked in both directions.
    pub const fn supports_stored_scalar_edits(self) -> bool {
        matches!(self, Self::V8_3_27 | Self::V8_5_1)
    }

    /// Whether Designer XML `<MetaDataObject>` declares `xmlns:pal`.
    pub const fn has_palette_namespace(self) -> bool {
        matches!(self, Self::V8_5_1 | Self::V8_5_4)
    }

    /// Walks the inheritance chain from root ancestor down to `self`.
    pub fn lineage(self) -> Vec<ProfileId> {
        let mut chain = Vec::new();
        let mut cursor = Some(self);
        while let Some(profile) = cursor {
            chain.push(profile);
            cursor = profile.parent();
        }
        chain.reverse();
        chain
    }
}

/// Revision of the metadata class/property schema.
///
/// Revisions are ordered: writing to an older schema revision simply omits
/// every property declared with a newer [`FieldSpec::since`] value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SchemaRevision {
    /// Baseline metadata schema revision.
    V3,
    /// Next schema revision; properties introduced here are dropped when
    /// targeting [`SchemaRevision::V3`].
    V4,
}

/// Canonical object or form-element kinds modeled by this schema crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObjectKind {
    Configuration,
    Language,
    Role,
    Style,
    CommonModule,
    CommonPicture,
    CommonTemplate,
    StyleItem,
    PaletteColor,
    Queue,
    QueueAttribute,
    QueueDimension,
    Interface,
    CommonCommand,
    CommandGroup,
    Subsystem,
    XDTOPackage,
    WebService,
    WebServiceOperation,
    WebServiceParameter,
    HTTPService,
    URLTemplate,
    HTTPServiceMethod,
    WSReference,
    IntegrationService,
    IntegrationServiceChannel,
    Bot,
    WebSocketClient,
    Catalog,
    CatalogAttribute,
    CatalogTabularSection,
    CatalogCommand,
    CatalogForm,
    Document,
    DocumentAttribute,
    DocumentTabularSection,
    DocumentCommand,
    DocumentForm,
    InformationRegister,
    InformationRegisterResource,
    InformationRegisterAttribute,
    InformationRegisterDimension,
    AccumulationRegister,
    AccumulationRegisterResource,
    AccumulationRegisterAttribute,
    AccumulationRegisterDimension,
    AccountingRegister,
    AccountingRegisterDimension,
    AccountingRegisterResource,
    AccountingRegisterAttribute,
    CalculationRegister,
    CalculationRegisterResource,
    CalculationRegisterAttribute,
    CalculationRegisterDimension,
    Recalculation,
    RecalculationDimension,
    ExternalDataSource,
    ExternalDataSourceFunction,
    ExternalDataSourceTable,
    ExternalDataSourceField,
    ExternalDataSourceCube,
    ExternalDataSourceCubeDimension,
    ExternalDataSourceCubeResource,
    ExternalDataSourceCubeDimensionTable,
    InformationRegisterForm,
    AccumulationRegisterForm,
    AccountingRegisterForm,
    CalculationRegisterForm,
    ExternalDataSourceTableForm,
    ExternalDataSourceCubeForm,
    ExternalDataSourceDimensionTableForm,
    InformationRegisterCommand,
    AccumulationRegisterCommand,
    AccountingRegisterCommand,
    CalculationRegisterCommand,
    ExternalDataSourceTableCommand,
    ExternalDataSourceCubeCommand,
    ExternalDataSourceDimensionTableCommand,
    TabularSectionAttribute,
    Template,
    Constant,
    DefinedType,
    SessionParameter,
    CommonAttribute,
    FunctionalOption,
    FunctionalOptionsParameter,
    EventSubscription,
    ScheduledJob,
    DocumentNumerator,
    Sequence,
    SequenceDimension,
    FilterCriterion,
    FilterCriterionCommand,
    SettingsStorage,
    Form,
    FormTable,
    FormInputField,
    FormButton,
    FormPage,
    FormUsualGroup,
    FormPictureDecoration,
    FormField,
    FormCheckBoxField,
    FormPictureField,
    ExchangePlan,
    ExchangePlanAttribute,
    ExchangePlanTabularSection,
    ExchangePlanCommand,
    ExchangePlanForm,
    ChartOfCharacteristicTypes,
    ChartOfCharacteristicTypesAttribute,
    ChartOfCharacteristicTypesTabularSection,
    ChartOfCharacteristicTypesCommand,
    ChartOfCharacteristicTypesForm,
    ChartOfAccounts,
    ChartOfAccountsAttribute,
    ChartOfAccountsTabularSection,
    AccountingFlag,
    ExtDimensionAccountingFlag,
    ChartOfAccountsCommand,
    ChartOfAccountsForm,
    ChartOfCalculationTypes,
    ChartOfCalculationTypesAttribute,
    ChartOfCalculationTypesTabularSection,
    ChartOfCalculationTypesCommand,
    ChartOfCalculationTypesForm,
    BusinessProcess,
    BusinessProcessAttribute,
    BusinessProcessTabularSection,
    BusinessProcessCommand,
    BusinessProcessForm,
    Task,
    TaskAttribute,
    TaskTabularSection,
    AddressingAttribute,
    TaskCommand,
    TaskForm,
    Enum,
    EnumValue,
    EnumCommand,
    EnumForm,
    DocumentJournal,
    DocumentJournalColumn,
    DocumentJournalCommand,
    DocumentJournalForm,
    Report,
    ReportAttribute,
    ReportTabularSection,
    ReportTabularSectionAttribute,
    ReportCommand,
    ReportForm,
    ExternalReport,
    DataProcessor,
    DataProcessorAttribute,
    DataProcessorTabularSection,
    DataProcessorTabularSectionAttribute,
    DataProcessorCommand,
    DataProcessorForm,
    ExternalDataProcessor,
    /// Shared BasicForm metadata record, distinct from the Ext/Form.xml body.
    FormDescriptor,
}

impl ObjectKind {
    pub const ALL: &'static [ObjectKind] = &[
        ObjectKind::Configuration,
        ObjectKind::Language,
        ObjectKind::Role,
        ObjectKind::Style,
        ObjectKind::CommonModule,
        ObjectKind::CommonPicture,
        ObjectKind::CommonTemplate,
        ObjectKind::StyleItem,
        ObjectKind::PaletteColor,
        ObjectKind::Queue,
        ObjectKind::QueueAttribute,
        ObjectKind::QueueDimension,
        ObjectKind::Interface,
        ObjectKind::CommonCommand,
        ObjectKind::CommandGroup,
        ObjectKind::Subsystem,
        ObjectKind::XDTOPackage,
        ObjectKind::WebService,
        ObjectKind::WebServiceOperation,
        ObjectKind::WebServiceParameter,
        ObjectKind::HTTPService,
        ObjectKind::URLTemplate,
        ObjectKind::HTTPServiceMethod,
        ObjectKind::WSReference,
        ObjectKind::IntegrationService,
        ObjectKind::IntegrationServiceChannel,
        ObjectKind::Bot,
        ObjectKind::WebSocketClient,
        ObjectKind::Catalog,
        ObjectKind::CatalogAttribute,
        ObjectKind::CatalogTabularSection,
        ObjectKind::CatalogCommand,
        ObjectKind::CatalogForm,
        ObjectKind::Document,
        ObjectKind::DocumentAttribute,
        ObjectKind::DocumentTabularSection,
        ObjectKind::DocumentCommand,
        ObjectKind::DocumentForm,
        ObjectKind::InformationRegister,
        ObjectKind::InformationRegisterResource,
        ObjectKind::InformationRegisterAttribute,
        ObjectKind::InformationRegisterDimension,
        ObjectKind::AccumulationRegister,
        ObjectKind::AccumulationRegisterResource,
        ObjectKind::AccumulationRegisterAttribute,
        ObjectKind::AccumulationRegisterDimension,
        ObjectKind::AccountingRegister,
        ObjectKind::AccountingRegisterDimension,
        ObjectKind::AccountingRegisterResource,
        ObjectKind::AccountingRegisterAttribute,
        ObjectKind::CalculationRegister,
        ObjectKind::CalculationRegisterResource,
        ObjectKind::CalculationRegisterAttribute,
        ObjectKind::CalculationRegisterDimension,
        ObjectKind::Recalculation,
        ObjectKind::RecalculationDimension,
        ObjectKind::ExternalDataSource,
        ObjectKind::ExternalDataSourceFunction,
        ObjectKind::ExternalDataSourceTable,
        ObjectKind::ExternalDataSourceField,
        ObjectKind::ExternalDataSourceCube,
        ObjectKind::ExternalDataSourceCubeDimension,
        ObjectKind::ExternalDataSourceCubeResource,
        ObjectKind::ExternalDataSourceCubeDimensionTable,
        ObjectKind::InformationRegisterForm,
        ObjectKind::AccumulationRegisterForm,
        ObjectKind::AccountingRegisterForm,
        ObjectKind::CalculationRegisterForm,
        ObjectKind::ExternalDataSourceTableForm,
        ObjectKind::ExternalDataSourceCubeForm,
        ObjectKind::ExternalDataSourceDimensionTableForm,
        ObjectKind::InformationRegisterCommand,
        ObjectKind::AccumulationRegisterCommand,
        ObjectKind::AccountingRegisterCommand,
        ObjectKind::CalculationRegisterCommand,
        ObjectKind::ExternalDataSourceTableCommand,
        ObjectKind::ExternalDataSourceCubeCommand,
        ObjectKind::ExternalDataSourceDimensionTableCommand,
        ObjectKind::TabularSectionAttribute,
        ObjectKind::Template,
        ObjectKind::Constant,
        ObjectKind::DefinedType,
        ObjectKind::SessionParameter,
        ObjectKind::CommonAttribute,
        ObjectKind::FunctionalOption,
        ObjectKind::FunctionalOptionsParameter,
        ObjectKind::EventSubscription,
        ObjectKind::ScheduledJob,
        ObjectKind::DocumentNumerator,
        ObjectKind::Sequence,
        ObjectKind::SequenceDimension,
        ObjectKind::FilterCriterion,
        ObjectKind::FilterCriterionCommand,
        ObjectKind::SettingsStorage,
        ObjectKind::Form,
        ObjectKind::FormTable,
        ObjectKind::FormInputField,
        ObjectKind::FormButton,
        ObjectKind::FormPage,
        ObjectKind::FormUsualGroup,
        ObjectKind::FormPictureDecoration,
        ObjectKind::FormField,
        ObjectKind::FormCheckBoxField,
        ObjectKind::FormPictureField,
        ObjectKind::ExchangePlan,
        ObjectKind::ExchangePlanAttribute,
        ObjectKind::ExchangePlanTabularSection,
        ObjectKind::ExchangePlanCommand,
        ObjectKind::ExchangePlanForm,
        ObjectKind::ChartOfCharacteristicTypes,
        ObjectKind::ChartOfCharacteristicTypesAttribute,
        ObjectKind::ChartOfCharacteristicTypesTabularSection,
        ObjectKind::ChartOfCharacteristicTypesCommand,
        ObjectKind::ChartOfCharacteristicTypesForm,
        ObjectKind::ChartOfAccounts,
        ObjectKind::ChartOfAccountsAttribute,
        ObjectKind::ChartOfAccountsTabularSection,
        ObjectKind::AccountingFlag,
        ObjectKind::ExtDimensionAccountingFlag,
        ObjectKind::ChartOfAccountsCommand,
        ObjectKind::ChartOfAccountsForm,
        ObjectKind::ChartOfCalculationTypes,
        ObjectKind::ChartOfCalculationTypesAttribute,
        ObjectKind::ChartOfCalculationTypesTabularSection,
        ObjectKind::ChartOfCalculationTypesCommand,
        ObjectKind::ChartOfCalculationTypesForm,
        ObjectKind::BusinessProcess,
        ObjectKind::BusinessProcessAttribute,
        ObjectKind::BusinessProcessTabularSection,
        ObjectKind::BusinessProcessCommand,
        ObjectKind::BusinessProcessForm,
        ObjectKind::Task,
        ObjectKind::TaskAttribute,
        ObjectKind::TaskTabularSection,
        ObjectKind::AddressingAttribute,
        ObjectKind::TaskCommand,
        ObjectKind::TaskForm,
        ObjectKind::Enum,
        ObjectKind::EnumValue,
        ObjectKind::EnumCommand,
        ObjectKind::EnumForm,
        ObjectKind::DocumentJournal,
        ObjectKind::DocumentJournalColumn,
        ObjectKind::DocumentJournalCommand,
        ObjectKind::DocumentJournalForm,
        ObjectKind::Report,
        ObjectKind::ReportAttribute,
        ObjectKind::ReportTabularSection,
        ObjectKind::ReportTabularSectionAttribute,
        ObjectKind::ReportCommand,
        ObjectKind::ReportForm,
        ObjectKind::ExternalReport,
        ObjectKind::DataProcessor,
        ObjectKind::DataProcessorAttribute,
        ObjectKind::DataProcessorTabularSection,
        ObjectKind::DataProcessorTabularSectionAttribute,
        ObjectKind::DataProcessorCommand,
        ObjectKind::DataProcessorForm,
        ObjectKind::ExternalDataProcessor,
        ObjectKind::FormDescriptor,
    ];

    /// Canonical Designer XML element name.
    pub const fn xml_name(self) -> &'static str {
        match self {
            Self::Configuration => "Configuration",
            Self::Language => "Language",
            Self::Role => "Role",
            Self::Style => "Style",
            Self::CommonModule => "CommonModule",
            Self::CommonPicture => "CommonPicture",
            Self::CommonTemplate => "CommonTemplate",
            Self::StyleItem => "StyleItem",
            Self::PaletteColor => "PaletteColor",
            Self::Queue => "Queue",
            Self::QueueAttribute => "Attribute",
            Self::QueueDimension => "Dimension",
            Self::Interface => "Interface",
            Self::CommonCommand => "CommonCommand",
            Self::CommandGroup => "CommandGroup",
            Self::Subsystem => "Subsystem",
            Self::XDTOPackage => "XDTOPackage",
            Self::WebService => "WebService",
            Self::WebServiceOperation => "Operation",
            Self::WebServiceParameter => "Parameter",
            Self::HTTPService => "HTTPService",
            Self::URLTemplate => "URLTemplate",
            Self::HTTPServiceMethod => "Method",
            Self::WSReference => "WSReference",
            Self::IntegrationService => "IntegrationService",
            Self::IntegrationServiceChannel => "IntegrationServiceChannel",
            Self::Bot => "Bot",
            Self::WebSocketClient => "WebSocketClient",
            Self::Catalog => "Catalog",
            Self::Document => "Document",
            Self::ExchangePlan => "ExchangePlan",
            Self::ChartOfCharacteristicTypes => "ChartOfCharacteristicTypes",
            Self::ChartOfAccounts => "ChartOfAccounts",
            Self::ChartOfCalculationTypes => "ChartOfCalculationTypes",
            Self::BusinessProcess => "BusinessProcess",
            Self::Task => "Task",
            Self::Enum => "Enum",
            Self::EnumValue => "EnumValue",
            Self::DocumentJournal => "DocumentJournal",
            Self::DocumentJournalColumn => "Column",
            Self::Report => "Report",
            Self::ExternalReport => "ExternalReport",
            Self::DataProcessor => "DataProcessor",
            Self::ExternalDataProcessor => "ExternalDataProcessor",
            Self::AccountingFlag => "AccountingFlag",
            Self::ExtDimensionAccountingFlag => "ExtDimensionAccountingFlag",
            Self::AddressingAttribute => "AddressingAttribute",
            Self::CatalogAttribute
            | Self::DocumentAttribute
            | Self::TabularSectionAttribute
            | Self::ExchangePlanAttribute
            | Self::ChartOfCharacteristicTypesAttribute
            | Self::ChartOfAccountsAttribute
            | Self::ChartOfCalculationTypesAttribute
            | Self::BusinessProcessAttribute
            | Self::TaskAttribute
            | Self::ReportAttribute
            | Self::ReportTabularSectionAttribute
            | Self::DataProcessorAttribute
            | Self::DataProcessorTabularSectionAttribute => "Attribute",
            Self::CatalogTabularSection
            | Self::DocumentTabularSection
            | Self::ExchangePlanTabularSection
            | Self::ChartOfCharacteristicTypesTabularSection
            | Self::ChartOfAccountsTabularSection
            | Self::ChartOfCalculationTypesTabularSection
            | Self::BusinessProcessTabularSection
            | Self::TaskTabularSection
            | Self::ReportTabularSection
            | Self::DataProcessorTabularSection => "TabularSection",
            Self::CatalogCommand
            | Self::DocumentCommand
            | Self::ExchangePlanCommand
            | Self::ChartOfCharacteristicTypesCommand
            | Self::ChartOfAccountsCommand
            | Self::ChartOfCalculationTypesCommand
            | Self::BusinessProcessCommand
            | Self::TaskCommand
            | Self::EnumCommand
            | Self::DocumentJournalCommand
            | Self::ReportCommand
            | Self::FilterCriterionCommand
            | Self::DataProcessorCommand => "Command",
            Self::CatalogForm
            | Self::DocumentForm
            | Self::ExchangePlanForm
            | Self::ChartOfCharacteristicTypesForm
            | Self::ChartOfAccountsForm
            | Self::ChartOfCalculationTypesForm
            | Self::BusinessProcessForm
            | Self::TaskForm
            | Self::EnumForm
            | Self::DocumentJournalForm
            | Self::ReportForm
            | Self::DataProcessorForm
            | Self::FormDescriptor
            | Self::Form => "Form",
            Self::InformationRegister => "InformationRegister",
            Self::InformationRegisterResource => "Resource",
            Self::InformationRegisterAttribute => "Attribute",
            Self::InformationRegisterDimension => "Dimension",
            Self::AccumulationRegister => "AccumulationRegister",
            Self::AccumulationRegisterResource => "Resource",
            Self::AccumulationRegisterAttribute => "Attribute",
            Self::AccumulationRegisterDimension => "Dimension",
            Self::AccountingRegister => "AccountingRegister",
            Self::AccountingRegisterDimension => "Dimension",
            Self::AccountingRegisterResource => "Resource",
            Self::AccountingRegisterAttribute => "Attribute",
            Self::CalculationRegister => "CalculationRegister",
            Self::CalculationRegisterResource => "Resource",
            Self::CalculationRegisterAttribute => "Attribute",
            Self::CalculationRegisterDimension => "Dimension",
            Self::Recalculation => "Recalculation",
            Self::RecalculationDimension => "Dimension",
            Self::ExternalDataSource => "ExternalDataSource",
            Self::ExternalDataSourceFunction => "Function",
            Self::ExternalDataSourceTable => "Table",
            Self::ExternalDataSourceField => "Field",
            Self::ExternalDataSourceCube => "Cube",
            Self::ExternalDataSourceCubeDimension => "Dimension",
            Self::ExternalDataSourceCubeResource => "Resource",
            Self::ExternalDataSourceCubeDimensionTable => "DimensionTable",
            Self::InformationRegisterForm => "Form",
            Self::AccumulationRegisterForm => "Form",
            Self::AccountingRegisterForm => "Form",
            Self::CalculationRegisterForm => "Form",
            Self::ExternalDataSourceTableForm => "Form",
            Self::ExternalDataSourceCubeForm => "Form",
            Self::ExternalDataSourceDimensionTableForm => "Form",
            Self::InformationRegisterCommand => "Command",
            Self::AccumulationRegisterCommand => "Command",
            Self::AccountingRegisterCommand => "Command",
            Self::CalculationRegisterCommand => "Command",
            Self::ExternalDataSourceTableCommand => "Command",
            Self::ExternalDataSourceCubeCommand => "Command",
            Self::ExternalDataSourceDimensionTableCommand => "Command",
            Self::Template => "Template",
            Self::Constant => "Constant",
            Self::DefinedType => "DefinedType",
            Self::SessionParameter => "SessionParameter",
            Self::CommonAttribute => "CommonAttribute",
            Self::FunctionalOption => "FunctionalOption",
            Self::FunctionalOptionsParameter => "FunctionalOptionsParameter",
            Self::EventSubscription => "EventSubscription",
            Self::ScheduledJob => "ScheduledJob",
            Self::DocumentNumerator => "DocumentNumerator",
            Self::Sequence => "Sequence",
            Self::SequenceDimension => "Dimension",
            Self::FilterCriterion => "FilterCriterion",
            Self::SettingsStorage => "SettingsStorage",
            Self::FormTable => "Table",
            Self::FormInputField => "InputField",
            Self::FormButton => "Button",
            Self::FormPage => "Page",
            Self::FormUsualGroup => "UsualGroup",
            Self::FormPictureDecoration => "PictureDecoration",
            Self::FormField => "Field",
            Self::FormCheckBoxField => "CheckBoxField",
            Self::FormPictureField => "PictureField",
        }
    }

    /// Canonical EDT `.mdo` root element name (for metadata objects).
    pub const fn edt_mdo_root(self) -> Option<&'static str> {
        match self {
            Self::Configuration => Some("mdclass:Configuration"),
            Self::Language => None,
            Self::Role => Some("mdclass:Role"),
            Self::Style => Some("mdclass:Style"),
            Self::CommonModule => Some("mdclass:CommonModule"),
            Self::CommonPicture => Some("mdclass:CommonPicture"),
            Self::CommonTemplate => Some("mdclass:CommonTemplate"),
            Self::StyleItem => Some("mdclass:StyleItem"),
            Self::PaletteColor => Some("mdclass:PaletteColor"),
            Self::Queue => Some("mdclass:Queue"),
            Self::QueueAttribute => None,
            Self::QueueDimension => None,
            Self::Interface => Some("mdclass:Interface"),
            Self::CommonCommand => Some("mdclass:CommonCommand"),
            Self::CommandGroup => Some("mdclass:CommandGroup"),
            Self::Subsystem => Some("mdclass:Subsystem"),
            Self::XDTOPackage => Some("mdclass:XDTOPackage"),
            Self::WebService => Some("mdclass:WebService"),
            Self::WebServiceOperation => None,
            Self::WebServiceParameter => None,
            Self::HTTPService => Some("mdclass:HTTPService"),
            Self::URLTemplate => None,
            Self::HTTPServiceMethod => None,
            Self::WSReference => Some("mdclass:WSReference"),
            Self::IntegrationService => Some("mdclass:IntegrationService"),
            Self::IntegrationServiceChannel => None,
            Self::Bot => Some("mdclass:Bot"),
            Self::WebSocketClient => Some("mdclass:WebSocketClient"),
            Self::Catalog => Some("mdclass:Catalog"),
            Self::Document => Some("mdclass:Document"),
            Self::Constant => Some("mdclass:Constant"),
            Self::DefinedType => Some("mdclass:DefinedType"),
            Self::SessionParameter => Some("mdclass:SessionParameter"),
            Self::CommonAttribute => Some("mdclass:CommonAttribute"),
            Self::FunctionalOption => Some("mdclass:FunctionalOption"),
            Self::FunctionalOptionsParameter => Some("mdclass:FunctionalOptionsParameter"),
            Self::EventSubscription => Some("mdclass:EventSubscription"),
            Self::ScheduledJob => Some("mdclass:ScheduledJob"),
            Self::DocumentNumerator => Some("mdclass:DocumentNumerator"),
            Self::Sequence => Some("mdclass:Sequence"),
            Self::FilterCriterion => Some("mdclass:FilterCriterion"),
            Self::SettingsStorage => Some("mdclass:SettingsStorage"),
            Self::ExchangePlan => Some("mdclass:ExchangePlan"),
            Self::ChartOfCharacteristicTypes => Some("mdclass:ChartOfCharacteristicTypes"),
            Self::ChartOfAccounts => Some("mdclass:ChartOfAccounts"),
            Self::ChartOfCalculationTypes => Some("mdclass:ChartOfCalculationTypes"),
            Self::BusinessProcess => Some("mdclass:BusinessProcess"),
            Self::Task => Some("mdclass:Task"),
            Self::Enum => Some("mdclass:Enum"),
            Self::DocumentJournal => Some("mdclass:DocumentJournal"),
            Self::Report => Some("mdclass:Report"),
            Self::ExternalReport => Some("mdclass:ExternalReport"),
            Self::DataProcessor => Some("mdclass:DataProcessor"),
            Self::ExternalDataProcessor => Some("mdclass:ExternalDataProcessor"),
            Self::InformationRegister => Some("mdclass:InformationRegister"),
            Self::AccumulationRegister => Some("mdclass:AccumulationRegister"),
            Self::AccountingRegister => Some("mdclass:AccountingRegister"),
            Self::CalculationRegister => Some("mdclass:CalculationRegister"),
            Self::ExternalDataSource => Some("mdclass:ExternalDataSource"),
            Self::ExternalDataSourceTable => Some("mdclass:Table"),
            Self::ExternalDataSourceCube => Some("mdclass:Cube"),
            Self::ExternalDataSourceCubeDimensionTable => Some("mdclass:DimensionTable"),
            _ => None,
        }
    }
}

/// Stable semantic identifier of one property within an [`ObjectKind`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FieldId(pub &'static str);

/// One entry of a closed 1C enumeration mapping brace wire code <-> XML <-> EDT.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnumEntry {
    /// Raw brace atom stored in CF/1CD/SQL (e.g. `"0"`, `"1"`, `"2"`).
    pub brace: &'static str,
    /// Designer XML text; `None` means the default is omitted in XML.
    pub xml: Option<&'static str>,
    /// EDT `.mdo`/`.form` text; `None` means the default is omitted in EDT.
    pub edt: Option<&'static str>,
}

/// Closed lookup table for a 1C enum or tri-state value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValueMap {
    pub entries: &'static [EnumEntry],
}

impl ValueMap {
    pub const fn new(entries: &'static [EnumEntry]) -> Self {
        Self { entries }
    }

    pub fn from_brace(&self, code: &str) -> Option<EnumEntry> {
        self.entries.iter().copied().find(|e| e.brace == code)
    }

    pub fn from_xml(&self, xml: Option<&str>) -> Option<EnumEntry> {
        self.entries.iter().copied().find(|e| e.xml == xml)
    }

    pub fn from_edt(&self, edt: Option<&str>) -> Option<EnumEntry> {
        self.entries.iter().copied().find(|e| e.edt == edt)
    }
}

/// Semantic value type carried in `ibcmd-ir`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueKind {
    Bool,
    Int,
    UInt,
    Str,
    /// String stored inside a 2-member brace wrapper `{"<value>", <trailing_const>}` (e.g. `WSReference.LocationURL`).
    WrappedStr {
        trailing_const: &'static str,
    },
    Localized,
    Uuid,
    DesignTimeRef {
        expected_kind: Option<&'static str>,
    },
    /// Design-time UUID stored inside a 2-member wrapper `{1, <uuid>}` (`CommonAttribute` separation refs).
    WrappedDesignTimeRef {
        expected_kind: Option<&'static str>,
    },
    DesignTimeRefList {
        /// Single class name or a pipe-separated set of allowed classes.
        expected_kind: Option<&'static str>,
    },
    /// Reference list whose empty form omits the count atom (`{0}` instead of `{0,0}`).
    CompactDesignTimeRefList {
        expected_kind: Option<&'static str>,
    },
    /// `FunctionalOption.Content`: typed list `{1, N, {0, <ref_item>}, ...}`.
    FunctionalOptionContent,
    /// `CommonAttribute.Content`: `{3, N, <obj_uuid>, {2, <use>, <cond_uuid>}, ...}`.
    CommonAttributeContent,
    /// `CommonModule.<Module>.<Method>` stored across module UUID + method string slots.
    Handler,
    /// `EventSubscription.Event`: bilingual wire spelling `<English>_<Russian>`.
    EventName,
    /// Qualified XDTO type `{"namespace", "name"}` rendered as `prefix:local` in XML and `<name>`/`<nsUri>` in EDT.
    XdtoQName {
        designer_depth: usize,
    },
    /// `WebService.XDTOPackages` split across a brace reference list and namespace string list.
    XdtoPackageList,
    /// `WebSocketClient.Headers` key/value string pairs stored as a brace `ValueList` of `KeyAndValue`.
    KeyValueStringList,
    FieldRefList,
    StandardAttributes,
    StandardTabularSections,
    Characteristics,
    TypedValue,
    LinkByType,
    ChoiceParameterLinks,
    ChoiceParameters,
    EnumValueColor,
    Picture,
    Color,
    StyleValue,
    CommandGroup,
    Shortcut,
    TypeDescription,
    Enum(&'static ValueMap),
    EnumList(&'static ValueMap),
    VersionToken,
}

/// Produced runtime type (`<xr:GeneratedType>` in Designer XML, `<producedTypes>` in EDT).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProducedTypeSpec {
    /// Designer XML `category="..."` (e.g. `"Manager"`).
    pub category: &'static str,
    /// Designer XML type name prefix (e.g. `"WSReferenceManager"` -> `"WSReferenceManager.<Name>"`).
    pub designer_type_prefix: &'static str,
    /// EDT `<producedTypes>` child tag (e.g. `"managerType"`).
    pub edt_tag: &'static str,
}

/// Inline nested child collection owned inside a parent brace record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InlineChildCollectionSpec {
    /// Schema kind of each inline child entry.
    pub kind: ObjectKind,
    /// Brace child collection class UUID (`{<collection_class>, N, <entry>...}`).
    pub collection_class: &'static str,
    /// Designer XML element name inside `<ChildObjects>` (e.g. `"Operation"`, `"URLTemplate"`).
    pub xml_tag: &'static str,
    /// EDT `.mdo` repeated sibling element name (e.g. `"operations"`, `"urlTemplates"`).
    pub edt_tag: &'static str,
}

/// Coordinate of a property inside a native 1C brace record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BraceSlot {
    /// Position inside the record tuple is owned by each concrete class's
    /// `RevisionSpec.slots` rather than hardcoded on the inherited [`FieldSpec`].
    RecordField,
    /// Direct top-level slot index in the properties tuple (e.g. Configuration field 17).
    Tuple(usize),
    /// Paired coordinate across two top-level tuple slots (e.g. Configuration rev-76
    /// `InterfaceCompatibilityMode` stored across `(38, 62)`).
    TuplePair(usize, usize),
    /// Inside the standard `{3,{1,0,<uuid>},"Name",<synonym>,"Comment",...}` header at slot 1.
    HeaderUuid,
    HeaderName,
    HeaderSynonym,
    HeaderComment,
    HeaderBelonging,
    HeaderExtendedObject,
    HeaderActionOnConfigurationObjectMissing,
    /// Logical slot in a rev-59 Form 12-member root trailer (skipping optional panel slots).
    FormRootTrailer {
        slot: usize,
        logical_len: usize,
        panel_slots: &'static [usize],
    },
    /// Slot in an appended form-item tail (e.g. rev-73 Table 28-member tail slot 15).
    FormItemTail {
        revision: &'static str,
        slot: usize,
        tail_len: usize,
    },
    /// Not stored directly in the brace tuple for this profile (e.g. XML-only / EDT-only).
    Absent,
}

/// How Designer XML formats an empty or default value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XmlEmptyStyle {
    /// Always emit `<Tag/>` when empty (standard for Metadata `<Properties>`).
    SelfClosing,
    /// Omit `<Tag>` completely when the value equals `default_xml` (standard for Forms).
    OmitWhenDefault,
    /// Omit `<Tag>` when empty.
    OmitWhenEmpty,
}

/// Designer XML representation of a [`FieldSpec`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct XmlBinding {
    pub tag: &'static str,
    pub namespace: Option<&'static str>,
    pub empty_style: XmlEmptyStyle,
    pub default_xml: Option<&'static str>,
}

/// How EDT represents a list property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdtListMode {
    None,
    /// Repeated flat sibling elements (`<content>Catalog.X</content>`).
    RepeatedSibling,
}

/// EDT `.mdo` / `.form` representation of a [`FieldSpec`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdtBinding {
    pub tag: &'static str,
    /// Value that EDT omits on write and restores implicitly on read.
    pub implicit_default: Option<&'static str>,
    pub list_mode: EdtListMode,
}

/// Service-cache (`.si`) projection role of a property for `ibcmd-restructure-engine`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiProjection {
    /// Flag bit (`0` or `1`) in `1a621f0f-5568-4183-bd9f-f6ef670e7090.si`.
    RegistryFlag { bit: u8 },
    /// Typed property entry in `c4629235-4823-4320-b8b5-1d08f4c6d612.si`.
    HelpProperty {
        id: &'static str,
        class_uuid: &'static str,
    },
    /// Reversed content UUID list in `c40aafd6-c889-4229-807a-851d0bc5bc97.si` list 1.
    SubsystemContentReversed,
    /// Sorted `UseOneCommand=true` UUID list in `c40aafd6-c889-4229-807a-851d0bc5bc97.si` list 2.
    SubsystemUseOneCommand,
    /// Section 7 localized explanation in `facbfffe-feb2-4d30-8930-a557b185e5c4.si`.
    SynonymsExplanation,
    /// Resolved command-group UUID for `BasicCommand.Group`.
    CommandGroupReference,
    /// Wire enum code of a button representation (`BasicCommand`/`CommandGroup`).
    Representation,
    /// Localized tooltip (`BasicCommand`/`CommandGroup`).
    ToolTip,
    /// Picture reference (`BasicCommand`/`CommandGroup`).
    Picture,
    /// Shortcut text of a `BasicCommand`.
    Shortcut,
    /// Wire enum code of `BasicCommand.ParameterUseMode`.
    ParameterUseMode,
    /// `BasicCommand.ModifiesData` flag.
    ModifiesData,
    /// `CommonCommand.IncludeHelpInContents` flag.
    IncludeHelpInContents,
    /// Canonical `BasicCommand.CommandParameterType` pattern.
    ParameterType,
    /// Wire enum code of `CommandGroup.Category`.
    Category,
}

/// Complete single-source-of-truth specification of one property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldSpec {
    pub id: FieldId,
    /// Stable `@MdProperty(^id = "...")` UUID from EDT `MdClass.xcore` when known.
    /// Matches the property GUID carried in `MdObjectHeader` (`property_states` / `added_values`).
    pub property_id: Option<&'static str>,
    /// Schema revision in which this property first exists.
    pub since: SchemaRevision,
    pub value_kind: ValueKind,
    pub min_profile: ProfileId,
    pub brace: BraceSlot,
    pub xml: XmlBinding,
    pub edt: Option<EdtBinding>,
    pub si: Option<SiProjection>,
}

impl FieldSpec {
    /// A direct owner atom whose XML value maps to that atom alone. The
    /// caller must also check the active revision for a named Field slot.
    fn is_direct_scalar(&self) -> bool {
        self.brace == BraceSlot::RecordField
            && matches!(
                self.value_kind,
                ValueKind::Bool | ValueKind::Int | ValueKind::UInt | ValueKind::Enum(_)
            )
            // When Periodicity is Nonperiodical, a stored true can be
            // projected as false. It cannot be inverted in isolation.
            && self.id != information_register::F_MAIN_FILTER_ON_PERIOD
    }
}

/// Explicit accounting for every positional slot `0..arity` of a brace revision.
///
/// Guarantees no slot silently falls through between decoded fields and
/// fail-closed default verification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotAccounting {
    /// Revision tag at slot 0 (e.g. `"22"`, `"68"`, `"76"`).
    RevisionTag,
    /// Standard `{3,{1,0,<uuid>},...}` metadata header.
    Header,
    /// Wrapped `{0, <header>}` metadata header used by DB metadata objects and tabular sections.
    WrappedHeader,
    /// Typed `{2, <header>, <Type>}` header used by `SessionParameter`, `FilterCriterion`, `SequenceDimension`.
    TypedHeader(FieldId),
    /// Shared `{27, {2, <header>, <Type>}, ...}` attribute body (`Constant`, `CommonAttribute`).
    AttributeBody,
    /// Generated type `TypeId` UUID for the named category (`"Object"`, `"Ref"`, `"Manager"`, ...).
    GeneratedTypeId(&'static str),
    /// Generated type `ValueId` UUID for the named category.
    GeneratedValueId(&'static str),
    /// Module UUID half of a `ValueKind::Handler` field (`EventSubscription.Handler`, `ScheduledJob.MethodName`).
    HandlerModule(FieldId),
    /// Method string half of a `ValueKind::Handler` field.
    HandlerMethod(FieldId),
    /// Exchange plan `<InternalInfo><xr:ThisNode>` UUID slot.
    ThisNode,
    /// Dormant reserved UUID slot that encodes as nil UUID (e.g. `Task` slots 13 & 14).
    NilUuidDefault,
    /// Decoded by the named [`FieldSpec`].
    Field(FieldId),
    /// Secondary coordinate of a [`BraceSlot::TuplePair`] or split field (primary slot holds `Field(id)`).
    FieldPairSecond(FieldId),
    /// Nested tuple holding several fields in positional order (e.g. `InputModes`).
    FieldGroup(&'static [FieldId]),
    /// Proven constant default verified fail-closed on decode.
    ConstDefault(&'static str),
    /// Ignored on decode; emitted with a canonical default atom/list on encode (e.g. `Constant` slot 11).
    IgnoredWithDefault(&'static str),
    /// Field observed to vary without driving `<Properties>` output (explicitly audited).
    IgnoredWithoutOutput,
    /// Slot intentionally deferred to a later migration phase (never claimed as default-verified).
    DeferredUnmodeled,
}

/// Wire revision header and complete per-slot accounting for a brace tuple.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RevisionSpec {
    pub revision_tag: &'static str,
    pub arity: usize,
    pub slots: &'static [SlotAccounting],
}

impl RevisionSpec {
    /// Read a named slot from either the original text fields or the parsed brace tree.
    pub fn slot<'a, T>(&self, fields: &'a [T], slot: SlotAccounting) -> Option<&'a T> {
        fields.get(self.slots.iter().position(|stored| *stored == slot)?)
    }
}

/// Anchor for inserting a delta field into an inherited XML or EDT order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderAnchor {
    AtEnd,
    After(&'static str),
    Before(&'static str),
}

/// One declarative delta entry added by a newer [`ProfileId`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeltaField {
    pub spec: FieldSpec,
    pub xml_anchor: OrderAnchor,
    pub edt_anchor: Option<OrderAnchor>,
}

/// Profile-level semantic validation rule (e.g. 8.5.4 forbidding `Version8_1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompatibilityRule {
    /// Refuse a specific XML enum/version value on the given field in this profile.
    ForbidFieldValue {
        field: FieldId,
        forbidden_value: &'static str,
        reason: &'static str,
    },
}

/// Base schema for an [`ObjectKind`] at its earliest supported profile.
#[derive(Clone, Copy, Debug)]
pub struct BaseObjectSchema {
    pub kind: ObjectKind,
    pub base_profile: ProfileId,
    pub revision: RevisionSpec,
    pub fields: &'static [FieldSpec],
    pub child_collection_class: Option<&'static str>,
    pub child_xml_tag: Option<&'static str>,
    pub child_edt_tag: Option<&'static str>,
}

/// Declarative per-profile delta extending a parent [`ProfileId`].
#[derive(Clone, Copy, Debug)]
pub struct ProfileDelta {
    pub profile: ProfileId,
    pub revision_override: Option<RevisionSpec>,
    pub added_fields: &'static [DeltaField],
    pub override_fields: &'static [FieldSpec],
    pub compatibility_rules: &'static [CompatibilityRule],
}

/// Materialized schema for a concrete `(ObjectKind, ProfileId)` pair.
#[derive(Clone, Debug)]
pub struct ResolvedSchema {
    pub kind: ObjectKind,
    pub profile: ProfileId,
    pub revision: RevisionSpec,
    pub fields: Vec<FieldSpec>,
    pub xml_order: Vec<FieldId>,
    pub edt_order: Vec<FieldId>,
    pub compatibility_rules: Vec<CompatibilityRule>,
    pub produced_types: &'static [ProducedTypeSpec],
    pub inline_children: &'static [InlineChildCollectionSpec],
    pub child_collection_class: Option<&'static str>,
    pub child_xml_tag: Option<&'static str>,
    pub child_edt_tag: Option<&'static str>,
    field_indices: HashMap<FieldId, usize>,
    xml_indices: HashMap<&'static str, usize>,
    edt_indices: HashMap<&'static str, usize>,
}

const OBJECT_KIND_COUNT: usize = ObjectKind::ALL.len();
const PROFILE_COUNT: usize = 3;
const SCHEMA_REVISION_COUNT: usize = 2;

fn kind_index(kind: ObjectKind) -> usize {
    kind as usize
}

fn profile_index(profile: ProfileId) -> usize {
    match profile {
        ProfileId::V8_3_27 => 0,
        ProfileId::V8_5_1 => 1,
        ProfileId::V8_5_4 => 2,
    }
}

fn revision_index(revision: SchemaRevision) -> usize {
    match revision {
        SchemaRevision::V3 => 0,
        SchemaRevision::V4 => 1,
    }
}

static RESOLVED_SCHEMAS: [OnceLock<ResolvedSchema>; OBJECT_KIND_COUNT * PROFILE_COUNT] =
    [const { OnceLock::new() }; OBJECT_KIND_COUNT * PROFILE_COUNT];
static TARGET_SCHEMAS: [OnceLock<ResolvedSchema>;
    OBJECT_KIND_COUNT * PROFILE_COUNT * SCHEMA_REVISION_COUNT] =
    [const { OnceLock::new() }; OBJECT_KIND_COUNT * PROFILE_COUNT * SCHEMA_REVISION_COUNT];

impl ResolvedSchema {
    /// Only named scalar slots on the owner itself. A RecordField may
    /// also live inside a grouped tuple or a nested attribute body.
    pub fn direct_scalars(&self) -> impl Iterator<Item = &FieldSpec> {
        self.fields.iter().filter(|field| {
            field.is_direct_scalar()
                && self
                    .revision
                    .slots
                    .contains(&SlotAccounting::Field(field.id))
        })
    }

    /// Resolves `kind` for `profile` once per process and returns the shared
    /// immutable schema. Hot codec paths use this instead of rebuilding the
    /// field/order vectors on every call.
    pub fn resolve_cached(kind: ObjectKind, profile: ProfileId) -> &'static ResolvedSchema {
        let slot = kind_index(kind) * PROFILE_COUNT + profile_index(profile);
        RESOLVED_SCHEMAS[slot].get_or_init(|| Self::resolve(kind, profile))
    }

    /// Resolves `kind` for `profile` projected to `target`, cached per
    /// `(kind, profile, revision)`.
    pub fn resolve_for_target_cached(
        kind: ObjectKind,
        profile: ProfileId,
        target: SchemaRevision,
    ) -> &'static ResolvedSchema {
        let slot = (kind_index(kind) * PROFILE_COUNT + profile_index(profile))
            * SCHEMA_REVISION_COUNT
            + revision_index(target);
        TARGET_SCHEMAS[slot].get_or_init(|| Self::resolve_cached(kind, profile).for_target(target))
    }

    fn rebuild_indices(&mut self) {
        self.field_indices.clear();
        self.xml_indices.clear();
        self.edt_indices.clear();
        self.field_indices.reserve(self.fields.len());
        self.xml_indices.reserve(self.fields.len());
        self.edt_indices.reserve(self.fields.len());
        for (index, field) in self.fields.iter().enumerate() {
            self.field_indices.entry(field.id).or_insert(index);
            self.xml_indices.entry(field.xml.tag).or_insert(index);
            if let Some(edt) = field.edt {
                self.edt_indices.entry(edt.tag).or_insert(index);
            }
        }
    }

    /// Resolves `kind` for `profile` by applying all deltas along `profile.lineage()`.
    pub fn resolve(kind: ObjectKind, profile: ProfileId) -> Self {
        let (base, deltas) = schema_definition(kind);
        let class_id = class_for_kind(kind);
        let class = class_id.and_then(md_object::class_schema);
        let mut revision = base.revision;
        let mut fields: Vec<FieldSpec> = match class_id.filter(|_| class.is_some()) {
            Some(id) => md_object::class_fields(id),
            None => base.fields.to_vec(),
        };
        let mut xml_order: Vec<FieldId> = match class_id.filter(|_| class.is_some()) {
            Some(id) => md_object::class_xml_order(id),
            None => fields.iter().map(|f| f.id).collect(),
        };
        let mut edt_order: Vec<FieldId> = class
            .and_then(|schema| schema.edt_order)
            .map(|order| order.to_vec())
            .unwrap_or_else(|| {
                fields
                    .iter()
                    .filter(|f| f.edt.is_some())
                    .map(|f| f.id)
                    .collect()
            });
        let mut compatibility_rules = Vec::new();

        // 8.5.4 adds the V4 header property to every class that inherits MdObject.
        if profile >= ProfileId::V8_5_4
            && fields
                .iter()
                .any(|field| field.id == md_object::F_OBJECT_BELONGING)
            && !fields
                .iter()
                .any(|field| field.id == md_object::F_ACTION_ON_CONFIGURATION_OBJECT_MISSING)
        {
            let spec = md_object::ACTION_ON_CONFIGURATION_OBJECT_MISSING_FIELD;
            fields.push(spec);
            insert_at_anchor(
                &mut xml_order,
                &fields,
                spec.id,
                OrderAnchor::After("ExtendedConfigurationObject"),
                true,
            );
        }

        for step in profile.lineage() {
            if step == base.base_profile {
                continue;
            }
            for delta in deltas.iter().filter(|d| d.profile == step) {
                if let Some(rev) = delta.revision_override {
                    revision = rev;
                }
                for added in delta.added_fields {
                    fields.push(added.spec);
                    insert_at_anchor(
                        &mut xml_order,
                        &fields,
                        added.spec.id,
                        added.xml_anchor,
                        true,
                    );
                    if added.spec.edt.is_some() {
                        let anchor = added.edt_anchor.unwrap_or(OrderAnchor::AtEnd);
                        insert_at_anchor(&mut edt_order, &fields, added.spec.id, anchor, false);
                    }
                }
                for overridden in delta.override_fields {
                    if let Some(existing) = fields.iter_mut().find(|f| f.id == overridden.id) {
                        *existing = *overridden;
                    } else {
                        fields.push(*overridden);
                    }
                }
                compatibility_rules.extend_from_slice(delta.compatibility_rules);
            }
        }

        let mut schema = Self {
            kind,
            profile,
            revision,
            fields,
            xml_order,
            edt_order,
            compatibility_rules,
            produced_types: class.map_or(&[], |s| s.produced_types),
            inline_children: class.map_or(&[], |s| s.inline_children),
            child_collection_class: base.child_collection_class,
            child_xml_tag: base.child_xml_tag,
            child_edt_tag: base.child_edt_tag,
            field_indices: HashMap::new(),
            xml_indices: HashMap::new(),
            edt_indices: HashMap::new(),
        };
        schema.rebuild_indices();
        schema
    }

    pub fn field(&self, id: FieldId) -> Option<&FieldSpec> {
        if let Some(&index) = self.field_indices.get(&id)
            && let Some(spec) = self.fields.get(index)
            && spec.id == id
        {
            return Some(spec);
        }
        self.fields.iter().find(|f| f.id == id)
    }

    /// Returns the schema projected to `target`: properties introduced in a
    /// newer schema revision are omitted from the field list and from the
    /// XML/EDT output orders. This is the single downgrade mechanism used by
    /// CF, Designer XML, and EDT writers: older targets simply drop the
    /// newer properties.
    pub fn for_target(&self, target: SchemaRevision) -> ResolvedSchema {
        let mut projected = self.clone();
        projected.fields.retain(|field| field.since <= target);
        projected
            .xml_order
            .retain(|id| projected.fields.iter().any(|field| field.id == *id));
        if projected.xml_order.is_empty() && !projected.fields.is_empty() {
            projected.xml_order = projected.fields.iter().map(|field| field.id).collect();
        }
        projected
            .edt_order
            .retain(|id| projected.fields.iter().any(|field| field.id == *id));
        if projected.edt_order.is_empty() && !projected.fields.is_empty() {
            projected.edt_order = projected
                .fields
                .iter()
                .filter(|field| field.edt.is_some())
                .map(|field| field.id)
                .collect();
        }
        projected.rebuild_indices();
        projected
    }

    pub fn field_by_xml(&self, tag: &str) -> Option<&FieldSpec> {
        if let Some(&index) = self.xml_indices.get(tag)
            && let Some(spec) = self.fields.get(index)
            && spec.xml.tag == tag
            && self.xml_order.contains(&spec.id)
        {
            return Some(spec);
        }
        self.xml_order
            .iter()
            .filter_map(|id| self.field(*id))
            .find(|f| f.xml.tag == tag)
    }

    pub fn field_by_edt(&self, tag: &str) -> Option<&FieldSpec> {
        if let Some(&index) = self.edt_indices.get(tag)
            && let Some(spec) = self.fields.get(index)
            && spec.edt.is_some_and(|e| e.tag == tag)
        {
            return Some(spec);
        }
        self.fields
            .iter()
            .find(|f| f.edt.is_some_and(|e| e.tag == tag))
    }

    /// Looks up a field by its `@MdProperty` GUID from `MdClass.xcore` (case-insensitive).
    pub fn field_by_property_id(&self, guid: &str) -> Option<&FieldSpec> {
        self.fields.iter().find(|field| {
            field
                .property_id
                .is_some_and(|id| id.eq_ignore_ascii_case(guid))
        })
    }

    pub fn xml_fields_in_order(&self) -> Vec<&FieldSpec> {
        self.xml_fields_iter().collect()
    }

    pub fn edt_fields_in_order(&self) -> Vec<&FieldSpec> {
        self.edt_fields_iter().collect()
    }

    /// Borrowed XML-order iterator; avoids the temporary `Vec` in hot codecs.
    pub fn xml_fields_iter(&self) -> impl Iterator<Item = &FieldSpec> {
        self.xml_order.iter().filter_map(|id| self.field(*id))
    }

    /// Borrowed EDT-order iterator; avoids the temporary `Vec` in hot codecs.
    pub fn edt_fields_iter(&self) -> impl Iterator<Item = &FieldSpec> {
        self.edt_order.iter().filter_map(|id| self.field(*id))
    }

    /// Structural self-check: verifies slot arity, uniqueness of IDs/XML/EDT tags,
    /// and that every `SlotAccounting::Field(id)` resolves to a declared field.
    pub fn validate_completeness(&self) -> Result<(), String> {
        if self.revision.slots.len() != self.revision.arity {
            return Err(format!(
                "{:?}@{:?}: revision {} declares arity {} but {} slot entries",
                self.kind,
                self.profile,
                self.revision.revision_tag,
                self.revision.arity,
                self.revision.slots.len()
            ));
        }

        let mut seen_ids = BTreeSet::new();
        let mut seen_properties = BTreeSet::new();
        let mut seen_xml = BTreeSet::new();
        let mut seen_edt = BTreeSet::new();
        for f in &self.fields {
            if !seen_ids.insert(f.id.0) {
                return Err(format!(
                    "{:?}@{:?}: duplicate FieldId {}",
                    self.kind, self.profile, f.id.0
                ));
            }
            // Use the same GUID identity as field_by_property_id.
            if let Some(property) = f.property_id
                && !seen_properties.insert(property.to_ascii_lowercase())
            {
                return Err(format!(
                    "{:?}@{:?}: duplicate property_id {}",
                    self.kind, self.profile, property
                ));
            }
            if !seen_xml.insert(f.xml.tag) {
                return Err(format!(
                    "{:?}@{:?}: duplicate XML tag {}",
                    self.kind, self.profile, f.xml.tag
                ));
            }
            if let Some(edt) = f.edt
                && !seen_edt.insert(edt.tag)
            {
                return Err(format!(
                    "{:?}@{:?}: duplicate EDT tag {}",
                    self.kind, self.profile, edt.tag
                ));
            }
        }

        for (index, slot) in self.revision.slots.iter().enumerate() {
            match slot {
                SlotAccounting::Field(id) => {
                    let Some(spec) = self.field(*id) else {
                        return Err(format!(
                            "{:?}@{:?}: slot {index} references undeclared FieldId {}",
                            self.kind, self.profile, id.0
                        ));
                    };
                    match spec.brace {
                        BraceSlot::RecordField => {}
                        BraceSlot::Tuple(declared_index) if declared_index != index => {
                            return Err(format!(
                                "{:?}@{:?}: slot {index} maps to {} whose BraceSlot is Tuple({declared_index})",
                                self.kind, self.profile, id.0
                            ));
                        }
                        BraceSlot::TuplePair(first, _) if first != index => {
                            return Err(format!(
                                "{:?}@{:?}: slot {index} maps to {} whose BraceSlot primary is {first}",
                                self.kind, self.profile, id.0
                            ));
                        }
                        _ => {}
                    }
                }
                SlotAccounting::FieldPairSecond(id) => {
                    let Some(spec) = self.field(*id) else {
                        return Err(format!(
                            "{:?}@{:?}: pair-second slot {index} references undeclared FieldId {}",
                            self.kind, self.profile, id.0
                        ));
                    };
                    match spec.brace {
                        BraceSlot::RecordField => {}
                        BraceSlot::TuplePair(_, second) if second == index => {}
                        other => {
                            return Err(format!(
                                "{:?}@{:?}: pair-second slot {index} maps to {} whose BraceSlot is {other:?}",
                                self.kind, self.profile, id.0
                            ));
                        }
                    }
                }
                SlotAccounting::TypedHeader(id)
                | SlotAccounting::HandlerModule(id)
                | SlotAccounting::HandlerMethod(id)
                    if self.field(*id).is_none() =>
                {
                    return Err(format!(
                        "{:?}@{:?}: slot {index} references undeclared FieldId {}",
                        self.kind, self.profile, id.0
                    ));
                }
                SlotAccounting::GeneratedTypeId(category)
                | SlotAccounting::GeneratedValueId(category)
                    if !self.produced_types.iter().any(|p| p.category == *category) =>
                {
                    return Err(format!(
                        "{:?}@{:?}: slot {index} references undeclared ProducedTypeSpec category {category}",
                        self.kind, self.profile
                    ));
                }
                SlotAccounting::FieldGroup(group) => {
                    for &id in *group {
                        if self.field(id).is_none() {
                            return Err(format!(
                                "{:?}@{:?}: field-group slot {index} references undeclared FieldId {}",
                                self.kind, self.profile, id.0
                            ));
                        }
                    }
                }
                _ => {}
            }
        }

        Ok(())
    }
}

fn insert_at_anchor(
    order: &mut Vec<FieldId>,
    fields: &[FieldSpec],
    new_id: FieldId,
    anchor: OrderAnchor,
    is_xml: bool,
) {
    let find_pos = |tag: &str| -> Option<usize> {
        order.iter().position(|id| {
            fields.iter().find(|f| f.id == *id).is_some_and(|f| {
                if is_xml {
                    f.xml.tag == tag
                } else {
                    f.edt.is_some_and(|e| e.tag == tag)
                }
            })
        })
    };

    match anchor {
        OrderAnchor::AtEnd => order.push(new_id),
        OrderAnchor::After(tag) => {
            if let Some(pos) = find_pos(tag) {
                order.insert(pos + 1, new_id);
            } else {
                order.push(new_id);
            }
        }
        OrderAnchor::Before(tag) => {
            if let Some(pos) = find_pos(tag) {
                order.insert(pos, new_id);
            } else {
                order.push(new_id);
            }
        }
    }
}

fn class_for_kind(kind: ObjectKind) -> Option<md_object::MdClass> {
    match kind {
        ObjectKind::Configuration => Some(md_object::MdClass::Configuration),
        ObjectKind::Language => Some(md_object::MdClass::Language),
        ObjectKind::Role => Some(md_object::MdClass::Role),
        ObjectKind::Style => Some(md_object::MdClass::Style),
        ObjectKind::CommonModule => Some(md_object::MdClass::CommonModule),
        ObjectKind::CommonPicture => Some(md_object::MdClass::CommonPicture),
        ObjectKind::CommonTemplate => Some(md_object::MdClass::CommonTemplate),
        ObjectKind::StyleItem => Some(md_object::MdClass::StyleItem),
        ObjectKind::PaletteColor => Some(md_object::MdClass::PaletteColor),
        ObjectKind::Queue => Some(md_object::MdClass::Queue),
        ObjectKind::QueueAttribute => Some(md_object::MdClass::QueueAttribute),
        ObjectKind::QueueDimension => Some(md_object::MdClass::QueueDimension),
        ObjectKind::Interface => Some(md_object::MdClass::Interface),
        ObjectKind::CommonCommand => Some(md_object::MdClass::CommonCommand),
        ObjectKind::CommandGroup => Some(md_object::MdClass::CommandGroup),
        ObjectKind::Subsystem => Some(md_object::MdClass::Subsystem),
        ObjectKind::XDTOPackage => Some(md_object::MdClass::XDTOPackage),
        ObjectKind::WebService => Some(md_object::MdClass::WebService),
        ObjectKind::WebServiceOperation => Some(md_object::MdClass::WebServiceOperation),
        ObjectKind::WebServiceParameter => Some(md_object::MdClass::WebServiceParameter),
        ObjectKind::HTTPService => Some(md_object::MdClass::HTTPService),
        ObjectKind::URLTemplate => Some(md_object::MdClass::URLTemplate),
        ObjectKind::HTTPServiceMethod => Some(md_object::MdClass::HTTPServiceMethod),
        ObjectKind::WSReference => Some(md_object::MdClass::WSReference),
        ObjectKind::IntegrationService => Some(md_object::MdClass::IntegrationService),
        ObjectKind::IntegrationServiceChannel => {
            Some(md_object::MdClass::IntegrationServiceChannel)
        }
        ObjectKind::Bot => Some(md_object::MdClass::Bot),
        ObjectKind::WebSocketClient => Some(md_object::MdClass::WebSocketClient),
        ObjectKind::Catalog => Some(md_object::MdClass::Catalog),
        ObjectKind::CatalogAttribute => Some(md_object::MdClass::CatalogAttribute),
        ObjectKind::CatalogTabularSection => Some(md_object::MdClass::CatalogTabularSection),
        ObjectKind::CatalogCommand => Some(md_object::MdClass::CatalogCommand),
        ObjectKind::FormDescriptor => Some(md_object::MdClass::BasicForm),
        ObjectKind::CatalogForm => Some(md_object::MdClass::CatalogForm),
        ObjectKind::Document => Some(md_object::MdClass::Document),
        ObjectKind::DocumentAttribute => Some(md_object::MdClass::DocumentAttribute),
        ObjectKind::DocumentTabularSection => Some(md_object::MdClass::DocumentTabularSection),
        ObjectKind::DocumentCommand => Some(md_object::MdClass::DocumentCommand),
        ObjectKind::DocumentForm => Some(md_object::MdClass::DocumentForm),
        ObjectKind::ExchangePlan => Some(md_object::MdClass::ExchangePlan),
        ObjectKind::ExchangePlanAttribute => Some(md_object::MdClass::ExchangePlanAttribute),
        ObjectKind::ExchangePlanTabularSection => {
            Some(md_object::MdClass::ExchangePlanTabularSection)
        }
        ObjectKind::ExchangePlanCommand => Some(md_object::MdClass::ExchangePlanCommand),
        ObjectKind::ExchangePlanForm => Some(md_object::MdClass::ExchangePlanForm),
        ObjectKind::ChartOfCharacteristicTypes => {
            Some(md_object::MdClass::ChartOfCharacteristicTypes)
        }
        ObjectKind::ChartOfCharacteristicTypesAttribute => {
            Some(md_object::MdClass::ChartOfCharacteristicTypesAttribute)
        }
        ObjectKind::ChartOfCharacteristicTypesTabularSection => {
            Some(md_object::MdClass::ChartOfCharacteristicTypesTabularSection)
        }
        ObjectKind::ChartOfCharacteristicTypesCommand => {
            Some(md_object::MdClass::ChartOfCharacteristicTypesCommand)
        }
        ObjectKind::ChartOfCharacteristicTypesForm => {
            Some(md_object::MdClass::ChartOfCharacteristicTypesForm)
        }
        ObjectKind::ChartOfAccounts => Some(md_object::MdClass::ChartOfAccounts),
        ObjectKind::ChartOfAccountsAttribute => Some(md_object::MdClass::ChartOfAccountsAttribute),
        ObjectKind::ChartOfAccountsTabularSection => {
            Some(md_object::MdClass::ChartOfAccountsTabularSection)
        }
        ObjectKind::AccountingFlag => Some(md_object::MdClass::AccountingFlag),
        ObjectKind::ExtDimensionAccountingFlag => {
            Some(md_object::MdClass::ExtDimensionAccountingFlag)
        }
        ObjectKind::ChartOfAccountsCommand => Some(md_object::MdClass::ChartOfAccountsCommand),
        ObjectKind::ChartOfAccountsForm => Some(md_object::MdClass::ChartOfAccountsForm),
        ObjectKind::ChartOfCalculationTypes => Some(md_object::MdClass::ChartOfCalculationTypes),
        ObjectKind::ChartOfCalculationTypesAttribute => {
            Some(md_object::MdClass::ChartOfCalculationTypesAttribute)
        }
        ObjectKind::ChartOfCalculationTypesTabularSection => {
            Some(md_object::MdClass::ChartOfCalculationTypesTabularSection)
        }
        ObjectKind::ChartOfCalculationTypesCommand => {
            Some(md_object::MdClass::ChartOfCalculationTypesCommand)
        }
        ObjectKind::ChartOfCalculationTypesForm => {
            Some(md_object::MdClass::ChartOfCalculationTypesForm)
        }
        ObjectKind::BusinessProcess => Some(md_object::MdClass::BusinessProcess),
        ObjectKind::BusinessProcessAttribute => Some(md_object::MdClass::BusinessProcessAttribute),
        ObjectKind::BusinessProcessTabularSection => {
            Some(md_object::MdClass::BusinessProcessTabularSection)
        }
        ObjectKind::BusinessProcessCommand => Some(md_object::MdClass::BusinessProcessCommand),
        ObjectKind::BusinessProcessForm => Some(md_object::MdClass::BusinessProcessForm),
        ObjectKind::Task => Some(md_object::MdClass::Task),
        ObjectKind::TaskAttribute => Some(md_object::MdClass::TaskAttribute),
        ObjectKind::TaskTabularSection => Some(md_object::MdClass::TaskTabularSection),
        ObjectKind::AddressingAttribute => Some(md_object::MdClass::AddressingAttribute),
        ObjectKind::TaskCommand => Some(md_object::MdClass::TaskCommand),
        ObjectKind::TaskForm => Some(md_object::MdClass::TaskForm),
        ObjectKind::Enum => Some(md_object::MdClass::Enum),
        ObjectKind::EnumValue => Some(md_object::MdClass::EnumValue),
        ObjectKind::EnumCommand => Some(md_object::MdClass::EnumCommand),
        ObjectKind::EnumForm => Some(md_object::MdClass::EnumForm),
        ObjectKind::DocumentJournal => Some(md_object::MdClass::DocumentJournal),
        ObjectKind::DocumentJournalColumn => Some(md_object::MdClass::DocumentJournalColumn),
        ObjectKind::DocumentJournalCommand => Some(md_object::MdClass::DocumentJournalCommand),
        ObjectKind::DocumentJournalForm => Some(md_object::MdClass::DocumentJournalForm),
        ObjectKind::Report => Some(md_object::MdClass::Report),
        ObjectKind::ReportAttribute => Some(md_object::MdClass::ReportAttribute),
        ObjectKind::ReportTabularSection => Some(md_object::MdClass::ReportTabularSection),
        ObjectKind::ReportTabularSectionAttribute => {
            Some(md_object::MdClass::ReportTabularSectionAttribute)
        }
        ObjectKind::ReportCommand => Some(md_object::MdClass::ReportCommand),
        ObjectKind::ReportForm => Some(md_object::MdClass::ReportForm),
        ObjectKind::ExternalReport => Some(md_object::MdClass::ExternalReport),
        ObjectKind::DataProcessor => Some(md_object::MdClass::DataProcessor),
        ObjectKind::DataProcessorAttribute => Some(md_object::MdClass::DataProcessorAttribute),
        ObjectKind::DataProcessorTabularSection => {
            Some(md_object::MdClass::DataProcessorTabularSection)
        }
        ObjectKind::DataProcessorTabularSectionAttribute => {
            Some(md_object::MdClass::DataProcessorTabularSectionAttribute)
        }
        ObjectKind::DataProcessorCommand => Some(md_object::MdClass::DataProcessorCommand),
        ObjectKind::DataProcessorForm => Some(md_object::MdClass::DataProcessorForm),
        ObjectKind::ExternalDataProcessor => Some(md_object::MdClass::ExternalDataProcessor),
        ObjectKind::InformationRegister => Some(md_object::MdClass::InformationRegister),
        ObjectKind::InformationRegisterResource => {
            Some(md_object::MdClass::InformationRegisterResource)
        }
        ObjectKind::InformationRegisterAttribute => {
            Some(md_object::MdClass::InformationRegisterAttribute)
        }
        ObjectKind::InformationRegisterDimension => {
            Some(md_object::MdClass::InformationRegisterDimension)
        }
        ObjectKind::AccumulationRegister => Some(md_object::MdClass::AccumulationRegister),
        ObjectKind::AccumulationRegisterResource => {
            Some(md_object::MdClass::AccumulationRegisterResource)
        }
        ObjectKind::AccumulationRegisterAttribute => {
            Some(md_object::MdClass::AccumulationRegisterAttribute)
        }
        ObjectKind::AccumulationRegisterDimension => {
            Some(md_object::MdClass::AccumulationRegisterDimension)
        }
        ObjectKind::AccountingRegister => Some(md_object::MdClass::AccountingRegister),
        ObjectKind::AccountingRegisterDimension => {
            Some(md_object::MdClass::AccountingRegisterDimension)
        }
        ObjectKind::AccountingRegisterResource => {
            Some(md_object::MdClass::AccountingRegisterResource)
        }
        ObjectKind::AccountingRegisterAttribute => {
            Some(md_object::MdClass::AccountingRegisterAttribute)
        }
        ObjectKind::CalculationRegister => Some(md_object::MdClass::CalculationRegister),
        ObjectKind::CalculationRegisterResource => {
            Some(md_object::MdClass::CalculationRegisterResource)
        }
        ObjectKind::CalculationRegisterAttribute => {
            Some(md_object::MdClass::CalculationRegisterAttribute)
        }
        ObjectKind::CalculationRegisterDimension => {
            Some(md_object::MdClass::CalculationRegisterDimension)
        }
        ObjectKind::Recalculation => Some(md_object::MdClass::Recalculation),
        ObjectKind::RecalculationDimension => Some(md_object::MdClass::RecalculationDimension),
        ObjectKind::ExternalDataSource => Some(md_object::MdClass::ExternalDataSource),
        ObjectKind::ExternalDataSourceFunction => {
            Some(md_object::MdClass::ExternalDataSourceFunction)
        }
        ObjectKind::ExternalDataSourceTable => Some(md_object::MdClass::ExternalDataSourceTable),
        ObjectKind::ExternalDataSourceField => Some(md_object::MdClass::ExternalDataSourceField),
        ObjectKind::ExternalDataSourceCube => Some(md_object::MdClass::ExternalDataSourceCube),
        ObjectKind::ExternalDataSourceCubeDimension => {
            Some(md_object::MdClass::ExternalDataSourceCubeDimension)
        }
        ObjectKind::ExternalDataSourceCubeResource => {
            Some(md_object::MdClass::ExternalDataSourceCubeResource)
        }
        ObjectKind::ExternalDataSourceCubeDimensionTable => {
            Some(md_object::MdClass::ExternalDataSourceCubeDimensionTable)
        }
        ObjectKind::InformationRegisterForm => Some(md_object::MdClass::InformationRegisterForm),
        ObjectKind::AccumulationRegisterForm => Some(md_object::MdClass::AccumulationRegisterForm),
        ObjectKind::AccountingRegisterForm => Some(md_object::MdClass::AccountingRegisterForm),
        ObjectKind::CalculationRegisterForm => Some(md_object::MdClass::CalculationRegisterForm),
        ObjectKind::ExternalDataSourceTableForm => {
            Some(md_object::MdClass::ExternalDataSourceTableForm)
        }
        ObjectKind::ExternalDataSourceCubeForm => {
            Some(md_object::MdClass::ExternalDataSourceCubeForm)
        }
        ObjectKind::ExternalDataSourceDimensionTableForm => {
            Some(md_object::MdClass::ExternalDataSourceDimensionTableForm)
        }
        ObjectKind::InformationRegisterCommand => {
            Some(md_object::MdClass::InformationRegisterCommand)
        }
        ObjectKind::AccumulationRegisterCommand => {
            Some(md_object::MdClass::AccumulationRegisterCommand)
        }
        ObjectKind::AccountingRegisterCommand => {
            Some(md_object::MdClass::AccountingRegisterCommand)
        }
        ObjectKind::CalculationRegisterCommand => {
            Some(md_object::MdClass::CalculationRegisterCommand)
        }
        ObjectKind::ExternalDataSourceTableCommand => {
            Some(md_object::MdClass::ExternalDataSourceTableCommand)
        }
        ObjectKind::ExternalDataSourceCubeCommand => {
            Some(md_object::MdClass::ExternalDataSourceCubeCommand)
        }
        ObjectKind::ExternalDataSourceDimensionTableCommand => {
            Some(md_object::MdClass::ExternalDataSourceDimensionTableCommand)
        }
        ObjectKind::TabularSectionAttribute => Some(md_object::MdClass::TabularSectionAttribute),
        ObjectKind::Template => Some(md_object::MdClass::Template),
        ObjectKind::Constant => Some(md_object::MdClass::Constant),
        ObjectKind::DefinedType => Some(md_object::MdClass::DefinedType),
        ObjectKind::SessionParameter => Some(md_object::MdClass::SessionParameter),
        ObjectKind::CommonAttribute => Some(md_object::MdClass::CommonAttribute),
        ObjectKind::FunctionalOption => Some(md_object::MdClass::FunctionalOption),
        ObjectKind::FunctionalOptionsParameter => {
            Some(md_object::MdClass::FunctionalOptionsParameter)
        }
        ObjectKind::EventSubscription => Some(md_object::MdClass::EventSubscription),
        ObjectKind::ScheduledJob => Some(md_object::MdClass::ScheduledJob),
        ObjectKind::DocumentNumerator => Some(md_object::MdClass::DocumentNumerator),
        ObjectKind::Sequence => Some(md_object::MdClass::Sequence),
        ObjectKind::SequenceDimension => Some(md_object::MdClass::SequenceDimension),
        ObjectKind::FilterCriterion => Some(md_object::MdClass::FilterCriterion),
        ObjectKind::FilterCriterionCommand => Some(md_object::MdClass::FilterCriterionCommand),
        ObjectKind::SettingsStorage => Some(md_object::MdClass::SettingsStorage),
        _ => None,
    }
}

fn schema_definition(kind: ObjectKind) -> (&'static BaseObjectSchema, &'static [ProfileDelta]) {
    match kind {
        ObjectKind::Configuration => (&configuration::BASE, configuration::DELTAS),
        ObjectKind::Language => (&language::BASE, language::DELTAS),
        ObjectKind::Role => (&role::BASE, role::DELTAS),
        ObjectKind::Style => (&md_object::STYLE_BASE, md_object::STYLE_DELTAS),
        ObjectKind::CommonModule => (&common_module::BASE, common_module::DELTAS),
        ObjectKind::CommonPicture => (&common_picture::BASE, common_picture::DELTAS),
        ObjectKind::CommonTemplate => (&common_template::BASE, common_template::DELTAS),
        ObjectKind::StyleItem => (&style_item::BASE, style_item::DELTAS),
        ObjectKind::PaletteColor => (&palette_color::BASE, palette_color::DELTAS),
        ObjectKind::Queue => (&queue::BASE, queue::DELTAS),
        ObjectKind::QueueAttribute => (&queue::ATTRIBUTE_BASE, queue::ATTRIBUTE_DELTAS),
        ObjectKind::QueueDimension => (&queue::DIMENSION_BASE, queue::DIMENSION_DELTAS),
        ObjectKind::Interface => (&interface::BASE, interface::DELTAS),
        ObjectKind::CommonCommand => (&common_command::BASE, common_command::DELTAS),
        ObjectKind::CommandGroup => (&command_group::BASE, command_group::DELTAS),
        ObjectKind::Subsystem => (&subsystem::BASE, subsystem::DELTAS),
        ObjectKind::XDTOPackage => (&xdto_package::BASE, xdto_package::DELTAS),
        ObjectKind::WebService => (&web_service::BASE, web_service::DELTAS),
        ObjectKind::WebServiceOperation => {
            (&web_service::OPERATION_BASE, web_service::OPERATION_DELTAS)
        }
        ObjectKind::WebServiceParameter => {
            (&web_service::PARAMETER_BASE, web_service::PARAMETER_DELTAS)
        }
        ObjectKind::HTTPService => (&http_service::BASE, http_service::DELTAS),
        ObjectKind::URLTemplate => (
            &http_service::URL_TEMPLATE_BASE,
            http_service::URL_TEMPLATE_DELTAS,
        ),
        ObjectKind::HTTPServiceMethod => (&http_service::METHOD_BASE, http_service::METHOD_DELTAS),
        ObjectKind::WSReference => (&ws_reference::BASE, ws_reference::DELTAS),
        ObjectKind::IntegrationService => (&integration_service::BASE, integration_service::DELTAS),
        ObjectKind::IntegrationServiceChannel => (
            &integration_service::CHANNEL_BASE,
            integration_service::CHANNEL_DELTAS,
        ),
        ObjectKind::Bot => (&bot::BASE, bot::DELTAS),
        ObjectKind::WebSocketClient => (&websocket_client::BASE, websocket_client::DELTAS),
        ObjectKind::Catalog => (&catalog::BASE, catalog::DELTAS),
        ObjectKind::CatalogAttribute => (
            &basic_feature::CATALOG_ATTRIBUTE_BASE,
            basic_feature::EMPTY_DELTAS,
        ),
        ObjectKind::CatalogTabularSection => (
            &basic_tabular_section::CATALOG_TABULAR_SECTION_BASE,
            basic_tabular_section::EMPTY_DELTAS,
        ),
        ObjectKind::CatalogCommand => (
            &common_command::CATALOG_COMMAND_BASE,
            common_command::DELTAS,
        ),
        ObjectKind::FormDescriptor => (&basic_form::FORM_DESCRIPTOR_BASE, basic_form::DELTAS),
        ObjectKind::CatalogForm => (&basic_form::CATALOG_FORM_BASE, basic_form::DELTAS),
        ObjectKind::Document => (&document::BASE, document::DELTAS),
        ObjectKind::DocumentAttribute => (
            &basic_feature::DOCUMENT_ATTRIBUTE_BASE,
            basic_feature::EMPTY_DELTAS,
        ),
        ObjectKind::DocumentTabularSection => (
            &basic_tabular_section::DOCUMENT_TABULAR_SECTION_BASE,
            basic_tabular_section::EMPTY_DELTAS,
        ),
        ObjectKind::DocumentCommand => (
            &common_command::DOCUMENT_COMMAND_BASE,
            common_command::DELTAS,
        ),
        ObjectKind::DocumentForm => (&basic_form::DOCUMENT_FORM_BASE, basic_form::DELTAS),
        ObjectKind::ExchangePlan => (&exchange_plan::BASE, exchange_plan::DELTAS),
        ObjectKind::ExchangePlanAttribute => (
            &basic_feature::EXCHANGE_PLAN_ATTRIBUTE_BASE,
            basic_feature::EMPTY_DELTAS,
        ),
        ObjectKind::ExchangePlanTabularSection => (
            &basic_tabular_section::EXCHANGE_PLAN_TABULAR_SECTION_BASE,
            basic_tabular_section::EMPTY_DELTAS,
        ),
        ObjectKind::ExchangePlanCommand => (
            &common_command::EXCHANGE_PLAN_COMMAND_BASE,
            common_command::DELTAS,
        ),
        ObjectKind::ExchangePlanForm => (&basic_form::EXCHANGE_PLAN_FORM_BASE, basic_form::DELTAS),
        ObjectKind::ChartOfCharacteristicTypes => (
            &chart_of_characteristic_types::BASE,
            chart_of_characteristic_types::DELTAS,
        ),
        ObjectKind::ChartOfCharacteristicTypesAttribute => (
            &basic_feature::CHART_OF_CHARACTERISTIC_TYPES_ATTRIBUTE_BASE,
            basic_feature::EMPTY_DELTAS,
        ),
        ObjectKind::ChartOfCharacteristicTypesTabularSection => (
            &basic_tabular_section::CHART_OF_CHARACTERISTIC_TYPES_TABULAR_SECTION_BASE,
            basic_tabular_section::EMPTY_DELTAS,
        ),
        ObjectKind::ChartOfCharacteristicTypesCommand => (
            &common_command::CHART_OF_CHARACTERISTIC_TYPES_COMMAND_BASE,
            common_command::DELTAS,
        ),
        ObjectKind::ChartOfCharacteristicTypesForm => (
            &basic_form::CHART_OF_CHARACTERISTIC_TYPES_FORM_BASE,
            basic_form::DELTAS,
        ),
        ObjectKind::ChartOfAccounts => (&chart_of_accounts::BASE, chart_of_accounts::DELTAS),
        ObjectKind::ChartOfAccountsAttribute => (
            &basic_feature::CHART_OF_ACCOUNTS_ATTRIBUTE_BASE,
            basic_feature::EMPTY_DELTAS,
        ),
        ObjectKind::ChartOfAccountsTabularSection => (
            &basic_tabular_section::CHART_OF_ACCOUNTS_TABULAR_SECTION_BASE,
            basic_tabular_section::EMPTY_DELTAS,
        ),
        ObjectKind::AccountingFlag => (
            &basic_feature::ACCOUNTING_FLAG_BASE,
            basic_feature::EMPTY_DELTAS,
        ),
        ObjectKind::ExtDimensionAccountingFlag => (
            &basic_feature::EXT_DIMENSION_ACCOUNTING_FLAG_BASE,
            basic_feature::EMPTY_DELTAS,
        ),
        ObjectKind::ChartOfAccountsCommand => (
            &common_command::CHART_OF_ACCOUNTS_COMMAND_BASE,
            common_command::DELTAS,
        ),
        ObjectKind::ChartOfAccountsForm => {
            (&basic_form::CHART_OF_ACCOUNTS_FORM_BASE, basic_form::DELTAS)
        }
        ObjectKind::ChartOfCalculationTypes => (
            &chart_of_calculation_types::BASE,
            chart_of_calculation_types::DELTAS,
        ),
        ObjectKind::ChartOfCalculationTypesAttribute => (
            &basic_feature::CHART_OF_CALCULATION_TYPES_ATTRIBUTE_BASE,
            basic_feature::EMPTY_DELTAS,
        ),
        ObjectKind::ChartOfCalculationTypesTabularSection => (
            &basic_tabular_section::CHART_OF_CALCULATION_TYPES_TABULAR_SECTION_BASE,
            basic_tabular_section::EMPTY_DELTAS,
        ),
        ObjectKind::ChartOfCalculationTypesCommand => (
            &common_command::CHART_OF_CALCULATION_TYPES_COMMAND_BASE,
            common_command::DELTAS,
        ),
        ObjectKind::ChartOfCalculationTypesForm => (
            &basic_form::CHART_OF_CALCULATION_TYPES_FORM_BASE,
            basic_form::DELTAS,
        ),
        ObjectKind::BusinessProcess => (&business_process::BASE, business_process::DELTAS),
        ObjectKind::BusinessProcessAttribute => (
            &basic_feature::BUSINESS_PROCESS_ATTRIBUTE_BASE,
            basic_feature::EMPTY_DELTAS,
        ),
        ObjectKind::BusinessProcessTabularSection => (
            &basic_tabular_section::BUSINESS_PROCESS_TABULAR_SECTION_BASE,
            basic_tabular_section::EMPTY_DELTAS,
        ),
        ObjectKind::BusinessProcessCommand => (
            &common_command::BUSINESS_PROCESS_COMMAND_BASE,
            common_command::DELTAS,
        ),
        ObjectKind::BusinessProcessForm => {
            (&basic_form::BUSINESS_PROCESS_FORM_BASE, basic_form::DELTAS)
        }
        ObjectKind::Task => (&task::BASE, task::DELTAS),
        ObjectKind::TaskAttribute => (
            &basic_feature::TASK_ATTRIBUTE_BASE,
            basic_feature::EMPTY_DELTAS,
        ),
        ObjectKind::TaskTabularSection => (
            &basic_tabular_section::TASK_TABULAR_SECTION_BASE,
            basic_tabular_section::EMPTY_DELTAS,
        ),
        ObjectKind::AddressingAttribute => (
            &basic_feature::ADDRESSING_ATTRIBUTE_BASE,
            basic_feature::EMPTY_DELTAS,
        ),
        ObjectKind::TaskCommand => (&common_command::TASK_COMMAND_BASE, common_command::DELTAS),
        ObjectKind::TaskForm => (&basic_form::TASK_FORM_BASE, basic_form::DELTAS),
        ObjectKind::Enum => (&enum_object::BASE, enum_object::DELTAS),
        ObjectKind::EnumValue => (
            &enum_object::ENUM_VALUE_BASE,
            enum_object::ENUM_VALUE_DELTAS,
        ),
        ObjectKind::EnumCommand => (&common_command::ENUM_COMMAND_BASE, common_command::DELTAS),
        ObjectKind::EnumForm => (&basic_form::ENUM_FORM_BASE, basic_form::DELTAS),
        ObjectKind::DocumentJournal => (&document_journal::BASE, document_journal::DELTAS),
        ObjectKind::DocumentJournalColumn => {
            (&document_journal::COLUMN_BASE, document_journal::DELTAS)
        }
        ObjectKind::DocumentJournalCommand => (
            &common_command::DOCUMENT_JOURNAL_COMMAND_BASE,
            common_command::DELTAS,
        ),
        ObjectKind::DocumentJournalForm => {
            (&basic_form::DOCUMENT_JOURNAL_FORM_BASE, basic_form::DELTAS)
        }
        ObjectKind::Report => (&report::BASE, report::DELTAS),
        ObjectKind::ReportAttribute => (
            &basic_feature::REPORT_ATTRIBUTE_BASE,
            basic_feature::EMPTY_DELTAS,
        ),
        ObjectKind::ReportTabularSection => (
            &basic_tabular_section::REPORT_TABULAR_SECTION_BASE,
            basic_tabular_section::EMPTY_DELTAS,
        ),
        ObjectKind::ReportTabularSectionAttribute => (
            &basic_feature::REPORT_TABULAR_SECTION_ATTRIBUTE_BASE,
            basic_feature::EMPTY_DELTAS,
        ),
        ObjectKind::ReportCommand => (&common_command::REPORT_COMMAND_BASE, common_command::DELTAS),
        ObjectKind::ReportForm => (&basic_form::REPORT_FORM_BASE, basic_form::DELTAS),
        ObjectKind::ExternalReport => (&report::EXTERNAL_BASE, report::EXTERNAL_DELTAS),
        ObjectKind::DataProcessor => (&data_processor::BASE, data_processor::DELTAS),
        ObjectKind::DataProcessorAttribute => (
            &basic_feature::DATA_PROCESSOR_ATTRIBUTE_BASE,
            basic_feature::EMPTY_DELTAS,
        ),
        ObjectKind::DataProcessorTabularSection => (
            &basic_tabular_section::DATA_PROCESSOR_TABULAR_SECTION_BASE,
            basic_tabular_section::EMPTY_DELTAS,
        ),
        ObjectKind::DataProcessorTabularSectionAttribute => (
            &basic_feature::DATA_PROCESSOR_TABULAR_SECTION_ATTRIBUTE_BASE,
            basic_feature::EMPTY_DELTAS,
        ),
        ObjectKind::DataProcessorCommand => (
            &common_command::DATA_PROCESSOR_COMMAND_BASE,
            common_command::DELTAS,
        ),
        ObjectKind::DataProcessorForm => {
            (&basic_form::DATA_PROCESSOR_FORM_BASE, basic_form::DELTAS)
        }
        ObjectKind::ExternalDataProcessor => {
            (&data_processor::EXTERNAL_BASE, data_processor::DELTAS)
        }
        ObjectKind::InformationRegister => {
            (&information_register::BASE, information_register::DELTAS)
        }
        ObjectKind::InformationRegisterResource => (
            &information_register::RESOURCE_BASE,
            information_register::DELTAS,
        ),
        ObjectKind::InformationRegisterAttribute => (
            &information_register::ATTRIBUTE_BASE,
            information_register::DELTAS,
        ),
        ObjectKind::InformationRegisterDimension => (
            &information_register::DIMENSION_BASE,
            information_register::DELTAS,
        ),
        ObjectKind::AccumulationRegister => {
            (&accumulation_register::BASE, accumulation_register::DELTAS)
        }
        ObjectKind::AccumulationRegisterResource => (
            &accumulation_register::RESOURCE_BASE,
            accumulation_register::DELTAS,
        ),
        ObjectKind::AccumulationRegisterAttribute => (
            &accumulation_register::ATTRIBUTE_BASE,
            accumulation_register::DELTAS,
        ),
        ObjectKind::AccumulationRegisterDimension => (
            &accumulation_register::DIMENSION_BASE,
            accumulation_register::DELTAS,
        ),
        ObjectKind::AccountingRegister => (&accounting_register::BASE, accounting_register::DELTAS),
        ObjectKind::AccountingRegisterDimension => (
            &accounting_register::DIMENSION_BASE,
            accounting_register::DELTAS,
        ),
        ObjectKind::AccountingRegisterResource => (
            &accounting_register::RESOURCE_BASE,
            accounting_register::DELTAS,
        ),
        ObjectKind::AccountingRegisterAttribute => (
            &accounting_register::ATTRIBUTE_BASE,
            accounting_register::DELTAS,
        ),
        ObjectKind::CalculationRegister => {
            (&calculation_register::BASE, calculation_register::DELTAS)
        }
        ObjectKind::CalculationRegisterResource => (
            &calculation_register::RESOURCE_BASE,
            calculation_register::DELTAS,
        ),
        ObjectKind::CalculationRegisterAttribute => (
            &calculation_register::ATTRIBUTE_BASE,
            calculation_register::DELTAS,
        ),
        ObjectKind::CalculationRegisterDimension => (
            &calculation_register::DIMENSION_BASE,
            calculation_register::DELTAS,
        ),
        ObjectKind::Recalculation => (
            &calculation_register::RECALCULATION_BASE,
            calculation_register::DELTAS,
        ),
        ObjectKind::RecalculationDimension => (
            &calculation_register::RECALCULATION_DIMENSION_BASE,
            calculation_register::DELTAS,
        ),
        ObjectKind::ExternalDataSource => {
            (&external_data_source::BASE, external_data_source::DELTAS)
        }
        ObjectKind::ExternalDataSourceFunction => (
            &external_data_source::FUNCTION_BASE,
            external_data_source::DELTAS,
        ),
        ObjectKind::ExternalDataSourceTable => (
            &external_data_source::TABLE_BASE,
            external_data_source::DELTAS,
        ),
        ObjectKind::ExternalDataSourceField => (
            &external_data_source::FIELD_BASE,
            external_data_source::DELTAS,
        ),
        ObjectKind::ExternalDataSourceCube => (
            &external_data_source::CUBE_BASE,
            external_data_source::DELTAS,
        ),
        ObjectKind::ExternalDataSourceCubeDimension => (
            &external_data_source::CUBE_DIMENSION_BASE,
            external_data_source::DELTAS,
        ),
        ObjectKind::ExternalDataSourceCubeResource => (
            &external_data_source::CUBE_RESOURCE_BASE,
            external_data_source::DELTAS,
        ),
        ObjectKind::ExternalDataSourceCubeDimensionTable => (
            &external_data_source::DIMENSION_TABLE_BASE,
            external_data_source::DELTAS,
        ),
        ObjectKind::InformationRegisterForm => (
            &basic_form::INFORMATION_REGISTER_FORM_BASE,
            basic_form::DELTAS,
        ),
        ObjectKind::AccumulationRegisterForm => (
            &basic_form::ACCUMULATION_REGISTER_FORM_BASE,
            basic_form::DELTAS,
        ),
        ObjectKind::AccountingRegisterForm => (
            &basic_form::ACCOUNTING_REGISTER_FORM_BASE,
            basic_form::DELTAS,
        ),
        ObjectKind::CalculationRegisterForm => (
            &basic_form::CALCULATION_REGISTER_FORM_BASE,
            basic_form::DELTAS,
        ),
        ObjectKind::ExternalDataSourceTableForm => (
            &basic_form::EXTERNAL_DATA_SOURCE_TABLE_FORM_BASE,
            basic_form::DELTAS,
        ),
        ObjectKind::ExternalDataSourceCubeForm => (
            &basic_form::EXTERNAL_DATA_SOURCE_CUBE_FORM_BASE,
            basic_form::DELTAS,
        ),
        ObjectKind::ExternalDataSourceDimensionTableForm => (
            &basic_form::EXTERNAL_DATA_SOURCE_DIMENSION_TABLE_FORM_BASE,
            basic_form::DELTAS,
        ),
        ObjectKind::InformationRegisterCommand => (
            &common_command::INFORMATION_REGISTER_COMMAND_BASE,
            common_command::DELTAS,
        ),
        ObjectKind::AccumulationRegisterCommand => (
            &common_command::ACCUMULATION_REGISTER_COMMAND_BASE,
            common_command::DELTAS,
        ),
        ObjectKind::AccountingRegisterCommand => (
            &common_command::ACCOUNTING_REGISTER_COMMAND_BASE,
            common_command::DELTAS,
        ),
        ObjectKind::CalculationRegisterCommand => (
            &common_command::CALCULATION_REGISTER_COMMAND_BASE,
            common_command::DELTAS,
        ),
        ObjectKind::ExternalDataSourceTableCommand => (
            &common_command::EXTERNAL_DATA_SOURCE_TABLE_COMMAND_BASE,
            common_command::DELTAS,
        ),
        ObjectKind::ExternalDataSourceCubeCommand => (
            &common_command::EXTERNAL_DATA_SOURCE_CUBE_COMMAND_BASE,
            common_command::DELTAS,
        ),
        ObjectKind::ExternalDataSourceDimensionTableCommand => (
            &common_command::EXTERNAL_DATA_SOURCE_DIMENSION_TABLE_COMMAND_BASE,
            common_command::DELTAS,
        ),
        ObjectKind::TabularSectionAttribute => (
            &basic_feature::TABULAR_SECTION_ATTRIBUTE_BASE,
            basic_feature::EMPTY_DELTAS,
        ),
        ObjectKind::Template => (&basic_template::BASE, basic_template::DELTAS),
        ObjectKind::Constant => (&constant::BASE, constant::DELTAS),
        ObjectKind::DefinedType => (&defined_type::BASE, defined_type::DELTAS),
        ObjectKind::SessionParameter => (&session_parameter::BASE, session_parameter::DELTAS),
        ObjectKind::CommonAttribute => (&common_attribute::BASE, common_attribute::DELTAS),
        ObjectKind::FunctionalOption => (&functional_option::BASE, functional_option::DELTAS),
        ObjectKind::FunctionalOptionsParameter => (
            &functional_options_parameter::BASE,
            functional_options_parameter::DELTAS,
        ),
        ObjectKind::EventSubscription => (&event_subscription::BASE, event_subscription::DELTAS),
        ObjectKind::ScheduledJob => (&scheduled_job::BASE, scheduled_job::DELTAS),
        ObjectKind::DocumentNumerator => (&document_numerator::BASE, document_numerator::DELTAS),
        ObjectKind::Sequence => (&sequence::BASE, sequence::DELTAS),
        ObjectKind::SequenceDimension => (&sequence::DIMENSION_BASE, sequence::DIMENSION_DELTAS),
        ObjectKind::FilterCriterion => (&filter_criterion::BASE, filter_criterion::DELTAS),
        ObjectKind::FilterCriterionCommand => (
            &common_command::FILTER_CRITERION_COMMAND_BASE,
            common_command::DELTAS,
        ),
        ObjectKind::SettingsStorage => (&settings_storage::BASE, settings_storage::DELTAS),
        ObjectKind::Form => (&form::FORM_BASE, form::FORM_DELTAS),
        ObjectKind::FormTable => (&form::TABLE_BASE, form::TABLE_DELTAS),
        ObjectKind::FormInputField => (&form::INPUT_FIELD_BASE, form::INPUT_FIELD_DELTAS),
        ObjectKind::FormButton => (&form::BUTTON_BASE, form::BUTTON_DELTAS),
        ObjectKind::FormPage => (&form::PAGE_BASE, form::PAGE_DELTAS),
        ObjectKind::FormUsualGroup => (&form::USUAL_GROUP_BASE, form::USUAL_GROUP_DELTAS),
        ObjectKind::FormPictureDecoration => (
            &form::PICTURE_DECORATION_BASE,
            form::PICTURE_DECORATION_DELTAS,
        ),
        ObjectKind::FormField => (&form::FIELD_BASE, form::FIELD_DELTAS),
        ObjectKind::FormCheckBoxField => {
            (&form::CHECK_BOX_FIELD_BASE, form::CHECK_BOX_FIELD_DELTAS)
        }
        ObjectKind::FormPictureField => (&form::PICTURE_FIELD_BASE, form::PICTURE_FIELD_DELTAS),
    }
}

/// Shared design-time metadata reference class UUID (`{"#", <id>, {1, <uuid>}}`).
pub const DESIGN_TIME_REFERENCE_CLASS_ID: &str = "157fa490-4ce9-11d4-9415-008048da11f9";

/// Shared picture class UUID in `c4629235.si`.
pub const HELP_PICTURE_CLASS_ID: &str = "e6f51714-91cb-4dce-94fe-90ae3e3e1ad1";

/// Nested subsystem child collection UUID.
pub const SUBSYSTEM_CHILD_COLLECTION_ID: &str = "37f2fa9a-b276-11d4-9435-004095e12fc7";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_object_and_profile_passes_completeness_invariant() {
        for &kind in ObjectKind::ALL {
            for &profile in ProfileId::ALL {
                let schema = ResolvedSchema::resolve(kind, profile);
                schema.validate_completeness().unwrap_or_else(|err| {
                    panic!("schema completeness failed for {kind:?}@{profile:?}: {err}")
                });
            }
        }
    }

    #[test]
    fn every_attribute_wrapper_revision_resolves_for_each_consumer() {
        for &kind in ObjectKind::ALL {
            let Some(revisions) = basic_feature::attribute_wrapper_revisions(kind) else {
                continue;
            };
            for &profile in ProfileId::ALL {
                let mut schema = ResolvedSchema::resolve(kind, profile);
                for &revision in revisions {
                    schema.revision = revision;
                    schema.validate_completeness().unwrap_or_else(|err| {
                        panic!("attribute wrapper {}: {err}", revision.revision_tag)
                    });
                }
            }
        }
    }

    #[test]
    fn completeness_rejects_distinct_fields_with_the_same_property_id() {
        let name_id = md_object::NAME_FIELD.property_id.unwrap();
        for property in [name_id, "CF4ABEA2-37B2-11D4-940F-008048DA11F9"] {
            let mut schema = ResolvedSchema::resolve(ObjectKind::Style, ProfileId::V8_3_27);
            assert_eq!(
                schema.field_by_property_id(property).unwrap().id,
                md_object::F_NAME
            );
            let synonym = schema
                .fields
                .iter_mut()
                .find(|field| field.id == md_object::F_SYNONYM)
                .unwrap();
            synonym.property_id = Some(property);
            let error = schema.validate_completeness().unwrap_err();
            assert!(error.contains(&format!("duplicate property_id {property}")));
        }
    }

    #[test]
    fn profile_lineage_is_strict_and_ordered() {
        assert_eq!(ProfileId::V8_3_27.lineage(), vec![ProfileId::V8_3_27]);
        assert_eq!(
            ProfileId::V8_5_1.lineage(),
            vec![ProfileId::V8_3_27, ProfileId::V8_5_1]
        );
        assert_eq!(
            ProfileId::V8_5_4.lineage(),
            vec![ProfileId::V8_3_27, ProfileId::V8_5_1, ProfileId::V8_5_4]
        );
    }

    #[test]
    fn v851_form_and_table_deltas_place_fields_at_exact_xml_anchors() {
        let form_220 = ResolvedSchema::resolve(ObjectKind::Form, ProfileId::V8_3_27);
        assert!(form_220.field_by_xml("ChildItemsTitleLocation").is_none());

        let form_221 = ResolvedSchema::resolve(ObjectKind::Form, ProfileId::V8_5_1);
        let tags: Vec<&str> = form_221
            .xml_fields_in_order()
            .into_iter()
            .map(|f| f.xml.tag)
            .collect();
        let loc = tags
            .iter()
            .position(|&t| t == "ChildItemsTitleLocation")
            .unwrap();
        let fill = tags.iter().position(|&t| t == "AutoFillCheck").unwrap();
        assert!(
            loc < fill,
            "ChildItemsTitleLocation must precede AutoFillCheck: {tags:?}"
        );

        let table_221 = ResolvedSchema::resolve(ObjectKind::FormTable, ProfileId::V8_5_1);
        let ttags: Vec<&str> = table_221
            .xml_fields_in_order()
            .into_iter()
            .map(|f| f.xml.tag)
            .collect();
        let auto_mark = ttags
            .iter()
            .position(|&t| t == "AutoMarkIncomplete")
            .unwrap();
        let mark_req = ttags
            .iter()
            .position(|&t| t == "MarkRequiredComplete")
            .unwrap();
        let search = ttags.iter().position(|&t| t == "SearchOnInput").unwrap();
        assert_eq!(mark_req, auto_mark + 1);
        assert!(mark_req < search);
    }

    #[test]
    fn cached_schemas_share_storage_and_index_fields() {
        let a = ResolvedSchema::resolve_cached(ObjectKind::CommandGroup, ProfileId::V8_3_27);
        let b = ResolvedSchema::resolve_cached(ObjectKind::CommandGroup, ProfileId::V8_3_27);
        assert!(std::ptr::eq(a, b));
        assert_eq!(
            a.field(command_group::F_CATEGORY).unwrap().xml.tag,
            "Category"
        );
        assert_eq!(
            a.field_by_xml("Category").unwrap().id,
            command_group::F_CATEGORY
        );
        assert_eq!(
            a.field_by_edt("category").unwrap().id,
            command_group::F_CATEGORY
        );

        let v3 = ResolvedSchema::resolve_for_target_cached(
            ObjectKind::CommandGroup,
            ProfileId::V8_3_27,
            SchemaRevision::V3,
        );
        let v3_again = ResolvedSchema::resolve_for_target_cached(
            ObjectKind::CommandGroup,
            ProfileId::V8_3_27,
            SchemaRevision::V3,
        );
        assert!(std::ptr::eq(v3, v3_again));
        assert!(v3.field(command_group::F_CATEGORY).is_some());
        assert!(
            v3.xml_fields_iter()
                .any(|field| field.id == command_group::F_CATEGORY)
        );
    }

    #[test]
    fn basic_db_object_hierarchy_and_property_ids_are_inherited() {
        for (kind, base_fields) in [
            (ObjectKind::Catalog, catalog::BASE.fields),
            (ObjectKind::Document, document::BASE.fields),
            (
                ObjectKind::CatalogAttribute,
                basic_feature::CATALOG_ATTRIBUTE_BASE.fields,
            ),
            (
                ObjectKind::DocumentAttribute,
                basic_feature::DOCUMENT_ATTRIBUTE_BASE.fields,
            ),
            (
                ObjectKind::TabularSectionAttribute,
                basic_feature::TABULAR_SECTION_ATTRIBUTE_BASE.fields,
            ),
            (
                ObjectKind::CatalogTabularSection,
                basic_tabular_section::CATALOG_TABULAR_SECTION_BASE.fields,
            ),
            (
                ObjectKind::DocumentTabularSection,
                basic_tabular_section::DOCUMENT_TABULAR_SECTION_BASE.fields,
            ),
            (
                ObjectKind::CatalogCommand,
                common_command::CATALOG_COMMAND_BASE.fields,
            ),
            (
                ObjectKind::DocumentCommand,
                common_command::DOCUMENT_COMMAND_BASE.fields,
            ),
            (
                ObjectKind::CatalogForm,
                basic_form::CATALOG_FORM_BASE.fields,
            ),
            (
                ObjectKind::DocumentForm,
                basic_form::DOCUMENT_FORM_BASE.fields,
            ),
            (ObjectKind::Template, basic_template::BASE.fields),
        ] {
            assert!(
                base_fields.is_empty(),
                "{kind:?} must inherit fields via ClassSchema::parents with BASE.fields = &[]"
            );
            let schema = ResolvedSchema::resolve(kind, ProfileId::V8_3_27);
            assert!(schema.field(md_object::F_NAME).is_some());
            assert!(
                schema.fields.iter().all(|f| f.property_id.is_some()),
                "{kind:?} has a field without @MdProperty property_id"
            );
        }

        let catalog = ResolvedSchema::resolve(ObjectKind::Catalog, ProfileId::V8_3_27);
        assert_eq!(
            catalog
                .field_by_property_id("b69601f1-4cf6-11d4-9415-008048da11f9")
                .unwrap()
                .id,
            catalog::F_CHECK_UNIQUE
        );
        assert_eq!(
            catalog
                .field_by_property_id("9288a8ed-b259-46d0-a8e3-70d87956ff2d")
                .unwrap()
                .id,
            basic_db_object::F_DATA_HISTORY
        );

        let document = ResolvedSchema::resolve(ObjectKind::Document, ProfileId::V8_3_27);
        assert_eq!(
            document
                .field_by_property_id("8336a121-59b3-427d-8e49-1c813662a550")
                .unwrap()
                .id,
            document::F_CHECK_UNIQUE
        );
        assert_eq!(
            document
                .field_by_property_id("05720713-cc30-4c4e-a417-87b1676d8d85")
                .unwrap()
                .id,
            document::F_AUTONUMBERING
        );

        let cat_cmd = ResolvedSchema::resolve(ObjectKind::CatalogCommand, ProfileId::V8_3_27);
        assert!(cat_cmd.field(common_command::F_GROUP).is_some());
        assert!(
            cat_cmd
                .field(common_command::F_INCLUDE_HELP_IN_CONTENTS)
                .is_none()
        );
    }

    #[test]
    fn configuration_uses_md_object_and_edt_properties_on_all_root_revisions() {
        for (profile, tag, arity) in [
            (ProfileId::V8_3_27, "68", 61),
            (ProfileId::V8_5_1, "76", 77),
            (ProfileId::V8_5_4, "79", 81),
        ] {
            let root = ResolvedSchema::resolve_cached(ObjectKind::Configuration, profile);
            assert_eq!(root.revision.revision_tag, tag);
            assert_eq!(root.revision.arity, arity);
            assert_eq!(root.revision.slots[1], SlotAccounting::WrappedHeader);
            assert_eq!(root.field_by_xml("Name").unwrap().id, md_object::F_NAME);
            for (guid, tag) in [
                ("cf4abea3-37b2-11d4-940f-008048da11f9", "Synonym"),
                ("cf4abea4-37b2-11d4-940f-008048da11f9", "Comment"),
                (
                    "67363886-e95e-403b-9127-82cf64183fab",
                    "ConfigurationExtensionPurpose",
                ),
                ("52547ac3-1dff-4930-88b8-7419997945ba", "NamePrefix"),
                ("6a447e3f-d9d7-4c97-a239-87e3fe6d8055", "DefaultRoles"),
                ("b8c86b25-2e11-4be1-9cd3-9a9cd6ae0f7a", "Version"),
                (
                    "a91a4a6e-0268-4ee2-b48c-9986c8c1dbd9",
                    "DetailedInformation",
                ),
                ("12fce844-eac7-4413-8235-19256a766f21", "BriefInformation"),
            ] {
                let field = root.field_by_property_id(guid).unwrap();
                assert_eq!(field.xml.tag, tag);
                if !matches!(tag, "Synonym" | "Comment") {
                    assert_eq!(field.brace, BraceSlot::RecordField);
                }
            }
        }
    }

    #[test]
    fn v854_delta_inherits_v851_and_adds_version8_1_compatibility_refusal() {
        let cfg_222 = ResolvedSchema::resolve(ObjectKind::Configuration, ProfileId::V8_5_4);
        assert_eq!(cfg_222.profile.xml_version(), "2.22");
        assert!(cfg_222.field_by_xml("Caption").is_some());
        assert!(cfg_222.field_by_xml("DataLockControlMode").is_some());
        assert!(cfg_222.compatibility_rules.iter().any(|rule| matches!(
            rule,
            CompatibilityRule::ForbidFieldValue {
                field,
                forbidden_value: "Version8_1",
                ..
            } if *field == configuration::F_COMPATIBILITY_MODE
        )));
    }
}
