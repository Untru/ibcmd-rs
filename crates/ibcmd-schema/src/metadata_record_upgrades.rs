//! Evidenced metadata record revisions and their absent physical fields.
//! The adapter owns byte slicing; this module owns closed revision/arity facts.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OwnerRecordUpgrade {
    pub target_revision: &'static str,
    pub appended_members: &'static str,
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

/// Structural revisions are tested separately from adapter-owned list traversal.
pub struct LegacyMetadataRecordLayout;
impl LegacyMetadataRecordLayout {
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
    pub fn ordinary_root(tag: &str) -> bool {
        tag == "1"
    }
    pub fn history_root(tag: &str, members: usize, collection_count: &str) -> bool {
        tag == "1" && members == 8 && collection_count == "5"
    }
    pub fn document_journal_owner(members: usize, attribute_prefix: &str) -> bool {
        members == 17 && attribute_prefix == "{1,{1,6,{-60003},"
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
    V49,
    V50,
    V52,
    V53,
    V56,
    V59,
    V62,
    V63,
    V64,
    V66,
}

/// Schema-owned ordered table of a pre-V68 Configuration capability field
/// (permission flags at field 51 or mobile functionalities at field 53).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LegacyConfigurationTableSpec {
    pub version: &'static str,
    pub ids: &'static [u32],
    /// Ids that the platform inserts into the ordered table only when the
    /// corresponding capability is enabled (permissions `13` and `14`).
    pub optional_ids: &'static [u32],
}

impl LegacyConfigurationTableSpec {
    /// Whether this table's schema can carry `id`.
    pub fn contains_id(&self, id: u32) -> bool {
        self.ids.contains(&id) || self.optional_ids.contains(&id)
    }
}

const LEGACY_FLAGS_V56: &[u32] = &[
    1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26,
];
const LEGACY_FLAGS_V59: &[u32] = &[
    1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28,
];
const LEGACY_FLAGS_V62_V63: &[u32] = &[
    1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 14, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29,
    30, 31, 32,
];
const LEGACY_FLAGS_V64: &[u32] = &[
    1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30,
    31, 32, 33,
];
const LEGACY_FLAGS_V66: &[u32] = &[
    1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30,
    31, 32, 33, 34,
];
const LEGACY_FUNCTIONS_V62: &[u32] = &[
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 33,
];
const LEGACY_FUNCTIONS_V63: &[u32] = &[
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 32, 33,
];
const LEGACY_FUNCTIONS_V64: &[u32] = &[
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 32, 33, 34,
];
const LEGACY_FUNCTIONS_V66: &[u32] = &[
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 32, 33, 34, 35, 36,
];
const LEGACY_FUNCTIONS_V66_FULL: &[u32] = &[
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41,
];
const LEGACY_FLAGS_V66_FULL: &[u32] = &[
    1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30,
    31, 32, 33, 34, 35, 36, 37, 38,
];

const FLAGS_OPTIONAL_13_14_15: &[u32] = &[13, 14, 15];

const LEGACY_FLAGS_V56_SPEC: LegacyConfigurationTableSpec = LegacyConfigurationTableSpec {
    version: "0",
    ids: LEGACY_FLAGS_V56,
    optional_ids: &[],
};
const LEGACY_FLAGS_V59_SPEC: LegacyConfigurationTableSpec = LegacyConfigurationTableSpec {
    version: "1",
    ids: LEGACY_FLAGS_V59,
    optional_ids: &[],
};
const LEGACY_FLAGS_V62_V63_SPEC: LegacyConfigurationTableSpec = LegacyConfigurationTableSpec {
    version: "2",
    ids: LEGACY_FLAGS_V62_V63,
    optional_ids: &[],
};
const LEGACY_FLAGS_V64_SPEC: LegacyConfigurationTableSpec = LegacyConfigurationTableSpec {
    version: "2",
    ids: LEGACY_FLAGS_V64,
    optional_ids: FLAGS_OPTIONAL_13_14_15,
};
const LEGACY_FLAGS_V66_SPEC: LegacyConfigurationTableSpec = LegacyConfigurationTableSpec {
    version: "2",
    ids: LEGACY_FLAGS_V66,
    optional_ids: FLAGS_OPTIONAL_13_14_15,
};
const LEGACY_FUNCTIONS_V62_SPEC: LegacyConfigurationTableSpec = LegacyConfigurationTableSpec {
    version: "0",
    ids: LEGACY_FUNCTIONS_V62,
    optional_ids: &[],
};
const LEGACY_FUNCTIONS_V63_SPEC: LegacyConfigurationTableSpec = LegacyConfigurationTableSpec {
    version: "0",
    ids: LEGACY_FUNCTIONS_V63,
    optional_ids: &[],
};
const LEGACY_FUNCTIONS_V64_SPEC: LegacyConfigurationTableSpec = LegacyConfigurationTableSpec {
    version: "1",
    ids: LEGACY_FUNCTIONS_V64,
    optional_ids: &[],
};
const LEGACY_FUNCTIONS_V66_SPEC: LegacyConfigurationTableSpec = LegacyConfigurationTableSpec {
    version: "1",
    ids: LEGACY_FUNCTIONS_V66,
    optional_ids: &[],
};
const LEGACY_FUNCTIONS_V66_FULL_SPEC: LegacyConfigurationTableSpec = LegacyConfigurationTableSpec {
    version: "2",
    ids: LEGACY_FUNCTIONS_V66_FULL,
    optional_ids: &[],
};
const LEGACY_FLAGS_V66_FULL_SPEC: LegacyConfigurationTableSpec = LegacyConfigurationTableSpec {
    version: "2",
    ids: LEGACY_FLAGS_V66_FULL,
    optional_ids: FLAGS_OPTIONAL_13_14_15,
};

const LEGACY_FLAGS_V56_SPECS: &[LegacyConfigurationTableSpec] = &[LEGACY_FLAGS_V56_SPEC];
const LEGACY_FLAGS_V59_SPECS: &[LegacyConfigurationTableSpec] = &[LEGACY_FLAGS_V59_SPEC];
const LEGACY_FLAGS_V62_V63_SPECS: &[LegacyConfigurationTableSpec] = &[LEGACY_FLAGS_V62_V63_SPEC];
const LEGACY_FLAGS_V64_SPECS: &[LegacyConfigurationTableSpec] = &[LEGACY_FLAGS_V64_SPEC];
const LEGACY_FLAGS_V66_SPECS: &[LegacyConfigurationTableSpec] =
    &[LEGACY_FLAGS_V66_SPEC, LEGACY_FLAGS_V66_FULL_SPEC];
const LEGACY_FUNCTIONS_V62_SPECS: &[LegacyConfigurationTableSpec] = &[LEGACY_FUNCTIONS_V62_SPEC];
const LEGACY_FUNCTIONS_V63_SPECS: &[LegacyConfigurationTableSpec] = &[LEGACY_FUNCTIONS_V63_SPEC];
const LEGACY_FUNCTIONS_V64_SPECS: &[LegacyConfigurationTableSpec] = &[LEGACY_FUNCTIONS_V64_SPEC];
const LEGACY_FUNCTIONS_V66_SPECS: &[LegacyConfigurationTableSpec] =
    &[LEGACY_FUNCTIONS_V66_SPEC, LEGACY_FUNCTIONS_V66_FULL_SPEC];

const PERMISSION_MAP_V49_KEYS: &[Option<u32>] = &[
    Some(0),
    Some(1),
    Some(2),
    Some(3),
    Some(4),
    Some(5),
    Some(6),
    Some(7),
];
const PERMISSION_MAP_V50_KEYS: &[Option<u32>] = &[
    Some(0),
    Some(1),
    Some(2),
    Some(3),
    Some(4),
    Some(5),
    Some(6),
    Some(7),
    Some(8),
];
const PERMISSION_MAP_V52_OLD_KEYS: &[Option<u32>] = &[
    Some(0),
    Some(3),
    Some(11),
    Some(1),
    Some(2),
    Some(10),
    Some(4),
    Some(5),
    Some(6),
    Some(7),
    Some(8),
    Some(9),
    Some(12),
];
const PERMISSION_MAP_V52_2_4_KEYS: &[Option<u32>] = &[
    Some(0),
    Some(1),
    Some(2),
    Some(3),
    Some(4),
    Some(5),
    Some(6),
    Some(7),
    Some(8),
    Some(9),
];
const PERMISSION_MAP_V53_KEYS: &[Option<u32>] = &[
    Some(8),
    Some(0),
    Some(1),
    Some(2),
    Some(3),
    Some(4),
    Some(5),
    Some(6),
    Some(7),
    Some(9),
    Some(10),
    Some(11),
    Some(12),
];
const PERMISSION_MAP_V56_KEYS: &[Option<u32>] = &[
    Some(9),
    Some(1),
    Some(10),
    Some(2),
    Some(3),
    Some(5),
    Some(6),
    Some(7),
    Some(8),
    Some(11),
    Some(12),
    Some(16),
    Some(17),
    Some(18),
    Some(19),
    Some(20),
    Some(21),
    Some(22),
    Some(23),
    Some(24),
    Some(25),
    Some(26),
];
const PERMISSION_MAP_V59_CORPUS_KEYS: &[Option<u32>] = &[
    Some(9),
    Some(1),
    Some(10),
    Some(2),
    Some(3),
    Some(5),
    Some(6),
    Some(7),
    Some(8),
    Some(11),
    Some(12),
    Some(16),
    Some(17),
    Some(18),
    Some(19),
    Some(20),
    Some(21),
    Some(22),
    Some(23),
    Some(24),
    Some(25),
    Some(26),
    Some(27),
    Some(28),
];
/// Ordered keys of the universal pre-V68 permission map when permissions 13
/// and 14 are absent. `None` is the map's undefined (`"U"`) key.
const PERMISSION_MAP_ORDER_BASE: &[Option<u32>] = &[
    Some(28),
    None,
    Some(25),
    Some(30),
    Some(24),
    Some(22),
    Some(21),
    Some(19),
    Some(18),
    Some(17),
    Some(12),
    Some(27),
    Some(10),
    Some(31),
    Some(26),
    Some(9),
    Some(8),
    Some(7),
    Some(20),
    Some(29),
    Some(16),
    Some(6),
    Some(5),
    Some(3),
    Some(2),
    Some(11),
    Some(23),
    Some(1),
];

/// The same map order when permission 13, 14 or 15 is present: 13 inserts
/// after 17, 14 after 9, 15 after 6, and the 20/7 pair swaps. Prefix
/// `62`..`66`, `67`, `68` and `76` all serialize this order; the conditional
/// keys are removed when their permission is absent.
const PERMISSION_MAP_ORDER_EXTENDED: &[Option<u32>] = &[
    Some(28),
    None,
    Some(25),
    Some(30),
    Some(24),
    Some(22),
    Some(21),
    Some(19),
    Some(18),
    Some(17),
    Some(13),
    Some(12),
    Some(27),
    Some(10),
    Some(31),
    Some(26),
    Some(9),
    Some(14),
    Some(8),
    Some(20),
    Some(7),
    Some(29),
    Some(16),
    Some(6),
    Some(15),
    Some(5),
    Some(3),
    Some(2),
    Some(11),
    Some(23),
    Some(1),
];

/// The typed permission map at Configuration tuple field 40, in its schema
/// serialization order, with the undefined key included.
pub fn configuration_permission_map_order(
    with_13: bool,
    with_14: bool,
    with_15: bool,
) -> Vec<Option<u32>> {
    if !with_13 && !with_14 && !with_15 {
        return PERMISSION_MAP_ORDER_BASE.to_vec();
    }
    PERMISSION_MAP_ORDER_EXTENDED
        .iter()
        .copied()
        .filter(|key| match key {
            Some(13) => with_13,
            Some(14) => with_14,
            Some(15) => with_15,
            _ => true,
        })
        .collect()
}

/// Permitted complete key layouts of the pre-V68 permission map at field 40.
/// Early prefixes have one measured writer order; prefixes `62`..`66` use the
/// shared map order above, with the undefined key and permission keys `13`/
/// `14` present only in the forms their platform builds write.
pub fn legacy_permission_map_layouts(prefix: ConfigurationPrefix) -> Vec<Vec<Option<u32>>> {
    fn fixed(keys: &[Option<u32>]) -> Vec<Vec<Option<u32>>> {
        vec![keys.to_vec()]
    }
    fn with_undefined(keys: Vec<Option<u32>>, include: bool) -> Vec<Option<u32>> {
        if include {
            keys
        } else {
            keys.into_iter().filter(Option::is_some).collect()
        }
    }
    match prefix {
        ConfigurationPrefix::V49 => fixed(PERMISSION_MAP_V49_KEYS),
        ConfigurationPrefix::V50 => fixed(PERMISSION_MAP_V50_KEYS),
        ConfigurationPrefix::V52 => vec![
            PERMISSION_MAP_V52_OLD_KEYS.to_vec(),
            PERMISSION_MAP_V52_2_4_KEYS.to_vec(),
            PERMISSION_MAP_V53_KEYS.to_vec(),
        ],
        ConfigurationPrefix::V53 => fixed(PERMISSION_MAP_V53_KEYS),
        ConfigurationPrefix::V56 => fixed(PERMISSION_MAP_V56_KEYS),
        ConfigurationPrefix::V59 => vec![
            PERMISSION_MAP_V59_CORPUS_KEYS.to_vec(),
            configuration_permission_map_order(false, false, false),
        ],
        ConfigurationPrefix::V62 | ConfigurationPrefix::V63 => {
            let undefined_forms: &[bool] = if prefix == ConfigurationPrefix::V63 {
                &[false, true]
            } else {
                &[false]
            };
            let order = configuration_permission_map_order(false, true, false);
            undefined_forms
                .iter()
                .map(|&undefined| with_undefined(order.clone(), undefined))
                .collect()
        }
        ConfigurationPrefix::V64 | ConfigurationPrefix::V66 => {
            let mut layouts = Vec::with_capacity(8);
            for with_13 in [false, true] {
                for with_14 in [false, true] {
                    for with_15 in [false, true] {
                        layouts.push(configuration_permission_map_order(
                            with_13, with_14, with_15,
                        ));
                    }
                }
            }
            layouts
        }
    }
}

/// Functionality ids projected by the platform for pre-V62 rows, which carry
/// no functionality table of their own.
pub const LEGACY_DEFAULT_FUNCTIONALITIES: &[u32] = &[0, 25];

impl ConfigurationPrefix {
    /// Highest legacy permission id whose bit may be stored in field 40 or 51.
    pub const fn legacy_permission_max_id(self) -> u32 {
        match self {
            Self::V49 => 7,
            Self::V50 => 8,
            Self::V52 | Self::V53 => 12,
            Self::V56 => 26,
            // The platform-loaded V59 fixture retains the V68 map keys
            // through 31; the older measured corpus stops at 28.
            Self::V59 => 31,
            Self::V62 | Self::V63 | Self::V64 | Self::V66 => 31,
        }
    }

    /// Closed set of measured ordered permission-flags tables at field 51;
    /// empty when the prefix predates that field.
    pub const fn legacy_permission_flags(self) -> &'static [LegacyConfigurationTableSpec] {
        match self {
            Self::V56 => LEGACY_FLAGS_V56_SPECS,
            Self::V59 => LEGACY_FLAGS_V59_SPECS,
            Self::V62 | Self::V63 => LEGACY_FLAGS_V62_V63_SPECS,
            Self::V64 => LEGACY_FLAGS_V64_SPECS,
            Self::V66 => LEGACY_FLAGS_V66_SPECS,
            Self::V49 | Self::V50 | Self::V52 | Self::V53 => &[],
        }
    }

    /// Closed set of measured ordered functionality tables at field 53;
    /// empty when the prefix predates that field.
    pub const fn legacy_functionalities(self) -> &'static [LegacyConfigurationTableSpec] {
        match self {
            Self::V62 => LEGACY_FUNCTIONS_V62_SPECS,
            Self::V63 => LEGACY_FUNCTIONS_V63_SPECS,
            Self::V64 => LEGACY_FUNCTIONS_V64_SPECS,
            Self::V66 => LEGACY_FUNCTIONS_V66_SPECS,
            Self::V49 | Self::V50 | Self::V52 | Self::V53 | Self::V56 | Self::V59 => &[],
        }
    }
}

pub struct ConfigurationRecordLayout;
impl ConfigurationRecordLayout {
    pub const ELEVATED_CONFIGURATION_MODE: &str = "Version8_3_27";
    pub const LEGACY_CONFIGURATION_MODE: &str = "Version8_1";
    /// Explicitly disabled compatibility has no measured packed version.
    pub const DISABLED_CONFIGURATION_MODE: &str = "DontUse";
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
            ("49", 43) => Some(ConfigurationPrefix::V49),
            ("50", 44) => Some(ConfigurationPrefix::V50),
            ("52", 46) => Some(ConfigurationPrefix::V52),
            ("53", 49) => Some(ConfigurationPrefix::V53),
            ("56", 52) => Some(ConfigurationPrefix::V56),
            ("59", 53) => Some(ConfigurationPrefix::V59),
            ("62", 55) => Some(ConfigurationPrefix::V62),
            ("63", 56) => Some(ConfigurationPrefix::V63),
            ("64", 57) => Some(ConfigurationPrefix::V64),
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
        assert!(history_owner_upgrade("999", 53).is_none());
        // Catalog and Document historical owner revisions are decoded declaratively in `ibcmd-ir`.
        assert!(history_owner_upgrade("46", 53).is_none());
        assert!(history_owner_upgrade("55", 59).is_none());
        assert!(history_owner_upgrade("34", 46).is_none());
        assert!(history_owner_upgrade("38", 51).is_none());
        assert!(!LegacyMetadataRecordLayout::common_command_envelope("2", 3));
    }
    #[test]
    fn older_wave2_owners_have_upgrades() {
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
