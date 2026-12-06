//! Measured first-publication accumulation-register layouts.
pub const KIND: &str = "AccumulationRegister";
pub const CLASS: &str = "b64d9a40-1642-11d6-a3c7-0050bae0a776";
pub const RESOURCE_CLASS: &str = "b64d9a41-1642-11d6-a3c7-0050bae0a776";
pub const ATTRIBUTE_CLASS: &str = "b64d9a42-1642-11d6-a3c7-0050bae0a776";
pub const DIMENSION_CLASS: &str = "b64d9a43-1642-11d6-a3c7-0050bae0a776";
pub const RECORD_SET_TYPE_SET: &str = "8c14f598-c69f-412d-bc22-8bd651798244";
pub const RECORD_SET_SLOT: u32 = 4;
pub const SOURCE_TYPE_SLOTS: &[(&str, u32)] = &[
    ("Record", 0),
    ("Manager", 1),
    ("Selection", 2),
    ("List", 3),
    ("RecordSet", 4),
    ("RecordKey", 5),
];
pub const PRESENTATIONS: &[&str] = &[
    "ListPresentation",
    "ExtendedListPresentation",
    "Explanation",
];
pub const TABLE_KIND: &str = "AccumRg";
pub const BALANCE_TOTALS_KIND: &str = "AccumRgT";
pub const TURNOVER_TOTALS_KIND: &str = "AccumRgTn";
pub const AGG_DIMS_KIND: &str = "AccumRgAggDims";
pub const AGG_GRID_KIND: &str = "AccumRgAggGridK";
pub const AGG_OPT_KIND: &str = "AccumRgAggOptK";
pub const DELTA_KIND: &str = "AccumRgDlK";
pub const BUFFER_KIND: &str = "AccumRgBfK";
pub const STATE_KIND: &str = "AccumRgSt";
pub const OPTION_KIND: &str = "AccumRgOpt";
pub const DIMENSION_INDEX: &str = "ByDims";
pub const PROPERTY_INDEX: &str = "ByProperty";
pub const RUSSIAN_KIND: &str = "РегистрНакопления";
pub const BALANCE: &str = "Balance";
pub const TURNOVERS: &str = "Turnovers";
pub const UNUSED: &str = "DontUse";
pub const VIRTUAL_TABLES: &[(&str, &str, i64)] = &[
    ("Turnovers", "Обороты", 4),
    ("Balance", "Остатки", 3),
    ("BalanceAndTurnovers", "ОстаткиИОбороты", 5),
];
pub const MAX_AGGREGATE_DIMENSIONS: usize = 30;
pub const SPLIT_MIN_PERIOD: [u16; 6] = [3999, 11, 1, 0, 0, 0];

pub fn dictionary_kind(ordinal: usize) -> String {
    format!("AccumRgAggDict{}h", ordinal + 1)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MemberKind {
    Resource,
    Attribute,
    Dimension,
}
impl MemberKind {
    pub fn from_xml(name: &str) -> Option<Self> {
        match name {
            "Resource" => Some(Self::Resource),
            "Attribute" => Some(Self::Attribute),
            "Dimension" => Some(Self::Dimension),
            _ => None,
        }
    }
    pub fn class(self) -> &'static str {
        match self {
            Self::Resource => RESOURCE_CLASS,
            Self::Attribute => ATTRIBUTE_CLASS,
            Self::Dimension => DIMENSION_CLASS,
        }
    }
}

/// Native first creation materializes only ordinary Index declarations.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MemberIndex {
    None,
    Plain,
    AdditionalOrder,
}
impl MemberIndex {
    pub fn from_xml(value: &str) -> Option<Self> {
        match value {
            "DontIndex" => Some(Self::None),
            "Index" => Some(Self::Plain),
            "IndexWithAdditionalOrder" => Some(Self::AdditionalOrder),
            _ => None,
        }
    }
}
