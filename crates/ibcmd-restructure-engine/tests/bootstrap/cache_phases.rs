//! Mixed first-publication cache traversal checks derived independently from
//! the frozen public Coverage native rows and the earlier native controls.
use super::*;
use ibcmd_restructure::initial::InitialDateTime;
use ibcmd_restructure::service_cache::rows;
use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapPlan, plan_with_clock};
use ibcmd_restructure_engine::restructure::caches::{
    help_props::HelpProps, order::iteration_order, root::kind_of_class, type_index::TypeIndex,
};

fn mixed_input(profile: BootstrapProfile) -> BootstrapInput {
    member_source_input(
        profile,
        false,
        Some(1),
        true,
        MemberSource {
            own_attributes: true,
            enumerations: true,
            coverage_enumerations: true,
            common_form_descriptors: true,
            registry_cohort: Some(false),
            command_group_cohort: Some(false),
            subsystems: true,
            exchange_plans: Some(false),
            nonpersistent: Some(nonpersistent::Mode::Plain),
            information_registers: Some(information_registers::Mode::Plain),
            accumulation_registers: Some(accumulation_registers::Mode::Plain),
            sequences: Some(sequences::Mode::Plain),
            document_journals: Some(document_journals::Mode::Plain),
            constant_options: Some(constants::Mode::Bool),
            filter_criteria: Some(filter_criteria::Mode::Reference),
            calculation_families: Some(calculation_families::Mode::AllShared),
            characteristic_charts: Some(characteristic_charts::Mode::AllShared),
            account_charts: Some(account_charts::Mode::AllShared),
            business_task: Some(business_task::Mode::Full),
            common_attributes: Some(common_attributes::Mode::Automatic),
            ..Default::default()
        },
    )
}

fn mixed_plan(profile: BootstrapProfile) -> BootstrapPlan {
    plan_with_clock(
        &mixed_input(profile),
        &BootstrapOptions {
            profile,
            ..options()
        },
        Some(InitialDateTime::new([2026, 12, 3, 12, 0, 0]).unwrap()),
    )
    .unwrap()
}

// Stable class-ID legend for the independently serialized native inventories.
// Do not reorder these IDs when refining the matching insertion history.
const TYPE_CLASS_IDS: &[&str] = &[
    "cf4abea6-37b2-11d4-940f-008048da11f9", // Catalog
    "932159f9-95b2-4e76-a8dd-8849fe5c5ded", // Catalog.TabularSection
    "061d872a-5787-460e-95ac-ed74ea3a3e84", // Document
    "21c53e09-8950-4b5e-a6a0-1054f1bbc274", // Document.TabularSection
    "13134201-f60b-11d5-a3c7-0050bae0a776", // InformationRegister
    "bc587f20-35d9-11d6-a3c7-0050bae0a776", // Sequence
    "4612bd75-71b7-4a5c-8cc5-2b0b65f9fa0d", // DocumentJournal
    "631b75a0-29e2-11d6-a3c7-0050bae0a776", // Report
    "b077d780-29e2-11d6-a3c7-0050bae0a776", // Report.TabularSection
    "bf845118-327b-4682-b5c6-285d2a0eb296", // DataProcessor
    "2bcef0d1-0981-11d6-b9b8-0050bae0a95d", // DataProcessor.TabularSection
    "b64d9a40-1642-11d6-a3c7-0050bae0a776", // AccumulationRegister
    "f6a80749-5ad7-400b-8519-39dc5dff2542", // Enum
    "0195e80c-b157-11d4-9435-004095e12fc7", // Constant
    "82a1b659-b220-4d94-a9bd-14d757b95a48", // ChartOfCharacteristicTypes
    "fcd3404e-1523-48ce-9bc0-ecdb822684a1", // BusinessProcess
    "3e63355c-1378-4953-be9b-1deb5fb6bec5", // Task
    "238e7e88-3c5f-48b2-8a3b-81ebbecb20ed", // ChartOfAccounts
    "2deed9b8-0056-4ffe-a473-c20a6c32a0bc", // AccountingRegister
    "bf3420b0-f6f9-41a0-b83a-fe9d4ab0b65d", // IntegrationService
    "d26096fb-7a5d-4df9-af63-47d04771fa9b", // WSReference
    "857c4a91-e5f4-4fac-86ec-787626f1c108", // ExchangePlan
    "52293f4b-f98c-43ea-a80f-41047ae7ab58", // ExchangePlan.TabularSection
    "3e7bfcc0-067d-11d6-a3c7-0050bae0a776", // FilterCriterion
    "46b4cd97-fd13-4eaa-aba2-3bddd7699218", // SettingsStorage
    "c045099e-13b9-4fb6-9d50-fca00202971e", // DefinedType
    "5274d9fc-9c3a-4a71-8f5e-a0db8ab23de5", // ExternalDataSource
    "30b100d6-b29f-47ac-aec7-cb8ca8a54767", // ChartOfCalculationTypes
    "f2de87a8-64e5-45eb-a22d-b3aedab050e7", // CalculationRegister
];

/// Serialized native class orders, grouped by identical inventories. Indexes
/// refer to the independent class-ID legend above. The original 194 cases
/// include four complete Coverage snapshots; the next seven inventories
/// add 24 independently measured chart/service/task composition controls.
/// The final inventory adds two mixed physical HelpProps controls.
const NATIVE_TYPE_INDEX_INVENTORIES: &[(usize, &[usize])] = &[
    (2, &[0, 10, 3, 1, 2, 9, 8, 7]),
    (2, &[0, 10, 3, 1, 2, 9, 8, 7, 13, 25]),
    (4, &[0, 21, 12, 3, 1, 2, 13, 22]),
    (2, &[0, 21, 3, 1, 2]),
    (6, &[0, 21, 3, 1, 2, 13]),
    (2, &[0, 21, 3, 12, 1, 2, 5, 13, 22]),
    (2, &[0, 21, 3, 12, 1, 2, 5, 6, 13, 22]),
    (30, &[0, 3, 1, 2, 11]),
    (8, &[0, 3, 1, 2, 13]),
    (17, &[0, 3, 1, 2, 5]),
    (51, &[0, 3, 1, 2, 6]),
    (18, &[0, 3, 1, 2, 9, 7]),
    (2, &[0, 3, 12, 1, 2, 9, 5, 7, 6, 13, 21, 22]),
    (2, &[0, 4, 12, 3, 1, 2, 9, 5, 7, 6, 13, 21, 22, 25]),
    (14, &[0, 4, 3, 1, 2]),
    (2, &[0, 4, 3, 1, 2, 11, 5]),
    (8, &[13]),
    (6, &[13, 25]),
    (2, &[25, 0, 3, 1, 2, 13]),
    (2, &[25, 0, 3, 1, 2, 5]),
    (4, &[25, 0, 4, 3, 1, 2]),
    (2, &[4]),
    (2, &[9, 7]),
    (
        4,
        &[
            0, 4, 1, 2, 23, 11, 9, 5, 7, 6, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 24, 25, 26, 27,
            28,
        ],
    ),
    (2, &[0, 2, 19, 11]),
    (2, &[2, 18, 17, 11, 5, 14, 4, 15, 16, 19, 27, 28]),
    (4, &[14]),
    (2, &[14, 17, 27]),
    (4, &[15, 16]),
    (4, &[17]),
    (6, &[27]),
    (2, &[0, 10, 3, 1, 2, 9, 8, 5, 7, 4, 13, 25]),
];

#[test]
fn declared_type_index_phases_match_frozen_native_inventories() {
    let declared = ibcmd_restructure::schema::initial_cache_phases::TYPE_INDEX_CLASS_ORDER;
    let mut matched = 0;
    for &(count, native_order) in NATIVE_TYPE_INDEX_INVENTORIES {
        let expected = native_order
            .iter()
            .map(|&index| TYPE_CLASS_IDS[index])
            .collect::<Vec<_>>();
        let insertion = declared
            .iter()
            .copied()
            .filter(|class| expected.contains(class))
            .collect::<Vec<_>>();
        assert_eq!(iteration_order(insertion).unwrap(), expected);
        matched += count;
    }
    assert_eq!(matched, 220);
}

#[test]
fn physical_help_mixed_type_index_class_order_matches_native() {
    // Independently observed on 8.3.27 and 8.5.1: the class-collection
    // expansion at the ninth insertion distinguishes the IR phase when
    // Report/DataProcessor both own tabular sections.
    let expected = [0, 10, 3, 1, 2, 9, 8, 5, 7, 4, 13, 25].map(|index| TYPE_CLASS_IDS[index]);
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let source = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                physical_help_dependencies: true,
                ..Default::default()
            },
        );
        let result = plan(
            &source,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let row = result
            .params
            .iter()
            .find(|row| row.name == rows::TYPE_INDEX)
            .unwrap();
        let index = TypeIndex::parse(&inflate(&row.bytes).unwrap()).unwrap();
        let actual = index
            .sections
            .iter()
            .map(|section| section.class.as_str())
            .collect::<Vec<_>>();
        assert_eq!(actual, expected, "{profile:?}");
    }
}

#[test]
fn mixed_type_index_matches_native_class_insertion_phases() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let result = mixed_plan(profile);
        let index = TypeIndex::parse(
            &inflate(
                &result
                    .params
                    .iter()
                    .find(|row| row.name == rows::TYPE_INDEX)
                    .unwrap()
                    .bytes,
            )
            .unwrap(),
        )
        .unwrap();
        let actual = index
            .sections
            .iter()
            .map(|section| section.class.as_str())
            .collect::<Vec<_>>();
        // The mixed native register/sequence/chart cohort distinguishes the
        // otherwise ambiguous adjacent Sequence and IR insertion phases.
        let insertion = [
            0, 1, 2, 3, 5, 4, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28,
        ]
        .into_iter()
        .map(|index| TYPE_CLASS_IDS[index])
        .filter(|kind| actual.contains(kind))
        .collect::<Vec<_>>();
        assert_eq!(insertion.len(), actual.len());
        assert!(
            actual.len() >= 15,
            "mixed fixture must exercise hash-table growth"
        );
        assert_eq!(
            actual,
            iteration_order(insertion).unwrap(),
            "{profile:?}: native class insertion phases"
        );
    }
}

#[test]
fn mixed_help_properties_match_native_first_property_phases() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let result = mixed_plan(profile);
        let get = |key: &str| {
            inflate(
                &result
                    .params
                    .iter()
                    .find(|row| row.name == key)
                    .unwrap()
                    .bytes,
            )
            .unwrap()
        };
        let help = HelpProps::parse(&get(rows::HELP_PROPS)).unwrap();
        let registry = ibcmd_restructure_engine::si::parse(&get(rows::REGISTRY)).unwrap();
        let by_key = help
            .entries
            .iter()
            .map(|entry| (entry.key.as_str(), entry))
            .collect::<BTreeMap<_, _>>();
        let mut groups = BTreeMap::<&str, Vec<&str>>::new();
        for record in &registry.records {
            let Some(entry) = by_key.get(record.uuid.as_str()) else {
                continue;
            };
            let props = entry
                .props
                .iter()
                .map(|(key, _)| key.as_str())
                .collect::<Vec<_>>();
            if props.iter().all(|key| matches!(*key, "23" | "24")) {
                continue;
            }
            let kind = kind_of_class(&registry.classes[record.kind]);
            let phase = match (kind, props.as_slice()) {
                (Some("Enum"), _) if !props.contains(&"10") => "DeferredEnum",
                (Some("Task"), _) if props.contains(&"18") => "InverseTask",
                (None, _) if props.contains(&"16") => "OwnedForm",
                (Some(kind), _) => kind,
                _ => "Other",
            };
            groups.entry(phase).or_default().push(record.uuid.as_str());
        }
        assert!(
            groups.contains_key("DeferredEnum"),
            "fixture needs a Ref-only Enum"
        );
        assert_eq!(
            groups["InverseTask"].len(),
            2,
            "both inverse-link ownership shapes"
        );
        assert!(
            !groups.contains_key("Other"),
            "all measured owner phases are explicit"
        );
        let phases = [
            "Catalog",
            "Document",
            "Enum",
            "DataProcessor",
            "Report",
            "ChartOfCharacteristicTypes",
            "InformationRegister",
            "CommonForm",
            "DeferredEnum",
            "InverseTask",
            "Subsystem",
            "ExchangePlan",
            "CommandGroup",
            "OwnedForm",
            "ChartOfAccounts",
            "ChartOfCalculationTypes",
            "BusinessProcess",
            "Task",
        ];
        let mut insertion = Vec::new();
        for phase in phases {
            insertion.extend(groups.remove(phase).unwrap_or_default());
        }
        assert!(groups.is_empty(), "unmapped test help phase: {groups:?}");
        let nil = ibcmd_restructure::brace::NIL_UUID;
        let global = by_key[nil];
        // Independently consume the observed global dependency-order lists;
        // type IDs precede the nil entry and newly introduced use owners
        // follow it. Do not reorder the dependency properties themselves.
        let ids = |key: &str| {
            let value = global
                .props
                .iter()
                .find(|(property, _)| property == key)
                .unwrap()
                .1
                .as_list()
                .unwrap();
            value[2].as_list().unwrap()[2..]
                .iter()
                .map(|member| {
                    member.as_list().unwrap()[2].as_list().unwrap()[1]
                        .as_atom()
                        .unwrap()
                })
                .collect::<Vec<_>>()
        };
        insertion.extend(ids("23"));
        insertion.push(nil);
        for key in ids("24") {
            if !insertion.contains(&key) {
                insertion.push(key);
            }
        }
        assert_eq!(insertion.len(), help.entries.len());
        let expected = iteration_order(insertion).unwrap();
        let actual = help
            .entries
            .iter()
            .map(|entry| entry.key.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            actual, expected,
            "{profile:?}: native first-property phases"
        );
    }
}
