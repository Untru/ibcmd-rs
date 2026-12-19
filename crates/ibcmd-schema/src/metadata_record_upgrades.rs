//! Evidenced metadata record revisions and their absent physical fields.
//! The adapter owns byte slicing; this module owns closed revision/arity facts.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OwnerRecordUpgrade {
    pub target_revision: &'static str,
    pub appended_members: &'static str,
}

/// An information register owner of version 27, 29 or 30 -> 33: older
/// owners stop before the slots later versions append (version 30 lacks the
/// last two data-history flags, version 29 also the data-history slot,
/// version 27 also both totals-slice flags); two 8.3.27 corpora dump them as
/// `false`, `false`, `DontUse`, `false`, `false` (`0` each).
pub fn information_register_owner_upgrade(
    revision: &str,
    members: usize,
) -> Option<OwnerRecordUpgrade> {
    let appended_members = match (revision, members) {
        ("30", 37) => ",0,0",
        ("29", 36) => ",0,0,0",
        ("27", 34) => ",0,0,0,0,0",
        _ => return None,
    };
    Some(OwnerRecordUpgrade {
        target_revision: "33",
        appended_members,
    })
}

pub fn enum_owner_upgrade(revision: &str, members: usize) -> Option<OwnerRecordUpgrade> {
    let appended_members = match (revision, members) {
        ("19", 20) => ",0",
        ("18", 19) => ",{0,{0}},0",
        _ => return None,
    };
    Some(OwnerRecordUpgrade {
        target_revision: "20",
        appended_members,
    })
}

pub fn history_owner_upgrade(revision: &str, members: usize) -> Option<OwnerRecordUpgrade> {
    let (target_revision, appended_members) = match (revision, members) {
        ("29", 47) => ("30", ",0,0"),
        // ЗУП 3.1.18: eight catalogs of revision 55 end where revision 56
        // appends its last two zero slots, as 54 does (`УслугиСервиса`).
        ("54" | "55", 59) => ("56", ",0,0"),
        ("52" | "53", 58) => ("56", ",0,0,0"),
        ("46" | "47", 53) => ("56", ",2,{1,{0,0}},0,{1,2,0},0,0,0,0"),
        ("38", 51) => ("40", ",0,0"),
        ("37", 50) => ("40", ",0,0,0"),
        ("34", 46) => ("40", ",2,{1,{0,0}},{1,2,0},0,0,0,0"),
        // ChartOfCharacteristicTypes: revision 32 (56 members) ends before
        // revision 34's (59 members) three trailing data-history slots
        // (`DataHistory`, `UpdateDataHistoryImmediatelyAfterWrite`,
        // `ExecuteAfterWriteDataHistoryVersionProcessing`), all zero (`DontUse`,
        // `false`, `false`). Revision 33 (57 members) already stores
        // `DataHistory` and lacks only the two trailing boolean flags.
        ("33", 57) => ("34", ",0,0"),
        ("32", 56) => ("34", ",0,0,0"),
        _ => return None,
    };
    Some(OwnerRecordUpgrade {
        target_revision,
        appended_members,
    })
}

#[derive(Clone, Copy, Debug)]
pub struct AttributeWrapperUpgrade {
    pub collection_id: &'static str,
    pub source_revision: &'static str,
    pub source_members: usize,
    pub target_revision: &'static str,
    pub appended_members: &'static str,
}

/// Catalog/document/tabular-section wrappers; later variants already contain history.
pub const ATTRIBUTE_WRAPPER_UPGRADES: &[AttributeWrapperUpgrade] = &[
    AttributeWrapperUpgrade {
        collection_id: "cf4abea7-37b2-11d4-940f-008048da11f9",
        source_revision: "3",
        source_members: 5,
        target_revision: "5",
        appended_members: ",1",
    },
    AttributeWrapperUpgrade {
        collection_id: "cf4abea7-37b2-11d4-940f-008048da11f9",
        source_revision: "4",
        source_members: 6,
        target_revision: "5",
        appended_members: "",
    },
    AttributeWrapperUpgrade {
        collection_id: "45e46cbc-3e24-4165-8b7b-cc98a6f80211",
        source_revision: "3",
        source_members: 4,
        target_revision: "5",
        appended_members: ",1",
    },
    AttributeWrapperUpgrade {
        collection_id: "45e46cbc-3e24-4165-8b7b-cc98a6f80211",
        source_revision: "4",
        source_members: 5,
        target_revision: "5",
        appended_members: "",
    },
    AttributeWrapperUpgrade {
        collection_id: "888744e1-b616-11d4-9436-004095e12fc7",
        source_revision: "6",
        source_members: 4,
        target_revision: "8",
        appended_members: ",1",
    },
    AttributeWrapperUpgrade {
        collection_id: "888744e1-b616-11d4-9436-004095e12fc7",
        source_revision: "7",
        source_members: 5,
        target_revision: "8",
        appended_members: "",
    },
    // An information register attribute: revision 3 keeps the members of
    // revision 4 (indexing, full-text search, data history): ЗУП 3.1.18
    // `БухучетПлановыхНачислений.НеИзменятьПриОтменеНачисления` stores
    // `0,1,1` and 8.3.27.2214 writes DontIndex/Use/Use, as БСП's revision 4
    // `1,0,1` writes Index/DontUse/Use.
    AttributeWrapperUpgrade {
        collection_id: "a2207540-1400-11d6-a3c7-0050bae0a776",
        source_revision: "3",
        source_members: 5,
        target_revision: "4",
        appended_members: "",
    },
    // Revision 2 stores indexing and full-text search, not data history,
    // which 8.3.27.2214 writes `Use` (ЗУП 3.1.18, 65 attributes:
    // `ДоступныеЛицензии.ДатаИзменения` `0,1`).
    AttributeWrapperUpgrade {
        collection_id: "a2207540-1400-11d6-a3c7-0050bae0a776",
        source_revision: "2",
        source_members: 4,
        target_revision: "4",
        appended_members: ",1",
    },
    // An information register resource: revision 7 keeps indexing,
    // full-text search and data history; revision 6 the same three (ЗУП
    // `СлужебныеАдресныеСведения.Значение` `0,0,1`: DontIndex/DontUse/Use),
    // revision 5 the first two, data history then `Use` (ЗУП
    // `УсловияОплатыОтпускаПоУходуЗаРебенкомИспр.СреднийДневнойЗаработок`).
    AttributeWrapperUpgrade {
        collection_id: "13134202-f60b-11d5-a3c7-0050bae0a776",
        source_revision: "6",
        source_members: 5,
        target_revision: "7",
        appended_members: "",
    },
    AttributeWrapperUpgrade {
        collection_id: "13134202-f60b-11d5-a3c7-0050bae0a776",
        source_revision: "5",
        source_members: 4,
        target_revision: "7",
        appended_members: ",1",
    },
    // An information register dimension: revision 9 stores master, main
    // filter, indexing, deny-incomplete, full-text search and data history;
    // revision 6 all but the last, which 8.3.27.2214 writes `Use` (ЗУП
    // `УсловияОплатыОтпускаПоУходуЗаРебенкомИспр.Организация` `0,1,0,1,1`:
    // false/true/DontIndex/true/Use).
    AttributeWrapperUpgrade {
        collection_id: "13134203-f60b-11d5-a3c7-0050bae0a776",
        source_revision: "6",
        source_members: 7,
        target_revision: "9",
        appended_members: ",1",
    },
    // Task addressing attribute: revision 3 stores common record, indexing,
    // addressing dimension and full-text search (5 members), lacking
    // revision 4's trailing data-history slot (6 members), which defaults to
    // `Use` (`1`).
    AttributeWrapperUpgrade {
        collection_id: "e97c0570-251c-4566-b0f1-10686820f143",
        source_revision: "3",
        source_members: 5,
        target_revision: "4",
        appended_members: ",1",
    },
];

impl AttributeWrapperUpgrade {
    pub fn accepts(&self, revision: &str, members: usize, common_record: &str) -> bool {
        members == self.source_members
            && revision == self.source_revision
            && (common_record.starts_with("{27,") || common_record.starts_with("{25,"))
    }
}

/// Structural revisions are tested separately from adapter-owned list traversal.
pub struct LegacyMetadataRecordLayout;
impl LegacyMetadataRecordLayout {
    /// The v14 owner has a usable header but lacks the ValueKey type pair.
    pub fn constant_without_value_key(tag: &str, members: usize) -> bool {
        tag == "14" && members == 12
    }

    /// The present, zero-count payload is distinct from an absent collection.
    pub fn empty_standard_attribute_set(tag: Option<&str>, count: Option<&str>) -> bool {
        tag == Some("1") && count == Some("0")
    }

    pub const ENUM_KIND: &'static str = "Enum";
    pub const DATA_PROCESSOR_KIND: &'static str = "DataProcessor";
    pub const DATA_PROCESSOR_V16_REVISION: &'static str = "16";
    pub const DATA_PROCESSOR_V16_MEMBERS: usize = 12;
    pub const DATA_PROCESSOR_TARGET_REVISION: &'static str = "17";

    /// Returns the owner UUID of a predefined-data storage row (`.1c` Catalog,
    /// `.7` ChartOfCharacteristicTypes, `.9` ChartOfAccounts, `.2` / `.8`
    /// ChartOfCalculationTypes).
    pub fn predefined_row_owner(logical_name: &str) -> Option<&str> {
        let (owner, suffix) = logical_name.rsplit_once('.')?;
        matches!(suffix, "1c" | "7" | "9" | "2" | "8").then_some(owner)
    }

    /// Storage rows whose raw packed bytes must be retained for post-export
    /// extension adjustments (forms `.0` and predefined-data bodies).
    pub fn is_extension_cached_body_row(logical_name: &str) -> bool {
        logical_name.ends_with(".0") || Self::predefined_row_owner(logical_name).is_some()
    }

    pub fn is_predefined_output_path(output: &str) -> bool {
        output.replace('\\', "/").ends_with("/Ext/Predefined.xml")
    }
    /// The resource collection class every information register root holds.
    pub const INFORMATION_REGISTER_RESOURCES: &'static str = "13134202-f60b-11d5-a3c7-0050bae0a776";
    /// An information register root: `{1,<owner>,6,<six collections>}`.
    pub fn information_register_root(tag: &str, members: usize, collection_count: &str) -> bool {
        tag == "1" && members == 9 && collection_count == "6"
    }
    pub fn ordinary_root(tag: &str) -> bool {
        tag == "1"
    }
    pub fn history_root(tag: &str, members: usize, collection_count: &str) -> bool {
        tag == "1" && members == 8 && collection_count == "5"
    }
    pub fn document_journal_owner(members: usize, attribute_prefix: &str) -> bool {
        members == 17 && attribute_prefix == "{1,{1,6,{-60003},"
    }
    pub fn command_group_owner(tag: &str, members: usize) -> bool {
        tag == "3" && members == 7
    }
    pub fn command_picture(tag: &str, members: usize) -> bool {
        tag == "3" && members == 8
    }
    pub fn common_command_root(tag: &str, members: usize) -> bool {
        tag == "1" && members == 3
    }
    pub fn common_command_wrapper(tag: &str, members: usize) -> bool {
        tag == "2" && members == 2
    }
    pub fn common_command_identity(tag: &str, members: usize) -> bool {
        tag == "2" && members == 3
    }
    pub fn common_command_envelope(tag: &str, members: usize) -> bool {
        members == 3 && matches!(tag, "0" | "1")
    }
    pub const COMMON_COMMAND_TARGET_REVISION: &'static str = "9";
    pub const COMMON_COMMAND_DEFAULT_BEHAVIOR: &'static str = ",0";
    pub fn common_command_record(tag: &str, members: usize) -> bool {
        matches!(tag, "7" | "8") && members == 12
    }
    pub fn form_has_nested_wrapper(tag: &str, members: usize) -> bool {
        tag == "1" && matches!(members, 2 | 3)
    }
}

/// The form record fields shared by the 8.3 and 8.5 descriptors.
pub struct FormDescriptorRecordLayout;
impl FormDescriptorRecordLayout {
    pub const REVISION_SLOT: usize = 0;
    pub const FORM_TYPE_SLOT: usize = 3;
    pub const LEGACY_MEMBERS: usize = 5;
    pub const INTERFACE_MODE_SLOT: usize = Self::LEGACY_MEMBERS;
    pub const LEGACY_REVISION: &str = "13";
    pub const EXTENDED_REVISION: &str = "14";
    pub const REVISION_854: &str = "15";
    pub const DEFAULT_INTERFACE_MODE: &str = "0";
    pub const MANAGED_TYPE: &str = "1";
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigurationPrefix {
    V52,
    V59,
    V66,
}

pub struct ConfigurationRecordLayout;
impl ConfigurationRecordLayout {
    pub const ELEVATED_CONFIGURATION_MODE: &str = "Version8_3_27";
    pub const LEGACY_CONFIGURATION_MODE: &str = "Version8_1";
    pub const LEGACY_INTERFACE_MODE: &str = "Version8_2";

    /// No padding or alternate numeric spellings in the measured V76 pairs.
    pub fn is_legacy_interface(first: &str, second: &str) -> bool {
        (first, second) == ("0", "0")
    }

    pub fn is_8327_projection(
        dialect: &str,
        first: &str,
        second: &str,
        caption: &str,
        short_caption: &str,
    ) -> bool {
        (dialect, first, second, caption, short_caption) == ("2.20", "3", "3", "{0}", "{0}")
    }

    pub const V79_TAG: &str = "79";
    pub const V79_MEMBERS: usize = 81;
    pub const V79_TAIL_START: usize = 77;

    pub fn is_legacy_projection_854(
        first: &str,
        second: &str,
        caption: &str,
        short_caption: &str,
    ) -> bool {
        Self::is_legacy_interface(first, second) && caption == "{0}" && short_caption == "{0}"
    }

    pub const INTERFACE_MODE: usize = 38;
    pub const V76_INTERFACE_MODE: usize = 62;
    pub const V76_CAPTION: usize = 64;
    pub const V76_SHORT_CAPTION: usize = 65;
    pub const PERMISSION_TABLE_SLOT: usize = 40;
    pub const FUNCTIONALITY_TABLE_SLOT: usize = 53;

    /// Complete prefixes measured by tests/fixtures/external/old_roots.
    /// A tag alone cannot distinguish these from truncated native rows.
    pub fn export_prefix(tag: &str, fields: usize) -> Option<ConfigurationPrefix> {
        match (tag, fields) {
            ("52", 46) => Some(ConfigurationPrefix::V52),
            ("59", 53) => Some(ConfigurationPrefix::V59),
            ("66", 59) => Some(ConfigurationPrefix::V66),
            _ => None,
        }
    }

    pub const PROPERTIES_CLASS_ID: &'static str = "9cd510cd-abfc-11d4-9434-004095e12fc7";
    pub const SCRIPT_VARIANT_SLOT: usize = 3;
    pub const DEFAULT_RUN_MODE_SLOT: usize = 21;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigurationScriptVariant {
    English,
    Russian,
}
impl ConfigurationScriptVariant {
    pub fn from_metadata_name(name: &str) -> Option<Self> {
        match name {
            "English" => Some(Self::English),
            "Russian" => Some(Self::Russian),
            _ => None,
        }
    }

    pub fn from_record_code(code: &str) -> Option<Self> {
        match code {
            "0" => Some(Self::English),
            "1" => Some(Self::Russian),
            _ => None,
        }
    }
    pub fn metadata_name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Russian => "Russian",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_or_wrong_arity_does_not_gain_an_upgrade() {
        assert!(enum_owner_upgrade("19", 19).is_none());
        assert!(history_owner_upgrade("46", 54).is_none());
        assert_eq!(
            information_register_owner_upgrade("29", 36)
                .unwrap()
                .appended_members,
            ",0,0,0"
        );
        assert!(information_register_owner_upgrade("29", 37).is_none());
        assert!(LegacyMetadataRecordLayout::information_register_root(
            "1", 9, "6"
        ));
        assert!(history_owner_upgrade("999", 53).is_none());
        assert_eq!(
            history_owner_upgrade("46", 53).unwrap().target_revision,
            "56"
        );
        assert!(!ATTRIBUTE_WRAPPER_UPGRADES[0].accepts("3", 5, "{24,x}"));
        assert!(ATTRIBUTE_WRAPPER_UPGRADES[0].accepts("3", 5, "{27,x}"));
        assert!(!LegacyMetadataRecordLayout::command_picture("4", 8));
        assert!(!LegacyMetadataRecordLayout::common_command_envelope("2", 3));
    }
    #[test]
    fn older_register_children_and_catalog_owners_have_upgrades() {
        let wrapper = |collection: &str, revision: &str, members: usize| {
            ATTRIBUTE_WRAPPER_UPGRADES.iter().find(|upgrade| {
                upgrade.collection_id == collection && upgrade.accepts(revision, members, "{27,x}")
            })
        };
        let attribute = "a2207540-1400-11d6-a3c7-0050bae0a776";
        let resource = "13134202-f60b-11d5-a3c7-0050bae0a776";
        let dimension = "13134203-f60b-11d5-a3c7-0050bae0a776";
        for (collection, revision, members, target, appended) in [
            (attribute, "3", 5, "4", ""),
            (attribute, "2", 4, "4", ",1"),
            (resource, "6", 5, "7", ""),
            (resource, "5", 4, "7", ",1"),
            (dimension, "6", 7, "9", ",1"),
        ] {
            let upgrade = wrapper(collection, revision, members).unwrap();
            assert_eq!(
                (upgrade.target_revision, upgrade.appended_members),
                (target, appended)
            );
        }
        let catalog = history_owner_upgrade("55", 59).unwrap();
        assert_eq!(
            (catalog.target_revision, catalog.appended_members),
            ("56", ",0,0")
        );
        let cct = history_owner_upgrade("32", 56).unwrap();
        assert_eq!(
            (cct.target_revision, cct.appended_members),
            ("34", ",0,0,0")
        );
        let cct33 = history_owner_upgrade("33", 57).unwrap();
        assert_eq!(
            (cct33.target_revision, cct33.appended_members),
            ("34", ",0,0")
        );
        assert!(history_owner_upgrade("33", 56).is_none());
        assert!(history_owner_upgrade("33", 58).is_none());
        assert!(history_owner_upgrade("32", 57).is_none());
        assert!(history_owner_upgrade("32", 55).is_none());
        let addressing = "e97c0570-251c-4566-b0f1-10686820f143";
        let addressing_upgrade = wrapper(addressing, "3", 5).unwrap();
        assert_eq!(
            (
                addressing_upgrade.target_revision,
                addressing_upgrade.appended_members
            ),
            ("4", ",1")
        );
        assert!(wrapper(addressing, "3", 6).is_none());
        assert!(wrapper(addressing, "4", 6).is_none());
    }

    #[test]
    fn script_and_run_mode_coordinates_are_independent() {
        assert_ne!(
            ConfigurationRecordLayout::SCRIPT_VARIANT_SLOT,
            ConfigurationRecordLayout::DEFAULT_RUN_MODE_SLOT
        );
        assert_eq!(
            ConfigurationScriptVariant::from_record_code("0"),
            Some(ConfigurationScriptVariant::English)
        );
        assert_eq!(
            ConfigurationScriptVariant::from_record_code("1"),
            Some(ConfigurationScriptVariant::Russian)
        );
        assert_eq!(ConfigurationScriptVariant::from_record_code("2"), None);
    }
}

/// Native descriptor revisions measured on the 8.5.4.2072 file writer.
pub mod file_854 {
    pub const HEADER_MEMBERS: usize = 9;
    pub const HEADER_REVISION: i64 = 3;
    pub const NEW_HEADER_REVISION: i64 = 4;
    pub const HEADER_SUFFIX: [i64; 2] = [0, 3];
    pub const FORM: (usize, i64, i64) = (6, 14, 15);
    pub const TEMPLATE: (usize, i64, i64) = (3, 4, 5);
    pub const WRAPPER_SUFFIX: i64 = 1;
}
