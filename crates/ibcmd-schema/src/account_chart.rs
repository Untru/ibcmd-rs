//! Measured first-publication ChartOfAccounts layout, both supported profiles.
pub const LEGACY_COMPATIBILITY: &str = "Version8_1";
pub const AUTOMATIC_UPDATE: &str = "Auto";
pub const KIND: &str = "ChartOfAccounts";
pub const CLASS: &str = "238e7e88-3c5f-48b2-8a3b-81ebbecb20ed";
pub const STATE_KIND: &str = "AccSInf";
pub const TABLE_KIND: &str = "Acc";
pub const NO_HISTORY: &str = "DontUse";
pub const CODE_SERIES: &[&str] = &["WholeChartOfAccounts", "WithinSubordination"];
pub const GENERATED: &[&str] = &[
    "Object",
    "Ref",
    "Selection",
    "List",
    "Manager",
    "ExtDimensionTypes",
    "ExtDimensionTypesRow",
];
pub const REFERENCE_XDTO: &str = "ChartOfAccountsRef";
pub const OBJECT_XDTO: &str = "ChartOfAccountsObject";
pub const SECTION_ROW_XDTO: &str = "ChartOfAccountsTabularSectionRow";
pub const PRESENTATIONS: &[&str] = &[
    "ListPresentation",
    "ExtendedListPresentation",
    "ObjectPresentation",
    "ExtendedObjectPresentation",
    "Explanation",
];

#[derive(Clone, Copy)]
pub enum XdtoKind {
    Boolean,
    String,
    OwnReference,
    AccountType,
}
pub struct XdtoProperty {
    pub name: &'static str,
    pub kind: XdtoKind,
    pub ordered_only: bool,
    pub optional: bool,
}
const fn property(
    name: &'static str,
    kind: XdtoKind,
    ordered_only: bool,
    optional: bool,
) -> XdtoProperty {
    XdtoProperty {
        name,
        kind,
        ordered_only,
        optional,
    }
}
pub const STANDARD_XDTO_PROPERTIES: &[XdtoProperty] = &[
    property("Ref", XdtoKind::OwnReference, false, false),
    property("DeletionMark", XdtoKind::Boolean, false, false),
    property("Parent", XdtoKind::OwnReference, false, false),
    property("Code", XdtoKind::String, false, false),
    property("Description", XdtoKind::String, false, false),
    property("Order", XdtoKind::String, true, false),
    property("Type", XdtoKind::AccountType, false, false),
    property("OffBalance", XdtoKind::Boolean, false, false),
    property("PredefinedDataName", XdtoKind::String, false, true),
];
