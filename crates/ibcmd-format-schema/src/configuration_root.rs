//! Single declarative source of truth for Configuration root row sections,
//! top-level metadata class UUIDs, owned collection class UUIDs, and
//! register/command list markers.
//!
//! Replaces 3-4x copy-pasted 48-entry class UUID tables across
//! `ibcmd-metadata-model`, `ibcmd-restructure-engine`, and `ibcmd-dump`.

/// First atom of a Configuration descriptor, before the identity and section count.
pub const ROOT_ENVELOPE_TAG: &str = "2";
/// Tag, identity, section count and footer around the variable set of sections.
pub const ROOT_NON_SECTION_FIELDS: usize = 4;

/// Queue metadata class UUID introduced in 1C:Enterprise 8.5.4 (V79 properties section).
pub const QUEUE_CLASS_ID: &str = "c2d63c52-1e2e-45af-bb2d-490d6cf869bf";
/// Legacy alias kept for compatibility with callers referencing the 8.5.4 slot.
pub const V79_EMPTY_SLOT: &str = QUEUE_CLASS_ID;
pub const V79_OPTION_CLASS: &str = "6a4b6382-60b7-4dee-8a24-9c72c8bf7b98";
pub const V79_OPTION_KEYS: [i64; 4] = [103, 102, 101, 100];

pub const WEBSOCKET_CLIENT_CLASS_ID: &str = "a7641777-7813-45c6-96ef-9d51587a6ac6";
pub const CATALOG_CLASS_ID: &str = "cf4abea6-37b2-11d4-940f-008048da11f9";
pub const DOCUMENT_CLASS_ID: &str = "061d872a-5787-460e-95ac-ed74ea3a3e84";

/// Class UUID of Configuration section 1 (holds configuration properties and module group).
pub const MODULE_GROUP_CLASS_ID: &str = "9cd510cd-abfc-11d4-9434-004095e12fc7";
pub const USE_PURPOSE_CLASS_ID: &str = "1708fdaa-cbce-4289-b373-07a5a74bee91";
pub const PERMISSION_CLASS_ID: &str = "e4c53f94-e5f7-4a34-8c10-218bd811cae1";
pub const SHARE_REQUEST_TYPE_CLASS_ID: &str = "f251d17e-94e0-4f9b-974e-d642cf9cb6e4";

/// When a Configuration root-section slot appears in stored row shapes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootSlotSince {
    Always,
    V68,
    V76,
    V79,
}

/// Wrapper shape of one Configuration root section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootSectionWrapper {
    Properties,
    Directory,
    Zero,
    Direct,
}

/// One metadata-class slot inside a Configuration root section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RootSlotSpec {
    pub class_id: &'static str,
    pub kind: Option<&'static str>,
    pub since: RootSlotSince,
}

/// One of the seven sections of the Configuration root row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RootSectionSpec {
    pub class_id: &'static str,
    pub wrapper: RootSectionWrapper,
    pub slots: &'static [RootSlotSpec],
}

const fn slot(class_id: &'static str, kind: &'static str) -> RootSlotSpec {
    RootSlotSpec {
        class_id,
        kind: Some(kind),
        since: RootSlotSince::Always,
    }
}

pub const SECTION_1_SLOTS: &[RootSlotSpec] = &[
    slot("09736b02-9cac-4e3f-b4f7-d3e9576ab948", "Role"),
    slot("0c89c792-16c3-11d5-b96b-0050bae0a95d", "CommonTemplate"),
    slot("0fe48980-252d-11d6-a3c7-0050bae0a776", "CommonModule"),
    slot("0fffc09c-8f4c-47cc-b41c-8d5c5a221d79", "HTTPService"),
    RootSlotSpec {
        class_id: "102f6202-43fa-40b0-8898-acd3876daacb",
        kind: Some("PaletteColor"),
        since: RootSlotSince::V76,
    },
    slot("11bdaf85-d5ad-4d91-bb24-aa0eee139052", "ScheduledJob"),
    slot("15794563-ccec-41f6-a83c-ec5f7b9a5bc1", "CommonAttribute"),
    slot("24c43748-c938-45d0-8d14-01424a72b11e", "SessionParameter"),
    slot(
        "30d554db-541e-4f62-8970-a1c6dcfeb2bc",
        "FunctionalOptionsParameter",
    ),
    slot("37f2fa9a-b276-11d4-9435-004095e12fc7", "Subsystem"),
    slot("39bddf6a-0c3c-452b-921c-d99cfa1c2f1b", "Interface"),
    slot("3e5404af-6ef8-4c73-ad11-91bd2dfac4c8", "Style"),
    slot("3e7bfcc0-067d-11d6-a3c7-0050bae0a776", "FilterCriterion"),
    slot("46b4cd97-fd13-4eaa-aba2-3bddd7699218", "SettingsStorage"),
    slot("4e828da6-0f44-4b5b-b1c0-a2b3cfe7bdcc", "EventSubscription"),
    slot("58848766-36ea-4076-8800-e91eb49590d7", "StyleItem"),
    slot("6e6dc072-b7ac-41e7-8f88-278d25b6da2a", "Bot"),
    slot("7dcd43d9-aca5-4926-b549-1842e6a4e8cf", "CommonPicture"),
    slot("857c4a91-e5f4-4fac-86ec-787626f1c108", "ExchangePlan"),
    slot("8657032e-7740-4e1d-a3ba-5dd6e8afb78f", "WebService"),
    slot("9cd510ce-abfc-11d4-9434-004095e12fc7", "Language"),
    RootSlotSpec {
        class_id: WEBSOCKET_CLIENT_CLASS_ID,
        kind: Some("WebSocketClient"),
        since: RootSlotSince::V68,
    },
    slot("af547940-3268-434f-a3e7-e47d6d2638c3", "FunctionalOption"),
    slot("c045099e-13b9-4fb6-9d50-fca00202971e", "DefinedType"),
    RootSlotSpec {
        class_id: QUEUE_CLASS_ID,
        kind: Some("Queue"),
        since: RootSlotSince::V79,
    },
    slot("cc9df798-7c94-4616-97d2-7aa0b7bc515e", "XDTOPackage"),
    slot("d26096fb-7a5d-4df9-af63-47d04771fa9b", "WSReference"),
];

pub const SECTION_2_SLOTS: &[RootSlotSpec] = &[
    slot("0195e80c-b157-11d4-9435-004095e12fc7", "Constant"),
    slot(DOCUMENT_CLASS_ID, "Document"),
    slot("07ee8426-87f1-11d5-b99c-0050bae0a95d", "CommonForm"),
    slot(
        "13134201-f60b-11d5-a3c7-0050bae0a776",
        "InformationRegister",
    ),
    slot("1c57eabe-7349-44b3-b1de-ebfeab67b47d", "CommandGroup"),
    slot("2f1a5187-fb0e-4b05-9489-dc5dd6412348", "CommonCommand"),
    slot("36a8e346-9aaa-4af9-bdbd-83be3c177977", "DocumentNumerator"),
    slot("4612bd75-71b7-4a5c-8cc5-2b0b65f9fa0d", "DocumentJournal"),
    slot("631b75a0-29e2-11d6-a3c7-0050bae0a776", "Report"),
    slot(
        "82a1b659-b220-4d94-a9bd-14d757b95a48",
        "ChartOfCharacteristicTypes",
    ),
    slot(
        "b64d9a40-1642-11d6-a3c7-0050bae0a776",
        "AccumulationRegister",
    ),
    slot("bc587f20-35d9-11d6-a3c7-0050bae0a776", "Sequence"),
    slot("bf845118-327b-4682-b5c6-285d2a0eb296", "DataProcessor"),
    slot(CATALOG_CLASS_ID, "Catalog"),
    slot("f6a80749-5ad7-400b-8519-39dc5dff2542", "Enum"),
];

pub const SECTION_3_SLOTS: &[RootSlotSpec] = &[
    slot("238e7e88-3c5f-48b2-8a3b-81ebbecb20ed", "ChartOfAccounts"),
    slot("2deed9b8-0056-4ffe-a473-c20a6c32a0bc", "AccountingRegister"),
];

pub const SECTION_4_SLOTS: &[RootSlotSpec] = &[
    slot(
        "30b100d6-b29f-47ac-aec7-cb8ca8a54767",
        "ChartOfCalculationTypes",
    ),
    slot(
        "f2de87a8-64e5-45eb-a22d-b3aedab050e7",
        "CalculationRegister",
    ),
];

pub const SECTION_5_SLOTS: &[RootSlotSpec] = &[
    slot("3e63355c-1378-4953-be9b-1deb5fb6bec5", "Task"),
    slot("fcd3404e-1523-48ce-9bc0-ecdb822684a1", "BusinessProcess"),
];

pub const SECTION_6_SLOTS: &[RootSlotSpec] = &[slot(
    "5274d9fc-9c3a-4a71-8f5e-a0db8ab23de5",
    "ExternalDataSource",
)];

pub const SECTION_7_SLOTS: &[RootSlotSpec] = &[slot(
    "bf3420b0-f6f9-41a0-b83a-fe9d4ab0b65d",
    "IntegrationService",
)];

pub const ROOT_SECTIONS: [RootSectionSpec; 7] = [
    RootSectionSpec {
        class_id: MODULE_GROUP_CLASS_ID,
        wrapper: RootSectionWrapper::Properties,
        slots: SECTION_1_SLOTS,
    },
    RootSectionSpec {
        class_id: "9fcd25a0-4822-11d4-9414-008048da11f9",
        wrapper: RootSectionWrapper::Directory,
        slots: SECTION_2_SLOTS,
    },
    RootSectionSpec {
        class_id: "e3687481-0a87-462c-a166-9f34594f9bba",
        wrapper: RootSectionWrapper::Zero,
        slots: SECTION_3_SLOTS,
    },
    RootSectionSpec {
        class_id: "9de14907-ec23-4a07-96f0-85521cb6b53b",
        wrapper: RootSectionWrapper::Direct,
        slots: SECTION_4_SLOTS,
    },
    RootSectionSpec {
        class_id: "51f2d5d8-ea4d-4064-8892-82951750031e",
        wrapper: RootSectionWrapper::Zero,
        slots: SECTION_5_SLOTS,
    },
    RootSectionSpec {
        class_id: "e68182ea-4237-4383-967f-90c1e3370bc7",
        wrapper: RootSectionWrapper::Direct,
        slots: SECTION_6_SLOTS,
    },
    RootSectionSpec {
        class_id: "fb282519-d103-4dd3-bc12-cb271d631dfc",
        wrapper: RootSectionWrapper::Direct,
        slots: SECTION_7_SLOTS,
    },
];

/// Every `(class_uuid, kind)` across all 7 Configuration root sections (49 entries).
pub const ROOT_CLASSES: &[(&str, &str)] = &[
    ("2deed9b8-0056-4ffe-a473-c20a6c32a0bc", "AccountingRegister"),
    (
        "b64d9a40-1642-11d6-a3c7-0050bae0a776",
        "AccumulationRegister",
    ),
    ("6e6dc072-b7ac-41e7-8f88-278d25b6da2a", "Bot"),
    ("fcd3404e-1523-48ce-9bc0-ecdb822684a1", "BusinessProcess"),
    (
        "f2de87a8-64e5-45eb-a22d-b3aedab050e7",
        "CalculationRegister",
    ),
    (CATALOG_CLASS_ID, "Catalog"),
    ("238e7e88-3c5f-48b2-8a3b-81ebbecb20ed", "ChartOfAccounts"),
    (
        "30b100d6-b29f-47ac-aec7-cb8ca8a54767",
        "ChartOfCalculationTypes",
    ),
    (
        "82a1b659-b220-4d94-a9bd-14d757b95a48",
        "ChartOfCharacteristicTypes",
    ),
    ("1c57eabe-7349-44b3-b1de-ebfeab67b47d", "CommandGroup"),
    ("15794563-ccec-41f6-a83c-ec5f7b9a5bc1", "CommonAttribute"),
    ("2f1a5187-fb0e-4b05-9489-dc5dd6412348", "CommonCommand"),
    ("07ee8426-87f1-11d5-b99c-0050bae0a95d", "CommonForm"),
    ("0fe48980-252d-11d6-a3c7-0050bae0a776", "CommonModule"),
    ("7dcd43d9-aca5-4926-b549-1842e6a4e8cf", "CommonPicture"),
    ("0c89c792-16c3-11d5-b96b-0050bae0a95d", "CommonTemplate"),
    ("0195e80c-b157-11d4-9435-004095e12fc7", "Constant"),
    ("bf845118-327b-4682-b5c6-285d2a0eb296", "DataProcessor"),
    ("c045099e-13b9-4fb6-9d50-fca00202971e", "DefinedType"),
    (DOCUMENT_CLASS_ID, "Document"),
    ("4612bd75-71b7-4a5c-8cc5-2b0b65f9fa0d", "DocumentJournal"),
    ("36a8e346-9aaa-4af9-bdbd-83be3c177977", "DocumentNumerator"),
    ("f6a80749-5ad7-400b-8519-39dc5dff2542", "Enum"),
    ("4e828da6-0f44-4b5b-b1c0-a2b3cfe7bdcc", "EventSubscription"),
    ("857c4a91-e5f4-4fac-86ec-787626f1c108", "ExchangePlan"),
    ("5274d9fc-9c3a-4a71-8f5e-a0db8ab23de5", "ExternalDataSource"),
    ("3e7bfcc0-067d-11d6-a3c7-0050bae0a776", "FilterCriterion"),
    ("af547940-3268-434f-a3e7-e47d6d2638c3", "FunctionalOption"),
    (
        "30d554db-541e-4f62-8970-a1c6dcfeb2bc",
        "FunctionalOptionsParameter",
    ),
    ("0fffc09c-8f4c-47cc-b41c-8d5c5a221d79", "HTTPService"),
    (
        "13134201-f60b-11d5-a3c7-0050bae0a776",
        "InformationRegister",
    ),
    ("bf3420b0-f6f9-41a0-b83a-fe9d4ab0b65d", "IntegrationService"),
    ("39bddf6a-0c3c-452b-921c-d99cfa1c2f1b", "Interface"),
    ("9cd510ce-abfc-11d4-9434-004095e12fc7", "Language"),
    ("102f6202-43fa-40b0-8898-acd3876daacb", "PaletteColor"),
    (QUEUE_CLASS_ID, "Queue"),
    ("631b75a0-29e2-11d6-a3c7-0050bae0a776", "Report"),
    ("09736b02-9cac-4e3f-b4f7-d3e9576ab948", "Role"),
    ("11bdaf85-d5ad-4d91-bb24-aa0eee139052", "ScheduledJob"),
    ("bc587f20-35d9-11d6-a3c7-0050bae0a776", "Sequence"),
    ("24c43748-c938-45d0-8d14-01424a72b11e", "SessionParameter"),
    ("46b4cd97-fd13-4eaa-aba2-3bddd7699218", "SettingsStorage"),
    ("3e5404af-6ef8-4c73-ad11-91bd2dfac4c8", "Style"),
    ("58848766-36ea-4076-8800-e91eb49590d7", "StyleItem"),
    ("37f2fa9a-b276-11d4-9435-004095e12fc7", "Subsystem"),
    ("3e63355c-1378-4953-be9b-1deb5fb6bec5", "Task"),
    ("d26096fb-7a5d-4df9-af63-47d04771fa9b", "WSReference"),
    ("8657032e-7740-4e1d-a3ba-5dd6e8afb78f", "WebService"),
    (WEBSOCKET_CLIENT_CLASS_ID, "WebSocketClient"),
    ("cc9df798-7c94-4616-97d2-7aa0b7bc515e", "XDTOPackage"),
];

/// Looks up the metadata kind for a Configuration root class UUID (ASCII case-insensitive).
pub fn root_class_kind(class_id: &str) -> Option<&'static str> {
    ROOT_CLASSES
        .iter()
        .find(|(class, _)| class.eq_ignore_ascii_case(class_id))
        .map(|(_, kind)| *kind)
}

/// Owned object collection class UUIDs inside owner descriptor rows.
pub const OWNED_CLASSES: &[(&str, &str)] = &[
    ("3daea016-69b7-4ed4-9453-127911372fe6", "Template"),
    ("37f2fa9a-b276-11d4-9435-004095e12fc7", "Subsystem"),
    ("274bf899-db0e-4df6-8ab5-67bf6371ec0b", "Recalculation"),
    ("2bb208ca-e441-4023-9ab9-32a7807a85d0", "Cube"),
    ("e3403acd-1c95-421b-87e4-4dfa29d38b52", "Table"),
    ("631411f3-8c65-4066-a78f-57a72e015c1c", "DimensionTable"),
    // Forms, one class per owner kind.
    ("d3b5d6eb-4ea2-4610-a3e2-624d4e815934", "Form"),
    ("b64d9a44-1642-11d6-a3c7-0050bae0a776", "Form"),
    ("3f7a8120-b71a-4265-98bf-4d9bc09b7719", "Form"),
    ("a2cb086c-db98-43e4-a1a9-0760ab048f8d", "Form"),
    ("fdf816d2-1ead-11d5-b975-0050bae0a95d", "Form"),
    ("5372e285-03db-4f8c-8565-fe56f1aea40e", "Form"),
    ("a7f8f92a-7a4b-484b-937e-42d242e64144", "Form"),
    ("eb2b78a8-40a6-4b7e-b1b3-6ca9966cbc94", "Form"),
    ("d5b0e5ed-256d-401c-9c36-f630cafd8a62", "Form"),
    ("fb880e93-47d7-4127-9357-a20e69c17545", "Form"),
    ("ec81ad10-ca07-11d5-b9a5-0050bae0a95d", "Form"),
    ("87c509ab-3d38-4d67-b379-aca796298578", "Form"),
    ("13134204-f60b-11d5-a3c7-0050bae0a776", "Form"),
    ("a3b368c0-29e2-11d6-a3c7-0050bae0a776", "Form"),
    ("b8533c0c-2342-4db3-91a2-c2b08cbf6b23", "Form"),
    ("3f58cbfb-4172-4e54-be49-561a579bb38b", "Form"),
    ("33f2e54b-37ce-4a7a-a569-b648d7aa4634", "Form"),
    ("00867c40-06b1-11d6-a3c7-0050bae0a776", "Form"),
];

pub const REGISTER_RESOURCE_LIST_MARKERS: [&str; 3] = [
    "{b64d9a41-1642-11d6-a3c7-0050bae0a776,",
    "{63405499-7491-4ce3-ac72-43433cbe4112,",
    "{702b33ad-843e-41aa-8064-112cd38cc92c,",
];

pub const REGISTER_DIMENSION_LIST_MARKERS: [&str; 3] = [
    "{b64d9a43-1642-11d6-a3c7-0050bae0a776,",
    "{35b63b9d-0adf-4625-a047-10ae874c19a3,",
    "{b12fc850-8210-43c8-ae05-89567e698fbb,",
];

pub const ACCOUNTING_REGISTER_ATTRIBUTE_LIST_MARKER: &str =
    "{9d28ee33-9c7e-4a1b-8f13-50aa9b36607b,";
pub const ACCUMULATION_REGISTER_ATTRIBUTE_LIST_MARKER: &str =
    "{b64d9a42-1642-11d6-a3c7-0050bae0a776,";

/// Per-owner-kind command collection list markers in serialized owner rows.
pub const OWNER_COMMAND_COLLECTION_MARKERS: [(&str, &str); 14] = [
    ("DataProcessor", "{45556acb-826a-4f73-898a-6025fc9536e1,"),
    ("Catalog", "{4fe87c89-9ad4-43f6-9fdb-9dc83b3879c6,"),
    ("Document", "{b544fc6a-2ba3-4885-8fb2-cb289fb6d65e,"),
    (
        "InformationRegister",
        "{b44ba719-945c-445c-8aab-1088fa4df16e,",
    ),
    ("Report", "{e7ff38c0-ec3c-47a0-ae90-20c73ca72246,"),
    ("DocumentJournal", "{a49a35ce-120a-4c80-8eea-b0618479cd70,"),
    ("ExchangePlan", "{d5207c64-11d5-4d46-bba2-55b7b07ff4eb,"),
    ("BusinessProcess", "{7a3e533c-f232-40d5-a932-6a311d2480bf,"),
    ("Task", "{f27c2152-a2c9-4c30-adb1-130f5eb2590f,"),
    ("ChartOfAccounts", "{0df30176-6865-4787-9fc8-609eb144174f,"),
    ("FilterCriterion", "{23fa3b84-220a-40e9-8331-e588bed87f7d,"),
    (
        "ChartOfCharacteristicTypes",
        "{95b5e1d4-abfa-4a16-818d-a5b07b7d3f73,",
    ),
    (
        "AccountingRegister",
        "{7162da60-f7fe-4d78-ad5d-e31700f9af18,",
    ),
    (
        "AccumulationRegister",
        "{99f328af-a77f-4572-a2d8-80ed20c81890,",
    ),
];

pub const COMMAND_COLLECTION_LIST_MARKERS: [&str; 14] = [
    OWNER_COMMAND_COLLECTION_MARKERS[0].1,
    OWNER_COMMAND_COLLECTION_MARKERS[1].1,
    OWNER_COMMAND_COLLECTION_MARKERS[2].1,
    OWNER_COMMAND_COLLECTION_MARKERS[3].1,
    OWNER_COMMAND_COLLECTION_MARKERS[4].1,
    OWNER_COMMAND_COLLECTION_MARKERS[5].1,
    OWNER_COMMAND_COLLECTION_MARKERS[6].1,
    OWNER_COMMAND_COLLECTION_MARKERS[7].1,
    OWNER_COMMAND_COLLECTION_MARKERS[8].1,
    OWNER_COMMAND_COLLECTION_MARKERS[9].1,
    OWNER_COMMAND_COLLECTION_MARKERS[10].1,
    OWNER_COMMAND_COLLECTION_MARKERS[11].1,
    OWNER_COMMAND_COLLECTION_MARKERS[12].1,
    OWNER_COMMAND_COLLECTION_MARKERS[13].1,
];

pub fn owner_command_collection_marker(owner_kind: &str) -> Option<&'static str> {
    OWNER_COMMAND_COLLECTION_MARKERS
        .iter()
        .find_map(|(kind, marker)| (*kind == owner_kind).then_some(*marker))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn root_sections_and_root_classes_agree_exactly() {
        let from_sections: BTreeSet<(&str, &str)> = ROOT_SECTIONS
            .iter()
            .flat_map(|section| section.slots.iter())
            .filter_map(|slot| slot.kind.map(|kind| (slot.class_id, kind)))
            .collect();
        let from_classes: BTreeSet<(&str, &str)> = ROOT_CLASSES.iter().copied().collect();
        assert_eq!(from_sections.len(), 50);
        assert_eq!(from_sections, from_classes);
        assert_eq!(root_class_kind(CATALOG_CLASS_ID), Some("Catalog"));
        assert_eq!(
            owner_command_collection_marker("Catalog"),
            Some("{4fe87c89-9ad4-43f6-9fdb-9dc83b3879c6,")
        );
    }
}
