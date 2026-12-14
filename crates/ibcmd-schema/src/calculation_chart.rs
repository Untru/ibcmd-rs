//! Measured first-publication calculation chart and register vocabulary.
pub const CHART_KIND: &str = "ChartOfCalculationTypes";
pub const CHART_CLASS: &str = "30b100d6-b29f-47ac-aec7-cb8ca8a54767";
pub const CHART_TABLE: &str = "CKinds";
pub const DISPLACEMENT_TABLE: &str = "CKindsDN";
pub const REGISTER_KIND: &str = "CalculationRegister";
pub const REGISTER_CLASS: &str = "f2de87a8-64e5-45eb-a22d-b3aedab050e7";
pub const REGISTER_TABLE: &str = "CRg";
pub const REGISTER_SET: &str = "7d1d8e6f-ac14-4591-9de5-ac13d7220fa9";
pub const REGISTER_SET_SLOT: u32 = 4;
pub const REGISTER_RUSSIAN: &str = "РегистрРасчета";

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
pub const REGISTER_GENERATED: &[(&str, u32)] = &[
    ("Record", 0),
    ("Manager", 1),
    ("Selection", 2),
    ("List", 3),
    ("RecordSet", 4),
    ("RecordKey", 5),
    ("Recalcs", 6),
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
pub const REGISTER_EMPTY_PROPERTIES: &[&str] = &[
    "Schedule",
    "ScheduleValue",
    "ScheduleDate",
    "DefaultListForm",
    "AuxiliaryListForm",
];
pub const CHART_PRESENTATIONS: &[&str] = &[
    "ObjectPresentation",
    "ExtendedObjectPresentation",
    "ListPresentation",
    "ExtendedListPresentation",
    "Explanation",
];
pub const REGISTER_PRESENTATIONS: &[&str] = &[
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
pub const REGISTER_XDTO_PROPERTIES: &[&str] = &[
    "Recorder",
    "Active",
    "RegistrationPeriod",
    "CalculationType",
    "ReversingEntry",
    "BegOfBasePeriod",
    "EndOfBasePeriod",
];
pub const CODE_TYPE: &str = "String";
pub const CODE_LENGTH_KIND: &str = "Variable";
pub const NO_DEPENDENCE: &str = "DontUse";
pub const NO_DATA_HISTORY: &str = "DontUse";
pub const PERIODICITY: &str = "Month";
pub const NO_FULL_TEXT: &str = "DontUse";
