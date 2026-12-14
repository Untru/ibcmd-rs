//! Measured ordinary first-publication InformationRegister wire vocabulary.
pub const KIND: &str = "InformationRegister";
pub const CLASS: &str = "13134201-f60b-11d5-a3c7-0050bae0a776";
pub const RESOURCE_CLASS: &str = "13134202-f60b-11d5-a3c7-0050bae0a776";
pub const DIMENSION_CLASS: &str = "13134203-f60b-11d5-a3c7-0050bae0a776";
pub const ATTRIBUTE_CLASS: &str = "a2207540-1400-11d6-a3c7-0050bae0a776";
/// Child class in the registry. The command property map uses the common
/// command identity class for both common and inline command properties.
pub const COMMAND_CLASS: &str = "b44ba719-945c-445c-8aab-1088fa4df16e";
pub const COMMAND_XML: &str = crate::metadata_kind::COMMAND_KIND;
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
pub const INDEPENDENT: &str = "Independent";
pub const SUBORDINATE: &str = "RecorderSubordinate";
pub const NONPERIODIC: &str = "Nonperiodical";
pub const PERIODIC: &[&str] = &["Second", "Day", "Month", "Quarter", "Year"];
pub const NO_DATA_HISTORY: &str = "DontUse";
pub const NO_INDEX: &str = "DontIndex";
pub const DEFAULT_BINARY_LOCATION: &str = "DontUse";
pub const BINARY_PATTERN_TAG: &str = "R";

#[derive(Clone, Copy, PartialEq, Eq)]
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

/// The write mode belongs to the register, not to one of its fields.
pub fn is_write_mode_path(path: &[String]) -> bool {
    matches!(path, [_, kind, properties, property]
        if kind == KIND && properties == "Properties" && property == "WriteMode")
}
