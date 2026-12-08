//! Kind names the dump pipeline routes on by name.
//!
//! The guarded physical-adapter slice must not repeat a family name in a
//! routing decision, so the facts live here: a caller compares against a
//! schema predicate instead of spelling the literal again.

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
pub const CHART_OF_ACCOUNTS_KIND: &str = "ChartOfAccounts";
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

/// Measured descriptor-only static root families. This classification is
/// not itself initial publication admission: the planner still proves the
/// complete descriptor and its reference graph and profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticRegistryKind {
    DocumentNumerator,
    FunctionalOptionsParameter,
    Interface,
    StyleItem,
    PaletteColor,
}
impl StaticRegistryKind {
    #[must_use]
    pub const fn from_kind(kind: &str) -> Option<Self> {
        Some(match kind.as_bytes() {
            b"DocumentNumerator" => Self::DocumentNumerator,
            b"FunctionalOptionsParameter" => Self::FunctionalOptionsParameter,
            b"Interface" => Self::Interface,
            b"StyleItem" => Self::StyleItem,
            b"PaletteColor" => Self::PaletteColor,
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
