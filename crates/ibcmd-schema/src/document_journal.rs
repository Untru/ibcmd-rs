//! DocumentJournal first-publication schema and service model.
pub const KIND: &str = "DocumentJournal";
pub const CLASS: &str = "4612bd75-71b7-4a5c-8cc5-2b0b65f9fa0d";
pub const TABLE_KIND: &str = KIND;
pub const SOURCE_TYPE_SLOTS: &[(&str, u32)] = &[("Selection", 0), ("List", 1), ("Manager", 2)];
pub const BY_DOCUMENT: &str = "ByDoc";
pub const BY_DOCUMENT_DATE: &str = "ByDocDate";
