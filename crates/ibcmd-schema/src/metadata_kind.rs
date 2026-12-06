//! Kind names the dump pipeline routes on by name.
//!
//! The guarded physical-adapter slice must not repeat a family name in a
//! routing decision, so the facts live here: a caller compares against a
//! schema predicate instead of spelling the literal again.

/// The configuration's own common-template family (`CommonTemplates/`).
pub const COMMON_TEMPLATE_KIND: &str = "CommonTemplate";
pub const COMMON_PICTURE_KIND: &str = "CommonPicture";
pub const CONFIGURATION_KIND: &str = "Configuration";
pub const COMMON_FORM_KIND: &str = "CommonForm";
pub const FORM_KIND: &str = "Form";
pub const CATALOG_KIND: &str = "Catalog";
pub const DOCUMENT_KIND: &str = "Document";
pub const REPORT_KIND: &str = "Report";
pub const DATA_PROCESSOR_KIND: &str = "DataProcessor";
pub const TEMPLATE_KIND: &str = "Template";
/// Exchange plan configuration-root collection and metadata kind.
pub const EXCHANGE_PLAN_KIND: &str = "ExchangePlan";
pub const EXCHANGE_PLAN_CLASS: &str = "857c4a91-e5f4-4fac-86ec-787626f1c108";
pub const ATTRIBUTE_KIND: &str = "Attribute";
pub const SCHEDULED_JOB_KIND: &str = "ScheduledJob";
pub const SESSION_PARAMETER_KIND: &str = "SessionParameter";
pub const DOCUMENT_NUMERATOR_KIND: &str = "DocumentNumerator";
/// Typed descriptor paths whose storage consequences are decided by a
/// retained dependency census, not by application object names.
pub const SESSION_PARAMETER_TYPE_PROPERTY_PATH: &[&str] = &["Properties", "Type"];
pub const DOCUMENT_NUMERATOR_NUMBER_LENGTH_PROPERTY_PATH: &[&str] = &["Properties", "NumberLength"];
pub const CONSTANT_KIND: &str = "Constant";
pub const DEFINED_TYPE_KIND: &str = "DefinedType";
pub const CONSTANT_CLASS: &str = "0195e80c-b157-11d4-9435-004095e12fc7";
pub const FUNCTIONAL_OPTION_KIND: &str = "FunctionalOption";
pub const ENUM_KIND: &str = "Enum";
pub const LANGUAGE_KIND: &str = "Language";
pub const COMMON_MODULE_KIND: &str = "CommonModule";
pub const SUBSYSTEM_KIND: &str = "Subsystem";
pub const SUBSYSTEM_OWNER_SEPARATOR: &str = ".Subsystem.";

/// Root families with the ordinary own field membership model used
/// by retained metadata membership projections. The apply engine must
/// independently prove the descriptor and physical preimage before writing.
#[must_use]
pub fn retained_own_attribute_kind(kind: &str) -> bool {
    matches!(
        kind,
        CATALOG_KIND
            | DOCUMENT_KIND
            | EXCHANGE_PLAN_KIND
            | crate::characteristic_chart::KIND
            | crate::account_chart::KIND
            | crate::calculation_families::CHART_KIND
            | crate::business_task::BUSINESS_PROCESS
            | crate::business_task::TASK
            | crate::information_register::KIND
    )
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
