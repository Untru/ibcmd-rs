//! Measured first-publication calculation chart vocabulary.
pub const CHART_KIND: &str = "ChartOfCalculationTypes";
pub const CHART_CLASS: &str = "30b100d6-b29f-47ac-aec7-cb8ca8a54767";
pub const CHART_TABLE: &str = "CKinds";
pub const DISPLACEMENT_TABLE: &str = "CKindsDN";

// Native cache order is independent of descriptor layout order.
pub const CHART_GENERATED: &[(&str, u32)] = &[
    ("Object", 0),
    ("Ref", 1),
    ("Selection", 2),
    ("List", 3),
    ("Manager", 4),
    ("DisplacingCalculationTypes", 5),
    ("DisplacingCalculationTypesRow", 6),
    ("LeadingCalculationTypes", 9),
    ("LeadingCalculationTypesRow", 10),
    ("BaseCalculationTypes", 7),
    ("BaseCalculationTypesRow", 8),
];
pub const CHART_EMPTY_PROPERTIES: &[&str] = &[
    "BasedOn",
    "BaseCalculationTypes",
    "Characteristics",
    "DataLockFields",
    "DefaultObjectForm",
    "DefaultListForm",
    "DefaultChoiceForm",
    "AuxiliaryObjectForm",
    "AuxiliaryListForm",
    "AuxiliaryChoiceForm",
];
pub const CHART_PRESENTATIONS: &[&str] = &[
    "ObjectPresentation",
    "ExtendedObjectPresentation",
    "ListPresentation",
    "ExtendedListPresentation",
    "Explanation",
];
pub const CHART_XDTO_PROPERTIES: &[&str] = &[
    "Ref",
    "DeletionMark",
    "Code",
    "Description",
    "ActionPeriodIsBasic",
    "PredefinedDataName",
    "LeadingCalculationTypes",
    "DisplacingCalculationTypes",
];
pub const CODE_TYPE: &str = "String";
pub const CODE_LENGTH_KIND: &str = "Variable";
pub const NO_DEPENDENCE: &str = "DontUse";
pub const NO_DATA_HISTORY: &str = "DontUse";
