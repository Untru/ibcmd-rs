//! Native CF8B5E0F inverse visibility cache class eligibility.
//!
//! The descriptor keeps every bound content reference, including classes
//! that do not take part in the inverse visibility map. Independently
//! measured on the combined Coverage 8.3.27.2214 and 8.5.1.1529 sources,
//! supplemented with owned members and the configuration root. These are
//! metadata registry class identities, not application-object identities.

/// Stored FunctionalOption descriptor envelope from the shared XML writer
/// and reader: `{1,{2,<header>,<Location>,<Content>,<PrivilegedGetMode>},0}`.
/// Keep the measured optional visibility properties separate from other metadata.
pub struct DescriptorLayout;

impl DescriptorLayout {
    pub const PAYLOAD_SLOT: usize = 1;
    pub const LOCATION_SLOT: usize = 2;
    pub const CONTENT_SLOT: usize = 3;
    pub const PRIVILEGED_SLOT: usize = 4;
    pub const LOCATION_PATH: &'static [usize] = &[Self::PAYLOAD_SLOT, Self::LOCATION_SLOT];
    pub const CONTENT_PATH: &'static [usize] = &[Self::PAYLOAD_SLOT, Self::CONTENT_SLOT];
    pub const PRIVILEGED_PATH: &'static [usize] = &[Self::PAYLOAD_SLOT, Self::PRIVILEGED_SLOT];
    pub const CONTENT_LIST_TAG: &'static str = "0";
    pub const PRIVILEGED_VALUES: &'static [&'static str] = &["0", "1"];
    pub const STORE_REFERENCE_CATEGORY: &'static str =
        super::GeneratedMetadataOwnerRole::Ref.token();
}

const VISIBLE: &[&str] = &[
    "0195e80c-b157-11d4-9435-004095e12fc7", // Constant
    "061d872a-5787-460e-95ac-ed74ea3a3e84", // Document
    "07ee8426-87f1-11d5-b99c-0050bae0a95d", // CommonForm
    "13134201-f60b-11d5-a3c7-0050bae0a776", // InformationRegister
    "13134202-f60b-11d5-a3c7-0050bae0a776", // InformationRegister.Resource
    "13134203-f60b-11d5-a3c7-0050bae0a776", // InformationRegister.Dimension
    "15794563-ccec-41f6-a83c-ec5f7b9a5bc1", // CommonAttribute
    "1a1b4fea-e093-470d-94ff-1d2f16cda2ab", // ExchangePlan.Attribute
    "21c53e09-8950-4b5e-a6a0-1054f1bbc274", // Document.TabularSection
    "238e7e88-3c5f-48b2-8a3b-81ebbecb20ed", // ChartOfAccounts
    "2deed9b8-0056-4ffe-a473-c20a6c32a0bc", // AccountingRegister
    "2f1a5187-fb0e-4b05-9489-dc5dd6412348", // CommonCommand
    "30b100d6-b29f-47ac-aec7-cb8ca8a54767", // ChartOfCalculationTypes
    "37f2fa9a-b276-11d4-9435-004095e12fc7", // Subsystem (including nested)
    "3e63355c-1378-4953-be9b-1deb5fb6bec5", // Task
    "3e7bfcc0-067d-11d6-a3c7-0050bae0a776", // FilterCriterion
    "45e46cbc-3e24-4165-8b7b-cc98a6f80211", // Document.Attribute
    "4612bd75-71b7-4a5c-8cc5-2b0b65f9fa0d", // DocumentJournal
    "4fe87c89-9ad4-43f6-9fdb-9dc83b3879c6", // Catalog.Command
    "52293f4b-f98c-43ea-a80f-41047ae7ab58", // ExchangePlan.TabularSection
    "631b75a0-29e2-11d6-a3c7-0050bae0a776", // Report
    "63405499-7491-4ce3-ac72-43433cbe4112", // AccountingRegister.Resource
    "82a1b659-b220-4d94-a9bd-14d757b95a48", // ChartOfCharacteristicTypes
    "857c4a91-e5f4-4fac-86ec-787626f1c108", // ExchangePlan
    "888744e1-b616-11d4-9436-004095e12fc7", // TabularSection.Attribute
    "932159f9-95b2-4e76-a8dd-8849fe5c5ded", // Catalog.TabularSection
    "a2207540-1400-11d6-a3c7-0050bae0a776", // InformationRegister.Attribute
    "b44ba719-945c-445c-8aab-1088fa4df16e", // InformationRegister.Command
    "b64d9a40-1642-11d6-a3c7-0050bae0a776", // AccumulationRegister
    "b64d9a41-1642-11d6-a3c7-0050bae0a776", // AccumulationRegister.Resource
    "bf845118-327b-4682-b5c6-285d2a0eb296", // DataProcessor
    "cf4abea6-37b2-11d4-940f-008048da11f9", // Catalog
    "cf4abea7-37b2-11d4-940f-008048da11f9", // Catalog.Attribute
    "e97c0570-251c-4566-b0f1-10686820f143", // Task.AddressingAttribute
    "f2de87a8-64e5-45eb-a22d-b3aedab050e7", // CalculationRegister
    "f6a80749-5ad7-400b-8519-39dc5dff2542", // Enum
    "fcd3404e-1523-48ce-9bc0-ecdb822684a1", // BusinessProcess
];
const INVISIBLE: &[&str] = &[
    "09736b02-9cac-4e3f-b4f7-d3e9576ab948", // Role
    "0c89c792-16c3-11d5-b96b-0050bae0a95d", // CommonTemplate
    "0fe48980-252d-11d6-a3c7-0050bae0a776", // CommonModule
    "0fffc09c-8f4c-47cc-b41c-8d5c5a221d79", // HTTPService
    "102f6202-43fa-40b0-8898-acd3876daacb", // PaletteColor
    "11bdaf85-d5ad-4d91-bb24-aa0eee139052", // ScheduledJob
    "1c57eabe-7349-44b3-b1de-ebfeab67b47d", // CommandGroup
    "24c43748-c938-45d0-8d14-01424a72b11e", // SessionParameter
    "30d554db-541e-4f62-8970-a1c6dcfeb2bc", // FunctionalOptionsParameter
    "36a8e346-9aaa-4af9-bdbd-83be3c177977", // DocumentNumerator
    "39bddf6a-0c3c-452b-921c-d99cfa1c2f1b", // Interface
    "3e5404af-6ef8-4c73-ad11-91bd2dfac4c8", // Style
    "3f58cbfb-4172-4e54-be49-561a579bb38b", // Task.Form
    "46b4cd97-fd13-4eaa-aba2-3bddd7699218", // SettingsStorage
    "4e828da6-0f44-4b5b-b1c0-a2b3cfe7bdcc", // EventSubscription
    "5274d9fc-9c3a-4a71-8f5e-a0db8ab23de5", // ExternalDataSource
    "58848766-36ea-4076-8800-e91eb49590d7", // StyleItem
    "6e6dc072-b7ac-41e7-8f88-278d25b6da2a", // Bot
    "7dcd43d9-aca5-4926-b549-1842e6a4e8cf", // CommonPicture
    "8657032e-7740-4e1d-a3ba-5dd6e8afb78f", // WebService
    "9cd510ce-abfc-11d4-9434-004095e12fc7", // Language
    "a3b368c0-29e2-11d6-a3c7-0050bae0a776", // Report.Form
    "a7641777-7813-45c6-96ef-9d51587a6ac6", // WebSocketClient
    "af547940-3268-434f-a3e7-e47d6d2638c3", // FunctionalOption
    "bc587f20-35d9-11d6-a3c7-0050bae0a776", // Sequence
    "bee0a08c-07eb-40c0-8544-5c364c171465", // Enum.EnumValue
    "bf3420b0-f6f9-41a0-b83a-fe9d4ab0b65d", // IntegrationService
    "c045099e-13b9-4fb6-9d50-fca00202971e", // DefinedType
    "cc9df798-7c94-4616-97d2-7aa0b7bc515e", // XDTOPackage
    "cf4abeab-37b2-11d4-940f-008048da11f9", // Configuration
    "d26096fb-7a5d-4df9-af63-47d04771fa9b", // WSReference
    "d5b0e5ed-256d-401c-9c36-f630cafd8a62", // DataProcessor.Form
    "ec81ad10-ca07-11d5-b9a5-0050bae0a95d", // DocumentJournal.Form
    "fb880e93-47d7-4127-9357-a20e69c17545", // Document.Form
    "fdf816d2-1ead-11d5-b975-0050bae0a95d", // Catalog.Form
];

/// `None` means the registry class has no measured eligibility contract.
/// Callers must not guess its visibility effect.
#[must_use]
pub fn visibility(class: &str) -> Option<bool> {
    if VISIBLE
        .iter()
        .any(|candidate| candidate.eq_ignore_ascii_case(class))
    {
        Some(true)
    } else if INVISIBLE
        .iter()
        .any(|candidate| candidate.eq_ignore_ascii_case(class))
    {
        Some(false)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visibility_inventory_is_disjoint_closed_and_case_insensitive() {
        let mut all = std::collections::BTreeSet::new();
        for (expected, classes) in [(true, VISIBLE), (false, INVISIBLE)] {
            for class in classes {
                assert!(all.insert(*class));
                assert_eq!(visibility(class), Some(expected));
                assert_eq!(visibility(&class.to_uppercase()), Some(expected));
            }
        }
        assert_eq!(all.len(), 72);
        assert_eq!(visibility("00000000-0000-0000-0000-000000000000"), None);
    }
}
