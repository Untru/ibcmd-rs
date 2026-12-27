//! Check the exporter's root folders and the model's collection lookups
//! against independent lists of expected (kind, folder) pairs.

use std::collections::BTreeSet;

use crate::metadata_model::index::{
    NESTED_COLLECTIONS, ROOT_COLLECTIONS, collection_of_kind, kind_of_collection,
};
use crate::mssql_dump::root_family_folder;

const ROOT_KINDS: &[(&str, &str)] = &[
    ("Role", "Roles"),
    ("Interface", "Interfaces"),
    ("CommonTemplate", "CommonTemplates"),
    ("CommonModule", "CommonModules"),
    ("HTTPService", "HTTPServices"),
    ("WebSocketClient", "WebSocketClients"),
    ("ScheduledJob", "ScheduledJobs"),
    ("CommonAttribute", "CommonAttributes"),
    ("SessionParameter", "SessionParameters"),
    ("FunctionalOptionsParameter", "FunctionalOptionsParameters"),
    ("Subsystem", "Subsystems"),
    ("Style", "Styles"),
    ("FilterCriterion", "FilterCriteria"),
    ("SettingsStorage", "SettingsStorages"),
    ("EventSubscription", "EventSubscriptions"),
    ("StyleItem", "StyleItems"),
    ("Bot", "Bots"),
    ("PaletteColor", "PaletteColors"),
    ("Queue", "Queues"),
    ("CommonPicture", "CommonPictures"),
    ("ExchangePlan", "ExchangePlans"),
    ("WebService", "WebServices"),
    ("Language", "Languages"),
    ("FunctionalOption", "FunctionalOptions"),
    ("DefinedType", "DefinedTypes"),
    ("XDTOPackage", "XDTOPackages"),
    ("WSReference", "WSReferences"),
    ("Constant", "Constants"),
    ("Document", "Documents"),
    ("CommonForm", "CommonForms"),
    ("InformationRegister", "InformationRegisters"),
    ("CommandGroup", "CommandGroups"),
    ("CommonCommand", "CommonCommands"),
    ("DocumentNumerator", "DocumentNumerators"),
    ("DocumentJournal", "DocumentJournals"),
    ("Report", "Reports"),
    ("ChartOfCharacteristicTypes", "ChartsOfCharacteristicTypes"),
    ("AccumulationRegister", "AccumulationRegisters"),
    ("Sequence", "Sequences"),
    ("DataProcessor", "DataProcessors"),
    ("Catalog", "Catalogs"),
    ("Enum", "Enums"),
    ("ChartOfAccounts", "ChartsOfAccounts"),
    ("AccountingRegister", "AccountingRegisters"),
    ("ChartOfCalculationTypes", "ChartsOfCalculationTypes"),
    ("CalculationRegister", "CalculationRegisters"),
    ("Task", "Tasks"),
    ("BusinessProcess", "BusinessProcesses"),
    ("ExternalDataSource", "ExternalDataSources"),
    ("IntegrationService", "IntegrationServices"),
];

const NESTED_KINDS: &[(&str, &str)] = &[
    ("Form", "Forms"),
    ("Template", "Templates"),
    ("Recalculation", "Recalculations"),
    ("Cube", "Cubes"),
    ("Table", "Tables"),
    ("DimensionTable", "DimensionTables"),
];

#[test]
fn every_root_kind_has_its_folder_in_both_directions() {
    for &(kind, folder) in ROOT_KINDS {
        assert_eq!(collection_of_kind(kind), Some(folder), "{kind}");
        assert_eq!(root_family_folder(kind), Some(folder), "{kind}");
        assert_eq!(kind_of_collection(folder), Some(kind), "{folder}");
        assert_eq!(
            collection_of_kind(kind).and_then(kind_of_collection),
            Some(kind),
            "{kind}"
        );
    }
}

#[test]
fn a_nested_kind_has_a_collection_but_no_root_family() {
    for &(kind, folder) in NESTED_KINDS {
        assert_eq!(kind_of_collection(folder), Some(kind), "{folder}");
        assert_eq!(collection_of_kind(kind), None, "{kind}");
        assert_eq!(root_family_folder(kind), None, "{kind}");
    }
}

#[test]
fn a_name_that_is_no_kind_and_no_folder_is_none() {
    for name in [
        "",
        "Unknown",
        "catalog",
        "Catalogs ",
        "Catalog.",
        "Configuration",
        "Form.",
        "Roles/",
        "Recalculation.X",
    ] {
        assert_eq!(collection_of_kind(name), None, "{name:?}");
        assert_eq!(root_family_folder(name), None, "{name:?}");
        assert_eq!(kind_of_collection(name), None, "{name:?}");
    }
    // A folder is not a kind and a kind is not a folder.
    assert_eq!(collection_of_kind("Catalogs"), None);
    assert_eq!(kind_of_collection("Catalog"), None);
}

#[test]
fn collections_have_expected_counts_and_unique_kinds_and_folders() {
    assert_eq!(ROOT_COLLECTIONS.len(), ROOT_KINDS.len());
    assert_eq!(NESTED_COLLECTIONS.len(), NESTED_KINDS.len());

    let mut kinds = BTreeSet::new();
    let mut folders = BTreeSet::new();
    for &(folder, kind) in ROOT_COLLECTIONS.iter().chain(NESTED_COLLECTIONS) {
        assert!(kinds.insert(kind), "duplicate kind {kind}");
        assert!(folders.insert(folder), "duplicate folder {folder}");
    }
}
