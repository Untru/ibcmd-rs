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
pub const COMMAND_KIND: &str = "Command";
pub const CATALOG_KIND: &str = "Catalog";
pub const DOCUMENT_KIND: &str = "Document";
pub const REPORT_KIND: &str = "Report";
pub const DATA_PROCESSOR_KIND: &str = "DataProcessor";
pub const TASK_KIND: &str = "Task";
pub const BUSINESS_PROCESS_KIND: &str = "BusinessProcess";
pub const CHART_OF_ACCOUNTS_KIND: &str = "ChartOfAccounts";
pub const CHART_OF_CHARACTERISTIC_TYPES_KIND: &str = "ChartOfCharacteristicTypes";
pub const DOCUMENT_JOURNAL_KIND: &str = "DocumentJournal";
pub const ENUM_KIND: &str = "Enum";
pub const FILTER_CRITERION_KIND: &str = "FilterCriterion";
pub const RECALCULATION_KIND: &str = "Recalculation";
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

/// Whether a row's kind is the configuration's own common-template family.
#[must_use]
pub const fn is_common_template_kind(kind: &str) -> bool {
    matches!(kind.as_bytes(), b"CommonTemplate")
}
