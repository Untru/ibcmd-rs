//! Declarative role-right vocabulary for stored 1C `Role` rights blobs:
//! right UUID <-> `Rights.xml` names, nested reference families, and
//! standard-attribute / standard-tabular-section slot tables.

use std::collections::HashMap;
use std::sync::LazyLock;

pub const ROLE_RIGHTS_STANDARD_ATTRIBUTE_FAMILY: &str = "03f171e8-326f-41c6-9fa5-932a0b12cddf";
pub const ROLE_RIGHTS_STANDARD_TABULAR_SECTION_FAMILY: &str =
    "28db313d-dbc2-4b83-8c4a-d2aeee708062";
pub const ROLE_RIGHTS_EXT_DIMENSION_FAMILY: &str = "91162600-3161-4326-89a0-4a7cecd5092a";
pub const ROLE_RIGHTS_EXT_DIMENSION_TYPE_FAMILY: &str = "b3b48b29-d652-47ab-9d21-7e06768c31b5";

fn role_rights_slot_candidates() -> impl Iterator<Item = isize> {
    (-120..=-1).rev().chain(std::iter::once(-60003))
}

pub fn role_standard_attribute_slot(kind: &str, name: &str) -> Option<(isize, usize)> {
    unique_slot(role_rights_slot_candidates(), |slot| {
        role_standard_attribute_descriptor(kind, slot, None)
            .filter(|(candidate, _)| *candidate == name)
            .map(|(_, order)| order)
    })
}

/// Restriction fields can name DataVersion without assigning it a position
/// among the document's nested standard-attribute rights.
pub fn restriction_standard_attribute(kind: &str, slot: isize) -> Option<&'static str> {
    match (kind, slot) {
        ("Document", -6) => Some("DataVersion"),
        (_, 0..) => None,
        _ => role_standard_attribute_descriptor(kind, slot, None).map(|(name, _)| name),
    }
}

pub fn restriction_standard_attribute_slot(kind: &str, name: &str) -> Option<isize> {
    unique_slot(role_rights_slot_candidates(), |slot| {
        restriction_standard_attribute(kind, slot).filter(|candidate| *candidate == name)
    })
    .map(|(slot, _)| slot)
}

pub fn role_standard_tabular_section_slot(kind: &str, name: &str) -> Option<(isize, usize)> {
    unique_slot(role_rights_slot_candidates(), |slot| {
        role_standard_tabular_section(kind, slot)
            .filter(|(candidate, _)| *candidate == name)
            .map(|(_, order)| order)
    })
}

pub fn role_standard_tabular_section_attribute_slot(
    kind: &str,
    name: &str,
) -> Option<(isize, usize)> {
    unique_slot(role_rights_slot_candidates(), |slot| {
        role_standard_tabular_section_attribute(kind, slot)
            .filter(|(candidate, _)| *candidate == name)
            .map(|(_, position)| position)
    })
}

fn unique_slot<T>(
    candidates: impl Iterator<Item = isize>,
    matches: impl Fn(isize) -> Option<T>,
) -> Option<(isize, T)> {
    let mut found = None;
    for slot in candidates {
        if let Some(value) = matches(slot) {
            if found.is_some() {
                return None;
            }
            found = Some((slot, value));
        }
    }
    found
}

pub fn role_standard_tabular_section(kind: &str, slot: isize) -> Option<(&'static str, usize)> {
    match (kind, slot) {
        ("ChartOfAccounts", -12) => Some(("ExtDimensionTypes", 3)),
        ("ChartOfCalculationTypes", -30) => Some(("LeadingCalculationTypes", 1)),
        ("ChartOfCalculationTypes", -20) => Some(("DisplacingCalculationTypes", 5)),
        ("ChartOfCalculationTypes", -10) => Some(("BaseCalculationTypes", 10)),
        _ => None,
    }
}

pub fn role_standard_tabular_section_attribute(
    kind: &str,
    slot: isize,
) -> Option<(&'static str, usize)> {
    match (kind, slot) {
        ("ChartOfAccounts", -15) => Some(("TurnoversOnly", 1)),
        ("ChartOfAccounts", -14) => Some(("Predefined", 2)),
        ("ChartOfAccounts", -13) => Some(("ExtDimensionType", 3)),
        ("ChartOfAccounts", -12) => Some(("LineNumber", 4)),
        ("ChartOfCalculationTypes", -102) => Some(("Predefined", 1)),
        ("ChartOfCalculationTypes", -101) => Some(("CalculationType", 2)),
        ("ChartOfCalculationTypes", -100) => Some(("LineNumber", 3)),
        _ => None,
    }
}

pub fn role_standard_attribute_descriptor(
    kind: &str,
    slot: isize,
    slot_index: Option<usize>,
) -> Option<(&'static str, usize)> {
    match kind {
        "Catalog" => match slot {
            -13 => Some(("PredefinedDataName", 1)),
            -10 => Some(("Predefined", 2)),
            -8 => Some(("Ref", 3)),
            -7 => Some(("DeletionMark", 4)),
            -6 => Some(("IsFolder", 5)),
            -5 => Some(("Owner", 6)),
            -4 => Some(("Parent", 7)),
            -3 => Some(("Description", 8)),
            -2 => Some(("Code", 9)),
            _ => [
                ("PredefinedDataName", 1),
                ("Predefined", 2),
                ("Ref", 3),
                ("DeletionMark", 4),
                ("IsFolder", 5),
                ("Owner", 6),
                ("Parent", 7),
                ("Description", 8),
                ("Code", 9),
            ]
            .get(slot_index?)
            .copied(),
        },
        "ChartOfCharacteristicTypes" => match slot {
            -14 => Some(("PredefinedDataName", 1)),
            -11 => Some(("ValueType", 2)),
            -9 => Some(("Description", 3)),
            -8 => Some(("Code", 4)),
            -7 => Some(("IsFolder", 5)),
            -6 => Some(("Parent", 6)),
            -5 => Some(("Predefined", 7)),
            -4 => Some(("DeletionMark", 8)),
            -2 => Some(("Ref", 9)),
            _ => [
                ("PredefinedDataName", 1),
                ("ValueType", 2),
                ("Description", 3),
                ("Code", 4),
                ("IsFolder", 5),
                ("Parent", 6),
                ("Predefined", 7),
                ("DeletionMark", 8),
                ("Ref", 9),
            ]
            .get(slot_index?)
            .copied(),
        },
        "Document" => slot_index
            .and_then(|index| {
                [
                    ("Posted", 1),
                    ("Ref", 2),
                    ("DeletionMark", 3),
                    ("Date", 4),
                    ("Number", 5),
                ]
                .get(index)
                .copied()
            })
            .or(match slot {
                -7 => Some(("Posted", 1)),
                -5 => Some(("Ref", 2)),
                -4 => Some(("DeletionMark", 3)),
                -3 => Some(("Date", 4)),
                -2 => Some(("Number", 5)),
                _ => None,
            }),
        "ExchangePlan" => match slot {
            -14 => Some(("ExchangeDate", 1)),
            -13 => Some(("ThisNode", 2)),
            -10 => Some(("ReceivedNo", 3)),
            -9 => Some(("SentNo", 4)),
            -6 => Some(("Ref", 5)),
            -4 => Some(("DeletionMark", 6)),
            -3 => Some(("Description", 7)),
            -2 => Some(("Code", 8)),
            _ => [
                ("ExchangeDate", 1),
                ("ThisNode", 2),
                ("ReceivedNo", 3),
                ("SentNo", 4),
                ("Ref", 5),
                ("DeletionMark", 6),
                ("Description", 7),
                ("Code", 8),
            ]
            .get(slot_index?)
            .copied(),
        },
        "AccumulationRegister" => match slot {
            -9 => Some(("RecordType", 1)),
            0 | -5 => Some(("Active", 2)),
            1 | -2 => Some(("Period", 5)),
            2 | -3 => Some(("Recorder", 4)),
            3 | -4 => Some(("LineNumber", 3)),
            _ => None,
        },
        "AccountingRegister" => match slot {
            -10 => Some(("Account", 1)),
            -9 => Some(("RecordType", 2)),
            0 | -5 => Some(("Active", 3)),
            3 | -4 => Some(("LineNumber", 4)),
            2 | -3 => Some(("Recorder", 5)),
            1 | -2 => Some(("Period", 6)),
            _ => None,
        },
        "InformationRegister" => match slot {
            0 | -5 => Some(("Active", 1)),
            1 | -2 => Some(("Period", 4)),
            2 | -3 => Some(("Recorder", 3)),
            3 | -4 => Some(("LineNumber", 2)),
            _ => None,
        },
        "CalculationRegister" => match slot {
            -13 => Some(("RegistrationPeriod", 1)),
            -11 => Some(("ReversingEntry", 2)),
            -10 => Some(("Active", 3)),
            -9 => Some(("EndOfBasePeriod", 4)),
            -8 => Some(("BegOfBasePeriod", 5)),
            -7 => Some(("EndOfActionPeriod", 6)),
            -6 => Some(("BegOfActionPeriod", 7)),
            -5 => Some(("ActionPeriod", 8)),
            -4 => Some(("CalculationType", 9)),
            -3 => Some(("LineNumber", 10)),
            -2 => Some(("Recorder", 11)),
            _ => None,
        },
        "BusinessProcess" => match slot {
            -9 => Some(("Started", 1)),
            -8 => Some(("HeadTask", 2)),
            -7 => Some(("Completed", 3)),
            -5 => Some(("Ref", 4)),
            -4 => Some(("DeletionMark", 5)),
            -3 => Some(("Date", 6)),
            -2 => Some(("Number", 7)),
            _ => None,
        },
        "ChartOfCalculationTypes" => match slot {
            -11 => Some(("PredefinedDataName", 9)),
            -8 => Some(("Predefined", 14)),
            -6 => Some(("Ref", 15)),
            -5 => Some(("DeletionMark", 16)),
            -4 => Some(("ActionPeriodIsBasic", 17)),
            -3 => Some(("Description", 18)),
            -2 => Some(("Code", 19)),
            _ => None,
        },
        "DocumentJournal" => match slot {
            -60003 => Some(("Type", 1)),
            -101 => Some(("Ref", 2)),
            -100 => Some(("Date", 3)),
            -7 => Some(("Posted", 4)),
            -4 => Some(("DeletionMark", 5)),
            -2 => Some(("Number", 6)),
            _ => None,
        },
        "Task" => match slot {
            -10 => Some(("Executed", 1)),
            -9 => Some(("Description", 2)),
            -8 => Some(("RoutePoint", 3)),
            -7 => Some(("BusinessProcess", 4)),
            -5 => Some(("Ref", 5)),
            -4 => Some(("DeletionMark", 6)),
            -3 => Some(("Date", 7)),
            -2 => Some(("Number", 8)),
            _ => None,
        },
        "ChartOfAccounts" => match slot {
            -28 => Some(("PredefinedDataName", 1)),
            -17 => Some(("Order", 2)),
            -11 => Some(("OffBalance", 8)),
            -10 => Some(("Type", 9)),
            -8 => Some(("Description", 10)),
            -7 => Some(("Code", 11)),
            -6 => Some(("Parent", 12)),
            -5 => Some(("Predefined", 13)),
            -4 => Some(("DeletionMark", 14)),
            -2 => Some(("Ref", 15)),
            _ => None,
        },
        _ => None,
    }
}

pub fn core_role_right_name(uuid: &str) -> Option<&'static str> {
    ROLE_RIGHT_NAMES_BY_UUID.get(uuid).copied()
}

pub fn core_role_right_uuid(name: &str) -> Option<&'static str> {
    ROLE_RIGHT_UUIDS_BY_NAME.get(name).copied()
}

/// Dependent denials stored after the explicit rights of a restricted
/// register. Only the measured prefixes have an unambiguous append order.
pub fn register_dependent_denials(
    kind: &str,
    rights: &[(&str, bool)],
) -> impl Iterator<Item = &'static str> {
    const HISTORY: &[&str] = &[
        "ReadDataHistory",
        "ReadDataHistoryOfMissingData",
        "UpdateDataHistory",
        "UpdateDataHistoryOfMissingData",
        "UpdateDataHistoryVersionComment",
        "ViewDataHistory",
        "EditDataHistoryVersionComment",
        "SwitchToDataHistoryVersion",
    ];
    let (missing, read_denied): (&[&str], bool) = match (kind, rights) {
        ("InformationRegister" | "AccumulationRegister", [("Read", false)]) => {
            (&["Update", "View", "Edit"], true)
        }
        ("InformationRegister" | "AccumulationRegister", [("Read", false), ("Update", false)]) => {
            (&["View", "Edit"], true)
        }
        (
            "InformationRegister" | "AccumulationRegister",
            [("Update", false)]
            | [("Read", true), ("Update", false)]
            | [("Read", true), ("Update", false), ("View", true)],
        ) => (&["Edit"], false),
        _ => (&[], false),
    };
    let history = if read_denied && kind == "InformationRegister" {
        HISTORY
    } else {
        &[]
    };
    missing.iter().chain(history).copied()
}

static ROLE_RIGHT_NAMES_BY_UUID: LazyLock<HashMap<&'static str, &'static str>> =
    LazyLock::new(|| ROLE_RIGHT_NAMES.iter().copied().collect());

static ROLE_RIGHT_UUIDS_BY_NAME: LazyLock<HashMap<&'static str, &'static str>> =
    LazyLock::new(|| {
        ROLE_RIGHT_NAMES
            .iter()
            .map(|(uuid, name)| (*name, *uuid))
            .collect()
    });

pub const ROLE_RIGHT_NAMES: &[(&str, &str)] = &[
    // Native 8.5.4.2145 configuration root pairs in XML 2.22 order.
    (
        "51ba8628-5990-4de9-8604-de8d39eb9ee3",
        "MainConfigurationChange",
    ),
    (
        "dda4cf6e-2683-4236-aa92-4f5cbcca27a1",
        "MainConfigurationRead",
    ),
    (
        "c5e68b78-9f70-4e1e-b125-2a438b18fa65",
        "ConfigurationExtensionsRead",
    ),
    ("f2c94373-c301-4ac6-b5ac-15b3393f0e8a", "UsersRead"),
    ("978ef320-d570-419e-bb4b-216150a956b3", "Debug"),
    ("fd05f656-7a23-43a4-8996-f480a806fb97", "ActiveUsers"),
    ("900e3c92-6e18-4874-846a-b28780b5b54c", "Administration"),
    (
        "f7c6a0bb-bca6-4cd3-9146-832971cd7073",
        "AnalyticsSystemClient",
    ),
    ("07ef4641-f7da-417a-bd75-35c40a17c2f7", "Automation"),
    (
        "3762abec-3836-446a-83ce-3e05001bca8b",
        "CollaborationSystemInfoBaseRegistration",
    ),
    (
        "399d7390-8d83-4a57-b4d7-c902c15b701f",
        "ConfigurationExtensionsAdministration",
    ),
    ("10b8ce49-ae3d-4a2e-afe7-1e3648bd59f7", "DataAdministration"),
    ("c0028105-4cc1-41ca-aef1-bfbd8fc8f8c4", "Delete"),
    ("b7bab52d-c1b1-4bd8-8276-02db08d42352", "Edit"),
    (
        "8497054a-ffd1-4ca7-bdfe-340b9ddc050a",
        "EditDataHistoryVersionComment",
    ),
    ("1c799cf9-342d-4bf7-9b6f-951a009228ce", "EventLog"),
    ("8fb221e3-0d4f-43f2-ad71-1984cad63375", "ExclusiveMode"),
    ("74fd69fa-368e-4292-956a-65eb2f9877bd", "Execute"),
    ("02119c69-f08a-4142-9426-3725d74b7719", "ExternalConnection"),
    ("499e8968-ca89-43f0-9955-8756058b1b53", "Get"),
    ("b5f861d3-d9c5-45ec-98bf-0ed4d489a351", "InputByString"),
    ("33200740-82b0-4de7-8556-d3fb25ca4328", "Insert"),
    (
        "3b869658-ebc9-49ff-9bb3-e7c59686f538",
        "InteractiveActivate",
    ),
    (
        "b0c0cbfc-f2cc-4b80-8460-5d5d7a599d9d",
        "InteractiveChangeOfPosted",
    ),
    (
        "798cf688-ad74-44fe-a464-236b49e910e0",
        "InteractiveClearDeletionMark",
    ),
    (
        "e7f9daf9-eac2-4ada-9c26-c380858f3589",
        "InteractiveClearDeletionMarkPredefinedData",
    ),
    ("b53db6ed-6e5b-4035-8d24-f10083d646ed", "InteractiveDelete"),
    (
        "fa6dbe86-856a-4ac4-b8ac-bce99f8b8b22",
        "InteractiveDeleteMarked",
    ),
    (
        "65e5f92c-40ff-4130-9652-c0e7612d0609",
        "InteractiveDeleteMarkedPredefinedData",
    ),
    (
        "013a262e-165f-4815-bdae-7a1bed6a68e4",
        "InteractiveDeletePredefinedData",
    ),
    ("fb88c756-91c9-4351-9cdf-e027879886c6", "InteractiveInsert"),
    (
        "7b8359dd-7d4e-4bcd-a61c-b4b26eae19c6",
        "InteractiveOpenExtDataProcessors",
    ),
    (
        "eb29e198-c338-4a20-a253-be6fc3dd44d9",
        "InteractiveOpenExtReports",
    ),
    ("5d167fcc-b11f-403a-9a37-1eda64c19df1", "InteractivePosting"),
    (
        "21b4742a-d335-4234-bf0f-a3074a0e31ac",
        "InteractivePostingRegular",
    ),
    (
        "d76b72ba-5388-4b7f-af64-1b351f63a1e1",
        "InteractiveSetDeletionMark",
    ),
    (
        "408c56c0-e210-4e2e-8e82-610050a08a39",
        "InteractiveSetDeletionMarkPredefinedData",
    ),
    (
        "4d0d77ec-8511-430d-bd77-8407f27bc8f4",
        "InteractiveUndoPosting",
    ),
    ("5e664189-f0ee-439c-bdc5-eb81cca41ddf", "InteractiveExecute"),
    (
        "b9b44b51-3ac9-47cd-8b5a-df51afdcceb0",
        "MainWindowModeEmbeddedWorkplace",
    ),
    (
        "818fc6c3-4691-44e3-a80c-e8d424730ead",
        "MainWindowModeFullscreenWorkplace",
    ),
    (
        "155a0b35-4343-4047-989b-d385373b063e",
        "MainWindowModeKiosk",
    ),
    (
        "d066966a-ff6a-4a41-bd68-6191cab083bc",
        "MainWindowModeNormal",
    ),
    (
        "f6168734-8b8d-4a88-ab39-ef6b51758e83",
        "MainWindowModeWorkplace",
    ),
    ("1e50809b-73ed-4935-bb77-2616c4cabdf5", "MobileClient"),
    ("31c3d4f6-7d02-4654-a14e-06aacafcb4fa", "Output"),
    ("e060de25-bffd-42fd-bb09-f3a788d65760", "Posting"),
    ("1c87578f-9e09-4ec0-a991-5629c87b1588", "Read"),
    ("64319ca1-f3d8-472e-82ce-5da233e6daaa", "ReadDataHistory"),
    (
        "1b762bf9-df7f-4255-bbe6-f7578f41368d",
        "ReadDataHistoryOfMissingData",
    ),
    ("d8682bbb-7800-4aa0-8590-d3cb11fe2a29", "SaveUserData"),
    (
        "963624dc-9b02-4c20-a3f0-015ac64c6d81",
        "SessionOSAuthenticationChange",
    ),
    (
        "669fef9d-9d4c-4333-8237-66351429d935",
        "SessionStandardAuthenticationChange",
    ),
    ("1d306db2-d97e-4b57-9b28-5d21e838cd9e", "Set"),
    (
        "aad14f33-8a70-48dd-acd1-a661fe5b4263",
        "StandardAuthenticationChange",
    ),
    ("65b6855f-85d5-4d33-ab75-be4485326dd5", "Start"),
    ("84487e82-eb6c-4c51-ae16-3a6db17e886d", "InteractiveStart"),
    (
        "479a42c0-c3e9-4ae7-bf4a-75cebc14fec4",
        "SwitchToDataHistoryVersion",
    ),
    (
        "265eec41-3ce1-4a07-bc3b-253d44c9a4f4",
        "TechnicalSpecialistMode",
    ),
    ("29da0973-3b85-40e5-89da-bce02dbab08e", "ThickClient"),
    ("3c00c6ee-844e-4620-85e4-671e72f114d9", "ThinClient"),
    ("24abfe06-289a-48c5-8bb4-032c733e45c5", "TotalsControl"),
    ("f55a8f7f-2c65-404f-b530-093d9006adba", "UndoPosting"),
    ("287b74b8-3a66-4a76-ba27-4f1f6a93770e", "Update"),
    (
        "4d87a22d-ca7f-40ba-a367-a4eae62f4a7f",
        "UpdateDataBaseConfiguration",
    ),
    ("b162ff57-0296-483e-9af8-dc37576802cb", "UpdateDataHistory"),
    (
        "c4ab1331-e58d-4a46-ad2e-fe6d80b72aa4",
        "UpdateDataHistoryOfMissingData",
    ),
    (
        "a679c969-8ea1-4b8b-9e61-8a414ba448f4",
        "UpdateDataHistorySettings",
    ),
    (
        "5b3ea0e2-fdb9-41f6-bf6c-25747906b4cb",
        "UpdateDataHistoryVersionComment",
    ),
    ("c6de80da-a4f7-4ce9-bbeb-0b00ea564ec1", "Use"),
    ("aa6448f2-be0f-42ea-ba26-1af7f52b5b65", "View"),
    ("9342b152-a7ae-4c79-9b7b-f4f028a36479", "ViewDataHistory"),
    ("bd33c881-192c-4ef7-a51d-b146e38c5078", "WebClient"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_denials_stop_at_explicit_or_unmeasured_rights() {
        let missing = |kind: &str, rights: &[(&str, bool)]| {
            register_dependent_denials(kind, rights).collect::<Vec<_>>()
        };
        let register = "AccumulationRegister";
        let both = [("Read", false), ("Update", false)];
        assert_eq!(missing(register, &both), ["View", "Edit"]);
        assert!(missing("Catalog", &both).is_empty());
        let update = [("Read", true), ("Update", false), ("View", true)];
        assert_eq!(missing(register, &update), ["Edit"]);
        for kind in ["InformationRegister", "AccumulationRegister"] {
            assert_eq!(
                missing(kind, &[("Read", true), ("Update", false)]),
                ["Edit"]
            );
        }
        let mut explicit = update.to_vec();
        explicit.push(("Edit", true));
        assert!(missing(register, &explicit).is_empty());
    }

    #[test]
    fn right_names_and_uuids_answer_each_other() {
        let uuids = ROLE_RIGHT_NAMES
            .iter()
            .map(|(uuid, _)| *uuid)
            .collect::<std::collections::BTreeSet<_>>();
        let names = ROLE_RIGHT_NAMES
            .iter()
            .map(|(_, name)| *name)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(uuids.len(), ROLE_RIGHT_NAMES.len());
        assert_eq!(names.len(), ROLE_RIGHT_NAMES.len());
        for (uuid, name) in ROLE_RIGHT_NAMES {
            assert_eq!(core_role_right_name(uuid), Some(*name), "{uuid}");
            assert_eq!(core_role_right_uuid(name), Some(*uuid), "{name}");
        }
        assert_eq!(
            core_role_right_name("00000000-0000-0000-0000-000000000000"),
            None
        );
        assert_eq!(core_role_right_uuid("NoSuchRight"), None);
    }

    #[test]
    fn document_data_version_is_a_restriction_field_only() {
        assert_eq!(
            restriction_standard_attribute("Document", -6),
            Some("DataVersion")
        );
        assert_eq!(
            restriction_standard_attribute_slot("Document", "DataVersion"),
            Some(-6)
        );
        assert!(role_standard_attribute_descriptor("Document", -6, None).is_none());
        assert!(role_standard_attribute_slot("Document", "DataVersion").is_none());
        assert_eq!(
            restriction_standard_attribute("Catalog", -6),
            Some("IsFolder")
        );
        assert!(restriction_standard_attribute_slot("Catalog", "DataVersion").is_none());
        assert!(restriction_standard_attribute("AccumulationRegister", 0).is_none());
    }

    #[test]
    fn slot_lookups_invert_the_slot_tables() {
        assert_eq!(
            role_standard_attribute_slot("Catalog", "Owner"),
            Some((-5, 6))
        );
        assert_eq!(
            role_standard_attribute_descriptor("Catalog", -5, None),
            Some(("Owner", 6))
        );
        assert_eq!(
            role_standard_attribute_slot("ChartOfAccounts", "OffBalance"),
            Some((-11, 8))
        );
        assert_eq!(
            role_standard_attribute_slot("Catalog", "NoSuchAttribute"),
            None
        );
        assert_eq!(
            role_standard_tabular_section_slot("ChartOfAccounts", "ExtDimensionTypes"),
            Some((-12, 3))
        );
        assert_eq!(
            role_standard_tabular_section_slot("ChartOfCalculationTypes", "BaseCalculationTypes"),
            Some((-10, 10))
        );
        assert_eq!(
            role_standard_tabular_section_attribute_slot("ChartOfCalculationTypes", "LineNumber"),
            Some((-100, 3))
        );
        assert_eq!(
            role_standard_tabular_section_attribute_slot("ChartOfAccounts", "LineNumber"),
            Some((-12, 4))
        );
        assert_eq!(
            role_standard_tabular_section_slot("Catalog", "ExtDimensionTypes"),
            None
        );
    }
}
