//! Single declarative source of truth for 1C metadata object families:
//! source folders, field tags, generated-type prefixes, decoder groups,
//! form wrappers, and ownership capabilities.

/// Metadata-model decoder/name-extraction dispatch group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetadataDecoderGroup {
    Objects,
    Registers,
    Configuration,
    Simple,
    Common,
    CommonForms,
    ExternalDataSourceChild,
}

/// Concrete kind inside the common-object compiler family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommonObjectKind {
    Interface,
    CommonPicture,
    CommonTemplate,
    Template,
    Role,
    XdtoPackage,
    Style,
    PaletteColor,
    StyleItem,
    CommandGroup,
    CommonCommand,
    WsReference,
    Bot,
    IntegrationService,
    HttpService,
    WebSocketClient,
    WebService,
    ExternalDataSource,
    Subsystem,
    Form,
    CommonForm,
}

/// Resolves a metadata kind to its concrete common-object compiler kind.
pub fn common_object_kind(kind: &str) -> Option<CommonObjectKind> {
    use CommonObjectKind::{
        Bot, CommandGroup, CommonCommand, CommonForm, CommonPicture, CommonTemplate,
        ExternalDataSource, Form, HttpService, IntegrationService, Interface, PaletteColor, Role,
        Style, StyleItem, Subsystem, Template, WebService, WebSocketClient, WsReference,
        XdtoPackage,
    };
    Some(match kind {
        "Interface" => Interface,
        "CommonPicture" => CommonPicture,
        "CommonTemplate" => CommonTemplate,
        "Template" => Template,
        "Role" => Role,
        "XDTOPackage" => XdtoPackage,
        "Style" => Style,
        "PaletteColor" => PaletteColor,
        "StyleItem" => StyleItem,
        "CommandGroup" => CommandGroup,
        "CommonCommand" => CommonCommand,
        "WSReference" => WsReference,
        "Bot" => Bot,
        "IntegrationService" => IntegrationService,
        "HTTPService" => HttpService,
        "WebSocketClient" => WebSocketClient,
        "WebService" => WebService,
        "ExternalDataSource" => ExternalDataSource,
        "Subsystem" => Subsystem,
        "Form" => Form,
        "CommonForm" => CommonForm,
        _ => return None,
    })
}

/// Stored wrapper around an object's `Form` descriptor record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnerFormWrapper {
    /// `{1,<record>,0}`
    Bare,
    /// `{1,{0,<record>},0}`
    Versioned,
    /// `{1,{1,{0,<record>,<extended presentation>}},0}`
    WithPresentation,
}

/// Top-level `<Family>/<Name>.xml` folder for a metadata class carrying field UUIDs.
pub fn configuration_object_source_folder(class: &str) -> Option<&'static str> {
    Some(match class {
        "AccountingRegister" => "AccountingRegisters",
        "AccumulationRegister" => "AccumulationRegisters",
        "BusinessProcess" => "BusinessProcesses",
        "CalculationRegister" => "CalculationRegisters",
        "Catalog" => "Catalogs",
        "ChartOfAccounts" => "ChartsOfAccounts",
        "ChartOfCalculationTypes" => "ChartsOfCalculationTypes",
        "ChartOfCharacteristicTypes" => "ChartsOfCharacteristicTypes",
        "CommonAttribute" => "CommonAttributes",
        "Constant" => "Constants",
        "DataProcessor" => "DataProcessors",
        "DefinedType" => "DefinedTypes",
        "Document" => "Documents",
        "DocumentJournal" => "DocumentJournals",
        "Enum" => "Enums",
        "ExchangePlan" => "ExchangePlans",
        "ExternalDataSource" => "ExternalDataSources",
        "FilterCriterion" => "FilterCriteria",
        "InformationRegister" => "InformationRegisters",
        "Queue" => "Queues",
        "Report" => "Reports",
        "Sequence" => "Sequences",
        "SettingsStorage" => "SettingsStorages",
        "Task" => "Tasks",
        _ => return None,
    })
}

/// XML child tags a metadata object declares its fields with.
pub fn is_configuration_field_tag(local: &str) -> bool {
    matches!(
        local,
        "Attribute"
            | "Dimension"
            | "Resource"
            | "AccountingFlag"
            | "ExtDimensionAccountingFlag"
            | "AddressingAttribute"
            | "Column"
            | "EnumValue"
            | "Recalculation"
            | "TabularSection"
            | "Cube"
            | "DimensionTable"
    )
}

/// Source folder for a generated type name (`CatalogRef.X` -> `Catalogs`).
pub fn metadata_type_source_folder(generated_type_name: &str) -> Option<&'static str> {
    let prefix = generated_type_name.split_once('.')?.0;
    match prefix {
        "QueueMessage" | "QueueManager" => Some("Queues"),
        "BusinessProcessObject"
        | "BusinessProcessRef"
        | "BusinessProcessSelection"
        | "BusinessProcessList"
        | "BusinessProcessManager"
        | "BusinessProcessRoutePointRef" => Some("BusinessProcesses"),
        "AccumulationRegisterObject"
        | "AccumulationRegisterRecordSet"
        | "AccumulationRegisterRecordKey"
        | "AccumulationRegisterSelection"
        | "AccumulationRegisterList"
        | "AccumulationRegisterManager" => Some("AccumulationRegisters"),
        "AccountingRegisterObject"
        | "AccountingRegisterRecord"
        | "AccountingRegisterExtDimensions"
        | "AccountingRegisterRecordSet"
        | "AccountingRegisterRecordKey"
        | "AccountingRegisterSelection"
        | "AccountingRegisterList"
        | "AccountingRegisterManager" => Some("AccountingRegisters"),
        "CatalogObject"
        | "CatalogRef"
        | "CatalogSelection"
        | "CatalogList"
        | "CatalogManager"
        | "CatalogTabularSection"
        | "CatalogTabularSectionRow" => Some("Catalogs"),
        "CommandGroup" => Some("CommandGroups"),
        "CommonCommand" => Some("CommonCommands"),
        "CommonPicture" => Some("CommonPictures"),
        "CommonForm" => Some("CommonForms"),
        "ChartOfCharacteristicTypesObject"
        | "ChartOfCharacteristicTypesRef"
        | "ChartOfCharacteristicTypesSelection"
        | "ChartOfCharacteristicTypesList"
        | "ChartOfCharacteristicTypesManager"
        | "ChartOfCharacteristicTypesTabularSection"
        | "ChartOfCharacteristicTypesTabularSectionRow"
        | "Characteristic" => Some("ChartsOfCharacteristicTypes"),
        "ChartOfAccountsObject"
        | "ChartOfAccountsRef"
        | "ChartOfAccountsSelection"
        | "ChartOfAccountsList"
        | "ChartOfAccountsManager" => Some("ChartsOfAccounts"),
        "ChartOfCalculationTypesObject"
        | "ChartOfCalculationTypesRef"
        | "ChartOfCalculationTypesSelection"
        | "ChartOfCalculationTypesList"
        | "ChartOfCalculationTypesManager" => Some("ChartsOfCalculationTypes"),
        "ChartOfCalculationRegistersObject"
        | "ChartOfCalculationRegistersRef"
        | "ChartOfCalculationRegistersSelection"
        | "ChartOfCalculationRegistersList"
        | "ChartOfCalculationRegistersManager" => Some("ChartsOfCalculationRegisters"),
        "CalculationRegisterObject"
        | "CalculationRegisterRecordSet"
        | "CalculationRegisterRecordKey"
        | "CalculationRegisterSelection"
        | "CalculationRegisterList"
        | "CalculationRegisterManager" => Some("CalculationRegisters"),
        "DataProcessorObject"
        | "DataProcessorManager"
        | "DataProcessorTabularSection"
        | "DataProcessorTabularSectionRow" => Some("DataProcessors"),
        "DefinedType" => Some("DefinedTypes"),
        "DocumentObject"
        | "DocumentRef"
        | "DocumentSelection"
        | "DocumentList"
        | "DocumentManager"
        | "DocumentTabularSection"
        | "DocumentTabularSectionRow" => Some("Documents"),
        "DocumentJournalSelection" | "DocumentJournalList" | "DocumentJournalManager" => {
            Some("DocumentJournals")
        }
        "EnumRef" | "EnumList" | "EnumManager" => Some("Enums"),
        "ExchangePlanObject"
        | "ExchangePlanRef"
        | "ExchangePlanSelection"
        | "ExchangePlanList"
        | "ExchangePlanManager" => Some("ExchangePlans"),
        "InformationRegisterRecordSet"
        | "InformationRegisterRecordKey"
        | "InformationRegisterSelection"
        | "InformationRegisterList"
        | "InformationRegisterManager"
        | "InformationRegisterRecord"
        | "InformationRegisterRecordManager" => Some("InformationRegisters"),
        "FilterCriterionList" | "FilterCriterionManager" => Some("FilterCriteria"),
        "ConstantManager" | "ConstantValueManager" | "ConstantValueKey" => Some("Constants"),
        "CommonTemplate" => Some("CommonTemplates"),
        "SettingsStorageManager" => Some("SettingsStorages"),
        "ReportObject" | "ReportManager" => Some("Reports"),
        "TaskObject" | "TaskRef" | "TaskSelection" | "TaskList" | "TaskManager" => Some("Tasks"),
        _ => None,
    }
}

/// `(kind, folder)` for a dotted metadata reference (`Catalog.X` -> `("Catalog", "Catalogs")`).
pub fn metadata_reference_source_folder(reference: &str) -> Option<(&'static str, &'static str)> {
    let prefix = reference.split_once('.')?.0;
    match prefix {
        "AccumulationRegister" => Some(("AccumulationRegister", "AccumulationRegisters")),
        "AccountingRegister" => Some(("AccountingRegister", "AccountingRegisters")),
        "BusinessProcess" => Some(("BusinessProcess", "BusinessProcesses")),
        "ChartOfCharacteristicTypes" => {
            Some(("ChartOfCharacteristicTypes", "ChartsOfCharacteristicTypes"))
        }
        "Catalog" => Some(("Catalog", "Catalogs")),
        "CommonAttribute" => Some(("CommonAttribute", "CommonAttributes")),
        "CommonForm" => Some(("CommonForm", "CommonForms")),
        "CalculationRegister" => Some(("CalculationRegister", "CalculationRegisters")),
        "ChartOfAccounts" => Some(("ChartOfAccounts", "ChartsOfAccounts")),
        "ChartOfCalculationTypes" => Some(("ChartOfCalculationTypes", "ChartsOfCalculationTypes")),
        "ChartOfCalculationRegisters" => Some((
            "ChartOfCalculationRegisters",
            "ChartsOfCalculationRegisters",
        )),
        "CommonCommand" => Some(("CommonCommand", "CommonCommands")),
        "CommonModule" => Some(("CommonModule", "CommonModules")),
        "CommonPicture" => Some(("CommonPicture", "CommonPictures")),
        "CommonTemplate" => Some(("CommonTemplate", "CommonTemplates")),
        "Constant" => Some(("Constant", "Constants")),
        "DefinedType" => Some(("DefinedType", "DefinedTypes")),
        "DataProcessor" => Some(("DataProcessor", "DataProcessors")),
        "Document" => Some(("Document", "Documents")),
        "DocumentJournal" => Some(("DocumentJournal", "DocumentJournals")),
        "CommandGroup" => Some(("CommandGroup", "CommandGroups")),
        "EventSubscription" => Some(("EventSubscription", "EventSubscriptions")),
        "FilterCriterion" => Some(("FilterCriterion", "FilterCriteria")),
        "FunctionalOption" => Some(("FunctionalOption", "FunctionalOptions")),
        "FunctionalOptionsParameter" => {
            Some(("FunctionalOptionsParameter", "FunctionalOptionsParameters"))
        }
        "HTTPService" => Some(("HTTPService", "HTTPServices")),
        "WebSocketClient" => Some(("WebSocketClient", "WebSocketClients")),
        "Language" => Some(("Language", "Languages")),
        "InformationRegister" => Some(("InformationRegister", "InformationRegisters")),
        "ExchangePlan" => Some(("ExchangePlan", "ExchangePlans")),
        "Role" => Some(("Role", "Roles")),
        "ScheduledJob" => Some(("ScheduledJob", "ScheduledJobs")),
        "SettingsStorage" => Some(("SettingsStorage", "SettingsStorages")),
        "SessionParameter" => Some(("SessionParameter", "SessionParameters")),
        "Report" => Some(("Report", "Reports")),
        "StyleItem" => Some(("StyleItem", "StyleItems")),
        "Subsystem" => Some(("Subsystem", "Subsystems")),
        "Task" => Some(("Task", "Tasks")),
        "WebService" => Some(("WebService", "WebServices")),
        "Sequence" => Some(("Sequence", "Sequences")),
        "XDTOPackage" => Some(("XDTOPackage", "XDTOPackages")),
        "Enum" => Some(("Enum", "Enums")),
        _ => None,
    }
}

/// Top-level folder for a metadata kind used in role rights (`Catalog` -> `Catalogs`).
pub fn role_rights_metadata_family_folder(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "AccountingRegister" => "AccountingRegisters",
        "AccumulationRegister" => "AccumulationRegisters",
        "Bot" => "Bots",
        "BusinessProcess" => "BusinessProcesses",
        "CalculationRegister" => "CalculationRegisters",
        "Catalog" => "Catalogs",
        "ChartOfAccounts" => "ChartsOfAccounts",
        "ChartOfCalculationTypes" => "ChartsOfCalculationTypes",
        "ChartOfCharacteristicTypes" => "ChartsOfCharacteristicTypes",
        "CommandGroup" => "CommandGroups",
        "CommonAttribute" => "CommonAttributes",
        "CommonCommand" => "CommonCommands",
        "CommonForm" => "CommonForms",
        "CommonModule" => "CommonModules",
        "CommonPicture" => "CommonPictures",
        "CommonTemplate" => "CommonTemplates",
        "Constant" => "Constants",
        "DataProcessor" => "DataProcessors",
        "DefinedType" => "DefinedTypes",
        "Document" => "Documents",
        "DocumentJournal" => "DocumentJournals",
        "DocumentNumerator" => "DocumentNumerators",
        "Enum" => "Enums",
        "EventSubscription" => "EventSubscriptions",
        "ExchangePlan" => "ExchangePlans",
        "ExternalDataSource" => "ExternalDataSources",
        "FilterCriterion" => "FilterCriteria",
        "FunctionalOption" => "FunctionalOptions",
        "FunctionalOptionsParameter" => "FunctionalOptionsParameters",
        "HTTPService" => "HTTPServices",
        "InformationRegister" => "InformationRegisters",
        "IntegrationService" => "IntegrationServices",
        "Report" => "Reports",
        "ScheduledJob" => "ScheduledJobs",
        "Sequence" => "Sequences",
        "SessionParameter" => "SessionParameters",
        "SettingsStorage" => "SettingsStorages",
        "Task" => "Tasks",
        "WebService" => "WebServices",
        "WSReference" => "WSReferences",
        _ => return None,
    })
}

/// Decoder/name-extraction group for a metadata object kind.
pub fn decoder_group_for_kind(kind: &str) -> Option<MetadataDecoderGroup> {
    use MetadataDecoderGroup::{
        Common, CommonForms, Configuration, ExternalDataSourceChild, Objects, Registers, Simple,
    };
    Some(match kind {
        "Catalog"
        | "Document"
        | "ExchangePlan"
        | "ChartOfCharacteristicTypes"
        | "ChartOfAccounts"
        | "ChartOfCalculationTypes"
        | "BusinessProcess"
        | "Task"
        | "Report"
        | "DataProcessor"
        | "Enum"
        | "Queue" => Objects,
        "InformationRegister"
        | "AccumulationRegister"
        | "AccountingRegister"
        | "CalculationRegister"
        | "Recalculation"
        | "DocumentJournal"
        | "Sequence"
        | "DocumentNumerator" => Registers,
        "Configuration" => Configuration,
        "Constant"
        | "DefinedType"
        | "SessionParameter"
        | "CommonAttribute"
        | "FunctionalOption"
        | "FunctionalOptionsParameter"
        | "EventSubscription"
        | "ScheduledJob"
        | "SettingsStorage"
        | "FilterCriterion"
        | "Language" => Simple,
        "CommonModule" | "CommonPicture" | "CommonTemplate" | "CommonCommand" | "CommandGroup"
        | "Role" | "XDTOPackage" | "StyleItem" | "Style" | "PaletteColor" | "WebService"
        | "HTTPService" | "WSReference" | "WebSocketClient" | "IntegrationService" | "Bot"
        | "ExternalDataSource" | "Interface" => Common,
        "Subsystem" | "Form" | "Template" | "CommonForm" => CommonForms,
        "Cube" | "Table" | "DimensionTable" => ExternalDataSourceChild,
        _ => return None,
    })
}

/// Form wrapper kind for a top-level owner folder (`Catalogs` -> `Versioned`, etc.).
pub fn form_wrapper_for_owner_folder(owner_folder: &str) -> Option<OwnerFormWrapper> {
    Some(match owner_folder {
        "BusinessProcesses"
        | "Tasks"
        | "ChartsOfAccounts"
        | "ChartsOfCharacteristicTypes"
        | "AccountingRegisters" => OwnerFormWrapper::Bare,
        "Catalogs"
        | "Documents"
        | "DocumentJournals"
        | "Enums"
        | "ExchangePlans"
        | "FilterCriteria"
        | "InformationRegisters"
        | "AccumulationRegisters"
        | "CalculationRegisters"
        | "ChartsOfCalculationTypes"
        | "SettingsStorages" => OwnerFormWrapper::Versioned,
        "DataProcessors" | "Reports" => OwnerFormWrapper::WithPresentation,
        _ => return None,
    })
}

/// Table, Cube and DimensionTable store BasicForm directly in the descriptor.
pub fn form_wrapper_for_dialect(owner_folder: &str, version: &str) -> Option<OwnerFormWrapper> {
    match (owner_folder, version) {
        ("ExternalDataSources", "2.20" | "2.21" | "2.22") => Some(OwnerFormWrapper::Bare),
        _ => form_wrapper_for_owner_folder(owner_folder),
    }
}

pub fn metadata_kind_can_own_commands(kind: &str) -> bool {
    !matches!(
        kind,
        "CommonModule"
            | "CommonCommand"
            | "CommonForm"
            | "CommonPicture"
            | "CommonTemplate"
            | "CommandGroup"
            | "Constant"
            | "DefinedType"
            | "EventSubscription"
            | "FunctionalOption"
            | "FunctionalOptionsParameter"
            | "Language"
            | "Role"
            | "SessionParameter"
            | "StyleItem"
            | "XDTOPackage"
    )
}

pub fn metadata_kind_can_own_forms_core(kind: &str) -> bool {
    matches!(
        kind,
        "AccumulationRegister"
            | "AccountingRegister"
            | "BusinessProcess"
            | "CalculationRegister"
            | "Catalog"
            | "ChartOfAccounts"
            | "ChartOfCalculationTypes"
            | "ChartOfCharacteristicTypes"
            | "DataProcessor"
            | "Document"
            | "DocumentJournal"
            | "Enum"
            | "ExchangePlan"
            | "FilterCriterion"
            | "InformationRegister"
            | "Report"
            | "SettingsStorage"
            | "Task"
    )
}

pub fn metadata_kind_can_own_templates_core(kind: &str) -> bool {
    matches!(
        kind,
        "AccumulationRegister"
            | "AccountingRegister"
            | "BusinessProcess"
            | "CalculationRegister"
            | "Catalog"
            | "ChartOfAccounts"
            | "ChartOfCalculationTypes"
            | "ChartOfCharacteristicTypes"
            | "DataProcessor"
            | "Document"
            | "DocumentJournal"
            | "Enum"
            | "ExchangePlan"
            | "InformationRegister"
            | "Report"
            | "SettingsStorage"
            | "Task"
    )
}

pub fn metadata_kind_uses_register_resources(kind: &str) -> bool {
    matches!(
        kind,
        "AccumulationRegister"
            | "AccountingRegister"
            | "CalculationRegister"
            | "InformationRegister"
    )
}

pub fn metadata_kind_uses_code27_attributes(kind: &str) -> bool {
    matches!(
        kind,
        "ChartOfAccounts" | "ChartOfCharacteristicTypes" | "ExchangePlan" | "Report" | "Task"
    )
}

pub fn metadata_kind_uses_code4_attributes(kind: &str) -> bool {
    kind == "ExchangePlan" || metadata_kind_uses_register_resources(kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoder_groups_and_folders_cover_core_families() {
        assert_eq!(
            configuration_object_source_folder("Catalog"),
            Some("Catalogs")
        );
        assert_eq!(
            metadata_reference_source_folder("WebSocketClient.Main"),
            Some(("WebSocketClient", "WebSocketClients"))
        );
        assert_eq!(
            decoder_group_for_kind("Catalog"),
            Some(MetadataDecoderGroup::Objects)
        );
        assert_eq!(
            decoder_group_for_kind("InformationRegister"),
            Some(MetadataDecoderGroup::Registers)
        );
        assert_eq!(
            form_wrapper_for_owner_folder("DataProcessors"),
            Some(OwnerFormWrapper::WithPresentation)
        );
        assert!(form_wrapper_for_dialect("ExternalDataSources", "2.23").is_none());
        assert!(metadata_kind_can_own_forms_core("FilterCriterion"));
        assert!(!metadata_kind_can_own_templates_core("FilterCriterion"));
    }
}
