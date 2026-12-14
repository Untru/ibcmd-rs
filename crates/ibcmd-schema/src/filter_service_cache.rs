//! Initial filter-criterion cache vocabulary measured on both native profiles.
pub const KIND: &str = "FilterCriterion";
pub const RUSSIAN_KIND: &str = "КритерийОтбора";
pub const FORMAT_VERSION: i64 = 2;
pub const MANAGER_CATEGORY: &str = "Manager";
pub const MANAGER_SLOT: u32 = 0;
pub const LIST_CATEGORY: &str = "List";
pub const LIST_SLOT: u32 = 2;
pub const PRESENTATIONS: &[&str] = &[
    "ListPresentation",
    "ExtendedListPresentation",
    "Explanation",
];
