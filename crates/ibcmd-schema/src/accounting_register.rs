//! Initial accounting-register relation and cache roles measured in Coverage.
pub const KIND: &str = "AccountingRegister";
pub const CLASS: &str = "2deed9b8-0056-4ffe-a473-c20a6c32a0bc";
pub const RESOURCE_CLASS: &str = "63405499-7491-4ce3-ac72-43433cbe4112";
pub const TABLE_KIND: &str = "AccRg";
pub const TOTALS_KIND: &str = "AccRgAT0";
pub const CORRESPONDENCE_KIND: &str = "AccRgCT";
pub const OPTION_KIND: &str = "AccRgOpt";
pub const TURNOVER_DT: &str = "TurnoverDt";
pub const TURNOVER_CT: &str = "TurnoverCt";
pub const TURNOVER: &str = "Turnover";
pub const NO_FULL_TEXT: &str = "DontUse";
pub const RESOURCE: &str = "Resource";
pub const RESOURCE_BALANCE: &str = "true";
pub const NUMERIC_TAG: &str = "N";
pub const PATTERN_TAG: &str = "Pattern";
pub const RECORD_SET_TYPE_SET: &str = "725c537f-a2e4-4714-85c4-77a4e36fb9eb";
pub const RECORD_SET_SLOT: u32 = 2;
pub const DESCRIPTOR_CATEGORIES: &[&str] = &[
    "Record",
    "ExtDimensions",
    "RecordSet",
    "RecordKey",
    "Selection",
    "List",
    "Manager",
];
pub const CACHE_CATEGORIES: &[(&str, u32)] = &[
    ("Record", 0),
    ("RecordSet", 2),
    ("RecordKey", 3),
    ("Selection", 4),
    ("List", 5),
    ("Manager", 6),
];
pub const PRESENTATIONS: &[&str] = &[
    "ListPresentation",
    "ExtendedListPresentation",
    "Explanation",
];
pub const NAME_TABLES_RUSSIAN: &str = "РегистрБухгалтерии";
pub const VIRTUAL_TABLES: &[(&str, &str, i64)] = &[
    ("RecordsWithExtDimensions", "ДвиженияССубконто", 3),
    ("Balance", "Остатки", 4),
    ("Turnovers", "Обороты", 5),
    ("DrCrTurnovers", "ОборотыДтКт", 6),
    ("BalanceAndTurnovers", "ОстаткиИОбороты", 7),
];
pub const RECORD_XDTO: &str = "AccountingRegisterRecord";
pub const RECORD_SET_XDTO: &str = "AccountingRegisterRecordSet";
pub const RECORD_KEY_XDTO: &str = "AccountingRegisterRecordKey";
pub const EXT_DIMENSIONS_XDTO: &str = "AccountingRegisterExtDimensions";
pub const RECORD_STANDARD_NAMES: &[&str] = &["Recorder", "Period", "Active"];
pub const RECORD_NONCORRESP_NAMES: &[&str] = &["RecordType", "Account"];
pub const RECORD_CORRESP_NAMES: &[&str] = &["AccountDr", "AccountCr"];
pub const SPLIT_MIN_PERIOD: [u16; 6] = [3999, 11, 1, 0, 0, 0];
