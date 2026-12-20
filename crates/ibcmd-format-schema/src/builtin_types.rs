//! Declarative single-source-of-truth registry of 1C platform built-in types,
//! reference-family type sets, and root-bound / form-scoped type references.
//!
//! Replaces the previously duplicated compiler (`builtin_type_ids.rs`) and
//! exporter (`types.rs`) UUID tables with a single unified table.

/// Counted array, distinct from the immutable FixedArray type below.
pub const ARRAY_VALUE_TYPE: &str = "51e7a0d2-530b-11d4-b98a-008048da3034";

/// `{"#",<this>,{<count>,<value>...}}`: `v8:FixedArray`.
pub const FIXED_ARRAY_TYPE: &str = "4500381b-db30-4a10-9db4-990038032acf";

pub const CONSTANTS_SET_TYPE_UUID: &str = "dcfc3784-a14f-4786-ac7b-c82db5ba275f";
pub const CHART_TYPE_UUID: &str = "3543ef08-3316-4f7e-9447-0cd0a1cbf1d5";
pub const GANTT_CHART_TYPE_UUID: &str = "3a6e63bf-16aa-42eb-b48c-2fff9670ad2f";
pub const GANTT_CHART_TYPE_REFERENCE: &str = "d5p1:GanttChart";
pub const DATA_ANALYSIS_TIME_INTERVAL_UNIT_TYPE_UUID: &str = "77a01c71-e9b2-4617-af07-c95a4b74548a";
pub const DATA_ANALYSIS_TIME_INTERVAL_UNIT_TYPE_REFERENCE: &str =
    "d5p1:DataAnalysisTimeIntervalUnitType";
pub const REPORT_BUILDER_TYPE_UUID: &str = "0dda99d9-ae9f-43d2-b7ac-44f3fb0d4059";
pub const DATA_PROCESSOR_SETTINGS_COMPOSER_TYPE_UUID: &str = "cab0d12b-3c88-4993-8edc-8c3827cadc7d";
pub const DATA_PROCESSOR_SETTINGS_COMPOSER_TYPE_NAME: &str = "dcsset:SettingsComposer";
pub const TYPE_DESCRIPTION_TYPE_UUID: &str = "f5c65050-3bbb-11d5-b988-0050bae0a95d";
pub const PDF_DOCUMENT_TYPE_REFERENCE: &str = "pdfdoc:PDFDocument";
pub const GEOGRAPHICAL_SCHEMA_TYPE_REFERENCE: &str = "d5p1:GeographicalSchema";
pub const PLANNER_TYPE_UUID: &str = "43dc7f37-5b1d-42a7-8f28-f545080d0255";
pub const PLANNER_TYPE_REFERENCE: &str = "pl:Planner";

/// Entry in the unified built-in platform type table.
///
/// `exporter_visible`: whether `builtin_type_reference` returns this QName
/// directly (some DCS/compiler-only types are resolved only on compile or via
/// document-shape-specific tables).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltinTypeEntry {
    pub qname: &'static str,
    pub id: &'static str,
    pub exporter_visible: bool,
}

const fn ty(qname: &'static str, id: &'static str) -> BuiltinTypeEntry {
    BuiltinTypeEntry {
        qname,
        id,
        exporter_visible: true,
    }
}

const fn compile_only(qname: &'static str, id: &'static str) -> BuiltinTypeEntry {
    BuiltinTypeEntry {
        qname,
        id,
        exporter_visible: false,
    }
}

/// Platform types named in `<v8:Type>` / `<v8:TypeSet>` that the configuration
/// does not generate.
pub const BUILTIN_TYPES: &[BuiltinTypeEntry] = &[
    ty("v8:ValueStorage", "e199ca70-93cf-46ce-a54b-6edc88c3a296"),
    ty("v8:UUID", "fc01b5df-97fe-449b-83d4-218a090e681e"),
    ty("v8:ValueTable", "acf6192e-81ca-46ef-93a6-5a6968b78663"),
    ty("v8:ValueTree", "e603c0f2-92fb-4d47-8f38-a44a381cf235"),
    ty("v8:FixedStructure", "3ee983d7-ace7-40f9-bb7e-2e916fcddd56"),
    ty("v8:FixedArray", FIXED_ARRAY_TYPE),
    ty("v8:FixedMap", "220455ea-6c85-4513-996f-bbe79ed07774"),
    ty("v8:StandardPeriod", "2fdc88ec-7c9b-43cd-8ba5-873f043bdd88"),
    ty(
        "v8:StandardBeginningDate",
        "0387f3a2-7df5-4804-948b-4580a51e4a15",
    ),
    ty("v8:ValueListType", "4772b3b4-f4a3-49c0-a1a5-8cb5961511a3"),
    ty("v8:TypeDescription", TYPE_DESCRIPTION_TYPE_UUID),
    compile_only("v8:FillChecking", "98ea8e5a-b586-442b-b944-6e3447734aa7"),
    ty(
        "v8ui:FormattedString",
        "140b5ff4-37b1-4df5-b5ec-a0bfd2b94f8f",
    ),
    ty("v8ui:Color", "9cd510c7-abfc-11d4-9434-004095e12fc7"),
    ty("v8ui:Font", "9cd510c8-abfc-11d4-9434-004095e12fc7"),
    ty("v8ui:Picture", "e6f51714-91cb-4dce-94fe-90ae3e3e1ad1"),
    ty("v8ui:VerticalAlign", "52616226-8ccf-4d1d-a3da-827eeb4f9cf9"),
    ty(
        "v8ui:HorizontalAlign",
        "43f9c095-40e8-441a-8fad-20a45798c71b",
    ),
    ty(
        "v8ui:SizeChangeMode",
        "7a0135c7-5b77-4de2-839e-25c5e63a2142",
    ),
    ty(
        "mxl:SpreadsheetDocument",
        "e603103e-a318-4edc-a014-b1c6cf94d49f",
    ),
    compile_only(
        "fd:FormattedDocument",
        "151f8778-e2d0-496a-9f02-d9ffd93b57ec",
    ),
    compile_only("pdfdoc:PDFDocument", "48510817-200c-48c2-9973-06cf90840514"),
    compile_only("pl:Planner", PLANNER_TYPE_UUID),
    compile_only(
        DATA_PROCESSOR_SETTINGS_COMPOSER_TYPE_NAME,
        DATA_PROCESSOR_SETTINGS_COMPOSER_TYPE_UUID,
    ),
    compile_only("dcsset:Filter", "f6841c6b-6c71-4c82-ae9e-d08b49db326c"),
    compile_only(
        "dcsset:DataCompositionComparisonType",
        "dcbf2698-3c1f-4a22-997f-48070ae9bd64",
    ),
    compile_only(
        "dcsset:DataCompositionFieldPlacement",
        "a090004e-b706-453f-aa10-090a77b53757",
    ),
    compile_only(
        "dcscor:DataCompositionSortDirection",
        "af4a19b5-da3d-406f-be0c-81143e400452",
    ),
    compile_only(
        "dcscor:DataCompositionGroupType",
        "0e0850cf-0634-414e-85ba-9a88a8bd44c4",
    ),
    compile_only(
        "dcscor:DataCompositionPeriodAdditionType",
        "c6a52555-d20f-452c-bfc2-1b53e9a56063",
    ),
    compile_only("dcscor:Field", "913e8016-6e90-47a0-b2a0-4513f4edad61"),
    ty(
        "ent:AccountingRecordType",
        "741ae838-6e42-4ac0-b6a4-17e5604b0669",
    ),
    ty("ent:AccountType", "872f7198-7083-4e3e-b57e-a2a9802c769e"),
    ty(
        "ent:AccumulationRecordType",
        "5a49abd5-936d-4f46-8499-9cb204efe378",
    ),
    compile_only("ent:ComparisonType", "b1b064f3-ae38-49bf-8c6d-390c65fd94af"),
    ty("cfg:ConstantsSet", CONSTANTS_SET_TYPE_UUID),
    ty("cfg:ReportBuilder", REPORT_BUILDER_TYPE_UUID),
    ty("cfg:ReportObject", "1dd6fdb9-553d-40d4-b2d1-c7fc31f497bb"),
    ty("cfg:DynamicList", "65abad24-838b-4987-8b35-ed9e2bd4d9c8"),
    ty("cfg:AnyIBRef", "280f5f0e-9c8a-49cc-bf6d-4d296cc17a63"),
    // Older compatibility mode alias (read-only; id resolves back to cfg:AnyIBRef).
    compile_only("cfg:AnyRef", "280f5f0e-9c8a-49cc-bf6d-4d296cc17a63"),
    ty("cfg:CatalogRef", "e61ef7b8-f3e1-4f4b-8ac7-676e90524997"),
    ty("cfg:DocumentRef", "38bfd075-3e63-4aaa-a93e-94521380d579"),
    ty("cfg:EnumRef", "474c3bf6-08b5-4ddc-a2ad-989cedf11583"),
    ty(
        "cfg:ExchangePlanRef",
        "0a52f9de-73ea-4507-81e8-66217bead73a",
    ),
    ty(
        "cfg:ChartOfCharacteristicTypesRef",
        "99892482-ed55-4fb5-a7f7-20888820a758",
    ),
    ty(
        "cfg:ChartOfAccountsRef",
        "ac606d60-0209-4159-8e4c-794bc091ce38",
    ),
    ty(
        "cfg:ChartOfCalculationTypesRef",
        "593cd424-0877-470d-91f9-b90a982059b4",
    ),
    ty(
        "cfg:BusinessProcessRef",
        "214fa4d8-6ba4-4748-a5e1-6332b5887780",
    ),
    ty(
        "cfg:BusinessProcessRoutePointRef",
        "11e5f865-1501-40c6-b4d4-022095a296a5",
    ),
    ty("cfg:TaskRef", "6291e9b3-8df5-44e1-b6b2-d9fe008016c0"),
    ty("cfg:CatalogObject", "cf4abea6-37b2-11d4-940f-008048da11f9"),
    ty("cfg:DocumentObject", "061d872a-5787-460e-95ac-ed74ea3a3e84"),
    ty(
        "cfg:ExchangePlanObject",
        "857c4a91-e5f4-4fac-86ec-787626f1c108",
    ),
    ty(
        "cfg:ChartOfCharacteristicTypesObject",
        "82a1b659-b220-4d94-a9bd-14d757b95a48",
    ),
    ty(
        "cfg:ChartOfAccountsObject",
        "238e7e88-3c5f-48b2-8a3b-81ebbecb20ed",
    ),
    ty(
        "cfg:ChartOfCalculationTypesObject",
        "30b100d6-b29f-47ac-aec7-cb8ca8a54767",
    ),
    ty(
        "cfg:BusinessProcessObject",
        "fcd3404e-1523-48ce-9bc0-ecdb822684a1",
    ),
    ty("cfg:TaskObject", "3e63355c-1378-4953-be9b-1deb5fb6bec5"),
    ty(
        "cfg:ConstantValueManager",
        "0195e80c-b157-11d4-9435-004095e12fc7",
    ),
    ty(
        "cfg:InformationRegisterRecordSet",
        "13134201-f60b-11d5-a3c7-0050bae0a776",
    ),
    ty(
        "cfg:AccountingRegisterRecordSet",
        "2deed9b8-0056-4ffe-a473-c20a6c32a0bc",
    ),
    ty(
        "cfg:AccumulationRegisterRecordSet",
        "b64d9a40-1642-11d6-a3c7-0050bae0a776",
    ),
    ty(
        "cfg:CalculationRegisterRecordSet",
        "f2de87a8-64e5-45eb-a22d-b3aedab050e7",
    ),
    ty(
        "cfg:SequenceRecordSet",
        "274bf899-db0e-4df6-8ab5-67bf6371ec0b",
    ),
    ty(
        "cfg:RecalculationRecordSet",
        "bc587f20-35d9-11d6-a3c7-0050bae0a776",
    ),
    ty("cfg:CatalogManager", "82faabf3-7f9b-4b2e-b499-98876415f270"),
    ty(
        "cfg:DocumentManager",
        "26dd1dee-252a-4942-b4b5-62ea44ed8030",
    ),
    ty(
        "cfg:DocumentJournalManager",
        "92e7f73f-bd66-4d9e-bc43-bae2acfadfd5",
    ),
    ty(
        "cfg:ChartOfCharacteristicTypesManager",
        "7612de75-8b10-466a-b235-68572c605d92",
    ),
    ty(
        "cfg:ChartOfAccountsManager",
        "2066866d-9d38-47fe-a272-3cd416eb9c85",
    ),
    ty(
        "cfg:ChartOfCalculationTypesManager",
        "3eab4ff4-f2d1-4c96-831c-04711b093999",
    ),
    ty(
        "cfg:InformationRegisterManager",
        "1aa09f48-f6d5-4999-a7f5-02a15794c795",
    ),
    ty(
        "cfg:AccumulationRegisterManager",
        "0dee6ca3-50a1-4f94-8c34-e70eeb802d81",
    ),
    ty(
        "cfg:AccountingRegisterManager",
        "3ab47eda-6a5c-4590-9b08-0e633aa2f376",
    ),
    ty(
        "cfg:CalculationRegisterManager",
        "2d0abc8e-dede-4184-afd7-7ae8da588d47",
    ),
    ty(
        "cfg:BusinessProcessManager",
        "38f1038d-8b0b-438b-bfbe-830a60a1153a",
    ),
    ty("cfg:TaskManager", "5e268c17-8035-458f-8041-daf9b15d05c9"),
];

/// Platform types whose prefix is generated per document (`d5p1:Chart`,
/// `d7p1:Chart`): matched by local name; the placeholder uses `d0p1:`.
pub const BUILTIN_LOCAL_TYPES: &[(&str, &str)] = &[
    ("d0p1:Filter", "4652c4ec-1d1d-4af4-b835-e33fcb43af8c"),
    ("d0p1:Chart", CHART_TYPE_UUID),
    ("d0p1:GanttChart", GANTT_CHART_TYPE_UUID),
    ("d0p1:Dendrogram", "2957f638-fc52-4bbb-9bd5-614550730ca6"),
    ("d0p1:TextDocument", "ebf766b1-f32c-11d3-9851-008048da1252"),
    (
        "d0p1:GeographicalSchema",
        "95de81b0-81c3-4936-9dbb-6400e5c90378",
    ),
    (
        "d0p1:FlowchartContextType",
        "4af83795-fc2a-48cd-9bea-ce665789a62c",
    ),
    (
        "d0p1:DataAnalysisTimeIntervalUnitType",
        DATA_ANALYSIS_TIME_INTERVAL_UNIT_TYPE_UUID,
    ),
    (
        "d0p1:AnalysisDataType",
        "0bc96bbe-a6e8-4fdc-aecd-57f493904535",
    ),
    (
        "d0p1:AssociationRulesDataSourceType",
        "050f918e-cda3-4d92-997a-df4a76f00cd1",
    ),
    (
        "d0p1:AssociationRulesPruneType",
        "f8cdf4bc-4411-4b98-b8a3-d6f8e3ddb1c7",
    ),
    (
        "d0p1:ClusterizationMethod",
        "df706cce-3392-469c-af4c-cd4a13bf13bb",
    ),
    (
        "d0p1:DataAnalysisAssociationRulesOrderType",
        "e838bbb4-8cdd-4b96-8259-66a1c44ca631",
    ),
    (
        "d0p1:DataAnalysisColumnTypeAssociationRules",
        "148a98e5-0ad6-42c9-8133-e5ebbff69734",
    ),
    (
        "d0p1:DataAnalysisColumnTypeClusterization",
        "ffdb46a2-3f23-4712-bad7-ad26997fb2d4",
    ),
    (
        "d0p1:DataAnalysisColumnTypeDecisionTree",
        "5f290fad-aa2a-4245-b200-cd035ab19571",
    ),
    (
        "d0p1:DataAnalysisColumnTypeSequentialPatterns",
        "7d8b2989-2a0a-4334-afe1-82ceb63cf38a",
    ),
    (
        "d0p1:DataAnalysisColumnTypeSummaryStatistics",
        "efb63b25-8150-4c82-9687-970924f5f1f8",
    ),
    (
        "d0p1:DataAnalysisDistanceMetricType",
        "0d3438ab-6412-4d39-91a9-a7d4e8418d27",
    ),
    (
        "d0p1:DataAnalysisNumericValueUseType",
        "2ee0f1c6-3781-421d-b7de-c4c359cb159c",
    ),
    (
        "d0p1:DataAnalysisResultTableFillType",
        "18ae9d87-950e-44a6-883a-1cd1f63040fb",
    ),
    (
        "d0p1:DataAnalysisSequentialPatternsOrderType",
        "6359f32c-4192-46cf-86c0-2f897b70a339",
    ),
    (
        "d0p1:DataAnalysisStandardizationType",
        "afaa3f6e-29a1-4064-a825-73699c7db53b",
    ),
    (
        "d0p1:DecisionTreeSimplificationType",
        "4622a61b-5817-4bf3-bf46-08bed102c02a",
    ),
    (
        "d0p1:PredictionModelColumnType",
        "d015cb03-c768-4078-bb5d-b9404d99bc4c",
    ),
    (
        "d0p1:ConditionalAppearance",
        "7dd764b6-b22f-4712-8edc-c0d634340e60",
    ),
];

/// Platform types bound at every document root (`cfg:`, `v8:`, `v8ui:`, `ent:`).
pub const ROOT_BOUND_PLATFORM_TYPE_REFERENCES: &[(&str, &str)] = &[
    (CONSTANTS_SET_TYPE_UUID, "cfg:ConstantsSet"),
    (TYPE_DESCRIPTION_TYPE_UUID, "v8:TypeDescription"),
    ("e6f51714-91cb-4dce-94fe-90ae3e3e1ad1", "v8ui:Picture"),
    ("1dd6fdb9-553d-40d4-b2d1-c7fc31f497bb", "cfg:ReportObject"),
    ("52616226-8ccf-4d1d-a3da-827eeb4f9cf9", "v8ui:VerticalAlign"),
    (REPORT_BUILDER_TYPE_UUID, "cfg:ReportBuilder"),
    ("65abad24-838b-4987-8b35-ed9e2bd4d9c8", "cfg:DynamicList"),
    (
        "5a49abd5-936d-4f46-8499-9cb204efe378",
        "ent:AccumulationRecordType",
    ),
    ("872f7198-7083-4e3e-b57e-a2a9802c769e", "ent:AccountType"),
    (
        "741ae838-6e42-4ac0-b6a4-17e5604b0669",
        "ent:AccountingRecordType",
    ),
    (
        "43f9c095-40e8-441a-8fad-20a45798c71b",
        "v8ui:HorizontalAlign",
    ),
    (
        "7a0135c7-5b77-4de2-839e-25c5e63a2142",
        "v8ui:SizeChangeMode",
    ),
];

/// Platform type IDs used by serialized Form type patterns whose prefix is
/// fixed by the form document shape (`d5p1:` or canonical inline prefixes).
pub const FORM_BUILTIN_TYPE_REFERENCES: &[(&str, &str)] = &[
    (
        DATA_PROCESSOR_SETTINGS_COMPOSER_TYPE_UUID,
        DATA_PROCESSOR_SETTINGS_COMPOSER_TYPE_NAME,
    ),
    (
        "151f8778-e2d0-496a-9f02-d9ffd93b57ec",
        "fd:FormattedDocument",
    ),
    ("ebf766b1-f32c-11d3-9851-008048da1252", "d5p1:TextDocument"),
    (CHART_TYPE_UUID, "d5p1:Chart"),
    (GANTT_CHART_TYPE_UUID, GANTT_CHART_TYPE_REFERENCE),
    (
        DATA_ANALYSIS_TIME_INTERVAL_UNIT_TYPE_UUID,
        DATA_ANALYSIS_TIME_INTERVAL_UNIT_TYPE_REFERENCE,
    ),
    (
        "4af83795-fc2a-48cd-9bea-ce665789a62c",
        "d5p1:FlowchartContextType",
    ),
    (
        "48510817-200c-48c2-9973-06cf90840514",
        PDF_DOCUMENT_TYPE_REFERENCE,
    ),
    (
        "95de81b0-81c3-4936-9dbb-6400e5c90378",
        GEOGRAPHICAL_SCHEMA_TYPE_REFERENCE,
    ),
    (PLANNER_TYPE_UUID, PLANNER_TYPE_REFERENCE),
];

/// Platform reference-family TypeIds (protocol identifiers, not metadata UUIDs).
pub const DCS_BUILTIN_REFERENCE_TYPE_SETS: &[(&str, &str)] = &[
    (
        "0a52f9de-73ea-4507-81e8-66217bead73a",
        "cfg:ExchangePlanRef",
    ),
    (
        "11e5f865-1501-40c6-b4d4-022095a296a5",
        "cfg:BusinessProcessRoutePointRef",
    ),
    (
        "214fa4d8-6ba4-4748-a5e1-6332b5887780",
        "cfg:BusinessProcessRef",
    ),
    ("38bfd075-3e63-4aaa-a93e-94521380d579", "cfg:DocumentRef"),
    ("474c3bf6-08b5-4ddc-a2ad-989cedf11583", "cfg:EnumRef"),
    (
        "593cd424-0877-470d-91f9-b90a982059b4",
        "cfg:ChartOfCalculationTypesRef",
    ),
    ("6291e9b3-8df5-44e1-b6b2-d9fe008016c0", "cfg:TaskRef"),
    (
        "99892482-ed55-4fb5-a7f7-20888820a758",
        "cfg:ChartOfCharacteristicTypesRef",
    ),
    (
        "ac606d60-0209-4159-8e4c-794bc091ce38",
        "cfg:ChartOfAccountsRef",
    ),
    ("e61ef7b8-f3e1-4f4b-8ac7-676e90524997", "cfg:CatalogRef"),
];

pub fn builtin_type_id(name: &str) -> Option<&'static str> {
    if let Some(entry) = BUILTIN_TYPES.iter().find(|entry| entry.qname == name) {
        return Some(entry.id);
    }
    let (prefix, local) = name.split_once(':')?;
    if !(prefix.starts_with('d') && prefix.ends_with("p1")) {
        return None;
    }
    BUILTIN_LOCAL_TYPES
        .iter()
        .find(|(candidate, _)| candidate.split_once(':').map(|(_, own)| own) == Some(local))
        .map(|(_, id)| *id)
}

/// The inverse: a platform type's id -> the name `<v8:Type>` writes.
pub fn builtin_type_qname(type_id: &str) -> Option<&'static str> {
    BUILTIN_TYPES
        .iter()
        .find_map(|entry| (entry.id == type_id).then_some(entry.qname))
        .or_else(|| {
            BUILTIN_LOCAL_TYPES
                .iter()
                .find_map(|(name, id)| (*id == type_id).then_some(*name))
        })
}

/// Core exporter-visible built-in type reference lookup (excluding the
/// `ibcmd_schema::metadata_storage_facts` data-processor fallback).
pub fn builtin_type_reference_core(type_id: &str) -> Option<&'static str> {
    BUILTIN_TYPES
        .iter()
        .find_map(|entry| (entry.exporter_visible && entry.id == type_id).then_some(entry.qname))
        .or_else(|| {
            ROOT_BOUND_PLATFORM_TYPE_REFERENCES
                .iter()
                .find_map(|(candidate, reference)| {
                    candidate
                        .eq_ignore_ascii_case(type_id)
                        .then_some(*reference)
                })
        })
        .or_else(|| {
            DCS_BUILTIN_REFERENCE_TYPE_SETS
                .iter()
                .find_map(|(candidate, reference)| (*candidate == type_id).then_some(*reference))
        })
}

/// Form-document-scoped built-in type reference lookup (case-insensitive).
pub fn form_builtin_type_reference_direct(type_id: &str) -> Option<&'static str> {
    FORM_BUILTIN_TYPE_REFERENCES
        .iter()
        .find_map(|(candidate, reference)| {
            candidate
                .eq_ignore_ascii_case(type_id)
                .then_some(*reference)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_ref_reads_as_the_any_ib_ref_type_set() {
        assert_eq!(
            builtin_type_id("cfg:AnyRef"),
            builtin_type_id("cfg:AnyIBRef")
        );
        assert!(builtin_type_id("cfg:AnyRef").is_some());
        assert_eq!(
            builtin_type_qname("280f5f0e-9c8a-49cc-bf6d-4d296cc17a63"),
            Some("cfg:AnyIBRef")
        );
    }

    #[test]
    fn root_bound_and_dcs_tables_match_unified_builtin_types() {
        for &(id, qname) in ROOT_BOUND_PLATFORM_TYPE_REFERENCES
            .iter()
            .chain(DCS_BUILTIN_REFERENCE_TYPE_SETS)
        {
            assert_eq!(builtin_type_id(qname), Some(id), "{qname}");
            assert_eq!(builtin_type_qname(id), Some(qname), "{id}");
            assert_eq!(builtin_type_reference_core(id), Some(qname), "{id}");
        }
    }
}
