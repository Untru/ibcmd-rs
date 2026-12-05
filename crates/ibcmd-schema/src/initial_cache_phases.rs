//! First-publication service-cache insertion phases on 8.3.27 and 8.5.1.
//!
//! These are inputs to the native GUID-map iteration, not the serialized
//! class order. Hash iteration does not have a unique inverse. This matching
//! class history reproduces all 190 earlier native controls, all four full
//! Coverage inventories, 24 additional composed chart/service/task
//! controls, and two mixed physical HelpProps controls. Owners within each
//! phase retain registry order.

/// Types registered in the initial TypIndex map, including tabular sections.
pub const TYPE_INDEX_CLASS_ORDER: &[&str] = &[
    "cf4abea6-37b2-11d4-940f-008048da11f9", // Catalog
    "932159f9-95b2-4e76-a8dd-8849fe5c5ded", // Catalog.TabularSection
    "061d872a-5787-460e-95ac-ed74ea3a3e84", // Document
    "21c53e09-8950-4b5e-a6a0-1054f1bbc274", // Document.TabularSection
    crate::sequence::CLASS,
    "631b75a0-29e2-11d6-a3c7-0050bae0a776", // Report
    "b077d780-29e2-11d6-a3c7-0050bae0a776", // Report.TabularSection
    "bf845118-327b-4682-b5c6-285d2a0eb296", // DataProcessor
    "2bcef0d1-0981-11d6-b9b8-0050bae0a95d", // DataProcessor.TabularSection
    // The mixed physical-owner controls distinguish the ninth-key growth
    // phase from the earlier register/sequence-only inventories. Retain the
    // IR/journal adjacency for the existing mixed planner regression.
    crate::information_register::CLASS,
    crate::document_journal::CLASS,
    crate::accumulation_register::CLASS,
    "f6a80749-5ad7-400b-8519-39dc5dff2542", // Enum
    "0195e80c-b157-11d4-9435-004095e12fc7", // Constant
    crate::characteristic_chart::CLASS,
    crate::business_task::PROCESS_CLASS,
    crate::business_task::TASK_CLASS,
    crate::account_chart::CLASS,
    "2deed9b8-0056-4ffe-a473-c20a6c32a0bc", // AccountingRegister
    "bf3420b0-f6f9-41a0-b83a-fe9d4ab0b65d", // IntegrationService
    "d26096fb-7a5d-4df9-af63-47d04771fa9b", // WSReference
    "857c4a91-e5f4-4fac-86ec-787626f1c108", // ExchangePlan
    "52293f4b-f98c-43ea-a80f-41047ae7ab58", // ExchangePlan.TabularSection
    "3e7bfcc0-067d-11d6-a3c7-0050bae0a776", // FilterCriterion
    "46b4cd97-fd13-4eaa-aba2-3bddd7699218", // SettingsStorage
    "c045099e-13b9-4fb6-9d50-fca00202971e", // DefinedType
    "5274d9fc-9c3a-4a71-8f5e-a0db8ab23de5", // ExternalDataSource
    crate::external_data_source_children::ROOT_TABLES_COLLECTION,
    crate::external_data_source_children::ROOT_CUBES_COLLECTION,
    crate::external_data_source_children::CUBE_DIMENSION_TABLES_COLLECTION,
    crate::calculation_families::CHART_CLASS,
    crate::calculation_families::REGISTER_CLASS,
];

/// QuickChoice is the first property that can create an Enum HelpProps entry.
pub const ENUM_QUICK_CHOICE_PROPERTY: &str = "10";
/// An inverse link from a Task to a business process can introduce its entry
/// before the ordinary Task-owner phase.
pub const TASK_INVERSE_PROPERTY: &str = crate::business_task::PROCESS_LINK_PROPERTY;

/// Initial owner-property phases, excluding the global dependency tail.
/// Registry preorder within a phase is significant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HelpPhase {
    Catalog,
    Document,
    QuickEnum,
    DataProcessor,
    Report,
    CharacteristicChart,
    InformationRegister,
    CommonForm,
    DeferredEnum,
    InverseTask,
    // Retain the generic owner's prior position before exchanges/subsystems;
    // none of the measured owner entries needed this fallback.
    Other,
    Subsystem,
    ExchangePlan,
    CommandGroup,
    OwnedForm,
    AccountChart,
    CalculationChart,
    BusinessProcess,
    Task,
}

pub fn help_phase(
    kind: Option<&str>,
    quick_choice: bool,
    inverse_task: bool,
    owned_form: bool,
) -> HelpPhase {
    if owned_form {
        return HelpPhase::OwnedForm;
    }
    match kind {
        Some("Catalog") => HelpPhase::Catalog,
        Some("Document") => HelpPhase::Document,
        Some("Enum") if quick_choice => HelpPhase::QuickEnum,
        Some("DataProcessor") => HelpPhase::DataProcessor,
        Some("Report") => HelpPhase::Report,
        Some("ChartOfCharacteristicTypes") => HelpPhase::CharacteristicChart,
        Some("InformationRegister") => HelpPhase::InformationRegister,
        Some("CommonForm") => HelpPhase::CommonForm,
        Some("Enum") => HelpPhase::DeferredEnum,
        Some("Task") if inverse_task => HelpPhase::InverseTask,
        Some("Subsystem") => HelpPhase::Subsystem,
        Some("ExchangePlan") => HelpPhase::ExchangePlan,
        Some("CommandGroup") => HelpPhase::CommandGroup,
        Some("ChartOfAccounts") => HelpPhase::AccountChart,
        Some("ChartOfCalculationTypes") => HelpPhase::CalculationChart,
        Some("BusinessProcess") => HelpPhase::BusinessProcess,
        Some("Task") => HelpPhase::Task,
        _ => HelpPhase::Other,
    }
}
