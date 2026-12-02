//! Initial filter-criterion cache vocabulary measured on both native profiles.
pub const KIND: &str = "FilterCriterion";
pub const RUSSIAN_KIND: &str = "КритерийОтбора";
pub const FORMAT_VERSION: i64 = 2;
pub const MANAGER_CATEGORY: &str = "Manager";
pub const MANAGER_SLOT: u32 = 0;
pub const LIST_CATEGORY: &str = "List";
pub const LIST_SLOT: u32 = 2;
/// DBNames kind for the additional initial index of a document's main field.
pub const BY_FIELD_KIND: &str = "ByField";
/// One mapping record per represented physical member.
pub const MEMBER_MAPPING_COUNT: i64 = 1;
/// Reference tuple marker used for both member and optional tabular section.
pub const MEMBER_REFERENCE_TAG: i64 = 0;
pub const PRESENTATIONS: &[&str] = &[
    "ListPresentation",
    "ExtendedListPresentation",
    "Explanation",
];
