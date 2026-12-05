//! First-publication information register layouts measured on 8.3.27 and 8.5.1.
pub const KIND: &str = "InformationRegister";
pub const CLASS: &str = "13134201-f60b-11d5-a3c7-0050bae0a776";
pub const RESOURCE_CLASS: &str = "13134202-f60b-11d5-a3c7-0050bae0a776";
pub const DIMENSION_CLASS: &str = "13134203-f60b-11d5-a3c7-0050bae0a776";
pub const FORM_CLASS: &str = "13134204-f60b-11d5-a3c7-0050bae0a776";
pub const ATTRIBUTE_CLASS: &str = "a2207540-1400-11d6-a3c7-0050bae0a776";
pub const COMMAND_CLASS: &str = "b44ba719-945c-445c-8aab-1088fa4df16e";
pub const TABLE_KIND: &str = "InfoRg";
pub const OPTION_KIND: &str = "InfoRgOpt";
pub const SLICE_LAST_KIND: &str = "InfoRgSL";
pub const SLICE_FIRST_KIND: &str = "InfoRgSF";
pub const RUSSIAN_KIND: &str = "РегистрСведений";
pub const SLICE_FIRST_NAME: &str = "SliceFirst";
pub const RUSSIAN_SLICE_FIRST: &str = "СрезПервых";
pub const SLICE_LAST_NAME: &str = "SliceLast";
pub const RUSSIAN_SLICE_LAST: &str = "СрезПоследних";
pub const RECORD_SET_TYPE_SET: &str = "07a69271-b204-40d7-842e-a5ce48c0c9bc";
pub const RECORD_SET_SLOT: u32 = 4;
pub const WRITE_MODE_PROPERTY: &str = "7";
pub const COMMAND_XML: &str = "Command";
pub const INDEPENDENT: &str = "Independent";
pub const SUBORDINATE: &str = "RecorderSubordinate";
pub const NONPERIODIC: &str = "Nonperiodical";
pub const PERIODIC: &[&str] = &["Second", "Day", "Month", "Quarter", "Year"];
pub const NO_DATA_HISTORY: &str = "DontUse";
pub const NO_INDEX: &str = "DontIndex";
pub const DEFAULT_BINARY_LOCATION: &str = "DontUse";
pub const BINARY_PATTERN_TAG: &str = "R";

/// Retained owner revision shared by the two selected modern profiles.
/// Earlier owner records omit these trailing properties and are not admitted.
pub const OWNER_REVISION: i64 = 33;
pub const OWNER_WIDTH: usize = 39;
pub const HEADER_SLOT: usize = 15;
pub const PERIODICITY_SLOT: usize = crate::information_register_policy::PERIODICITY_SLOT;
pub const WRITE_MODE_SLOT: usize = crate::information_register_policy::WRITE_MODE_SLOT;
pub const FORM_REFERENCE_SLOTS: &[usize] = &[
    crate::owned_form_references::INFORMATION_DEFAULT_RECORD.slot,
    crate::owned_form_references::INFORMATION_DEFAULT_LIST.slot,
    crate::owned_form_references::INFORMATION_AUXILIARY_RECORD.slot,
    crate::owned_form_references::INFORMATION_AUXILIARY_LIST.slot,
];
pub const USE_STANDARD_COMMANDS_SLOT: usize = 21;
pub const INCLUDE_HELP_SLOT: usize = 22;
pub const ENABLE_TOTALS_SLICE_LAST_SLOT: usize = 34;
pub const ENABLE_TOTALS_SLICE_FIRST_SLOT: usize = 35;
pub const DATA_HISTORY_SLOT: usize = 36;
/// Exact wrapper revisions of own physical members, legacy then modern.
pub const ATTRIBUTE_REVISIONS: (i64, i64) = (4, 5);
pub const RESOURCE_REVISIONS: (i64, i64) = (7, 8);
pub const DIMENSION_REVISIONS: (i64, i64) = (9, 10);
pub const RECORD_XDTO: &str = "InformationRegisterRecord";
pub const RECORD_SET_XDTO: &str = "InformationRegisterRecordSet";
pub const RECORD_KEY_XDTO: &str = "InformationRegisterRecordKey";
pub const COMMON_ATTRIBUTE_KIND: &str = "CommonAttribute";
pub const REGISTRY_MEMBER_ORDER: &[MemberKind] = &[
    MemberKind::Resource,
    MemberKind::Attribute,
    MemberKind::Dimension,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberKind {
    Dimension,
    Resource,
    Attribute,
}

impl MemberKind {
    pub fn from_xml(name: &str) -> Option<Self> {
        match name {
            "Dimension" => Some(Self::Dimension),
            "Resource" => Some(Self::Resource),
            "Attribute" => Some(Self::Attribute),
            _ => None,
        }
    }

    pub fn class(self) -> &'static str {
        match self {
            Self::Dimension => DIMENSION_CLASS,
            Self::Resource => RESOURCE_CLASS,
            Self::Attribute => ATTRIBUTE_CLASS,
        }
    }

    pub fn xml(self) -> &'static str {
        match self {
            Self::Dimension => "Dimension",
            Self::Resource => "Resource",
            Self::Attribute => "Attribute",
        }
    }
}
pub const SOURCE_TYPE_SLOTS: &[(&str, u32)] = &[
    ("Record", 0),
    ("Manager", 1),
    ("Selection", 2),
    ("List", 3),
    ("RecordSet", 4),
    ("RecordKey", 5),
    ("RecordManager", 6),
];
pub const PRESENTATIONS: &[&str] = &[
    "ListPresentation",
    "ExtendedListPresentation",
    "RecordPresentation",
    "ExtendedRecordPresentation",
    "Explanation",
];
