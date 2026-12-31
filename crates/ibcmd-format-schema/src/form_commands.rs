//! Single-source bidirectional registries for managed-form standard commands,
//! excluded command UUIDs, object standard-command ordinals, and shared wire
//! type UUIDs across `ibcmd-form-body`, `ibcmd-form-native`, `ibcmd-form-writer`,
//! `ibcmd-form-schema`, and `ibcmd-ir`.

// ---------------------------------------------------------------------------
// Shared managed-form wire type & command UUID constants
// ---------------------------------------------------------------------------

pub const FORM_USE_FOR_FOLDERS_AND_ITEMS_UUID: &str = "59ef2b80-c86b-11d5-a3c1-0050bae0a776";
pub const FORM_STANDARD_PERIOD_UUID: &str = "2fdc88ec-7c9b-43cd-8ba5-873f043bdd88";
pub const FORM_GLOBAL_COMMAND_SOURCE_TYPE_UUID: &str = "2ef6d6fa-847a-485e-8684-d37a3ab5efb8";
pub const FORM_AUTO_TIME_UUID: &str = "adeb08a0-415c-11d6-b9d1-0050bae0a95d";
pub const FORM_USE_POSTING_MODE_UUID: &str = "20d89b09-bd04-4304-a8c7-4d07fac6338a";
pub const FORM_AUTO_SHOW_STATE_UUID: &str = "f26c3706-a6ca-45cb-869a-e6ad38cd5f78";
pub const FORM_REPORT_FORM_TYPE_UUID: &str = "acbc2eeb-2efb-48e4-b78a-661fd09fcf80";
pub const FORM_REPORT_RESULT_VIEW_MODE_UUID: &str = "b9311bea-b26b-4ae0-8b5d-7b64048fd2df";
pub const FORM_VIEW_MODE_APPLICATION_ON_SET_REPORT_RESULT_UUID: &str =
    "874260df-7e23-4f02-9e10-5794914b5adf";
pub const FORM_REPORT_ATTRIBUTE_REF_UUID: &str = "11cfd3e0-86f8-4480-aaa5-dc6a6ccac689";
pub const FORM_UPDATE_ON_DATA_CHANGE_UUID: &str = "eac7bfa0-10b4-4369-996c-d258871ad519";
pub const FORM_COMMAND_CUSTOMIZE_FORM_UUID: &str = "198ea630-fda2-4cda-8a23-f999f4c67ee6";
pub const FORM_DYNAMIC_LIST_TYPE_UUID: &str = "65abad24-838b-4987-8b35-ed9e2bd4d9c8";
pub const FORM_VALUE_LIST_TYPE_UUID: &str = "4772b3b4-f4a3-49c0-a1a5-8cb5961511a3";
pub const FORM_VALUE_TABLE_COLUMN_BINDING_UUID: &str = "5bdad865-f2c5-434b-8041-ba4aad3b6687";
pub const FORM_LOCALIZED_STRING_TYPE_UUID: &str = "87024738-fc2a-4436-ada1-df79d395c424";
pub const FORM_METADATA_OBJECT_REFERENCE_TYPE_UUID: &str = "fc01b5df-97fe-449b-83d4-218a090e681e";
pub const FORM_TABLE_SETTINGS_VIEW_MODE_UUID: &str = "c04ead79-749a-4981-915e-6fcb144f44e4";
pub const FORM_VALUE_TABLE_INDEX_BINDING_UUID: &str = "e67e2953-cebe-4d97-bb93-12b17e6384f8";
pub const FORM_OBJECT_SETTINGS_COMPOSER_MEMBER_UUID: &str = "b9754f01-29e9-11d6-a3c7-0050bae0a776";

pub const TABLE_ADD_AUTO_SELECTED_FIELD_UUID: &str = "eaab4e19-897e-464c-9674-262fddb1dce9";
pub const TABLE_ADD_SELECTED_FIELD_UUID: &str = "481fc962-f834-43a5-92c0-c937fb2d33e7";
pub const TABLE_ADD_SELECTED_FIELD_GROUP_UUID: &str = "29258972-8ac5-4a5a-8586-742fcf406695";
pub const TABLE_GROUP_SELECTED_FIELDS_UUID: &str = "385b7651-6417-4e04-b035-37815425224b";
pub const TABLE_UNGROUP_SELECTED_FIELDS_UUID: &str = "b659b014-d383-4dc0-87fa-312d1e4c4697";
pub const TABLE_SELECT_ALL_UUID: &str = "51c99108-107c-43e1-8918-e48835bf2495";
pub const TABLE_DESELECT_ALL_UUID: &str = "03022d03-1986-4dc4-93c2-03d995332357";

pub const NIL_UUID: &str = "00000000-0000-0000-0000-000000000000";
pub const DEFAULT_BORDER_STYLE_UUID: &str = "48312c09-257f-4b29-b280-284dd89efc1e";
pub const FORM_REPORT_VARIANT_LIST_ITEM_UUID: &str = "1e512aab-1b41-4ef6-9375-f0137be9dd91";
pub const FORM_STANDARD_BEGINNING_DATE_UUID: &str = "0387f3a2-7df5-4804-948b-4580a51e4a15";
pub const FORM_SETTINGS_COMPOSER_TYPE_UUID: &str = "cab0d12b-3c88-4993-8edc-8c3827cadc7d";
pub const FORM_TYPE_DESCRIPTION_TYPE_UUID: &str = "f5c65050-3bbb-11d5-b988-0050bae0a95d";

pub use crate::builtin_types::ARRAY_VALUE_TYPE as DYNAMIC_LIST_KEY_FIELDS_ARRAY_UUID;
pub const DYNAMIC_LIST_KIND_FILTER_UUID: &str = "f6841c6b-6c71-4c82-ae9e-d08b49db326c";
pub const DYNAMIC_LIST_KIND_ORDER_UUID: &str = "11743ff3-2db3-4cfc-9404-90ed8209437f";
pub const DYNAMIC_LIST_KIND_APPEARANCE_UUID: &str = "93de27ad-a2d8-4b10-a82b-483c9b0648fe";
pub const DYNAMIC_LIST_KIND_GROUP_UUID: &str = "e2e2f2e9-e309-4212-9c70-3ab32dd93b4d";
pub const DYNAMIC_LIST_KIND_DATA_PARAMETERS_UUID: &str = "6217eee1-6289-49d2-9315-d87888cd2d62";
pub const DYNAMIC_LIST_DEFAULT_FILTER_ID: &str = "dfcece9d-5077-440b-b6b3-45a5cb4538eb";
pub const DYNAMIC_LIST_DEFAULT_ORDER_ID: &str = "88619765-ccb3-46c6-ac52-38e9c992ebd4";
pub const DYNAMIC_LIST_DEFAULT_APPEARANCE_ID: &str = "b75fecce-942b-4aed-abc9-e6a02e460fb3";
pub const DYNAMIC_LIST_ITEMS_DEFAULT_ID: &str = "911b6018-f537-43e8-a417-da56b22f9aec";

/// Maps a standard command UUID owned by `item_tag` (`FormattedDocumentField`,
/// `PDFDocumentField`, `GraphicalSchemaField`, `SpreadSheetDocumentField`,
/// `PlannerField`, `Table`) back to its canonical command name using the single
/// [`ITEM_STANDARD_COMMAND_UUIDS`] table.
pub fn item_standard_command_suffix(item_tag: &str, uuid: &str) -> Option<&'static str> {
    ITEM_STANDARD_COMMAND_UUIDS
        .iter()
        .find_map(|(tag, _, name, candidate)| {
            (*tag == item_tag && candidate.eq_ignore_ascii_case(uuid)).then_some(*name)
        })
}

/// Platform standard command groups (11 groups; the 5 `Form*` groups are also
/// returned by [`form_standard_command_group_name`]).
pub const COMMON_COMMAND_GROUPS: [(&str, &str); 11] = [
    (
        "77ea1b8f-dd79-4717-9dba-5628e7f348cf",
        "NavigationPanelOrdinary",
    ),
    (
        "bc80566a-86a5-4e87-acd4-872239385a2e",
        "NavigationPanelSeeAlso",
    ),
    (
        "1af6d528-0b86-4fba-ab95-bd7475db03ba",
        "NavigationPanelImportant",
    ),
    ("4f499c31-050b-47c5-aa84-d0366c0a0da8", "ActionsPanelCreate"),
    (
        "5b360bff-01a1-49b6-93d2-26e7e8e3a038",
        "ActionsPanelReports",
    ),
    ("aabb34e1-98c1-4bd0-bf7f-243f95437b44", "ActionsPanelTools"),
    (
        "dc2ade0f-383e-4c78-85f2-c0dabc0e2dc0",
        "FormCommandBarCreateBasedOn",
    ),
    (
        "cb50f5c0-8013-4262-93a2-f0db379d6b6b",
        "FormCommandBarImportant",
    ),
    (
        "eacad741-96b9-4b3a-bf79-dde9ecead1a1",
        "FormNavigationPanelGoTo",
    ),
    (
        "8ab1540c-0bfa-4fa6-a1e1-5d5069efc7d8",
        "FormNavigationPanelSeeAlso",
    ),
    (
        "dc11a6be-de1f-4b64-a7a5-9b17bf4ec9f2",
        "FormNavigationPanelImportant",
    ),
];

pub const COMMON_COMMAND_GROUP_UUIDS: &[(&str, &str)] = &COMMON_COMMAND_GROUPS;

/// Maps a standard command group name (`NavigationPanel*`, `ActionsPanel*`,
/// `FormCommandBar*`, `FormNavigationPanel*`) to its UUID.
pub fn common_command_group_uuid(reference: &str) -> Option<&'static str> {
    let trimmed = reference.trim();
    COMMON_COMMAND_GROUP_UUIDS
        .iter()
        .find_map(|(uuid, name)| (*name == trimmed).then_some(*uuid))
}

/// Maps a form-scoped standard command group UUID (`FormCommandBar*` /
/// `FormNavigationPanel*`) back to its canonical name.
pub fn form_standard_command_group_name(uuid: &str) -> Option<&'static str> {
    COMMON_COMMAND_GROUP_UUIDS
        .iter()
        .find_map(|(id, name)| (*id == uuid && name.starts_with("Form")).then_some(*name))
}

/// Maps a `Form.StandardCommand.<Name>` full command string to its UUID for
/// the base-free writer and existing-layout fallback.
pub fn form_base_free_standard_command_uuid(command_name: &str) -> Option<&'static str> {
    let suffix = command_name.strip_prefix("Form.StandardCommand.")?;
    match suffix {
        "Close" => form_standard_command_uuid("", suffix),
        "Create" | "Help" | "Cancel" => form_standard_command_uuid("xs:string", suffix)
            .or_else(|| form_standard_excluded_command_uuid(suffix)),
        _ => None,
    }
}

/// Maps a `FormattedDocumentField` standard command UUID to its canonical name.
pub fn form_formatted_document_standard_command_suffix(uuid: &str) -> Option<&'static str> {
    item_standard_command_suffix("FormattedDocumentField", uuid)
}

/// Maps a `PDFDocumentField` standard command UUID to its canonical name.
pub fn form_pdf_document_standard_command_suffix(uuid: &str) -> Option<&'static str> {
    item_standard_command_suffix("PDFDocumentField", uuid)
}

/// Maps a `GraphicalSchemaField` standard command UUID to its canonical name.
pub fn form_graphical_schema_standard_command_suffix(uuid: &str) -> Option<&'static str> {
    item_standard_command_suffix("GraphicalSchemaField", uuid)
}

/// Maps a `SpreadSheetDocumentField` standard command UUID to its canonical name.
pub fn form_spreadsheet_document_standard_command_suffix(uuid: &str) -> Option<&'static str> {
    item_standard_command_suffix("SpreadSheetDocumentField", uuid)
}

/// Maps a root-form table excluded command UUID evidenced in `Form/CommandSet` lists.
pub fn form_root_table_excluded_command_name(uuid: &str) -> Option<&'static str> {
    match uuid {
        "1ba5803f-cfd6-4fd4-b31f-8f98015de04d" => Some("Preview"),
        "174e58ce-82ad-4787-b956-9367937f7971" => Some("ChangeHistory"),
        "8969c93a-23e5-4bef-941d-aaef315858d2"
        | "daa306cd-a78a-4e74-a14c-739daba624cb"
        | "d8e20c4d-3519-49aa-80e5-d6d66fee741a"
        | "714d44cc-63da-4431-b33a-428e398d2a08" => form_table_standard_command_suffix(uuid),
        _ => None,
    }
}

/// Joint excluded-command UUID sets emitted together by settings tables.
pub const FORM_TABLE_SETTINGS_JOINT_EXCLUDED_GROUPS: &[(&[&str], &[&str])] = &[
    (
        &[
            "329bb47c-392f-4779-a1af-347d06bb624b",
            "a10f1c0b-73ec-448f-b6d2-be0c86e95712",
            "e809ae75-11b6-480d-bc87-caf93b28236d",
        ],
        &["AddChart", "AddNestedSchema", "UserSettings"],
    ),
    (
        &[
            "23802256-7145-47c7-b379-8d60ca1b1262",
            "33ff70c9-5df3-4907-9611-7649411f9180",
            "358196aa-1061-458a-8fba-e9cd11081205",
            "3bd8cc97-31ca-4fad-acf4-cc8f4d648a95",
            "46647493-f1bf-4cd6-9110-6bfab80b62de",
            "49a25ff2-06bc-4547-a119-a428f60bdfbf",
        ],
        &[
            "AddTable",
            "Group",
            "LoadSettings",
            "SaveSettings",
            "StandardSettings",
            "Ungroup",
        ],
    ),
];

/// Maps a built-in value-type UUID and integer property-index path to its XML
/// property path (`UseAlways` / `Save` entries).
pub fn form_value_type_property_name(uuid: &str, path: &[i64]) -> Option<&'static str> {
    match (uuid, path) {
        (FORM_STANDARD_PERIOD_UUID, [0]) => Some("Variant"),
        (FORM_STANDARD_PERIOD_UUID, [1]) => Some("StartDate"),
        (FORM_STANDARD_PERIOD_UUID, [2]) => Some("EndDate"),
        (FORM_STANDARD_BEGINNING_DATE_UUID, [0]) => Some("Variant"),
        (FORM_STANDARD_BEGINNING_DATE_UUID, [1]) => Some("Date"),
        (FORM_SETTINGS_COMPOSER_TYPE_UUID, [0]) => Some("Settings"),
        (FORM_SETTINGS_COMPOSER_TYPE_UUID, [0, 1]) => Some("Settings.Filter"),
        (FORM_SETTINGS_COMPOSER_TYPE_UUID, [1]) => Some("UserSettings"),
        (FORM_SETTINGS_COMPOSER_TYPE_UUID, [2]) => Some("FixedSettings"),
        (FORM_VALUE_LIST_TYPE_UUID, [-1]) => Some("ValueType"),
        (FORM_VALUE_LIST_TYPE_UUID, [0]) => Some("Value"),
        (FORM_VALUE_LIST_TYPE_UUID, [1]) => Some("Presentation"),
        (FORM_VALUE_LIST_TYPE_UUID, [2]) => Some("Check"),
        (FORM_VALUE_LIST_TYPE_UUID, [3]) => Some("Picture"),
        _ => None,
    }
}

/// Platform document/chart type UUID by local name.
pub fn platform_document_type_id(local: &str) -> Option<&'static str> {
    Some(match local {
        "TextDocument" => "ebf766b1-f32c-11d3-9851-008048da1252",
        "FormattedDocument" => "151f8778-e2d0-496a-9f02-d9ffd93b57ec",
        "Chart" => "3543ef08-3316-4f7e-9447-0cd0a1cbf1d5",
        "GanttChart" => "3a6e63bf-16aa-42eb-b48c-2fff9670ad2f",
        "GeographicalSchema" => "95de81b0-81c3-4936-9dbb-6400e5c90378",
        _ => return None,
    })
}

/// Local-name built-in platform type UUIDs accepted regardless of XML namespace
/// prefix (`d4p1:`, `d5p1:`, `d7p1:`, `fd:`, `pdfdoc:`, `ent:`, `dcsset:`, etc.).
pub fn form_builtin_local_type_id(local: &str) -> Option<&'static str> {
    platform_document_type_id(local).or(match local {
        "FlowchartContextType" => Some("4af83795-fc2a-48cd-9bea-ce665789a62c"),
        "DataAnalysisTimeIntervalUnitType" => Some("77a01c71-e9b2-4617-af07-c95a4b74548a"),
        "PDFDocument" => Some("48510817-200c-48c2-9973-06cf90840514"),
        "AccountingRecordType" => Some("741ae838-6e42-4ac0-b6a4-17e5604b0669"),
        "ConditionalAppearance" => Some("7dd764b6-b22f-4712-8edc-c0d634340e60"),
        _ => None,
    })
}

/// Platform type-set UUIDs for `<v8:TypeSet>cfg:<Name>` naming a whole family.
pub fn platform_type_set_id(name: &str) -> Option<&'static str> {
    Some(match name {
        "ExchangePlanRef" => "0a52f9de-73ea-4507-81e8-66217bead73a",
        "BusinessProcessRoutePointRef" => "11e5f865-1501-40c6-b4d4-022095a296a5",
        "BusinessProcessRef" => "214fa4d8-6ba4-4748-a5e1-6332b5887780",
        "DocumentRef" => "38bfd075-3e63-4aaa-a93e-94521380d579",
        "EnumRef" => "474c3bf6-08b5-4ddc-a2ad-989cedf11583",
        "ChartOfCalculationTypesRef" => "593cd424-0877-470d-91f9-b90a982059b4",
        "TaskRef" => "6291e9b3-8df5-44e1-b6b2-d9fe008016c0",
        "ChartOfCharacteristicTypesRef" => "99892482-ed55-4fb5-a7f7-20888820a758",
        "ChartOfAccountsRef" => "ac606d60-0209-4159-8e4c-794bc091ce38",
        "CatalogRef" => "e61ef7b8-f3e1-4f4b-8ac7-676e90524997",
        "AnyIBRef" => "280f5f0e-9c8a-49cc-bf6d-4d296cc17a63",
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// Object standard-command ordinals (`<Kind>.<Object>.StandardCommand.<Name>`)
// ---------------------------------------------------------------------------

pub const OBJECT_STANDARD_COMMAND_ORDINALS: &[(&str, &str, u32)] = &[
    ("AccountingRegister", "OpenByRecorder", 1),
    ("AccountingRegister", "OpenList", 0),
    ("ChartOfAccounts", "OpenList", 0),
    ("AccumulationRegister", "OpenByRecorder", 1),
    ("BusinessProcess", "CreateBasedOn", 2),
    ("CalculationRegister", "OpenByRecorder", 1),
    ("Catalog", "Create", 1),
    ("Catalog", "CreateBasedOn", 3),
    ("Catalog", "OpenByValue", 4),
    ("Catalog", "OpenList", 0),
    ("CommonForm", "Open", 100),
    ("DataProcessor", "Open", 0),
    ("Document", "Create", 1),
    ("Document", "CreateBasedOn", 2),
    ("ExchangePlan", "CreateBasedOn", 2),
    ("Document", "OpenList", 0),
    ("DocumentJournal", "OpenList", 0),
    ("FilterCriterion", "OpenByValue", 0),
    ("InformationRegister", "OpenByRecorder", 2),
    ("InformationRegister", "OpenList", 0),
    ("Report", "Open", 0),
];

pub fn object_standard_command_ordinal(kind: &str, name: &str) -> Option<u32> {
    OBJECT_STANDARD_COMMAND_ORDINALS
        .iter()
        .find_map(|(candidate, command, ordinal)| {
            (*candidate == kind && *command == name).then_some(*ordinal)
        })
}

// ---------------------------------------------------------------------------
// Form-level & table/item standard command UUID lookups
// ---------------------------------------------------------------------------

/// Maps a form-level standard command UUID to its canonical suffix name.
pub fn form_standard_command_suffix(uuid: &str) -> Option<&'static str> {
    match uuid {
        FORM_COMMAND_CUSTOMIZE_FORM_UUID => Some("CustomizeForm"),
        "0ce53bd5-a3c5-43e0-b051-54c835a87be5" => Some("CreateByParameter"),
        "fd8f031f-c168-4e1b-8b0c-15eb3057e688" => Some("Refresh"),
        "c32d43de-b820-49d0-bf7a-d70829f48f40" => Some("Delete"),
        "3dd3bd8a-ac1e-44d6-ac83-e7802642a5e2" => Some("Delete"),
        "1cc781aa-f32b-4dc7-996a-6c38c3deda5c" => Some("Delete"),
        "8d7bcd38-1bbb-4dc1-a9ad-cc9d5966ca8e" => Some("Start"),
        "e6a9041f-4d43-4f06-8e17-e95753531565" => Some("StartAndClose"),
        "389ef1f1-97ce-4326-adf5-886b2dead75c" => Some("UndoPosting"),
        "b520ca45-d8db-4982-b128-bb42a6afd911" => Some("FindByCurrentValue"),
        "c9abb6b0-eafd-4505-8312-9a7b6888cbf3" => Some("ChangeHistory"),
        "a2b927a1-35af-43e3-af73-4af22ac2c0fa" => Some("List"),
        "ffc5e8d5-40a7-4893-a590-49bd588f9466" => Some("HierarchicalList"),
        "0b83270d-7f95-4cdd-93c3-342d7991fed5" => Some("Tree"),
        "39c6a2fb-45cc-41b1-853f-967fb68aa1df" => Some("MoveItem"),
        "eb880cb2-a91f-4ad6-afb7-f0e6d7a1b111" => Some("SetDateInterval"),
        "62778a6d-6114-471c-93f7-e1ccd54bd266" => Some("CreateInitialImage"),
        "b08b7a35-583a-4756-b814-0436ff9139c0" => Some("LoadVariant"),
        "0fb774df-ec1c-4e23-9ed1-e089974f74bf" => Some("ReportSettings"),
        "8149a06a-dbf3-4d4d-a275-5385a4196fc7" => Some("CancelEdit"),
        "b0c9afb6-320c-4e36-be21-8f6d48116415" => Some("LoadReportSettings"),
        "03df6ee5-883c-4cc6-b319-d886d1a9b2c8" => Some("NewWindow"),
        "a11fe36e-0b45-4c07-80b3-2346b660a51e" => Some("Print"),
        "7910bb04-ddcc-4e5d-89f0-104c6ad0f187" => Some("SaveReportSettings"),
        "9bffcf73-7b1d-4a8d-bf23-5e051af3ee29" => Some("SaveVariant"),
        "9fea4ba9-7d33-47d4-a271-cb54df4a9b74" => Some("ShowMultipleSelection"),
        "9885f4b6-d830-435f-a0e3-6b70ffe0f85c" => Some("GetURL"),
        "a6d73055-3730-42e7-8934-3145ee987141" => Some("Save"),
        "5d41082e-9619-42ec-b96f-98b082b3a2f0" => Some("Yes"),
        "06ee6a21-061e-47f8-81c5-92ae8b8f3b5d" => Some("No"),
        "68baa1bc-edd1-4d9b-ad80-1d53fb8a7988" => Some("Copy"),
        "342c531d-dc73-458a-8ac4-6a746916a33b" => Some("Copy"),
        "87317f86-057f-477e-9045-2da4e4980199" => Some("PostAndClose"),
        "96e0bc70-f8ff-4732-8119-060923203629" => Some("CancelSearch"),
        "9758d344-4b1d-4dc9-80bd-81060bc18b2a" => Some("OutputList"),
        "1c00edb8-a826-4855-9bde-94dbc5f620e5" => Some("ListSettings"),
        "1f317795-c420-4a30-b594-c492abc55f7a" => Some("Reread"),
        "3a17e914-ec6a-4280-b4df-78914f40522b" => Some("ShowInList"),
        "4f834c38-add1-45e4-a9f3-cefe3efac5c9" => Some("Create"),
        "3772996b-41f4-4c47-a5a8-ea397db424ae" => Some("Close"),
        "6886601d-276c-4d3f-af0a-05c586025608" => Some("Change"),
        "8e2b82cf-d1ea-46b2-afdf-a8d64e66ea2b" => Some("Choose"),
        "bdefa701-6685-453e-a02a-3683d0cc16d3" => Some("Find"),
        "3b8cedbc-8e74-4017-b901-d14b09f32f7a" => Some("Post"),
        "2e86453d-8958-4c9a-a1b4-b15215eedc2e" => Some("SetDeletionMark"),
        "827b541d-30c1-4f06-aecf-92aa496a0835" => Some("SetDeletionMark"),
        "39bb0fe9-771d-4dd5-8a6e-2d16984523af" => Some("Help"),
        "679b62d9-ff72-4329-bf3a-c0c32b311dd2" => Some("Cancel"),
        "32df4349-2607-4c2b-a4b9-bca4a1a28bd7" => Some("WriteAndClose"),
        "952c2984-9955-415a-8235-5c710aabe732" => Some("LoadDynamicListSettings"),
        "d5c3842d-7252-4370-9174-756a6cc553e5" => Some("SaveDynamicListSettings"),
        "d603a249-6eb3-4e38-bb2d-a8a86a8ab156" => Some("DynamicListStandardSettings"),
        "d8772fd1-a3bf-417d-8334-c49968dbb45e" => Some("CreateFolder"),
        "f3613d5c-20c6-46e5-b4d5-7d712ece1296" => Some("OK"),
        "fe558fde-99b3-45d0-a060-9fc2905309f6" => Some("Write"),
        "0ea1a92b-3477-44dd-b152-ea7d411f1c5d" => Some("OpenFromStandaloneServer"),
        "5174ad3f-0569-42fd-8adf-011d8206db6c" => Some("Retry"),
        "174e58ce-82ad-4787-b956-9367937f7971" => Some("ChangeHistory"),
        "b5e6da6b-cec4-450c-876a-6a5f0837f6cc" => Some("Generate"),
        "fb9d7977-258a-440a-9b59-0a650c86f6a2" => Some("ChangeVariant"),
        "aa042316-63ba-4f10-8d39-3935474562d0" => Some("LevelDown"),
        "e44f9b41-bf53-4837-b4d4-f0ff9cdf0feb" => Some("LevelUp"),
        "d7e9e72c-8fa7-430c-a3e9-aeadfd57dfc7" => Some("Ignore"),
        "74c1abd6-b274-4654-baf0-7b8418b792ea" => Some("EndEdit"),
        "239f0103-8de9-4fdf-b485-eb5531da7e51" => Some("SaveValues"),
        "71e0226e-ebb2-4e33-8745-0a94a01bbf15" => Some("RestoreValues"),
        "2cacadf7-8fb3-4ec6-ae2b-0ca3fd311c9e" => Some("Execute"),
        "3328a951-c3c8-4f22-b99e-814f7cea6b82" => Some("ReadChanges"),
        "e7ae2a27-60a2-44ae-ab1d-f307d11c85bf" => Some("ReadChanges"),
        "8b81add7-25af-4df7-a69c-144e3e3e4c8e" => Some("WriteChanges"),
        "a29c4f3a-3b41-480a-a31e-5f9f73aa3216" => Some("WriteChanges"),
        "3ea8bf45-5f33-4545-a3bb-29f80666b627" => Some("ChangeSettingsStructure"),
        "3f01ed62-97f8-465b-b4f7-6517ac2bc994" => Some("Abort"),
        "6f959e83-23ec-4991-901d-575d7ea98868" => Some("Activate"),
        "d82e191e-f052-40ee-8691-00cac5b34629" => Some("CreateInitialImage"),
        "c8f1bd8c-b4d1-46d5-97b3-929b5606b6c3" => Some("StandardSettings"),
        "573e81b7-57eb-45f0-ba4d-ada7c2537a2d" => Some("OpenFromMainServer"),
        "f4613f71-5449-48ed-aea5-de005b272a1d" => Some("SwitchActivity"),
        "4c569466-1af5-4fc1-9b63-7bf6493097bf" => Some("Post"),
        "441362c1-0c86-4f73-bf50-6e1048a2db73" => Some("UndoPosting"),
        "45bea91e-d9e5-4756-b5e6-375ab84b6903" => Some("CompactViewMode"),
        "77fe7401-0b78-44e2-be82-9a5b2b760070" => Some("ClearChartAppearance"),
        _ => None,
    }
}

/// Maps a form-level excluded command UUID to its XML name, taking business
/// process / task `ExecuteAndClose` ownership into account.
pub fn form_standard_excluded_command_name(
    uuid: &str,
    business_process_or_task: bool,
) -> Option<&'static str> {
    if business_process_or_task && uuid == "32df4349-2607-4c2b-a4b9-bca4a1a28bd7" {
        return Some("ExecuteAndClose");
    }
    form_standard_command_suffix(uuid)
}

/// Inverse lookup for unique form-level excluded command names.
pub const FORM_STANDARD_EXCLUDED_COMMAND_UUIDS: &[(&str, &str)] = &[
    ("Abort", "3f01ed62-97f8-465b-b4f7-6517ac2bc994"),
    ("Activate", "6f959e83-23ec-4991-901d-575d7ea98868"),
    ("Cancel", "679b62d9-ff72-4329-bf3a-c0c32b311dd2"),
    ("CancelEdit", "8149a06a-dbf3-4d4d-a275-5385a4196fc7"),
    ("CancelSearch", "96e0bc70-f8ff-4732-8119-060923203629"),
    ("Change", "6886601d-276c-4d3f-af0a-05c586025608"),
    (
        "ChangeSettingsStructure",
        "3ea8bf45-5f33-4545-a3bb-29f80666b627",
    ),
    ("ChangeVariant", "fb9d7977-258a-440a-9b59-0a650c86f6a2"),
    ("Choose", "8e2b82cf-d1ea-46b2-afdf-a8d64e66ea2b"),
    (
        "ClearChartAppearance",
        "77fe7401-0b78-44e2-be82-9a5b2b760070",
    ),
    ("Close", "3772996b-41f4-4c47-a5a8-ea397db424ae"),
    ("CompactViewMode", "45bea91e-d9e5-4756-b5e6-375ab84b6903"),
    ("Create", "4f834c38-add1-45e4-a9f3-cefe3efac5c9"),
    ("CreateByParameter", "0ce53bd5-a3c5-43e0-b051-54c835a87be5"),
    ("CreateFolder", "d8772fd1-a3bf-417d-8334-c49968dbb45e"),
    ("CustomizeForm", FORM_COMMAND_CUSTOMIZE_FORM_UUID),
    (
        "DynamicListStandardSettings",
        "d603a249-6eb3-4e38-bb2d-a8a86a8ab156",
    ),
    ("EndEdit", "74c1abd6-b274-4654-baf0-7b8418b792ea"),
    ("Execute", "2cacadf7-8fb3-4ec6-ae2b-0ca3fd311c9e"),
    ("Find", "bdefa701-6685-453e-a02a-3683d0cc16d3"),
    ("FindByCurrentValue", "b520ca45-d8db-4982-b128-bb42a6afd911"),
    ("Generate", "b5e6da6b-cec4-450c-876a-6a5f0837f6cc"),
    ("GetURL", "9885f4b6-d830-435f-a0e3-6b70ffe0f85c"),
    ("Help", "39bb0fe9-771d-4dd5-8a6e-2d16984523af"),
    ("HierarchicalList", "ffc5e8d5-40a7-4893-a590-49bd588f9466"),
    ("Ignore", "d7e9e72c-8fa7-430c-a3e9-aeadfd57dfc7"),
    ("LevelDown", "aa042316-63ba-4f10-8d39-3935474562d0"),
    ("LevelUp", "e44f9b41-bf53-4837-b4d4-f0ff9cdf0feb"),
    ("List", "a2b927a1-35af-43e3-af73-4af22ac2c0fa"),
    ("ListSettings", "1c00edb8-a826-4855-9bde-94dbc5f620e5"),
    (
        "LoadDynamicListSettings",
        "952c2984-9955-415a-8235-5c710aabe732",
    ),
    ("LoadReportSettings", "b0c9afb6-320c-4e36-be21-8f6d48116415"),
    ("LoadVariant", "b08b7a35-583a-4756-b814-0436ff9139c0"),
    ("MoveItem", "39c6a2fb-45cc-41b1-853f-967fb68aa1df"),
    ("NewWindow", "03df6ee5-883c-4cc6-b319-d886d1a9b2c8"),
    ("No", "06ee6a21-061e-47f8-81c5-92ae8b8f3b5d"),
    ("OK", "f3613d5c-20c6-46e5-b4d5-7d712ece1296"),
    ("OpenFromMainServer", "573e81b7-57eb-45f0-ba4d-ada7c2537a2d"),
    (
        "OpenFromStandaloneServer",
        "0ea1a92b-3477-44dd-b152-ea7d411f1c5d",
    ),
    ("OutputList", "9758d344-4b1d-4dc9-80bd-81060bc18b2a"),
    ("PostAndClose", "87317f86-057f-477e-9045-2da4e4980199"),
    ("Print", "a11fe36e-0b45-4c07-80b3-2346b660a51e"),
    ("Refresh", "fd8f031f-c168-4e1b-8b0c-15eb3057e688"),
    ("ReportSettings", "0fb774df-ec1c-4e23-9ed1-e089974f74bf"),
    ("Reread", "1f317795-c420-4a30-b594-c492abc55f7a"),
    ("RestoreValues", "71e0226e-ebb2-4e33-8745-0a94a01bbf15"),
    ("Retry", "5174ad3f-0569-42fd-8adf-011d8206db6c"),
    ("Save", "a6d73055-3730-42e7-8934-3145ee987141"),
    (
        "SaveDynamicListSettings",
        "d5c3842d-7252-4370-9174-756a6cc553e5",
    ),
    ("SaveReportSettings", "7910bb04-ddcc-4e5d-89f0-104c6ad0f187"),
    ("SaveValues", "239f0103-8de9-4fdf-b485-eb5531da7e51"),
    ("SaveVariant", "9bffcf73-7b1d-4a8d-bf23-5e051af3ee29"),
    ("SetDateInterval", "eb880cb2-a91f-4ad6-afb7-f0e6d7a1b111"),
    ("ShowInList", "3a17e914-ec6a-4280-b4df-78914f40522b"),
    (
        "ShowMultipleSelection",
        "9fea4ba9-7d33-47d4-a271-cb54df4a9b74",
    ),
    ("StandardSettings", "c8f1bd8c-b4d1-46d5-97b3-929b5606b6c3"),
    ("Start", "8d7bcd38-1bbb-4dc1-a9ad-cc9d5966ca8e"),
    ("StartAndClose", "e6a9041f-4d43-4f06-8e17-e95753531565"),
    ("SwitchActivity", "f4613f71-5449-48ed-aea5-de005b272a1d"),
    ("Tree", "0b83270d-7f95-4cdd-93c3-342d7991fed5"),
    ("Write", "fe558fde-99b3-45d0-a060-9fc2905309f6"),
    ("WriteAndClose", "32df4349-2607-4c2b-a4b9-bca4a1a28bd7"),
    ("Yes", "5d41082e-9619-42ec-b96f-98b082b3a2f0"),
];

pub fn form_standard_excluded_command_uuid(name: &str) -> Option<&'static str> {
    FORM_STANDARD_EXCLUDED_COMMAND_UUIDS
        .iter()
        .find_map(|(candidate, uuid)| (*candidate == name).then_some(*uuid))
}

/// The table-item standard commands: the uuid the body stores and the name the
/// export writes for it.
///
/// One table for both directions. The forward lookup the writer uses
/// (`table_item_standard_command_uuid` / `item_standard_command_uuid`) and the
/// reverse one the reader uses (`form_table_standard_command_suffix`) used to
/// be two hand-kept lists, and the reverse one was missing every command of a
/// table bound to a settings composer except the two the joint group below
/// covers: a `<CommandSet>` holding `Ungroup`, `Group`, `LoadSettings` or
/// `SaveSettings` lost all four names, and `SetTitle` was in neither table.
pub const TABLE_STANDARD_COMMAND_UUIDS: &[(&str, &str)] = &[
    (TABLE_ADD_AUTO_SELECTED_FIELD_UUID, "AddAutoSelectedField"),
    (TABLE_ADD_SELECTED_FIELD_UUID, "AddSelectedField"),
    (TABLE_ADD_SELECTED_FIELD_GROUP_UUID, "AddSelectedFieldGroup"),
    (TABLE_GROUP_SELECTED_FIELDS_UUID, "GroupSelectedFields"),
    (TABLE_UNGROUP_SELECTED_FIELDS_UUID, "UngroupSelectedFields"),
    (TABLE_DESELECT_ALL_UUID, "DeselectAll"),
    (
        "daf40cdf-c477-48c5-9627-57d5450e1f3d",
        "ClearTableMarksAppearance",
    ),
    ("6db04d66-8367-4b9d-a368-16742c09f654", "AddMultiple"),
    ("04ac7211-e74f-4776-9749-35a9282b1d52", "UndoPosting"),
    ("01833a5a-6553-4c49-b445-095018107bb5", "HierarchicalList"),
    ("05468165-f954-45a5-84f2-6641c51f9f23", "Tree"),
    ("0d0249a4-2b2f-4fc0-a66f-b36f9494b3cc", "List"),
    ("0e9b637d-cf6e-4330-8a8f-cd44842e34bb", "LevelUp"),
    ("0ae4bea5-23be-42a7-b69e-97b11b29c453", "Copy"),
    ("0f8d6d98-2f8b-405a-b8b3-0538e9d95da5", "Create"),
    ("12acffde-8389-4e5e-bd86-ff248262d84a", "ExpandAllGroups"),
    ("14559f7c-853c-42a4-9ea1-01546107747b", "ListSettings"),
    ("18248aa8-e621-4e19-a611-54fb8923644c", "CheckAll"),
    (
        "182a793b-22a5-4625-b316-6a5be7f88078",
        "LoadDynamicListSettings",
    ),
    (
        "1f1e900a-8488-4159-81be-9704eb96906d",
        "UserSettingItemProperties",
    ),
    ("27bd521a-51c6-4fe7-846d-a98f988774b5", "MoveItem"),
    ("37740564-9e86-44a0-bea9-3f485a5a3f91", "MoveUp"),
    ("2bbe4e12-06d2-409b-a972-eea585125d83", "SortListAsc"),
    (
        "33b7b9cd-6979-4435-8c58-d9bc8250edec",
        "DynamicListStandardSettings",
    ),
    ("403bc6e6-b98e-4181-9f43-9c75cbbf82cf", "Refresh"),
    ("62ff963c-9426-43af-bb23-1d2ef3a9a0c1", "AddOrderItem"),
    ("4a817da0-5797-4e16-906f-02fb869e1873", "GroupFilterItems"),
    (TABLE_SELECT_ALL_UUID, "SelectAll"),
    ("c0519548-2a9a-44de-a25e-faf01e089d4d", "Find"),
    ("44ad3ec9-f3c2-4913-9224-5f9fb6418743", "CancelSearch"),
    ("49602716-fea6-497f-8047-726404038857", "OutputList"),
    ("5048cc44-702b-44e3-8445-9af75c02724d", "UncheckAll"),
    ("58b2a785-23f6-4b0e-a324-9a1323285595", "SortListDesc"),
    ("59b4387d-f5be-4658-901f-bd3068217469", "Pickup"),
    ("5aa38159-2001-42ae-8451-f8cabe0762c3", "Preview"),
    ("714d44cc-63da-4431-b33a-428e398d2a08", "FindByCurrentValue"),
    ("7b683784-b474-441a-ba63-3d757bd0ffd4", "SearchEverywhere"),
    ("825c1c15-ef8f-47ab-b002-e6b84b3e5b10", "OutputList"),
    ("82b88a24-2856-484a-afd9-55a15bdf9785", "Ungroup"),
    ("88078230-1f6b-415f-99e4-ad2ff73810cf", "CopyToClipboard"),
    ("8969c93a-23e5-4bef-941d-aaef315858d2", "Choose"),
    ("8d772f97-c0ef-47c0-9cb0-efea28c61341", "Delete"),
    (
        "95b4bc12-2ece-4d7a-b3e2-6f9293620a06",
        "SaveDynamicListSettings",
    ),
    ("9ef79140-3de6-436a-8dda-610bb963f5db", "EndEdit"),
    ("a2f737a8-0114-4e86-a214-45e5c213fa65", "SetDeletionMark"),
    ("a5fdef31-bbf0-4a9d-98aa-fd5fd8f1344a", "AddFilterItemGroup"),
    ("b0016a68-ec64-4e6d-b905-c71fd62efc4c", "Add"),
    ("b41f5bbc-ba5d-4888-8cd1-db246a371418", "Change"),
    ("b59f3c87-e213-4947-abae-9dbaffaef147", "CreateByParameter"),
    ("d673d512-f71a-48a6-ae5d-527a64ffd813", "Print"),
    ("d7e55d2e-bfea-4d80-b4ad-a1bb31ec2147", "UseFieldAsValue"),
    ("d82ca05c-2966-4d77-9a39-a1eea087bfa7", "CreateFolder"),
    ("d8e20c4d-3519-49aa-80e5-d6d66fee741a", "Save"),
    ("e3dd8850-fc3c-41b1-bbb3-7c66af082608", "Post"),
    ("daa306cd-a78a-4e74-a14c-739daba624cb", "SetDateInterval"),
    ("dc118d99-b351-4e30-9310-e864f2e53ec0", "LevelDown"),
    (
        "e7216412-03ac-4a81-99c2-1d7c28e88e31",
        "ShowMultipleSelection",
    ),
    ("fca750bc-4fb6-40e2-ae0f-e818939a32e7", "AddFilterItem"),
    ("fa51b106-eae6-44c7-8054-76cbb3100603", "MoveDown"),
    ("ff5c34f8-b172-4ef2-91d3-48283a66a725", "CollapseAllGroups"),
    ("0e36114c-5b59-4005-9426-374a6c067e4a", "GetURL"),
    ("ec576e13-1e76-4c33-98aa-a33204514227", "Delete"),
    ("11761e12-cf32-4826-a175-b23213e3b229", "ChangeHistory"),
    ("7d4db5ed-0981-4020-b3b8-886b7165ba05", "SetPresentation"),
    (
        "8af6ebff-cd02-4bfe-a984-44a292623708",
        "ShowRowRearrangement",
    ),
    ("d96b0c03-b209-4d01-a3fc-17a14f873b64", "SearchHistory"),
    ("e6900951-1a42-4397-bf00-cabb2cd7ad6d", "Detailed"),
    ("d77e5787-b130-4355-8f8f-01ecec82f843", "Choose"),
    ("15664824-eedc-4a92-9f6b-c89a2dead157", "ChooseAll"),
    ("48e12019-0fd6-46eb-aab6-2acba716a623", "AddAutoOrderItem"),
    ("fc120c02-7f39-469b-b357-b2dd8d4b0765", "Expand"),
    ("7b70c79a-199e-4e87-a7eb-29dea9a5ad69", "AddGroup"),
    ("46647493-f1bf-4cd6-9110-6bfab80b62de", "AddTable"),
    // The settings-composer commands of a table bound to a `Settings`
    // collection. Their uuids were only ever observed as one joint set
    // (`FORM_TABLE_SETTINGS_JOINT_EXCLUDED_GROUPS`), which names nothing when
    // the set is incomplete -- and it is incomplete on the platform's own
    // exports: the `Settings` table of a settings form excludes `Group`,
    // `LoadSettings`, `SaveSettings` and `Ungroup` without `StandardSettings`,
    // so all four names were lost on reading.
    ("a10f1c0b-73ec-448f-b6d2-be0c86e95712", "AddChart"),
    ("e809ae75-11b6-480d-bc87-caf93b28236d", "AddNestedSchema"),
    ("329bb47c-392f-4779-a1af-347d06bb624b", "UserSettings"),
    ("33ff70c9-5df3-4907-9611-7649411f9180", "Group"),
    ("358196aa-1061-458a-8fba-e9cd11081205", "LoadSettings"),
    ("49a25ff2-06bc-4547-a119-a428f60bdfbf", "SaveSettings"),
    ("3bd8cc97-31ca-4fad-acf4-cc8f4d648a95", "StandardSettings"),
    ("23802256-7145-47c7-b379-8d60ca1b1262", "Ungroup"),
    // `Отчет.SettingsComposer.Settings.Selection.TitlePicture` and its
    // neighbour `SetTitle`; the writer places both through the same path.
    ("c71001c4-02f6-4036-89a3-8f54f9435176", "SetTitle"),
];

/// Maps a table-item standard command UUID to its canonical suffix name.
pub fn form_table_standard_command_suffix(uuid: &str) -> Option<&'static str> {
    TABLE_STANDARD_COMMAND_UUIDS
        .iter()
        .find_map(|(candidate, name)| (*candidate == uuid).then_some(*name))
}

/// Planner standard command UUID -> suffix name.
pub fn form_planner_standard_command_suffix(uuid: &str) -> Option<&'static str> {
    match uuid {
        "2c75e90f-36f0-48c8-913d-0d92afdb4b93" => Some("Preview"),
        "8e2632b7-adee-4525-9254-7c4d971944de" => Some("Back"),
        _ => None,
    }
}

/// Table/item standard command UUID lookup accounting for plain-table binding splits.
pub fn table_item_standard_command_uuid(
    tag: &str,
    dynamic_list: bool,
    data_path: Option<&str>,
    name: &str,
) -> Option<&'static str> {
    if tag == "Table" && !dynamic_list {
        let path = data_path.unwrap_or("").trim();
        let last = path.rsplit('.').next().unwrap_or("");
        match name {
            "AddAutoSelectedField" if path.ends_with(".Settings.Selection") => {
                return Some(TABLE_ADD_AUTO_SELECTED_FIELD_UUID);
            }
            "AddSelectedField" if path.ends_with(".Settings.Selection") => {
                return Some(TABLE_ADD_SELECTED_FIELD_UUID);
            }
            "AddSelectedFieldGroup" if path.ends_with(".Settings.Selection") => {
                return Some(TABLE_ADD_SELECTED_FIELD_GROUP_UUID);
            }
            "GroupSelectedFields" if path.ends_with(".Settings.Selection") => {
                return Some(TABLE_GROUP_SELECTED_FIELDS_UUID);
            }
            "UngroupSelectedFields" if path.ends_with(".Settings.Selection") => {
                return Some(TABLE_UNGROUP_SELECTED_FIELDS_UUID);
            }
            "Ungroup" if path.ends_with(".Settings") => {
                return Some("23802256-7145-47c7-b379-8d60ca1b1262");
            }
            // The `Selection` table of a settings composer carries its own
            // `SetTitle`; the same uuid the reader names for it.
            "SetTitle" if path.ends_with(".Settings.Selection") => {
                return Some("c71001c4-02f6-4036-89a3-8f54f9435176");
            }
            "Choose" if last.ends_with("AvailableFields") => {
                return Some("d77e5787-b130-4355-8f8f-01ecec82f843");
            }
            _ => {}
        }
    }
    item_standard_command_uuid(tag, dynamic_list, name)
}

pub fn item_standard_command_uuid(
    tag: &str,
    dynamic_list: bool,
    name: &str,
) -> Option<&'static str> {
    ITEM_STANDARD_COMMAND_UUIDS
        .iter()
        .find_map(|(candidate, dynamic, command, uuid)| {
            (*candidate == tag && *dynamic == dynamic_list && *command == name).then_some(*uuid)
        })
}

pub fn dynamic_list_delete_command_uuid(main_table_kind: Option<&str>) -> Option<&'static str> {
    match main_table_kind {
        Some("InformationRegister") => Some("1cc781aa-f32b-4dc7-996a-6c38c3deda5c"),
        None
        | Some(
            "Document"
            | "Catalog"
            | "DocumentJournal"
            | "BusinessProcess"
            | "Task"
            | "ChartOfCharacteristicTypes"
            | "ExchangePlan",
        ) => Some("3dd3bd8a-ac1e-44d6-ac83-e7802642a5e2"),
        Some(_) => None,
    }
}

pub fn dynamic_list_item_delete_command_uuid(
    main_table_kind: Option<&str>,
) -> Option<&'static str> {
    match main_table_kind {
        Some("InformationRegister") => Some("8d772f97-c0ef-47c0-9cb0-efea28c61341"),
        Some(
            "Document"
            | "Catalog"
            | "DocumentJournal"
            | "BusinessProcess"
            | "Task"
            | "ChartOfCharacteristicTypes"
            | "ExchangePlan",
        ) => Some("ec576e13-1e76-4c33-98aa-a33204514227"),
        _ => None,
    }
}

pub fn is_form_standard_command(name: &str) -> bool {
    FORM_STANDARD_COMMAND_UUIDS
        .iter()
        .any(|(_, command, _)| *command == name)
}

pub fn form_standard_command_uuid(main_attribute_class: &str, name: &str) -> Option<&'static str> {
    if let Some(uuid) = FORM_STANDARD_COMMAND_UUIDS
        .iter()
        .find_map(|(candidate, command, uuid)| {
            (*candidate == main_attribute_class && *command == name).then_some(*uuid)
        })
    {
        return Some(uuid);
    }
    if name == "Preview" {
        return None;
    }
    let mut uuids = FORM_STANDARD_COMMAND_UUIDS
        .iter()
        .filter(|(_, command, _)| *command == name)
        .map(|(_, _, uuid)| *uuid);
    let first = uuids.next()?;
    uuids.all(|uuid| uuid == first).then_some(first)
}
pub const ITEM_STANDARD_COMMAND_UUIDS: &[(&str, bool, &str, &str)] = &[
    (
        "PlannerField",
        false,
        "Preview",
        "2c75e90f-36f0-48c8-913d-0d92afdb4b93",
    ),
    (
        "PlannerField",
        false,
        "Back",
        "8e2632b7-adee-4525-9254-7c4d971944de",
    ),
    (
        "FormattedDocumentField",
        false,
        "AlignCenter",
        "ab0ebc39-68ee-4034-b2f4-43eee55bd651",
    ),
    (
        "FormattedDocumentField",
        false,
        "AlignJustify",
        "56ae90b6-588f-406e-919c-cc5cc7f86297",
    ),
    (
        "FormattedDocumentField",
        false,
        "AlignLeft",
        "87ecfbdd-8e2b-4ba2-a315-0897020f382f",
    ),
    (
        "FormattedDocumentField",
        false,
        "AlignRight",
        "e428af27-c4f7-4577-b80e-95a79f94322d",
    ),
    (
        "FormattedDocumentField",
        false,
        "BackColor",
        "17724105-6e59-4d52-8a42-cf0fb4838037",
    ),
    (
        "FormattedDocumentField",
        false,
        "Bold",
        "f20eefc2-f819-4ab1-be67-87b3ca2e26e6",
    ),
    (
        "FormattedDocumentField",
        false,
        "BulletedList",
        "a0033f06-56f7-4855-b901-7ac66fe1bb99",
    ),
    (
        "FormattedDocumentField",
        false,
        "CopyToClipboard",
        "7a294bdc-b86b-4b73-abc4-df9c811f61ef",
    ),
    (
        "FormattedDocumentField",
        false,
        "CutToClipboard",
        "83670388-2e45-439e-9968-587eca6c7f8d",
    ),
    (
        "FormattedDocumentField",
        false,
        "DecreaseFontSize",
        "ec647dcc-2be7-486c-9046-d8b371f9909e",
    ),
    (
        "FormattedDocumentField",
        false,
        "DecreaseIndent",
        "39f6b9f1-7aa1-4a03-a01b-e127d51bc228",
    ),
    (
        "FormattedDocumentField",
        false,
        "Font",
        "a8f6b59e-b712-4d3e-a974-55a3be4eb295",
    ),
    (
        "FormattedDocumentField",
        false,
        "IncreaseFontSize",
        "0bdc43a3-79f0-48d6-bce4-1142542e1a59",
    ),
    (
        "FormattedDocumentField",
        false,
        "IncreaseIndent",
        "d0a4d953-115b-4059-a6cb-6e67f903a4f3",
    ),
    (
        "FormattedDocumentField",
        false,
        "Italic",
        "a8631f01-318a-4da2-80a9-9075c7524463",
    ),
    (
        "FormattedDocumentField",
        false,
        "NumberedList",
        "2b5d0007-b74c-4786-a904-37e64bda8414",
    ),
    (
        "FormattedDocumentField",
        false,
        "PasteFromClipboard",
        "905692d2-c3e7-4433-8f10-8d2ce35f652b",
    ),
    (
        "FormattedDocumentField",
        false,
        "Picture",
        "9d8a3915-de52-4227-91cd-2fce22e09972",
    ),
    (
        "FormattedDocumentField",
        false,
        "Preview",
        "4ca32834-6f9f-4dfb-89ce-6db36931c89b",
    ),
    (
        "FormattedDocumentField",
        false,
        "Print",
        "a8483976-8b13-416a-9680-133b306dc6b0",
    ),
    (
        "FormattedDocumentField",
        false,
        "SaveAs",
        "5a331cec-bf93-4af5-8f51-80fd7118db47",
    ),
    (
        "FormattedDocumentField",
        false,
        "SelectAll",
        "b67f202a-dcf8-41f3-bda8-1ff9bed5f2ef",
    ),
    (
        "FormattedDocumentField",
        false,
        "TextColor",
        "71007f7d-1995-44aa-9125-9926e70a35b5",
    ),
    (
        "FormattedDocumentField",
        false,
        "Underline",
        "85bd789b-0047-46f9-9b2e-845907fc1b1d",
    ),
    (
        "GraphicalSchemaField",
        false,
        "PageSetup",
        "01db2225-b62d-4112-a4b6-d39d627bf79f",
    ),
    (
        "GraphicalSchemaField",
        false,
        "Preview",
        "1d13f9a3-402a-46cb-9c68-1709356840f2",
    ),
    (
        "GraphicalSchemaField",
        false,
        "Print",
        "e2d6f793-b786-4640-a91b-8d77f73860f1",
    ),
    (
        "GraphicalSchemaField",
        false,
        "AlignBottom",
        "ea0bafc6-647c-46eb-bb8b-6417593546cc",
    ),
    (
        "GraphicalSchemaField",
        false,
        "AlignCenter",
        "1c7ec5be-53a6-43cc-8bc8-9a73ca72a44e",
    ),
    (
        "GraphicalSchemaField",
        false,
        "AlignLeft",
        "c4ac110c-99d4-4c75-882e-f2a5b9c199ad",
    ),
    (
        "GraphicalSchemaField",
        false,
        "AlignMiddle",
        "e22c2307-5585-4491-a106-3fca57a987ac",
    ),
    (
        "GraphicalSchemaField",
        false,
        "AlignRight",
        "767690d6-cf3b-4f04-a28c-f91fb83a6a0a",
    ),
    (
        "GraphicalSchemaField",
        false,
        "AlignTop",
        "3ddfe26e-81bc-453f-bd88-5185aca5b2f0",
    ),
    (
        "GraphicalSchemaField",
        false,
        "BringToBack",
        "a5a41937-c459-438d-b2f5-81b561dc67c5",
    ),
    (
        "GraphicalSchemaField",
        false,
        "BringToFront",
        "bfd14d15-932b-4f08-8090-395e4816e174",
    ),
    (
        "GraphicalSchemaField",
        false,
        "DistributeHorizontally",
        "23176829-e3f7-46dc-af32-6af1f6d67643",
    ),
    (
        "GraphicalSchemaField",
        false,
        "DistributeVertically",
        "56f9684a-d741-44c0-bf84-652b987507dd",
    ),
    (
        "GraphicalSchemaField",
        false,
        "EqualHeight",
        "356928f8-1b7d-4579-9813-d19699de6b76",
    ),
    (
        "GraphicalSchemaField",
        false,
        "EqualSize",
        "89a42f51-7f8b-4efe-a257-94a623242a0a",
    ),
    (
        "GraphicalSchemaField",
        false,
        "EqualWidth",
        "3667f2a8-3912-4b56-a3b5-d69a1b7eec5d",
    ),
    (
        "GraphicalSchemaField",
        false,
        "Group",
        "87ddfbaa-b8e9-4f2b-884a-88c203115854",
    ),
    (
        "GraphicalSchemaField",
        false,
        "InsertItemActivity",
        "df450081-a8c6-46bb-9370-0ee8e4687e2d",
    ),
    (
        "GraphicalSchemaField",
        false,
        "InsertItemCompletion",
        "c54de1e2-eadf-4ad7-ba5e-f165ed302c29",
    ),
    (
        "GraphicalSchemaField",
        false,
        "InsertItemCondition",
        "d80a7ec0-3dc2-4777-9752-8fec196eb655",
    ),
    (
        "GraphicalSchemaField",
        false,
        "InsertItemDecoration",
        "494c5e0a-f4f0-4184-9d10-2b57e780e428",
    ),
    (
        "GraphicalSchemaField",
        false,
        "InsertItemDecorativeLine",
        "5eee88e8-c2c7-45b1-8303-049edb58170d",
    ),
    (
        "GraphicalSchemaField",
        false,
        "InsertItemJoin",
        "d80be1de-253f-4a06-8c1a-b3920137e0ac",
    ),
    (
        "GraphicalSchemaField",
        false,
        "InsertItemProcessing",
        "c58155b0-29dc-4905-a0c0-1ed2d6f88c4c",
    ),
    (
        "GraphicalSchemaField",
        false,
        "InsertItemSplit",
        "e915596d-e318-452b-9ba9-95cf99432b2c",
    ),
    (
        "GraphicalSchemaField",
        false,
        "InsertItemStart",
        "abaddb09-44e1-4d85-b473-cd3db79f5fa3",
    ),
    (
        "GraphicalSchemaField",
        false,
        "InsertItemSubBusinessProcess",
        "fdc8da8c-430b-4ea3-b0a3-f8a5d91a0a59",
    ),
    (
        "GraphicalSchemaField",
        false,
        "InsertItemSwitch",
        "8b35d4bf-46b1-4a46-9e89-e69ccd6cacdc",
    ),
    (
        "GraphicalSchemaField",
        false,
        "PrintImmediately",
        "7b53bef7-3811-4375-810a-672bf817ace4",
    ),
    (
        "GraphicalSchemaField",
        false,
        "SendBackward",
        "b4a65823-eb91-4b2c-9be6-a349566d9a63",
    ),
    (
        "GraphicalSchemaField",
        false,
        "SendForward",
        "5f8efacc-cd77-4bc9-8ae8-74af39dc5535",
    ),
    (
        "GraphicalSchemaField",
        false,
        "Ungroup",
        "f27f75fc-027d-4c8e-9f7d-337f985f0ee9",
    ),
    (
        "PDFDocumentField",
        false,
        "ConvertToGrayScale",
        "f42d80c5-9a19-4be3-9f32-91fa5100caeb",
    ),
    (
        "PDFDocumentField",
        false,
        "GoBack",
        "32a87619-85ce-495a-a195-2719f5e9c71e",
    ),
    (
        "PDFDocumentField",
        false,
        "GoForward",
        "85a1b7ee-e94d-4783-b519-4af123f58596",
    ),
    (
        "PDFDocumentField",
        false,
        "GoToBegin",
        "a4e92b1d-5e86-4a86-b276-00e71ecf3fd4",
    ),
    (
        "PDFDocumentField",
        false,
        "GoToEnd",
        "3e80231d-e169-456e-8373-0b9d4c15c8ab",
    ),
    (
        "PDFDocumentField",
        false,
        "RotateClockwise",
        "30f0b852-3284-4ae4-838b-f89b78388bdc",
    ),
    (
        "PDFDocumentField",
        false,
        "RotateCounterclockwise",
        "e28575de-9fe8-4a8e-a285-13250de33d49",
    ),
    (
        "PDFDocumentField",
        false,
        "ScaleDown",
        "1e5ebd8b-32ee-4af9-b85c-3a0417000660",
    ),
    (
        "PDFDocumentField",
        false,
        "ScaleUp",
        "d9117be6-f436-40fd-9670-8d71b99b2477",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "AlignCenter",
        "ab0ebc39-68ee-4034-b2f4-43eee55bd651",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "AlignJustify",
        "56ae90b6-588f-406e-919c-cc5cc7f86297",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "AlignLeft",
        "87ecfbdd-8e2b-4ba2-a315-0897020f382f",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "AlignRight",
        "e428af27-c4f7-4577-b80e-95a79f94322d",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "BackColor",
        "17724105-6e59-4d52-8a42-cf0fb4838037",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Bold",
        "f20eefc2-f819-4ab1-be67-87b3ca2e26e6",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "BorderAll",
        "4efdcc95-9f24-4652-a5ed-febfaa51f135",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "BorderBottom",
        "5ff37d88-ba18-428c-bf49-9ccde4c46268",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "BorderColor",
        "c1c95e8a-37b4-477c-9df1-7bc0fdbc1bd3",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "BorderInside",
        "c4713141-07d1-411f-8804-172d4b8c4f01",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "BorderLeft",
        "635136cc-3a47-43d1-8893-d7d536bf37c4",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "BorderNone",
        "1177792e-7da2-4755-81a9-997f2d0e3dce",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "BorderOutline",
        "05183b65-aa1f-401c-ac34-d99a6ff4ff60",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "BorderRight",
        "e05dddd1-40ad-44a2-8ae7-0a551f0b1809",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "BorderTop",
        "81be7ad1-a93f-4936-92d0-d59c10213f28",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "ClearAll",
        "59e67a77-8141-42cf-b062-7cb92e210b6d",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "ClearContent",
        "7eae9c22-db31-4f27-a56a-b4dd62d21a2c",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "CollapseAllGroups",
        "ff5c34f8-b172-4ef2-91d3-48283a66a725",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "CopyToClipboard",
        "1ba33890-92e9-42a3-95bd-a5c783f46d55",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "DeleteColumns",
        "202efa3a-32e6-482c-8bc9-1a596bdd57f4",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "DeleteComment",
        "531b9a9b-e4b3-4fe2-9562-1ff678c6d73d",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "DeleteRows",
        "7b63d2c2-5b6b-472e-8f6c-7438d952be73",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Edit",
        "5c52ec51-6000-4190-b8c8-bd6201a271f5",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "ExpandAllGroups",
        "12acffde-8389-4e5e-bd86-ff248262d84a",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Find",
        "0cf34151-92d3-42fd-954f-5938433908a4",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "FindNext",
        "29fc1bfc-7bf8-4849-9b4b-3e42d12ebcbb",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "FindPrevious",
        "474180f3-c5bd-49bf-bfd4-fddb03918295",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "FixTable",
        "b34f83ab-1cd7-41b1-89bd-dd0804a47b26",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Font",
        "05e95a55-947e-4dde-a657-16ec11750a2f",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "InsertComment",
        "ed6630f2-c296-43dd-b408-d370513fcebc",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "InsertRows",
        "e5c3a5a6-695d-41bf-9c88-4367fd2a2a6e",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Italic",
        "a8631f01-318a-4da2-80a9-9075c7524463",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Merge",
        "f4df676f-eefb-48bd-9117-83ee6c207cb5",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "PageSetup",
        "41c1bb40-1027-4fd1-a19e-17976100e64b",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "PasteFromClipboard",
        "edf14e37-e755-4d1c-970c-48ed776e3a0e",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Preview",
        "5aa38159-2001-42ae-8451-f8cabe0762c3",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Print",
        "d673d512-f71a-48a6-ae5d-527a64ffd813",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "PrintImmediately",
        "0e355e57-d603-4ac6-998b-c522c43d3668",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Properties",
        "be8800c3-8ccf-444a-bbf0-8f3078ff0ded",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "RemoveName",
        "adc3d2d0-4d84-4038-a453-ab5d693a60bd",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Save",
        "d8e20c4d-3519-49aa-80e5-d6d66fee741a",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "SaveAs",
        "999b786e-0534-4fca-8b62-f706d5336798",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "SelectAll",
        "cca9b248-5f35-477f-a49d-95da3b7becad",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "SetName",
        "5ce7de77-4796-41a0-beb3-7dc420053639",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "ShowGrid",
        "83c3121e-60cc-4b47-a296-0c1976f0d766",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "ShowGroups",
        "b55ad06a-ee91-4435-a747-6f51884772d9",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "ShowHeaders",
        "4a9ec98e-c814-47b6-911f-694effc10fc5",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "SplitCell",
        "02bdf755-7bc7-4e41-a199-f65cef10e6bc",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "TextColor",
        "71007f7d-1995-44aa-9125-9926e70a35b5",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "ThickBorderBottom",
        "65ee8b9b-8a0a-4de8-9a71-3a7a8c43c4ba",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "ThickBorderOutline",
        "08872d94-c57a-470f-a050-0d4d81765df2",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "ThickBorderTop",
        "a01654df-d7f1-4ec5-8b03-258d953de2e7",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Underline",
        "85bd789b-0047-46f9-9b2e-845907fc1b1d",
    ),
    (
        "Table",
        false,
        "Add",
        "b0016a68-ec64-4e6d-b905-c71fd62efc4c",
    ),
    (
        "Table",
        false,
        "ClearTableMarksAppearance",
        "daf40cdf-c477-48c5-9627-57d5450e1f3d",
    ),
    (
        "Table",
        true,
        "ClearTableMarksAppearance",
        "daf40cdf-c477-48c5-9627-57d5450e1f3d",
    ),
    (
        "Table",
        false,
        "AddMultiple",
        "6db04d66-8367-4b9d-a368-16742c09f654",
    ),
    (
        "Table",
        true,
        "AddMultiple",
        "6db04d66-8367-4b9d-a368-16742c09f654",
    ),
    (
        "Table",
        false,
        "AddFilterItem",
        "fca750bc-4fb6-40e2-ae0f-e818939a32e7",
    ),
    (
        "Table",
        false,
        "AddAutoOrderItem",
        "48e12019-0fd6-46eb-aab6-2acba716a623",
    ),
    (
        "Table",
        false,
        "AddFilterItemGroup",
        "a5fdef31-bbf0-4a9d-98aa-fd5fd8f1344a",
    ),
    (
        "Table",
        false,
        "AddGroup",
        "7b70c79a-199e-4e87-a7eb-29dea9a5ad69",
    ),
    (
        "Table",
        false,
        "AddOrderItem",
        "62ff963c-9426-43af-bb23-1d2ef3a9a0c1",
    ),
    (
        "Table",
        false,
        "AddTable",
        "46647493-f1bf-4cd6-9110-6bfab80b62de",
    ),
    (
        "Table",
        false,
        "CancelSearch",
        "44ad3ec9-f3c2-4913-9224-5f9fb6418743",
    ),
    (
        "Table",
        false,
        "Change",
        "b41f5bbc-ba5d-4888-8cd1-db246a371418",
    ),
    (
        "Table",
        false,
        "CheckAll",
        "18248aa8-e621-4e19-a611-54fb8923644c",
    ),
    (
        "Table",
        false,
        "Choose",
        "8969c93a-23e5-4bef-941d-aaef315858d2",
    ),
    (
        "Table",
        false,
        "ChooseAll",
        "15664824-eedc-4a92-9f6b-c89a2dead157",
    ),
    (
        "Table",
        false,
        "CollapseAllGroups",
        "ff5c34f8-b172-4ef2-91d3-48283a66a725",
    ),
    (
        "Table",
        false,
        "Copy",
        "0ae4bea5-23be-42a7-b69e-97b11b29c453",
    ),
    (
        "Table",
        false,
        "CopyToClipboard",
        "88078230-1f6b-415f-99e4-ad2ff73810cf",
    ),
    (
        "Table",
        false,
        "Delete",
        "8d772f97-c0ef-47c0-9cb0-efea28c61341",
    ),
    (
        "Table",
        false,
        "Detailed",
        "e6900951-1a42-4397-bf00-cabb2cd7ad6d",
    ),
    (
        "Table",
        false,
        "EndEdit",
        "9ef79140-3de6-436a-8dda-610bb963f5db",
    ),
    (
        "Table",
        false,
        "ExpandAllGroups",
        "12acffde-8389-4e5e-bd86-ff248262d84a",
    ),
    (
        "Table",
        false,
        "Find",
        "c0519548-2a9a-44de-a25e-faf01e089d4d",
    ),
    (
        "Table",
        false,
        "FindByCurrentValue",
        "714d44cc-63da-4431-b33a-428e398d2a08",
    ),
    (
        "Table",
        false,
        "GroupFilterItems",
        "4a817da0-5797-4e16-906f-02fb869e1873",
    ),
    (
        "Table",
        false,
        "HierarchicalList",
        "01833a5a-6553-4c49-b445-095018107bb5",
    ),
    (
        "Table",
        false,
        "List",
        "0d0249a4-2b2f-4fc0-a66f-b36f9494b3cc",
    ),
    (
        "Table",
        false,
        "MoveDown",
        "fa51b106-eae6-44c7-8054-76cbb3100603",
    ),
    (
        "Table",
        false,
        "MoveUp",
        "37740564-9e86-44a0-bea9-3f485a5a3f91",
    ),
    (
        "Table",
        false,
        "OutputList",
        "49602716-fea6-497f-8047-726404038857",
    ),
    (
        "Table",
        false,
        "Pickup",
        "59b4387d-f5be-4658-901f-bd3068217469",
    ),
    (
        "Table",
        false,
        "Preview",
        "5aa38159-2001-42ae-8451-f8cabe0762c3",
    ),
    (
        "Table",
        false,
        "Print",
        "d673d512-f71a-48a6-ae5d-527a64ffd813",
    ),
    (
        "Table",
        false,
        "Save",
        "d8e20c4d-3519-49aa-80e5-d6d66fee741a",
    ),
    (
        "Table",
        false,
        "SearchEverywhere",
        "7b683784-b474-441a-ba63-3d757bd0ffd4",
    ),
    (
        "Table",
        false,
        "SearchHistory",
        "d96b0c03-b209-4d01-a3fc-17a14f873b64",
    ),
    ("Table", false, "DeselectAll", TABLE_DESELECT_ALL_UUID),
    ("Table", true, "DeselectAll", TABLE_DESELECT_ALL_UUID),
    ("Table", false, "SelectAll", TABLE_SELECT_ALL_UUID),
    ("Table", true, "SelectAll", TABLE_SELECT_ALL_UUID),
    (
        "Table",
        false,
        "SetPresentation",
        "7d4db5ed-0981-4020-b3b8-886b7165ba05",
    ),
    (
        "Table",
        false,
        "ShowMultipleSelection",
        "e7216412-03ac-4a81-99c2-1d7c28e88e31",
    ),
    (
        "Table",
        false,
        "ShowRowRearrangement",
        "8af6ebff-cd02-4bfe-a984-44a292623708",
    ),
    (
        "Table",
        false,
        "SortListAsc",
        "2bbe4e12-06d2-409b-a972-eea585125d83",
    ),
    (
        "Table",
        false,
        "SortListDesc",
        "58b2a785-23f6-4b0e-a324-9a1323285595",
    ),
    (
        "Table",
        false,
        "Tree",
        "05468165-f954-45a5-84f2-6641c51f9f23",
    ),
    (
        "Table",
        false,
        "UncheckAll",
        "5048cc44-702b-44e3-8445-9af75c02724d",
    ),
    (
        "Table",
        false,
        "Ungroup",
        "82b88a24-2856-484a-afd9-55a15bdf9785",
    ),
    (
        "Table",
        false,
        "UseFieldAsValue",
        "d7e55d2e-bfea-4d80-b4ad-a1bb31ec2147",
    ),
    (
        "Table",
        false,
        "UserSettingItemProperties",
        "1f1e900a-8488-4159-81be-9704eb96906d",
    ),
    (
        "Table",
        true,
        "CreateByParameter",
        "b59f3c87-e213-4947-abae-9dbaffaef147",
    ),
    (
        "Table",
        false,
        "Expand",
        "fc120c02-7f39-469b-b357-b2dd8d4b0765",
    ),
    (
        "Table",
        false,
        "AddChart",
        "a10f1c0b-73ec-448f-b6d2-be0c86e95712",
    ),
    (
        "Table",
        false,
        "AddNestedSchema",
        "e809ae75-11b6-480d-bc87-caf93b28236d",
    ),
    (
        "Table",
        false,
        "UserSettings",
        "329bb47c-392f-4779-a1af-347d06bb624b",
    ),
    (
        "Table",
        false,
        "Group",
        "33ff70c9-5df3-4907-9611-7649411f9180",
    ),
    (
        "Table",
        false,
        "LoadSettings",
        "358196aa-1061-458a-8fba-e9cd11081205",
    ),
    (
        "Table",
        false,
        "SaveSettings",
        "49a25ff2-06bc-4547-a119-a428f60bdfbf",
    ),
    (
        "Table",
        false,
        "StandardSettings",
        "3bd8cc97-31ca-4fad-acf4-cc8f4d648a95",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "ColumnWidth",
        "97407339-2c9f-400b-bd5b-3d97b6d00c21",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Ellipse",
        "93d90e38-02a4-42f8-828a-2798f51c4500",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "GoToCell",
        "25d773e7-9961-49fc-a9c8-527079090143",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Group",
        "e406e2a0-f06b-4402-b8c3-9017c95df44c",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Hide",
        "b573b54a-ce87-4078-bd21-4f06709157c6",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "InsertColumnsLeft",
        "468dca2b-17be-4657-bae8-64b94fcf6187",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "InsertColumnsRight",
        "0a2d962b-5178-4fce-983b-19068b919f41",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "InsertRowsBottom",
        "1d6dbce7-a813-437b-89b8-450319ed13bd",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "InsertRowsTop",
        "4ecc8cf1-2a26-446f-9fb6-93db4ffee068",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Line",
        "c9b9e671-7c9b-44b5-97e9-dd1ee51a1bfd",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Picture",
        "a97ea34e-7af2-412c-aa9d-b3393b1914ac",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Rectangle",
        "852f0fba-4338-4c43-a2da-851fcffd07bb",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "RowHeight",
        "17b9f6bb-74b3-439d-b719-eb236b2fe001",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "SearchEverywhere",
        "ff533ae0-46a9-4e1d-aa3a-6dffa27e076b",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Show",
        "1b680da5-a5ca-4ea7-8db9-df079de39b61",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Text",
        "80455469-5f1c-4817-a992-756dfee9138f",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Ungroup",
        "88a56d46-abff-4925-91a2-6592a4664912",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "AlignDrawingBottom",
        "9f71febd-8c22-4471-8410-31f455bb3c57",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "AlignDrawingCenter",
        "f2b6b156-d929-4be2-af5b-9c9b792524bb",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "AlignDrawingLeft",
        "ee0aab77-fd5f-4594-9c5e-e989a953642f",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "AlignDrawingMiddle",
        "719daaab-c2d0-473d-b373-faf18ebe7d9d",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "AlignDrawingRight",
        "80a0b41c-24df-40e4-8269-683fb557214d",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "AlignDrawingTop",
        "f9395bfa-9301-4cec-8c1e-e2b62fb3abd6",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "BringDrawingForward",
        "49a22a23-d2cf-4f84-97ae-66f94f863145",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "BringDrawingToFront",
        "b383fa5a-2324-4e7e-a166-aabb5d64aea3",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "CombineToGroup",
        "4402cb7a-f68e-44cd-9478-52a695b18a25",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "DistributeDrawingsHorizontally",
        "60abcc40-dc62-4d03-833b-7b8ab8232d2c",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "DistributeDrawingsVertically",
        "7f3f496d-506c-4239-98fb-58e1ea6ba54a",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "EqualDrawingHeight",
        "f5773ab5-4036-49ca-8286-7a4ea2c354d7",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "EqualDrawingSize",
        "fd523437-4160-4a52-a70b-9166c7eebcf0",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "EqualDrawingWidth",
        "5ccf1fce-3fab-4fb6-ac04-a9b2cf689cee",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "RemoveFromGroup",
        "69333d9f-28d1-446b-bd9a-cf8f85cf1704",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "RemoveRepeatOnEachPage",
        "0e8c7cb4-f146-4208-af36-b3f8c7d71b66",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "RepeatOnEachPage",
        "c50fd6b2-51a1-47e0-8cd3-84b16823287c",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "SendDrawingBackward",
        "7e79f8d3-6cab-49d5-aac0-43f5056ed958",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "SendDrawingToBack",
        "14bd1c58-da9d-41db-a515-75f8b39fdc52",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "BlackAndWhiteView",
        "9e525e9b-99ed-4d89-9f02-2bf449ba65e6",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "HeaderFooter",
        "2da58c85-ae4d-403f-b0e2-c50027a5467f",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "InsertPageBreak",
        "952af05e-0771-4c26-adb6-a3418a262e4a",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Names",
        "feb51db7-bc1f-4b9f-a6e6-db24d5f812ab",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "NextComment",
        "3e15759b-551a-46c4-8d24-8d6df22a1a64",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "PageViewMode",
        "1c7e6bb5-54ac-4ebf-8823-e92b3cf629da",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "PreviousComment",
        "e1ae173a-22c3-4909-a72c-5454b64c6446",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "RemovePageBreak",
        "3a7ef674-f589-4734-9b22-954ea64dc79f",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "RemovePrintArea",
        "41f3fbde-476a-4984-bd12-b32e990af811",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "SetPrintArea",
        "6728e5c7-8f67-4b0d-bd6f-90b728218fe3",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "ShowCellNames",
        "0c66c888-7512-402c-941d-96bec0e5749a",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "ShowComments",
        "95dbc17e-d11e-4008-b9a9-24d5f5b1d061",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "ShowRowAndColumnNames",
        "08fdfb5b-192a-41a9-b57a-9781cd3ef7b6",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Redo",
        "6f1ea963-0807-4de8-b544-b5666f500b05",
    ),
    (
        "SpreadSheetDocumentField",
        false,
        "Undo",
        "f5814962-2bef-43dd-b633-a193d4b0970e",
    ),
    (
        "FormattedDocumentField",
        false,
        "SearchEverywhere",
        "6e2f7ea0-a346-4c78-96d9-a0f512000910",
    ),
    (
        "FormattedDocumentField",
        false,
        "Char",
        "871100d5-049d-4b22-a46a-fabf54bd64c3",
    ),
    (
        "FormattedDocumentField",
        false,
        "Hyperlink",
        "6d83186a-5838-40a5-95e7-8990193adf0a",
    ),
    (
        "FormattedDocumentField",
        false,
        "LineSpacing",
        "408f351e-0536-46be-8916-a891db9bfbe6",
    ),
    (
        "FormattedDocumentField",
        false,
        "Redo",
        "6f1ea963-0807-4de8-b544-b5666f500b05",
    ),
    (
        "FormattedDocumentField",
        false,
        "Strikeout",
        "db1cd9b3-bdf4-43f5-abd6-c2e4bd85d709",
    ),
    (
        "FormattedDocumentField",
        false,
        "Undo",
        "f5814962-2bef-43dd-b633-a193d4b0970e",
    ),
    (
        "Table",
        true,
        "AddFilterItem",
        "fca750bc-4fb6-40e2-ae0f-e818939a32e7",
    ),
    (
        "Table",
        true,
        "CancelSearch",
        "44ad3ec9-f3c2-4913-9224-5f9fb6418743",
    ),
    (
        "Table",
        true,
        "Change",
        "b41f5bbc-ba5d-4888-8cd1-db246a371418",
    ),
    (
        "Table",
        true,
        "ChangeHistory",
        "11761e12-cf32-4826-a175-b23213e3b229",
    ),
    (
        "Table",
        true,
        "Choose",
        "8969c93a-23e5-4bef-941d-aaef315858d2",
    ),
    (
        "Table",
        true,
        "Copy",
        "0ae4bea5-23be-42a7-b69e-97b11b29c453",
    ),
    (
        "Table",
        true,
        "CopyToClipboard",
        "88078230-1f6b-415f-99e4-ad2ff73810cf",
    ),
    (
        "Table",
        true,
        "Create",
        "0f8d6d98-2f8b-405a-b8b3-0538e9d95da5",
    ),
    (
        "Table",
        true,
        "CreateFolder",
        "d82ca05c-2966-4d77-9a39-a1eea087bfa7",
    ),
    (
        "Table",
        true,
        "DynamicListStandardSettings",
        "33b7b9cd-6979-4435-8c58-d9bc8250edec",
    ),
    (
        "Table",
        true,
        "Find",
        "c0519548-2a9a-44de-a25e-faf01e089d4d",
    ),
    (
        "Table",
        true,
        "FindByCurrentValue",
        "714d44cc-63da-4431-b33a-428e398d2a08",
    ),
    (
        "Table",
        true,
        "GetURL",
        "0e36114c-5b59-4005-9426-374a6c067e4a",
    ),
    (
        "Table",
        true,
        "GroupFilterItems",
        "4a817da0-5797-4e16-906f-02fb869e1873",
    ),
    (
        "Table",
        true,
        "HierarchicalList",
        "01833a5a-6553-4c49-b445-095018107bb5",
    ),
    (
        "Table",
        true,
        "LevelDown",
        "dc118d99-b351-4e30-9310-e864f2e53ec0",
    ),
    (
        "Table",
        true,
        "LevelUp",
        "0e9b637d-cf6e-4330-8a8f-cd44842e34bb",
    ),
    (
        "Table",
        true,
        "List",
        "0d0249a4-2b2f-4fc0-a66f-b36f9494b3cc",
    ),
    (
        "Table",
        true,
        "ListSettings",
        "14559f7c-853c-42a4-9ea1-01546107747b",
    ),
    (
        "Table",
        true,
        "LoadDynamicListSettings",
        "182a793b-22a5-4625-b316-6a5be7f88078",
    ),
    (
        "Table",
        true,
        "MoveDown",
        "fa51b106-eae6-44c7-8054-76cbb3100603",
    ),
    (
        "Table",
        true,
        "MoveItem",
        "27bd521a-51c6-4fe7-846d-a98f988774b5",
    ),
    (
        "Table",
        true,
        "MoveUp",
        "37740564-9e86-44a0-bea9-3f485a5a3f91",
    ),
    (
        "Table",
        true,
        "OutputList",
        "825c1c15-ef8f-47ab-b002-e6b84b3e5b10",
    ),
    (
        "Table",
        true,
        "Post",
        "e3dd8850-fc3c-41b1-bbb3-7c66af082608",
    ),
    (
        "Table",
        true,
        "Refresh",
        "403bc6e6-b98e-4181-9f43-9c75cbbf82cf",
    ),
    (
        "Table",
        true,
        "SaveDynamicListSettings",
        "95b4bc12-2ece-4d7a-b3e2-6f9293620a06",
    ),
    (
        "Table",
        true,
        "SearchEverywhere",
        "7b683784-b474-441a-ba63-3d757bd0ffd4",
    ),
    (
        "Table",
        true,
        "SearchHistory",
        "d96b0c03-b209-4d01-a3fc-17a14f873b64",
    ),
    (
        "Table",
        true,
        "SetDateInterval",
        "daa306cd-a78a-4e74-a14c-739daba624cb",
    ),
    (
        "Table",
        true,
        "SetDeletionMark",
        "a2f737a8-0114-4e86-a214-45e5c213fa65",
    ),
    (
        "Table",
        true,
        "ShowMultipleSelection",
        "e7216412-03ac-4a81-99c2-1d7c28e88e31",
    ),
    (
        "Table",
        true,
        "Tree",
        "05468165-f954-45a5-84f2-6641c51f9f23",
    ),
    (
        "Table",
        true,
        "UndoPosting",
        "04ac7211-e74f-4776-9749-35a9282b1d52",
    ),
];

pub const FORM_STANDARD_COMMAND_UUIDS: &[(&str, &str, &str)] = &[
    (
        "cfg:ReportObject",
        "Preview",
        "1ba5803f-cfd6-4fd4-b31f-8f98015de04d",
    ),
    (
        "cfg:ExchangePlanObject",
        "ChangeHistory",
        "174e58ce-82ad-4787-b956-9367937f7971",
    ),
    ("", "Cancel", "679b62d9-ff72-4329-bf3a-c0c32b311dd2"),
    ("", "Close", "3772996b-41f4-4c47-a5a8-ea397db424ae"),
    ("", "CustomizeForm", "198ea630-fda2-4cda-8a23-f999f4c67ee6"),
    ("", "Help", "39bb0fe9-771d-4dd5-8a6e-2d16984523af"),
    ("", "Ignore", "d7e9e72c-8fa7-430c-a3e9-aeadfd57dfc7"),
    (
        "cfg:DynamicList",
        "GetURL",
        "9885f4b6-d830-435f-a0e3-6b70ffe0f85c",
    ),
    (
        "",
        "OpenFromMainServer",
        "573e81b7-57eb-45f0-ba4d-ada7c2537a2d",
    ),
    (
        "",
        "OpenFromStandaloneServer",
        "0ea1a92b-3477-44dd-b152-ea7d411f1c5d",
    ),
    ("", "Retry", "5174ad3f-0569-42fd-8adf-011d8206db6c"),
    ("", "No", "06ee6a21-061e-47f8-81c5-92ae8b8f3b5d"),
    ("", "OK", "f3613d5c-20c6-46e5-b4d5-7d712ece1296"),
    ("", "RestoreValues", "71e0226e-ebb2-4e33-8745-0a94a01bbf15"),
    ("", "SaveValues", "239f0103-8de9-4fdf-b485-eb5531da7e51"),
    ("", "Yes", "5d41082e-9619-42ec-b96f-98b082b3a2f0"),
    (
        "cfg:AccountingRegisterRecordSet",
        "CustomizeForm",
        "198ea630-fda2-4cda-8a23-f999f4c67ee6",
    ),
    (
        "cfg:AccountingRegisterRecordSet",
        "Help",
        "39bb0fe9-771d-4dd5-8a6e-2d16984523af",
    ),
    (
        "cfg:AccountingRegisterRecordSet",
        "Write",
        "fe558fde-99b3-45d0-a060-9fc2905309f6",
    ),
    (
        "cfg:BusinessProcessObject",
        "Copy",
        "68baa1bc-edd1-4d9b-ad80-1d53fb8a7988",
    ),
    (
        "cfg:ReportObject",
        "StandardSettings",
        "c8f1bd8c-b4d1-46d5-97b3-929b5606b6c3",
    ),
    (
        "cfg:BusinessProcessObject",
        "SetDeletionMark",
        "827b541d-30c1-4f06-aecf-92aa496a0835",
    ),
    (
        "cfg:BusinessProcessObject",
        "ChangeHistory",
        "174e58ce-82ad-4787-b956-9367937f7971",
    ),
    (
        "cfg:BusinessProcessObject",
        "CustomizeForm",
        "198ea630-fda2-4cda-8a23-f999f4c67ee6",
    ),
    (
        "cfg:BusinessProcessObject",
        "Help",
        "39bb0fe9-771d-4dd5-8a6e-2d16984523af",
    ),
    (
        "cfg:BusinessProcessObject",
        "OK",
        "f3613d5c-20c6-46e5-b4d5-7d712ece1296",
    ),
    (
        "cfg:BusinessProcessObject",
        "Start",
        "8d7bcd38-1bbb-4dc1-a9ad-cc9d5966ca8e",
    ),
    (
        "cfg:BusinessProcessObject",
        "StartAndClose",
        "e6a9041f-4d43-4f06-8e17-e95753531565",
    ),
    (
        "cfg:BusinessProcessObject",
        "Write",
        "fe558fde-99b3-45d0-a060-9fc2905309f6",
    ),
    (
        "cfg:CatalogObject",
        "Cancel",
        "679b62d9-ff72-4329-bf3a-c0c32b311dd2",
    ),
    (
        "cfg:CatalogObject",
        "ChangeHistory",
        "174e58ce-82ad-4787-b956-9367937f7971",
    ),
    (
        "cfg:CatalogObject",
        "Close",
        "3772996b-41f4-4c47-a5a8-ea397db424ae",
    ),
    (
        "cfg:CatalogObject",
        "Copy",
        "68baa1bc-edd1-4d9b-ad80-1d53fb8a7988",
    ),
    (
        "cfg:CatalogObject",
        "CustomizeForm",
        "198ea630-fda2-4cda-8a23-f999f4c67ee6",
    ),
    (
        "cfg:CatalogObject",
        "Delete",
        "c32d43de-b820-49d0-bf7a-d70829f48f40",
    ),
    (
        "cfg:CatalogObject",
        "Help",
        "39bb0fe9-771d-4dd5-8a6e-2d16984523af",
    ),
    (
        "cfg:CatalogObject",
        "Reread",
        "1f317795-c420-4a30-b594-c492abc55f7a",
    ),
    (
        "cfg:CatalogObject",
        "RestoreValues",
        "71e0226e-ebb2-4e33-8745-0a94a01bbf15",
    ),
    (
        "cfg:CatalogObject",
        "SaveValues",
        "239f0103-8de9-4fdf-b485-eb5531da7e51",
    ),
    (
        "cfg:CatalogObject",
        "SetDeletionMark",
        "827b541d-30c1-4f06-aecf-92aa496a0835",
    ),
    (
        "cfg:CatalogObject",
        "ShowInList",
        "3a17e914-ec6a-4280-b4df-78914f40522b",
    ),
    (
        "cfg:CatalogObject",
        "Write",
        "fe558fde-99b3-45d0-a060-9fc2905309f6",
    ),
    (
        "cfg:CatalogObject",
        "WriteAndClose",
        "32df4349-2607-4c2b-a4b9-bca4a1a28bd7",
    ),
    (
        "cfg:ChartOfCalculationTypesObject",
        "Help",
        "39bb0fe9-771d-4dd5-8a6e-2d16984523af",
    ),
    (
        "cfg:ChartOfCharacteristicTypesObject",
        "Help",
        "39bb0fe9-771d-4dd5-8a6e-2d16984523af",
    ),
    (
        "cfg:ChartOfCharacteristicTypesObject",
        "SetDeletionMark",
        "827b541d-30c1-4f06-aecf-92aa496a0835",
    ),
    (
        "cfg:ChartOfCharacteristicTypesObject",
        "Write",
        "fe558fde-99b3-45d0-a060-9fc2905309f6",
    ),
    (
        "cfg:ChartOfCharacteristicTypesObject",
        "WriteAndClose",
        "32df4349-2607-4c2b-a4b9-bca4a1a28bd7",
    ),
    (
        "cfg:ConstantsSet",
        "Close",
        "3772996b-41f4-4c47-a5a8-ea397db424ae",
    ),
    (
        "cfg:ConstantsSet",
        "CustomizeForm",
        "198ea630-fda2-4cda-8a23-f999f4c67ee6",
    ),
    (
        "cfg:ConstantsSet",
        "Help",
        "39bb0fe9-771d-4dd5-8a6e-2d16984523af",
    ),
    (
        "cfg:ConstantsSet",
        "ChangeHistory",
        "174e58ce-82ad-4787-b956-9367937f7971",
    ),
    (
        "cfg:ConstantsSet",
        "WriteAndClose",
        "32df4349-2607-4c2b-a4b9-bca4a1a28bd7",
    ),
    (
        "cfg:DataProcessorObject",
        "Cancel",
        "679b62d9-ff72-4329-bf3a-c0c32b311dd2",
    ),
    (
        "cfg:DataProcessorObject",
        "Close",
        "3772996b-41f4-4c47-a5a8-ea397db424ae",
    ),
    (
        "cfg:DataProcessorObject",
        "CustomizeForm",
        "198ea630-fda2-4cda-8a23-f999f4c67ee6",
    ),
    (
        "cfg:DataProcessorObject",
        "Help",
        "39bb0fe9-771d-4dd5-8a6e-2d16984523af",
    ),
    (
        "cfg:DataProcessorObject",
        "Ignore",
        "d7e9e72c-8fa7-430c-a3e9-aeadfd57dfc7",
    ),
    (
        "cfg:DataProcessorObject",
        "No",
        "06ee6a21-061e-47f8-81c5-92ae8b8f3b5d",
    ),
    (
        "cfg:DataProcessorObject",
        "OK",
        "f3613d5c-20c6-46e5-b4d5-7d712ece1296",
    ),
    (
        "cfg:DataProcessorObject",
        "RestoreValues",
        "71e0226e-ebb2-4e33-8745-0a94a01bbf15",
    ),
    (
        "cfg:DataProcessorObject",
        "SaveValues",
        "239f0103-8de9-4fdf-b485-eb5531da7e51",
    ),
    (
        "cfg:DataProcessorObject",
        "Yes",
        "5d41082e-9619-42ec-b96f-98b082b3a2f0",
    ),
    (
        "cfg:DocumentObject",
        "ChangeHistory",
        "174e58ce-82ad-4787-b956-9367937f7971",
    ),
    (
        "cfg:DocumentObject",
        "Close",
        "3772996b-41f4-4c47-a5a8-ea397db424ae",
    ),
    (
        "cfg:DocumentObject",
        "Copy",
        "68baa1bc-edd1-4d9b-ad80-1d53fb8a7988",
    ),
    (
        "cfg:DocumentObject",
        "CustomizeForm",
        "198ea630-fda2-4cda-8a23-f999f4c67ee6",
    ),
    (
        "cfg:DocumentObject",
        "Delete",
        "c32d43de-b820-49d0-bf7a-d70829f48f40",
    ),
    (
        "cfg:DocumentObject",
        "Help",
        "39bb0fe9-771d-4dd5-8a6e-2d16984523af",
    ),
    (
        "cfg:DocumentObject",
        "Post",
        "3b8cedbc-8e74-4017-b901-d14b09f32f7a",
    ),
    (
        "cfg:DocumentObject",
        "PostAndClose",
        "87317f86-057f-477e-9045-2da4e4980199",
    ),
    (
        "cfg:DocumentObject",
        "Reread",
        "1f317795-c420-4a30-b594-c492abc55f7a",
    ),
    (
        "cfg:DocumentObject",
        "RestoreValues",
        "71e0226e-ebb2-4e33-8745-0a94a01bbf15",
    ),
    (
        "cfg:DocumentObject",
        "SetDeletionMark",
        "827b541d-30c1-4f06-aecf-92aa496a0835",
    ),
    (
        "cfg:DocumentObject",
        "ShowInList",
        "3a17e914-ec6a-4280-b4df-78914f40522b",
    ),
    (
        "cfg:DocumentObject",
        "UndoPosting",
        "389ef1f1-97ce-4326-adf5-886b2dead75c",
    ),
    (
        "cfg:DocumentObject",
        "Write",
        "fe558fde-99b3-45d0-a060-9fc2905309f6",
    ),
    (
        "cfg:DocumentObject",
        "WriteAndClose",
        "32df4349-2607-4c2b-a4b9-bca4a1a28bd7",
    ),
    (
        "cfg:DynamicList",
        "Cancel",
        "679b62d9-ff72-4329-bf3a-c0c32b311dd2",
    ),
    (
        "cfg:DynamicList",
        "CancelSearch",
        "96e0bc70-f8ff-4732-8119-060923203629",
    ),
    (
        "cfg:DynamicList",
        "Change",
        "6886601d-276c-4d3f-af0a-05c586025608",
    ),
    (
        "cfg:DynamicList",
        "ChangeHistory",
        "c9abb6b0-eafd-4505-8312-9a7b6888cbf3",
    ),
    (
        "cfg:DynamicList",
        "Choose",
        "8e2b82cf-d1ea-46b2-afdf-a8d64e66ea2b",
    ),
    (
        "cfg:DynamicList",
        "Close",
        "3772996b-41f4-4c47-a5a8-ea397db424ae",
    ),
    (
        "cfg:DynamicList",
        "Copy",
        "342c531d-dc73-458a-8ac4-6a746916a33b",
    ),
    (
        "cfg:DynamicList",
        "Create",
        "4f834c38-add1-45e4-a9f3-cefe3efac5c9",
    ),
    (
        "cfg:DynamicList",
        "CreateFolder",
        "d8772fd1-a3bf-417d-8334-c49968dbb45e",
    ),
    (
        "cfg:DynamicList",
        "CreateInitialImage",
        "62778a6d-6114-471c-93f7-e1ccd54bd266",
    ),
    (
        "cfg:DynamicList",
        "CustomizeForm",
        "198ea630-fda2-4cda-8a23-f999f4c67ee6",
    ),
    (
        "cfg:DynamicList",
        "DynamicListStandardSettings",
        "d603a249-6eb3-4e38-bb2d-a8a86a8ab156",
    ),
    (
        "cfg:DynamicList",
        "Find",
        "bdefa701-6685-453e-a02a-3683d0cc16d3",
    ),
    (
        "cfg:DynamicList",
        "FindByCurrentValue",
        "b520ca45-d8db-4982-b128-bb42a6afd911",
    ),
    (
        "cfg:DynamicList",
        "Help",
        "39bb0fe9-771d-4dd5-8a6e-2d16984523af",
    ),
    (
        "cfg:DynamicList",
        "HierarchicalList",
        "ffc5e8d5-40a7-4893-a590-49bd588f9466",
    ),
    (
        "cfg:DynamicList",
        "LevelDown",
        "aa042316-63ba-4f10-8d39-3935474562d0",
    ),
    (
        "cfg:DynamicList",
        "LevelUp",
        "e44f9b41-bf53-4837-b4d4-f0ff9cdf0feb",
    ),
    (
        "cfg:DynamicList",
        "List",
        "a2b927a1-35af-43e3-af73-4af22ac2c0fa",
    ),
    (
        "cfg:DynamicList",
        "ListSettings",
        "1c00edb8-a826-4855-9bde-94dbc5f620e5",
    ),
    (
        "cfg:DynamicList",
        "LoadDynamicListSettings",
        "952c2984-9955-415a-8235-5c710aabe732",
    ),
    (
        "cfg:DynamicList",
        "MoveItem",
        "39c6a2fb-45cc-41b1-853f-967fb68aa1df",
    ),
    (
        "cfg:DynamicList",
        "No",
        "06ee6a21-061e-47f8-81c5-92ae8b8f3b5d",
    ),
    (
        "cfg:DynamicList",
        "OutputList",
        "9758d344-4b1d-4dc9-80bd-81060bc18b2a",
    ),
    (
        "cfg:DynamicList",
        "Post",
        "4c569466-1af5-4fc1-9b63-7bf6493097bf",
    ),
    (
        "cfg:DynamicList",
        "ReadChanges",
        "e7ae2a27-60a2-44ae-ab1d-f307d11c85bf",
    ),
    (
        "cfg:DynamicList",
        "Refresh",
        "fd8f031f-c168-4e1b-8b0c-15eb3057e688",
    ),
    (
        "cfg:DynamicList",
        "RestoreValues",
        "71e0226e-ebb2-4e33-8745-0a94a01bbf15",
    ),
    (
        "cfg:DynamicList",
        "SaveDynamicListSettings",
        "d5c3842d-7252-4370-9174-756a6cc553e5",
    ),
    (
        "cfg:DynamicList",
        "SaveValues",
        "239f0103-8de9-4fdf-b485-eb5531da7e51",
    ),
    (
        "cfg:DynamicList",
        "SetDateInterval",
        "eb880cb2-a91f-4ad6-afb7-f0e6d7a1b111",
    ),
    (
        "cfg:DynamicList",
        "SetDeletionMark",
        "2e86453d-8958-4c9a-a1b4-b15215eedc2e",
    ),
    (
        "cfg:DynamicList",
        "ShowMultipleSelection",
        "9fea4ba9-7d33-47d4-a271-cb54df4a9b74",
    ),
    (
        "cfg:DynamicList",
        "Tree",
        "0b83270d-7f95-4cdd-93c3-342d7991fed5",
    ),
    (
        "cfg:DynamicList",
        "UndoPosting",
        "441362c1-0c86-4f73-bf50-6e1048a2db73",
    ),
    (
        "cfg:DynamicList",
        "WriteChanges",
        "a29c4f3a-3b41-480a-a31e-5f9f73aa3216",
    ),
    (
        "cfg:ExchangePlanObject",
        "Close",
        "3772996b-41f4-4c47-a5a8-ea397db424ae",
    ),
    (
        "cfg:ExchangePlanObject",
        "Copy",
        "68baa1bc-edd1-4d9b-ad80-1d53fb8a7988",
    ),
    (
        "cfg:ExchangePlanObject",
        "CreateInitialImage",
        "d82e191e-f052-40ee-8691-00cac5b34629",
    ),
    (
        "cfg:ExchangePlanObject",
        "CustomizeForm",
        "198ea630-fda2-4cda-8a23-f999f4c67ee6",
    ),
    (
        "cfg:ExchangePlanObject",
        "Delete",
        "c32d43de-b820-49d0-bf7a-d70829f48f40",
    ),
    (
        "cfg:ExchangePlanObject",
        "Help",
        "39bb0fe9-771d-4dd5-8a6e-2d16984523af",
    ),
    (
        "cfg:ExchangePlanObject",
        "ReadChanges",
        "3328a951-c3c8-4f22-b99e-814f7cea6b82",
    ),
    (
        "cfg:ExchangePlanObject",
        "SetDeletionMark",
        "827b541d-30c1-4f06-aecf-92aa496a0835",
    ),
    (
        "cfg:ExchangePlanObject",
        "WriteAndClose",
        "32df4349-2607-4c2b-a4b9-bca4a1a28bd7",
    ),
    (
        "cfg:ExchangePlanObject",
        "WriteChanges",
        "8b81add7-25af-4df7-a69c-144e3e3e4c8e",
    ),
    (
        "cfg:InformationRegisterRecordManager",
        "ChangeHistory",
        "174e58ce-82ad-4787-b956-9367937f7971",
    ),
    (
        "cfg:InformationRegisterRecordManager",
        "Close",
        "3772996b-41f4-4c47-a5a8-ea397db424ae",
    ),
    (
        "cfg:InformationRegisterRecordManager",
        "Copy",
        "68baa1bc-edd1-4d9b-ad80-1d53fb8a7988",
    ),
    (
        "cfg:InformationRegisterRecordManager",
        "CustomizeForm",
        "198ea630-fda2-4cda-8a23-f999f4c67ee6",
    ),
    (
        "cfg:InformationRegisterRecordManager",
        "Delete",
        "c32d43de-b820-49d0-bf7a-d70829f48f40",
    ),
    (
        "cfg:InformationRegisterRecordManager",
        "Help",
        "39bb0fe9-771d-4dd5-8a6e-2d16984523af",
    ),
    (
        "cfg:InformationRegisterRecordManager",
        "Reread",
        "1f317795-c420-4a30-b594-c492abc55f7a",
    ),
    (
        "cfg:InformationRegisterRecordManager",
        "Write",
        "fe558fde-99b3-45d0-a060-9fc2905309f6",
    ),
    (
        "cfg:InformationRegisterRecordManager",
        "WriteAndClose",
        "32df4349-2607-4c2b-a4b9-bca4a1a28bd7",
    ),
    (
        "cfg:InformationRegisterRecordSet",
        "Close",
        "3772996b-41f4-4c47-a5a8-ea397db424ae",
    ),
    (
        "cfg:InformationRegisterRecordSet",
        "CustomizeForm",
        "198ea630-fda2-4cda-8a23-f999f4c67ee6",
    ),
    (
        "cfg:InformationRegisterRecordSet",
        "Help",
        "39bb0fe9-771d-4dd5-8a6e-2d16984523af",
    ),
    (
        "cfg:InformationRegisterRecordSet",
        "Reread",
        "1f317795-c420-4a30-b594-c492abc55f7a",
    ),
    (
        "cfg:InformationRegisterRecordSet",
        "RestoreValues",
        "71e0226e-ebb2-4e33-8745-0a94a01bbf15",
    ),
    (
        "cfg:InformationRegisterRecordSet",
        "SaveValues",
        "239f0103-8de9-4fdf-b485-eb5531da7e51",
    ),
    (
        "cfg:InformationRegisterRecordSet",
        "SwitchActivity",
        "f4613f71-5449-48ed-aea5-de005b272a1d",
    ),
    (
        "cfg:InformationRegisterRecordSet",
        "Write",
        "fe558fde-99b3-45d0-a060-9fc2905309f6",
    ),
    (
        "cfg:InformationRegisterRecordSet",
        "WriteAndClose",
        "32df4349-2607-4c2b-a4b9-bca4a1a28bd7",
    ),
    (
        "cfg:ReportObject",
        "CancelEdit",
        "8149a06a-dbf3-4d4d-a275-5385a4196fc7",
    ),
    (
        "cfg:ReportObject",
        "ChangeVariant",
        "fb9d7977-258a-440a-9b59-0a650c86f6a2",
    ),
    (
        "cfg:ReportObject",
        "Close",
        "3772996b-41f4-4c47-a5a8-ea397db424ae",
    ),
    (
        "cfg:ReportObject",
        "CustomizeForm",
        "198ea630-fda2-4cda-8a23-f999f4c67ee6",
    ),
    (
        "cfg:ReportObject",
        "EndEdit",
        "74c1abd6-b274-4654-baf0-7b8418b792ea",
    ),
    (
        "cfg:ReportObject",
        "Generate",
        "b5e6da6b-cec4-450c-876a-6a5f0837f6cc",
    ),
    (
        "cfg:ReportObject",
        "Help",
        "39bb0fe9-771d-4dd5-8a6e-2d16984523af",
    ),
    (
        "cfg:ReportObject",
        "LoadReportSettings",
        "b0c9afb6-320c-4e36-be21-8f6d48116415",
    ),
    (
        "cfg:ReportObject",
        "LoadVariant",
        "b08b7a35-583a-4756-b814-0436ff9139c0",
    ),
    (
        "cfg:ReportObject",
        "NewWindow",
        "03df6ee5-883c-4cc6-b319-d886d1a9b2c8",
    ),
    (
        "cfg:ReportObject",
        "Print",
        "a11fe36e-0b45-4c07-80b3-2346b660a51e",
    ),
    (
        "cfg:ReportObject",
        "ReportSettings",
        "0fb774df-ec1c-4e23-9ed1-e089974f74bf",
    ),
    (
        "cfg:ReportObject",
        "RestoreValues",
        "71e0226e-ebb2-4e33-8745-0a94a01bbf15",
    ),
    (
        "cfg:ReportObject",
        "Save",
        "a6d73055-3730-42e7-8934-3145ee987141",
    ),
    (
        "cfg:ReportObject",
        "SaveReportSettings",
        "7910bb04-ddcc-4e5d-89f0-104c6ad0f187",
    ),
    (
        "cfg:ReportObject",
        "SaveValues",
        "239f0103-8de9-4fdf-b485-eb5531da7e51",
    ),
    (
        "cfg:ReportObject",
        "SaveVariant",
        "9bffcf73-7b1d-4a8d-bf23-5e051af3ee29",
    ),
    (
        "cfg:TaskObject",
        "Copy",
        "68baa1bc-edd1-4d9b-ad80-1d53fb8a7988",
    ),
    (
        "cfg:TaskObject",
        "CustomizeForm",
        "198ea630-fda2-4cda-8a23-f999f4c67ee6",
    ),
    (
        "cfg:TaskObject",
        "Delete",
        "c32d43de-b820-49d0-bf7a-d70829f48f40",
    ),
    (
        "cfg:TaskObject",
        "ExecuteAndClose",
        "32df4349-2607-4c2b-a4b9-bca4a1a28bd7",
    ),
    (
        "cfg:TaskObject",
        "Help",
        "39bb0fe9-771d-4dd5-8a6e-2d16984523af",
    ),
    (
        "cfg:TaskObject",
        "Reread",
        "1f317795-c420-4a30-b594-c492abc55f7a",
    ),
    (
        "cfg:TaskObject",
        "SetDeletionMark",
        "827b541d-30c1-4f06-aecf-92aa496a0835",
    ),
    (
        "cfg:TaskObject",
        "Write",
        "fe558fde-99b3-45d0-a060-9fc2905309f6",
    ),
    (
        "dcsset:SettingsComposer",
        "CancelEdit",
        "8149a06a-dbf3-4d4d-a275-5385a4196fc7",
    ),
    (
        "xs:string",
        "Cancel",
        "679b62d9-ff72-4329-bf3a-c0c32b311dd2",
    ),
    ("xs:string", "Close", "3772996b-41f4-4c47-a5a8-ea397db424ae"),
    (
        "xs:string",
        "CustomizeForm",
        "198ea630-fda2-4cda-8a23-f999f4c67ee6",
    ),
    ("xs:string", "Help", "39bb0fe9-771d-4dd5-8a6e-2d16984523af"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form::is_canonical_uuid;

    #[test]
    fn excluded_command_uuids_round_trip_with_suffix_table() {
        for &(name, uuid) in FORM_STANDARD_EXCLUDED_COMMAND_UUIDS {
            assert!(is_canonical_uuid(uuid), "non-canonical UUID for {name}");
            assert_eq!(form_standard_excluded_command_uuid(name), Some(uuid));
            assert_eq!(form_standard_command_suffix(uuid), Some(name));
        }
        assert_eq!(
            form_standard_excluded_command_name("32df4349-2607-4c2b-a4b9-bca4a1a28bd7", true),
            Some("ExecuteAndClose")
        );
        assert_eq!(
            form_standard_excluded_command_name("32df4349-2607-4c2b-a4b9-bca4a1a28bd7", false),
            Some("WriteAndClose")
        );
    }

    #[test]
    fn select_all_has_the_same_identity_for_plain_and_dynamic_tables() {
        for dynamic in [false, true] {
            let uuid =
                table_item_standard_command_uuid("Table", dynamic, None, "SelectAll").unwrap();
            assert_eq!(uuid, "51c99108-107c-43e1-8918-e48835bf2495");
            assert_eq!(form_table_standard_command_suffix(uuid), Some("SelectAll"));
        }
        assert_ne!(
            item_standard_command_uuid("SpreadSheetDocumentField", false, "SelectAll"),
            Some(TABLE_SELECT_ALL_UUID)
        );
    }

    #[test]
    fn every_item_and_form_standard_command_uuid_is_canonical() {
        for &(tag, dynamic, name, uuid) in ITEM_STANDARD_COMMAND_UUIDS {
            assert!(
                is_canonical_uuid(uuid),
                "non-canonical item command UUID for ({tag}, {dynamic}, {name})"
            );
        }
        for &(class, name, uuid) in FORM_STANDARD_COMMAND_UUIDS {
            assert!(
                is_canonical_uuid(uuid),
                "non-canonical form command UUID for ({class}, {name})"
            );
        }
    }

    #[test]
    fn reverse_item_command_and_group_helpers_match_tables() {
        assert_eq!(
            form_base_free_standard_command_uuid("Form.StandardCommand.Create"),
            Some("4f834c38-add1-45e4-a9f3-cefe3efac5c9")
        );
        assert_eq!(
            form_base_free_standard_command_uuid("Form.StandardCommand.Help"),
            Some("39bb0fe9-771d-4dd5-8a6e-2d16984523af")
        );
        assert_eq!(
            form_base_free_standard_command_uuid("Form.StandardCommand.Cancel"),
            Some("679b62d9-ff72-4329-bf3a-c0c32b311dd2")
        );
        assert_eq!(
            form_base_free_standard_command_uuid("Form.StandardCommand.Write"),
            None
        );
        for &(uuid, name) in COMMON_COMMAND_GROUP_UUIDS {
            assert!(is_canonical_uuid(uuid));
            assert_eq!(common_command_group_uuid(name), Some(uuid));
            if name.starts_with("Form") {
                assert_eq!(form_standard_command_group_name(uuid), Some(name));
            } else {
                assert_eq!(form_standard_command_group_name(uuid), None);
            }
        }
        assert_eq!(
            form_formatted_document_standard_command_suffix("f20eefc2-f819-4ab1-be67-87b3ca2e26e6"),
            Some("Bold")
        );
        assert_eq!(
            form_pdf_document_standard_command_suffix("d9117be6-f436-40fd-9670-8d71b99b2477"),
            Some("ScaleUp")
        );
        assert_eq!(
            form_graphical_schema_standard_command_suffix("e2d6f793-b786-4640-a91b-8d77f73860f1"),
            Some("Print")
        );
        assert_eq!(
            form_spreadsheet_document_standard_command_suffix(
                "02bdf755-7bc7-4e41-a199-f65cef10e6bc"
            ),
            Some("SplitCell")
        );
    }

    /// A settings table's `ExcludedCommand` set as the platform writes it: the
    /// four settings-composer commands of `Settings` without
    /// `StandardSettings`, and the `Selection` table's own `SetTitle`.
    #[test]
    fn settings_table_commands_have_names_and_a_place() {
        for (uuid, name, data_path) in [
            (
                "33ff70c9-5df3-4907-9611-7649411f9180",
                "Group",
                Some("Отчет.МойОтчет.Settings"),
            ),
            (
                "358196aa-1061-458a-8fba-e9cd11081205",
                "LoadSettings",
                Some("Отчет.МойОтчет.Settings"),
            ),
            (
                "49a25ff2-06bc-4547-a119-a428f60bdfbf",
                "SaveSettings",
                Some("Отчет.МойОтчет.Settings"),
            ),
            (
                "23802256-7145-47c7-b379-8d60ca1b1262",
                "Ungroup",
                Some("Отчет.МойОтчет.Settings"),
            ),
            (
                "c71001c4-02f6-4036-89a3-8f54f9435176",
                "SetTitle",
                Some("Отчет.МойОтчет.Settings.Selection"),
            ),
        ] {
            assert_eq!(form_table_standard_command_suffix(uuid), Some(name));
            assert_eq!(
                table_item_standard_command_uuid("Table", false, data_path, name),
                Some(uuid)
            );
        }
    }

    /// Every table command the reader names, the writer places, and back.
    ///
    /// The two directions were separate hand-kept lists, so a name one side
    /// knew and the other did not was a silent loss in one direction or a
    /// refusal in the other. A name repeated under two uuids (`OutputList`,
    /// `Choose`, `Delete`) is placed as one of them, so the walk compares the
    /// name read back, not the uuid.
    #[test]
    fn every_table_standard_command_reads_back_under_its_own_name() {
        for &(uuid, name) in TABLE_STANDARD_COMMAND_UUIDS {
            assert!(
                is_canonical_uuid(uuid),
                "non-canonical table command UUID for {name}"
            );
            assert_eq!(form_table_standard_command_suffix(uuid), Some(name));
        }
        const DATA_PATHS: &[Option<&str>] = &[
            None,
            Some("Отчет.МойОтчет.Settings"),
            Some("Отчет.МойОтчет.Settings.Selection"),
        ];
        for &(uuid, name) in TABLE_STANDARD_COMMAND_UUIDS {
            let placed = [false, true].into_iter().find_map(|dynamic_list| {
                DATA_PATHS.iter().find_map(|data_path| {
                    let placed =
                        table_item_standard_command_uuid("Table", dynamic_list, *data_path, name)?;
                    (form_table_standard_command_suffix(placed) == Some(name)).then_some(placed)
                })
            });
            assert!(
                placed.is_some(),
                "{name} ({uuid}) is named on reading and placed by no table context"
            );
        }
    }
}
