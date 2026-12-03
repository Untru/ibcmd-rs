//! DocumentJournal first-publication schema and service model.
pub const KIND: &str = "DocumentJournal";
pub const CLASS: &str = "4612bd75-71b7-4a5c-8cc5-2b0b65f9fa0d";
pub const COLUMN_KIND: &str = "Column";
pub const COLUMN_CLASS: &str = "5aee69df-0513-4c6c-9815-103102471712";
pub const FORM_KIND: &str = "Form";
pub const FORM_CLASS: &str = "ec81ad10-ca07-11d5-b9a5-0050bae0a95d";
pub const TABLE_KIND: &str = KIND;
pub const SOURCE_TYPE_SLOTS: &[(&str, u32)] = &[("Selection", 0), ("List", 1), ("Manager", 2)];
pub const BY_DOCUMENT: &str = "ByDoc";
pub const BY_DOCUMENT_DATE: &str = "ByDocDate";
pub const BY_FIELD: &str = "ByField";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnIndex {
    None,
    Index,
    AdditionalOrder,
}

impl ColumnIndex {
    pub fn from_xml(value: &str) -> Option<Self> {
        Some(match value {
            "DontIndex" => Self::None,
            "Index" => Self::Index,
            "IndexWithAdditionalOrder" => Self::AdditionalOrder,
            _ => return None,
        })
    }

    /// Indexing enumeration stored on an applicable common attribute.
    pub fn from_stored(value: i64) -> Option<Self> {
        Some(match value {
            0 => Self::None,
            1 => Self::Index,
            2 => Self::AdditionalOrder,
            _ => return None,
        })
    }
}

/// Native type pattern primitives whose competing qualifiers have a measured
/// merge contract for a column. Distinguish a primitive from a reference
/// even if its synthetic type-order key happens to match a reference UUID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnQualifier {
    String,
    Number,
    Date,
}

impl ColumnQualifier {
    pub fn from_tag(tag: &str) -> Option<Self> {
        Some(match tag {
            "S" => Self::String,
            "N" => Self::Number,
            "D" => Self::Date,
            _ => return None,
        })
    }

    /// A date-only or time-only qualifier; an absent qualifier is datetime.
    pub fn valid_date_fraction(tag: &str) -> bool {
        matches!(tag, "D" | "T")
    }
}
