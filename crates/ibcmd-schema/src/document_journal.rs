//! DocumentJournal first-publication schema and service model.
pub const KIND: &str = "DocumentJournal";
pub const CLASS: &str = "4612bd75-71b7-4a5c-8cc5-2b0b65f9fa0d";
pub const TABLE_KIND: &str = KIND;
pub const SOURCE_TYPE_SLOTS: &[(&str, u32)] = &[("Selection", 0), ("List", 1), ("Manager", 2)];
pub const BY_DOCUMENT: &str = "ByDoc";
pub const BY_DOCUMENT_DATE: &str = "ByDocDate";
pub use crate::common_attribute::DOCUMENT_INDEX_KIND as BY_FIELD;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnIndex {
    None,
    Index,
    AdditionalOrder,
}

impl ColumnIndex {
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
