//! Native Designer omission defaults observed when importing compact root
//! metadata on 8.3.27.2214 and 8.5.1.1529. These are source semantics, not
//! a defaulting rule for other kinds, extensions or malformed explicit fields.

pub const COMMON_MODULE_COMPACT_PROPERTIES: &[&str] = &["Name", "Synonym", "Comment", "Server"];
pub const DOCUMENT_COMPACT_PROPERTIES: &[&str] = &["Name", "Synonym", "Comment"];

pub const COMMON_MODULE_DEFAULTS: &[(&str, &str)] = &[
    ("Global", "false"),
    ("ClientManagedApplication", "false"),
    ("ExternalConnection", "false"),
    ("ClientOrdinaryApplication", "true"),
    ("ServerCall", "false"),
    ("Privileged", "false"),
    ("ReturnValuesReuse", "DontUse"),
];

pub const DOCUMENT_DEFAULTS: &[(&str, &str)] = &[
    ("UseStandardCommands", "true"),
    ("Numerator", ""),
    ("NumberType", "String"),
    ("NumberLength", "9"),
    ("NumberAllowedLength", "Variable"),
    ("NumberPeriodicity", "Nonperiodical"),
    ("CheckUnique", "true"),
    ("Autonumbering", "true"),
    ("Characteristics", ""),
    ("BasedOn", ""),
    ("CreateOnInput", "Use"),
    ("SearchStringModeOnInputByString", "Begin"),
    ("FullTextSearchOnInputByString", "DontUse"),
    ("ChoiceDataGetModeOnInputByString", "Directly"),
    ("DefaultObjectForm", ""),
    ("DefaultListForm", ""),
    ("DefaultChoiceForm", ""),
    ("AuxiliaryObjectForm", ""),
    ("AuxiliaryListForm", ""),
    ("AuxiliaryChoiceForm", ""),
    ("Posting", "Allow"),
    ("RealTimePosting", "Allow"),
    ("RegisterRecordsDeletion", "AutoDeleteOnUnpost"),
    ("RegisterRecordsWritingOnPost", "WriteSelected"),
    ("SequenceFilling", "AutoFill"),
    ("RegisterRecords", ""),
    ("PostInPrivilegedMode", "true"),
    ("UnpostInPrivilegedMode", "true"),
    ("IncludeHelpInContents", "false"),
    ("DataLockFields", ""),
    ("DataLockControlMode", "Managed"),
    ("FullTextSearch", "Use"),
    ("ObjectPresentation", ""),
    ("ExtendedObjectPresentation", ""),
    ("ListPresentation", ""),
    ("ExtendedListPresentation", ""),
    ("Explanation", ""),
    ("ChoiceHistoryOnInput", "Auto"),
    ("DataHistory", "DontUse"),
    ("UpdateDataHistoryImmediatelyAfterWrite", "false"),
    ("ExecuteAfterWriteDataHistoryVersionProcessing", "false"),
];

pub const DOCUMENT_DEFAULT_INPUT_FIELD: &str = "StandardAttribute.Number";
