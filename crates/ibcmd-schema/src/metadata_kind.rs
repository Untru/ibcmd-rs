//! Kind names the dump pipeline routes on by name.
//!
//! The guarded physical-adapter slice must not repeat a family name in a
//! routing decision, so the facts live here: a caller compares against a
//! schema predicate instead of spelling the literal again.

/// Directory for separately stored object bodies.
pub const BODY_DIRECTORY: &str = "Ext";
/// XML body of a managed form under the object body directory.
pub const MANAGED_FORM_BODY: &str = "Form.xml";

/// Is this file a metadata object's own XML (not a body under `Ext`)?
pub fn is_descriptor_xml(relative: &str) -> bool {
    let lower = relative.replace('\\', "/").to_ascii_lowercase();
    lower.ends_with(".xml")
        && !lower.contains("/ext/")
        && !lower.starts_with("ext/")
        && lower != "configdumpinfo.xml"
}

/// The configuration's own common-template family (`CommonTemplates/`).
pub const COMMON_TEMPLATE_KIND: &str = "CommonTemplate";
pub const TEMPLATE_KIND: &str = "Template";
pub const FORM_KIND: &str = "Form";
pub const COMMON_COMMAND_KIND: &str = "CommonCommand";
pub const COMMAND_GROUP_KIND: &str = "CommandGroup";
pub const COMMAND_KIND: &str = "Command";
pub const CATALOG_KIND: &str = "Catalog";
pub const DOCUMENT_KIND: &str = "Document";
pub const ROLE_KIND: &str = "Role";
pub const REPORT_KIND: &str = "Report";
pub const DATA_PROCESSOR_KIND: &str = "DataProcessor";
pub const TASK_KIND: &str = "Task";
pub const BUSINESS_PROCESS_KIND: &str = "BusinessProcess";
pub const CHART_OF_CALCULATION_TYPES_KIND: &str = "ChartOfCalculationTypes";
pub const CHART_OF_ACCOUNTS_KIND: &str = "ChartOfAccounts";
/// Owner collections and LineNumber marker in the EDS matrix chart of accounts.
pub const CHART_OF_ACCOUNTS_COMMANDS: &str = "0df30176-6865-4787-9fc8-609eb144174f";
pub const CHART_OF_ACCOUNTS_FORMS: &str = "5372e285-03db-4f8c-8565-fe56f1aea40e";
pub const CHART_OF_ACCOUNTS_ATTRIBUTES: &str = "6e65cbf5-daa8-4d8d-bef8-59723f4e5777";
pub const CHART_OF_ACCOUNTS_FLAGS: &str = "78bd1243-c4df-46c3-8138-e147465cb9a4";
pub const CHART_OF_ACCOUNTS_EXT_DIMENSION_FLAGS: &str = "c70ca527-5042-4cad-a315-dcb4007e32a3";
/// XML order differs from physical collection order.
pub const CHART_OF_ACCOUNTS_CHILDREN: &[&str] = &[
    "Attribute",
    TABULAR_SECTION_KIND,
    "AccountingFlag",
    "ExtDimensionAccountingFlag",
    "Form",
    "Template",
    "Command",
];
pub const CHART_OF_ACCOUNTS_SECTIONS: &str = "4c7fec95-d1bd-4508-8a01-f1db090d9af8";
pub const CHART_OF_ACCOUNTS_LINE_NUMBER: i64 = -16;
pub const CHART_OF_CHARACTERISTIC_TYPES_KIND: &str = "ChartOfCharacteristicTypes";
pub const DOCUMENT_JOURNAL_KIND: &str = "DocumentJournal";
pub const ENUM_KIND: &str = "Enum";
pub const SCHEDULED_JOB_KIND: &str = "ScheduledJob";
pub const FILTER_CRITERION_KIND: &str = "FilterCriterion";
pub const RECALCULATION_KIND: &str = "Recalculation";
pub const RECALCULATION_ROOT_TAG: &str = "1";
pub const RECALCULATION_OWNER_TAG: &str = "4";
pub const RECALCULATION_MSSQL_OWNER_TAIL: &str = "1";
/// The child collection marker in a native Recalculation descriptor.
pub const RECALCULATION_DIMENSIONS: &str = "3c456b74-4ea5-4b22-a957-e9fad9133b54";
pub const HTTP_SERVICE_KIND: &str = "HTTPService";
pub const WEB_SERVICE_KIND: &str = "WebService";
pub const WS_REFERENCE_KIND: &str = "WSReference";
pub const BOT_KIND: &str = "Bot";
pub const INTEGRATION_SERVICE_KIND: &str = "IntegrationService";
pub const ACCOUNTING_REGISTER_KIND: &str = "AccountingRegister";
pub const CALCULATION_REGISTER_KIND: &str = "CalculationRegister";
pub const CONFIGURATION_KIND: &str = "Configuration";
pub const SEQUENCE_KIND: &str = "Sequence";
pub const CONSTANT_KIND: &str = "Constant";
pub const TEMPLATE_BODY_SUFFIX: &str = "0";
pub const COMMON_PICTURE_KIND: &str = "CommonPicture";
pub const ENUM_VALUE_KIND: &str = "EnumValue";
pub const LANGUAGE_KIND: &str = "Language";
pub const COMMON_MODULE_KIND: &str = "CommonModule";
pub const DEFINED_TYPE_KIND: &str = "DefinedType";
pub const CONSTANT_CLASS: &str = "0195e80c-b157-11d4-9435-004095e12fc7";
pub const FUNCTIONAL_OPTION_KIND: &str = "FunctionalOption";
pub const EVENT_SUBSCRIPTION_KIND: &str = "EventSubscription";
pub const FUNCTIONAL_OPTIONS_PARAMETER_KIND: &str = "FunctionalOptionsParameter";
pub const SESSION_PARAMETER_KIND: &str = "SessionParameter";
pub const STYLE_ITEM_KIND: &str = "StyleItem";
pub const STYLE_KIND: &str = "Style";
pub const PALETTE_COLOR_KIND: &str = "PaletteColor";
pub const QUEUE_KIND: &str = "Queue";
pub const INTERFACE_KIND: &str = crate::interface::InterfaceLayout::KIND;
pub const XDTO_PACKAGE_KIND: &str = "XDTOPackage";
pub const DOCUMENT_NUMERATOR_KIND: &str = "DocumentNumerator";
pub const COMMON_FORM_KIND: &str = "CommonForm";
pub const SUBSYSTEM_KIND: &str = crate::subsystem_service_cache::SUBSYSTEM_KIND;
pub const COMMON_FORM_TYPE_PROPERTY_ID: &str = "15";
pub const DEFAULT_FORM_PROPERTY_ID: &str = "4";
pub const AUXILIARY_FORM_PROPERTY_ID: &str = "11";
pub const MAIN_DCS_PROPERTY_ID: &str = "9";
pub const HELP_LINK_PROPERTY_ID: &str = "0";
pub const HELP_BODY_SUFFIX_FORM: &str = "1";
pub const HELP_BODY_SUFFIX_SUBSYSTEM: &str = "0";
pub const SYNONYMS_EXTENDED_PRESENTATION_SECTION: usize = 0;
pub const SYNONYMS_EXPLANATION_SECTION: usize = 7;
pub const TYPE_REF_CLASS: &str = "fc01b5df-97fe-449b-83d4-218a090e681e";
pub const DATA_PROCESSOR_CLASS: &str = "bf845118-327b-4682-b5c6-285d2a0eb296";
pub const REPORT_CLASS: &str = "631b75a0-29e2-11d6-a3c7-0050bae0a776";
pub const WS_REFERENCE_CLASS: &str = "d26096fb-7a5d-4df9-af63-47d04771fa9b";
pub const INTEGRATION_SERVICE_CLASS: &str = "bf3420b0-f6f9-41a0-b83a-fe9d4ab0b65d";
pub const HTTP_URL_TEMPLATE_CLASS: &str = "ec6896c2-9b28-42d8-9140-48491146b8ea";
pub const HTTP_METHOD_CLASS: &str = "21c96ea8-c8fc-424a-a0b4-e1ffb2fa1a73";
pub const WEB_OPERATION_CLASS: &str = "36186084-c23a-43bd-876c-a3a8ba1a9622";
pub const WEB_PARAMETER_CLASS: &str = "b78a00b2-2260-4ef5-a70c-17889cfee695";

/// Non-storage metadata kinds whose creation updates one or more derived
/// `Params/*.si` caches in addition to the main search-information registry row
/// (zero DB tables and zero `DBNames` entries).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheBackedNonStorageKind {
    CommonForm,
    FunctionalOption,
    CommandGroup,
    CommonCommand,
    Subsystem,
    DataProcessor,
    Report,
    WSReference,
    IntegrationService,
}

impl CacheBackedNonStorageKind {
    #[must_use]
    pub const fn from_kind(kind: &str) -> Option<Self> {
        Some(match kind.as_bytes() {
            b"CommonForm" => Self::CommonForm,
            b"FunctionalOption" => Self::FunctionalOption,
            b"CommandGroup" => Self::CommandGroup,
            b"CommonCommand" => Self::CommonCommand,
            b"Subsystem" => Self::Subsystem,
            b"DataProcessor" => Self::DataProcessor,
            b"Report" => Self::Report,
            b"WSReference" => Self::WSReference,
            b"IntegrationService" => Self::IntegrationService,
            _ => return None,
        })
    }
}

/// `(child_collection_class, grandchild_collection_class)` for registry-only
/// kinds that embed two levels of child search-information records inside their
/// own descriptor (`HTTPService` -> `URLTemplate` -> `Method`,
/// `WebService` -> `Operation` -> `Parameter`).
#[must_use]
pub const fn embedded_si_child_classes(kind: &str) -> Option<(&'static str, &'static str)> {
    match kind.as_bytes() {
        b"HTTPService" => Some((HTTP_URL_TEMPLATE_CLASS, HTTP_METHOD_CLASS)),
        b"WebService" => Some((WEB_OPERATION_CLASS, WEB_PARAMETER_CLASS)),
        _ => None,
    }
}

/// Top-level metadata kinds whose creation requires no database tables, no
/// `DBNames` allocation, and no derived `Params/*.si` caches beyond the main
/// search-information registry row and `siVersions`.
pub const REGISTRY_ONLY_ROOT_KINDS: &[&str] = &[
    COMMON_MODULE_KIND,
    COMMON_PICTURE_KIND,
    COMMON_TEMPLATE_KIND,
    ROLE_KIND,
    XDTO_PACKAGE_KIND,
    STYLE_KIND,
    HTTP_SERVICE_KIND,
    WEB_SERVICE_KIND,
    EVENT_SUBSCRIPTION_KIND,
    FUNCTIONAL_OPTIONS_PARAMETER_KIND,
    SESSION_PARAMETER_KIND,
    STYLE_ITEM_KIND,
    INTERFACE_KIND,
    DOCUMENT_NUMERATOR_KIND,
    LANGUAGE_KIND,
];

/// Every top-level non-storage metadata kind that own non-restructure apply can
/// add (`REGISTRY_ONLY_ROOT_KINDS` plus [`CacheBackedNonStorageKind`]).
pub const ADMITTED_ROOT_KINDS: &[&str] = &[
    COMMON_MODULE_KIND,
    COMMON_PICTURE_KIND,
    COMMON_TEMPLATE_KIND,
    ROLE_KIND,
    XDTO_PACKAGE_KIND,
    STYLE_KIND,
    HTTP_SERVICE_KIND,
    WEB_SERVICE_KIND,
    EVENT_SUBSCRIPTION_KIND,
    FUNCTIONAL_OPTIONS_PARAMETER_KIND,
    SESSION_PARAMETER_KIND,
    STYLE_ITEM_KIND,
    INTERFACE_KIND,
    DOCUMENT_NUMERATOR_KIND,
    LANGUAGE_KIND,
    COMMON_FORM_KIND,
    FUNCTIONAL_OPTION_KIND,
    COMMAND_GROUP_KIND,
    COMMON_COMMAND_KIND,
    SUBSYSTEM_KIND,
    DATA_PROCESSOR_KIND,
    REPORT_KIND,
    WS_REFERENCE_KIND,
    INTEGRATION_SERVICE_KIND,
];

/// Form and template descriptor comments normalize XML line breaks before
/// expanding character references. An explicit CR is part of the value.
#[must_use]
pub fn is_descriptor_comment(owner: &str, field: &str) -> bool {
    field == "Comment" && matches!(owner, FORM_KIND | COMMON_FORM_KIND | TEMPLATE_KIND)
}

/// Whether `kind` is a top-level registry-only metadata kind.
#[must_use]
pub fn is_registry_only_root_kind(kind: &str) -> bool {
    REGISTRY_ONLY_ROOT_KINDS.contains(&kind)
}

/// Whether own non-restructure apply can add a new object of `kind`
/// (`Form`, `Template`, or any [`ADMITTED_ROOT_KINDS`] member).
#[must_use]
pub fn is_admitted_new_object_kind(kind: &str) -> bool {
    kind == FORM_KIND || kind == TEMPLATE_KIND || ADMITTED_ROOT_KINDS.contains(&kind)
}

/// `(allowed_body_suffixes, require_zero_suffix)` for a newly added object of `kind`.
#[must_use]
pub fn new_object_body_policy(kind: &str) -> (&'static [&'static str], bool) {
    match kind {
        FORM_KIND | COMMON_FORM_KIND => (&["0", "1"], true),
        TEMPLATE_KIND => (&["0"], true),
        COMMON_COMMAND_KIND => (&["1", "2"], false),
        SUBSYSTEM_KIND => (&["0", "1"], false),
        DATA_PROCESSOR_KIND | REPORT_KIND => (&["0", "1", "2"], false),
        COMMON_MODULE_KIND
        | COMMON_PICTURE_KIND
        | COMMON_TEMPLATE_KIND
        | ROLE_KIND
        | XDTO_PACKAGE_KIND
        | STYLE_KIND
        | HTTP_SERVICE_KIND
        | WEB_SERVICE_KIND
        | WS_REFERENCE_KIND
        | INTEGRATION_SERVICE_KIND => (&["0"], false),
        _ => (&[], false),
    }
}

/// Measured descriptor-only static root families. This classification is
/// not itself initial publication admission: the planner still proves the
/// complete descriptor and its reference graph and profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticRegistryKind {
    DocumentNumerator,
    FunctionalOptionsParameter,
    HttpService,
    Interface,
    SessionParameter,
    StyleItem,
    PaletteColor,
    WebService,
    XdtoPackage,
}
impl StaticRegistryKind {
    #[must_use]
    pub const fn from_kind(kind: &str) -> Option<Self> {
        Some(match kind.as_bytes() {
            b"DocumentNumerator" => Self::DocumentNumerator,
            b"FunctionalOptionsParameter" => Self::FunctionalOptionsParameter,
            b"HTTPService" => Self::HttpService,
            b"Interface" => Self::Interface,
            b"SessionParameter" => Self::SessionParameter,
            b"StyleItem" => Self::StyleItem,
            b"PaletteColor" => Self::PaletteColor,
            b"WebService" => Self::WebService,
            b"XDTOPackage" => Self::XdtoPackage,
            _ => return None,
        })
    }
}

/// Whether a row's kind is the configuration's own common-template family.
#[must_use]
pub const fn is_common_template_kind(kind: &str) -> bool {
    matches!(kind.as_bytes(), b"CommonTemplate")
}
/// The tabular-section declaration used by metadata data paths.
pub const TABULAR_SECTION_KIND: &str = "TabularSection";

/// An extension-binding property of a metadata descriptor.
#[derive(Clone, Copy)]
pub enum MetadataAdoptionProperty {
    Belonging,
    ExtendedObject,
}

impl MetadataAdoptionProperty {
    pub fn from_xml_path(path: &[String]) -> Option<Self> {
        let [root, _, properties, field] = path else {
            return None;
        };
        if root != "MetaDataObject" || properties != "Properties" {
            return None;
        }
        Self::from_xml_field(field)
    }

    pub fn from_section_xml_path(path: &[String]) -> Option<Self> {
        let [root, _, children, section, properties, field] = path else {
            return None;
        };
        if root != "MetaDataObject"
            || children != "ChildObjects"
            || section != TABULAR_SECTION_KIND
            || properties != "Properties"
        {
            return None;
        }
        Self::from_xml_field(field)
    }

    fn from_xml_field(field: &str) -> Option<Self> {
        match field {
            "ObjectBelonging" => Some(Self::Belonging),
            "ExtendedConfigurationObject" => Some(Self::ExtendedObject),
            _ => None,
        }
    }

    pub fn is_adopted(value: &str) -> bool {
        value == "Adopted"
    }
}
