//! Native first-publication characteristic-chart layout (8.3.27, 8.5.1).
pub const KIND: &str = "ChartOfCharacteristicTypes";
pub const CLASS: &str = "82a1b659-b220-4d94-a9bd-14d757b95a48";
pub const TABLE_KIND: &str = "Chrc";
pub const STATE_KIND: &str = "ChrcSInf";
pub const OBJECT_SET: &str = "8f03014d-120b-4706-a0d8-d914e8fb56f3";
pub const NO_HISTORY: &str = "DontUse";
pub const WHOLE_CHART_CODE_SERIES: &str = "WholeCharacteristicKind";
pub const FIXED_CODE: &str = "Fixed";
pub const VARIABLE_CODE: &str = "Variable";
pub const PATTERN_TAG: &str = "Pattern";
pub const STRING_TAG: &str = "S";
pub const REFERENCE_XDTO: &str = "ChartOfCharacteristicTypesRef";
pub const OBJECT_XDTO: &str = "ChartOfCharacteristicTypesObject";
pub const SECTION_ROW_XDTO: &str = "ChartOfCharacteristicTypesTabularSectionRow";
/// Strict generated pair order in the stored owner descriptor/XML.
pub const DESCRIPTOR_GENERATED: &[&str] = &[
    "Object",
    "Ref",
    "Selection",
    "List",
    "Characteristic",
    "Manager",
];
/// Native TypeIndex independently orders the named Manager and
/// Characteristic pairs and assigns their service category numbers.
pub const TYPE_INDEX_GENERATED: &[(&str, u32)] = &[
    ("Object", 0),
    ("Ref", 1),
    ("Selection", 2),
    ("List", 3),
    ("Manager", 5),
    ("Characteristic", 4),
];
#[derive(Clone, Copy)]
pub enum XdtoPropertyKind {
    Boolean,
    String,
    OwnReference,
    TypeDescription,
}
pub struct XdtoProperty {
    pub name: &'static str,
    pub kind: XdtoPropertyKind,
    pub hierarchy_only: bool,
    pub optional: bool,
}
const fn property(
    name: &'static str,
    kind: XdtoPropertyKind,
    hierarchy_only: bool,
    optional: bool,
) -> XdtoProperty {
    XdtoProperty {
        name,
        kind,
        hierarchy_only,
        optional,
    }
}
pub const STANDARD_XDTO_PROPERTIES: &[XdtoProperty] = &[
    property("IsFolder", XdtoPropertyKind::Boolean, true, false),
    property("Ref", XdtoPropertyKind::OwnReference, false, false),
    property("DeletionMark", XdtoPropertyKind::Boolean, false, false),
    property("Parent", XdtoPropertyKind::OwnReference, true, false),
    property("Code", XdtoPropertyKind::String, false, false),
    property("Description", XdtoPropertyKind::String, false, false),
    property("ValueType", XdtoPropertyKind::TypeDescription, false, false),
    property("PredefinedDataName", XdtoPropertyKind::String, false, true),
];
pub const BY_PREDEFINED: &str = "ByPredefinedIDNotUniq";
pub const BY_CODE: &str = "ByCode";
pub const BY_DESCRIPTION: &str = "ByDescr";
pub const BY_PARENT_CODE: &str = "ByParentCode";
pub const BY_PARENT_DESCRIPTION: &str = "ByParentDescr";
pub const PRESENTATIONS: &[&str] = &[
    "ListPresentation",
    "ExtendedListPresentation",
    "ObjectPresentation",
    "ExtendedObjectPresentation",
    "Explanation",
];
