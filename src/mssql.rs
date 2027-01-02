use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use ibcmd_core::artifact::StorageProfileId;
use ibcmd_core::storage::{
    MultipartIdentity, StorageKey, StoragePatchEntry, StoragePatchOutcome, StoragePatchTarget,
    StorageProvenance,
};
use ibcmd_core::version::XmlDialect;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::Digest;

use crate::adapters::mssql_legacy::LEGACY_MSSQL_STORAGE_PROFILE_ID;
use crate::cli::{
    InfobaseConfigSourceVersion, MssqlActivateStagedMainArgs, MssqlActivationDiffArgs,
    MssqlActivationSnapshotArgs, MssqlAuditSourceParityArgs, MssqlCloneArgs, MssqlCompareArgs,
    MssqlDeltaExportArgs, MssqlDeltaImportArgs, MssqlMainActivationModeArg,
    MssqlStageAccountingRegisterObjectArgs, MssqlStageAccumulationRegisterObjectArgs,
    MssqlStageBotObjectArgs, MssqlStageBusinessProcessObjectArgs,
    MssqlStageCalculationRegisterObjectArgs, MssqlStageCatalogObjectArgs,
    MssqlStageChartOfAccountsObjectArgs, MssqlStageChartOfCalculationRegistersObjectArgs,
    MssqlStageChartOfCalculationTypesObjectArgs, MssqlStageChartOfCharacteristicTypesObjectArgs,
    MssqlStageCommandGroupObjectArgs, MssqlStageCommonAttributeObjectArgs,
    MssqlStageCommonCommandObjectArgs, MssqlStageCommonFormObjectArgs, MssqlStageCommonModuleArgs,
    MssqlStageCommonModuleMetadataArgs, MssqlStageCommonModuleObjectArgs,
    MssqlStageCommonModuleObjectsArgs, MssqlStageCommonModulesArgs,
    MssqlStageCommonPictureObjectArgs, MssqlStageCommonTemplateObjectArgs,
    MssqlStageConstantObjectArgs, MssqlStageDataProcessorObjectArgs,
    MssqlStageDefinedTypeObjectArgs, MssqlStageDocumentJournalObjectArgs,
    MssqlStageDocumentNumeratorObjectArgs, MssqlStageDocumentObjectArgs, MssqlStageEnumObjectArgs,
    MssqlStageEventSubscriptionObjectArgs, MssqlStageExchangePlanObjectArgs,
    MssqlStageFilterCriteriaObjectArgs, MssqlStageFunctionalOptionObjectArgs,
    MssqlStageFunctionalOptionsParameterObjectArgs, MssqlStageHTTPServiceObjectArgs,
    MssqlStageInformationRegisterObjectArgs, MssqlStageIntegrationServiceObjectArgs,
    MssqlStageLanguageObjectArgs, MssqlStageMetadataObjectsArgs, MssqlStageReportObjectArgs,
    MssqlStageRoleObjectArgs, MssqlStageScheduledJobObjectArgs, MssqlStageSequenceObjectArgs,
    MssqlStageSessionParameterObjectArgs, MssqlStageSettingsStorageObjectArgs,
    MssqlStageSourceCommonModuleObjectsArgs, MssqlStageSourceMetadataObjectsArgs,
    MssqlStageSourceObjectsArgs, MssqlStageStyleItemObjectArgs, MssqlStageStyleObjectArgs,
    MssqlStageSubsystemObjectArgs, MssqlStageTaskObjectArgs, MssqlStageWSReferenceObjectArgs,
    MssqlStageWebServiceObjectArgs, MssqlStageXdtopackageObjectArgs, MssqlStorageExportArgs,
    MssqlStorageImportArgs,
};
use crate::compiler::bodies::template::{
    TemplateKind, TemplateSource, compile_evidenced_template,
    compile_evidenced_template_with_source_policy, compile_scalar_source_template,
};
use crate::compiler::families::assets::{SourceAssetRegistry, SourceAssetRole};
use crate::compiler::{
    AdditionalIndexesMapping, CompileAxes, CompileRequest, SourcePayload, compile_source,
};
use crate::metadata_model::descriptor_patch::{
    compile_common_module_descriptor_blob, compile_or_patch_descriptor_blob,
};
use crate::module_blob::{
    CommonModuleProperties, InterfaceAssetSource, MetadataSource, MetadataSourceContext,
    PredefinedPatch, SimpleMetadataXmlProperties, VersionReplacement,
    business_process_flowchart_base_free_blockers, command_interface_base_free_blockers,
    command_interface_xml_can_pack_without_base, common_module_metadata_base_free_blockers,
    form_body_base_free_blockers, form_body_base_free_compilation_blockers, hex_sha256,
    interface_asset_plaintext, metadata_xml_base_free_blockers, module_blob_text_sha256,
    pack_business_process_flowchart_blob_from_xml, pack_command_interface_blob_from_xml,
    pack_exchange_plan_content_blob_from_xml, pack_ext_picture_blob_from_xml_and_bytes,
    pack_form_body_blob_from_form_xml_base_free,
    pack_form_body_blob_from_form_xml_with_source_and_assets, pack_help_blob_from_parts,
    pack_interface_asset_blob, pack_module_blob_container_bytes, pack_role_rights_blob_base_free,
    pack_role_rights_blob_from_xml_with_source, pack_schedule_blob_from_xml,
    pack_style_body_blob_from_xml, parse_common_module_properties,
    parse_ext_picture_file_name_from_xml, parse_help_pages_from_xml,
    parse_simple_metadata_xml_properties, parse_template_type_from_xml,
    patch_predefined_data_blob_from_xml, patch_versions_blob_bytes,
    patch_versions_blob_bytes_allowing_additions, predefined_data_base_free_blockers,
    raw_deflated_first_base64_payload_sha256, raw_deflated_help_content_sha256,
    raw_deflated_plain_sha256, role_rights_base_free_blockers, versions_base_free_blockers,
};
use crate::module_blob::{HtmlPageOwner, html_page_storage_bytes_with_attachments};
use crate::mssql_main_activation::{
    MainActivationDryRunReport, MainActivationExecutor, MainActivationMode, MainActivationPlan,
    MainActivationSnapshot as MainPublicationSnapshot, prepare_main_activation_for,
    render_main_activation_sql_with,
};
// The inputs of a main activation, at their old paths (`mssql_apply` reads the marker rule).
pub(crate) use crate::mssql_main_activation::{
    ActivationInputs, allowed_activation_targets, exactly_one_optional_marker,
    read_activation_inputs,
};
use crate::parallel;
use crate::source::{scan_sources, scan_sources_with_prefixes};
use crate::source_audit::{
    SourceLoadCoverageAuditReport, audit_source_load_coverage_from_manifest,
};
use crate::source_listing;
use crate::sql::{
    ScriptVariables, SqlBackend, SqlExec, SqlLogin, SqlOptions, SqlParam, SqlTarget, SqlTools,
};

pub mod base_free_cf;
pub mod cf_load_stage;
mod delta_stage;
#[cfg(test)]
mod descriptor_tests;
pub(crate) use delta_stage::{
    FormImports, default_handler_slots, handler_slot_defaults, same_body,
};
mod import_guard;
mod incremental_object_add;
pub(crate) use import_guard::PreparedImport;
pub(crate) mod empty_stage;
pub mod files_stage;
mod form_representation;
pub(crate) mod offline_compile;
mod override_stage;
mod patch_refusal;
mod stage_guard;
// For the import into a file infobase (`crate::file_infobase`).
pub(crate) use override_stage::deleted_row as stage_deleted_row;
pub(crate) use stage_guard::{
    GuardRequest, StageKind, TreeFiles, external_form_equal, handler_warning, merge_form_warnings,
    projected_form_matches, stored_form_details, strict_import_content_equal,
    strict_source_content_equal, verify_staged_state, verify_staged_state_locked,
    wanted as stage_guard_wanted,
};
mod stage_timing;

pub use override_stage::StageOverrides;
pub use stage_guard::{StageRefused, StageVerification};

pub use empty_stage::{
    EmptyStageAuditOptions, EmptyStageAuditReport, audit_empty_stage, empty_stage_summary,
};
pub use offline_compile::{
    CompiledContainerRows, compile_source_rows_offline, pack_module_text, skipped_bodies,
};

#[derive(Debug, Serialize, Deserialize)]
pub struct MssqlCompareReport {
    pub left: String,
    pub right: String,
    pub same: bool,
    pub summary: MssqlCompareSummary,
    pub differences: Vec<MssqlDifference>,
}

#[derive(Debug, Serialize)]
pub struct MssqlSourceParityAuditReport {
    pub database: String,
    pub source_root: PathBuf,
    pub source_version: Option<String>,
    pub path_prefixes: Vec<String>,
    pub source_coverage: SourceLoadCoverageAuditReport,
    pub bootstrap_readiness: MssqlSourceBootstrapReadinessReport,
    pub selected_metadata_xml_files: usize,
    pub selected_common_module_xml_files: usize,
    pub prepared_metadata_objects: usize,
    pub prepared_common_modules: usize,
    pub prepared_metadata_body_rows: usize,
    pub prepared_total_config_rows: usize,
    pub prepare_failures: Vec<MssqlSourceParityPrepareFailure>,
    pub prepare_failure_summary: Vec<MssqlSourceParityFailureSummary>,
    pub versions_blob: Option<GeneratedBlobReport>,
    pub version_patch_category: Option<String>,
    pub version_patch_error: Option<String>,
    pub version_replacements: Vec<VersionReplacement>,
    pub config_digest_parity: MssqlSourceConfigDigestParityReport,
    pub batches: Vec<MssqlSourceParityBatchReport>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct MssqlSourceBootstrapReadinessReport {
    pub selected_objects: usize,
    pub config_rows: usize,
    pub rows_requiring_base_blob: usize,
    pub rows_generatable_without_base_blob: usize,
    pub current_staging_rows_fetching_base_blob: usize,
    pub objects_requiring_base_blob: usize,
    pub objects_fully_generatable_without_base_blob: usize,
    pub generation_summary: Vec<MssqlSourceBootstrapGenerationSummary>,
    pub objects: Vec<MssqlSourceBootstrapObjectReport>,
    pub rows: Vec<MssqlSourceBootstrapRowReport>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct MssqlSourceBootstrapGenerationSummary {
    pub generation: String,
    pub row_kind: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct MssqlSourceBootstrapObjectReport {
    pub kind: String,
    pub path: String,
    pub config_rows: usize,
    pub rows_requiring_base_blob: usize,
    pub rows_generatable_without_base_blob: usize,
    pub current_staging_rows_fetching_base_blob: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct MssqlSourceBootstrapRowReport {
    pub owner_kind: String,
    pub object_kind: String,
    pub object_path: String,
    pub source_path: String,
    pub config_file_name: String,
    pub row_kind: String,
    pub generation: String,
    pub current_staging_fetches_base_blob: bool,
    pub reason: String,
}

#[derive(Debug, Serialize)]
pub struct MssqlSourceParityPrepareFailure {
    pub kind: String,
    pub path: String,
    pub category: String,
    pub config_file_name: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct MssqlSourceParityFailureSummary {
    pub category: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct MssqlSourceParityBatchReport {
    pub index: usize,
    pub metadata_objects: usize,
    pub common_modules: usize,
    pub staged_rows: usize,
    pub running_staged_rows: usize,
    pub include_stable_rows: bool,
    pub include_versions_row: bool,
    pub expected_total_rows: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct MssqlSourceConfigDigestParityReport {
    pub expected_rows: usize,
    pub matched_rows: usize,
    pub missing_rows: usize,
    pub different_rows: usize,
    pub plain_matched_rows: usize,
    pub plain_different_rows: usize,
    pub plain_compare_errors: usize,
    pub extra_config_rows: usize,
    pub differences: Vec<MssqlSourceConfigDigestDifference>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct MssqlSourceConfigDigestDifference {
    pub file_name: String,
    pub kind: String,
    pub path: String,
    pub expected_sha256: String,
    pub actual_sha256: Option<String>,
    pub expected_plain_sha256: Option<String>,
    pub actual_plain_sha256: Option<String>,
    pub category: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct MssqlCompareSummary {
    pub left_tables: usize,
    pub right_tables: usize,
    pub missing_in_left: usize,
    pub missing_in_right: usize,
    pub row_count_differences: usize,
    pub column_differences: usize,
    pub checksum_differences: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MssqlDifference {
    pub kind: String,
    pub table: String,
    pub detail: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MssqlCloneReport {
    pub source: String,
    pub target: String,
    pub backup: PathBuf,
    pub restored: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StorageBundleManifest {
    pub source_database: Option<String>,
    pub format: String,
    pub tables: Vec<StorageTableManifest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageTableManifest {
    pub table_name: String,
    #[serde(default)]
    pub file_name: String,
    pub row_count: i64,
    pub binary_bytes: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_checksum: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StorageBundleExportReport {
    pub database: String,
    pub output_dir: PathBuf,
    pub manifest: StorageBundleManifest,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StorageBundleImportReport {
    pub database: String,
    pub input_dir: PathBuf,
    pub before: Vec<StorageTableManifest>,
    pub after: Vec<StorageTableManifest>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DeltaBundleManifest {
    pub source_database: Option<String>,
    pub format: String,
    pub table: StorageTableManifest,
    pub rows: Vec<ConfigSaveRowDigest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigSaveRowDigest {
    pub file_name: String,
    pub part_no: i32,
    pub data_size: i64,
    pub binary_bytes: i64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MssqlActivationSnapshot {
    pub schema_version: u32,
    pub database: String,
    pub tables: Vec<StorageTableManifest>,
    pub config_rows: Vec<ConfigSaveRowDigest>,
    pub config_save_rows: Vec<ConfigSaveRowDigest>,
    #[serde(default)]
    pub params_rows: Vec<ConfigSaveRowDigest>,
}

#[derive(Debug, Serialize)]
pub struct MssqlActivationSnapshotReport {
    pub output: PathBuf,
    pub snapshot: MssqlActivationSnapshot,
}

#[derive(Debug, Serialize)]
pub struct MssqlActivationDiffReport {
    pub before_database: String,
    pub after_database: String,
    pub tables: Vec<MssqlActivationTableDiff>,
    pub config_rows: MssqlActivationRowsDiff,
    pub config_save_rows: MssqlActivationRowsDiff,
    pub params_rows: MssqlActivationRowsDiff,
}

#[derive(Debug, Serialize)]
pub struct MssqlActivateStagedMainReport {
    pub database: String,
    pub claimed_platform_profile: String,
    pub verified_platform_profile: String,
    pub storage_schema_sha256: String,
    pub identity_source: &'static str,
    pub physical_database_binding_verified: bool,
    pub dry_run: bool,
    pub executed: bool,
    pub activation: MainActivationDryRunReport,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publication_sql_session_id: Option<i64>,
    pub script: PathBuf,
    pub recovery: PathBuf,
    pub tail_log_output: Option<PathBuf>,
    pub live_recovery_command: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live_continuation: Option<crate::mssql_live_continue::LiveContinueReport>,
    pub worker_switch: Option<crate::mssql_worker_switch::WorkerSwitchReport>,
    /// Internally created lifetime only; absent on generic endpoint commands.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub managed_worker: Option<serde_json::Value>,
    /// Resolution chosen while the original managed ONLINE owner was retained.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guarded_online_undo: Option<&'static str>,
    /// What the live gate found before the promotion (#409 F-9, F-10): the log backup chain, the tail directory, the sessions whose
    /// work the switch interrupts. Only for the `live` mode on the built-in SQL client.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live_gate: Option<crate::mssql_live_gate::LiveGateReport>,
    /// The report of the own apply (`mssql_config_apply`) that carried the promotion out: the `exclusive` mode of
    /// the built-in SQL client (#408 step 2). Absent when the transaction of this module did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config_apply: Option<crate::mssql_config_apply::ConfigApplyReport>,
}

#[derive(Debug, Serialize)]
pub struct MssqlActivationTableDiff {
    pub table_name: String,
    pub before: StorageTableManifest,
    pub after: StorageTableManifest,
    pub changed: bool,
}

#[derive(Debug, Serialize)]
pub struct MssqlActivationRowsDiff {
    pub inserted: Vec<ConfigSaveRowDigest>,
    pub deleted: Vec<ConfigSaveRowDigest>,
    pub changed: Vec<MssqlActivationRowChange>,
}

#[derive(Debug, Serialize)]
pub struct MssqlActivationRowChange {
    pub before: ConfigSaveRowDigest,
    pub after: ConfigSaveRowDigest,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DeltaBundleExportReport {
    pub database: String,
    pub output_dir: PathBuf,
    pub manifest: DeltaBundleManifest,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DeltaBundleImportReport {
    pub database: String,
    pub input_dir: PathBuf,
    pub manifest_rows: i64,
    pub before: StorageTableManifest,
    pub after: StorageTableManifest,
}

#[derive(Debug, Serialize)]
pub struct StageCommonModuleReport {
    pub database: String,
    pub module_id: String,
    pub module_body_id: String,
    pub text: PathBuf,
    pub script: PathBuf,
    pub before: StorageTableManifest,
    pub after: StorageTableManifest,
    pub module_blob: GeneratedBlobReport,
    pub versions_blob: GeneratedBlobReport,
    pub version_replacements: Vec<VersionReplacement>,
}

#[derive(Debug, Serialize)]
pub struct StageCommonModulesReport {
    pub database: String,
    pub modules: Vec<StagedCommonModuleReport>,
    pub script: PathBuf,
    pub before: StorageTableManifest,
    pub after: StorageTableManifest,
    pub versions_blob: GeneratedBlobReport,
    pub version_replacements: Vec<VersionReplacement>,
}

#[derive(Debug, Serialize)]
pub struct StageCommonModuleMetadataReport {
    pub database: String,
    pub module_id: String,
    pub xml: PathBuf,
    pub properties: CommonModuleProperties,
    pub script: PathBuf,
    pub before: StorageTableManifest,
    pub after: StorageTableManifest,
    pub metadata_plain_bytes: usize,
    pub metadata_blob: GeneratedBlobReport,
    pub versions_blob: GeneratedBlobReport,
    pub version_replacements: Vec<VersionReplacement>,
}

#[derive(Debug, Serialize)]
pub struct StageCommonModuleObjectReport {
    pub database: String,
    pub module_id: String,
    pub module_body_id: String,
    pub xml: PathBuf,
    pub text: PathBuf,
    pub properties: CommonModuleProperties,
    pub script: PathBuf,
    pub before: StorageTableManifest,
    pub after: StorageTableManifest,
    pub metadata_plain_bytes: usize,
    pub metadata_blob: GeneratedBlobReport,
    pub text_bytes: usize,
    pub module_blob: GeneratedBlobReport,
    pub versions_blob: GeneratedBlobReport,
    pub version_replacements: Vec<VersionReplacement>,
}

#[derive(Debug, Serialize)]
pub struct StageCommonModuleObjectsReport {
    pub database: String,
    pub modules: Vec<StagedCommonModuleObjectReport>,
    pub script: PathBuf,
    pub before: StorageTableManifest,
    pub after: StorageTableManifest,
    pub versions_blob: GeneratedBlobReport,
    pub version_replacements: Vec<VersionReplacement>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StagedCommonModuleObjectReport {
    pub module_id: String,
    pub module_body_id: String,
    pub xml: PathBuf,
    pub text: PathBuf,
    pub properties: CommonModuleProperties,
    pub metadata_plain_bytes: usize,
    pub metadata_blob: GeneratedBlobReport,
    pub text_bytes: usize,
    pub module_blob: GeneratedBlobReport,
}

#[derive(Debug, Clone, Serialize)]
pub struct StagedCommonModuleReport {
    pub module_id: String,
    pub module_body_id: String,
    pub text: PathBuf,
    pub text_bytes: usize,
    pub module_blob: GeneratedBlobReport,
}

#[derive(Debug, Serialize)]
pub struct StageSourceObjectsReport {
    pub database: String,
    pub source_version: Option<String>,
    pub metadata_objects: Vec<StagedMetadataObjectReport>,
    pub common_modules: Vec<StagedCommonModuleObjectReport>,
    pub scripts: Vec<PathBuf>,
    pub script: PathBuf,
    pub before: StorageTableManifest,
    pub after: StorageTableManifest,
    pub versions_blob: GeneratedBlobReport,
    /// Identity of the whole base-free stage prepared by the writer.
    #[serde(skip)]
    pub(crate) expected_stage: Option<ibcmd_config_apply::snapshot::StageIdentity>,
    pub version_replacements: Vec<VersionReplacement>,
    /// What the guard compared with the tree, when it ran.
    pub verification: Option<StageVerification>,
    /// What a patch stage built from the tree because the target's rows could
    /// not carry it, when it looked.
    pub overrides: Option<StageOverrides>,
    #[serde(skip)]
    pub(crate) exact_stage: Option<ExactSourceStageReceipt>,
}

#[derive(Debug)]
pub(crate) struct ExactSourceStageReceipt {
    rows: Vec<crate::mssql_main_activation::MainStorageRow>,
    session_id: i64,
}

/// What a bulk stage writes besides the rows of the objects it prepared:
/// the ids of objects the target holds no Config row of, and the platform's
/// `deleted` row.
#[derive(Debug, Default)]
struct StageAdditions {
    /// Objects new to the target: their descriptor rows take no Attributes
    /// from a Config row.
    new_ids: std::collections::HashSet<String>,
    /// The names the `deleted` row lists.
    deleted_names: Vec<String>,
    /// The `deleted` row itself, when there is a name to list.
    deleted_row: Option<Vec<u8>>,
}

#[derive(Debug, Serialize)]
pub struct StageMetadataObjectsReport {
    pub database: String,
    pub objects: Vec<StagedMetadataObjectReport>,
    pub script: PathBuf,
    pub before: StorageTableManifest,
    pub after: StorageTableManifest,
    pub versions_blob: GeneratedBlobReport,
    pub version_replacements: Vec<VersionReplacement>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StagedMetadataObjectReport {
    pub object_id: String,
    pub kind: String,
    pub xml: PathBuf,
    pub properties: SimpleMetadataXmlProperties,
    pub metadata_plain_bytes: usize,
    pub metadata_blob: GeneratedBlobReport,
    pub body_rows: Vec<StagedMetadataBodyReport>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StagedMetadataBodyReport {
    pub body_id: String,
    pub path: PathBuf,
    pub blob: GeneratedBlobReport,
}

#[derive(Debug, Clone, Serialize)]
pub struct GeneratedBlobReport {
    pub bytes: usize,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TableShape {
    table_name: String,
    row_count: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    row_checksum: Option<i64>,
    #[serde(default)]
    columns: Vec<ColumnShape>,
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
struct ColumnShape {
    name: String,
    type_name: String,
    max_length: i16,
    precision: u8,
    scale: u8,
    is_nullable: bool,
}

#[derive(Debug, Deserialize)]
struct DatabaseFile {
    name: String,
    type_desc: String,
    physical_name: String,
}

#[derive(Debug, Deserialize)]
struct BinaryBlobRow {
    file_name: String,
    data_size: i64,
    binary_hex: String,
}

#[derive(Debug, Clone)]
struct CommonModuleStageSpec {
    module_id: String,
    text: PathBuf,
}

#[derive(Debug, Clone)]
struct PreparedCommonModuleStage {
    spec: CommonModuleStageSpec,
    module_body_id: String,
    text_bytes: usize,
    blob: Vec<u8>,
    blob_sha256: String,
}

#[derive(Debug, Clone)]
struct PreparedCommonModuleObjectStage {
    module_id: String,
    module_body_id: String,
    /// False for a module whose tree has no `Ext/Module.bsl`: the platform
    /// stores no `.0` row for it at all (three ERP УХ common modules), so
    /// only the metadata row is staged.
    has_module_body: bool,
    xml: PathBuf,
    text: PathBuf,
    properties: CommonModuleProperties,
    metadata_plain_bytes: usize,
    metadata_blob: Vec<u8>,
    metadata_blob_sha256: String,
    text_bytes: usize,
    module_blob: Vec<u8>,
    module_blob_sha256: String,
}

impl PreparedCommonModuleObjectStage {
    /// The Config rows this module stages: its metadata row, and its body row
    /// when it has one.
    fn row_count(&self) -> usize {
        usize::from(self.stages_metadata_row()) + usize::from(self.has_module_body)
    }

    /// False when the target's own metadata row stays (#395): the blob is empty.
    fn stages_metadata_row(&self) -> bool {
        !self.metadata_blob.is_empty()
    }

    fn row_ids(&self) -> Vec<String> {
        let mut ids = Vec::new();
        if self.stages_metadata_row() {
            ids.push(self.module_id.clone());
        }
        if self.has_module_body {
            ids.push(self.module_body_id.clone());
        }
        ids
    }
}

#[derive(Debug, Clone)]
struct PreparedMetadataObjectStage {
    object_id: String,
    kind: String,
    xml: PathBuf,
    properties: SimpleMetadataXmlProperties,
    metadata_plain_bytes: usize,
    metadata_blob: Vec<u8>,
    metadata_blob_sha256: String,
    body_rows: Vec<PreparedMetadataBodyStage>,
}

#[derive(Debug, Clone)]
struct PreparedMetadataBodyStage {
    body_id: String,
    path: PathBuf,
    blob: Vec<u8>,
    blob_sha256: String,
}

struct PreparedModuleBody {
    blob: Vec<u8>,
    text_bytes: usize,
    output_sha256: String,
}

fn mssql_compile_axes(xml_dialect: XmlDialect) -> CompileAxes {
    CompileAxes::new(
        xml_dialect,
        None,
        None,
        StorageProfileId::parse(LEGACY_MSSQL_STORAGE_PROFILE_ID)
            .expect("legacy MSSQL storage profile is valid"),
        None,
    )
}

fn mssql_compile_axes_from_metadata_xml(xml: &[u8]) -> Result<CompileAxes> {
    let dialect = source_xml_version_from_bytes(xml)?
        .ok_or_else(|| anyhow!("metadata XML does not declare a source version"))?;
    let dialect = XmlDialect::parse(&dialect)?;
    Ok(mssql_compile_axes(dialect))
}

fn legacy_non_xml_compile_axes() -> CompileAxes {
    // Standalone module/versions commands have no owning XML document. Keep
    // their historical dialect explicit; do not infer a platform build from it.
    mssql_compile_axes(XmlDialect::parse("2.20").expect("legacy XCF dialect is valid"))
}

fn mssql_patch_target(key: &str, provenance: &str) -> Result<StoragePatchTarget> {
    Ok(StoragePatchTarget::new(
        StorageKey::new(key)?,
        MultipartIdentity::single(),
        StorageProvenance::new(provenance)?,
    ))
}

fn compile_mssql_source(
    axes: &CompileAxes,
    key: &str,
    provenance: &str,
    source: SourcePayload<'_>,
) -> Result<StoragePatchEntry> {
    compile_source(
        axes,
        CompileRequest::new(mssql_patch_target(key, provenance)?, source),
    )
    .map_err(Into::into)
}

fn compiled_entry_body(
    entry: StoragePatchEntry,
    path: PathBuf,
    label: &str,
) -> Result<PreparedMetadataBodyStage> {
    let body_id = entry.target().key().as_str().to_string();
    match entry.outcome() {
        StoragePatchOutcome::Compiled(payload) => Ok(PreparedMetadataBodyStage {
            body_id,
            path,
            blob: payload.bytes().to_vec(),
            blob_sha256: payload.sha256().to_string(),
        }),
        StoragePatchOutcome::NeedsBase { required, reason } => Err(anyhow!(
            "{label} requires base Config row {required}: {reason}"
        )),
        StoragePatchOutcome::Unsupported { reason } => {
            Err(anyhow!("unsupported {label}: {reason}"))
        }
    }
}

fn required_base_key(entry: &StoragePatchEntry, label: &str) -> Result<StorageKey> {
    match entry.outcome() {
        StoragePatchOutcome::NeedsBase { required, .. } => Ok(required.clone()),
        StoragePatchOutcome::Compiled(_) => Err(anyhow!(
            "{label} unexpectedly compiled without its active base Config row"
        )),
        StoragePatchOutcome::Unsupported { reason } => {
            Err(anyhow!("unsupported {label}: {reason}"))
        }
    }
}

fn classify_required_base(
    axes: &CompileAxes,
    body_id: &str,
    provenance: &Path,
    reason: &str,
    label: &str,
) -> Result<StorageKey> {
    let reason = bounded_patch_reason(reason);
    let reason = reason.as_str();
    let required = StorageKey::new(body_id)?;
    let dependency = compile_mssql_source(
        axes,
        body_id,
        &provenance.to_string_lossy(),
        SourcePayload::NeedsBase { required, reason },
    )?;
    required_base_key(&dependency, label)
}

/// A base-row reason within the storage patch bound: a blocker list can run
/// past it (БСП `ВыгрузкаЗагрузкаДанныхXML/Forms/Форма`: 6 674 bytes), and the
/// reason only explains why a base row is read, so the tail is cut rather than
/// failing the load.
fn bounded_patch_reason(reason: &str) -> String {
    const LIMIT: usize = ibcmd_core::storage::MAX_STORAGE_PATCH_REASON_BYTES;
    if reason.len() <= LIMIT {
        return reason.to_string();
    }
    let note = format!(" ... ({} bytes in all)", reason.len());
    let mut cut = LIMIT - note.len();
    while !reason.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}{note}", &reason[..cut])
}

fn classify_versions_dependency(
    axes: &CompileAxes,
    selected_config_rows: usize,
) -> Result<StorageKey> {
    let reason = versions_base_free_blocker_reason(selected_config_rows);
    let required = StorageKey::new("versions")?;
    let entry = compile_mssql_source(
        axes,
        "versions",
        "mssql:active-versions",
        SourcePayload::NeedsBase {
            required,
            reason: &reason,
        },
    )?;
    required_base_key(&entry, "versions")
}

fn fetch_classified_versions_blob(
    sql: &SqlExec,
    database: &str,
    axes: &CompileAxes,
    selected_config_rows: usize,
) -> Result<Vec<u8>> {
    let required = classify_versions_dependency(axes, selected_config_rows)?;
    fetch_config_blob(sql, database, required.as_str())
}

#[derive(Debug, Clone, Eq, PartialEq)]
struct NestedCommandModuleSource {
    command_id: String,
    command_name: String,
    body_path: PathBuf,
}

fn staged_metadata_object_report(
    object: PreparedMetadataObjectStage,
) -> StagedMetadataObjectReport {
    StagedMetadataObjectReport {
        object_id: object.object_id,
        kind: object.kind,
        xml: object.xml,
        properties: object.properties,
        metadata_plain_bytes: object.metadata_plain_bytes,
        metadata_blob: GeneratedBlobReport {
            bytes: object.metadata_blob.len(),
            sha256: object.metadata_blob_sha256,
        },
        body_rows: object
            .body_rows
            .into_iter()
            .map(|body| StagedMetadataBodyReport {
                body_id: body.body_id,
                path: body.path,
                blob: GeneratedBlobReport {
                    bytes: body.blob.len(),
                    sha256: body.blob_sha256,
                },
            })
            .collect(),
    }
}

pub fn compare_databases(args: &MssqlCompareArgs) -> Result<MssqlCompareReport> {
    let sql = SqlExec::from_options(SqlOptions::integrated(&args.server, args.sqlcmd.as_deref()))?;
    let left = load_table_shapes(&sql, &args.left)?;
    let right = load_table_shapes(&sql, &args.right)?;
    Ok(compare_shapes(&args.left, &args.right, &left, &right))
}

/// Capture only direct SQL state.  It deliberately does not call 1C tooling
/// and is intended to bracket one controlled dynamic-update experiment.
pub fn capture_activation_snapshot(
    args: &MssqlActivationSnapshotArgs,
) -> Result<MssqlActivationSnapshotReport> {
    if args.output.exists() {
        bail!(
            "activation snapshot already exists: {}",
            args.output.display()
        );
    }
    let sql = SqlExec::from_options(SqlOptions::integrated(&args.server, args.sqlcmd.as_deref()))?;
    let snapshot = MssqlActivationSnapshot {
        schema_version: 1,
        database: args.database.clone(),
        tables: ["Config", "ConfigSave", "Params"]
            .into_iter()
            .map(|table| storage_table_stats(&sql, &args.database, table))
            .collect::<Result<Vec<_>>>()?,
        config_rows: config_row_digests(&sql, &args.database, "Config")?,
        config_save_rows: config_row_digests(&sql, &args.database, "ConfigSave")?,
        params_rows: config_row_digests(&sql, &args.database, "Params")?,
    };
    let text = serde_json::to_string_pretty(&snapshot)?;
    fs::write(&args.output, text)
        .with_context(|| format!("failed to write {}", args.output.display()))?;
    Ok(MssqlActivationSnapshotReport {
        output: args.output.clone(),
        snapshot,
    })
}

pub fn diff_activation_snapshots(
    args: &MssqlActivationDiffArgs,
) -> Result<MssqlActivationDiffReport> {
    let before: MssqlActivationSnapshot = serde_json::from_slice(
        &fs::read(&args.before)
            .with_context(|| format!("failed to read {}", args.before.display()))?,
    )
    .with_context(|| format!("failed to parse {}", args.before.display()))?;
    let after: MssqlActivationSnapshot = serde_json::from_slice(
        &fs::read(&args.after)
            .with_context(|| format!("failed to read {}", args.after.display()))?,
    )
    .with_context(|| format!("failed to parse {}", args.after.display()))?;
    if before.schema_version != 1 || after.schema_version != 1 {
        bail!("unsupported activation snapshot schema version");
    }
    let table = |snapshot: &MssqlActivationSnapshot, name: &str| {
        snapshot
            .tables
            .iter()
            .find(|item| item.table_name == name)
            .cloned()
    };
    let tables = ["Config", "ConfigSave", "Params"]
        .into_iter()
        .map(|name| {
            let before =
                table(&before, name).ok_or_else(|| anyhow!("snapshot is missing table {name}"))?;
            let after =
                table(&after, name).ok_or_else(|| anyhow!("snapshot is missing table {name}"))?;
            let changed = before.row_count != after.row_count
                || before.binary_bytes != after.binary_bytes
                || before.row_checksum != after.row_checksum;
            Ok(MssqlActivationTableDiff {
                table_name: name.to_string(),
                before,
                after,
                changed,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(MssqlActivationDiffReport {
        before_database: before.database,
        after_database: after.database,
        tables,
        config_rows: diff_activation_rows(before.config_rows, after.config_rows),
        config_save_rows: diff_activation_rows(before.config_save_rows, after.config_save_rows),
        params_rows: diff_activation_rows(before.params_rows, after.params_rows),
    })
}

pub fn activate_staged_main(
    args: &MssqlActivateStagedMainArgs,
) -> Result<MssqlActivateStagedMainReport> {
    if crate::mssql_managed_worker::cli::selects_fresh(&args.managed_worker)? {
        return crate::mssql_managed_worker::cli::activate(args);
    }
    if args.managed_observe_thin_client {
        bail!("thin-client observation requires a fresh managed worker");
    }
    if args.live_compact_recovery && !args.live_checkpoint {
        bail!("--live-compact-recovery requires --live-checkpoint");
    }
    // The declared policy is checked before any external process starts, so an
    // unsupported build never reaches rac, sqlcmd, or the source tree.
    require_staged_main_capability(args, None, false)?;

    if args.interrupt_sessions && !matches!(args.mode, MssqlMainActivationModeArg::Live) {
        bail!("--interrupt-sessions is only valid for live activation");
    }
    // An argument check costs nothing; the verification costs two rac calls
    // and a SQL probe (#409 F-6).
    if !args.allow_non_lab {
        bail!("--allow-non-lab acknowledgement is required");
    }
    let profile_verification = crate::mssql_platform_profile::verify_mssql_native_profile(
        args.platform_profile,
        crate::mssql_platform_profile::MssqlNativeProfileVerificationOptions {
            sqlcmd: args.sqlcmd.as_deref(),
            rac: &args.rac,
            ras_endpoint: &args.ras_endpoint,
            server: &args.server,
            database: &args.database,
            cluster_id: args.cluster_id,
            infobase_id: args.infobase_id,
            infobase_user: args.infobase_user.as_deref(),
            infobase_pwd: args.infobase_pwd.as_deref(),
            sql_user: args.sql_user.as_deref(),
            sql_pwd: args.sql_pwd.as_deref(),
            sql_pwd_env: &args.sql_pwd_env,
            sqlcmd_trust_cert: args.sqlcmd_trust_cert,
        },
    )?;
    activate_staged_main_verified(args, profile_verification)
}

fn require_staged_main_capability(
    args: &MssqlActivateStagedMainArgs,
    managed: Option<&crate::mssql_managed_worker::NativeManagedWorker>,
    exact_configuration_module_online: bool,
) -> Result<()> {
    require_main_activation_transport(
        args.mode,
        args.sqlcmd.is_some() || args.bcp_executable.is_some(),
    )?;
    if args.retain_for_undo {
        if args.managed_observe_thin_client {
            bail!("guarded ONLINE undo cannot observe a WORKER handoff");
        }
        if managed.is_none()
            || args.mode != MssqlMainActivationModeArg::Online
            || args.platform_profile
                != crate::mssql_platform_profile::MssqlNativePlatformProfile::Platform8_3_27_2342
            || args.dry_run
            || args.live_checkpoint
            || args.live_compact_recovery
            || args.sqlcmd.is_some()
            || args.bcp_executable.is_some()
            || args.interrupt_sessions
            || args.tail_log_output.is_some()
        {
            bail!("guarded ONLINE undo requires the fresh managed 2342 owner and built-in SQL");
        }
        return Ok(());
    }
    if managed.is_some() {
        if args.mode != MssqlMainActivationModeArg::Worker
            || args.live_checkpoint
            || args.live_compact_recovery
            || args.sqlcmd.is_some()
            || args.bcp_executable.is_some()
            || args.interrupt_sessions
        {
            bail!("managed staged main activation requires worker mode and built-in SQL");
        }
        return args
            .platform_profile
            .require_managed_staged_main_worker_supported();
    }
    if exact_configuration_module_online && args.mode == MssqlMainActivationModeArg::Online {
        args.platform_profile
            .require_online_configuration_module_source_supported()
    } else if args.live_checkpoint {
        if !matches!(args.mode, MssqlMainActivationModeArg::Live) {
            bail!("--live-checkpoint requires --mode live");
        }
        args.platform_profile.require_live_checkpoint_supported()
    } else {
        args.platform_profile.require_main_write_supported()
    }
}

pub(crate) fn require_main_activation_transport(
    mode: MssqlMainActivationModeArg,
    external_tools: bool,
) -> Result<()> {
    if mode != MssqlMainActivationModeArg::Exclusive && external_tools {
        bail!(
            "main ONLINE, LIVE and WORKER activation require the built-in SQL client; omit --sqlcmd and --bcp-executable"
        );
    }
    Ok(())
}

/// [`activate_staged_main`] for a caller that has verified the platform
/// profile of this same target already (`apply_source_change`), so the two
/// rac calls and the SQL probe run once per command (#409 F-6).
pub(crate) fn activate_staged_main_verified(
    args: &MssqlActivateStagedMainArgs,
    profile_verification: crate::mssql_platform_profile::MssqlNativeProfileVerification,
) -> Result<MssqlActivateStagedMainReport> {
    activate_staged_main_verified_inner(args, profile_verification, None, None)
}

/// No user JSON/endpoint can call this path with a lifetime capability. Only
/// the product creator retains the original session and its exclusive journal.
pub(crate) fn activate_staged_main_managed(
    args: &MssqlActivateStagedMainArgs,
    session: &mut crate::mssql_managed_worker::NativeManagedWorker,
) -> Result<MssqlActivateStagedMainReport> {
    require_staged_main_capability(args, Some(session), false)?;
    session.require_activation_target(&args.managed_target())?;
    session.observe_thin_client_before_plan()?;
    let profile = session.verify_target_profile(
        args.platform_profile,
        crate::mssql_platform_profile::MssqlNativeProfileVerificationOptions {
            sqlcmd: args.sqlcmd.as_deref(),
            rac: &args.rac,
            ras_endpoint: &args.ras_endpoint,
            server: &args.server,
            database: &args.database,
            cluster_id: args.cluster_id,
            infobase_id: args.infobase_id,
            infobase_user: args.infobase_user.as_deref(),
            infobase_pwd: args.infobase_pwd.as_deref(),
            sql_user: args.sql_user.as_deref(),
            sql_pwd: args.sql_pwd.as_deref(),
            sql_pwd_env: &args.sql_pwd_env,
            sqlcmd_trust_cert: args.sqlcmd_trust_cert,
        },
    )?;
    activate_staged_main_verified_inner(args, profile, Some(session), None)
}

/// Only source apply supplies the same original dependency proof captured
/// before its export. No CLI/JSON caller supplies a precondition SQL string.
pub(crate) fn activate_staged_main_source_verified(
    args: &MssqlActivateStagedMainArgs,
    profile: crate::mssql_platform_profile::MssqlNativeProfileVerification,
    managed: Option<&mut crate::mssql_managed_worker::NativeManagedWorker>,
    original: &crate::mssql_config_apply::dynamic::SourceOwnerPreimages,
    exact_stage: Option<&ExactSourceStageReceipt>,
    original_sql: Option<&SqlExec>,
) -> Result<MssqlActivateStagedMainReport> {
    let exact = match (exact_stage, original_sql) {
        (Some(receipt), Some(sql)) => Some(ExactSourceStage { receipt, sql }),
        (None, None) => None,
        _ => bail!("an exact stage receipt requires the original SQL session"),
    };
    activate_staged_main_verified_inner(
        args,
        profile,
        managed,
        Some(SourceActivation { original, exact }),
    )
}

struct ExactSourceStage<'a> {
    receipt: &'a ExactSourceStageReceipt,
    sql: &'a SqlExec,
}

struct SourceActivation<'a> {
    original: &'a crate::mssql_config_apply::dynamic::SourceOwnerPreimages,
    exact: Option<ExactSourceStage<'a>>,
}

fn activate_staged_main_verified_inner(
    args: &MssqlActivateStagedMainArgs,
    profile_verification: crate::mssql_platform_profile::MssqlNativeProfileVerification,
    mut managed: Option<&mut crate::mssql_managed_worker::NativeManagedWorker>,
    source: Option<SourceActivation<'_>>,
) -> Result<MssqlActivateStagedMainReport> {
    let exact_stage = source.as_ref().and_then(|source| source.exact.as_ref());
    let exact_configuration_module_online = exact_stage.is_some();
    require_staged_main_capability(args, managed.as_deref(), exact_configuration_module_online)?;
    if exact_configuration_module_online
        && (!profile_verification.physical_database_binding_verified
            || profile_verification.verified_platform_profile != args.platform_profile.id()
            || Some(profile_verification.verified_cluster_id) != args.cluster_id
            || Some(profile_verification.verified_infobase_id) != args.infobase_id)
    {
        bail!("configuration module source publication requires a verified physical MSSQL binding");
    }
    let source_preimages = source.as_ref().map(|source| source.original);
    let managed_2342 = managed.is_some()
        && args.platform_profile
            == crate::mssql_platform_profile::MssqlNativePlatformProfile::Platform8_3_27_2342;
    if let Some(session) = managed.as_deref_mut().filter(|_| managed_2342) {
        if !profile_verification.physical_database_binding_verified
            || profile_verification.verified_platform_profile != args.platform_profile.id()
            || profile_verification.claimed_platform_profile != args.platform_profile.id()
            || Some(profile_verification.verified_cluster_id) != args.cluster_id
            || Some(profile_verification.verified_infobase_id) != args.infobase_id
        {
            bail!(
                "managed staged main activation requires verified physical SQL layout and exact owned target"
            );
        }
        session.require_activation_target(&args.managed_target())?;
    }
    if args.interrupt_sessions && !matches!(args.mode, MssqlMainActivationModeArg::Live) {
        bail!("--interrupt-sessions is only valid for live activation");
    }
    if !args.allow_non_lab {
        bail!("--allow-non-lab acknowledgement is required");
    }
    let password = resolve_sqlcmd_password(
        args.sql_user.as_deref(),
        args.sql_pwd.as_deref(),
        &args.sql_pwd_env,
    );
    let user = args.sql_user.as_deref();
    let sql = if let Some(exact) = exact_stage {
        exact.sql.clone()
    } else if args.retain_for_undo {
        guarded_online_undo_sql(
            &args.server,
            user,
            password.as_deref(),
            args.sqlcmd_trust_cert,
        )?
    } else {
        stage_sql_with_certificate_policy(
            args.sqlcmd.as_deref(),
            args.bcp_executable.as_deref(),
            &args.server,
            user,
            password.as_deref(),
            &args.sql_pwd_env,
            args.sqlcmd_trust_cert,
        )?
    };
    let live_sql_version = args
        .live_checkpoint
        .then(|| {
            crate::mssql_live_continue::preflight_backend(
                &sql,
                &args.database,
                args.platform_profile,
            )
        })
        .transpose()?;
    let inputs = read_activation_inputs(
        &crate::mssql_dump::StoredActivationRows,
        &sql,
        &args.database,
    )?;
    if exact_stage.is_some_and(|expected| expected.receipt.rows != inputs.staged) {
        bail!("configuration module ConfigSave changed after verified staging");
    }
    if inputs.staged.is_empty() {
        bail!("ConfigSave is empty; there is no staged main-configuration change");
    }
    let mode = match args.mode {
        MssqlMainActivationModeArg::Exclusive => MainActivationMode::Exclusive,
        MssqlMainActivationModeArg::Online => MainActivationMode::Online,
        MssqlMainActivationModeArg::Live => MainActivationMode::Live,
        MssqlMainActivationModeArg::Worker => MainActivationMode::Worker,
    };
    let mut preconditions = if mode == MainActivationMode::Exclusive {
        String::new()
    } else {
        crate::mssql_config_apply::dynamic::prove_staged_metadata(
            &sql,
            &args.database,
            args.platform_profile,
            &inputs,
        )?
    };
    let allowed_targets = allowed_activation_targets(&inputs.staged);
    let ActivationInputs {
        staged,
        active,
        config_marker,
        params_marker,
    } = inputs;
    // The exclusive mode is carried out by the own apply (`mssql_config_apply`), which folds the rows of the
    // online generations the way the native apply does (#408 step 2). It needs the built-in SQL client; with
    // `--sqlcmd` the script of this module carries the promotion out and refuses such a database (step 1), as
    // does the live mode.
    let executor =
        MainActivationExecutor::for_mode(mode, matches!(sql.backend(), SqlBackend::Client(_)));
    let plan = prepare_main_activation_for(
        executor,
        mode,
        staged,
        MainPublicationSnapshot {
            config_rows: active,
            config_dynamically_updated: config_marker,
            params_dynamically_updated: params_marker,
        },
        &allowed_targets,
        args.allow_non_lab,
    )
    .map_err(anyhow::Error::new)?
    .with_profile_verification(&profile_verification);
    if args.managed_observe_thin_client && plan.is_no_op() {
        bail!("managed thin-client observation requires a new generation and worker handoff");
    }
    if mode == MainActivationMode::Live
        && !plan.is_no_op()
        && !profile_verification.physical_database_binding_verified
    {
        crate::mssql_platform_profile::refuse_unbound_live_sessions(&sql, &args.database)?;
    }
    if let Some(session) = managed.as_deref_mut() {
        if !args.dry_run && !plan.is_no_op() {
            session.require_activation_target(&args.managed_target())?;
        }
    } else {
        crate::mssql_worker_switch::preflight_worker_execution(
            mode,
            args.dry_run,
            plan.is_no_op(),
        )?;
    }
    // The tool's own RAS verification made the cluster open idle SQL sessions on
    // this database; the session gate of an exclusive activation must not count
    // them (#409 F-3), and an infobase that has clients is refused before any
    // write, on the cluster's word.
    let plan = if mode == MainActivationMode::Exclusive && !plan.is_no_op() {
        plan.with_own_ras_processes(
            crate::mssql_platform_profile::own_ras_processes_for_verified_exclusive(
                &args.rac,
                &args.ras_endpoint,
                &profile_verification,
            )?,
        )
    } else {
        plan
    };
    if plan.is_carried_out_by_config_apply() {
        return activate_by_config_apply(args, &sql, &plan, profile_verification, source_preimages);
    }
    if let Some(original) = source_preimages {
        original.require_current(&sql, &args.database)?;
        preconditions.push_str(&original.precondition_sql(&args.database)?);
    }
    let plan = plan.with_precondition_sql(preconditions);
    let (plan, online_undo) = if args.retain_for_undo {
        let session = managed
            .as_deref_mut()
            .context("missing guarded ONLINE owner")?;
        let (plan, undo) = session.prepare_online_undo(&sql, plan)?;
        (plan, Some(undo))
    } else {
        (plan, None)
    };
    if matches!(args.mode, MssqlMainActivationModeArg::Live)
        && args
            .tail_log_output
            .as_ref()
            .is_some_and(|path| !path.is_absolute())
    {
        bail!("--tail-log-output must be an absolute SQL Server-local path");
    }
    let tail_log_output = args
        .tail_log_output
        .as_ref()
        .map(|path| {
            path.to_str()
                .ok_or_else(|| anyhow!("--tail-log-output is not valid Unicode"))
        })
        .transpose()?;
    // The gate of the live switch (#409 F-9, F-10) asked here as well, so that a refusal names the sessions and the reason; the
    // script has the same gate at its head, and that one is the last word (also on the `--sqlcmd` route, which cannot ask). The
    // probe backup is left to the script's own gate.
    let live_gate = match (
        matches!(args.mode, MssqlMainActivationModeArg::Live),
        plan.is_no_op(),
        tail_log_output,
    ) {
        (true, false, Some(tail)) => crate::mssql_live_gate::preflight_live(
            &sql,
            &args.database,
            tail,
            args.interrupt_sessions,
            false,
        )?,
        _ => None,
    };
    let renderer = if args.live_checkpoint {
        crate::mssql_main_activation::render_main_activation_checkpoint
    } else {
        render_main_activation_sql_with
    };
    let mut rendered = renderer(
        &args.database,
        &plan,
        tail_log_output,
        args.interrupt_sessions,
    )
    .map_err(anyhow::Error::new)?;
    if exact_configuration_module_online {
        // The text artifact cannot reproduce the original connection or the
        // typed parameters and commit receipt owned by the public command.
        rendered.sql.insert_str(0, "-- Inspection only. The CLI owns the original SQL session and the commit receipt.\nTHROW 57254, 'Inspection-only source publication artifact', 1;\n");
    }
    crate::mssql_main_activation::protect_live_script(
        &args.database,
        args.live_checkpoint,
        &mut rendered,
    );
    if managed_2342 {
        rendered.sql =
            crate::mssql_live_continue::guard_pending_live(&args.database, &rendered.sql);
    }
    let worker_options = if matches!(args.mode, MssqlMainActivationModeArg::Worker)
        && !plan.is_no_op()
        && managed.is_none()
    {
        Some(crate::mssql_worker_switch::WorkerSwitchOptions {
            rac: args.rac.clone(),
            ras_endpoint: args.ras_endpoint.clone(),
            cluster_id: profile_verification.verified_cluster_id,
            infobase_id: profile_verification.verified_infobase_id,
            timeout: Duration::from_secs(10),
        })
    } else {
        None
    };

    let artifact_root = std::env::temp_dir().join("ibcmd-rs");
    fs::create_dir_all(&artifact_root)
        .with_context(|| format!("failed to create {}", artifact_root.display()))?;
    let token = &rendered.report.recovery_token[..16];
    let script = args.script_output.clone().unwrap_or_else(|| {
        let purpose = if exact_configuration_module_online {
            "inspect_activation"
        } else {
            "activate"
        };
        artifact_root.join(format!(
            "{purpose}_{}_{}.sql",
            safe_file_stem(&args.database),
            token
        ))
    });
    let recovery = args.recovery_output.clone().unwrap_or_else(|| {
        artifact_root.join(format!(
            "recovery_{}_{}.json",
            safe_file_stem(&args.database),
            token
        ))
    });
    crate::mssql_recovery_artifact::write(
        &recovery,
        &args.database,
        mode,
        &rendered.recovery,
        &rendered.report.recovery_token,
    )?;

    let live_artifact_path = recovery.with_extension("live.json");
    let live_artifact = if let Some(sql_engine_version) =
        live_sql_version.filter(|_| !plan.is_no_op())
    {
        let SqlBackend::Client(client) = sql.backend() else {
            bail!("live phase splitting requires the built-in SQL client; --sqlcmd is refused");
        };
        let identity = crate::mssql_live_continue::identity(client, &args.database)?;
        let artifact = crate::mssql_live_continue::LiveArtifact {
            format: 1,
            sql_engine_version,
            verified_platform_profile: profile_verification.verified_platform_profile.clone(),
            storage_schema_sha256: profile_verification.storage_schema_sha256.clone(),
            operation: uuid::Uuid::from_slice(
                &sha2::Sha256::digest(rendered.report.recovery_token.as_bytes())[..16],
            )?
            .to_string(),
            identity,
            tail: tail_log_output.unwrap().to_owned(),
            recovery_token: rendered.report.recovery_token.clone(),
            cluster_id: profile_verification.verified_cluster_id.to_string(),
            infobase_id: profile_verification.verified_infobase_id.to_string(),
            recovery: rendered.recovery.clone(),
        };
        artifact.validate()?;
        if args.live_compact_recovery {
            crate::mssql_live_artifact::write(&live_artifact_path, &artifact)?;
        } else {
            let artifact_bytes = crate::mssql_live_continue::serialize_artifact(&artifact)?;
            write_new_or_identical(&live_artifact_path, &artifact_bytes)?;
        }
        let resource = format!(
            "ibcmd-rs:live:{}",
            uuid::Uuid::parse_str(&artifact.identity.database_guid)?
        );
        rendered.sql = format!(
            "USE [master]; IF CONVERT(nvarchar(128),SERVERPROPERTY('ProductVersion'))<>N'{}' THROW 57261,'live continuation SQL Server version changed',1; DECLARE @LivePhaseLock int; EXEC @LivePhaseLock=sys.sp_getapplock @Resource=N'{resource}',@LockMode='Exclusive',@LockOwner='Session',@LockTimeout=0; IF @LivePhaseLock<0 THROW 57260,'live switch is already running',1; BEGIN TRY\n{}\nUSE [master]; EXEC sys.sp_releaseapplock @Resource=N'{resource}',@LockOwner='Session'; END TRY BEGIN CATCH USE [master]; EXEC sys.sp_releaseapplock @Resource=N'{resource}',@LockOwner='Session'; THROW; END CATCH;",
            artifact.sql_engine_version, rendered.sql
        );
        let pending = crate::mssql_live_continue::pending_operation_query(&args.database);
        let fork_guard = crate::mssql_live_continue::checkpoint_fork_guard(&args.database);
        let guarded = format!(
            "IF NOT EXISTS(SELECT 1 FROM sys.databases d JOIN sys.database_recovery_status r ON r.database_id=d.database_id WHERE d.name=N'{}' AND d.state_desc=N'ONLINE' AND d.user_access_desc=N'MULTI_USER' AND r.database_guid='{}' AND r.family_guid='{}' AND r.recovery_fork_guid='{}') THROW 57262,'live phase 1 database identity changed',1; IF EXISTS({pending}) THROW 57269,'an earlier live cycle 1 is unfinished; continue it before another activation',1; {fork_guard}",
            args.database.replace('\'', "''"),
            artifact.identity.database_guid,
            artifact.identity.family_guid,
            artifact.identity.recovery_fork
        );
        rendered.sql = rendered
            .sql
            .replacen("BEGIN TRY\n", &format!("BEGIN TRY\n{guarded}\n"), 1);
        // The retained script is the one actually run, including the operation lock.

        Some(artifact)
    } else {
        None
    };
    write_new_or_identical(&script, rendered.sql.as_bytes())?;
    let mut live_continuation = None;
    let mut worker_switch = None;
    let mut managed_worker = None;
    let mut guarded_online_undo = None;
    let mut publication_sql_session_id = None;
    if !args.dry_run {
        let worker_plan = worker_options
            .as_ref()
            .map(crate::mssql_worker_switch::prepare_dedicated_worker)
            .transpose()?;
        let mut publish = || {
            if let Some(exact) = exact_stage {
                let client = sql.client().context("missing original SQL client")?;
                let receipt = crate::mssql_main_activation::publish_retained_online(
                    client,
                    &args.database,
                    &plan,
                    &exact.receipt.rows,
                    exact.receipt.session_id,
                    &mut || Ok(ibcmd_cancel::check()?),
                )?;
                publication_sql_session_id = Some(receipt.session_id);
                Ok(())
            } else {
                run_sql_file(&sql, &script)
            }
        };
        if let Some(undo) = online_undo {
            let session = managed
                .as_deref_mut()
                .context("missing guarded ONLINE owner")?;
            guarded_online_undo = Some(session.publish_and_resolve_online(
                &sql,
                undo,
                publish,
                crate::mssql_managed_worker::cli::choose_online_undo,
            )?);
        } else if let Some(session) = managed.as_deref_mut().filter(|_| !plan.is_no_op()) {
            // SQL stage was already physically captured by the activation plan.
            // This dispatch journals publication uncertainty and preserves a
            // confirmed COMMIT even when worker handoff cannot be proved.
            let outcome = session.publish_and_handoff(|| Ok(()), publish)?;
            // Inspect the actual typed state before serialization. A confirmed
            // COMMIT without replacement proof must never set executed=true.
            crate::mssql_managed_worker::cli::require_completed(&outcome)?;
            managed_worker = Some(serde_json::to_value(outcome)?);
        } else {
            publish().with_context(|| if live_artifact.is_some() { format!("promotion/cycle 1 may have committed; retained recovery {} and live continuation {} must be inspected before retry",recovery.display(),live_artifact_path.display()) } else {format!("activation outcome must be inspected using retained recovery {} before retry",recovery.display())})?;
        }
        if let Some(artifact) = &live_artifact {
            let SqlBackend::Client(client) = sql.backend() else {
                unreachable!()
            };
            live_continuation = Some(
                match crate::mssql_live_continue::finish_verified(
                    client,
                    artifact,
                    &live_artifact_path,
                    &args.rac,
                    &args.ras_endpoint,
                    args.infobase_user.as_deref(),
                    args.infobase_pwd.as_deref(),
                    args.interrupt_sessions,
                    &profile_verification,
                ) {
                    Ok(report) => report,
                    Err(error) => {
                        crate::mssql_live_continue::unresolved(&live_artifact_path, &error)
                    }
                },
            );
        }
        if let (Some(options), Some(plan)) = (worker_options.as_ref(), worker_plan.as_ref()) {
            worker_switch = Some(crate::mssql_worker_switch::switch_dedicated_worker(
                options, plan,
            )?);
        }
    }

    let activation_no_op = rendered.report.no_op;
    Ok(MssqlActivateStagedMainReport {
        database: args.database.clone(),
        claimed_platform_profile: profile_verification.claimed_platform_profile,
        verified_platform_profile: profile_verification.verified_platform_profile,
        storage_schema_sha256: profile_verification.storage_schema_sha256,
        identity_source: profile_verification.identity_source,
        physical_database_binding_verified: profile_verification.physical_database_binding_verified,
        dry_run: args.dry_run,
        executed: !args.dry_run,
        activation: rendered.report,
        publication_sql_session_id,
        script,
        recovery,
        tail_log_output: if matches!(args.mode, MssqlMainActivationModeArg::Live)
            && !activation_no_op
        {
            args.tail_log_output.clone()
        } else {
            None
        },
        live_recovery_command: if matches!(args.mode, MssqlMainActivationModeArg::Live)
            && !activation_no_op
        {
            Some(format!(
                "RESTORE DATABASE [{}] WITH RECOVERY;",
                args.database.replace(']', "]]"),
            ))
        } else {
            None
        },
        live_continuation,
        worker_switch,
        managed_worker,
        guarded_online_undo,
        config_apply: None,
        live_gate,
    })
}

pub(crate) fn activate_staged_main_managed_verified(
    args: &MssqlActivateStagedMainArgs,
    profile: crate::mssql_platform_profile::MssqlNativeProfileVerification,
    session: &mut crate::mssql_managed_worker::NativeManagedWorker,
) -> Result<MssqlActivateStagedMainReport> {
    session.require_activation_target(&args.managed_target())?;
    activate_staged_main_verified_inner(args, profile, Some(session), None)
}

/// The exclusive promotion of the staged ConfigSave, carried out by the own apply (#408 step 2, F-4 of #344).
///
/// The transaction of [`render_main_activation_sql`] replaces the staged rows and deletes the two markers, which
/// leaves the `_dynupdate_` rows of earlier online generations behind; the own apply folds them into the ordinary
/// rows as the native one does, and does what the native apply does besides (`_MessageNo`, the registration for
/// the exchange-plan nodes, `MobileVersions.dat`, its own recovery artifact). What this module keeps: the
/// verification of the platform profile and of the cluster, the plan (the refusal of a stage of another shape, the
/// generations, the recovery snapshot of the rows of the staged objects) and the report's shape.
fn activate_by_config_apply(
    args: &MssqlActivateStagedMainArgs,
    sql: &SqlExec,
    plan: &MainActivationPlan,
    profile_verification: crate::mssql_platform_profile::MssqlNativeProfileVerification,
    source_preimages: Option<&crate::mssql_config_apply::dynamic::SourceOwnerPreimages>,
) -> Result<MssqlActivateStagedMainReport> {
    let report = plan.dry_run_report();
    let artifact_root = std::env::temp_dir().join("ibcmd-rs");
    fs::create_dir_all(&artifact_root)
        .with_context(|| format!("failed to create {}", artifact_root.display()))?;
    let token = &report.recovery_token[..16];
    let script = args.script_output.clone().unwrap_or_else(|| {
        artifact_root.join(format!(
            "activate_{}_{}.sql",
            safe_file_stem(&args.database),
            token
        ))
    });
    let recovery = args.recovery_output.clone().unwrap_or_else(|| {
        artifact_root.join(format!(
            "recovery_{}_{}.json",
            safe_file_stem(&args.database),
            token
        ))
    });
    // The snapshot of the rows the stage replaces, as before: written ahead of the run, so it is there when the
    // run stops half way (the apply's own artifact, under `config_apply.recovery_dir`, is written by the apply).
    crate::mssql_recovery_artifact::write(
        &recovery,
        &args.database,
        plan.mode(),
        plan.recovery(),
        &report.recovery_token,
    )?;

    let mut options = config_apply_options(
        &args.database,
        args.platform_profile,
        args.dry_run,
        &script,
        plan.own_ras_processes(),
    );
    options.source_preimages = source_preimages.cloned();
    let applied = crate::mssql_config_apply::apply_staged_configuration(sql, &options)?;
    Ok(MssqlActivateStagedMainReport {
        database: args.database.clone(),
        claimed_platform_profile: profile_verification.claimed_platform_profile,
        verified_platform_profile: profile_verification.verified_platform_profile,
        storage_schema_sha256: profile_verification.storage_schema_sha256,
        identity_source: profile_verification.identity_source,
        physical_database_binding_verified: profile_verification.physical_database_binding_verified,
        dry_run: args.dry_run,
        executed: applied.executed,
        activation: report,
        publication_sql_session_id: None,
        script,
        recovery,
        tail_log_output: None,
        live_recovery_command: None,
        live_continuation: None,
        worker_switch: None,
        managed_worker: None,
        guarded_online_undo: None,
        config_apply: Some(applied),
        live_gate: None,
    })
}

/// The options of the own apply for an exclusive promotion of the old commands: the default gate (the apply check,
/// which reads an aliased object's descriptor the way the platform does), no restructuring, the exclusivity proved by
/// the sessions SQL Server shows -- less the idle sessions of the tool's own RAS verification (#409 F-3) -- and the
/// script written where the command's `--script-output` names it.
fn config_apply_options(
    database: &str,
    profile: crate::mssql_platform_profile::MssqlNativePlatformProfile,
    dry_run: bool,
    script: &Path,
    own_ras_processes: &[crate::mssql_platform_profile::OwnRasProcess],
) -> crate::mssql_config_apply::ConfigApplyOptions {
    let mut options = crate::mssql_config_apply::ConfigApplyOptions::new(
        database,
        profile,
        crate::restructure::extensions::read_adoptions,
        &crate::mssql_dump::StoredActivationRows,
    );
    options.dry_run = dry_run;
    options.exclusivity = crate::mssql_config_apply::Exclusivity::SqlSessions;
    options.script_output = Some(script.to_path_buf());
    options.own_ras_processes = own_ras_processes.to_vec();
    options
}

#[cfg(test)]
mod config_apply_options_tests {
    use super::config_apply_options;
    use crate::mssql_config_apply::{BackupPolicy, Exclusivity, GateChoice};
    use crate::mssql_platform_profile::{MssqlNativePlatformProfile, OwnRasProcess};
    use std::path::Path;

    #[test]
    fn the_old_exclusive_commands_hand_the_own_apply_its_default_gate_and_their_own_ras_sessions() {
        let own = [OwnRasProcess {
            host: "wks".to_owned(),
            pid: 4711,
        }];
        let options = config_apply_options(
            "ibcmd_rs_04_apply_x",
            MssqlNativePlatformProfile::Platform8_3_27_2214,
            false,
            Path::new("activate.sql"),
            &own,
        );
        assert_eq!(options.database, "ibcmd_rs_04_apply_x");
        assert_eq!(
            options.platform_profile,
            MssqlNativePlatformProfile::Platform8_3_27_2214
        );
        assert!(!options.dry_run && !options.rehearse);
        assert_eq!(options.exclusivity, Exclusivity::SqlSessions);
        assert_eq!(
            options.script_output.as_deref(),
            Some(Path::new("activate.sql"))
        );
        assert_eq!(options.own_ras_processes, own);
        // the default gate, no restructuring, no backup asked for
        assert_eq!(options.gate, GateChoice::ApplyCheck);
        assert!(options.allow_restructure.is_none());
        assert!(matches!(options.backup, BackupPolicy::None));
        // a dry run is a dry run of the apply
        let dry = config_apply_options(
            "db",
            MssqlNativePlatformProfile::Platform8_5_1_1150,
            true,
            Path::new("a.sql"),
            &[],
        );
        assert!(dry.dry_run);
        assert!(dry.own_ras_processes.is_empty());
    }
}

fn safe_file_stem(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

/// Writes an artifact that must not change once written: identical bytes
/// already there are accepted, different ones refused. The bytes go to a
/// temporary file first, are flushed, and only then appear under `path`
/// (a hard link, which fails rather than replace a file written meanwhile),
/// so a crash never leaves a truncated artifact that every repeat would
/// refuse (#409 F-8).
fn write_new_or_identical(path: &Path, bytes: &[u8]) -> Result<()> {
    crate::mssql_artifact::write_new_or_identical(path, bytes)
        .with_context(|| format!("failed to publish artifact {}", path.display()))
}

pub fn write_activation_diff(report: &MssqlActivationDiffReport, output: &Path) -> Result<()> {
    if output.exists() {
        bail!("activation diff already exists: {}", output.display());
    }
    fs::write(output, serde_json::to_string_pretty(report)?)
        .with_context(|| format!("failed to write {}", output.display()))
}

fn require_non_lab_confirmation(allowed: bool, action: &str) -> Result<()> {
    if allowed {
        Ok(())
    } else {
        Err(anyhow!(
            "{action} is gated for non-lab runs; pass --allow-non-lab to continue"
        ))
    }
}

pub fn write_compare_report(report: &MssqlCompareReport, output: &Path) -> Result<()> {
    let json = serde_json::to_string_pretty(report)?;
    fs::write(output, json).with_context(|| format!("failed to write {}", output.display()))
}

pub fn audit_source_parity(
    args: &MssqlAuditSourceParityArgs,
) -> Result<MssqlSourceParityAuditReport> {
    audit_source_parity_with_sql(args, None)
}

/// Source apply supplies the same explicit connection policy as its preflights.
pub(crate) fn audit_source_parity_with_sql(
    args: &MssqlAuditSourceParityArgs,
    sql_override: Option<SqlExec>,
) -> Result<MssqlSourceParityAuditReport> {
    audit_source_parity_with_source(args, sql_override, None)
}

pub(crate) fn audit_source_parity_with_source(
    args: &MssqlAuditSourceParityArgs,
    sql_override: Option<SqlExec>,
    original: Option<&MetadataSourceContext>,
) -> Result<MssqlSourceParityAuditReport> {
    let manifest = scan_sources_with_prefixes(&args.source_root, &args.path_prefix)?;
    let source_coverage = audit_source_load_coverage_from_manifest(&manifest)?;
    let metadata_xmls = filter_source_paths_by_prefix(
        source_metadata_xmls(&manifest, &args.source_root),
        &args.source_root,
        &args.path_prefix,
    );
    let common_module_xmls = filter_source_paths_by_prefix(
        source_common_module_xmls(&manifest, &args.source_root),
        &args.source_root,
        &args.path_prefix,
    );
    if metadata_xmls.is_empty() && common_module_xmls.is_empty() {
        return Err(anyhow!(
            "no supported root XML objects or common modules found under {}",
            args.source_root.display()
        ));
    }
    if let Some(source_version) = args.source_version {
        validate_selected_source_versions(&metadata_xmls, source_version)?;
        validate_selected_source_versions(&common_module_xmls, source_version)?;
    }
    let bootstrap_readiness =
        source_bootstrap_readiness_report(&args.source_root, &metadata_xmls, &common_module_xmls)?;
    let sql = match sql_override {
        Some(sql) => sql,
        None => {
            SqlExec::from_options(SqlOptions::integrated(&args.server, args.sqlcmd.as_deref()))?
        }
    };

    install_always_used_constants_source(&sql, &args.database, Some(&args.source_root));
    let source = original
        .cloned()
        .unwrap_or_else(|| MetadataSourceContext::new(args.source_root.clone()));
    let metadata_results = parallel::install(|| {
        metadata_xmls
            .par_iter()
            .map(|xml| {
                prepare_metadata_object_stage(&sql, &args.database, xml.clone(), Some(&source))
                    .map_err(|error| {
                        source_parity_prepare_failure(
                            "metadata_object",
                            source_relative_path(&args.source_root, xml),
                            error,
                        )
                    })
            })
            .collect::<Vec<_>>()
    })?;
    let common_module_results = parallel::install(|| {
        common_module_xmls
            .par_iter()
            .map(|xml| {
                prepare_common_module_object_stage_with_source(
                    &sql,
                    &args.database,
                    xml.clone(),
                    None,
                    Some(&source),
                )
                .map_err(|error| {
                    source_parity_prepare_failure(
                        "common_module",
                        source_relative_path(&args.source_root, xml),
                        error,
                    )
                })
            })
            .collect::<Vec<_>>()
    })?;

    let mut metadata_objects = Vec::new();
    let mut common_modules = Vec::new();
    let mut prepare_failures = Vec::new();
    for result in metadata_results {
        match result {
            Ok(object) => metadata_objects.push(object),
            Err(error) => prepare_failures.push(error),
        }
    }
    for result in common_module_results {
        match result {
            Ok(module) => common_modules.push(module),
            Err(error) => prepare_failures.push(error),
        }
    }
    prepare_failures.sort_by(|left, right| {
        left.kind
            .cmp(&right.kind)
            .then_with(|| left.path.cmp(&right.path))
    });
    let prepare_failure_summary = source_parity_failure_summary(&prepare_failures);

    ensure_unique_source_stage_ids(&metadata_objects, &common_modules)?;
    let changes = source_stage_change_ids(&metadata_objects, &common_modules);
    let versions_blob = fetch_classified_versions_blob(
        &sql,
        &args.database,
        &legacy_non_xml_compile_axes(),
        changes.len(),
    )?;
    let (
        versions_blob_report,
        versions_blob_for_digest,
        version_replacements,
        version_patch_category,
        version_patch_error,
    ) = match patch_versions_blob_bytes_allowing_additions(&versions_blob, &changes, true) {
        Ok(patched_versions) => (
            GeneratedBlobReport {
                bytes: patched_versions.blob.len(),
                sha256: patched_versions.output_sha256,
            },
            patched_versions.blob,
            patched_versions.replacements,
            None,
            None,
        ),
        Err(error) => (
            GeneratedBlobReport {
                bytes: versions_blob.len(),
                sha256: hex_sha256(&versions_blob),
            },
            versions_blob.clone(),
            Vec::new(),
            Some(classify_version_patch_error(&error.to_string())),
            Some(error.to_string()),
        ),
    };

    let batch_size = args.batch_size.unwrap_or(500).max(1);
    let batches =
        build_source_stage_batches(metadata_objects.clone(), common_modules.clone(), batch_size);
    let batch_reports = source_stage_batch_reports(&batches);
    let mut expected_config_file_names =
        source_stage_change_ids(&metadata_objects, &common_modules);
    expected_config_file_names.push("versions".to_string());
    let config_blobs =
        fetch_config_blobs_for_files(&sql, &args.database, &expected_config_file_names)?;
    let config_digest_parity = source_config_digest_parity_report(
        &metadata_objects,
        &common_modules,
        Some((
            "versions".to_string(),
            versions_blob_report.sha256.clone(),
            versions_blob_for_digest,
        )),
        &config_blobs,
        &args.source_root,
    );
    let prepared_metadata_body_rows = metadata_objects
        .iter()
        .map(|object| object.body_rows.len())
        .sum::<usize>();
    let prepared_total_config_rows = metadata_objects.len()
        + prepared_metadata_body_rows
        + common_modules
            .iter()
            .map(PreparedCommonModuleObjectStage::row_count)
            .sum::<usize>();

    Ok(MssqlSourceParityAuditReport {
        database: args.database.clone(),
        source_root: source_coverage.root.clone(),
        source_version: args
            .source_version
            .map(|version| version.as_str().to_string()),
        path_prefixes: args.path_prefix.clone(),
        source_coverage,
        bootstrap_readiness,
        selected_metadata_xml_files: metadata_xmls.len(),
        selected_common_module_xml_files: common_module_xmls.len(),
        prepared_metadata_objects: metadata_objects.len(),
        prepared_common_modules: common_modules.len(),
        prepared_metadata_body_rows,
        prepared_total_config_rows,
        prepare_failures,
        prepare_failure_summary,
        versions_blob: Some(versions_blob_report),
        version_patch_category,
        version_patch_error,
        version_replacements,
        config_digest_parity,
        batches: batch_reports,
    })
}

fn source_parity_prepare_failure(
    kind: &str,
    path: String,
    error: anyhow::Error,
) -> MssqlSourceParityPrepareFailure {
    let top_message = error.to_string();
    let message = format_source_parity_error_chain(&error);
    let (category, config_file_name) = classify_source_parity_error(&top_message);
    MssqlSourceParityPrepareFailure {
        kind: kind.to_string(),
        path,
        category,
        config_file_name,
        message,
    }
}

fn format_source_parity_error_chain(error: &anyhow::Error) -> String {
    error
        .chain()
        .map(|cause| cause.to_string())
        .collect::<Vec<_>>()
        .join(": ")
}

fn source_parity_failure_summary(
    failures: &[MssqlSourceParityPrepareFailure],
) -> Vec<MssqlSourceParityFailureSummary> {
    let mut counts = BTreeMap::<String, usize>::new();
    for failure in failures {
        *counts.entry(failure.category.clone()).or_default() += 1;
    }
    counts
        .into_iter()
        .map(|(category, count)| MssqlSourceParityFailureSummary { category, count })
        .collect()
}

fn source_bootstrap_readiness_report(
    source_root: &Path,
    metadata_xmls: &[PathBuf],
    common_module_xmls: &[PathBuf],
) -> Result<MssqlSourceBootstrapReadinessReport> {
    let mut rows = Vec::new();
    let mut objects = Vec::new();
    let source_context = MetadataSourceContext::new(source_root.to_path_buf());

    for xml_path in metadata_xmls {
        let xml = fs::read(xml_path)
            .with_context(|| format!("failed to read XML {}", xml_path.display()))?;
        let properties = parse_simple_metadata_xml_properties(&xml)
            .with_context(|| format!("failed to parse metadata XML {}", xml_path.display()))?;
        let object_path = source_relative_path(source_root, xml_path);
        let object_start = rows.len();

        let metadata_reason = metadata_xml_base_free_blocker_reason(&xml)
            .with_context(|| format!("failed to audit metadata XML {}", xml_path.display()))?;
        rows.push(bootstrap_row_report(
            "metadata_object",
            &properties.kind,
            &object_path,
            object_path.as_str(),
            properties.uuid.clone(),
            "metadata_xml",
            BootstrapGeneration::RequiresBaseBlob,
            true,
            &metadata_reason,
        ));
        rows.extend(metadata_body_bootstrap_rows(
            source_root,
            &source_context,
            xml_path,
            &xml,
            &properties,
            &object_path,
        )?);

        objects.push(bootstrap_object_report(
            properties.kind,
            object_path,
            &rows[object_start..],
        ));
    }

    for xml_path in common_module_xmls {
        let xml = fs::read(xml_path)
            .with_context(|| format!("failed to read common module XML {}", xml_path.display()))?;
        let properties = parse_common_module_properties(&xml)
            .with_context(|| format!("failed to parse common module XML {}", xml_path.display()))?;
        let object_path = source_relative_path(source_root, xml_path);
        let object_start = rows.len();

        let metadata_reason =
            common_module_metadata_base_free_blocker_reason(&xml).with_context(|| {
                format!(
                    "failed to audit common module metadata XML {}",
                    xml_path.display()
                )
            })?;
        rows.push(bootstrap_row_report(
            "common_module",
            "CommonModule",
            &object_path,
            object_path.as_str(),
            properties.uuid.clone(),
            "common_module_metadata",
            BootstrapGeneration::RequiresBaseBlob,
            true,
            &metadata_reason,
        ));
        if let Some(body_path) = source_module_body_path(infer_common_module_text_path(xml_path)) {
            rows.push(bootstrap_row_report(
                "common_module",
                "CommonModule",
                &object_path,
                source_relative_path(source_root, &body_path),
                format!("{}.0", properties.uuid),
                "common_module_body",
                BootstrapGeneration::CanGenerateWithoutBaseBlob,
                false,
                module_body_base_free_reason(),
            ));
        }

        objects.push(bootstrap_object_report(
            "CommonModule".to_string(),
            object_path,
            &rows[object_start..],
        ));
    }

    rows.push(bootstrap_row_report(
        "source_set",
        "Versions",
        "",
        "",
        "versions".to_string(),
        "versions",
        BootstrapGeneration::RequiresBaseBlob,
        true,
        &versions_base_free_blocker_reason(rows.len()),
    ));

    rows.sort_by(|left, right| {
        left.object_path
            .cmp(&right.object_path)
            .then_with(|| left.row_kind.cmp(&right.row_kind))
            .then_with(|| left.config_file_name.cmp(&right.config_file_name))
    });
    objects.sort_by(|left, right| {
        left.path
            .cmp(&right.path)
            .then_with(|| left.kind.cmp(&right.kind))
    });

    let rows_requiring_base_blob = rows
        .iter()
        .filter(|row| row.generation == BootstrapGeneration::RequiresBaseBlob.as_str())
        .count();
    let rows_generatable_without_base_blob = rows
        .iter()
        .filter(|row| row.generation == BootstrapGeneration::CanGenerateWithoutBaseBlob.as_str())
        .count();
    let current_staging_rows_fetching_base_blob = rows
        .iter()
        .filter(|row| row.current_staging_fetches_base_blob)
        .count();
    let objects_requiring_base_blob = objects
        .iter()
        .filter(|object| object.rows_requiring_base_blob > 0)
        .count();
    let objects_fully_generatable_without_base_blob = objects
        .iter()
        .filter(|object| object.rows_requiring_base_blob == 0)
        .count();
    let generation_summary = source_bootstrap_generation_summary(&rows);

    Ok(MssqlSourceBootstrapReadinessReport {
        selected_objects: metadata_xmls.len() + common_module_xmls.len(),
        config_rows: rows.len(),
        rows_requiring_base_blob,
        rows_generatable_without_base_blob,
        current_staging_rows_fetching_base_blob,
        objects_requiring_base_blob,
        objects_fully_generatable_without_base_blob,
        generation_summary,
        objects,
        rows,
    })
}

fn metadata_body_bootstrap_rows(
    source_root: &Path,
    source_context: &MetadataSourceContext,
    xml_path: &Path,
    xml: &[u8],
    properties: &SimpleMetadataXmlProperties,
    object_path: &str,
) -> Result<Vec<MssqlSourceBootstrapRowReport>> {
    let mut rows = Vec::new();
    match properties.kind.as_str() {
        "Style" => rows.extend(optional_body_bootstrap_row(
            source_root,
            properties,
            object_path,
            infer_style_body_path(xml_path),
            "0",
            "style_body",
            BootstrapGeneration::CanGenerateWithoutBaseBlob,
            false,
            "Style body packer builds a new body from Style.xml and source-root StyleItem references without reading the active Config row",
        )),
        "ScheduledJob" => rows.extend(optional_body_bootstrap_row(
            source_root,
            properties,
            object_path,
            infer_scheduled_job_schedule_path(xml_path),
            "0",
            "schedule_body",
            BootstrapGeneration::CanGenerateWithoutBaseBlob,
            false,
            "schedule packer builds the schedule body directly from Schedule.xml without reading the active Config row",
        )),
        "XDTOPackage" => rows.extend(optional_body_bootstrap_row(
            source_root,
            properties,
            object_path,
            infer_xdto_package_body_path(xml_path),
            "0",
            "raw_deflated_body",
            BootstrapGeneration::CanGenerateWithoutBaseBlob,
            false,
            "raw deflated body packer builds the Config blob directly from source bytes without reading the active Config row",
        )),
        "Interface" => rows.extend(optional_body_bootstrap_row(
            source_root,
            properties,
            object_path,
            infer_interface_body_path(xml_path),
            "0",
            "raw_deflated_body",
            BootstrapGeneration::CanGenerateWithoutBaseBlob,
            false,
            "Interface Ext/Interface.bin body is stored as raw deflated bytes directly from source without reading the active Config row",
        )),
        "WSReference" => rows.extend(optional_body_bootstrap_row(
            source_root,
            properties,
            object_path,
            infer_ws_reference_definition_path(xml_path),
            "0",
            "ws_reference_definition_body",
            BootstrapGeneration::CanGenerateWithoutBaseBlob,
            false,
            "WSReference definition body is stored as a raw deflated body generated from source bytes without reading the active Config row",
        )),
        "CommonTemplate" | "Template" => rows.extend(template_bootstrap_rows(
            source_root,
            source_context,
            xml_path,
            xml,
            properties,
            object_path,
        )?),
        "CommonPicture" => rows.extend(optional_body_bootstrap_row(
            source_root,
            properties,
            object_path,
            infer_common_picture_body_path(xml_path),
            "0",
            "picture_body",
            BootstrapGeneration::CanGenerateWithoutBaseBlob,
            false,
            "picture packer creates a new ExtPicture wrapper from Picture.xml and referenced bytes without reading the active Config row",
        )),
        "Configuration" => rows.extend(configuration_asset_bootstrap_rows(
            source_root,
            xml_path,
            properties,
            object_path,
        )),
        "BusinessProcess" => {
            let body_path = infer_business_process_flowchart_body_path(xml_path);
            if body_path.exists() {
                let reason = business_process_flowchart_base_free_blocker_reason(&body_path)
                    .with_context(|| {
                        format!(
                            "failed to audit BusinessProcess Flowchart base-free blockers for {}",
                            body_path.display()
                        )
                    })?;
                rows.push(bootstrap_row_report(
                    "metadata_object",
                    &properties.kind,
                    object_path,
                    source_relative_path(source_root, &body_path),
                    format!("{}.7", properties.uuid),
                    "flowchart_body",
                    BootstrapGeneration::RequiresBaseBlob,
                    true,
                    &reason,
                ));
            }
        }
        "Catalog" | "ChartOfCharacteristicTypes" => {
            let body_path = infer_predefined_data_body_path(xml_path);
            if body_path.exists() {
                let reason = predefined_data_base_free_blocker_reason(&body_path).with_context(|| {
                    format!(
                        "failed to audit PredefinedData base-free blockers for {}",
                        body_path.display()
                    )
                })?;
                rows.push(bootstrap_row_report(
                    "metadata_object",
                    &properties.kind,
                    object_path,
                    source_relative_path(source_root, &body_path),
                    format!(
                        "{}.{}",
                        properties.uuid,
                        predefined_data_body_suffix(&properties.kind).unwrap_or("")
                    ),
                    "predefined_data_body",
                    BootstrapGeneration::RequiresBaseBlob,
                    true,
                    &reason,
                ));
            }
        }
        "ExchangePlan" => rows.extend(optional_body_bootstrap_row(
            source_root,
            properties,
            object_path,
            infer_exchange_plan_content_body_path(xml_path),
            "1",
            "exchange_plan_content_body",
            BootstrapGeneration::CanGenerateWithoutBaseBlob,
            false,
            "Content.xml packer generates the content body after resolving metadata references from the source tree without reading the active Config row",
        )),
        "Form" | "CommonForm" => {
            let form_path = infer_form_body_path(xml_path);
            let module_path = infer_form_module_body_path(xml_path);
            if form_path.exists() || module_path.exists() {
                let source_path = if form_path.exists() {
                    &form_path
                } else {
                    &module_path
                };
                // A form the readiness model cannot read is a blocker of that
                // form, not a reason to abandon the whole report.
                let blockers = form_body_base_free_blockers_for_paths(&form_path, &module_path, xml)
                    .unwrap_or_else(|error| {
                        vec![format!(
                            "Form body base-free blockers could not be audited: {error:#}"
                        )]
                    });
                let (generation, current_staging_fetches_base_blob, reason) =
                    if blockers.is_empty() {
                        (
                            BootstrapGeneration::CanGenerateWithoutBaseBlob,
                            false,
                            "Form.xml and optional Module.bsl compile through the profile-selected marker-50 body codec without reading an active Config row".to_string(),
                        )
                    } else {
                        (
                            BootstrapGeneration::RequiresBaseBlob,
                            true,
                            format!(
                                "Form body requires active base blob: {}",
                                blockers.join("; ")
                            ),
                        )
                    };
                rows.push(bootstrap_row_report(
                    "metadata_object",
                    &properties.kind,
                    object_path,
                    source_relative_path(source_root, source_path),
                    format!("{}.0", properties.uuid),
                    "form_body",
                    generation,
                    current_staging_fetches_base_blob,
                    &reason,
                ));
            }
        }
        "Role" => {
            let body_path = infer_role_rights_body_path(xml_path);
            if body_path.exists() {
                let xml = fs::read(&body_path).with_context(|| {
                    format!("failed to read Role rights XML {}", body_path.display())
                })?;
                let blockers =
                    role_rights_base_free_blockers(&xml, Some(source_context)).with_context(|| {
                        format!(
                            "failed to audit Role rights base-free blockers for {}",
                            body_path.display()
                        )
                    })?;
                let (generation, current_staging_fetches_base_blob, reason) =
                    if blockers.is_empty() {
                        (
                            BootstrapGeneration::CanGenerateWithoutBaseBlob,
                            false,
                            "the role rights writer compiles Rights.xml into the rights row from the source tree without reading the active Config row".to_string(),
                        )
                    } else {
                        (
                            BootstrapGeneration::RequiresBaseBlob,
                            true,
                            format!(
                                "Role Rights.xml requires active base blob: {}",
                                blockers.join("; ")
                            ),
                        )
                    };
                rows.push(bootstrap_row_report(
                    "metadata_object",
                    &properties.kind,
                    object_path,
                    source_relative_path(source_root, &body_path),
                    format!("{}.0", properties.uuid),
                    "role_rights_body",
                    generation,
                    current_staging_fetches_base_blob,
                    &reason,
                ));
            }
        }
        _ => {}
    }

    let help_suffix = SourceAssetRegistry
        .help_suffix(&properties.kind)
        .expect("source-asset registry defines the help suffix policy")
        .trim_start_matches('.');
    rows.extend(optional_body_bootstrap_row(
        source_root,
        properties,
        object_path,
        infer_object_help_body_path(xml_path, &properties.kind),
        help_suffix,
        "help_body",
        BootstrapGeneration::CanGenerateWithoutBaseBlob,
        false,
        "Help packer builds the help blob from Help.xml, pages and files using the deterministic body id without reading active Config rows",
    ));

    for (suffix, _) in object_module_body_suffixes(&properties.kind) {
        let body_path = infer_object_module_body_path(xml_path, &properties.kind, suffix);
        rows.extend(optional_module_body_bootstrap_row(
            source_root,
            properties,
            object_path,
            body_path,
            suffix,
            "module_body",
        ));
    }

    for source in nested_command_module_sources(xml_path, xml, properties)? {
        rows.push(bootstrap_row_report(
            "metadata_object",
            &properties.kind,
            object_path,
            source_relative_path(source_root, &source.body_path),
            format!("{}.2", source.command_id),
            "nested_command_module_body",
            BootstrapGeneration::CanGenerateWithoutBaseBlob,
            false,
            module_body_base_free_reason(),
        ));
    }

    // The configuration's own command interface is one of its asset rows,
    // reported by `configuration_asset_bootstrap_rows`.
    if let Some(suffix) = command_interface_body_suffix(&properties.kind)
        && properties.kind != "Configuration"
    {
        rows.extend(command_interface_bootstrap_row(
            source_root,
            properties,
            object_path,
            infer_command_interface_body_path(xml_path, &properties.kind),
            suffix,
            "command_interface_body",
        ));
    }

    if let Some(suffix) = additional_indexes_body_suffix(&properties.kind) {
        rows.extend(optional_body_bootstrap_row(
            source_root,
            properties,
            object_path,
            infer_additional_indexes_body_path(xml_path),
            suffix,
            "additional_indexes_body",
            BootstrapGeneration::CanGenerateWithoutBaseBlob,
            false,
            "AdditionalIndexes.xml is stored as a raw deflated body and can be generated from source bytes without reading the active Config row",
        ));
    } else {
        let body_path = infer_additional_indexes_body_path(xml_path);
        if body_path.exists() {
            rows.push(bootstrap_row_report(
                "metadata_object",
                &properties.kind,
                object_path,
                source_relative_path(source_root, &body_path),
                format!("{}.<unknown>", properties.uuid),
                "additional_indexes_body_unmapped",
                BootstrapGeneration::RequiresBaseBlob,
                false,
                &additional_indexes_body_base_free_blocker_reason(&properties.kind),
            ));
        }
    }

    Ok(rows)
}

fn module_body_base_free_reason() -> &'static str {
    "module body packer builds a V8 container from source BSL, or validates and deflates an exported module .bin V8 container, without reading the active Config row"
}

fn metadata_module_body_base_free_reason(kind: &str) -> &'static str {
    if kind == "Configuration" {
        "configuration application module packer builds V8 containers from root Ext/*.bsl source modules without reading active Config rows"
    } else {
        module_body_base_free_reason()
    }
}

/// Compiles one `DataCompositionSchema` template body from its source XML --
/// the one entry both the loader and the bootstrap audit go through.
///
/// With the source tree known, configuration types are stored by `TypeId` and
/// configuration style items by uuid, as the platform writes them; without it
/// both stay spelled by name, which reads back the same. Either way the codec
/// accepts a body only once the exporter's reader gives the source back.
pub(crate) fn compile_dcs_template_body(
    bytes: &[u8],
    source: Option<&MetadataSourceContext>,
) -> std::result::Result<Vec<u8>, crate::compiler::bodies::template::TemplateCodecError> {
    match source {
        Some(source) => {
            struct Resolver<'a>(&'a MetadataSourceContext);

            impl ibcmd_xml::DcsStorageTypeResolver for Resolver<'_> {
                fn generated_type_id(&self, name: &str) -> Option<String> {
                    self.0.dcs_generated_type_id(name)
                }

                fn allow_unresolved_type(&self) -> bool {
                    !self.0.requires_resolved_names()
                }

                fn allow_literal_style(&self, name: &str) -> bool {
                    !self.0.requires_resolved_names()
                        || ibcmd_1c_vocab::style_item::by_name(name).is_some()
                }
            }
            let resolver = Resolver(source);
            // Only the new readable picture spelling needs the full picture
            // index; leave other template compilation independent of that scan.
            let readable_ns = b"http://v8.1c.ru/8.3/xcf/readable";
            let picture_refs = bytes
                .windows(readable_ns.len())
                .any(|window| window == readable_ns)
                .then(|| source.moxel_object_refs())
                .transpose()
                .map_err(|error| {
                    crate::compiler::bodies::template::TemplateCodecError::InvalidSource(format!(
                        "failed to read configuration picture context: {error:#}"
                    ))
                })?;
            let empty_spelling =
                if ibcmd_platform_spec::platform::export_writes_readable_empty_dcs_picture() {
                    ibcmd_schema::dcs_picture_values::EmptyPictureSpelling::Readable
                } else {
                    ibcmd_schema::dcs_picture_values::EmptyPictureSpelling::Stored
                };
            compile_evidenced_template_with_source_policy(
                TemplateKind::DataCompositionSchema,
                TemplateSource::Bytes(bytes),
                source.dcs_style_items(),
                &resolver,
                picture_refs.as_ref(),
                ibcmd_compiler::compiler::bodies::dcs::DcsSourcePolicy {
                    empty_picture: empty_spelling,
                    script: source.configuration_script_variant().unwrap_or(
                        ibcmd_schema::metadata_record_upgrades::ConfigurationScriptVariant::Russian,
                    ),
                },
            )
        }
        None => compile_evidenced_template(
            TemplateKind::DataCompositionSchema,
            TemplateSource::Bytes(bytes),
        ),
    }
}

// The 8.5 samples establish declaration-only storage for base-free compilation.
// Patching an existing target still uses the measured 2.20 rule. Any companion
// file needs a codec, including files with unknown names.
fn is_bodyless_active_document(
    xml_path: &Path,
    xml: &[u8],
    template_type: &str,
    source: Option<&MetadataSourceContext>,
    without_base: bool,
) -> Result<bool> {
    if template_type != "ActiveDocument" {
        return Ok(false);
    }
    match source_xml_version_from_bytes(xml)?.as_deref() {
        Some("2.20") => {}
        Some("2.21" | "2.22") if without_base => {}
        _ => return Ok(false),
    }
    if let Some(tree) = source.and_then(MetadataSourceContext::original_source) {
        let relative = xml_path.strip_prefix(tree.canonical_root())?;
        let companions = relative.with_extension("");
        let mut found = false;
        for (path, _) in tree.original_digests().context("missing template census")? {
            let path = Path::new(path);
            if path.starts_with(&companions) {
                return Ok(false);
            }
            found |= path == relative;
        }
        return Ok(found);
    }
    Ok(fs::symlink_metadata(xml_path.with_extension(""))
        .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound))
}

fn template_bootstrap_rows(
    source_root: &Path,
    source_context: &MetadataSourceContext,
    xml_path: &Path,
    xml: &[u8],
    properties: &SimpleMetadataXmlProperties,
    object_path: &str,
) -> Result<Vec<MssqlSourceBootstrapRowReport>> {
    let Some(template_type) = parse_template_type_from_xml(xml)? else {
        return Ok(Vec::new());
    };
    if is_bodyless_active_document(xml_path, xml, &template_type, Some(source_context), true)? {
        return Ok(Vec::new());
    }
    let mut rows = Vec::new();
    let kind = match TemplateKind::parse(&template_type) {
        Ok(kind) => kind,
        Err(error) => {
            rows.push(bootstrap_row_report(
                "metadata_object",
                &properties.kind,
                object_path,
                source_relative_path(source_root, xml_path),
                format!("{}.0", properties.uuid),
                "template_unsupported_body",
                BootstrapGeneration::RequiresBaseBlob,
                false,
                &format!("standalone bootstrap is blocked: {error}"),
            ));
            return Ok(rows);
        }
    };
    match kind {
        TemplateKind::DataCompositionAppearanceTemplate
        | TemplateKind::DataCompositionSchema
        | TemplateKind::GeographicalSchema
        | TemplateKind::GraphicalSchema
        | TemplateKind::TextDocument => {
            if let Some(body_path) = infer_raw_deflated_template_body_path(xml_path, kind.as_str()) {
                if body_path.exists() && kind == TemplateKind::DataCompositionSchema {
                    let source = fs::read(&body_path).with_context(|| {
                        format!("failed to read DCS Template body {}", body_path.display())
                    })?;
                    // Configuration types and custom style items are stored
                    // by id; the source tree carries both facts (each
                    // object's `InternalInfo` and `StyleItems/<Name>.xml`),
                    // and resolving them is this adapter's job, not the XML
                    // codec's.
                    if let Err(error) = compile_dcs_template_file(&body_path, &source, Some(source_context)) {
                        rows.push(bootstrap_row_report(
                            "metadata_object",
                            &properties.kind,
                            object_path,
                            source_relative_path(source_root, &body_path),
                            format!("{}.0", properties.uuid),
                            "template_dcs_body",
                            BootstrapGeneration::RequiresBaseBlob,
                            false,
                            &format!("DCS bootstrap is blocked: {error}"),
                        ));
                        return Ok(rows);
                    }
                }
                rows.extend(optional_body_bootstrap_row(
                    source_root,
                    properties,
                    object_path,
                    body_path,
                    "0",
                    if kind == TemplateKind::DataCompositionSchema {
                        "template_dcs_body"
                    } else {
                        "template_raw_body"
                    },
                    BootstrapGeneration::CanGenerateWithoutBaseBlob,
                    false,
                    "profile-selected Template codec builds the native body directly from source bytes without reading the active Config row",
                ));
            }
        }
        TemplateKind::HtmlDocument => rows.extend(optional_body_bootstrap_row(
            source_root,
            properties,
            object_path,
            infer_html_template_body_path(xml_path),
            "0",
            "template_html_body",
            BootstrapGeneration::CanGenerateWithoutBaseBlob,
            false,
            "HTML Template codec preserves its ordered page/file container without reading an active base blob",
        )),
        TemplateKind::SpreadsheetDocument => rows.extend(optional_body_bootstrap_row(
            source_root,
            properties,
            object_path,
            infer_spreadsheet_template_body_path(xml_path),
            "0",
            "template_spreadsheet_body",
            BootstrapGeneration::CanGenerateWithoutBaseBlob,
            false,
            "profile-selected MXL codec builds the MOXCEL blob from Template.xml without reading the active Config row",
        )),
        TemplateKind::AddIn | TemplateKind::BinaryData => rows.extend(optional_body_bootstrap_row(
            source_root,
            properties,
            object_path,
            infer_binary_template_body_path(xml_path),
            "0",
            "template_binary_body",
            BootstrapGeneration::CanGenerateWithoutBaseBlob,
            false,
            "binary Template codec preserves exact bytes in the evidenced marker-1 base64 container without reading the active Config row",
        )),
    }
    Ok(rows)
}

fn command_interface_bootstrap_row(
    source_root: &Path,
    properties: &SimpleMetadataXmlProperties,
    object_path: &str,
    body_path: PathBuf,
    suffix: &str,
    row_kind: &str,
) -> Vec<MssqlSourceBootstrapRowReport> {
    if !body_path.exists() {
        return Vec::new();
    }
    let source = MetadataSourceContext::new(source_root.to_path_buf());
    let (generation, current_staging_fetches_base_blob, reason) = fs::read(&body_path)
        .ok()
        .and_then(|xml| {
            if command_interface_xml_can_pack_without_base(&xml).ok()? {
                Some((
                    BootstrapGeneration::CanGenerateWithoutBaseBlob,
                    false,
                    "CommandInterface.xml contains raw command references and can be packed without reading the active Config row".to_string(),
                ))
            } else if interface_asset_plaintext(
                InterfaceAssetSource::CommandInterface,
                &xml,
                Some(&source),
            )
            .is_ok()
            {
                Some((
                    BootstrapGeneration::CanGenerateWithoutBaseBlob,
                    false,
                    "CommandInterface.xml compiles base-free: every section is encoded and every name resolves against the source tree without reading the active Config row".to_string(),
                ))
            } else {
                let blockers = command_interface_base_free_blockers(&xml).ok()?;
                Some((
                    BootstrapGeneration::RequiresBaseBlob,
                    true,
                    format!(
                        "CommandInterface.xml requires active base blob: {}",
                        blockers.join("; ")
                    ),
                ))
            }
        })
        .unwrap_or_else(|| {
            (
                BootstrapGeneration::RequiresBaseBlob,
                true,
                "CommandInterface.xml with readable command references preserves command references and validates command count against the base blob".to_string(),
            )
        });

    vec![bootstrap_row_report(
        "metadata_object",
        &properties.kind,
        object_path,
        source_relative_path(source_root, &body_path),
        format!("{}.{}", properties.uuid, suffix),
        row_kind,
        generation,
        current_staging_fetches_base_blob,
        &reason,
    )]
}

fn form_body_base_free_blockers_for_paths(
    form_path: &Path,
    module_path: &Path,
    descriptor: &[u8],
) -> Result<Vec<String>> {
    let form_xml = if form_path.exists() {
        fs::read(form_path)
            .with_context(|| format!("failed to read Form XML {}", form_path.display()))?
    } else {
        Vec::new()
    };
    let form_xml = ibcmd_form_writer::form::load_8_5_1::form_with_descriptor_version(
        &form_xml,
        source_xml_version_from_bytes(descriptor)?.as_deref(),
    )?;
    let has_module_text = module_path.exists();
    let form_item_asset_files =
        count_form_item_asset_files(&form_path.with_extension("").join("Items"))?;
    form_body_base_free_blockers(&form_xml, has_module_text, form_item_asset_files)
}

fn count_form_item_asset_files(path: &Path) -> Result<usize> {
    if !path.is_dir() {
        return Ok(0);
    }
    let mut count = 0usize;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in
            fs::read_dir(&dir).with_context(|| format!("failed to read {}", dir.display()))?
        {
            let entry =
                entry.with_context(|| format!("failed to read entry in {}", dir.display()))?;
            let file_type = entry
                .file_type()
                .with_context(|| format!("failed to stat {}", entry.path().display()))?;
            if file_type.is_dir() {
                stack.push(entry.path());
            } else if file_type.is_file() {
                count += 1;
            }
        }
    }
    Ok(count)
}

fn metadata_xml_base_free_blocker_reason(xml: &[u8]) -> Result<String> {
    let blockers = metadata_xml_base_free_blockers(xml)?;
    Ok(format!(
        "metadata XML requires active base blob: {}",
        blockers.join("; ")
    ))
}

fn common_module_metadata_base_free_blocker_reason(xml: &[u8]) -> Result<String> {
    let blockers = common_module_metadata_base_free_blockers(xml)?;
    Ok(format!(
        "CommonModule metadata XML requires active base blob: {}",
        blockers.join("; ")
    ))
}

fn role_rights_base_free_blocker_reason(
    body_path: &Path,
    source: Option<&MetadataSourceContext>,
) -> Result<String> {
    let xml = fs::read(body_path)
        .with_context(|| format!("failed to read Role rights XML {}", body_path.display()))?;
    let blockers = role_rights_base_free_blockers(&xml, source)?;
    Ok(format!(
        "Role Rights.xml requires active base blob: {}",
        blockers.join("; ")
    ))
}

fn predefined_data_base_free_blocker_reason(body_path: &Path) -> Result<String> {
    let xml = fs::read(body_path)
        .with_context(|| format!("failed to read PredefinedData XML {}", body_path.display()))?;
    let blockers = predefined_data_base_free_blockers(&xml)?;
    Ok(format!(
        "Predefined.xml requires active base blob: {}",
        blockers.join("; ")
    ))
}

fn business_process_flowchart_base_free_blocker_reason(body_path: &Path) -> Result<String> {
    let xml = fs::read(body_path).with_context(|| {
        format!(
            "failed to read BusinessProcess Flowchart XML {}",
            body_path.display()
        )
    })?;
    let blockers = business_process_flowchart_base_free_blockers(&xml)?;
    Ok(format!(
        "BusinessProcess Flowchart.xml requires active base blob: {}",
        blockers.join("; ")
    ))
}

fn versions_base_free_blocker_reason(selected_config_rows: usize) -> String {
    format!(
        "versions row requires active base blob: {}",
        versions_base_free_blockers(selected_config_rows).join("; ")
    )
}

fn additional_indexes_body_base_free_blocker_reason(kind: &str) -> String {
    format!(
        "AdditionalIndexes.xml for {kind} requires a confirmed Config.FileName suffix before staging; source contains the raw-deflated body bytes, but not the native row suffix, and current staging skips unsupported AdditionalIndexes kinds rather than guessing or reading active Config blobs"
    )
}

fn configuration_asset_bootstrap_rows(
    source_root: &Path,
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
    object_path: &str,
) -> Vec<MssqlSourceBootstrapRowReport> {
    // The rows live under the configuration's module group, as the loader
    // stages them.
    let owner = configuration_asset_owner_uuid(xml_path).map(|uuid| SimpleMetadataXmlProperties {
        uuid,
        ..properties.clone()
    });
    let properties = owner.as_ref().unwrap_or(properties);
    let mut rows = Vec::new();
    rows.extend(optional_body_bootstrap_row(
        source_root,
        properties,
        object_path,
        infer_configuration_ext_body_path(xml_path, "Splash.xml"),
        "2",
        "configuration_picture_body",
        BootstrapGeneration::CanGenerateWithoutBaseBlob,
        false,
        "configuration picture body creates a new ExtPicture wrapper from source bytes without reading the active Config row",
    ));
    rows.extend(optional_body_bootstrap_row(
        source_root,
        properties,
        object_path,
        infer_configuration_ext_body_path(xml_path, "ParentConfigurations.bin"),
        "4",
        "configuration_binary_body",
        BootstrapGeneration::CanGenerateWithoutBaseBlob,
        false,
        "ParentConfigurations.bin is exported as inflated raw-deflated source bytes and staging re-deflates it without reading the active Config row",
    ));
    let source = MetadataSourceContext::new(source_root.to_path_buf());
    rows.extend(interface_asset_bootstrap_row(
        source_root,
        properties,
        object_path,
        infer_configuration_ext_body_path(xml_path, "HomePageWorkArea.xml"),
        "8",
        "configuration_home_page_work_area_body",
        InterfaceAssetSource::HomePageWorkArea,
        &source,
    ));
    rows.extend(optional_body_bootstrap_row(
        source_root,
        properties,
        object_path,
        infer_configuration_ext_body_path(xml_path, "MobileClientSignature.bin"),
        "10",
        "configuration_raw_body",
        BootstrapGeneration::CanGenerateWithoutBaseBlob,
        false,
        "configuration raw asset is stored as a raw deflated body generated from source bytes without reading the active Config row",
    ));
    rows.extend(command_interface_bootstrap_row(
        source_root,
        properties,
        object_path,
        infer_configuration_ext_body_path(xml_path, "CommandInterface.xml"),
        "a",
        "configuration_command_interface_body",
    ));
    rows.extend(command_interface_bootstrap_row(
        source_root,
        properties,
        object_path,
        infer_configuration_ext_body_path(xml_path, "MainSectionCommandInterface.xml"),
        "9",
        "configuration_command_interface_body",
    ));
    rows.extend(interface_asset_bootstrap_row(
        source_root,
        properties,
        object_path,
        infer_configuration_ext_body_path(xml_path, "ClientApplicationInterface.xml"),
        "b",
        "configuration_client_application_interface_body",
        InterfaceAssetSource::ClientApplicationInterface,
        &source,
    ));
    rows.extend(optional_body_bootstrap_row(
        source_root,
        properties,
        object_path,
        infer_configuration_ext_body_path(xml_path, "MainSectionPicture.xml"),
        "c",
        "configuration_picture_body",
        BootstrapGeneration::CanGenerateWithoutBaseBlob,
        false,
        "configuration picture body creates a new ExtPicture wrapper from source bytes without reading the active Config row",
    ));
    rows.extend(interface_asset_bootstrap_row(
        source_root,
        properties,
        object_path,
        infer_configuration_ext_body_path(xml_path, "StandaloneConfigurationContent.bin"),
        "f",
        "configuration_standalone_content_body",
        InterfaceAssetSource::StandaloneContent,
        &source,
    ));
    rows
}

/// A configuration interface asset the base-free writer compiles. One it
/// refuses has no base to patch either, so the load refuses it too.
fn interface_asset_bootstrap_row(
    source_root: &Path,
    properties: &SimpleMetadataXmlProperties,
    object_path: &str,
    body_path: PathBuf,
    suffix: &str,
    row_kind: &str,
    kind: InterfaceAssetSource,
    source: &MetadataSourceContext,
) -> Option<MssqlSourceBootstrapRowReport> {
    if !body_path.exists() {
        return None;
    }
    let file = body_path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    let refusal = fs::read(&body_path)
        .map_err(anyhow::Error::from)
        .and_then(|xml| interface_asset_plaintext(kind, &xml, Some(source)))
        .err();
    let (generation, reason) = match refusal {
        None => (
            BootstrapGeneration::CanGenerateWithoutBaseBlob,
            format!(
                "{file} compiles base-free to the stored brace text, names resolved against the source tree, without reading the active Config row"
            ),
        ),
        Some(error) => (
            BootstrapGeneration::RequiresBaseBlob,
            format!("{file} is refused by the base-free writer and has no base patch: {error:#}"),
        ),
    };
    Some(bootstrap_row_report(
        "metadata_object",
        &properties.kind,
        object_path,
        source_relative_path(source_root, &body_path),
        format!("{}.{}", properties.uuid, suffix),
        row_kind,
        generation,
        false,
        &reason,
    ))
}

fn optional_body_bootstrap_row(
    source_root: &Path,
    properties: &SimpleMetadataXmlProperties,
    object_path: &str,
    body_path: PathBuf,
    suffix: &str,
    row_kind: &str,
    generation: BootstrapGeneration,
    current_staging_fetches_base_blob: bool,
    reason: &str,
) -> Option<MssqlSourceBootstrapRowReport> {
    body_path.exists().then(|| {
        bootstrap_row_report(
            "metadata_object",
            &properties.kind,
            object_path,
            source_relative_path(source_root, &body_path),
            format!("{}.{}", properties.uuid, suffix),
            row_kind,
            generation,
            current_staging_fetches_base_blob,
            reason,
        )
    })
}

fn optional_module_body_bootstrap_row(
    source_root: &Path,
    properties: &SimpleMetadataXmlProperties,
    object_path: &str,
    bsl_path: PathBuf,
    suffix: &str,
    row_kind: &str,
) -> Option<MssqlSourceBootstrapRowReport> {
    source_module_body_path(bsl_path).map(|body_path| {
        bootstrap_row_report(
            "metadata_object",
            &properties.kind,
            object_path,
            source_relative_path(source_root, &body_path),
            format!("{}.{}", properties.uuid, suffix),
            row_kind,
            BootstrapGeneration::CanGenerateWithoutBaseBlob,
            false,
            metadata_module_body_base_free_reason(&properties.kind),
        )
    })
}

fn source_module_body_path(bsl_path: PathBuf) -> Option<PathBuf> {
    if source_listing::exists(&bsl_path) {
        return Some(bsl_path);
    }
    let bin_path = module_binary_body_path(&bsl_path);
    source_listing::exists(&bin_path).then_some(bin_path)
}

fn module_binary_body_path(bsl_path: &Path) -> PathBuf {
    bsl_path.with_extension("bin")
}

fn bootstrap_row_report(
    owner_kind: &str,
    object_kind: &str,
    object_path: &str,
    source_path: impl Into<String>,
    config_file_name: String,
    row_kind: &str,
    generation: BootstrapGeneration,
    current_staging_fetches_base_blob: bool,
    reason: &str,
) -> MssqlSourceBootstrapRowReport {
    MssqlSourceBootstrapRowReport {
        owner_kind: owner_kind.to_string(),
        object_kind: object_kind.to_string(),
        object_path: object_path.to_string(),
        source_path: source_path.into(),
        config_file_name,
        row_kind: row_kind.to_string(),
        generation: generation.as_str().to_string(),
        current_staging_fetches_base_blob,
        reason: reason.to_string(),
    }
}

fn bootstrap_object_report(
    kind: String,
    path: String,
    rows: &[MssqlSourceBootstrapRowReport],
) -> MssqlSourceBootstrapObjectReport {
    let rows_requiring_base_blob = rows
        .iter()
        .filter(|row| row.generation == BootstrapGeneration::RequiresBaseBlob.as_str())
        .count();
    let rows_generatable_without_base_blob = rows
        .iter()
        .filter(|row| row.generation == BootstrapGeneration::CanGenerateWithoutBaseBlob.as_str())
        .count();
    let current_staging_rows_fetching_base_blob = rows
        .iter()
        .filter(|row| row.current_staging_fetches_base_blob)
        .count();
    MssqlSourceBootstrapObjectReport {
        kind,
        path,
        config_rows: rows.len(),
        rows_requiring_base_blob,
        rows_generatable_without_base_blob,
        current_staging_rows_fetching_base_blob,
    }
}

fn source_bootstrap_generation_summary(
    rows: &[MssqlSourceBootstrapRowReport],
) -> Vec<MssqlSourceBootstrapGenerationSummary> {
    let mut counts = BTreeMap::<(String, String), usize>::new();
    for row in rows {
        *counts
            .entry((row.generation.clone(), row.row_kind.clone()))
            .or_default() += 1;
    }
    counts
        .into_iter()
        .map(
            |((generation, row_kind), count)| MssqlSourceBootstrapGenerationSummary {
                generation,
                row_kind,
                count,
            },
        )
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BootstrapGeneration {
    RequiresBaseBlob,
    CanGenerateWithoutBaseBlob,
}

impl BootstrapGeneration {
    fn as_str(self) -> &'static str {
        match self {
            BootstrapGeneration::RequiresBaseBlob => "requires_base_blob",
            BootstrapGeneration::CanGenerateWithoutBaseBlob => "can_generate_without_base_blob",
        }
    }
}

fn classify_source_parity_error(message: &str) -> (String, Option<String>) {
    if let Some(file_name) = message.strip_prefix("Config row not found: ") {
        return (
            "missing_config_row".to_string(),
            Some(file_name.trim().to_string()),
        );
    }
    if message.starts_with("sqlcmd failed:")
        || message.starts_with(crate::sql::mssql::REQUEST_FAILED)
        || message.starts_with("failed to connect to SQL Server")
    {
        return ("sql_error".to_string(), None);
    }
    if message.contains("does not contain JSON array")
        || message.contains("failed to parse Config blob JSON")
    {
        return ("sql_protocol_error".to_string(), None);
    }
    if message.starts_with("failed to read") || message.contains(": failed to read") {
        return ("source_io_error".to_string(), None);
    }
    if message.starts_with("failed to parse") || message.contains(": failed to parse") {
        return ("source_parse_error".to_string(), None);
    }
    if message.starts_with("unsupported ") || message.contains(": unsupported ") {
        return ("unsupported_source".to_string(), None);
    }
    if message.starts_with("failed to pack") || message.contains(": failed to pack") {
        return ("pack_error".to_string(), None);
    }
    if message.starts_with("XML metadata uuid ") {
        return ("metadata_uuid_mismatch".to_string(), None);
    }
    ("other".to_string(), None)
}

fn classify_version_patch_error(message: &str) -> String {
    if message.starts_with("versions entry not found:") {
        "unsupported_versions_shape".to_string()
    } else if message.starts_with("failed to parse") || message.contains(": failed to parse") {
        "versions_parse_error".to_string()
    } else {
        "versions_patch_error".to_string()
    }
}

pub fn clone_database(args: &MssqlCloneArgs) -> Result<MssqlCloneReport> {
    require_non_lab_confirmation(args.allow_non_lab, "database clone")?;
    let sql = SqlExec::from_options(SqlOptions::integrated(&args.server, args.sqlcmd.as_deref()))?;
    let backup = args.backup.clone().unwrap_or_else(|| {
        PathBuf::from(format!(
            r"C:\temp\ibcmd-rs\{}_to_{}.bak",
            args.source, args.target
        ))
    });
    if let Some(parent) = backup.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }

    if database_exists(&sql, &args.target)? {
        if !args.overwrite {
            return Err(anyhow!(
                "target database {} already exists; pass --overwrite to replace it",
                args.target
            ));
        }
        drop_database(&sql, &args.target, args.allow_non_lab)?;
    }

    let files = load_database_files(&sql, &args.source)?;
    let data_file = files
        .iter()
        .find(|file| file.type_desc.eq_ignore_ascii_case("ROWS"))
        .ok_or_else(|| anyhow!("source database has no ROWS file"))?;
    let log_file = files
        .iter()
        .find(|file| file.type_desc.eq_ignore_ascii_case("LOG"))
        .ok_or_else(|| anyhow!("source database has no LOG file"))?;

    let data_target = sibling_path(&data_file.physical_name, &format!("{}.mdf", args.target))?;
    let log_target = sibling_path(&log_file.physical_name, &format!("{}_log.ldf", args.target))?;

    let statement = format!(
        "BACKUP DATABASE {source} TO DISK = N'{backup}' WITH INIT, COPY_ONLY, STATS = 10;\n\
         RESTORE DATABASE {target} FROM DISK = N'{backup}' WITH \
         MOVE N'{data_logical}' TO N'{data_target}', \
         MOVE N'{log_logical}' TO N'{log_target}', \
         REPLACE, RECOVERY, STATS = 10;",
        source = quote_ident(&args.source),
        target = quote_ident(&args.target),
        backup = quote_string_path(&backup),
        data_logical = quote_string(&data_file.name),
        log_logical = quote_string(&log_file.name),
        data_target = quote_string(&data_target),
        log_target = quote_string(&log_target),
    );
    run_sql(&sql, &statement)?;

    Ok(MssqlCloneReport {
        source: args.source.clone(),
        target: args.target.clone(),
        backup,
        restored: true,
    })
}

pub fn drop_database(sql: &SqlExec, database: &str, allow_non_lab: bool) -> Result<()> {
    require_non_lab_confirmation(allow_non_lab, "database drop")?;
    if !database_exists(sql, database)? {
        return Ok(());
    }
    let drop_sql = format!(
        "ALTER DATABASE {target} SET SINGLE_USER WITH ROLLBACK IMMEDIATE; DROP DATABASE {target};",
        target = quote_ident(database)
    );
    run_sql(sql, &drop_sql)
}

pub fn export_storage_bundle(args: &MssqlStorageExportArgs) -> Result<StorageBundleExportReport> {
    let sql = SqlExec::from_options(SqlOptions::integrated(&args.server, args.sqlcmd.as_deref()))?;
    fs::create_dir_all(&args.output_dir)
        .with_context(|| format!("failed to create {}", args.output_dir.display()))?;

    let mut tables = Vec::new();
    for table in storage_tables() {
        let target = args.output_dir.join(format!("{table}.bcp"));
        if target.exists() && !args.overwrite {
            return Err(anyhow!(
                "{} already exists; pass --overwrite to replace bundle files",
                target.display()
            ));
        }
        run_bcp_out(
            &args.bcp,
            &args.server,
            &args.database,
            table,
            &target,
            args.bcp_trust_cert,
        )?;
        let stats = storage_table_stats(&sql, &args.database, table)?;
        tables.push(StorageTableManifest {
            table_name: table.to_string(),
            file_name: target
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or_default()
                .to_string(),
            row_count: stats.row_count,
            binary_bytes: stats.binary_bytes,
            row_checksum: stats.row_checksum,
        });
    }

    let manifest = StorageBundleManifest {
        source_database: Some(args.database.clone()),
        format: "mssql-native-bcp-v1".to_string(),
        tables,
    };
    write_storage_manifest(&args.output_dir, &manifest)?;

    Ok(StorageBundleExportReport {
        database: args.database.clone(),
        output_dir: args.output_dir.clone(),
        manifest,
    })
}

pub fn import_storage_bundle(args: &MssqlStorageImportArgs) -> Result<StorageBundleImportReport> {
    if !args.replace {
        return Err(anyhow!(
            "storage import deletes Config, ConfigSave and Params rows; pass --replace"
        ));
    }
    require_non_lab_confirmation(args.allow_non_lab, "storage import")?;
    let sql = SqlExec::from_options(SqlOptions::integrated(&args.server, args.sqlcmd.as_deref()))?;

    let manifest = read_storage_manifest(&args.input_dir)?;
    validate_storage_manifest(&manifest)?;

    let before = storage_tables()
        .iter()
        .map(|table| storage_table_stats(&sql, &args.database, table))
        .collect::<Result<Vec<_>>>()?;

    let reset_sql = format!(
        "USE {db}; DELETE FROM ConfigSave; DELETE FROM Config; DELETE FROM Params;",
        db = quote_ident(&args.database)
    );
    run_sql(&sql, &reset_sql)?;

    for table in storage_tables() {
        let file = args.input_dir.join(format!("{table}.bcp"));
        if !file.is_file() {
            return Err(anyhow!("bundle file not found: {}", file.display()));
        }
        run_bcp_in(
            &args.bcp,
            &args.server,
            &args.database,
            table,
            &file,
            args.bcp_trust_cert,
        )?;
    }

    let after = storage_tables()
        .iter()
        .map(|table| storage_table_stats(&sql, &args.database, table))
        .collect::<Result<Vec<_>>>()?;
    compare_storage_bundle_tables(&manifest.tables, &after)?;

    Ok(StorageBundleImportReport {
        database: args.database.clone(),
        input_dir: args.input_dir.clone(),
        before,
        after,
    })
}

pub fn export_delta_bundle(args: &MssqlDeltaExportArgs) -> Result<DeltaBundleExportReport> {
    let sql = SqlExec::from_options(SqlOptions::integrated(&args.server, args.sqlcmd.as_deref()))?;
    fs::create_dir_all(&args.output_dir)
        .with_context(|| format!("failed to create {}", args.output_dir.display()))?;

    let target = args.output_dir.join("ConfigSave.bcp");
    if target.exists() && !args.overwrite {
        return Err(anyhow!(
            "{} already exists; pass --overwrite to replace bundle files",
            target.display()
        ));
    }

    run_bcp_out(
        &args.bcp,
        &args.server,
        &args.database,
        "ConfigSave",
        &target,
        args.bcp_trust_cert,
    )?;
    let table = storage_table_stats(&sql, &args.database, "ConfigSave")?;
    let rows = configsave_row_digests(&sql, &args.database)?;

    let manifest = DeltaBundleManifest {
        source_database: Some(args.database.clone()),
        format: "mssql-configsave-delta-v1".to_string(),
        table: StorageTableManifest {
            file_name: "ConfigSave.bcp".to_string(),
            ..table
        },
        rows,
    };
    write_delta_manifest(&args.output_dir, &manifest)?;

    Ok(DeltaBundleExportReport {
        database: args.database.clone(),
        output_dir: args.output_dir.clone(),
        manifest,
    })
}

pub fn import_delta_bundle(args: &MssqlDeltaImportArgs) -> Result<DeltaBundleImportReport> {
    require_non_lab_confirmation(args.allow_non_lab, "delta import")?;
    let sql = SqlExec::from_options(SqlOptions::integrated(&args.server, args.sqlcmd.as_deref()))?;
    let manifest = read_delta_manifest(&args.input_dir)?;
    validate_delta_manifest(&manifest)?;

    let before = storage_table_stats(&sql, &args.database, "ConfigSave")?;
    if before.row_count != 0 && !args.replace_config_save {
        return Err(anyhow!(
            "target ConfigSave has {} rows; pass --replace-config-save to delete them first",
            before.row_count
        ));
    }

    if args.replace_config_save {
        let reset_sql = format!(
            "USE {db}; DELETE FROM ConfigSave;",
            db = quote_ident(&args.database)
        );
        run_sql(&sql, &reset_sql)?;
    }

    let file = args.input_dir.join("ConfigSave.bcp");
    if !file.is_file() {
        return Err(anyhow!("bundle file not found: {}", file.display()));
    }
    run_bcp_in(
        &args.bcp,
        &args.server,
        &args.database,
        "ConfigSave",
        &file,
        args.bcp_trust_cert,
    )?;

    let after = storage_table_stats(&sql, &args.database, "ConfigSave")?;
    compare_storage_table_manifests(&manifest.table, &after)?;

    Ok(DeltaBundleImportReport {
        database: args.database.clone(),
        input_dir: args.input_dir.clone(),
        manifest_rows: manifest.table.row_count,
        before,
        after,
    })
}

pub fn stage_common_module(args: &MssqlStageCommonModuleArgs) -> Result<StageCommonModuleReport> {
    require_non_lab_confirmation(args.allow_non_lab, "common module staging")?;
    let sql_password = resolve_sqlcmd_password(
        args.sql_user.as_deref(),
        args.sql_pwd.as_deref(),
        &args.sql_pwd_env,
    );
    let sql = stage_sql_with_certificate_policy(
        args.backend.sqlcmd.as_deref(),
        None,
        &args.server,
        args.sql_user.as_deref(),
        sql_password.as_deref(),
        &args.sql_pwd_env,
        args.backend.trust_server_certificate,
    )?;
    let report = stage_common_module_specs(
        &sql,
        &args.database,
        vec![CommonModuleStageSpec {
            module_id: args.module_id.clone(),
            text: args.text.clone(),
        }],
        args.replace_config_save,
        args.script_output.clone(),
    )?;
    let module = report
        .modules
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("stage report did not contain the requested module"))?;

    Ok(StageCommonModuleReport {
        database: report.database,
        module_id: module.module_id,
        module_body_id: module.module_body_id,
        text: module.text,
        script: report.script,
        before: report.before,
        after: report.after,
        module_blob: module.module_blob,
        versions_blob: report.versions_blob,
        version_replacements: report.version_replacements,
    })
}

pub fn stage_common_modules(
    args: &MssqlStageCommonModulesArgs,
) -> Result<StageCommonModulesReport> {
    require_non_lab_confirmation(args.allow_non_lab, "common module batch staging")?;
    let sql_password = resolve_sqlcmd_password(
        args.sql_user.as_deref(),
        args.sql_pwd.as_deref(),
        &args.sql_pwd_env,
    );
    let sql = stage_sql_with_certificate_policy(
        args.backend.sqlcmd.as_deref(),
        None,
        &args.server,
        args.sql_user.as_deref(),
        sql_password.as_deref(),
        &args.sql_pwd_env,
        args.backend.trust_server_certificate,
    )?;
    let specs = parse_common_module_specs(&args.modules)?;
    stage_common_module_specs(
        &sql,
        &args.database,
        specs,
        args.replace_config_save,
        args.script_output.clone(),
    )
}

pub fn stage_common_module_metadata(
    args: &MssqlStageCommonModuleMetadataArgs,
) -> Result<StageCommonModuleMetadataReport> {
    if !args.replace_config_save {
        return Err(anyhow!(
            "staging deletes existing ConfigSave rows; pass --replace-config-save"
        ));
    }
    require_non_lab_confirmation(args.allow_non_lab, "common module metadata staging")?;
    let sql_password = resolve_sqlcmd_password(
        args.sql_user.as_deref(),
        args.sql_pwd.as_deref(),
        &args.sql_pwd_env,
    );
    let sql = stage_sql_with_certificate_policy(
        args.backend.sqlcmd.as_deref(),
        None,
        &args.server,
        args.sql_user.as_deref(),
        sql_password.as_deref(),
        &args.sql_pwd_env,
        args.backend.trust_server_certificate,
    )?;

    let module_id = normalize_uuid_arg(&args.module_id)?;
    let xml = fs::read(&args.xml)
        .with_context(|| format!("failed to read XML {}", args.xml.display()))?;
    let axes = mssql_compile_axes_from_metadata_xml(&xml)?;
    let dependency = compile_mssql_source(
        &axes,
        &module_id,
        &args.xml.to_string_lossy(),
        SourcePayload::CommonModuleMetadataXml { xml: &xml },
    )?;
    let required = required_base_key(&dependency, "CommonModule metadata XML")?;
    let base_metadata_blob = fetch_config_blob(&sql, &args.database, required.as_str())?;
    let packed_metadata = compile_common_module_descriptor_blob(&base_metadata_blob, &xml)?;
    if packed_metadata.properties.uuid != module_id {
        return Err(anyhow!(
            "XML CommonModule uuid {} does not match --module-id {}",
            packed_metadata.properties.uuid,
            module_id
        ));
    }

    let versions_blob = fetch_classified_versions_blob(&sql, &args.database, &axes, 1)?;
    let patched_versions = patch_versions_blob_bytes(&versions_blob, &[module_id.clone()], true)?;

    let before = storage_table_stats(&sql, &args.database, "ConfigSave")?;
    let script = args.script_output.clone().unwrap_or_else(|| {
        default_stage_script_path(
            &args.database,
            &format!("common_module_metadata_{module_id}"),
        )
    });
    if let Some(parent) = script.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let statements = build_stage_common_module_metadata_sql(
        &args.database,
        &module_id,
        &packed_metadata.blob,
        &patched_versions.blob,
    );
    fs::write(&script, statements)
        .with_context(|| format!("failed to write {}", script.display()))?;
    run_sql_file(&sql, &script)?;

    let after = storage_table_stats(&sql, &args.database, "ConfigSave")?;

    Ok(StageCommonModuleMetadataReport {
        database: args.database.clone(),
        module_id,
        xml: args.xml.clone(),
        properties: packed_metadata.properties,
        script,
        before,
        after,
        metadata_plain_bytes: packed_metadata.plain_bytes,
        metadata_blob: GeneratedBlobReport {
            bytes: packed_metadata.blob.len(),
            sha256: packed_metadata.output_sha256,
        },
        versions_blob: GeneratedBlobReport {
            bytes: patched_versions.blob.len(),
            sha256: patched_versions.output_sha256,
        },
        version_replacements: patched_versions.replacements,
    })
}

pub fn stage_common_module_object(
    args: &MssqlStageCommonModuleObjectArgs,
) -> Result<StageCommonModuleObjectReport> {
    require_non_lab_confirmation(args.allow_non_lab, "common module object staging")?;
    let sql_password = resolve_sqlcmd_password(
        args.sql_user.as_deref(),
        args.sql_pwd.as_deref(),
        &args.sql_pwd_env,
    );
    let sql = stage_sql_with_certificate_policy(
        args.backend.sqlcmd.as_deref(),
        None,
        &args.server,
        args.sql_user.as_deref(),
        sql_password.as_deref(),
        &args.sql_pwd_env,
        args.backend.trust_server_certificate,
    )?;
    let prepared = prepare_common_module_object_stage(
        &sql,
        &args.database,
        args.xml.clone(),
        args.text.clone(),
    )?;
    if let Some(expected_module_id) = args
        .module_id
        .as_deref()
        .map(normalize_uuid_arg)
        .transpose()?
        .as_deref()
    {
        if expected_module_id != prepared.module_id {
            return Err(anyhow!(
                "XML CommonModule uuid {} does not match --module-id {}",
                prepared.module_id,
                expected_module_id
            ));
        }
    }

    let default_name = format!("common_module_object_{}", prepared.module_id);
    let report = stage_prepared_common_module_objects(
        &sql,
        &args.database,
        vec![prepared],
        args.replace_config_save,
        args.script_output.clone(),
        &default_name,
    )?;
    let module = report
        .modules
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("stage report did not contain the requested module"))?;

    Ok(StageCommonModuleObjectReport {
        database: report.database,
        module_id: module.module_id,
        module_body_id: module.module_body_id,
        xml: module.xml,
        text: module.text,
        properties: module.properties,
        script: report.script,
        before: report.before,
        after: report.after,
        metadata_plain_bytes: module.metadata_plain_bytes,
        metadata_blob: module.metadata_blob,
        text_bytes: module.text_bytes,
        module_blob: module.module_blob,
        versions_blob: report.versions_blob,
        version_replacements: report.version_replacements,
    })
}

pub fn stage_common_module_objects(
    args: &MssqlStageCommonModuleObjectsArgs,
) -> Result<StageCommonModuleObjectsReport> {
    if args.xmls.is_empty() {
        return Err(anyhow!("at least one common module XML must be staged"));
    }
    require_non_lab_confirmation(args.allow_non_lab, "common module object batch staging")?;
    let sql_password = resolve_sqlcmd_password(
        args.sql_user.as_deref(),
        args.sql_pwd.as_deref(),
        &args.sql_pwd_env,
    );
    let sql = stage_sql_with_certificate_policy(
        args.backend.sqlcmd.as_deref(),
        None,
        &args.server,
        args.sql_user.as_deref(),
        sql_password.as_deref(),
        &args.sql_pwd_env,
        args.backend.trust_server_certificate,
    )?;

    let prepared = parallel::install(|| {
        args.xmls
            .par_iter()
            .map(|xml| prepare_common_module_object_stage(&sql, &args.database, xml.clone(), None))
            .collect::<Result<Vec<_>>>()
    })??;
    ensure_unique_common_module_object_ids(&prepared)?;

    stage_prepared_common_module_objects(
        &sql,
        &args.database,
        prepared,
        args.replace_config_save,
        args.script_output.clone(),
        &format!("common_module_objects_{}", args.xmls.len()),
    )
}

pub fn stage_metadata_objects(
    args: &MssqlStageMetadataObjectsArgs,
) -> Result<StageMetadataObjectsReport> {
    if !args.replace_config_save {
        return Err(anyhow!(
            "staging deletes existing ConfigSave rows; pass --replace-config-save"
        ));
    }
    require_non_lab_confirmation(args.allow_non_lab, "metadata object staging")?;
    if args.xmls.is_empty() {
        return Err(anyhow!("at least one metadata XML must be staged"));
    }
    let sql_password = resolve_sqlcmd_password(
        args.sql_user.as_deref(),
        args.sql_pwd.as_deref(),
        &args.sql_pwd_env,
    );
    let sql = stage_sql_with_certificate_policy(
        args.backend.sqlcmd.as_deref(),
        None,
        &args.server,
        args.sql_user.as_deref(),
        sql_password.as_deref(),
        &args.sql_pwd_env,
        args.backend.trust_server_certificate,
    )?;

    install_always_used_constants_source(&sql, &args.database, args.source_root.as_deref());
    let source = args.source_root.clone().map(MetadataSourceContext::new);
    let prepared = parallel::install(|| {
        args.xmls
            .par_iter()
            .map(|xml| {
                prepare_metadata_object_stage(&sql, &args.database, xml.clone(), source.as_ref())
            })
            .collect::<Result<Vec<_>>>()
    })??;
    ensure_unique_metadata_object_ids(&prepared)?;

    let changes = prepared
        .iter()
        .flat_map(|object| {
            std::iter::once(object.object_id.clone())
                .chain(object.body_rows.iter().map(|body| body.body_id.clone()))
        })
        .collect::<Vec<_>>();
    let versions_blob = fetch_classified_versions_blob(
        &sql,
        &args.database,
        &legacy_non_xml_compile_axes(),
        changes.len(),
    )?;
    let patched_versions =
        patch_versions_blob_bytes_allowing_additions(&versions_blob, &changes, true)?;

    let before = storage_table_stats(&sql, &args.database, "ConfigSave")?;
    let script = args.script_output.clone().unwrap_or_else(|| {
        default_stage_script_path(
            &args.database,
            &format!("metadata_objects_{}", prepared.len()),
        )
    });
    if let Some(parent) = script.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let statements =
        build_stage_metadata_objects_sql(&args.database, &prepared, &patched_versions.blob);
    fs::write(&script, statements)
        .with_context(|| format!("failed to write {}", script.display()))?;
    run_sql_file(&sql, &script)?;

    let after = storage_table_stats(&sql, &args.database, "ConfigSave")?;
    let objects = prepared
        .into_iter()
        .map(staged_metadata_object_report)
        .collect();

    Ok(StageMetadataObjectsReport {
        database: args.database.clone(),
        objects,
        script,
        before,
        after,
        versions_blob: GeneratedBlobReport {
            bytes: patched_versions.blob.len(),
            sha256: patched_versions.output_sha256,
        },
        version_replacements: patched_versions.replacements,
    })
}

pub fn stage_source_metadata_objects(
    args: &MssqlStageSourceMetadataObjectsArgs,
) -> Result<StageMetadataObjectsReport> {
    require_non_lab_confirmation(args.allow_non_lab, "source metadata staging")?;
    let manifest = scan_sources(&args.source_root)?;
    let xmls = manifest
        .files
        .iter()
        .filter(|file| is_stage_metadata_xml(&file.path))
        .map(|file| args.source_root.join(&file.path))
        .collect::<Vec<_>>();
    let stage_args = MssqlStageMetadataObjectsArgs {
        server: args.server.clone(),
        sql_user: args.sql_user.clone(),
        sql_pwd: args.sql_pwd.clone(),
        sql_pwd_env: args.sql_pwd_env.clone(),
        database: args.database.clone(),
        xmls,
        source_root: Some(args.source_root.clone()),
        backend: args.backend.clone(),
        replace_config_save: args.replace_config_save,
        allow_non_lab: args.allow_non_lab,
        script_output: args.script_output.clone(),
    };
    stage_metadata_objects(&stage_args)
}

pub fn stage_source_common_module_objects(
    args: &MssqlStageSourceCommonModuleObjectsArgs,
) -> Result<StageCommonModuleObjectsReport> {
    require_non_lab_confirmation(args.allow_non_lab, "source common module staging")?;
    let manifest = scan_sources(&args.source_root)?;
    let xmls = manifest
        .files
        .iter()
        .filter(|file| is_root_common_module_xml(&file.path))
        .map(|file| args.source_root.join(&file.path))
        .collect::<Vec<_>>();
    let stage_args = MssqlStageCommonModuleObjectsArgs {
        server: args.server.clone(),
        sql_user: args.sql_user.clone(),
        sql_pwd: args.sql_pwd.clone(),
        sql_pwd_env: args.sql_pwd_env.clone(),
        database: args.database.clone(),
        xmls,
        backend: args.backend.clone(),
        replace_config_save: args.replace_config_save,
        allow_non_lab: args.allow_non_lab,
        script_output: args.script_output.clone(),
    };
    stage_common_module_objects(&stage_args)
}

/// What `infobase config import` reads of its target before it stages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportTargetState {
    /// Rows in the target's Config.
    pub config_rows: i64,
    /// Whether one of them is the descriptor row of the tree's configuration
    /// (named by its uuid). Without it the target holds nothing the stage
    /// could patch -- an empty infobase keeps no Config row at all (8.5) or
    /// an empty configuration of its own (8.3.27) -- and every row is
    /// compiled from the tree instead (`--base-free`).
    pub holds_configuration: bool,
}

pub fn import_target_state(
    args: &MssqlStageSourceObjectsArgs,
    configuration_uuid: &str,
) -> Result<ImportTargetState> {
    Ok(prepare_source_import(args, false, Some(configuration_uuid))?.target())
}

fn import_target_query(database: &str, configuration_uuid: &str) -> String {
    ibcmd_sql::mssql_import::snapshot_query(database, Some(configuration_uuid))
}

pub(crate) fn prepare_source_import(
    args: &MssqlStageSourceObjectsArgs,
    trust_server_certificate: bool,
    configuration_uuid: Option<&str>,
) -> Result<PreparedImport> {
    stage_timing::reset_from_env();
    import_guard::prepare(args, trust_server_certificate, configuration_uuid)
}

pub(crate) fn stage_prepared_source_import(
    args: &MssqlStageSourceObjectsArgs,
    prepared: PreparedImport,
) -> Result<StageSourceObjectsReport> {
    let PreparedImport { sql, snapshot } = prepared;
    stage_source_objects_prepared(args, Some(sql), None, Some(&snapshot), None)
}

#[cfg(test)]
mod import_2019_regressions {
    #[test]
    fn initial_target_read_does_not_require_server_json() {
        let query = super::import_target_query("db]name", "00000000-0000-4000-8000-000000000001");
        assert!(
            !query.contains("FOR JSON"),
            "the initial import result must be serialized on the client: {query}"
        );
        assert!(query.contains("[db]]name]"));
    }
}

pub fn stage_source_objects(
    args: &MssqlStageSourceObjectsArgs,
) -> Result<StageSourceObjectsReport> {
    stage_source_objects_with_sql(args, None)
}

/// Reuse source apply's SQL handle for every preparation read and stage write.
pub(crate) fn stage_source_objects_with_sql(
    args: &MssqlStageSourceObjectsArgs,
    sql_override: Option<SqlExec>,
) -> Result<StageSourceObjectsReport> {
    stage_source_objects_with_source(args, sql_override, None)
}

pub(crate) fn stage_source_objects_with_source(
    args: &MssqlStageSourceObjectsArgs,
    sql_override: Option<SqlExec>,
    original: Option<&MetadataSourceContext>,
) -> Result<StageSourceObjectsReport> {
    stage_source_objects_prepared(args, sql_override, original, None, None)
}

pub(crate) fn stage_exact_configuration_module_source(
    args: &MssqlStageSourceObjectsArgs,
    sql: SqlExec,
    original: &MetadataSourceContext,
    preimages: &crate::mssql_config_apply::dynamic::SourceOwnerPreimages,
) -> Result<StageSourceObjectsReport> {
    if args.files.len() != 1
        || !crate::mssql_source_change::is_measured_configuration_module_source(&args.files[0])
        || !args.per_row
        || args.script_only
    {
        bail!("an exact configuration module source stage requires one existing module");
    }
    let guard = preimages.precondition_sql(&args.database)?;
    stage_source_objects_prepared(args, Some(sql), Some(original), None, Some(&guard))
}

fn stage_source_objects_prepared(
    args: &MssqlStageSourceObjectsArgs,
    sql_override: Option<SqlExec>,
    original: Option<&MetadataSourceContext>,
    snapshot: Option<&ibcmd_sql::mssql_import::ImportSnapshot>,
    exact_stage_guard: Option<&str>,
) -> Result<StageSourceObjectsReport> {
    if !args.script_only
        && (args.source_version == Some(InfobaseConfigSourceVersion::V2_22)
            || args
                .platform
                .is_some_and(|p| p.xml_version() == InfobaseConfigSourceVersion::V2_22))
    {
        bail!("8.5.4 publication requires a file database (--db-path)");
    }
    if !args.files.is_empty() {
        return stage_source_files(args, sql_override, original, snapshot, exact_stage_guard);
    }
    if args.base_free {
        return empty_stage::stage_source_objects_base_free(args, sql_override, snapshot);
    }
    stage_source_objects_patch(args, None, sql_override, original, snapshot, None)
}

/// A sparse tree has no Configuration.xml. Check every selected owner
/// before the first SQL probe, including owners inferred from module paths.
pub(crate) fn check_sql_selection_dialects(
    root: &Path,
    selection: &files_stage::FilesSelection,
) -> Result<()> {
    let root = fs::canonicalize(root)?;
    for owner in selection.owners() {
        let path = fs::canonicalize(root.join(owner))?;
        if !path.starts_with(&root) {
            bail!("selected metadata owner outside source root: {owner}");
        }
        if source_xml_version(&path)?.as_deref()
            == Some(InfobaseConfigSourceVersion::V2_22.as_str())
        {
            bail!("8.5.4 publication requires a file database (--db-path)");
        }
    }
    Ok(())
}

/// `--file` (`infobase config import files`, #363): the objects the listed
/// files belong to, prepared as `--path-prefix` prepares them, and of their
/// rows the ones the files compile to (`files_stage`).
fn stage_source_files(
    args: &MssqlStageSourceObjectsArgs,
    sql_override: Option<SqlExec>,
    original: Option<&MetadataSourceContext>,
    snapshot: Option<&ibcmd_sql::mssql_import::ImportSnapshot>,
    exact_stage_guard: Option<&str>,
) -> Result<StageSourceObjectsReport> {
    if args.base_free {
        bail!(
            "a partial import of files patches the target's rows: --file and --base-free do not go together"
        );
    }
    if !args.path_prefix.is_empty() {
        bail!("--file selects the objects itself: it does not go with --path-prefix");
    }
    let selection = match args.native_files {
        Some(partial) => files_stage::select_native(&args.source_root, &args.files, partial)?,
        None => files_stage::select(&args.source_root, &args.files)?,
    };
    if !args.script_only {
        check_sql_selection_dialects(&args.source_root, &selection)?;
    }
    if args.native_files.is_some() {
        refuse_existing_stage(args, sql_override.as_ref())?;
    }
    let mut scoped = args.clone();
    scoped.path_prefix = selection.owners().to_vec();
    scoped.files = selection.files().to_vec();
    // A sparse directory has no Configuration.xml to name its XML version:
    // the guard then exports in the version the listed objects declare.
    if scoped.source_version.is_none()
        && crate::metadata_model::export::tree_version(&scoped.source_root).is_none()
        && let Some(owner) = selection.owners().first()
        && let Some(version) = source_xml_version(&scoped.source_root.join(owner))?
    {
        scoped.source_version =
            <InfobaseConfigSourceVersion as clap::ValueEnum>::from_str(&version, true).ok();
    }
    stage_source_objects_patch(
        &scoped,
        Some(&selection),
        sql_override,
        original,
        snapshot,
        exact_stage_guard,
    )
}

/// `import files` adds to a stage `ConfigSave` already holds (8.5.1.1529:
/// two imports one after the other leave the rows of both), and this stage
/// replaces `ConfigSave`: a stage there is refused, not lost.
fn refuse_existing_stage(
    args: &MssqlStageSourceObjectsArgs,
    sql_override: Option<&SqlExec>,
) -> Result<()> {
    let owned;
    let sql = match sql_override {
        Some(sql) => sql,
        None => {
            owned = source_stage_sql(args)?;
            &owned
        }
    };
    let staged = storage_table_stats(sql, &args.database, "ConfigSave")?;
    if staged.row_count != 0 {
        return Err(files_stage::FilesRefused::existing_stage(staged.row_count).into());
    }
    Ok(())
}

/// Published target names for the files-import deletion check, including
/// bodies held only by an active dynamic generation's alias.
fn file_import_target_row_names(
    rows: &std::collections::HashMap<String, std::sync::Arc<Vec<u8>>>,
    aliases: &BTreeMap<String, String>,
) -> Vec<String> {
    let mut names = rows
        .keys()
        .filter(|name| !name.contains("_dynupdate_"))
        .cloned()
        .chain(aliases.keys().cloned())
        .collect::<Vec<_>>();
    names.sort();
    names.dedup();
    names
}

fn stage_source_objects_patch(
    args: &MssqlStageSourceObjectsArgs,
    selection: Option<&files_stage::FilesSelection>,
    sql_override: Option<SqlExec>,
    original: Option<&MetadataSourceContext>,
    snapshot: Option<&ibcmd_sql::mssql_import::ImportSnapshot>,
    exact_stage_guard: Option<&str>,
) -> Result<StageSourceObjectsReport> {
    require_non_lab_confirmation(args.allow_non_lab, "source tree staging")?;
    let capture_exact_stage = exact_stage_guard.is_some();
    if !args.replace_config_save {
        return Err(anyhow!(
            "staging deletes existing ConfigSave rows; pass --replace-config-save"
        ));
    }
    stage_timing::reset_from_env();

    // A partial import of files also scans the files themselves: the guard
    // compares them, and nothing else, with the staged state.
    let scan_prefixes = match selection {
        Some(selection) => selection.scan_prefixes(),
        None => args.path_prefix.clone(),
    };
    let manifest = timed_stage_step("scan the tree", || {
        scan_sources_with_prefixes(&args.source_root, &scan_prefixes)
    })?;
    let metadata_xmls = filter_source_paths_by_prefix(
        source_metadata_xmls(&manifest, &args.source_root),
        &args.source_root,
        &args.path_prefix,
    );
    let common_module_xmls = filter_source_paths_by_prefix(
        source_common_module_xmls(&manifest, &args.source_root),
        &args.source_root,
        &args.path_prefix,
    );
    if metadata_xmls.is_empty() && common_module_xmls.is_empty() {
        return Err(anyhow!(
            "no supported root XML objects or common modules found under {}",
            args.source_root.display()
        ));
    }

    let source = original
        .cloned()
        .unwrap_or_else(|| MetadataSourceContext::new(args.source_root.clone()));
    // `--script-only` with the base rows in files reaches no database at all
    // (and needs no login).
    let offline = args.script_only && std::env::var_os("IBCMD_RS_BASE_ROWS_DIR").is_some();
    let sql = if offline {
        OFFLINE_STAGE.store(true, std::sync::atomic::Ordering::Relaxed);
        SqlExec::detached("an offline --script-only stage reaches no database")
    } else if let Some(sql) = sql_override {
        sql
    } else {
        source_stage_sql(args)?
    };
    install_always_used_constants_source(&sql, &args.database, Some(&args.source_root));
    if !offline
        && exact_stage_guard.is_none()
        && let Some(report) = incremental_object_add::try_stage_new_objects(
            args,
            selection,
            &sql,
            original,
            snapshot,
            &metadata_xmls,
            &common_module_xmls,
        )?
    {
        return Ok(report);
    }
    // What the target's rows cannot carry is built from the tree: the
    // objects it lacks, the descriptors that differ, the removals
    // (`override_stage`). Only a bulk stage against a database can.
    let overriding = !args.per_row && !offline;
    let mut plan = if overriding {
        timed_stage_step("compare the tree with the target", || {
            override_stage::plan(args, &sql)
        })?
    } else {
        override_stage::Plan::default()
    };
    if let Some(selection) = selection {
        selection.refuse_added(&plan.added)?;
    }
    // A sparse file import can patch a changed descriptor against the target.
    // Compiling a replacement descriptor needs the whole configuration context.
    // Prove the patch reproduces the selected files before publishing it.
    let verify_sparse_patch = selection.is_some()
        && !plan.changed.is_empty()
        && !args.source_root.join("Configuration.xml").try_exists()?;
    let can_build = overriding && !verify_sparse_patch;
    let metadata_xmls = metadata_patch_candidates(
        &sql,
        &args.database,
        &args.source_root,
        &source,
        &plan,
        metadata_xmls,
    )?;
    let common_module_xmls = common_module_xmls
        .into_iter()
        .filter(|xml| !plan.is_added(&source_relative_path(&args.source_root, xml)))
        .collect::<Vec<_>>();
    // A bulk stage reads the base rows it patches in one pass (in slices on
    // several connections; one bcp query with --sqlcmd) instead of one query
    // per object (ERP УХ: over an hour without it).
    if !args.per_row && !offline {
        let rows = timed_stage_step("base rows read", || {
            if let Some(dir) = std::env::var_os("IBCMD_RS_BASE_ROWS_DIR") {
                return folder_part0_rows(Path::new(&dir));
            }
            crate::mssql_dump::fetch_config_part0_rows(&sql, &args.database)
                .context("failed to read the target's Config rows in bulk")
        })?;
        // The rows an online update of the target left pending are what the
        // storage now publishes (`versions` first among them): the rows a
        // stage patches start from those.
        let aliases = crate::mssql_dump::dynamic_generation_aliases(
            rows.get("DynamicallyUpdated").map(Vec::as_slice),
            rows.keys().map(String::as_str),
        )?;
        let _ = BASE_ROW_ALIASES.set((args.database.clone(), aliases));
        let shared = rows
            .into_iter()
            .map(|(file_name, bytes)| (file_name, std::sync::Arc::new(bytes)))
            .collect();
        let _ = PREFETCHED_BASE_ROWS.set((args.database.clone(), shared));
    }
    // The target export narrows the candidates. Compare their final bodies
    // with the prefetched rows before staging (#395).
    let mut delta = None;
    let mut all_rows_because = None;
    // The files of a partial import say themselves which rows change.
    if overriding && selection.is_none() {
        let aliases = BASE_ROW_ALIASES
            .get()
            .filter(|(aliased_database, _)| aliased_database == &args.database)
            .map(|(_, aliases)| aliases.clone())
            .unwrap_or_default();
        let prepared = metadata_xmls
            .iter()
            .chain(&common_module_xmls)
            .map(PathBuf::as_path)
            .collect::<Vec<_>>();
        match timed_stage_step("compare the tree with the target's export", || {
            delta_stage::plan(
                args, &sql, &manifest, original, &prepared, &mut plan, &aliases,
            )
        })? {
            delta_stage::Outcome::Active(found) => delta = Some(found),
            delta_stage::Outcome::Off(reason) => all_rows_because = Some(reason),
        }
    }
    let all_metadata_xmls = metadata_xmls;
    let all_common_module_xmls = common_module_xmls;
    let (
        metadata_objects,
        common_modules,
        metadata_object_count,
        common_module_count,
        patched_versions,
        additions,
        overrides,
        verification,
    ) = loop {
        let (metadata_xmls, common_module_xmls) = match delta.as_mut() {
            Some(delta) => {
                delta.reset_left_out();
                let prepares = |xml: &PathBuf| delta.prepares(&args.source_root, xml);
                let before = all_metadata_xmls.len() + all_common_module_xmls.len();
                let metadata_xmls = all_metadata_xmls
                    .iter()
                    .filter(|xml| prepares(xml))
                    .cloned()
                    .collect::<Vec<_>>();
                let common_module_xmls = all_common_module_xmls
                    .iter()
                    .filter(|xml| prepares(xml))
                    .cloned()
                    .collect::<Vec<_>>();
                delta.count_left_out(before - metadata_xmls.len() - common_module_xmls.len());
                (metadata_xmls, common_module_xmls)
            }
            None => (all_metadata_xmls.clone(), all_common_module_xmls.clone()),
        };
        // Every object that cannot be built is collected, so that one refusal
        // names them all (see `patch_refusal`).
        let mut failures = Vec::new();
        let prepare_started = std::time::Instant::now();
        let verify = verify_sparse_patch || stage_guard::wanted(args.verify);
        let mut forms = delta.as_ref().map_or_else(
            || FormImports::new(&args.source_root),
            |delta| delta.form_imports(&args.source_root, &manifest),
        );
        forms.staged_readback = verify.then(Default::default);
        let mut metadata_objects = parallel::install(|| {
            metadata_xmls
                .par_iter()
                .map(|xml| {
                    prepare_metadata_object_stage_for_files(
                        &sql,
                        &args.database,
                        xml.clone(),
                        Some(&source),
                        selection.map(|selection| (args.source_root.as_path(), selection)),
                        Some(&forms),
                    )
                    .map_err(|error| patch_refusal::ObjectFailure {
                        xml: xml.clone(),
                        error,
                    })
                })
                .collect::<Vec<_>>()
        })?
        .into_iter()
        .filter_map(|prepared| prepared.map_err(|failure| failures.push(failure)).ok())
        .collect::<Vec<_>>();
        let mut common_modules = parallel::install(|| {
            common_module_xmls
                .par_iter()
                .map(|xml| {
                    prepare_common_module_object_stage_with_source(
                        &sql,
                        &args.database,
                        xml.clone(),
                        None,
                        Some(&source),
                    )
                    .map_err(|error| patch_refusal::ObjectFailure {
                        xml: xml.clone(),
                        error,
                    })
                })
                .collect::<Vec<_>>()
        })?
        .into_iter()
        .filter_map(|prepared| prepared.map_err(|failure| failures.push(failure)).ok())
        .collect::<Vec<_>>();
        if stage_timing::enabled() {
            eprintln!(
                "stage timing: prepare {} objects in {:.1} s",
                metadata_xmls.len() + common_module_xmls.len(),
                prepare_started.elapsed().as_secs_f64()
            );
        }
        // A failure a build from the tree fixes (predefined items the target's row
        // does not hold) is not a refusal: the object is built whole instead.
        let (fixable, mut failures): (Vec<_>, Vec<_>) = failures
            .into_iter()
            .partition(|failure| can_build && override_stage::is_buildable(&failure.error));
        let rebuild = fixable
            .into_iter()
            .map(|failure| failure.xml)
            .collect::<Vec<_>>();
        let mut built = if can_build && !(plan.is_empty() && rebuild.is_empty()) {
            let patched = |id: &str| {
                metadata_objects
                    .iter()
                    .find(|object| object.object_id == id)
                    .map(|object| object.metadata_blob.clone())
                    .or_else(|| {
                        common_modules
                            .iter()
                            .find(|module| module.module_id == id)
                            .map(|module| module.metadata_blob.clone())
                    })
            };
            timed_stage_step("build what the target's rows cannot carry", || {
                override_stage::build(
                    &override_stage::Tree {
                        root: &args.source_root,
                        platform: args.platform,
                        version: args.source_version.map(|version| version.as_str()),
                        database: &args.database,
                    },
                    &sql,
                    &plan,
                    &rebuild,
                    &patched,
                )
            })?
        } else {
            override_stage::Built::default()
        };
        failures.extend(built.failures);
        if !failures.is_empty() {
            return Err(patch_refusal::refusal(&args.source_root, failures));
        }
        for object in &mut metadata_objects {
            if let Some(row) = built.descriptors.get(&object.object_id) {
                object.metadata_blob = row.blob.clone();
                object.metadata_blob_sha256 = row.sha256.clone();
                object.metadata_plain_bytes = row.plain_bytes;
            }
        }
        for module in &mut common_modules {
            if let Some(row) = built.descriptors.get(&module.module_id) {
                module.metadata_blob = row.blob.clone();
                module.metadata_blob_sha256 = row.sha256.clone();
                module.metadata_plain_bytes = row.plain_bytes;
            }
        }
        let built_objects = built.objects.len();
        if let Some(delta) = delta.as_mut() {
            // Compare the final payload, including replacement descriptors.
            let compiled = built
                .descriptors
                .keys()
                .map(|id| id.to_lowercase())
                .collect::<std::collections::HashSet<_>>();
            let pending = |name: &str| pending_update_row(&args.database, name);
            let stored = prefetched_base_rows(&args.database);
            metadata_objects.retain_mut(|object| {
                delta.trim_object(&args.source_root, object, &compiled, &pending, stored)
            });
            common_modules.retain_mut(|module| {
                delta.trim_module(&args.source_root, module, &compiled, &pending, stored)
            });
            built.objects.retain_mut(|object| {
                built.new_ids.contains(&object.object_id)
                    || delta.trim_rebuilt(&args.source_root, object, stored)
            });
        }
        let compiled_descriptors = built.descriptors.len();
        let new_objects = built.new_ids.len();
        let mut built_files = built.built_files;
        built_files.truncate(60);
        let mut compiled_files = built.compiled_files;
        compiled_files.truncate(60);
        metadata_objects.extend(built.objects);
        if let Some(selection) = selection {
            selection.trim(
                &args.source_root,
                &mut metadata_objects,
                &mut common_modules,
            )?;
            let prefetched = PREFETCHED_BASE_ROWS
                .get()
                .filter(|(database, _)| database == &args.database)
                .map(|(_, rows)| rows);
            let aliases = BASE_ROW_ALIASES
                .get()
                .filter(|(database, _)| database == &args.database)
                .map(|(_, aliases)| aliases.clone())
                .unwrap_or_default();
            let target_names = prefetched.map(|rows| file_import_target_row_names(rows, &aliases));
            selection.refuse_removed_bodies(
                &args.source_root,
                target_names.as_deref(),
                &metadata_objects,
                &common_modules,
            )?;
        }
        let metadata_object_count = metadata_objects.len();
        let common_module_count = common_modules.len();
        ensure_unique_source_stage_ids(&metadata_objects, &common_modules)?;

        let changes = source_stage_change_ids(&metadata_objects, &common_modules);
        let versions_blob = fetch_classified_versions_blob(
            &sql,
            &args.database,
            &legacy_non_xml_compile_axes(),
            changes.len(),
        )?;
        let mut patched_versions =
            patch_versions_blob_bytes_allowing_additions(&versions_blob, &changes, true)?;

        // What leaves the configuration: the rows of the removed objects, and the
        // rows an online update of the target left pending, are listed in the
        // `deleted` row as the platform's own import lists them; the removed
        // names go from `versions`.
        let removal = if overriding {
            let names = override_stage::versions_names(&versions_blob)?;
            // A partial import (`--path-prefix`) is not a whole configuration: it
            // does not clear the pending online update.
            let dynamic = if args.path_prefix.is_empty() {
                override_stage::dynamic_update_rows(&sql, &args.database)?
            } else {
                Vec::new()
            };
            override_stage::removal(&names, &plan, dynamic)?
        } else {
            override_stage::removal(&[], &plan, Vec::new())?
        };
        if !removal.object_rows.is_empty() {
            patched_versions.blob = override_stage::drop_versions_entries(
                &patched_versions.blob,
                &removal.object_rows,
            )?;
            patched_versions.output_sha256 = hex_sha256(&patched_versions.blob);
        }
        let additions = StageAdditions {
            new_ids: built.new_ids,
            deleted_row: if removal.deleted.is_empty() {
                None
            } else {
                Some(override_stage::deleted_row(&removal.deleted)?)
            },
            deleted_names: removal.deleted,
        };
        let overrides = overriding.then(|| StageOverrides {
            built_objects,
            new_objects,
            compiled_descriptors,
            removed_rows: removal.object_rows.len(),
            deleted_names: additions.deleted_names.len(),
            built_files,
            compiled_files,
            differing_files: delta.as_ref().map_or(0, |delta| delta.stats.differing),
            objects_left_out: delta
                .as_ref()
                .map_or(0, |delta| delta.stats.objects_left_out),
            rows_left_out: delta.as_ref().map_or(0, |delta| delta.stats.rows_left_out),
            compare_seconds: delta.as_ref().map_or(0.0, |delta| delta.stats.seconds),
            all_rows_because: all_rows_because.clone(),
        });

        // The guard: the state this stage would leave, exported with the model and
        // compared with the tree, before anything is written.
        let slot_warnings = forms.warnings_for(|path| {
            selection.is_none()
                || metadata_objects
                    .iter()
                    .flat_map(|o| &o.body_rows)
                    .any(|row| row.path == args.source_root.join(path))
        });
        let verification = if let Some(stored_forms) = forms.staged_readback {
            let staged = bulk_stage_rows(
                &metadata_objects,
                &common_modules,
                &patched_versions.blob,
                &additions,
                false,
            );
            let verified = timed_stage_step("verify the staged state", || {
                let base_dir = std::env::var_os("IBCMD_RS_BASE_ROWS_DIR").map(PathBuf::from);
                stage_guard::verify_patch_stage(
                    if verify_sparse_patch {
                        stage_guard::StageKind::SparsePatch
                    } else {
                        stage_guard::StageKind::Patch
                    },
                    args,
                    stage_guard::state_base(
                        base_dir.as_deref(),
                        Some(&sql),
                        &args.database,
                        prefetched_base_rows(&args.database),
                    ),
                    &manifest,
                    original,
                    &staged,
                    (
                        &additions.deleted_names,
                        &plan.added,
                        stored_forms.into_inner().unwrap(),
                    ),
                )
            });
            match verified {
                Ok(mut verification) => {
                    merge_form_warnings(&mut verification.warnings, slot_warnings);
                    Some(verification)
                }
                Err(error) => {
                    // A row the target keeps that the tree says otherwise about (a link
                    // in a help page to an object the tree removed, say): the tree wins,
                    // and the rows of the objects that own the differing files are
                    // staged from it, once.
                    let widened = match (
                        delta.as_mut(),
                        error.downcast_ref::<stage_guard::StageRefused>(),
                    ) {
                        (Some(delta), Some(refused)) => delta.widen(refused.differences()),
                        _ => false,
                    };
                    if widened {
                        continue;
                    }
                    return Err(error);
                }
            }
        } else {
            for warning in slot_warnings {
                eprintln!("[WARN] {warning}");
            }
            None
        };
        break (
            metadata_objects,
            common_modules,
            metadata_object_count,
            common_module_count,
            patched_versions,
            additions,
            overrides,
            verification,
        );
    };

    let batch_size = args.batch_size.unwrap_or(500).max(1);
    let batches = if !args.per_row {
        Vec::new()
    } else {
        build_source_stage_batches(metadata_objects.clone(), common_modules.clone(), batch_size)
    };
    if capture_exact_stage
        && (batches.len() != 1 || batches.first().is_none_or(|batch| batch.row_count != 1))
    {
        bail!("the selected configuration module did not produce exactly one body");
    }
    // A script-only run changes nothing, so it measures nothing either.
    let before = if args.script_only {
        unqueried_storage_table_stats("ConfigSave")
    } else {
        storage_table_stats(&sql, &args.database, "ConfigSave")?
    };
    let mut scripts = Vec::with_capacity(batches.len().max(2));
    let mut running_rows = 0usize;
    let mut after = before.clone();
    let mut exact_stage = None;

    if !args.per_row {
        scripts = stage_source_rows_bulk(
            args,
            &sql,
            &metadata_objects,
            &common_modules,
            &patched_versions.blob,
            &additions,
            snapshot,
        )?;
        if !args.script_only {
            after = storage_table_stats(&sql, &args.database, "ConfigSave")?;
        }
    }

    let batch_reports = source_stage_batch_reports(&batches);
    for (index, batch) in batches.iter().enumerate() {
        let script = batch_stage_script_path(
            args.script_output.as_ref(),
            &args.database,
            "source_objects",
            index,
        );
        if let Some(parent) = script.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
        let batch_report = &batch_reports[index];
        running_rows += batch.row_count;
        debug_assert_eq!(running_rows, batch_report.running_staged_rows);
        let stable_rows = match (exact_stage_guard, batch_report.include_stable_rows) {
            (Some(guard), _) => StableStageRows::CopyAndCapture(guard),
            (None, true) => StableStageRows::Copy,
            (None, false) => StableStageRows::Skip,
        };
        let statements = build_stage_source_objects_sql(
            &args.database,
            &batch.metadata_objects,
            &batch.common_modules,
            &patched_versions.blob,
            stable_rows,
            batch_report.include_versions_row,
            batch_report.expected_total_rows,
        );
        fs::write(&script, &statements)
            .with_context(|| format!("failed to write {}", script.display()))?;
        if capture_exact_stage {
            exact_stage = Some(read_committed_configuration_module_stage(
                &sql,
                &statements,
            )?);
            after = storage_table_stats(&sql, &args.database, "ConfigSave")?;
        } else if !args.script_only {
            run_sql_file(&sql, &script)?;
            after = storage_table_stats(&sql, &args.database, "ConfigSave")?;
        }
        scripts.push(script);
    }

    let script = scripts.last().cloned().unwrap_or_else(|| {
        args.script_output.clone().unwrap_or_else(|| {
            default_stage_script_path(
                &args.database,
                &format!(
                    "source_objects_{}_{}",
                    metadata_object_count, common_module_count
                ),
            )
        })
    });
    let metadata_objects = metadata_objects
        .into_iter()
        .map(staged_metadata_object_report)
        .collect();
    let common_modules = common_modules
        .into_iter()
        .map(|module| StagedCommonModuleObjectReport {
            module_id: module.module_id,
            module_body_id: module.module_body_id,
            xml: module.xml,
            text: module.text,
            properties: module.properties,
            metadata_plain_bytes: module.metadata_plain_bytes,
            metadata_blob: GeneratedBlobReport {
                bytes: module.metadata_blob.len(),
                sha256: module.metadata_blob_sha256,
            },
            text_bytes: module.text_bytes,
            module_blob: GeneratedBlobReport {
                bytes: module.module_blob.len(),
                sha256: module.module_blob_sha256,
            },
        })
        .collect();

    Ok(StageSourceObjectsReport {
        database: args.database.clone(),
        source_version: args
            .source_version
            .map(|version| version.as_str().to_string()),
        metadata_objects,
        common_modules,
        scripts,
        script,
        before,
        after,
        versions_blob: GeneratedBlobReport {
            bytes: patched_versions.blob.len(),
            sha256: patched_versions.output_sha256,
        },
        expected_stage: None,
        version_replacements: patched_versions.replacements,
        verification,
        overrides,
        exact_stage,
    })
}

fn read_committed_configuration_module_stage(
    sql: &SqlExec,
    statements: &str,
) -> Result<ExactSourceStageReceipt> {
    let SqlBackend::Client(client) = sql.backend() else {
        bail!("the selected configuration module requires the built-in SQL client");
    };
    let rows = client.query_rows(statements, &[])?;
    if rows.len() != 4 {
        bail!("the selected configuration module stage receipt must contain four rows");
    }
    let session_id = rows[0].i64(7)?;
    let rows = rows
        .into_iter()
        .map(|row| {
            anyhow::ensure!(
                row.i64(7)? == session_id,
                "the exact stage receipt mixed SQL sessions"
            );
            Ok(crate::mssql_main_activation::MainStorageRow {
                file_name: row.text(0)?.to_owned(),
                part_no: row.i64(1)?.try_into()?,
                attributes: row.i64(2)?.try_into()?,
                creation: row.text(3)?.to_owned(),
                modified: row.text(4)?.to_owned(),
                data_size: row.i64(5)?.try_into()?,
                binary_data: row.binary(6)?.to_owned(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(ExactSourceStageReceipt { rows, session_id })
}

pub fn stage_exchange_plan_object(
    args: &MssqlStageExchangePlanObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

fn integrated_single_xml_metadata_stage_args(
    server: &str,
    database: &str,
    xml: &Path,
    source_root: Option<PathBuf>,
    backend: &crate::cli::StageSqlOptions,
    replace_config_save: bool,
    allow_non_lab: bool,
    script_output: Option<PathBuf>,
) -> MssqlStageMetadataObjectsArgs {
    MssqlStageMetadataObjectsArgs {
        server: server.to_string(),
        sql_user: None,
        sql_pwd: None,
        sql_pwd_env: "IBCMD_DB_PSW".to_string(),
        database: database.to_string(),
        xmls: vec![xml.to_path_buf()],
        source_root,
        backend: backend.clone(),
        replace_config_save,
        allow_non_lab,
        script_output,
    }
}

fn is_root_metadata_xml(path: &str) -> bool {
    let lower = path.replace('\\', "/").to_ascii_lowercase();
    if !lower.ends_with(".xml") {
        return false;
    }
    let parts = lower.split('/').collect::<Vec<_>>();
    parts.len() == 2 && is_stage_root_metadata_collection(parts[0])
}

/// The root folders whose objects a patch stage prepares: the model's table of root families and the
/// 8.5 palette colors (`source::is_metadata_collection`), less the common modules, which have a path of
/// their own (`prepare_common_module_object_stage`). It was a hand-written list that lacked the 8.5
/// `PaletteColors` and `ExternalDataSources` (#419).
fn is_stage_root_metadata_collection(value: &str) -> bool {
    value != "commonmodules" && crate::source::is_metadata_collection(value)
}

fn is_template_metadata_xml(path: &str) -> bool {
    let lower = path.replace('\\', "/").to_ascii_lowercase();
    if !lower.ends_with(".xml") || lower.contains("/ext/") {
        return false;
    }
    let parts = lower.split('/').collect::<Vec<_>>();
    parts.len() >= 4 && parts[parts.len() - 2] == "templates"
}

fn is_form_metadata_xml(path: &str) -> bool {
    let lower = path.replace('\\', "/").to_ascii_lowercase();
    if !lower.ends_with(".xml") || lower.contains("/ext/") {
        return false;
    }
    let parts = lower.split('/').collect::<Vec<_>>();
    parts.len() >= 4 && parts[parts.len() - 2] == "forms"
}

fn is_stage_metadata_xml(path: &str) -> bool {
    is_configuration_metadata_xml(path)
        || is_root_metadata_xml(path)
        || is_nested_subsystem_xml(path)
        || is_template_metadata_xml(path)
        || is_form_metadata_xml(path)
        || is_recalculation_metadata_xml(path)
}

fn is_recalculation_metadata_xml(path: &str) -> bool {
    let path = path.replace('\\', "/");
    let parts: Vec<_> = path.split('/').collect();
    matches!(parts.as_slice(), [registers, _, recalculations, file]
        if registers.eq_ignore_ascii_case("CalculationRegisters")
            && recalculations.eq_ignore_ascii_case("Recalculations")
            && Path::new(file).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("xml")))
}

/// The folder of subsystems, at the root and inside a subsystem.
const SUBSYSTEMS_FOLDER: &str = "subsystems";

/// A subsystem of a subsystem (`Subsystems/A/Subsystems/B.xml`, any depth):
/// a metadata object of its own row, which the patch stage compiles like a
/// root one (#417: an edit of a nested subsystem's content had no entry).
fn is_nested_subsystem_xml(path: &str) -> bool {
    let lower = path.replace('\\', "/").to_ascii_lowercase();
    let parts = lower.split('/').collect::<Vec<_>>();
    lower.ends_with(".xml")
        && parts.len() >= 4
        && parts.len() % 2 == 0
        && parts
            .iter()
            .step_by(2)
            .all(|segment| *segment == SUBSYSTEMS_FOLDER)
}

fn is_configuration_metadata_xml(path: &str) -> bool {
    path.replace('\\', "/")
        .eq_ignore_ascii_case("Configuration.xml")
}

fn is_root_common_module_xml(path: &str) -> bool {
    let lower = path.replace('\\', "/").to_ascii_lowercase();
    if !lower.ends_with(".xml") {
        return false;
    }
    let parts = lower.split('/').collect::<Vec<_>>();
    parts.len() == 2 && parts[0] == "commonmodules"
}

pub fn stage_business_process_object(
    args: &MssqlStageBusinessProcessObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_document_journal_object(
    args: &MssqlStageDocumentJournalObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_report_object(
    args: &MssqlStageReportObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_data_processor_object(
    args: &MssqlStageDataProcessorObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_catalog_object(
    args: &MssqlStageCatalogObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_information_register_object(
    args: &MssqlStageInformationRegisterObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_scheduled_job_object(
    args: &MssqlStageScheduledJobObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_xdtopackage_object(
    args: &MssqlStageXdtopackageObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_role_object(args: &MssqlStageRoleObjectArgs) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_constant_object(
    args: &MssqlStageConstantObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_defined_type_object(
    args: &MssqlStageDefinedTypeObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_session_parameter_object(
    args: &MssqlStageSessionParameterObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_settings_storage_object(
    args: &MssqlStageSettingsStorageObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_functional_option_object(
    args: &MssqlStageFunctionalOptionObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_functional_options_parameter_object(
    args: &MssqlStageFunctionalOptionsParameterObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_event_subscription_object(
    args: &MssqlStageEventSubscriptionObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_http_service_object(
    args: &MssqlStageHTTPServiceObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_web_service_object(
    args: &MssqlStageWebServiceObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_common_attribute_object(
    args: &MssqlStageCommonAttributeObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_language_object(
    args: &MssqlStageLanguageObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_style_item_object(
    args: &MssqlStageStyleItemObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

macro_rules! passthrough_metadata_stage {
    ($fn_name:ident, $args_ty:ty) => {
        pub fn $fn_name(args: &$args_ty) -> Result<StageMetadataObjectsReport> {
            let metadata_args = integrated_single_xml_metadata_stage_args(
                &args.server,
                &args.database,
                &args.xml,
                args.source_root.clone(),
                &args.backend,
                args.replace_config_save,
                args.allow_non_lab,
                args.script_output.clone(),
            );
            stage_metadata_objects(&metadata_args)
        }
    };
}

passthrough_metadata_stage!(stage_style_object, MssqlStageStyleObjectArgs);
passthrough_metadata_stage!(stage_bot_object, MssqlStageBotObjectArgs);
passthrough_metadata_stage!(
    stage_document_numerator_object,
    MssqlStageDocumentNumeratorObjectArgs
);
passthrough_metadata_stage!(
    stage_integration_service_object,
    MssqlStageIntegrationServiceObjectArgs
);
passthrough_metadata_stage!(stage_sequence_object, MssqlStageSequenceObjectArgs);
passthrough_metadata_stage!(stage_ws_reference_object, MssqlStageWSReferenceObjectArgs);

pub fn stage_task_object(args: &MssqlStageTaskObjectArgs) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_subsystem_object(
    args: &MssqlStageSubsystemObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_command_group_object(
    args: &MssqlStageCommandGroupObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_enum_object(args: &MssqlStageEnumObjectArgs) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_document_object(
    args: &MssqlStageDocumentObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_filter_criteria_object(
    args: &MssqlStageFilterCriteriaObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_accounting_register_object(
    args: &MssqlStageAccountingRegisterObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_accumulation_register_object(
    args: &MssqlStageAccumulationRegisterObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_calculation_register_object(
    args: &MssqlStageCalculationRegisterObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_chart_of_characteristic_types_object(
    args: &MssqlStageChartOfCharacteristicTypesObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_chart_of_accounts_object(
    args: &MssqlStageChartOfAccountsObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_chart_of_calculation_types_object(
    args: &MssqlStageChartOfCalculationTypesObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_chart_of_calculation_registers_object(
    args: &MssqlStageChartOfCalculationRegistersObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_common_command_object(
    args: &MssqlStageCommonCommandObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_common_form_object(
    args: &MssqlStageCommonFormObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_common_picture_object(
    args: &MssqlStageCommonPictureObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

pub fn stage_common_template_object(
    args: &MssqlStageCommonTemplateObjectArgs,
) -> Result<StageMetadataObjectsReport> {
    let metadata_args = integrated_single_xml_metadata_stage_args(
        &args.server,
        &args.database,
        &args.xml,
        args.source_root.clone(),
        &args.backend,
        args.replace_config_save,
        args.allow_non_lab,
        args.script_output.clone(),
    );
    stage_metadata_objects(&metadata_args)
}

fn read_stage_source(
    source: Option<&MetadataSourceContext>,
    path: &Path,
) -> std::io::Result<crate::module_blob::SourceBytes> {
    match source {
        Some(source) => source.read_source(path),
        None => fs::read(path).map(crate::module_blob::SourceBytes::Owned),
    }
}

fn prepare_metadata_object_stage(
    sql: &SqlExec,
    database: &str,
    xml_path: PathBuf,
    source: Option<&MetadataSourceContext>,
) -> Result<PreparedMetadataObjectStage> {
    prepare_metadata_object_stage_for_files(sql, database, xml_path, source, None, None)
}

fn prepare_metadata_object_stage_for_files(
    sql: &SqlExec,
    database: &str,
    xml_path: PathBuf,
    source: Option<&MetadataSourceContext>,
    selection: Option<(&Path, &files_stage::FilesSelection)>,
    forms: Option<&FormImports>,
) -> Result<PreparedMetadataObjectStage> {
    let xml = read_stage_source(source, &xml_path)
        .with_context(|| format!("failed to read XML {}", xml_path.display()))?;
    let axes = mssql_compile_axes_from_metadata_xml(&xml)?;
    let properties = parse_simple_metadata_xml_properties(&xml)?;
    let object_id = properties.uuid.clone();
    let dependency = compile_mssql_source(
        &axes,
        &object_id,
        &xml_path.to_string_lossy(),
        SourcePayload::MetadataXml { xml: &xml },
    )?;
    let required = required_base_key(&dependency, "metadata XML")?;
    let base_metadata_blob = fetch_config_blob(sql, database, required.as_str())?;
    let template = matches!(properties.kind.as_str(), "Template" | "CommonTemplate");
    if template {
        crate::compiler::bodies::mxl_native::inflate_template_patch(&base_metadata_blob)?;
    }
    let mut packed_metadata = compile_or_patch_descriptor_blob(&base_metadata_blob, &xml, source)?;
    if template {
        packed_metadata.blob =
            crate::compiler::bodies::mxl_native::preserve_identical_template_blob(
                &base_metadata_blob,
                &packed_metadata.blob,
            )?;
        packed_metadata.output_sha256 = hex_sha256(&packed_metadata.blob);
    }
    if packed_metadata.properties.uuid != object_id {
        return Err(anyhow!(
            "XML metadata uuid {} changed while packing {}",
            packed_metadata.properties.uuid,
            object_id
        ));
    }
    let body_files = selection
        .map(|(root, selection)| selection.measured_body_files(root, &xml_path))
        .transpose()?
        .flatten();
    let body_rows = if let Some(files) = body_files {
        let root = selection.expect("body files belong to a selection").0;
        if template {
            prepare_metadata_kind_body_rows(
                sql,
                database,
                &xml_path,
                &xml,
                &packed_metadata.properties,
                source,
                &axes,
                None,
            )?
        } else {
            // The native module roles are independently compiled. No help,
            // predefined, interface or other module body is read or rewritten.
            prepare_measured_selected_module_rows_with_source(
                root,
                &files,
                &properties,
                &xml,
                &axes,
                source,
            )?
        }
    } else {
        prepare_metadata_body_rows(
            sql,
            database,
            &xml_path,
            &xml,
            &packed_metadata.properties,
            source,
            &axes,
            forms,
        )?
    };

    Ok(PreparedMetadataObjectStage {
        object_id,
        kind: packed_metadata.properties.kind.clone(),
        xml: xml_path,
        properties: packed_metadata.properties,
        metadata_plain_bytes: packed_metadata.plain_bytes,
        metadata_blob: packed_metadata.blob,
        metadata_blob_sha256: packed_metadata.output_sha256,
        body_rows,
    })
}

#[cfg(test)]
fn prepare_measured_selected_module_rows(
    root: &Path,
    files: &[String],
    properties: &SimpleMetadataXmlProperties,
    axes: &CompileAxes,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    prepare_measured_selected_module_rows_with_source(root, files, properties, &[], axes, None)
}

fn prepare_measured_selected_module_rows_with_source(
    root: &Path,
    files: &[String],
    properties: &SimpleMetadataXmlProperties,
    descriptor: &[u8],
    axes: &CompileAxes,
    source: Option<&MetadataSourceContext>,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    let registry = crate::compiler::families::assets::SourceAssetRegistry;
    let owner = if properties.kind == "Configuration" {
        configuration_asset_owner_uuid_in_xml(std::str::from_utf8(descriptor)?)
            .context("configuration module group is missing or ambiguous")?
    } else {
        properties.uuid.clone()
    };
    files
        .iter()
        .map(|file| {
            anyhow::ensure!(
                crate::mssql_source_change::measured_main_source_path(file),
                "selected module path has no measured lifetime cohort"
            );
            let relative = if properties.kind == "Configuration" {
                file.strip_prefix("Ext/")
            } else {
                file.split_once("/Ext/").map(|(_, relative)| relative)
            }
            .context("selected module has no Ext boundary for its owner")?;
            let asset = format!("Ext/{relative}");
            let route = registry
                .route_by_relative_path(&properties.kind, &asset)
                .ok_or_else(|| anyhow!("selected module has no exact owner storage route"))?;
            anyhow::ensure!(
                route.codec() == crate::compiler::families::assets::SourceAssetCodec::Module,
                "selected metadata body is not an independently measured module"
            );
            let path = root.join(file.split('/').collect::<PathBuf>());
            let body_id = format!("{owner}{}", route.suffix());
            let packed = pack_module_body_source_with_source(&path, &body_id, axes, source)?;
            Ok(PreparedMetadataBodyStage {
                body_id,
                path,
                blob: packed.blob,
                blob_sha256: packed.output_sha256,
            })
        })
        .collect()
}

/// The writers `prepare_metadata_body_rows` runs, in its order: the kind's
/// own body, then help, object modules, nested command modules, command
/// interface and additional indexes. A base-free stage runs them one by one
/// to keep one family's failure from hiding the others' rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MetadataBodyFamily {
    KindBody,
    Help,
    ObjectModules,
    NestedCommandModules,
    CommandInterface,
    AdditionalIndexes,
}

impl MetadataBodyFamily {
    const ALL: [Self; 6] = [
        Self::KindBody,
        Self::Help,
        Self::ObjectModules,
        Self::NestedCommandModules,
        Self::CommandInterface,
        Self::AdditionalIndexes,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::KindBody => "kind body",
            Self::Help => "help",
            Self::ObjectModules => "object modules",
            Self::NestedCommandModules => "nested command modules",
            Self::CommandInterface => "command interface",
            Self::AdditionalIndexes => "additional indexes",
        }
    }
}

fn prepare_metadata_body_rows(
    sql: &SqlExec,
    database: &str,
    xml_path: &Path,
    xml: &[u8],
    properties: &SimpleMetadataXmlProperties,
    source: Option<&MetadataSourceContext>,
    axes: &CompileAxes,
    forms: Option<&FormImports>,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    let mut rows = Vec::new();
    for family in MetadataBodyFamily::ALL {
        let family_rows = prepare_metadata_body_family(
            family,
            sql,
            database,
            xml_path,
            xml,
            properties,
            source,
            axes,
            forms.map(FormWarnings::Patch),
        );
        match family_rows {
            Ok(family_rows) => rows.extend(family_rows),
            // An offline compile (`cf load`) takes only the rows of the files
            // the tree edited: a body it could not compile is kept from the
            // base, and one the edit needed is missed by name there.
            Err(error) if offline_compile::active() => {
                offline_compile::note_skipped(format!(
                    "{} {}: {error:#}",
                    xml_path.display(),
                    family.label()
                ));
            }
            Err(error) => return Err(error),
        }
    }
    Ok(rows)
}

enum FormWarnings<'a> {
    Bootstrap(empty_stage::BootstrapWarnings<'a>),
    Patch(&'a FormImports),
}

fn prepare_metadata_body_family(
    family: MetadataBodyFamily,
    sql: &SqlExec,
    database: &str,
    xml_path: &Path,
    xml: &[u8],
    properties: &SimpleMetadataXmlProperties,
    source: Option<&MetadataSourceContext>,
    axes: &CompileAxes,
    warnings: Option<FormWarnings<'_>>,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    match family {
        MetadataBodyFamily::KindBody => prepare_metadata_kind_body_rows(
            sql, database, xml_path, xml, properties, source, axes, warnings,
        ),
        MetadataBodyFamily::Help => {
            prepare_object_help_body_row(sql, database, xml_path, properties, source)
        }
        MetadataBodyFamily::ObjectModules => prepare_object_module_body_rows_with_source(
            sql, database, xml_path, properties, axes, source,
        ),
        MetadataBodyFamily::NestedCommandModules => {
            prepare_nested_command_module_body_rows(sql, database, xml_path, xml, properties, axes)
        }
        MetadataBodyFamily::CommandInterface => {
            prepare_command_interface_body_row(sql, database, xml_path, properties, source, axes)
        }
        MetadataBodyFamily::AdditionalIndexes => {
            prepare_additional_indexes_body_row(sql, database, xml_path, properties, axes)
        }
    }
}

fn prepare_metadata_kind_body_rows(
    sql: &SqlExec,
    database: &str,
    xml_path: &Path,
    xml: &[u8],
    properties: &SimpleMetadataXmlProperties,
    source: Option<&MetadataSourceContext>,
    axes: &CompileAxes,
    warnings: Option<FormWarnings<'_>>,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    match properties.kind.as_str() {
        "Style" => prepare_style_body_row(sql, database, xml_path, properties, source),
        "ScheduledJob" => prepare_scheduled_job_body_row(sql, database, xml_path, properties),
        "XDTOPackage" => prepare_raw_deflated_body_row(
            sql,
            database,
            infer_xdto_package_body_path(xml_path),
            properties,
            "XDTOPackage body",
            axes,
        ),
        "Interface" => prepare_raw_deflated_body_row(
            sql,
            database,
            infer_interface_body_path(xml_path),
            properties,
            "Interface body",
            axes,
        ),
        "WSReference" => prepare_ws_reference_body_row(xml_path, properties),
        "CommonTemplate" | "Template" => {
            prepare_template_body_row(sql, database, xml_path, xml, properties, source, axes)
        }
        "CommonPicture" => prepare_common_picture_body_row(sql, database, xml_path, properties),
        "Configuration" => {
            prepare_configuration_asset_body_rows(sql, database, xml_path, properties, source, axes)
        }
        "BusinessProcess" => {
            prepare_business_process_flowchart_body_row(sql, database, xml_path, properties, axes)
        }
        "Catalog" | "ChartOfCharacteristicTypes" => {
            prepare_predefined_data_body_row(sql, database, xml_path, properties, axes)
        }
        "ExchangePlan" => {
            prepare_exchange_plan_content_body_row(sql, database, xml_path, properties, source)
        }
        "Form" | "CommonForm" => prepare_form_body_row(
            sql, database, xml_path, xml, properties, source, axes, warnings,
        ),
        "Role" => prepare_role_rights_body_row(sql, database, xml_path, properties, source, axes),
        _ => Ok(Vec::new()),
    }
}

fn prepare_additional_indexes_body_row(
    _sql: &SqlExec,
    _database: &str,
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
    axes: &CompileAxes,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    let body_path = infer_additional_indexes_body_path(xml_path);
    if !source_listing::exists(&body_path) {
        return Ok(Vec::new());
    }
    let (body_id, mapping) = match additional_indexes_body_suffix(&properties.kind) {
        Some(suffix) => (
            format!("{}.{}", properties.uuid, suffix),
            AdditionalIndexesMapping::Confirmed,
        ),
        None => (
            format!("{}.<unmapped>", properties.uuid),
            AdditionalIndexesMapping::Unmapped,
        ),
    };
    let bytes = fs::read(&body_path)
        .with_context(|| format!("failed to read AdditionalIndexes {}", body_path.display()))?;
    if matches!(mapping, AdditionalIndexesMapping::Confirmed) {
        // The platform stores brace text, not the XML: compile it.
        let owner_xml =
            fs::read(xml_path).with_context(|| format!("failed to read {}", xml_path.display()))?;
        let blob = crate::module_blob::pack_additional_indexes_blob_from_xml(
            &bytes,
            &owner_xml,
            &properties.kind,
            &properties.name,
            &properties.uuid,
        )
        .with_context(|| {
            format!(
                "failed to compile AdditionalIndexes {}",
                body_path.display()
            )
        })?;
        return Ok(vec![PreparedMetadataBodyStage {
            body_id,
            path: body_path,
            blob_sha256: hex_sha256(&blob),
            blob,
        }]);
    }
    let entry = compile_mssql_source(
        axes,
        &body_id,
        &body_path.to_string_lossy(),
        SourcePayload::AdditionalIndexes {
            bytes: &bytes,
            mapping,
        },
    )?;
    Ok(vec![compiled_entry_body(
        entry,
        body_path,
        "AdditionalIndexes",
    )?])
}

fn additional_indexes_body_suffix(kind: &str) -> Option<&'static str> {
    ibcmd_schema::metadata_child_storage_facts::additional_indexes_body_suffix(kind)
}

fn prepare_style_body_row(
    _sql: &SqlExec,
    _database: &str,
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
    source: Option<&MetadataSourceContext>,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    let body_path = infer_style_body_path(xml_path);
    if !source_listing::exists(&body_path) {
        return Ok(Vec::new());
    }
    let source = source.ok_or_else(|| {
        anyhow!(
            "source root is required to stage Style body {}",
            body_path.display()
        )
    })?;
    let body_id = format!("{}.0", properties.uuid);
    let xml = fs::read(&body_path)
        .with_context(|| format!("failed to read Style body XML {}", body_path.display()))?;
    let packed = pack_style_body_blob_from_xml(&xml, Some(source))
        .with_context(|| format!("failed to pack Style body {}", body_path.display()))?;
    Ok(vec![PreparedMetadataBodyStage {
        body_id,
        path: body_path,
        blob: packed.blob,
        blob_sha256: packed.output_sha256,
    }])
}

fn prepare_scheduled_job_body_row(
    _sql: &SqlExec,
    _database: &str,
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    let body_path = infer_scheduled_job_schedule_path(xml_path);
    if !source_listing::exists(&body_path) {
        return Ok(Vec::new());
    }
    let body_id = format!("{}.0", properties.uuid);
    let xml = fs::read(&body_path)
        .with_context(|| format!("failed to read JobSchedule XML {}", body_path.display()))?;
    let packed = pack_schedule_blob_from_xml(&xml)
        .with_context(|| format!("failed to pack JobSchedule {}", body_path.display()))?;
    Ok(vec![PreparedMetadataBodyStage {
        body_id,
        path: body_path,
        blob: packed.blob,
        blob_sha256: packed.output_sha256,
    }])
}

/// A `WSReference` body is a Format15 container, not the bare WSDL: a
/// `0.wsdl` member holding `Ext/WSDefinition.xml` without its BOM, then every
/// other file of `Ext` (the imported schemas) under its own name, in name
/// order -- the four ERP УХ references store exactly that
/// (`WSСборОтчетностиРосстата`: `0.wsdl`, `1.xsd` ... `4.xsd`, each member
/// byte-equal to its file). The exporter refuses anything else.
fn prepare_ws_reference_body_row(
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    use crate::v8_container::{V8Element, build_v8_container, make_v8_element_header};
    let body_path = infer_ws_reference_definition_path(xml_path);
    if !source_listing::exists(&body_path) {
        return Ok(Vec::new());
    }
    let definition = fs::read(&body_path).with_context(|| {
        format!(
            "failed to read WSReference definition {}",
            body_path.display()
        )
    })?;
    let definition = definition
        .strip_prefix(b"\xEF\xBB\xBF")
        .unwrap_or(&definition)
        .to_vec();
    let mut elements = vec![V8Element {
        name: "0.wsdl".to_string(),
        header: make_v8_element_header("0.wsdl"),
        data: definition,
    }];
    let ext = body_path.parent().ok_or_else(|| {
        anyhow!(
            "WSReference definition has no folder: {}",
            body_path.display()
        )
    })?;
    let mut imports = fs::read_dir(ext)
        .with_context(|| format!("failed to list {}", ext.display()))?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| source_listing::is_file(path) && path != &body_path)
        .collect::<Vec<_>>();
    imports.sort();
    for path in imports {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| anyhow!("WSReference import has no UTF-8 name: {}", path.display()))?
            .to_string();
        let data = fs::read(&path)
            .with_context(|| format!("failed to read WSReference import {}", path.display()))?;
        elements.push(V8Element {
            header: make_v8_element_header(&name),
            name,
            data,
        });
    }
    let container = build_v8_container(&elements).with_context(|| {
        format!(
            "failed to build WSReference container {}",
            body_path.display()
        )
    })?;
    let packed = crate::module_blob::pack_raw_deflated_blob_from_bytes(&container)?;
    Ok(vec![PreparedMetadataBodyStage {
        body_id: format!("{}.0", properties.uuid),
        path: body_path,
        blob: packed.blob,
        blob_sha256: packed.output_sha256,
    }])
}

fn prepare_raw_deflated_body_row(
    _sql: &SqlExec,
    _database: &str,
    body_path: PathBuf,
    properties: &SimpleMetadataXmlProperties,
    label: &str,
    axes: &CompileAxes,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    if !source_listing::exists(&body_path) {
        return Ok(Vec::new());
    }
    let body_id = format!("{}.0", properties.uuid);
    let bytes = fs::read(&body_path)
        .with_context(|| format!("failed to read {label} {}", body_path.display()))?;
    let entry = compile_mssql_source(
        axes,
        &body_id,
        &body_path.to_string_lossy(),
        SourcePayload::RawDeflated { bytes: &bytes },
    )?;
    Ok(vec![compiled_entry_body(entry, body_path, label)?])
}

// New descriptors bypass the patch loop and are compiled without target rows.
// Existing templates get their body check only if the delta selects them.
fn metadata_patch_candidates(
    sql: &SqlExec,
    database: &str,
    root: &Path,
    source: &MetadataSourceContext,
    plan: &override_stage::Plan,
    descriptors: Vec<PathBuf>,
) -> Result<Vec<PathBuf>> {
    let (added, candidates): (Vec<_>, Vec<_>) = descriptors
        .into_iter()
        .partition(|xml| plan.is_added(&source_relative_path(root, xml)));
    check_active_document_targets(sql, database, &added, Some(source))?;
    Ok(candidates)
}

fn check_active_document_targets(
    sql: &SqlExec,
    database: &str,
    descriptors: &[PathBuf],
    source: Option<&MetadataSourceContext>,
) -> Result<()> {
    for path in descriptors {
        let folder = path
            .parent()
            .and_then(Path::file_name)
            .and_then(|s| s.to_str());
        if !folder.is_some_and(|s| {
            s.eq_ignore_ascii_case("Templates") || s.eq_ignore_ascii_case("CommonTemplates")
        }) {
            continue;
        }
        let xml = read_stage_source(source, path)?;
        if parse_template_type_from_xml(&xml)?.as_deref() != Some("ActiveDocument") {
            continue;
        }
        let properties = parse_simple_metadata_xml_properties(&xml)?;
        if !is_bodyless_active_document(path, &xml, "ActiveDocument", source, false)? {
            bail!(
                "unsupported Template body: ActiveDocument {} requires a 2.20 declaration without companion files",
                properties.uuid
            );
        }
        ensure_active_document_target_empty(sql, database, &properties.uuid)?;
    }
    Ok(())
}

fn ensure_active_document_target_empty(sql: &SqlExec, database: &str, uuid: &str) -> Result<()> {
    let body = format!("{uuid}.0");
    if read_config_blob(sql, database, &body)
        .with_context(|| format!("cannot check target ActiveDocument body {body}"))?
        .is_some()
    {
        bail!("cannot import a declaration-only ActiveDocument over existing target body {body}");
    }
    Ok(())
}

fn prepare_template_body_row(
    sql: &SqlExec,
    database: &str,
    xml_path: &Path,
    xml: &[u8],
    properties: &SimpleMetadataXmlProperties,
    source: Option<&MetadataSourceContext>,
    axes: &CompileAxes,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    let Some(template_type) = parse_template_type_from_xml(xml)? else {
        return Ok(Vec::new());
    };
    ensure_template_axes(axes)?;
    if is_bodyless_active_document(xml_path, xml, &template_type, source, base_free(sql))? {
        if !base_free(sql) {
            ensure_active_document_target_empty(sql, database, &properties.uuid)?;
        }
        return Ok(Vec::new());
    }
    let kind = TemplateKind::parse(&template_type)
        .map_err(|error| anyhow!("unsupported Template body: {error}"))?;
    match kind {
        // Every ERP УХ graphical schema template (64) is stored in the
        // business-process flowchart grammar with its pictures inline, which
        // the XML alone cannot give back (38 of them lost their Items
        // pictures). Until that grammar has a base-free writer, patch the
        // target's own row the way a business-process flowchart is loaded;
        // a target without such a row gets the XML.
        TemplateKind::GraphicalSchema => {
            let Some(body_path) = infer_raw_deflated_template_body_path(xml_path, kind.as_str())
            else {
                return Ok(Vec::new());
            };
            let body_id = format!("{}.0", properties.uuid);
            let base = fetch_config_blob(sql, database, &body_id).ok();
            let brace_base = base.filter(|blob| {
                crate::compiler::families::native::inflate(blob).is_ok_and(|plain| {
                    let text = String::from_utf8_lossy(&plain);
                    text.trim_start_matches('\u{feff}')
                        .trim_start()
                        .starts_with("{5,")
                })
            });
            if let Some(base) = brace_base {
                let xml = fs::read(&body_path).with_context(|| {
                    format!(
                        "failed to read GraphicalSchema Template {}",
                        body_path.display()
                    )
                })?;
                let packed = pack_business_process_flowchart_blob_from_xml(&base, &xml)
                    .with_context(|| {
                        format!(
                            "failed to pack GraphicalSchema Template {}",
                            body_path.display()
                        )
                    })?;
                return Ok(vec![PreparedMetadataBodyStage {
                    body_id,
                    path: body_path,
                    blob: packed.blob,
                    blob_sha256: packed.output_sha256,
                }]);
            }
            prepare_raw_template_body_row(body_path, properties, kind, source)
        }
        TemplateKind::DataCompositionAppearanceTemplate
        | TemplateKind::DataCompositionSchema
        | TemplateKind::GeographicalSchema
        | TemplateKind::TextDocument => {
            let Some(body_path) = infer_raw_deflated_template_body_path(xml_path, kind.as_str())
            else {
                return Ok(Vec::new());
            };
            prepare_raw_template_body_row(body_path, properties, kind, source)
        }
        TemplateKind::HtmlDocument => {
            prepare_html_template_body_row(sql, database, xml_path, properties, source, axes)
        }
        // Diagnostic switch for a real load while the spreadsheet writer's
        // bodies are not yet platform-readable (native ibcmd refuses them):
        // stage nothing, so the target keeps its own row for the body.
        TemplateKind::SpreadsheetDocument
            if std::env::var_os("IBCMD_RS_STAGE_SKIP_SPREADSHEET_TEMPLATES").is_some() =>
        {
            Ok(Vec::new())
        }
        TemplateKind::SpreadsheetDocument => {
            prepare_spreadsheet_template_body_row(sql, database, xml_path, properties, source, axes)
        }
        TemplateKind::AddIn | TemplateKind::BinaryData => {
            prepare_binary_template_body_row(sql, database, xml_path, properties, kind, axes)
        }
    }
}

fn ensure_template_axes(axes: &CompileAxes) -> Result<()> {
    if let Some(reason) = crate::compiler::unsupported_axes_reason(axes) {
        Err(anyhow!("unsupported Template body: {reason}"))
    } else {
        Ok(())
    }
}

pub(crate) fn prepare_dcs_template_source<'a>(
    body_path: &Path,
    bytes: &'a [u8],
    source: Option<&MetadataSourceContext>,
) -> Result<std::borrow::Cow<'a, [u8]>> {
    let prepared = ibcmd_compiler::compiler::bodies::dcs_2_21::store_absolute_png_values(
        std::str::from_utf8(&bytes).context("DCS Template XML is not UTF-8")?,
        || {
            let png = body_path
                .with_extension("")
                .join(ibcmd_schema::DCS_PICTURE_PNG_FILE);
            Ok(read_stage_source(source, &png)
                .with_context(|| format!("failed to read DCS picture companion {}", png.display()))?
                .into_vec())
        },
    )?;
    Ok(prepared
        .map(|s| std::borrow::Cow::Owned(s.into_bytes()))
        .unwrap_or(std::borrow::Cow::Borrowed(bytes)))
}

pub(crate) fn compile_dcs_template_file(
    body_path: &Path,
    bytes: &[u8],
    source: Option<&MetadataSourceContext>,
) -> Result<Vec<u8>> {
    let prepared = prepare_dcs_template_source(body_path, bytes, source)?;
    Ok(compile_dcs_template_body(&prepared, source)?)
}

fn prepare_raw_template_body_row(
    body_path: PathBuf,
    properties: &SimpleMetadataXmlProperties,
    kind: TemplateKind,
    source: Option<&MetadataSourceContext>,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    if !source_listing::exists(&body_path) {
        return Ok(Vec::new());
    }
    let body_id = format!("{}.0", properties.uuid);
    let bytes = read_stage_source(source, &body_path).with_context(|| {
        format!(
            "failed to read {kind} Template body {}",
            body_path.display()
        )
    })?;
    let bytes = if matches!(
        kind,
        TemplateKind::DataCompositionSchema | TemplateKind::DataCompositionAppearanceTemplate
    ) && ibcmd_form_writer::xml_2_21_in_layout_8_3()
    {
        crate::module_blob::SourceBytes::Owned(palette_namespace_dropped(bytes.into_vec()))
    } else {
        bytes
    };
    let compiled = if kind == TemplateKind::DataCompositionSchema {
        compile_dcs_template_file(&body_path, &bytes, source)
    } else if kind == TemplateKind::TextDocument {
        compile_scalar_source_template(kind, &bytes).map_err(anyhow::Error::from)
    } else {
        compile_evidenced_template(kind, TemplateSource::Bytes(&bytes)).map_err(anyhow::Error::from)
    };
    let blob = compiled.with_context(|| {
        format!(
            "failed to compile base-free {kind} Template body {}",
            body_path.display()
        )
    })?;
    Ok(vec![PreparedMetadataBodyStage {
        body_id,
        path: body_path,
        blob_sha256: hex_sha256(&blob),
        blob,
    }])
}

fn prepare_spreadsheet_template_body_row(
    sql: &SqlExec,
    database: &str,
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
    source: Option<&MetadataSourceContext>,
    axes: &CompileAxes,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    ensure_template_axes(axes)?;
    let body_path = infer_spreadsheet_template_body_path(xml_path);
    if !source_listing::exists(&body_path) {
        return Ok(Vec::new());
    }
    let body_id = format!("{}.0", properties.uuid);
    let xml = read_stage_source(source, &body_path).with_context(|| {
        format!(
            "failed to read SpreadsheetDocument Template body {}",
            body_path.display()
        )
    })?;
    let packed = compile_evidenced_template(
        TemplateKind::SpreadsheetDocument,
        TemplateSource::Spreadsheet {
            xml: &xml,
            source,
            number_format_hint: None,
        },
    )
    .with_context(|| {
        format!(
            "failed to pack SpreadsheetDocument Template body {}",
            body_path.display()
        )
    })?;
    let packed = spreadsheet_template_for_platform(&xml, packed, source)?;
    let packed = if base_free(sql) {
        packed
    } else {
        let base = fetch_config_blob(sql, database, &body_id)?;
        crate::compiler::bodies::mxl_native::preserve_spreadsheet_language(&base, &packed)?
    };
    Ok(vec![PreparedMetadataBodyStage {
        body_id,
        path: body_path,
        blob_sha256: hex_sha256(&packed),
        blob: packed,
    }])
}

/// A composition schema of an 8.3-compatible configuration exported by 8.5
/// back in the 8.3.27 spelling: 8.5 declares the palette namespace beside
/// every style namespace it writes (`declare_palette_namespace_beside_style`),
/// the stored 8.3.27 schema does not (ERP УХ 8.5 clone: 870 schemas). A
/// schema that uses the palette keeps it.
fn palette_namespace_dropped(bytes: Vec<u8>) -> Vec<u8> {
    const DECLARATION: &str = " xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\"";
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return bytes;
    };
    if !text.contains(DECLARATION) {
        return bytes;
    }
    let dropped = text.replace(DECLARATION, "");
    if dropped.contains("pal:") {
        return bytes;
    }
    dropped.into_bytes()
}

/// A spreadsheet written in dialect 2.21 (its root declares the palette
/// namespace, as every 8.5 spreadsheet template does) is a platform 8.5 one:
/// 8.5 stores its colours and fonts in its own spelling.
pub(crate) fn spreadsheet_template_for_platform(
    xml: &[u8],
    packed: Vec<u8>,
    source: Option<&MetadataSourceContext>,
) -> Result<Vec<u8>> {
    let head = &xml[..xml.len().min(4096)];
    let root_declares_palette = String::from_utf8_lossy(head)
        .split_once("<document")
        .and_then(|(_, rest)| rest.split_once('>'))
        .is_some_and(|(open, _)| {
            open.contains("xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\"")
        });
    if !root_declares_palette
        || (ibcmd_form_writer::xml_2_21_in_layout_8_3()
            && !source.is_some_and(MetadataSourceContext::is_fresh_import_2_21))
    {
        return Ok(packed);
    }
    modern_spreadsheet_template(packed)
}

pub(crate) fn modern_spreadsheet_template(packed: Vec<u8>) -> Result<Vec<u8>> {
    let plain = crate::module_blob::inflate_raw(&packed)
        .context("failed to inflate a compiled spreadsheet template")?;
    let Some(text_start) = plain
        .windows(3)
        .position(|window| window == b"\xef\xbb\xbf")
    else {
        bail!("a compiled spreadsheet template carries no text");
    };
    let text = std::str::from_utf8(&plain[text_start + 3..])
        .context("a compiled spreadsheet template is not UTF-8 text")?;
    let mut converted = plain[..text_start + 3].to_vec();
    let text = crate::mssql_dump::up_convert_primitives_8_5_1_in_place(text);
    let text =
        crate::mssql_dump::up_convert_chart_records_8_5_1(&text).map_err(anyhow::Error::msg)?;
    converted.extend_from_slice(text.as_bytes());
    crate::module_blob::deflate_raw(&converted)
}

fn prepare_html_template_body_row(
    _sql: &SqlExec,
    _database: &str,
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
    source: Option<&MetadataSourceContext>,
    axes: &CompileAxes,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    ensure_template_axes(axes)?;
    Ok(html_template_source_row(xml_path, properties, source)?
        .map(HelpSourceRow::into_stage)
        .into_iter()
        .collect())
}

/// The body of the `HTMLDocument` template `xml_path` declares, with its pages
/// stored the way the platform stores them.
pub(crate) fn html_template_source_row(
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
    source: Option<&MetadataSourceContext>,
) -> Result<Option<HelpSourceRow>> {
    let body_path = infer_html_template_body_path(xml_path);
    if !source_listing::exists(&body_path) {
        return Ok(None);
    }
    let body_id = format!("{}.0", properties.uuid);
    let (pages, files) =
        read_help_source_parts(&body_path, "HTML Template", HtmlPageOwner::Template, source)?;
    let blob = compile_evidenced_template(
        TemplateKind::HtmlDocument,
        TemplateSource::Html {
            pages: &pages,
            files: &files,
        },
    )
    .with_context(|| format!("failed to compile HTML Template {}", body_path.display()))?;
    Ok(Some(HelpSourceRow {
        body_id,
        path: body_path,
        blob,
    }))
}

fn prepare_binary_template_body_row(
    _sql: &SqlExec,
    _database: &str,
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
    kind: TemplateKind,
    axes: &CompileAxes,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    ensure_template_axes(axes)?;
    let body_path = infer_binary_template_body_path(xml_path);
    if !source_listing::exists(&body_path) {
        return Ok(Vec::new());
    }
    let body_id = format!("{}.0", properties.uuid);
    let bytes = fs::read(&body_path).with_context(|| {
        format!(
            "failed to read binary Template body {}",
            body_path.display()
        )
    })?;
    let blob = compile_scalar_source_template(kind, &bytes).with_context(|| {
        format!(
            "failed to pack binary Template body {}",
            body_path.display()
        )
    })?;
    Ok(vec![PreparedMetadataBodyStage {
        body_id,
        path: body_path,
        blob_sha256: hex_sha256(&blob),
        blob,
    }])
}

fn prepare_common_picture_body_row(
    _sql: &SqlExec,
    _database: &str,
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    let body_path = infer_common_picture_body_path(xml_path);
    if !source_listing::exists(&body_path) {
        return Ok(Vec::new());
    }
    let body_id = format!("{}.0", properties.uuid);
    let xml = fs::read(&body_path)
        .with_context(|| format!("failed to read ExtPicture XML {}", body_path.display()))?;
    let file_name = parse_ext_picture_file_name_from_xml(&xml)
        .with_context(|| format!("failed to parse ExtPicture XML {}", body_path.display()))?;
    let picture_path = body_path.with_extension("").join(&file_name);
    let picture = fs::read(&picture_path)
        .with_context(|| format!("failed to read ExtPicture file {}", picture_path.display()))?;
    let packed = pack_ext_picture_blob_from_xml_and_bytes(&xml, &picture)
        .with_context(|| format!("failed to pack ExtPicture {}", picture_path.display()))?;
    Ok(vec![PreparedMetadataBodyStage {
        body_id,
        path: body_path,
        blob: packed.blob,
        blob_sha256: packed.output_sha256,
    }])
}

/// The object the configuration's own asset rows are stored under: the
/// `<xr:ContainedObject>` of class `9cd510cd-…` (the managed application's
/// module group), not the configuration itself -- БСП keeps `.2` … `.f` under
/// `f389d417-…` while `Configuration.xml` is `66193438-…`.
pub(crate) fn configuration_asset_owner_uuid(xml_path: &Path) -> Option<String> {
    let xml = fs::read_to_string(xml_path).ok()?;
    configuration_asset_owner_uuid_in_xml(&xml)
}

pub(crate) fn configuration_asset_owner_uuid_in_xml(xml: &str) -> Option<String> {
    use ibcmd_schema::metadata_record_upgrades::ConfigurationRecordLayout;

    let class = format!(
        "<xr:ClassId>{}</xr:ClassId>",
        ConfigurationRecordLayout::PROPERTIES_CLASS_ID
    );
    let (_, after_class) = xml.split_once(&class)?;
    let (contained, remainder) = after_class.split_once("</xr:ContainedObject>")?;
    if remainder.contains(&class) {
        return None;
    }
    let (_, id) = contained.split_once("<xr:ObjectId>")?;
    let (id, rest) = id.split_once("</xr:ObjectId>")?;
    if rest.contains("<xr:ObjectId>") {
        return None;
    }
    Some(
        uuid::Uuid::parse_str(id.trim())
            .ok()?
            .hyphenated()
            .to_string(),
    )
}

fn prepare_configuration_asset_body_rows(
    sql: &SqlExec,
    database: &str,
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
    source: Option<&MetadataSourceContext>,
    axes: &CompileAxes,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    let configuration_uuid = properties.uuid.clone();
    let owner = configuration_asset_owner_uuid(xml_path).map(|uuid| SimpleMetadataXmlProperties {
        uuid,
        ..properties.clone()
    });
    let properties = owner.as_ref().unwrap_or(properties);
    // `Configuration.xml` sits at the root of its source tree, so the names
    // its interface assets spell resolve there even when the caller staged
    // it without naming the tree.
    let inferred = source
        .is_none()
        .then(|| xml_path.parent())
        .flatten()
        .map(|root| MetadataSourceContext::new(root.to_path_buf()));
    let source = source.or(inferred.as_ref());
    let mut rows = Vec::new();
    rows.extend(prepare_configuration_ext_picture_body_row(
        sql,
        database,
        properties,
        infer_configuration_ext_body_path(xml_path, "Splash.xml"),
        "2",
    )?);
    let logo = SourceAssetRegistry
        .route("Configuration", SourceAssetRole::Logo)
        .context("Configuration Logo asset route is absent")?;
    rows.extend(prepare_configuration_ext_picture_body_row(
        sql,
        database,
        properties,
        infer_configuration_ext_body_path(xml_path, logo.file_name()),
        logo.suffix().trim_start_matches('.'),
    )?);
    rows.extend(prepare_configuration_raw_deflated_body_row(
        sql,
        database,
        properties,
        infer_configuration_ext_body_path(xml_path, "ParentConfigurations.bin"),
        "4",
        "ParentConfigurations",
        axes,
    )?);
    rows.extend(prepare_configuration_interface_asset_body_row(
        properties,
        infer_configuration_ext_body_path(xml_path, "HomePageWorkArea.xml"),
        "8",
        InterfaceAssetSource::HomePageWorkArea,
        "HomePageWorkArea",
        source,
        axes,
    )?);
    rows.extend(prepare_configuration_raw_deflated_body_row(
        sql,
        database,
        properties,
        infer_configuration_ext_body_path(xml_path, "MobileClientSignature.bin"),
        "10",
        "MobileClientSignature",
        axes,
    )?);
    rows.extend(prepare_configuration_command_interface_body_row(
        sql,
        database,
        properties,
        infer_configuration_ext_body_path(xml_path, "CommandInterface.xml"),
        "a",
        source,
        axes,
    )?);
    rows.extend(prepare_configuration_command_interface_body_row(
        sql,
        database,
        properties,
        infer_configuration_ext_body_path(xml_path, "MainSectionCommandInterface.xml"),
        "9",
        source,
        axes,
    )?);
    rows.extend(prepare_configuration_interface_asset_body_row(
        properties,
        infer_configuration_ext_body_path(xml_path, "ClientApplicationInterface.xml"),
        "b",
        InterfaceAssetSource::ClientApplicationInterface,
        "ClientApplicationInterface",
        source,
        axes,
    )?);
    rows.extend(prepare_configuration_ext_picture_body_row(
        sql,
        database,
        properties,
        infer_configuration_ext_body_path(xml_path, "MainSectionPicture.xml"),
        "c",
    )?);
    rows.extend(prepare_configuration_interface_asset_body_row(
        properties,
        infer_configuration_ext_body_path(xml_path, "StandaloneConfigurationContent.bin"),
        "f",
        InterfaceAssetSource::StandaloneContent,
        "StandaloneConfigurationContent",
        source,
        axes,
    )?);
    rows.extend(prepare_parent_configuration_rows(
        sql,
        database,
        &configuration_uuid,
        xml_path,
    )?);
    Ok(rows)
}

/// `Ext/ParentConfigurations/<name>.cf`: a configuration on vendor support
/// keeps each parent configuration whole, deflated twice, in the row named
/// by the configuration's own uuid and the parent's uuid, which
/// `Ext/ParentConfigurations.bin` pairs with the name:
/// `{6,0,<count>,<parent uuid>,0,<uuid>,"<version>","<vendor>","<name>",...}`.
/// The reverse of the exporter's `ParentConfigurationFile`; БСП 8.5.1.1150
/// 3.2.1.356 keeps one parent of 103 199 340 bytes (its stored row is zlib
/// level 9, memLevel 9 inside and again outside). Multiple suppliers use
/// the same counted records and unique name-to-ID mapping as export.
///
/// The stream this deflates is another stream than the platform's (the
/// library cannot set memLevel 9: on that row 99 663 207 bytes inside against
/// the stored 99 664 295), so a stage against a database keeps the stored row
/// itself while it holds this very file
/// ([`stored_parent_configuration_row`]): a check of the stage against the
/// target compares the bytes, and reads a re-deflated row as a change.
fn prepare_parent_configuration_rows(
    sql: &SqlExec,
    database: &str,
    configuration_uuid: &str,
    xml_path: &Path,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    let dir = infer_configuration_ext_body_path(xml_path, "ParentConfigurations");
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut files = fs::read_dir(&dir)
        .with_context(|| format!("failed to list {}", dir.display()))?
        .collect::<std::io::Result<Vec<_>>>()?
        .into_iter()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("cf"))
        })
        .collect::<Vec<_>>();
    if files.is_empty() {
        return Ok(Vec::new());
    }
    files.sort();
    let list_path = infer_configuration_ext_body_path(xml_path, "ParentConfigurations.bin");
    let list =
        fs::read(&list_path).with_context(|| format!("failed to read {}", list_path.display()))?;
    let parents = parse_parent_configuration_list(&list)
        .with_context(|| format!("failed to read {}", list_path.display()))?;
    let mut rows = Vec::with_capacity(files.len());
    for path in files {
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| {
                anyhow!(
                    "parent configuration file has no UTF-8 name: {}",
                    path.display()
                )
            })?;
        let (uuid, _) = parents
            .iter()
            .find(|(_, listed)| listed == name)
            .ok_or_else(|| {
                anyhow!(
                    "parent configuration {} is not listed in {}",
                    path.display(),
                    list_path.display()
                )
            })?;
        let cf = fs::read(&path).with_context(|| format!("failed to read {}", path.display()))?;
        let body_id = format!("{configuration_uuid}.{uuid}");
        let blob = match stored_parent_configuration_row(sql, database, &body_id, &cf) {
            Some(stored) => stored,
            None => {
                let inner = crate::module_blob::deflate_raw(&cf)?;
                crate::module_blob::deflate_raw(&inner)?
            }
        };
        rows.push(PreparedMetadataBodyStage {
            body_id,
            path,
            blob_sha256: hex_sha256(&blob),
            blob,
        });
    }
    Ok(rows)
}

/// The row a target stores for the parent configuration `body_id` (all its
/// parts, under the name the storage publishes it by), when the two streams
/// inflate to `cf`. `None` in a base-free or offline stage, when the target
/// has no such row, cannot be read, or holds another file: the caller
/// deflates `cf` itself then.
fn stored_parent_configuration_row(
    sql: &SqlExec,
    database: &str,
    body_id: &str,
    cf: &[u8],
) -> Option<Vec<u8>> {
    if base_free(sql)
        || offline_compile::container(sql)
        || OFFLINE_STAGE.load(std::sync::atomic::Ordering::Relaxed)
    {
        return None;
    }
    let stored_name = BASE_ROW_ALIASES
        .get()
        .filter(|(aliased_database, _)| aliased_database == database)
        .and_then(|(_, aliases)| aliases.get(body_id))
        .map_or(body_id, String::as_str);
    let stored = crate::mssql_dump::fetch_config_row_whole(sql, database, stored_name)
        .ok()
        .flatten()?;
    stored_row_holds_parent_configuration(&stored, cf).then_some(stored)
}

/// Whether a stored parent configuration row (deflated twice) holds `cf`.
fn stored_row_holds_parent_configuration(stored: &[u8], cf: &[u8]) -> bool {
    crate::module_blob::inflate_raw(stored)
        .and_then(|inner| crate::module_blob::inflate_raw(&inner))
        .is_ok_and(|plain| plain == cf)
}

/// `(parent uuid, name)` of every parent `Ext/ParentConfigurations.bin`
/// lists. Only stored files are staged.
fn parse_parent_configuration_list(bytes: &[u8]) -> Result<Vec<(String, String)>> {
    let list = crate::metadata_model::brace::parse_row(bytes)?;
    let items = list
        .as_list()
        .ok_or_else(|| anyhow!("the parent configuration list is not a list"))?;
    let field = |index: usize| items.get(index);
    if field(0).and_then(|item| item.as_atom()) != Some("6") {
        bail!("the parent configuration list does not open with 6");
    }
    let count = field(2)
        .and_then(|item| item.as_atom())
        .and_then(|count| count.parse::<usize>().ok())
        .ok_or_else(|| anyhow!("the parent configuration list has no count"))?;
    match count {
        0 => Ok(Vec::new()),
        1 => {
            let uuid = field(3)
                .and_then(|item| item.as_atom())
                .filter(|uuid| uuid::Uuid::parse_str(uuid).is_ok())
                .ok_or_else(|| anyhow!("the parent configuration has no uuid"))?;
            let name = field(8)
                .and_then(|item| item.as_str())
                .filter(|name| !name.is_empty() && !name.contains(['/', '\\']))
                .ok_or_else(|| anyhow!("the parent configuration has no name"))?;
            Ok(vec![(uuid.to_ascii_lowercase(), name.to_string())])
        }
        more => crate::mssql_dump::multiple_parent_configurations(std::str::from_utf8(bytes)?)
            .with_context(|| format!("invalid or ambiguous supplier records in a list of {more} parent configurations")),
    }
}

/// A command interface compiled from the source alone, names resolved
/// against the source tree. `None` when the writer refuses the file, and the
/// caller keeps the older path for it.
fn base_free_command_interface_body(
    body_id: &str,
    body_path: &Path,
    xml: &[u8],
    source: Option<&MetadataSourceContext>,
    axes: &CompileAxes,
) -> Option<PreparedMetadataBodyStage> {
    if crate::compiler::unsupported_axes_reason(axes).is_some() {
        return None;
    }
    let packed =
        pack_interface_asset_blob(InterfaceAssetSource::CommandInterface, xml, source).ok()?;
    Some(PreparedMetadataBodyStage {
        body_id: body_id.to_string(),
        path: body_path.to_path_buf(),
        blob: packed.blob,
        blob_sha256: packed.output_sha256,
    })
}

/// In a base-free stage there is no row to patch once the base-free writer
/// refuses a command interface: fail with the writer's own reason.
fn base_free_command_interface_refusal(
    sql: &SqlExec,
    body_id: &str,
    xml: &[u8],
    source: Option<&MetadataSourceContext>,
) -> Result<()> {
    if !base_free(sql) {
        return Ok(());
    }
    let refusal =
        match pack_interface_asset_blob(InterfaceAssetSource::CommandInterface, xml, source) {
            Ok(_) => "the writer accepts it, but not for this XML dialect".to_string(),
            Err(error) => format!("{error:#}"),
        };
    bail!(
        "{BASE_FREE_MISSING_ROW} {body_id}: the base-free command interface writer refuses it: {refusal}"
    )
}

/// `Ext/HomePageWorkArea.xml`, `Ext/ClientApplicationInterface.xml` and
/// `Ext/StandaloneConfigurationContent.bin`: the platform stores each as brace
/// text the writer compiles from the source. There is no base to patch, so a
/// file the writer refuses fails the load rather than being staged as its own
/// bytes, which no export can read back.
fn prepare_configuration_interface_asset_body_row(
    properties: &SimpleMetadataXmlProperties,
    body_path: PathBuf,
    suffix: &str,
    kind: InterfaceAssetSource,
    label: &str,
    source: Option<&MetadataSourceContext>,
    axes: &CompileAxes,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    if !body_path.exists() {
        return Ok(Vec::new());
    }
    if let Some(reason) = crate::compiler::unsupported_axes_reason(axes) {
        return Err(anyhow!("unsupported Configuration {label}: {reason}"));
    }
    let body_id = format!("{}.{}", properties.uuid, suffix);
    let xml = fs::read(&body_path).with_context(|| {
        format!(
            "failed to read Configuration {label} {}",
            body_path.display()
        )
    })?;
    let packed = pack_interface_asset_blob(kind, &xml, source).with_context(|| {
        format!(
            "the base-free writer refuses Configuration {label} {}",
            body_path.display()
        )
    })?;
    Ok(vec![PreparedMetadataBodyStage {
        body_id,
        path: body_path,
        blob: packed.blob,
        blob_sha256: packed.output_sha256,
    }])
}

fn prepare_configuration_ext_picture_body_row(
    _sql: &SqlExec,
    _database: &str,
    properties: &SimpleMetadataXmlProperties,
    body_path: PathBuf,
    suffix: &str,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    if !body_path.exists() {
        return Ok(Vec::new());
    }
    let body_id = format!("{}.{}", properties.uuid, suffix);
    let xml = fs::read(&body_path).with_context(|| {
        format!(
            "failed to read Configuration ExtPicture {}",
            body_path.display()
        )
    })?;
    let file_name = parse_ext_picture_file_name_from_xml(&xml).with_context(|| {
        format!(
            "failed to parse Configuration ExtPicture {}",
            body_path.display()
        )
    })?;
    let picture_path = body_path.with_extension("").join(&file_name);
    let picture = fs::read(&picture_path).with_context(|| {
        format!(
            "failed to read Configuration ExtPicture file {}",
            picture_path.display()
        )
    })?;
    let packed = pack_ext_picture_blob_from_xml_and_bytes(&xml, &picture).with_context(|| {
        format!(
            "failed to pack Configuration ExtPicture {}",
            picture_path.display()
        )
    })?;
    Ok(vec![PreparedMetadataBodyStage {
        body_id,
        path: body_path,
        blob: packed.blob,
        blob_sha256: packed.output_sha256,
    }])
}

fn prepare_configuration_command_interface_body_row(
    sql: &SqlExec,
    database: &str,
    properties: &SimpleMetadataXmlProperties,
    body_path: PathBuf,
    suffix: &str,
    source: Option<&MetadataSourceContext>,
    axes: &CompileAxes,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    if !body_path.exists() {
        return Ok(Vec::new());
    }
    let body_id = format!("{}.{}", properties.uuid, suffix);
    let xml = fs::read(&body_path).with_context(|| {
        format!(
            "failed to read Configuration CommandInterface {}",
            body_path.display()
        )
    })?;
    if let Some(row) = base_free_command_interface_body(&body_id, &body_path, &xml, source, axes) {
        return Ok(vec![row]);
    }
    let classification = compile_mssql_source(
        axes,
        &body_id,
        &body_path.to_string_lossy(),
        SourcePayload::CommandInterfaceXml { xml: &xml },
    )?;
    if matches!(classification.outcome(), StoragePatchOutcome::Compiled(_)) {
        return Ok(vec![compiled_entry_body(
            classification,
            body_path,
            "Configuration CommandInterface",
        )?]);
    }
    base_free_command_interface_refusal(sql, &body_id, &xml, source)?;
    let required = required_base_key(&classification, "Configuration CommandInterface")?;
    let base_body = fetch_config_blob(sql, database, required.as_str())?;
    let packed = pack_command_interface_blob_from_xml(&base_body, &xml).with_context(|| {
        format!(
            "failed to pack Configuration CommandInterface {}",
            body_path.display()
        )
    })?;
    Ok(vec![PreparedMetadataBodyStage {
        body_id,
        path: body_path,
        blob: packed.blob,
        blob_sha256: packed.output_sha256,
    }])
}

fn prepare_configuration_raw_deflated_body_row(
    _sql: &SqlExec,
    _database: &str,
    properties: &SimpleMetadataXmlProperties,
    body_path: PathBuf,
    suffix: &str,
    label: &str,
    axes: &CompileAxes,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    if !body_path.exists() {
        return Ok(Vec::new());
    }
    let body_id = format!("{}.{}", properties.uuid, suffix);
    let bytes = fs::read(&body_path).with_context(|| {
        format!(
            "failed to read Configuration {label} {}",
            body_path.display()
        )
    })?;
    let entry = compile_mssql_source(
        axes,
        &body_id,
        &body_path.to_string_lossy(),
        SourcePayload::RawDeflated { bytes: &bytes },
    )?;
    Ok(vec![compiled_entry_body(
        entry,
        body_path,
        &format!("Configuration {label}"),
    )?])
}

fn prepare_exchange_plan_content_body_row(
    _sql: &SqlExec,
    _database: &str,
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
    source: Option<&MetadataSourceContext>,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    let body_path = infer_exchange_plan_content_body_path(xml_path);
    if !source_listing::exists(&body_path) {
        return Ok(Vec::new());
    }
    let source = source.ok_or_else(|| {
        anyhow!(
            "source root is required to stage ExchangePlan Content.xml {}",
            body_path.display()
        )
    })?;
    let body_id = format!("{}.1", properties.uuid);
    let xml = fs::read(&body_path).with_context(|| {
        format!(
            "failed to read ExchangePlan Content {}",
            body_path.display()
        )
    })?;
    let packed =
        pack_exchange_plan_content_blob_from_xml(&[], &xml, source).with_context(|| {
            format!(
                "failed to pack ExchangePlan Content {}",
                body_path.display()
            )
        })?;
    Ok(vec![PreparedMetadataBodyStage {
        body_id,
        path: body_path,
        blob: packed.blob,
        blob_sha256: packed.output_sha256,
    }])
}

fn prepare_predefined_data_body_row(
    sql: &SqlExec,
    database: &str,
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
    axes: &CompileAxes,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    let Some(suffix) = predefined_data_body_suffix(&properties.kind) else {
        return Ok(Vec::new());
    };
    let body_path = infer_predefined_data_body_path(xml_path);
    if !source_listing::exists(&body_path) {
        return Ok(Vec::new());
    }
    let body_id = format!("{}.{}", properties.uuid, suffix);
    let reason = predefined_data_base_free_blocker_reason(&body_path)?;
    let required = classify_required_base(axes, &body_id, &body_path, &reason, "PredefinedData")?;
    let base_body = fetch_config_blob(sql, database, required.as_str())?;
    let xml = fs::read(&body_path)
        .with_context(|| format!("failed to read PredefinedData {}", body_path.display()))?;
    let patch = patch_predefined_data_blob_from_xml(&base_body, &xml)
        .with_context(|| format!("failed to pack PredefinedData {}", body_path.display()))?;
    match patch {
        PredefinedPatch::Patched(packed) => Ok(vec![PreparedMetadataBodyStage {
            body_id,
            path: body_path,
            blob: packed.blob,
            blob_sha256: packed.output_sha256,
        }]),
        // A row is patched item by item; a set of items that is not the
        // row's has to be compiled from the tree (`override_stage`).
        PredefinedPatch::ItemsDiffer { added, removed } => bail!(
            "{}added: {}; removed: {}",
            override_stage::PREDEFINED_ITEMS_DIFFER,
            added.join(", "),
            removed.join(", ")
        ),
    }
}

fn prepare_business_process_flowchart_body_row(
    sql: &SqlExec,
    database: &str,
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
    axes: &CompileAxes,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    let body_path = infer_business_process_flowchart_body_path(xml_path);
    if !source_listing::exists(&body_path) {
        return Ok(Vec::new());
    }
    let body_id = format!("{}.7", properties.uuid);
    let reason = business_process_flowchart_base_free_blocker_reason(&body_path)?;
    let required = classify_required_base(
        axes,
        &body_id,
        &body_path,
        &reason,
        "BusinessProcess Flowchart",
    )?;
    let base_body = fetch_config_blob(sql, database, required.as_str())?;
    let xml = fs::read(&body_path).with_context(|| {
        format!(
            "failed to read BusinessProcess Flowchart {}",
            body_path.display()
        )
    })?;
    let packed =
        pack_business_process_flowchart_blob_from_xml(&base_body, &xml).with_context(|| {
            format!(
                "failed to pack BusinessProcess Flowchart {}",
                body_path.display()
            )
        })?;
    Ok(vec![PreparedMetadataBodyStage {
        body_id,
        path: body_path,
        blob: packed.blob,
        blob_sha256: packed.output_sha256,
    }])
}

fn explicit_handler_slots(xml: &[u8]) -> Result<bool> {
    use ibcmd_form_schema::{
        FORM_EVENT_CALL_TYPE_ATTRIBUTE, FORM_EVENT_ELEMENT, FormCommandSchema,
    };
    let key = FORM_EVENT_CALL_TYPE_ATTRIBUTE.as_bytes();
    if !xml.windows(key.len()).any(|part| part == key) {
        return Ok(false);
    }
    let mut reader = Reader::from_reader(xml);
    loop {
        match reader.read_event()? {
            Event::Start(tag) | Event::Empty(tag)
                if tag.local_name().as_ref() == FORM_EVENT_ELEMENT.as_bytes()
                    || tag.local_name().as_ref()
                        == FormCommandSchema::ACTION_XML_NAME.as_bytes() =>
            {
                for attribute in tag.attributes() {
                    if attribute?.key.local_name().as_ref() == key {
                        return Ok(true);
                    }
                }
            }
            Event::Eof => return Ok(false),
            _ => {}
        }
    }
}

fn prepare_form_body_row(
    sql: &SqlExec,
    database: &str,
    xml_path: &Path,
    descriptor: &[u8],
    properties: &SimpleMetadataXmlProperties,
    source: Option<&MetadataSourceContext>,
    axes: &CompileAxes,
    warnings: Option<FormWarnings<'_>>,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    let form_path = infer_form_body_path(xml_path);
    let module_path = infer_form_module_body_path(xml_path);
    let ordinary = form_path.with_extension("bin");
    let preloaded = |path: &Path| source.is_some_and(|ctx| ctx.has_preloaded_input(path));
    let has_form_layout = source_listing::exists(&form_path) || preloaded(&form_path);
    let has_module = source_listing::exists(&module_path) || preloaded(&module_path);
    let has_binary = source_listing::is_file(&ordinary) || preloaded(&ordinary);
    let form_item_assets_root = form_path.with_extension("").join("Items");
    if !has_form_layout
        && source_listing::exists(&form_item_assets_root)
        && count_form_item_asset_files(&form_item_assets_root)? != 0
    {
        bail!("Form/Items contains resources without Form.xml");
    }
    let managed = has_form_layout || has_module;
    if !managed && !has_binary {
        return Ok(Vec::new());
    }

    form_representation::validate(descriptor, source, managed, has_binary)?;
    if has_binary {
        // Form.bin holds the inflated stored row verbatim.
        let bytes = read_stage_source(source, &ordinary)
            .with_context(|| format!("failed to read {}", ordinary.display()))?;
        let blob = crate::module_blob::deflate_raw(&bytes)?;
        return Ok(vec![PreparedMetadataBodyStage {
            body_id: format!("{}.0", properties.uuid),
            path: ordinary,
            blob_sha256: hex_sha256(&blob),
            blob,
        }]);
    }
    if let Some(reason) = crate::compiler::unsupported_axes_reason(axes) {
        return Err(anyhow!("unsupported Form body: {reason}"));
    }
    let body_id = format!("{}.0", properties.uuid);
    let form_xml = if has_form_layout {
        read_stage_source(source, &form_path)
            .with_context(|| format!("failed to read Form XML {}", form_path.display()))?
    } else {
        crate::module_blob::SourceBytes::Owned(Vec::new())
    };
    let form_xml = ibcmd_form_writer::form::load_8_5_1::form_with_descriptor_version(
        &form_xml,
        Some(&axes.xml_dialect().to_string()),
    )?;
    let module_text = if has_module {
        Some(
            read_stage_source(source, &module_path)
                .with_context(|| format!("failed to read Form module {}", module_path.display()))?,
        )
    } else {
        None
    };
    let stage = |path, blob: Vec<u8>| {
        Ok(vec![PreparedMetadataBodyStage {
            body_id: body_id.clone(),
            path,
            blob_sha256: hex_sha256(&blob),
            blob,
        }])
    };
    if form_xml.is_empty() {
        anyhow::ensure!(
            !has_form_layout,
            "empty Form.xml at {}",
            form_path.display()
        );
        let module = module_text.as_deref().context("missing form module")?;
        if base_free(sql) {
            bail!(
                "{BASE_FREE_MISSING_ROW} {body_id}: the native form writer refuses it: the form has a module but no Form.xml"
            );
        }
        let required = classify_required_base(
            axes,
            &body_id,
            &module_path,
            "Module-only import requires the active form layout",
            "Form body",
        )?;
        let stored = fetch_config_blob(sql, database, required.as_str())?;
        let packed = ibcmd_form_writer::replace_form_module(&stored, module)?;
        return stage(module_path, packed.blob);
    }
    let base = if base_free(sql) {
        None
    } else {
        read_config_blob(sql, database, &body_id)
            .with_context(|| format!("failed to read the base body of {}", form_path.display()))?
    };
    // Preserve a stored inherited snapshot when patching an adopted form.
    // A descriptor-only adoption can acquire a body during the update. In
    // that case the native writer compiles the supplied layout and BaseForm.
    if offline_compile::active()
        && !base_free(sql)
        && offline_compile::requires_adoption_adapter(&form_xml, descriptor)?
    {
        if let Some(base_body) = base.as_deref() {
            let items_root = form_path.with_file_name("Form").join("Items");
            let blob = offline_compile::adopted_form_body(
                &form_xml,
                module_text.as_deref(),
                source.map(|source| source as &dyn MetadataSource),
                Some(items_root.as_path()),
                base_body,
            )
            .with_context(|| {
                format!("failed to compile the adopted form {}", form_path.display())
            })?;
            return stage(form_path, blob);
        }
        anyhow::ensure!(
            crate::extension::inherited_form_body::adopted_form_base_uuid(descriptor)?.is_some(),
            "Config row not found: {body_id}; the form has no valid inherited form reference"
        );
    }
    let native_items_root = form_path.with_file_name("Form").join("Items");
    let edt_stage = source.is_some_and(MetadataSourceContext::uses_edt_form_projection);
    let (inherited_form, adopted_extended) =
        if let Some(source) = source.filter(|source| source.has_external_form_sources()) {
            let xml = read_stage_source(Some(source), xml_path)?;
            let inherited = crate::extension::inherited_form_body::adopted_form_base_uuid(&xml)?
                .map(|uuid| source.external_form_source(&uuid))
                .transpose()?
                .flatten();
            let adopted_extended = edt_stage
                && inherited.is_some()
                && crate::extension::inherited_form_body::is_adopted_extended_managed_form(&xml)?;
            (inherited, adopted_extended)
        } else {
            (None, false)
        };
    let descriptor_adopted = crate::extension::build::form_descriptor_adopted(descriptor)?;
    let mut form_xml = form_xml;
    let imports = match warnings {
        Some(FormWarnings::Bootstrap(mut warnings)) => {
            if let Some(xml) = warnings.localized(&form_path, &form_xml) {
                form_xml = std::borrow::Cow::Owned(xml);
            }
            warnings.form(&form_path, &form_xml, descriptor_adopted);
            None
        }
        Some(FormWarnings::Patch(forms)) => Some(forms),
        None => None,
    };
    let pack_from_source = || {
        if let Some(inherited) = inherited_form.as_deref() {
            ibcmd_form_writer::pack_native_adopted_form_with_bindings_options(
                &form_xml,
                module_text.as_deref(),
                source.map(|source| source as &dyn MetadataSource),
                Some(native_items_root.as_path()),
                inherited,
                edt_stage,
                adopted_extended,
            )
        } else {
            ibcmd_form_writer::pack_native_form_body_blob_options(
                &form_xml,
                module_text.as_deref(),
                source.map(|source| source as &dyn MetadataSource),
                Some(native_items_root.as_path()),
                base.as_deref(),
                descriptor_adopted,
            )
        }
    };
    // Range patches lose 2.22 properties. Explicit handler slots and
    // hidden stored bindings also require the source writer because
    // ordinary readback omits callType.
    let xml_2_22 = ibcmd_form_writer::form::load_8_5_1::is_xml_2_22_form(&form_xml);
    let explicit = explicit_handler_slots(&form_xml)?;
    if xml_2_22
        || explicit
        || base
            .as_deref()
            .is_some_and(|blob| !delta_stage::default_handler_slots(blob))
    {
        // For a stored row the compact writer permits only byte-exact replay.
        let packed = if xml_2_22
            && !explicit
            && inherited_form.is_none()
            && !descriptor_adopted
            && !source_listing::exists(&form_item_assets_root)
        {
            ibcmd_form_writer::pack_ordinary_form_2_22(
                &form_xml,
                module_text.as_deref(),
                source.map(|source| source as &dyn MetadataSource),
                Some(native_items_root.as_path()),
                base.as_deref(),
            )
        } else {
            pack_from_source()
        }
        .with_context(|| {
            if xml_2_22 {
                return format!(
                    "failed to compile 2.22 form {} ({})",
                    properties.name,
                    form_path.display()
                );
            }
            let kind = if explicit { "explicit" } else { "implicit" };
            format!(
                "cannot compile {kind} handler slots in {}",
                form_path.display()
            )
        });
        let blob = match (imports, base.as_deref()) {
            (Some(forms), Some(stored)) => forms.finish(
                &form_path,
                &form_xml,
                stored,
                module_text.as_deref(),
                packed.map(|packed| packed.blob),
            )?,
            _ => packed?.blob,
        };
        return stage(form_path, blob);
    }
    let has_items = source_listing::exists(&form_item_assets_root);
    // A complete context-free match needs neither a writer nor a second
    // database read. Items and inherited bindings require their own proof.
    if let Some(stored) = &base
        && !has_items
        && !preloaded(&form_path)
        && inherited_form.is_none()
        && !descriptor_adopted
        && crate::mssql_dump::extract_form_body_xml_strict(stored, &BTreeMap::new())
            .is_some_and(|xml| ibcmd_form_writer::overlay_form_xml_equal(xml.as_bytes(), &form_xml))
    {
        if let Some(module) = module_text.as_deref() {
            return stage(
                form_path,
                ibcmd_form_writer::replace_form_module(stored, module)?.blob,
            );
        }
        return stage(form_path, stored.clone());
    }

    let refusal = match pack_from_source() {
        Ok(packed) => return stage(form_path, packed.blob),
        Err(error) => error,
    };
    if std::env::var_os("IBCMD_RS_NATIVE_FORM_DEBUG").is_some() {
        eprintln!(
            "native form writer refused {}: {refusal:#}",
            form_path.display()
        );
    }
    let Some(stored) = base else {
        let reason = format!("{refusal:#}");
        if ibcmd_form_writer::form::load_8_5_1::is_xml_2_21_form(&form_xml) {
            let fallback = if descriptor_adopted || inherited_form.is_some() {
                Err(refusal)
            } else {
                ibcmd_form_writer::check_compact_form_fallback(&form_xml, refusal)
            };
            fallback
                .with_context(|| format!("failed to compile 2.21 form {}", form_path.display()))?;
        }
        if !has_items
            && form_body_base_free_compilation_blockers(
                &form_xml,
                module_text.is_some(),
                0,
                source.is_some(),
            )?
            .is_empty()
        {
            let packed = pack_form_body_blob_from_form_xml_base_free(
                &form_xml,
                module_text.as_deref(),
                source,
            )
            .with_context(|| {
                format!(
                    "failed to compile base-free Form body {}: {reason}",
                    form_path.display()
                )
            })?;
            return stage(form_path, packed.blob);
        }
        if base_free(sql) {
            bail!("{BASE_FREE_MISSING_ROW} {body_id}: the native form writer refuses it: {reason}");
        }
        bail!(
            "Config row not found: {body_id}: the native form writer refuses {}: {reason}",
            form_path.display()
        );
    };
    let failure = || {
        format!(
            "cannot compile Form body {} ({body_id})",
            form_path.display()
        )
    };
    if refusal.is::<ibcmd_form_writer::StoredFormRootAdmissionError>() {
        return Err(refusal).with_context(failure);
    }

    // A single-object import can lack a source tree even for an already
    // resolved storage UUID. Limit the retry to this form's sidecars.
    // An empty resolver would turn a present picture into a missing file.
    let refusal = if source.is_none() && !descriptor_adopted {
        let mut files = std::collections::HashMap::new();
        if has_items {
            for entry in walkdir::WalkDir::new(&native_items_root)
                .follow_root_links(false)
                .min_depth(2)
                .max_depth(2)
            {
                let entry = entry.context("cannot list Form/Items")?;
                if entry.file_type().is_file() {
                    let path = entry.into_path();
                    let bytes = fs::read(&path)
                        .with_context(|| format!("cannot read {}", path.display()))?;
                    files.insert(path, std::sync::Arc::new(bytes));
                }
            }
        }
        let resolver = MetadataSourceContext::from_container(PathBuf::new(), files);
        let previous = crate::mssql_dump::unpack_form_body_module_text(&stored);
        match ibcmd_form_writer::pack_native_form_body_blob_options(
            &form_xml,
            module_text.as_deref().or(previous.as_deref()),
            Some(&resolver),
            Some(&native_items_root),
            Some(&stored),
            false,
        ) {
            Ok(packed) => return stage(form_path, packed.blob),
            Err(error) => error,
        }
    } else {
        refusal
    };
    if !ibcmd_form_writer::permits_stored_form_import_patch(&refusal) {
        return Err(refusal).with_context(failure);
    }
    classify_required_base(
        axes,
        &body_id,
        &form_path,
        &format!("{refusal:#}"),
        "Form body",
    )?;
    let packed = pack_form_body_blob_from_form_xml_with_source_and_assets(
        &stored,
        &form_xml,
        module_text.as_deref(),
        source,
        Some(&form_item_assets_root),
    )
    .with_context(|| format!("{}: {refusal:#}", failure()))?;
    let mut detail = format!("retained stored layout: {refusal:#}");
    if !imports.is_some_and(|forms| forms.staged_readback.is_some()) {
        // With verification off, a successful range edit stands even if the
        // single-row export or its comparison needs more context.
        let comparison = crate::mssql_dump::extract_import_form_xml(
            &packed.blob,
            ibcmd_form_writer::form::load_8_5_1::is_xml_2_21_form(&form_xml),
            descriptor_adopted,
        )
        .and_then(|actual| ibcmd_form_writer::form_readback_without_names(&form_xml, &actual));
        match comparison {
            Err(error) => {
                detail.push_str(&format!(" -- could not compare: {error:#}"));
            }
            Ok((differences, unchecked)) => {
                if !differences.is_empty() {
                    detail.push_str(" -- Form.xml differs on readback: ");
                    detail.push_str(&differences.join(", "));
                }
                if unchecked != 0 {
                    detail.push_str(&format!(" -- not checked, no names: {unchecked}"));
                }
            }
        }
    }
    if let Some(forms) = imports {
        forms.record_compatibility(&form_path, &detail);
    } else {
        eprintln!("warning: {}: {detail}", form_path.display());
    }
    stage(form_path, packed.blob)
}

fn prepare_role_rights_body_row(
    sql: &SqlExec,
    database: &str,
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
    source: Option<&MetadataSourceContext>,
    axes: &CompileAxes,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    let body_path = infer_role_rights_body_path(xml_path);
    if !source_listing::exists(&body_path) {
        return Ok(Vec::new());
    }
    let body_id = format!("{}.0", properties.uuid);
    let xml = fs::read(&body_path)
        .with_context(|| format!("failed to read Role rights XML {}", body_path.display()))?;
    // The base-free writer compiles the row from the source alone and is the
    // first choice; a role it refuses falls back to patching the active row.
    let refusal = if let Some(source) = source {
        match pack_role_rights_blob_base_free(&xml, source) {
            Ok(packed) => {
                return Ok(vec![PreparedMetadataBodyStage {
                    body_id,
                    path: body_path,
                    blob: packed.blob,
                    blob_sha256: packed.output_sha256,
                }]);
            }
            Err(error) => format!("{error:#}"),
        }
    } else {
        "no source tree to resolve names against".to_owned()
    };
    if base_free(sql) {
        bail!(
            "{BASE_FREE_MISSING_ROW} {body_id}: the base-free rights writer refuses it: {refusal}"
        );
    }
    let reason = role_rights_base_free_blocker_reason(&body_path, source)?;
    let required = classify_required_base(axes, &body_id, &body_path, &reason, "Role Rights")?;
    let base_body = fetch_config_blob(sql, database, required.as_str())?;
    let packed = pack_role_rights_blob_from_xml_with_source(&base_body, &xml, source)
        .with_context(|| {
            format!(
                "failed to pack Role rights {} ({refusal})",
                body_path.display()
            )
        })?;
    Ok(vec![PreparedMetadataBodyStage {
        body_id,
        path: body_path,
        blob: packed.blob,
        blob_sha256: packed.output_sha256,
    }])
}

fn prepare_command_interface_body_row(
    sql: &SqlExec,
    database: &str,
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
    source: Option<&MetadataSourceContext>,
    axes: &CompileAxes,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    // The configuration's `Ext/CommandInterface.xml` is one of its asset rows,
    // stored under its module group and staged there by
    // `prepare_configuration_asset_body_rows`; a second copy keyed by the
    // configuration's own uuid is a row the platform never has.
    if properties.kind == "Configuration" {
        return Ok(Vec::new());
    }
    let Some(suffix) = command_interface_body_suffix(&properties.kind) else {
        return Ok(Vec::new());
    };
    let body_path = infer_command_interface_body_path(xml_path, &properties.kind);
    if !source_listing::exists(&body_path) {
        return Ok(Vec::new());
    }
    let body_id = format!("{}.{}", properties.uuid, suffix);
    let xml = fs::read(&body_path).with_context(|| {
        format!(
            "failed to read CommandInterface XML {}",
            body_path.display()
        )
    })?;
    if let Some(row) = base_free_command_interface_body(&body_id, &body_path, &xml, source, axes) {
        return Ok(vec![row]);
    }
    let classification = compile_mssql_source(
        axes,
        &body_id,
        &body_path.to_string_lossy(),
        SourcePayload::CommandInterfaceXml { xml: &xml },
    )?;
    if matches!(classification.outcome(), StoragePatchOutcome::Compiled(_)) {
        return Ok(vec![compiled_entry_body(
            classification,
            body_path,
            "CommandInterface",
        )?]);
    }
    base_free_command_interface_refusal(sql, &body_id, &xml, source)?;
    let required = required_base_key(&classification, "CommandInterface")?;
    let base_body = fetch_config_blob(sql, database, required.as_str())?;
    let packed = pack_command_interface_blob_from_xml(&base_body, &xml)
        .with_context(|| format!("failed to pack CommandInterface {}", body_path.display()))?;
    Ok(vec![PreparedMetadataBodyStage {
        body_id,
        path: body_path,
        blob: packed.blob,
        blob_sha256: packed.output_sha256,
    }])
}

/// A help row or an HTML template body as the loader stores it.
pub(crate) struct HelpSourceRow {
    pub(crate) body_id: String,
    /// The `Ext/Help.xml` or `Ext/Template.xml` it was read from.
    pub(crate) path: PathBuf,
    /// The raw-deflated row.
    pub(crate) blob: Vec<u8>,
}

impl HelpSourceRow {
    fn into_stage(self) -> PreparedMetadataBodyStage {
        PreparedMetadataBodyStage {
            blob_sha256: hex_sha256(&self.blob),
            body_id: self.body_id,
            path: self.path,
            blob: self.blob,
        }
    }
}

fn prepare_object_help_body_row(
    _sql: &SqlExec,
    _database: &str,
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
    source: Option<&MetadataSourceContext>,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    Ok(object_help_source_row(xml_path, properties, source)?
        .map(HelpSourceRow::into_stage)
        .into_iter()
        .collect())
}

/// The help row of the object `xml_path` declares, when it has an
/// `Ext/Help.xml`. Its pages are stored the way the platform stores them: the
/// readable names the export writes resolve against `source`.
pub(crate) fn object_help_source_row(
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
    source: Option<&MetadataSourceContext>,
) -> Result<Option<HelpSourceRow>> {
    let body_path = infer_object_help_body_path(xml_path, &properties.kind);
    if !source_listing::exists(&body_path) {
        return Ok(None);
    }
    let body_id = object_help_body_id(xml_path, properties);
    // `Configuration.xml` sits at the root of its tree, so the names its help
    // spells resolve there even when the caller staged it without naming the
    // tree.
    let inferred = (properties.kind == "Configuration" && source.is_none())
        .then(|| xml_path.parent())
        .flatten()
        .map(|root| MetadataSourceContext::new(root.to_path_buf()));
    let source = source.or(inferred.as_ref());
    let (pages, files) = read_help_source_parts(&body_path, "Help", HtmlPageOwner::Help, source)?;
    let packed = pack_help_blob_from_parts(&pages, &files)
        .with_context(|| format!("failed to pack Help {}", body_path.display()))?;
    Ok(Some(HelpSourceRow {
        body_id,
        path: body_path,
        blob: packed.blob,
    }))
}

/// The row an object's help is stored in. The configuration's help, like its
/// other asset rows, is stored under its managed-application module group.
pub(crate) fn object_help_body_id(
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
) -> String {
    match (properties.kind == "Configuration")
        .then(|| configuration_asset_owner_uuid(xml_path))
        .flatten()
    {
        Some(owner) => infer_help_body_id_for_kind(&properties.kind, &owner),
        None => infer_help_body_id(properties),
    }
}

fn read_help_source_parts(
    body_path: &Path,
    label: &str,
    owner: HtmlPageOwner,
    source: Option<&MetadataSourceContext>,
) -> Result<(Vec<(String, Vec<u8>)>, Vec<(String, Vec<u8>)>)> {
    let xml = read_stage_source(source, &body_path)
        .with_context(|| format!("failed to read {label} XML {}", body_path.display()))?;
    let page_names = parse_help_pages_from_xml(&xml)
        .with_context(|| format!("failed to parse {label} XML {}", body_path.display()))?;
    let help_dir = body_path.with_extension("");
    let mut files = Vec::<(String, Vec<u8>)>::new();
    let files_dir = help_dir.join("_files");
    if source_listing::exists(&files_dir) {
        for entry in fs::read_dir(&files_dir)
            .with_context(|| format!("failed to read {label} files dir {}", files_dir.display()))?
        {
            let entry = entry
                .with_context(|| format!("failed to read entry in {}", files_dir.display()))?;
            let file_type = entry
                .file_type()
                .with_context(|| format!("failed to stat {}", entry.path().display()))?;
            if !file_type.is_file() {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().to_string();
            let content = read_stage_source(source, &entry.path()).with_context(|| {
                format!("failed to read {label} file {}", entry.path().display())
            })?;
            files.push((file_name, content.into_vec()));
        }
        // The platform keeps the attachments in case-insensitive name order:
        // all 51 ERP УХ helps with more than one file, six of which a
        // byte-order sort would get wrong (`план закупок.png` before
        // `Режим плана закупок.png`).
        files.sort_by(|left, right| {
            left.0
                .to_lowercase()
                .cmp(&right.0.to_lowercase())
                .then_with(|| left.0.cmp(&right.0))
        });
    }
    let mut pages = Vec::with_capacity(page_names.len());
    for page in page_names {
        if page.contains('/') || page.contains('\\') || page == "." || page == ".." {
            return Err(anyhow!("unsupported {label} page name: {page}"));
        }
        let page_path = help_dir.join(format!("{page}.html"));
        let content = read_stage_source(source, &page_path)
            .with_context(|| format!("failed to read {label} page {}", page_path.display()))?;
        let content =
            html_page_storage_bytes_with_attachments(&content, owner, source, |attachment| {
                files.iter().any(|(name, _)| name == attachment)
            })
            .with_context(|| format!("failed to store {label} page {}", page_path.display()))?;
        pages.push((page, content));
    }
    Ok((pages, files))
}

fn infer_help_body_id(properties: &SimpleMetadataXmlProperties) -> String {
    infer_help_body_id_for_kind(&properties.kind, &properties.uuid)
}

fn infer_help_body_id_for_kind(kind: &str, uuid: &str) -> String {
    let suffix = SourceAssetRegistry
        .help_suffix(kind)
        .expect("source-asset registry defines the help suffix policy")
        .trim_start_matches('.');
    format!("{uuid}.{suffix}")
}

#[cfg(test)]
fn resolve_help_body_id_from_config_rows(
    kind: &str,
    uuid: &str,
    rows: &[BinaryBlobRow],
) -> Option<String> {
    let preferred = infer_help_body_id_for_kind(kind, uuid);
    if rows.iter().any(|row| {
        row.file_name == preferred
            && decode_hex(&row.binary_hex)
                .is_ok_and(|blob| crate::module_blob::raw_deflated_looks_like_help_blob(&blob))
    }) {
        return Some(preferred);
    }

    let prefix = format!("{uuid}.");
    let mut candidates = rows
        .iter()
        .filter(|row| row.file_name.starts_with(&prefix))
        .collect::<Vec<_>>();
    candidates.sort_by(|left, right| left.file_name.cmp(&right.file_name));
    candidates.into_iter().find_map(|row| {
        if row.file_name == preferred {
            return None;
        }
        decode_hex(&row.binary_hex)
            .ok()
            .filter(|blob| crate::module_blob::raw_deflated_looks_like_help_blob(blob))
            .map(|_| row.file_name.clone())
    })
}

#[cfg(test)]
fn prepare_object_module_body_rows(
    _sql: &SqlExec,
    _database: &str,
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
    axes: &CompileAxes,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    prepare_object_module_body_rows_with_source(_sql, _database, xml_path, properties, axes, None)
}

fn prepare_object_module_body_rows_with_source(
    _sql: &SqlExec,
    _database: &str,
    xml_path: &Path,
    properties: &SimpleMetadataXmlProperties,
    axes: &CompileAxes,
    source: Option<&MetadataSourceContext>,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    let mut rows = Vec::new();
    // The configuration's own modules live under its managed-application
    // module group, like its other asset rows.
    let owner = if properties.kind == "Configuration" {
        let descriptor = read_stage_source(source, xml_path)?;
        configuration_asset_owner_uuid_in_xml(std::str::from_utf8(&descriptor)?)
            .unwrap_or_else(|| properties.uuid.clone())
    } else {
        properties.uuid.clone()
    };
    for (suffix, _) in object_module_body_suffixes(&properties.kind) {
        let body_path = infer_object_module_body_path(xml_path, &properties.kind, suffix);
        let Some(body_path) = source_module_body_path(body_path) else {
            continue;
        };
        let body_id = format!("{owner}.{suffix}");
        let packed = pack_module_body_source_with_source(&body_path, &body_id, axes, source)
            .with_context(|| format!("failed to pack module body {}", body_path.display()))?;
        rows.push(PreparedMetadataBodyStage {
            body_id,
            path: body_path,
            blob: packed.blob,
            blob_sha256: packed.output_sha256,
        });
    }
    Ok(rows)
}

fn pack_module_body_source(
    path: &Path,
    body_id: &str,
    axes: &CompileAxes,
) -> Result<PreparedModuleBody> {
    pack_module_body_source_with_source(path, body_id, axes, None)
}

fn pack_module_body_source_with_source(
    path: &Path,
    body_id: &str,
    axes: &CompileAxes,
    source: Option<&MetadataSourceContext>,
) -> Result<PreparedModuleBody> {
    let bytes = read_stage_source(source, path)
        .with_context(|| format!("failed to read module body source {}", path.display()))?;
    pack_module_body_bytes(path, body_id, axes, &bytes)
}

/// A selected module uses precisely the same compiler as the MSSQL stage,
/// but consumes the bytes already held by the selected import operation.
pub(crate) fn pack_selected_module_body(
    path: &Path,
    body_id: &str,
    metadata_xml: &[u8],
    bytes: &[u8],
) -> Result<Vec<u8>> {
    let axes = mssql_compile_axes_from_metadata_xml(metadata_xml)?;
    Ok(pack_module_body_bytes(path, body_id, &axes, bytes)?.blob)
}

fn pack_module_body_bytes(
    path: &Path,
    body_id: &str,
    axes: &CompileAxes,
    bytes: &[u8],
) -> Result<PreparedModuleBody> {
    let is_container = path.extension().and_then(|extension| extension.to_str()) == Some("bin");
    let classification = compile_mssql_source(
        axes,
        body_id,
        &path.to_string_lossy(),
        if is_container {
            SourcePayload::ModuleContainer { container: bytes }
        } else {
            SourcePayload::ModuleText {
                text: bytes,
                info: None,
            }
        },
    )?;
    let payload = match classification.outcome() {
        StoragePatchOutcome::Compiled(payload) => payload,
        StoragePatchOutcome::NeedsBase { required, reason } => {
            return Err(anyhow!(
                "module body requires base Config row {required}: {reason}"
            ));
        }
        StoragePatchOutcome::Unsupported { reason } => {
            return Err(anyhow!("unsupported module body: {reason}"));
        }
    };
    let text_bytes = if is_container {
        pack_module_blob_container_bytes(bytes)?.text_bytes
    } else {
        bytes.len()
    };
    Ok(PreparedModuleBody {
        blob: payload.bytes().to_vec(),
        text_bytes,
        output_sha256: payload.sha256().to_string(),
    })
}

fn object_module_body_suffixes(kind: &str) -> Vec<(&'static str, &'static str)> {
    SourceAssetRegistry
        .module_routes(kind)
        .map(|route| (route.suffix().trim_start_matches('.'), route.file_name()))
        .collect()
}

fn command_interface_body_suffix(kind: &str) -> Option<&'static str> {
    SourceAssetRegistry
        .route(kind, SourceAssetRole::CommandInterface)
        .map(|route| route.suffix().trim_start_matches('.'))
}

fn predefined_data_body_suffix(kind: &str) -> Option<&'static str> {
    match kind {
        "Catalog" => Some("1c"),
        "ChartOfCharacteristicTypes" => Some("7"),
        _ => None,
    }
}

fn prepare_nested_command_module_body_rows(
    _sql: &SqlExec,
    _database: &str,
    xml_path: &Path,
    xml: &[u8],
    properties: &SimpleMetadataXmlProperties,
    axes: &CompileAxes,
) -> Result<Vec<PreparedMetadataBodyStage>> {
    let sources = nested_command_module_sources(xml_path, xml, properties)?;
    let mut rows = Vec::with_capacity(sources.len());
    for source in sources {
        let body_id = format!("{}.2", source.command_id);
        let packed =
            pack_module_body_source(&source.body_path, &body_id, axes).with_context(|| {
                format!(
                    "failed to pack nested command module body {}",
                    source.body_path.display()
                )
            })?;
        rows.push(PreparedMetadataBodyStage {
            body_id,
            path: source.body_path,
            blob: packed.blob,
            blob_sha256: packed.output_sha256,
        });
    }
    Ok(rows)
}

fn nested_command_module_sources(
    xml_path: &Path,
    xml: &[u8],
    properties: &SimpleMetadataXmlProperties,
) -> Result<Vec<NestedCommandModuleSource>> {
    if !metadata_kind_can_own_commands(&properties.kind) {
        return Ok(Vec::new());
    }
    let commands_dir = xml_path.with_extension("").join("Commands");
    if !source_listing::exists(&commands_dir) {
        return Ok(Vec::new());
    }
    let command_ids = parse_nested_command_ids_by_name(xml)?;
    let command_module_route = SourceAssetRegistry
        .route("Command", SourceAssetRole::CommandModule)
        .expect("nested-command module route is registered");
    let mut sources = Vec::new();
    for entry in fs::read_dir(&commands_dir)
        .with_context(|| format!("failed to read Commands dir {}", commands_dir.display()))?
    {
        let entry =
            entry.with_context(|| format!("failed to read entry in {}", commands_dir.display()))?;
        let file_type = entry
            .file_type()
            .with_context(|| format!("failed to stat {}", entry.path().display()))?;
        if !file_type.is_dir() {
            continue;
        }
        let command_name = entry.file_name().to_string_lossy().to_string();
        let Some(body_path) =
            source_module_body_path(entry.path().join(command_module_route.relative_path()))
        else {
            continue;
        };
        let command_id = command_ids.get(&command_name).cloned().ok_or_else(|| {
            anyhow!(
                "nested command module {} has no matching Command named {} in {}",
                body_path.display(),
                command_name,
                xml_path.display()
            )
        })?;
        sources.push(NestedCommandModuleSource {
            command_id,
            command_name,
            body_path,
        });
    }
    sources.sort_by(|left, right| left.body_path.cmp(&right.body_path));
    Ok(sources)
}

fn metadata_kind_can_own_commands(kind: &str) -> bool {
    matches!(
        kind,
        "AccountingRegister"
            | "AccumulationRegister"
            | "BusinessProcess"
            | "CalculationRegister"
            | "Catalog"
            | "ChartOfAccounts"
            | "ChartOfCalculationTypes"
            | "ChartOfCharacteristicTypes"
            | "DataProcessor"
            | "Document"
            | "DocumentJournal"
            | "Enum"
            | "ExchangePlan"
            // ERP УХ: two filter criteria own a command each; the exporter
            // has always written their modules, the loader skipped them.
            | "FilterCriterion"
            | "InformationRegister"
            | "Report"
            | "SettingsStorage"
            | "Task"
    )
}

fn parse_nested_command_ids_by_name(xml: &[u8]) -> Result<BTreeMap<String, String>> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut path = Vec::<String>::new();
    let mut commands = BTreeMap::<String, String>::new();
    let mut pending_uuid = None::<String>;
    let mut pending_name = None::<String>;

    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(event)) => {
                let local = xml_local_name_for_stage(event.local_name().as_ref());
                if local == "Command" && pending_uuid.is_none() {
                    pending_uuid = Some(command_xml_uuid(&event)?);
                    pending_name = None;
                } else if pending_uuid.is_some()
                    && path_ends_with_for_stage(&path, &["Command", "Properties"])
                    && local == "Name"
                {
                    pending_name = Some(String::new());
                }
                path.push(local);
            }
            Ok(Event::Empty(_)) => {}
            Ok(Event::Text(text)) => {
                if path_ends_with_for_stage(&path, &["Command", "Properties", "Name"]) {
                    if let Some(name) = pending_name.as_mut() {
                        name.push_str(text.xml_content()?.as_ref());
                    }
                }
            }
            Ok(Event::CData(text)) => {
                if path_ends_with_for_stage(&path, &["Command", "Properties", "Name"]) {
                    if let Some(name) = pending_name.as_mut() {
                        name.push_str(text.xml_content()?.as_ref());
                    }
                }
            }
            Ok(Event::End(event)) => {
                let local = xml_local_name_for_stage(event.local_name().as_ref());
                if local == "Command" {
                    if let (Some(uuid), Some(name)) = (pending_uuid.take(), pending_name.take()) {
                        commands.insert(name, uuid);
                    }
                }
                let _ = path.pop();
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(error) => return Err(error.into()),
        }
        buffer.clear();
    }

    Ok(commands)
}

fn command_xml_uuid(event: &BytesStart<'_>) -> Result<String> {
    let value = xml_attr_value_for_stage(event, "uuid")
        .ok_or_else(|| anyhow!("Command XML element has no uuid attribute"))?;
    Ok(uuid::Uuid::parse_str(&value)
        .with_context(|| format!("invalid Command uuid {value}"))?
        .hyphenated()
        .to_string())
}

fn xml_attr_value_for_stage(event: &BytesStart<'_>, name: &str) -> Option<String> {
    event
        .attributes()
        .filter_map(Result::ok)
        .find(|attr| attr.key.as_ref() == name.as_bytes())
        .map(|attr| String::from_utf8_lossy(attr.value.as_ref()).to_string())
}

fn validate_selected_source_versions(
    paths: &[PathBuf],
    expected: InfobaseConfigSourceVersion,
) -> Result<()> {
    for path in paths {
        let actual = source_xml_version(path)?;
        match actual.as_deref() {
            Some(version) if version == expected.as_str() => {}
            Some(version) => {
                return Err(anyhow!(
                    "source XML version mismatch in {}: expected {}, got {}",
                    path.display(),
                    expected.as_str(),
                    version
                ));
            }
            None => {
                return Err(anyhow!(
                    "source XML version not found in {}: expected {}",
                    path.display(),
                    expected.as_str()
                ));
            }
        }
    }
    Ok(())
}

fn source_xml_version(path: &Path) -> Result<Option<String>> {
    let xml =
        fs::read(path).with_context(|| format!("failed to read source XML {}", path.display()))?;
    source_xml_version_from_bytes(&xml)
        .with_context(|| format!("failed to read source XML version from {}", path.display()))
}

pub(crate) fn source_xml_version_from_bytes(xml: &[u8]) -> Result<Option<String>> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();

    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(event)) | Ok(Event::Empty(event)) => {
                let local = xml_local_name_for_stage(event.local_name().as_ref());
                if local == "MetaDataObject" {
                    let version = xml_attr_value_for_stage(&event, "version");
                    if let Some(version @ ("2.17" | "2.18" | "2.19")) = version.as_deref() {
                        bail!("SQL staging does not support XML dialect {version}");
                    }
                    return Ok(version);
                }
                return Ok(None);
            }
            Ok(Event::Decl(_)) | Ok(Event::Comment(_)) | Ok(Event::Text(_)) => {}
            Ok(Event::Eof) => return Ok(None),
            Ok(_) => {}
            Err(error) => return Err(error.into()),
        }
        buffer.clear();
    }
}

fn xml_local_name_for_stage(name: &[u8]) -> String {
    String::from_utf8_lossy(name).to_string()
}

fn path_ends_with_for_stage(path: &[String], suffix: &[&str]) -> bool {
    path.len() >= suffix.len()
        && path[path.len() - suffix.len()..]
            .iter()
            .zip(suffix)
            .all(|(left, right)| left == right)
}

fn prepare_common_module_object_stage(
    sql: &SqlExec,
    database: &str,
    xml_path: PathBuf,
    text_path: Option<PathBuf>,
) -> Result<PreparedCommonModuleObjectStage> {
    prepare_common_module_object_stage_with_source(sql, database, xml_path, text_path, None)
}

fn prepare_common_module_object_stage_with_source(
    sql: &SqlExec,
    database: &str,
    xml_path: PathBuf,
    text_path: Option<PathBuf>,
    source: Option<&MetadataSourceContext>,
) -> Result<PreparedCommonModuleObjectStage> {
    let xml = read_stage_source(source, &xml_path)
        .with_context(|| format!("failed to read XML {}", xml_path.display()))?;
    let axes = mssql_compile_axes_from_metadata_xml(&xml)?;
    let properties = parse_common_module_properties(&xml)?;
    let module_id = properties.uuid.clone();
    let (text_path, has_module_body) = match text_path {
        Some(path) => (path, true),
        None => match source_module_body_path(infer_common_module_text_path(&xml_path)) {
            Some(path) => (path, true),
            None => (infer_common_module_text_path(&xml_path), false),
        },
    };

    let dependency = compile_mssql_source(
        &axes,
        &module_id,
        &xml_path.to_string_lossy(),
        SourcePayload::CommonModuleMetadataXml { xml: &xml },
    )?;
    let required = required_base_key(&dependency, "CommonModule metadata XML")?;
    let base_metadata_blob = fetch_config_blob(sql, database, required.as_str())?;
    let packed_metadata = compile_common_module_descriptor_blob(&base_metadata_blob, &xml)?;
    let module_body_id = format!("{module_id}.0");
    let (text_bytes, module_blob, module_blob_sha256) = if has_module_body {
        let packed_module =
            pack_module_body_source_with_source(&text_path, &module_body_id, &axes, source)?;
        (
            packed_module.text_bytes,
            packed_module.blob,
            packed_module.output_sha256,
        )
    } else {
        (0, Vec::new(), String::new())
    };

    Ok(PreparedCommonModuleObjectStage {
        module_id,
        module_body_id,
        has_module_body,
        xml: xml_path,
        text: text_path,
        properties: packed_metadata.properties,
        metadata_plain_bytes: packed_metadata.plain_bytes,
        metadata_blob: packed_metadata.blob,
        metadata_blob_sha256: packed_metadata.output_sha256,
        text_bytes,
        module_blob,
        module_blob_sha256,
    })
}

fn stage_prepared_common_module_objects(
    sql: &SqlExec,
    database: &str,
    prepared: Vec<PreparedCommonModuleObjectStage>,
    replace_config_save: bool,
    script_output: Option<PathBuf>,
    default_script_name: &str,
) -> Result<StageCommonModuleObjectsReport> {
    if !replace_config_save {
        return Err(anyhow!(
            "staging deletes existing ConfigSave rows; pass --replace-config-save"
        ));
    }
    if prepared.is_empty() {
        return Err(anyhow!("at least one common module object must be staged"));
    }
    ensure_unique_common_module_object_ids(&prepared)?;

    let changes = prepared
        .iter()
        .flat_map(PreparedCommonModuleObjectStage::row_ids)
        .collect::<Vec<_>>();
    let versions_blob = fetch_classified_versions_blob(
        sql,
        database,
        &legacy_non_xml_compile_axes(),
        changes.len(),
    )?;
    let patched_versions = patch_versions_blob_bytes(&versions_blob, &changes, true)?;

    let before = storage_table_stats(sql, database, "ConfigSave")?;
    let script =
        script_output.unwrap_or_else(|| default_stage_script_path(database, default_script_name));
    if let Some(parent) = script.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let statements =
        build_stage_common_module_objects_sql(database, &prepared, &patched_versions.blob);
    fs::write(&script, statements)
        .with_context(|| format!("failed to write {}", script.display()))?;
    run_sql_file(sql, &script)?;

    let after = storage_table_stats(sql, database, "ConfigSave")?;
    let modules = prepared
        .into_iter()
        .map(|module| StagedCommonModuleObjectReport {
            module_id: module.module_id,
            module_body_id: module.module_body_id,
            xml: module.xml,
            text: module.text,
            properties: module.properties,
            metadata_plain_bytes: module.metadata_plain_bytes,
            metadata_blob: GeneratedBlobReport {
                bytes: module.metadata_blob.len(),
                sha256: module.metadata_blob_sha256,
            },
            text_bytes: module.text_bytes,
            module_blob: GeneratedBlobReport {
                bytes: module.module_blob.len(),
                sha256: module.module_blob_sha256,
            },
        })
        .collect();

    Ok(StageCommonModuleObjectsReport {
        database: database.to_string(),
        modules,
        script,
        before,
        after,
        versions_blob: GeneratedBlobReport {
            bytes: patched_versions.blob.len(),
            sha256: patched_versions.output_sha256,
        },
        version_replacements: patched_versions.replacements,
    })
}

fn stage_common_module_specs(
    sql: &SqlExec,
    database: &str,
    specs: Vec<CommonModuleStageSpec>,
    replace_config_save: bool,
    script_output: Option<PathBuf>,
) -> Result<StageCommonModulesReport> {
    if !replace_config_save {
        return Err(anyhow!(
            "staging deletes existing ConfigSave rows; pass --replace-config-save"
        ));
    }
    if specs.is_empty() {
        return Err(anyhow!("at least one common module must be staged"));
    }
    ensure_unique_module_ids(&specs)?;

    let prepared = parallel::install(|| {
        specs
            .into_par_iter()
            .map(|spec| {
                let module_body_id = format!("{}.0", spec.module_id);
                let packed_module = pack_module_body_source(
                    &spec.text,
                    &module_body_id,
                    &legacy_non_xml_compile_axes(),
                )?;
                Ok(PreparedCommonModuleStage {
                    spec,
                    module_body_id,
                    text_bytes: packed_module.text_bytes,
                    blob_sha256: packed_module.output_sha256,
                    blob: packed_module.blob,
                })
            })
            .collect::<Result<Vec<_>>>()
    })??;

    let changes = prepared
        .iter()
        .flat_map(|module| [module.spec.module_id.clone(), module.module_body_id.clone()])
        .collect::<Vec<_>>();
    let versions_blob = fetch_classified_versions_blob(
        sql,
        database,
        &legacy_non_xml_compile_axes(),
        changes.len(),
    )?;
    let patched_versions = patch_versions_blob_bytes(&versions_blob, &changes, true)?;

    let before = storage_table_stats(sql, database, "ConfigSave")?;
    let script = script_output.unwrap_or_else(|| {
        default_stage_script_path(database, &format!("common_modules_{}", prepared.len()))
    });
    if let Some(parent) = script.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let statements = build_stage_common_modules_sql(database, &prepared, &patched_versions.blob);
    fs::write(&script, statements)
        .with_context(|| format!("failed to write {}", script.display()))?;
    run_sql_file(sql, &script)?;

    let after = storage_table_stats(sql, database, "ConfigSave")?;
    let modules = prepared
        .into_iter()
        .map(|module| StagedCommonModuleReport {
            module_id: module.spec.module_id,
            module_body_id: module.module_body_id,
            text: module.spec.text,
            text_bytes: module.text_bytes,
            module_blob: GeneratedBlobReport {
                bytes: module.blob.len(),
                sha256: module.blob_sha256,
            },
        })
        .collect();

    Ok(StageCommonModulesReport {
        database: database.to_string(),
        modules,
        script,
        before,
        after,
        versions_blob: GeneratedBlobReport {
            bytes: patched_versions.blob.len(),
            sha256: patched_versions.output_sha256,
        },
        version_replacements: patched_versions.replacements,
    })
}

fn parse_common_module_specs(values: &[String]) -> Result<Vec<CommonModuleStageSpec>> {
    values
        .iter()
        .map(|value| {
            let (module_id, text) = value.split_once('=').ok_or_else(|| {
                anyhow!("module value must have the form <metadata-uuid>=<path>, got {value}")
            })?;
            let module_id = module_id.trim();
            if module_id.is_empty() {
                return Err(anyhow!("module id cannot be empty in {value}"));
            }
            let text = text.trim();
            if text.is_empty() {
                return Err(anyhow!("module text path cannot be empty in {value}"));
            }
            Ok(CommonModuleStageSpec {
                module_id: module_id.to_string(),
                text: PathBuf::from(text),
            })
        })
        .collect()
}

fn normalize_uuid_arg(value: &str) -> Result<String> {
    Ok(uuid::Uuid::parse_str(value.trim())?
        .hyphenated()
        .to_string())
}

fn ensure_unique_module_ids(specs: &[CommonModuleStageSpec]) -> Result<()> {
    let mut seen = BTreeSet::new();
    for spec in specs {
        if !seen.insert(spec.module_id.as_str()) {
            return Err(anyhow!("duplicate module id: {}", spec.module_id));
        }
    }
    Ok(())
}

fn ensure_unique_common_module_object_ids(
    modules: &[PreparedCommonModuleObjectStage],
) -> Result<()> {
    let mut seen = BTreeSet::new();
    for module in modules {
        if !seen.insert(module.module_id.as_str()) {
            return Err(anyhow!(
                "duplicate common module object id: {}",
                module.module_id
            ));
        }
        if !seen.insert(module.module_body_id.as_str()) {
            return Err(anyhow!(
                "duplicate common module body id: {}",
                module.module_body_id
            ));
        }
    }
    Ok(())
}

fn ensure_unique_metadata_object_ids(objects: &[PreparedMetadataObjectStage]) -> Result<()> {
    let mut seen = BTreeSet::new();
    for object in objects {
        if !seen.insert(object.object_id.as_str()) {
            return Err(anyhow!(
                "duplicate metadata object id: {}",
                object.object_id
            ));
        }
        for body in &object.body_rows {
            if !seen.insert(body.body_id.as_str()) {
                return Err(anyhow!("duplicate metadata body id: {}", body.body_id));
            }
        }
    }
    Ok(())
}

fn ensure_unique_source_stage_ids(
    metadata_objects: &[PreparedMetadataObjectStage],
    common_modules: &[PreparedCommonModuleObjectStage],
) -> Result<()> {
    let mut seen = BTreeSet::new();
    for object in metadata_objects {
        if !seen.insert(object.object_id.as_str()) {
            return Err(anyhow!(
                "duplicate metadata object id in source tree stage: {}",
                object.object_id
            ));
        }
        for body in &object.body_rows {
            if !seen.insert(body.body_id.as_str()) {
                return Err(anyhow!(
                    "duplicate metadata body id in source tree stage: {}",
                    body.body_id
                ));
            }
        }
    }
    for module in common_modules {
        if !seen.insert(module.module_id.as_str()) {
            return Err(anyhow!(
                "duplicate common module id in source tree stage: {}",
                module.module_id
            ));
        }
        if !seen.insert(module.module_body_id.as_str()) {
            return Err(anyhow!(
                "duplicate common module body id in source tree stage: {}",
                module.module_body_id
            ));
        }
    }
    Ok(())
}

fn source_metadata_xmls(
    manifest: &crate::source::SourceManifest,
    source_root: &Path,
) -> Vec<PathBuf> {
    manifest
        .files
        .iter()
        .filter(|file| is_stage_metadata_xml(&file.path))
        .map(|file| source_root.join(&file.path))
        .collect()
}

fn source_common_module_xmls(
    manifest: &crate::source::SourceManifest,
    source_root: &Path,
) -> Vec<PathBuf> {
    manifest
        .files
        .iter()
        .filter(|file| is_root_common_module_xml(&file.path))
        .map(|file| source_root.join(&file.path))
        .collect()
}

fn compare_shapes(
    left_name: &str,
    right_name: &str,
    left: &[TableShape],
    right: &[TableShape],
) -> MssqlCompareReport {
    let left_by_name = by_table_name(left);
    let right_by_name = by_table_name(right);
    let all_names = left_by_name
        .keys()
        .chain(right_by_name.keys())
        .cloned()
        .collect::<BTreeSet<_>>();

    let mut summary = MssqlCompareSummary {
        left_tables: left.len(),
        right_tables: right.len(),
        ..MssqlCompareSummary::default()
    };
    let mut differences = Vec::new();

    for name in all_names {
        match (left_by_name.get(&name), right_by_name.get(&name)) {
            (None, Some(_)) => {
                summary.missing_in_left += 1;
                differences.push(MssqlDifference {
                    kind: "missing_in_left".to_string(),
                    table: name,
                    detail: format!("exists in {right_name} only"),
                });
            }
            (Some(_), None) => {
                summary.missing_in_right += 1;
                differences.push(MssqlDifference {
                    kind: "missing_in_right".to_string(),
                    table: name,
                    detail: format!("exists in {left_name} only"),
                });
            }
            (Some(left), Some(right)) => {
                if left.row_count != right.row_count {
                    summary.row_count_differences += 1;
                    differences.push(MssqlDifference {
                        kind: "row_count".to_string(),
                        table: name.clone(),
                        detail: format!("{} rows vs {} rows", left.row_count, right.row_count),
                    });
                }
                if left.columns != right.columns {
                    summary.column_differences += 1;
                    differences.push(MssqlDifference {
                        kind: "columns".to_string(),
                        table: name.clone(),
                        detail: "column definitions differ".to_string(),
                    });
                }
                if left.row_checksum != right.row_checksum {
                    summary.checksum_differences += 1;
                    differences.push(MssqlDifference {
                        kind: "checksum".to_string(),
                        table: name,
                        detail: format!(
                            "row checksum {:?} vs {:?}",
                            left.row_checksum, right.row_checksum
                        ),
                    });
                }
            }
            (None, None) => unreachable!("table union cannot produce an empty match"),
        }
    }

    MssqlCompareReport {
        left: left_name.to_string(),
        right: right_name.to_string(),
        same: differences.is_empty(),
        summary,
        differences,
    }
}

fn load_table_shapes(sql: &SqlExec, database: &str) -> Result<Vec<TableShape>> {
    let query = format!(
        "SET NOCOUNT ON; USE {db};\n\
         SELECT t.name AS table_name,\n\
                ISNULL(SUM(CASE WHEN ps.index_id IN (0, 1) THEN ps.row_count ELSE 0 END), 0) AS row_count,\n\
                CHECKSUM_AGG(BINARY_CHECKSUM(*)) AS row_checksum,\n\
                JSON_QUERY((\n\
                    SELECT c.name,\n\
                           TYPE_NAME(c.user_type_id) AS type_name,\n\
                           c.max_length,\n\
                           c.precision,\n\
                           c.scale,\n\
                           CONVERT(bit, c.is_nullable) AS is_nullable\n\
                    FROM sys.columns c\n\
                    WHERE c.object_id = t.object_id\n\
                    ORDER BY c.column_id\n\
                    FOR JSON PATH\n\
                )) AS columns\n\
         FROM sys.tables t\n\
         LEFT JOIN sys.dm_db_partition_stats ps ON ps.object_id = t.object_id AND ps.index_id IN (0, 1)\n\
         GROUP BY t.object_id, t.name\n\
         ORDER BY t.name\n\
         FOR JSON PATH;",
        db = quote_ident(database)
    );
    let json = query_json_required(sql, &query, &format!("load_table_shapes({database})"))?;
    serde_json::from_str(&json)
        .with_context(|| format!("failed to parse table JSON for {database}"))
}

fn load_database_files(sql: &SqlExec, database: &str) -> Result<Vec<DatabaseFile>> {
    let query = format!(
        "SET NOCOUNT ON; USE {db}; SELECT name, type_desc, physical_name FROM sys.database_files FOR JSON PATH;",
        db = quote_ident(database)
    );
    let json = query_json_required(sql, &query, &format!("load_database_files({database})"))?;
    serde_json::from_str(&json).with_context(|| format!("failed to parse file JSON for {database}"))
}

fn storage_table_stats(sql: &SqlExec, database: &str, table: &str) -> Result<StorageTableManifest> {
    let query = format!(
        "SET NOCOUNT ON; USE {db}; SELECT N'{table}' AS table_name, COUNT_BIG(*) AS row_count, ISNULL(SUM(CONVERT(bigint, DATALENGTH(BinaryData))), 0) AS binary_bytes, CONVERT(bigint, CHECKSUM_AGG(BINARY_CHECKSUM(*))) AS row_checksum FROM {table_ident} FOR JSON PATH;",
        db = quote_ident(database),
        table = quote_string(table),
        table_ident = quote_ident(table),
    );
    let json = query_json_required(sql, &query, &format!("storage_table_stats({table})"))?;
    let mut values: Vec<StorageTableManifest> = serde_json::from_str(&json)
        .with_context(|| format!("failed to parse storage stats JSON for {table}"))?;
    let mut value = values
        .pop()
        .ok_or_else(|| anyhow!("storage stats query returned no rows for {table}"))?;
    value.file_name = format!("{table}.bcp");
    Ok(value)
}

fn configsave_row_digests(sql: &SqlExec, database: &str) -> Result<Vec<ConfigSaveRowDigest>> {
    config_row_digests(sql, database, "ConfigSave")
}

fn config_row_digests(
    sql: &SqlExec,
    database: &str,
    table: &str,
) -> Result<Vec<ConfigSaveRowDigest>> {
    let query = format!(
        "SET NOCOUNT ON; USE {db};\n\
         SELECT FileName AS file_name,\n\
                PartNo AS part_no,\n\
                DataSize AS data_size,\n\
                DATALENGTH(BinaryData) AS binary_bytes,\n\
                CONVERT(varchar(64), HASHBYTES('SHA2_256', BinaryData), 2) AS sha256\n\
         FROM {table_ident}\n\
         ORDER BY FileName, PartNo\n\
         FOR JSON PATH;",
        db = quote_ident(database),
        table_ident = quote_ident(table),
    );
    // A top-level `FOR JSON PATH` over no rows returns no result row at all
    // (sqlcmd prints nothing but the database-context diagnostic); the query
    // has succeeded, so this is the canonical empty digest set.
    let Some(json) = query_json(
        sql,
        &query,
        &format!("config_row_digests({table}, {database})"),
    )?
    else {
        return Ok(Vec::new());
    };
    serde_json::from_str(&json)
        .with_context(|| format!("failed to parse {table} digests JSON for {database}"))
}

fn diff_activation_rows(
    before: Vec<ConfigSaveRowDigest>,
    after: Vec<ConfigSaveRowDigest>,
) -> MssqlActivationRowsDiff {
    let key = |row: &ConfigSaveRowDigest| (row.file_name.clone(), row.part_no);
    let before = before
        .into_iter()
        .map(|row| (key(&row), row))
        .collect::<BTreeMap<_, _>>();
    let after = after
        .into_iter()
        .map(|row| (key(&row), row))
        .collect::<BTreeMap<_, _>>();
    let inserted = after
        .iter()
        .filter(|(key, _)| !before.contains_key(*key))
        .map(|(_, row)| row.clone())
        .collect();
    let deleted = before
        .iter()
        .filter(|(key, _)| !after.contains_key(*key))
        .map(|(_, row)| row.clone())
        .collect();
    let changed = before
        .iter()
        .filter_map(|(key, before)| {
            let after = after.get(key)?;
            (before.data_size != after.data_size
                || before.binary_bytes != after.binary_bytes
                || before.sha256 != after.sha256)
                .then(|| MssqlActivationRowChange {
                    before: before.clone(),
                    after: after.clone(),
                })
        })
        .collect();
    MssqlActivationRowsDiff {
        inserted,
        deleted,
        changed,
    }
}

/// A constants set's form record is a delta against the target's always-used
/// flags, which only the target's rows hold: every path that compiles forms
/// against a database installs this reader, asked once, and only when a
/// constants set is compiled. `IBCMD_RS_ALWAYS_USED_CONSTANTS` still
/// overrides it; an empty infobase (`--base-free`, `audit-empty-stage`)
/// never installs it and clears the flags instead.
fn install_always_used_constants_source(sql: &SqlExec, database: &str, source_root: Option<&Path>) {
    let sql = sql.clone();
    let database = database.to_string();
    let source_root = source_root.map(Path::to_path_buf);
    crate::module_blob::set_always_used_constants_source(move || {
        target_always_used_constants(&sql, &database, source_root.as_deref())
    });
}

/// The constants the target flags always-used (slot 11 of each constant's
/// row), sorted: every constant the target's Configuration row lists, and
/// every constant of the tree. A row that is missing or does not read counts
/// as not flagged.
fn target_always_used_constants(
    sql: &SqlExec,
    database: &str,
    source_root: Option<&Path>,
) -> Vec<String> {
    let fetch = |name: &str| {
        fetch_config_blob(sql, database, name)
            .ok()
            .and_then(|blob| crate::module_blob::inflate_raw(&blob).ok())
    };
    let mut constants = BTreeSet::new();
    let listed = fetch("root")
        .and_then(|root| crate::metadata_model::brace::parse_row(&root).ok())
        .and_then(|root| {
            root.at(&[1])
                .and_then(|uuid| uuid.as_atom())
                .map(str::to_string)
        })
        .and_then(|configuration| fetch(&configuration))
        .and_then(|row| crate::metadata_model::brace::parse_row(&row).ok())
        .and_then(|row| crate::metadata_model::export::configuration_objects(&row).ok());
    constants.extend(
        listed
            .unwrap_or_default()
            .into_iter()
            .filter(|(kind, _)| kind == "Constant")
            .map(|(_, uuid)| uuid),
    );
    if let Some(Ok(entries)) = source_root.map(|root| fs::read_dir(root.join("Constants"))) {
        for path in entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
        {
            if path.extension().is_some_and(|extension| extension == "xml")
                && let Ok(xml) = fs::read(&path)
                && let Ok(properties) = parse_simple_metadata_xml_properties(&xml)
            {
                constants.insert(properties.uuid);
            }
        }
    }
    // Held in memory (a bulk stage) or in files, a row costs nothing; a
    // per-row stage asks for them a hundred at a time.
    let in_hand = offline_compile::container(sql)
        || std::env::var_os("IBCMD_RS_BASE_ROWS_DIR").is_some()
        || PREFETCHED_BASE_ROWS
            .get()
            .is_some_and(|(prefetched, _)| prefetched == database);
    let rows: Vec<(String, Vec<u8>)> = if in_hand {
        constants
            .iter()
            .filter_map(|uuid| fetch(uuid).map(|plain| (uuid.clone(), plain)))
            .collect()
    } else {
        let names = constants.iter().cloned().collect::<Vec<_>>();
        fetch_config_blobs_for_files(sql, database, &names)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|row| {
                let blob = decode_hex(&row.binary_hex).ok()?;
                let plain = crate::module_blob::inflate_raw(&blob).ok()?;
                Some((row.file_name.to_ascii_lowercase(), plain))
            })
            .collect()
    };
    let mut flagged = rows
        .into_iter()
        .filter(|(uuid, plain)| {
            crate::mssql_dump::constant_row_always_used(&String::from_utf8_lossy(plain), uuid)
                == Some(true)
        })
        .map(|(uuid, _)| uuid)
        .collect::<Vec<_>>();
    flagged.sort();
    flagged
}

/// The online generations active in `database`, oldest first (empty when there
/// is none), asked once per process: the history a stage reads its base rows
/// through ([`fetch_effective_blob`]).
fn active_generation_history(sql: &SqlExec, database: &str) -> Result<std::sync::Arc<Vec<String>>> {
    static HISTORIES: std::sync::LazyLock<
        std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<Vec<String>>>>,
    > = std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Some(found) = HISTORIES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(database)
    {
        return Ok(found.clone());
    }
    ensure_online("run a query")?;
    let history = std::sync::Arc::new(crate::mssql_dump::active_generation_history(sql, database)?);
    HISTORIES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(database.to_owned(), history.clone());
    Ok(history)
}

/// Part 0 of the plain row `published` names and of every alias of it, in any
/// generation: `(stored name, DataSize, bytes)`.
fn fetch_effective_candidates(
    sql: &SqlExec,
    database: &str,
    published: &str,
) -> Result<Vec<(String, i64, Vec<u8>)>> {
    ensure_online("run a query")?;
    let pattern = crate::mssql_effective_row::alias_pattern(published);
    if let SqlBackend::Client(client) = sql.backend() {
        let query = format!(
            "SELECT FileName, DataSize, BinaryData FROM {db}.dbo.Config \
             WHERE PartNo = 0 AND (FileName = @P1 OR FileName LIKE @P2 ESCAPE N'\\')",
            db = quote_ident(database),
        );
        let mut found = Vec::new();
        client.read_rows(
            &query,
            &[SqlParam::Text(published), SqlParam::Text(&pattern)],
            &mut |mut row| {
                found.push((row.take_text(0)?, row.i64(1)?, row.take_binary(2)?));
                Ok(())
            },
        )?;
        return Ok(found);
    }
    let query = format!(
        "SET NOCOUNT ON; USE {db};\n\
         SELECT COALESCE((\n\
             SELECT FileName AS file_name,\n\
                    DataSize AS data_size,\n\
                    CONVERT(varchar(max), BinaryData, 2) AS binary_hex\n\
             FROM Config\n\
             WHERE PartNo = 0 AND (FileName = N'{name}' OR FileName LIKE N'{pattern}' ESCAPE N'\\')\n\
             FOR JSON PATH\n\
         ), '[]');",
        db = quote_ident(database),
        name = quote_string(published),
        pattern = quote_string(&pattern),
    );
    let json = query_json_required(
        sql,
        &query,
        &format!("fetch_effective_candidates({published})"),
    )?;
    let rows: Vec<BinaryBlobRow> = serde_json::from_str(&json)
        .with_context(|| format!("failed to parse Config blob JSON for {published}"))?;
    rows.into_iter()
        .map(|row| Ok((row.file_name, row.data_size, decode_hex(&row.binary_hex)?)))
        .collect()
}

/// Part 0 of the row the platform reads for `published` when online generations
/// are active: the alias of the newest generation that carries it, else the
/// plain row. `None` when neither exists.
///
/// A stage patches base rows, and builds the next generation's `versions` from
/// one; reading the plain rows there sent the version of every object an earlier
/// generation had changed back to what it was before that generation (#416).
fn fetch_effective_row(
    sql: &SqlExec,
    database: &str,
    published: &str,
    history: &[String],
) -> Result<Option<Vec<u8>>> {
    let candidates = fetch_effective_candidates(sql, database, published)?;
    let Some((stored, (data_size, bytes))) = crate::mssql_effective_row::pick(
        published,
        history,
        candidates
            .into_iter()
            .map(|(name, size, bytes)| (name, (size, bytes))),
    ) else {
        return Ok(None);
    };
    if bytes.len() as i64 != data_size {
        bail!(
            "Config row {stored} DataSize {data_size} does not match BinaryData length {}",
            bytes.len()
        );
    }
    Ok(Some(bytes))
}

/// Part 0 of the named Config rows, a hundred names a query; the rows the
/// platform reads when online generations are active ([`fetch_effective_row`]).
fn fetch_config_blobs_for_files(
    sql: &SqlExec,
    database: &str,
    file_names: &[String],
) -> Result<Vec<BinaryBlobRow>> {
    let mut rows = Vec::new();
    let unique = file_names
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let history = active_generation_history(sql, database)?;
    if !history.is_empty() {
        for name in &unique {
            if let Some(bytes) = fetch_effective_row(sql, database, name, &history)? {
                rows.push(BinaryBlobRow {
                    file_name: name.clone(),
                    data_size: bytes.len() as i64,
                    binary_hex: encode_hex(&bytes),
                });
            }
        }
        return Ok(rows);
    }
    for chunk in unique.chunks(100) {
        let selected = chunk
            .iter()
            .map(|file_name| format!("N'{}'", quote_string(file_name)))
            .collect::<Vec<_>>()
            .join(",");
        if let SqlBackend::Client(client) = sql.backend() {
            ensure_online("run a query")?;
            let query = format!(
                "SELECT FileName, DataSize, BinaryData FROM {db}.dbo.Config \
                 WHERE PartNo = 0 AND FileName IN ({selected}) ORDER BY FileName",
                db = quote_ident(database),
            );
            client.read_rows(&query, &[], &mut |mut row| {
                rows.push(BinaryBlobRow {
                    file_name: row.take_text(0)?,
                    data_size: row.i64(1)?,
                    binary_hex: encode_hex(row.binary(2)?),
                });
                Ok(())
            })?;
            continue;
        }
        let query = format!(
            "SET NOCOUNT ON; USE {db};\n\
             SELECT COALESCE((\n\
                 SELECT FileName AS file_name,\n\
                        DataSize AS data_size,\n\
                        CONVERT(varchar(max), BinaryData, 2) AS binary_hex\n\
                 FROM Config\n\
                 WHERE PartNo = 0 AND FileName IN ({selected})\n\
                 ORDER BY FileName\n\
                 FOR JSON PATH\n\
             ), '[]');",
            db = quote_ident(database),
        );
        let json = query_json_required(
            sql,
            &query,
            &format!("fetch_config_blobs_for_files({database})"),
        )?;
        let mut chunk_rows: Vec<BinaryBlobRow> = serde_json::from_str(&json)
            .with_context(|| format!("failed to parse Config blob JSON for {database}"))?;
        rows.append(&mut chunk_rows);
    }
    Ok(rows)
}

/// Part 0 of every Config row of one database, read in bulk before a
/// `--bulk` stage; `fetch_config_blob` answers from it first.
static PREFETCHED_BASE_ROWS: std::sync::OnceLock<(
    String,
    std::collections::HashMap<String, std::sync::Arc<Vec<u8>>>,
)> = std::sync::OnceLock::new();

/// Use the guard's folder reader, including its part numbering checks.
fn folder_part0_rows(dir: &Path) -> Result<std::collections::HashMap<String, Vec<u8>>> {
    let _engine = ibcmd_cancel::engine();
    crate::mssql_dump::with_rows_dir_table(dir, |_| {
        crate::mssql_dump::fetch_config_part0_rows(&SqlExec::detached("folder only"), "")
    })
}

/// The rows a bulk stage has read of `database`, when it has.
fn prefetched_base_rows(
    database: &str,
) -> Option<&'static std::collections::HashMap<String, std::sync::Arc<Vec<u8>>>> {
    PREFETCHED_BASE_ROWS
        .get()
        .filter(|(prefetched, _)| prefetched == database)
        .map(|(_, rows)| rows)
}

/// What the online update a target has pending publishes for a row, against the
/// plain row that stays in the table (`delta_stage`): the bytes of the alias row,
/// or that the two are the same. A row kept in parts is not judged (only its
/// first part is read).
fn pending_update_row(database: &str, name: &str) -> delta_stage::Pending {
    let (Some((aliased, aliases)), Some((prefetched, rows))) =
        (BASE_ROW_ALIASES.get(), PREFETCHED_BASE_ROWS.get())
    else {
        return delta_stage::Pending::No;
    };
    if aliased != database || prefetched != database {
        return delta_stage::Pending::No;
    }
    let Some((plain_name, alias)) = aliases
        .iter()
        .find(|(published, _)| published.eq_ignore_ascii_case(name))
    else {
        return delta_stage::Pending::No;
    };
    let (Some(plain), Some(published)) = (rows.get(plain_name.as_str()), rows.get(alias.as_str()))
    else {
        return delta_stage::Pending::No;
    };
    if plain.len() >= CONFIG_ROW_PART_BYTES || published.len() >= CONFIG_ROW_PART_BYTES {
        return delta_stage::Pending::No;
    }
    if plain == published {
        delta_stage::Pending::Same
    } else {
        delta_stage::Pending::Replaces(published.as_ref().clone())
    }
}

/// Published name -> alias row, for the rows of `PREFETCHED_BASE_ROWS`' database
/// that an active dynamic generation publishes under another name.
static BASE_ROW_ALIASES: std::sync::OnceLock<(String, std::collections::BTreeMap<String, String>)> =
    std::sync::OnceLock::new();

/// Set by a stage that must not reach SQL Server: `--script-only` with its
/// base rows read from `IBCMD_RS_BASE_ROWS_DIR`, or `--base-free
/// --script-only`. A base row missing from the directory is then a missing
/// row, not a query, and every request fails instead of connecting.
static OFFLINE_STAGE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn ensure_online(action: &str) -> Result<()> {
    if offline_compile::active() || OFFLINE_STAGE.load(std::sync::atomic::Ordering::Relaxed) {
        bail!("an offline --script-only stage would connect to SQL Server to {action}");
    }
    Ok(())
}

/// ConfigSave statistics a run did not query (a `--script-only` stage
/// changes nothing to measure).
fn unqueried_storage_table_stats(table: &str) -> StorageTableManifest {
    StorageTableManifest {
        table_name: table.to_string(),
        file_name: String::new(),
        row_count: -1,
        binary_bytes: -1,
        row_checksum: None,
    }
}

/// The error text of a base-row read in a base-free stage; the audit reads
/// the row name back out of it.
const BASE_FREE_MISSING_ROW: &str = "base-free stage has no base Config row";

/// Whether a writer working through `sql` has no base row to fall back on: a
/// whole base-free stage or one object compiled base-free inside a patch stage.
/// Both pass `SqlExec::detached(BASE_FREE_MISSING_ROW)` to every body writer.
fn base_free(sql: &SqlExec) -> bool {
    sql.detached_reason() == Some(BASE_FREE_MISSING_ROW)
}

/// Part 0 of one Config row: from the bulk prefetch, the lab row folder, or
/// a query.
fn fetch_config_blob(sql: &SqlExec, database: &str, file_name: &str) -> Result<Vec<u8>> {
    if base_free(sql) {
        bail!("{BASE_FREE_MISSING_ROW} {file_name}");
    }
    read_config_blob(sql, database, file_name)?
        .ok_or_else(|| anyhow!("Config row not found: {file_name}"))
}

/// A missing row is allowed when compiling a new object; read failures still abort the stage.
fn read_config_blob(sql: &SqlExec, database: &str, file_name: &str) -> Result<Option<Vec<u8>>> {
    if offline_compile::container(sql) {
        return offline_compile::row(file_name);
    }
    if let Some((prefetched_database, rows)) = PREFETCHED_BASE_ROWS.get()
        && prefetched_database == database
    {
        // What the storage publishes under this name: an active dynamic
        // generation's alias when it has one.
        let stored = BASE_ROW_ALIASES
            .get()
            .filter(|(aliased_database, _)| aliased_database == database)
            .and_then(|(_, aliases)| aliases.get(file_name))
            .map_or(file_name, String::as_str);
        return Ok(rows.get(stored).map(|bytes| bytes.as_ref().clone()));
    }
    // A dry run over a large tree fetches thousands of base rows one query
    // at a time (ERP УХ: over an hour through sqlcmd).
    // `IBCMD_RS_BASE_ROWS_DIR` names a `mssql-dump-config --write-binary-rows`
    // table directory of the same database (`<file name>__part0.bin`), read
    // in place of the query.
    if let Some(dir) = std::env::var_os("IBCMD_RS_BASE_ROWS_DIR") {
        let path = PathBuf::from(dir).join(format!("{file_name}__part0.bin"));
        match fs::read(&path) {
            Ok(bytes) => return Ok(Some(bytes)),
            // Offline, the directory is the whole table.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if OFFLINE_STAGE.load(std::sync::atomic::Ordering::Relaxed) {
                    return Ok(None);
                }
            }
            Err(error) => return Err(error).with_context(|| format!("read {}", path.display())),
        }
    }
    let history = active_generation_history(sql, database)?;
    if !history.is_empty() {
        return fetch_effective_row(sql, database, file_name, &history);
    }
    if let SqlBackend::Client(client) = sql.backend() {
        ensure_online("run a query")?;
        let query = format!(
            "SELECT DataSize, BinaryData FROM {db}.dbo.Config WHERE FileName = @P1 AND PartNo = 0",
            db = quote_ident(database),
        );
        let mut row = None;
        client.read_rows(&query, &[SqlParam::Text(file_name)], &mut |mut found| {
            if row.is_none() {
                row = Some((found.i64(0)?, found.take_binary(1)?));
            }
            Ok(())
        })?;
        let Some((data_size, bytes)) = row else {
            return Ok(None);
        };
        if bytes.len() as i64 != data_size {
            bail!(
                "Config row {file_name} DataSize {data_size} does not match BinaryData length {}",
                bytes.len()
            );
        }
        return Ok(Some(bytes));
    }
    let query = format!(
        "SET NOCOUNT ON; USE {db};\n\
         SELECT COALESCE((\n\
             SELECT FileName AS file_name,\n\
                    DataSize AS data_size,\n\
                    CONVERT(varchar(max), BinaryData, 2) AS binary_hex\n\
             FROM Config\n\
             WHERE FileName = N'{file_name}' AND PartNo = 0\n\
             FOR JSON PATH\n\
         ), '[]');",
        db = quote_ident(database),
        file_name = quote_string(file_name),
    );
    let json = query_json_required(sql, &query, &format!("fetch_config_blob({file_name})"))?;
    let mut rows: Vec<BinaryBlobRow> = serde_json::from_str(&json)
        .with_context(|| format!("failed to parse Config blob JSON for {file_name}"))?;
    let Some(row) = rows.pop() else {
        return Ok(None);
    };
    let bytes = decode_hex(&row.binary_hex)?;
    if bytes.len() != row.data_size as usize {
        return Err(anyhow!(
            "Config row {} DataSize {} does not match BinaryData length {}",
            row.file_name,
            row.data_size,
            bytes.len()
        ));
    }
    Ok(Some(bytes))
}

fn database_exists(sql: &SqlExec, database: &str) -> Result<bool> {
    let query = format!(
        "SET NOCOUNT ON; SELECT COUNT(*) FROM sys.databases WHERE name = N'{}';",
        quote_string(database)
    );
    ensure_online("run a query")?;
    match sql.backend() {
        SqlBackend::Client(client) => Ok(client
            .query_scalar(&query, &[])?
            .and_then(|count| count.as_i64())
            .unwrap_or_default()
            > 0),
        SqlBackend::Tools(tools) => {
            let stdout = sqlcmd_capture(sql, tools, &query)?;
            Ok(first_i32(&stdout).unwrap_or_default() > 0)
        }
    }
}

fn resolve_sqlcmd_password(
    user: Option<&str>,
    password: Option<&str>,
    password_env: &str,
) -> Option<String> {
    user?;
    password
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| std::env::var(password_env).ok())
}

/// Preserve the import certificate policy for target inspection and either
/// staging mode, through both the built-in client and sqlcmd.
pub(crate) fn source_stage_sql(args: &MssqlStageSourceObjectsArgs) -> Result<SqlExec> {
    let password = resolve_sqlcmd_password(
        args.sql_user.as_deref(),
        args.sql_pwd.as_deref(),
        &args.sql_pwd_env,
    );
    stage_sql_with_certificate_policy(
        args.sqlcmd.as_deref(),
        args.bcp_executable.as_deref(),
        &args.server,
        args.sql_user.as_deref(),
        password.as_deref(),
        &args.sql_pwd_env,
        args.trust_server_certificate,
    )
}

pub(crate) fn guarded_online_undo_sql(
    server: &str,
    user: Option<&str>,
    password: Option<&str>,
    trust_server_certificate: bool,
) -> Result<SqlExec> {
    // Pooled connections return to their login database. Keep idle connections
    // out of the database whose session census must be empty during undo.
    SqlExec::sql_server(SqlTarget {
        server: server.to_owned(),
        database: Some("master".to_owned()),
        login: SqlLogin::from_user(user, password),
        trust_server_certificate,
    })
}

fn stage_sql_with_certificate_policy(
    sqlcmd: Option<&Path>,
    bcp: Option<&Path>,
    server: &str,
    user: Option<&str>,
    password: Option<&str>,
    password_env: &str,
    trust_server_certificate: bool,
) -> Result<SqlExec> {
    SqlExec::from_options(SqlOptions {
        sqlcmd,
        bcp,
        server,
        user,
        password,
        password_env,
        trust_server_certificate,
    })
}

fn by_table_name(tables: &[TableShape]) -> BTreeMap<String, &TableShape> {
    tables
        .iter()
        .map(|table| (table.table_name.clone(), table))
        .collect()
}

/// Runs statements that return nothing (`sqlcmd -Q` on the `--sqlcmd` path).
fn run_sql(sql: &SqlExec, statement: &str) -> Result<()> {
    ensure_online("run a statement")?;
    let tools = match sql.backend() {
        SqlBackend::Client(client) => return client.execute(statement, &[]).map(drop),
        SqlBackend::Tools(tools) => tools,
    };
    let output = sqlcmd_command(sql, tools, statement)
        .output()
        .with_context(|| format!("failed to launch sqlcmd at {}", tools.sqlcmd.display()))?;
    if output.status.success() {
        return Ok(());
    }
    // sqlcmd writes error text to stdout as well as stderr, so surface both.
    Err(anyhow!(
        "sqlcmd failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    ))
}

/// The JSON document a `FOR JSON` query builds, `None` when it returned no
/// row (sqlcmd printed no `[`).
fn query_json(sql: &SqlExec, query: &str, context: &str) -> Result<Option<String>> {
    ensure_online("run a query")?;
    match sql.backend() {
        SqlBackend::Client(client) => client
            .query_json(query)
            .with_context(|| format!("{context}: the query failed")),
        SqlBackend::Tools(tools) => {
            let stdout = sqlcmd_capture(sql, tools, query)?;
            if !stdout.contains('[') {
                return Ok(None);
            }
            extract_json_array(&stdout, context).map(Some)
        }
    }
}

/// As [`query_json`], for a query that always returns a document.
fn query_json_required(sql: &SqlExec, query: &str, context: &str) -> Result<String> {
    match sql.backend() {
        // sqlcmd's output is searched for the array, whose absence it names.
        SqlBackend::Tools(tools) => {
            ensure_online("run a query")?;
            let stdout = sqlcmd_capture(sql, tools, query)?;
            extract_json_array(&stdout, context)
        }
        SqlBackend::Client(_) => query_json(sql, query, context)?
            .ok_or_else(|| anyhow!("{context}: the query returned no JSON document")),
    }
}

/// The output of `sqlcmd -Q`; a connection that never logged in ran nothing,
/// so it is retried: an ERP УХ audit issues thousands of these calls and died
/// after 80 minutes on one login timeout while the machine was busy.
fn sqlcmd_capture(sql: &SqlExec, tools: &SqlTools, query: &str) -> Result<String> {
    let mut attempt = 0u32;
    loop {
        let output = sqlcmd_command(sql, tools, query)
            .output()
            .with_context(|| format!("failed to launch sqlcmd at {}", tools.sqlcmd.display()))?;
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).to_string());
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        attempt += 1;
        if attempt < 6 && sqlcmd_failed_before_login(&stdout, &stderr) {
            std::thread::sleep(std::time::Duration::from_secs(u64::from(attempt) * 2));
            continue;
        }
        return Err(anyhow!("sqlcmd failed: stdout={stdout} stderr={stderr}"));
    }
}

/// True when sqlcmd reports that it could not open or log in to the server
/// connection at all (as opposed to a statement that ran and failed).
fn sqlcmd_failed_before_login(stdout: &str, stderr: &str) -> bool {
    let text = format!("{stdout}\n{stderr}");
    [
        "Login timeout expired",
        "HYT00",
        "08001",
        "TCP Provider",
        "Не удается завершить вход в систему",
        "Истекло время ожидания входа",
        "Named Pipes Provider",
    ]
    .iter()
    .any(|marker| text.contains(marker))
}

/// Runs a script file written for `sqlcmd -i`: through the built-in client
/// batch by batch (refusing sqlcmd's own commands and variables), or through
/// sqlcmd itself with `--sqlcmd`.
fn run_sql_file(sql: &SqlExec, script: &Path) -> Result<()> {
    ensure_online("run a script")?;
    let tools = match sql.backend() {
        SqlBackend::Client(client) => {
            let text = fs::read_to_string(script)
                .with_context(|| format!("failed to read {}", script.display()))?;
            return client
                .run_script(&text, ScriptVariables::Refuse)
                .with_context(|| format!("SQL script {} failed", script.display()));
        }
        SqlBackend::Tools(tools) => tools,
    };
    let output = sqlcmd_file_command(sql, tools, script)
        .output()
        .with_context(|| format!("failed to launch sqlcmd at {}", tools.sqlcmd.display()))?;
    if output.status.success() {
        return Ok(());
    }
    Err(anyhow!(
        "sqlcmd script failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    ))
}

fn run_bcp_out(
    bcp: &Path,
    server: &str,
    database: &str,
    table: &str,
    output: &Path,
    trust_cert: bool,
) -> Result<()> {
    let table_name = qualified_table(database, table);
    let command = bcp_command(bcp, &table_name, "out", output, server, trust_cert);
    run_bcp(command)
}

fn run_bcp_in(
    bcp: &Path,
    server: &str,
    database: &str,
    table: &str,
    input: &Path,
    trust_cert: bool,
) -> Result<()> {
    let table_name = qualified_table(database, table);
    let command = bcp_command(bcp, &table_name, "in", input, server, trust_cert);
    run_bcp(command)
}

fn bcp_command(
    bcp: &Path,
    table_name: &str,
    direction: &str,
    file: &Path,
    server: &str,
    trust_cert: bool,
) -> Command {
    let mut command = Command::new(bcp);
    command
        .arg(table_name)
        .arg(direction)
        .arg(file)
        .arg("-S")
        .arg(server)
        .arg("-T")
        .arg("-n");
    // bcp 18+ needs -u (trust server certificate) for encrypted connections to
    // a self-signed server; bcp 13 and earlier reject -u, so it stays opt-in.
    if trust_cert {
        command.arg("-u");
    }
    command.arg("-b").arg("1000");
    command
}

fn run_bcp(mut command: Command) -> Result<()> {
    ensure_online("run bcp")?;
    let program = command.get_program().to_string_lossy().to_string();
    let output = command
        .output()
        .with_context(|| format!("failed to launch bcp at {program}"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(anyhow!(
        "bcp failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    ))
}

fn sqlcmd_command(sql: &SqlExec, tools: &SqlTools, statement: &str) -> Command {
    let mut command = Command::new(&tools.sqlcmd);
    command.arg("-S").arg(sql.server());
    match sql.user() {
        Some(user) => {
            command.arg("-U").arg(user);
            if let Some(password) = sql.password() {
                command.env("SQLCMDPASSWORD", password);
            }
        }
        None => {
            command.arg("-E");
        }
    }
    if sql.trust_server_certificate() {
        command.arg("-C");
    }
    command
        .arg("-f")
        .arg("65001")
        .arg("-b")
        .arg("-w")
        .arg("65535")
        .arg("-y")
        .arg("0")
        .arg("-Y")
        .arg("0")
        .arg("-Q")
        .arg(statement);
    command
}

fn sqlcmd_file_command(sql: &SqlExec, tools: &SqlTools, script: &Path) -> Command {
    let mut command = Command::new(&tools.sqlcmd);
    command.arg("-S").arg(sql.server());
    match sql.user() {
        Some(user) => {
            command.arg("-U").arg(user);
            if let Some(password) = sql.password() {
                command.env("SQLCMDPASSWORD", password);
            }
        }
        None => {
            command.arg("-E");
        }
    }
    // `-a 32767`: the largest network packet sqlcmd can ask for (the server
    // grants 16 KiB on an encrypted connection). A batch may be 65 536 packets,
    // so the ceiling rises from 256 MiB to about 1 GiB on the wire -- room for
    // a staged batch holding one 61 MB add-in template alone (~250 MB as
    // UTF-16 hex text).
    if sql.trust_server_certificate() {
        command.arg("-C");
    }
    command
        .arg("-a")
        .arg("32767")
        .arg("-f")
        .arg("65001")
        .arg("-b")
        .arg("-w")
        .arg("65535")
        .arg("-y")
        .arg("0")
        .arg("-Y")
        .arg("0")
        .arg("-i")
        .arg(native_script_path(script));
    command
}

/// sqlcmd reads `-i F:/dir/script.sql` as the path `F:`; on Windows it gets
/// the backslash spelling.
fn native_script_path(script: &Path) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(script.to_string_lossy().replace('/', "\\"))
    } else {
        script.to_path_buf()
    }
}

fn first_i32(stdout: &str) -> Option<i32> {
    stdout
        .lines()
        .map(str::trim)
        .find_map(|line| line.parse::<i32>().ok())
}

fn extract_json_array(stdout: &str, context: &str) -> Result<String> {
    let start = stdout.find('[').ok_or_else(|| {
        anyhow!(
            "{context}: sqlcmd output does not contain JSON array: {}",
            summarize_text(stdout)
        )
    })?;
    let end = stdout.rfind(']').ok_or_else(|| {
        anyhow!(
            "{context}: sqlcmd output does not contain JSON array end: {}",
            summarize_text(stdout)
        )
    })?;
    Ok(stdout[start..=end]
        .chars()
        .filter(|ch| !ch.is_control())
        .collect())
}

fn summarize_text(text: &str) -> String {
    let summary: String = text.chars().take(400).collect();
    summary.replace('\r', "\\r").replace('\n', "\\n")
}

fn write_storage_manifest(output_dir: &Path, manifest: &StorageBundleManifest) -> Result<()> {
    let json = serde_json::to_string_pretty(manifest)?;
    fs::write(output_dir.join("bundle.json"), json).with_context(|| {
        format!(
            "failed to write {}",
            output_dir.join("bundle.json").display()
        )
    })
}

fn write_delta_manifest(output_dir: &Path, manifest: &DeltaBundleManifest) -> Result<()> {
    let json = serde_json::to_string_pretty(manifest)?;
    fs::write(output_dir.join("delta.json"), json).with_context(|| {
        format!(
            "failed to write {}",
            output_dir.join("delta.json").display()
        )
    })
}

fn read_storage_manifest(input_dir: &Path) -> Result<StorageBundleManifest> {
    let path = input_dir.join("bundle.json");
    let text =
        fs::read_to_string(&path).with_context(|| format!("failed to read {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("failed to parse {}", path.display()))
}

fn read_delta_manifest(input_dir: &Path) -> Result<DeltaBundleManifest> {
    let path = input_dir.join("delta.json");
    let text =
        fs::read_to_string(&path).with_context(|| format!("failed to read {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("failed to parse {}", path.display()))
}

fn validate_storage_manifest(manifest: &StorageBundleManifest) -> Result<()> {
    if manifest.format != "mssql-native-bcp-v1" {
        return Err(anyhow!(
            "unsupported storage bundle format: {}",
            manifest.format
        ));
    }
    let names = manifest
        .tables
        .iter()
        .map(|table| table.table_name.as_str())
        .collect::<BTreeSet<_>>();
    for required in storage_tables() {
        if !names.contains(required) {
            return Err(anyhow!("bundle is missing required table {required}"));
        }
    }
    Ok(())
}

fn validate_delta_manifest(manifest: &DeltaBundleManifest) -> Result<()> {
    if manifest.format != "mssql-configsave-delta-v1" {
        return Err(anyhow!(
            "unsupported delta bundle format: {}",
            manifest.format
        ));
    }
    if manifest.table.table_name != "ConfigSave" {
        return Err(anyhow!(
            "delta bundle must contain ConfigSave, got {}",
            manifest.table.table_name
        ));
    }
    if manifest.table.file_name != "ConfigSave.bcp" {
        return Err(anyhow!(
            "delta bundle points to unexpected file {}",
            manifest.table.file_name
        ));
    }
    if manifest.table.row_count != manifest.rows.len() as i64 {
        return Err(anyhow!(
            "delta manifest row_count {} does not match digest rows {}",
            manifest.table.row_count,
            manifest.rows.len()
        ));
    }
    Ok(())
}

fn compare_storage_table_manifests(
    expected: &StorageTableManifest,
    actual: &StorageTableManifest,
) -> Result<()> {
    if expected.table_name != actual.table_name {
        return Err(anyhow!(
            "table name mismatch: {} vs {}",
            expected.table_name,
            actual.table_name
        ));
    }
    if expected.row_count != actual.row_count {
        return Err(anyhow!(
            "row count mismatch for {}: {} vs {}",
            expected.table_name,
            expected.row_count,
            actual.row_count
        ));
    }
    if expected.binary_bytes != actual.binary_bytes {
        return Err(anyhow!(
            "binary byte mismatch for {}: {} vs {}",
            expected.table_name,
            expected.binary_bytes,
            actual.binary_bytes
        ));
    }
    if let Some(expected_checksum) = expected.row_checksum {
        if actual.row_checksum != Some(expected_checksum) {
            return Err(anyhow!(
                "row checksum mismatch for {}: {:?} vs {:?}",
                expected.table_name,
                expected.row_checksum,
                actual.row_checksum
            ));
        }
    }
    Ok(())
}

fn compare_storage_bundle_tables(
    expected: &[StorageTableManifest],
    actual: &[StorageTableManifest],
) -> Result<()> {
    let expected_by_name = expected
        .iter()
        .map(|table| (table.table_name.as_str(), table))
        .collect::<BTreeMap<_, _>>();
    let actual_by_name = actual
        .iter()
        .map(|table| (table.table_name.as_str(), table))
        .collect::<BTreeMap<_, _>>();

    for (name, expected_table) in expected_by_name {
        let actual_table = actual_by_name
            .get(name)
            .ok_or_else(|| anyhow!("imported bundle is missing table {name}"))?;
        compare_storage_table_manifests(expected_table, actual_table)?;
    }

    Ok(())
}

fn storage_tables() -> [&'static str; 2] {
    ["ConfigSave", "Params"]
}

fn build_stage_common_modules_sql(
    database: &str,
    modules: &[PreparedCommonModuleStage],
    versions_blob: &[u8],
) -> String {
    let versions_blob_hex = sql_hex(versions_blob);
    let expected_stable_rows = modules.len() + 2;
    let expected_total_rows = modules.len() * 2 + 3;
    let module_ids = modules
        .iter()
        .map(|module| format!("N'{}'", quote_string(&module.spec.module_id)))
        .collect::<Vec<_>>()
        .join(", ");
    let mut sql = format!(
        "SET NOCOUNT ON;\n\
         SET XACT_ABORT ON;\n\
         USE {db};\n\
         BEGIN TRAN;\n\
         DELETE FROM ConfigSave;\n\
         INSERT INTO ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
         SELECT FileName, DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), Attributes, DataSize, BinaryData, PartNo\n\
         FROM Config\n\
         WHERE FileName IN (N'root', N'version'{module_filter}) AND PartNo = 0;\n\
         IF @@ROWCOUNT <> {expected_stable_rows} THROW 51000, 'Unexpected number of stable Config rows copied into ConfigSave', 1;\n",
        db = quote_ident(database),
        module_filter = if module_ids.is_empty() {
            String::new()
        } else {
            format!(", {module_ids}")
        },
        expected_stable_rows = expected_stable_rows,
    );

    for (index, module) in modules.iter().enumerate() {
        let module_blob_hex = sql_hex(&module.blob);
        let error_number = 51001 + index;
        sql.push_str(&format!(
            "INSERT INTO ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
             SELECT N'{module_body_id}', DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), Attributes, {module_blob_len}, 0x{module_blob_hex}, PartNo\n\
             FROM Config\n\
             WHERE FileName = N'{module_body_id}' AND PartNo = 0;\n\
             IF @@ROWCOUNT <> 1 THROW {error_number}, 'Expected to insert module body row into ConfigSave', 1;\n",
            module_body_id = quote_string(&module.module_body_id),
            module_blob_len = module.blob.len(),
            module_blob_hex = module_blob_hex,
            error_number = error_number,
        ));
    }

    sql.push_str(&format!(
        "INSERT INTO ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
         SELECT N'versions', DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), Attributes, {versions_blob_len}, 0x{versions_blob_hex}, PartNo\n\
         FROM Config\n\
         WHERE FileName = N'versions' AND PartNo = 0;\n\
         IF @@ROWCOUNT <> 1 THROW 51998, 'Expected to insert versions row into ConfigSave', 1;\n\
         IF (SELECT COUNT_BIG(*) FROM ConfigSave) <> {expected_total_rows} THROW 51999, 'Unexpected ConfigSave row count after staging', 1;\n\
         COMMIT;\n",
        versions_blob_len = versions_blob.len(),
        versions_blob_hex = versions_blob_hex,
        expected_total_rows = expected_total_rows,
    ));

    sql
}

fn build_stage_common_module_metadata_sql(
    database: &str,
    module_id: &str,
    metadata_blob: &[u8],
    versions_blob: &[u8],
) -> String {
    let metadata_blob_hex = sql_hex(metadata_blob);
    let versions_blob_hex = sql_hex(versions_blob);
    format!(
        "SET NOCOUNT ON;\n\
         SET XACT_ABORT ON;\n\
         USE {db};\n\
         BEGIN TRAN;\n\
         DELETE FROM ConfigSave;\n\
         INSERT INTO ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
         SELECT FileName, DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), Attributes, DataSize, BinaryData, PartNo\n\
         FROM Config\n\
         WHERE FileName IN (N'root', N'version') AND PartNo = 0;\n\
         IF @@ROWCOUNT <> 2 THROW 52000, 'Unexpected number of stable Config rows copied into ConfigSave', 1;\n\
         INSERT INTO ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
         SELECT N'{module_id}', DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), Attributes, {metadata_blob_len}, 0x{metadata_blob_hex}, PartNo\n\
         FROM Config\n\
         WHERE FileName = N'{module_id}' AND PartNo = 0;\n\
         IF @@ROWCOUNT <> 1 THROW 52001, 'Expected to insert common module metadata row into ConfigSave', 1;\n\
         INSERT INTO ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
         SELECT N'versions', DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), Attributes, {versions_blob_len}, 0x{versions_blob_hex}, PartNo\n\
         FROM Config\n\
         WHERE FileName = N'versions' AND PartNo = 0;\n\
         IF @@ROWCOUNT <> 1 THROW 52002, 'Expected to insert versions row into ConfigSave', 1;\n\
         IF (SELECT COUNT_BIG(*) FROM ConfigSave) <> 4 THROW 52003, 'Unexpected ConfigSave row count after metadata staging', 1;\n\
         COMMIT;\n",
        db = quote_ident(database),
        module_id = quote_string(module_id),
        metadata_blob_len = metadata_blob.len(),
        metadata_blob_hex = metadata_blob_hex,
        versions_blob_len = versions_blob.len(),
        versions_blob_hex = versions_blob_hex,
    )
}

fn build_stage_common_module_objects_sql(
    database: &str,
    modules: &[PreparedCommonModuleObjectStage],
    versions_blob: &[u8],
) -> String {
    let versions_blob_hex = sql_hex(versions_blob);
    let expected_total_rows = modules
        .iter()
        .map(PreparedCommonModuleObjectStage::row_count)
        .sum::<usize>()
        + 3;
    let mut sql = format!(
        "SET NOCOUNT ON;\n\
         SET XACT_ABORT ON;\n\
         USE {db};\n\
         BEGIN TRAN;\n\
         DELETE FROM ConfigSave;\n\
         INSERT INTO ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
         SELECT FileName, DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), Attributes, DataSize, BinaryData, PartNo\n\
         FROM Config\n\
         WHERE FileName IN (N'root', N'version') AND PartNo = 0;\n\
         IF @@ROWCOUNT <> 2 THROW 53000, 'Unexpected number of stable Config rows copied into ConfigSave', 1;\n",
        db = quote_ident(database),
    );

    for (index, module) in modules.iter().enumerate() {
        let metadata_blob_hex = sql_hex(&module.metadata_blob);
        let module_blob_hex = sql_hex(&module.module_blob);
        let metadata_error = 53001 + index * 2;
        let body_error = metadata_error + 1;
        sql.push_str(&format!(
            "INSERT INTO ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
             SELECT N'{module_id}', DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), Attributes, {metadata_blob_len}, 0x{metadata_blob_hex}, PartNo\n\
             FROM Config\n\
             WHERE FileName = N'{module_id}' AND PartNo = 0;\n\
             IF @@ROWCOUNT <> 1 THROW {metadata_error}, 'Expected to insert common module metadata row into ConfigSave', 1;\n",
            module_id = quote_string(&module.module_id),
            metadata_blob_len = module.metadata_blob.len(),
            metadata_blob_hex = metadata_blob_hex,
            metadata_error = metadata_error,
        ));
        if module.has_module_body {
            sql.push_str(&format!(
                "INSERT INTO ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
                 SELECT N'{module_body_id}', DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), Attributes, {module_blob_len}, 0x{module_blob_hex}, PartNo\n\
                 FROM Config\n\
                 WHERE FileName = N'{module_body_id}' AND PartNo = 0;\n\
                 IF @@ROWCOUNT <> 1 THROW {body_error}, 'Expected to insert common module body row into ConfigSave', 1;\n",
                module_body_id = quote_string(&module.module_body_id),
                module_blob_len = module.module_blob.len(),
                module_blob_hex = module_blob_hex,
                body_error = body_error,
            ));
        }
    }

    sql.push_str(&format!(
        "INSERT INTO ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
         SELECT N'versions', DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), Attributes, {versions_blob_len}, 0x{versions_blob_hex}, PartNo\n\
         FROM Config\n\
         WHERE FileName = N'versions' AND PartNo = 0;\n\
         IF @@ROWCOUNT <> 1 THROW 53998, 'Expected to insert versions row into ConfigSave', 1;\n\
         IF (SELECT COUNT_BIG(*) FROM ConfigSave) <> {expected_total_rows} THROW 53999, 'Unexpected ConfigSave row count after common module object staging', 1;\n\
         COMMIT;\n",
        versions_blob_len = versions_blob.len(),
        versions_blob_hex = versions_blob_hex,
        expected_total_rows = expected_total_rows,
    ));

    sql
}

fn build_stage_metadata_objects_sql(
    database: &str,
    objects: &[PreparedMetadataObjectStage],
    versions_blob: &[u8],
) -> String {
    let versions_blob_hex = sql_hex(versions_blob);
    let body_row_count = objects
        .iter()
        .map(|object| object.body_rows.len())
        .sum::<usize>();
    let expected_total_rows = objects.len() + body_row_count + 3;
    let mut sql = format!(
        "SET NOCOUNT ON;\n\
         SET XACT_ABORT ON;\n\
         USE {db};\n\
         BEGIN TRAN;\n\
         DELETE FROM ConfigSave;\n\
         INSERT INTO ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
         SELECT FileName, DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), Attributes, DataSize, BinaryData, PartNo\n\
         FROM Config\n\
         WHERE FileName IN (N'root', N'version') AND PartNo = 0;\n\
         IF @@ROWCOUNT <> 2 THROW 54000, 'Unexpected number of stable Config rows copied into ConfigSave', 1;\n",
        db = quote_ident(database),
    );

    for (index, object) in objects.iter().enumerate() {
        let metadata_blob_hex = sql_hex(&object.metadata_blob);
        let error_number = 54001 + index;
        sql.push_str(&format!(
            "INSERT INTO ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
             SELECT N'{object_id}', DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), Attributes, {metadata_blob_len}, 0x{metadata_blob_hex}, PartNo\n\
             FROM Config\n\
             WHERE FileName = N'{object_id}' AND PartNo = 0;\n\
             IF @@ROWCOUNT <> 1 THROW {error_number}, 'Expected to insert metadata object row into ConfigSave', 1;\n",
            object_id = quote_string(&object.object_id),
            metadata_blob_len = object.metadata_blob.len(),
            metadata_blob_hex = metadata_blob_hex,
            error_number = error_number,
        ));
        for (body_index, body) in object.body_rows.iter().enumerate() {
            let body_error_number = 54501 + index * 10 + body_index;
            push_insert_metadata_body_row_sql(&mut sql, body, body_error_number, index, body_index);
        }
    }

    sql.push_str(&format!(
        "INSERT INTO ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
         SELECT N'versions', DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), Attributes, {versions_blob_len}, 0x{versions_blob_hex}, PartNo\n\
         FROM Config\n\
         WHERE FileName = N'versions' AND PartNo = 0;\n\
         IF @@ROWCOUNT <> 1 THROW 54998, 'Expected to insert versions row into ConfigSave', 1;\n\
         IF (SELECT COUNT_BIG(*) FROM ConfigSave) <> {expected_total_rows} THROW 54999, 'Unexpected ConfigSave row count after metadata object staging', 1;\n\
         COMMIT;\n",
        versions_blob_len = versions_blob.len(),
        versions_blob_hex = versions_blob_hex,
        expected_total_rows = expected_total_rows,
    ));

    sql
}

/// The hex digits of a binary constant in a staging script, broken into
/// lines of at most 64 KiB with T-SQL's backslash continuation. sqlcmd spends
/// time quadratic in a line's length -- one 43.6 MB add-in body took 18
/// minutes of a real БСП load -- and SQL Server joins the lines back into one
/// constant (`0x0102\<CRLF>0304` is `0x01020304`).
fn sql_hex(bytes: &[u8]) -> String {
    const LINE: usize = 64 * 1024;
    let hex = encode_hex(bytes);
    if hex.len() <= LINE {
        return hex;
    }
    let mut out = String::with_capacity(hex.len() + hex.len() / LINE * 3);
    for (index, chunk) in hex.as_bytes().chunks(LINE).enumerate() {
        if index > 0 {
            out.push_str("\\\r\n");
        }
        out.push_str(std::str::from_utf8(chunk).expect("hex is ASCII"));
    }
    out
}

fn push_insert_metadata_body_row_sql(
    sql: &mut String,
    body: &PreparedMetadataBodyStage,
    body_error_number: usize,
    object_index: usize,
    body_index: usize,
) {
    let body_blob_hex = sql_hex(&body.blob);
    let tag = format!("{object_index}_{body_index}");
    sql.push_str(&format!(
        "DECLARE @metadata_body_blob_{tag} varbinary(max) = 0x{body_blob_hex};\n\
         INSERT INTO ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
         SELECT N'{body_id}', DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), Attributes, {body_blob_len}, @metadata_body_blob_{tag}, PartNo\n\
         FROM Config\n\
         WHERE FileName = N'{body_id}' AND PartNo = 0;\n\
         DECLARE @metadata_body_rows_{tag} int = @@ROWCOUNT;\n\
         IF @metadata_body_rows_{tag} = 0\n\
         BEGIN\n\
             INSERT INTO ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
             VALUES (N'{body_id}', DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), 0, {body_blob_len}, @metadata_body_blob_{tag}, 0);\n\
             SET @metadata_body_rows_{tag} = @@ROWCOUNT;\n\
         END;\n\
         IF @metadata_body_rows_{tag} <> 1 THROW {body_error_number}, 'Expected to insert metadata body row into ConfigSave', 1;\n",
        body_id = quote_string(&body.body_id),
        body_blob_len = body.blob.len(),
        body_blob_hex = body_blob_hex,
        body_error_number = body_error_number,
    ));
}

#[derive(Clone, Copy)]
enum StableStageRows<'a> {
    Skip,
    Copy,
    CopyAndCapture(&'a str),
}

fn build_stage_source_objects_sql(
    database: &str,
    metadata_objects: &[PreparedMetadataObjectStage],
    common_modules: &[PreparedCommonModuleObjectStage],
    versions_blob: &[u8],
    stable_rows: StableStageRows<'_>,
    include_versions_row: bool,
    expected_total_rows: usize,
) -> String {
    let capture_exact_stage = matches!(stable_rows, StableStageRows::CopyAndCapture(_));
    let versions_blob_hex = sql_hex(versions_blob);
    let mut sql = format!(
        "SET NOCOUNT ON;\n\
         SET XACT_ABORT ON;\n\
         USE {db};\n\
         BEGIN TRAN;\n\
         {require_empty}{owner_guard}\
         DELETE FROM ConfigSave;\n\
         INSERT INTO ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
         SELECT FileName, DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), Attributes, DataSize, BinaryData, PartNo\n\
         FROM Config\n\
         WHERE FileName IN (N'root', N'version') AND PartNo = 0;\n\
         IF @@ROWCOUNT <> 2 THROW 55000, 'Unexpected number of stable Config rows copied into ConfigSave', 1;\n",
        db = quote_ident(database),
        require_empty = if capture_exact_stage {
            "IF EXISTS (SELECT 1 FROM dbo.ConfigSave WITH (TABLOCKX, HOLDLOCK)) THROW 56996, 'Configuration module source requires empty ConfigSave', 1;\n"
        } else {
            ""
        },
        owner_guard = match stable_rows {
            StableStageRows::CopyAndCapture(guard) => guard,
            _ => "",
        },
    );
    if matches!(stable_rows, StableStageRows::Skip) {
        sql.clear();
        sql.push_str(&format!(
            "SET NOCOUNT ON;\n\
             SET XACT_ABORT ON;\n\
             USE {db};\n\
             BEGIN TRAN;\n",
            db = quote_ident(database),
        ));
    }

    for (index, object) in metadata_objects.iter().enumerate() {
        if !object.metadata_blob.is_empty() {
            let metadata_blob_hex = sql_hex(&object.metadata_blob);
            let error_number = 55001 + index;
            sql.push_str(&format!(
                "INSERT INTO ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
             SELECT N'{object_id}', DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), Attributes, {metadata_blob_len}, 0x{metadata_blob_hex}, PartNo\n\
             FROM Config\n\
             WHERE FileName = N'{object_id}' AND PartNo = 0;\n\
             IF @@ROWCOUNT <> 1 THROW {error_number}, 'Expected to insert metadata object row into ConfigSave', 1;\n",
                object_id = quote_string(&object.object_id),
                metadata_blob_len = object.metadata_blob.len(),
                metadata_blob_hex = metadata_blob_hex,
                error_number = error_number,
            ));
        }
        for (body_index, body) in object.body_rows.iter().enumerate() {
            let body_error_number = 55501 + index * 10 + body_index;
            push_insert_metadata_body_row_sql(&mut sql, body, body_error_number, index, body_index);
        }
    }

    for (index, module) in common_modules.iter().enumerate() {
        let metadata_error = 56001 + index * 2;
        if module.stages_metadata_row() {
            let metadata_blob_hex = sql_hex(&module.metadata_blob);
            sql.push_str(&format!(
                "INSERT INTO ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
             SELECT N'{module_id}', DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), Attributes, {metadata_blob_len}, 0x{metadata_blob_hex}, PartNo\n\
             FROM Config\n\
             WHERE FileName = N'{module_id}' AND PartNo = 0;\n\
             IF @@ROWCOUNT <> 1 THROW {metadata_error}, 'Expected to insert common module metadata row into ConfigSave', 1;\n",
                module_id = quote_string(&module.module_id),
                metadata_blob_len = module.metadata_blob.len(),
                metadata_blob_hex = metadata_blob_hex,
                metadata_error = metadata_error,
            ));
        }
        if module.has_module_body {
            let module_blob_hex = sql_hex(&module.module_blob);
            let body_error = metadata_error + 1;
            sql.push_str(&format!(
                "INSERT INTO ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
                 SELECT N'{module_body_id}', DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), Attributes, {module_blob_len}, 0x{module_blob_hex}, PartNo\n\
                 FROM Config\n\
                 WHERE FileName = N'{module_body_id}' AND PartNo = 0;\n\
                 IF @@ROWCOUNT <> 1 THROW {body_error}, 'Expected to insert common module body row into ConfigSave', 1;\n",
                module_body_id = quote_string(&module.module_body_id),
                module_blob_len = module.module_blob.len(),
                module_blob_hex = module_blob_hex,
                body_error = body_error,
            ));
        }
    }

    if include_versions_row {
        sql.push_str(&format!(
            "INSERT INTO ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
             SELECT N'versions', DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), Attributes, {versions_blob_len}, 0x{versions_blob_hex}, PartNo\n\
             FROM Config\n\
             WHERE FileName = N'versions' AND PartNo = 0;\n\
             IF @@ROWCOUNT <> 1 THROW 56998, 'Expected to insert versions row into ConfigSave', 1;\n",
            versions_blob_len = versions_blob.len(),
            versions_blob_hex = versions_blob_hex,
        ));
    }
    sql.push_str(&format!(
        "IF (SELECT COUNT_BIG(*) FROM ConfigSave) <> {expected_total_rows} THROW 56999, 'Unexpected ConfigSave row count after source tree staging', 1;\n",
        expected_total_rows = expected_total_rows,
    ));
    if capture_exact_stage {
        sql.push_str(&format!(
            "IF EXISTS (SELECT 1 FROM dbo.ConfigSave WHERE CONVERT(bigint,DataSize) <> DATALENGTH(BinaryData) OR DATALENGTH(BinaryData) > {max_row}) OR (SELECT SUM(CONVERT(bigint,DATALENGTH(BinaryData))) FROM dbo.ConfigSave) > {max_stage} THROW 56995, 'Configuration module stage body exceeds the exact receipt bound', 1;\n\
             SELECT FileName, PartNo, CONVERT(int,Attributes) AS Attributes, CONVERT(varchar(27),Creation,121) AS Creation, CONVERT(varchar(27),Modified,121) AS Modified, CONVERT(bigint,DataSize) AS DataSize, CONVERT(varbinary(max),BinaryData) AS BinaryData INTO #ibcmd_exact_source_stage FROM dbo.ConfigSave;\n\
             COMMIT;\n\
             SELECT FileName, PartNo, Attributes, Creation, Modified, DataSize, BinaryData, @@SPID AS SessionId FROM #ibcmd_exact_source_stage ORDER BY FileName,PartNo;\n\
             DROP TABLE #ibcmd_exact_source_stage;\n",
            max_row = crate::mssql_main_activation::MAX_ROW_BYTES,
            max_stage = crate::mssql_main_activation::MAX_PLAN_BYTES,
        ));
    } else {
        sql.push_str("COMMIT;\n");
    }

    crate::mssql_live_continue::guard_pending_live(database, &sql)
}

/// One staged row on the bulk path: its Config file name, whether the target
/// must already hold a Config row to lend it its Attributes (metadata, common
/// module and versions rows; the per-row script throws without one) or may
/// fall back to 0 (metadata body rows), and its stored bytes.
struct BulkStageRow<'a> {
    file_name: &'a str,
    requires_config_row: bool,
    blob: &'a [u8],
}

/// Every row the per-row batches insert, in the same order, versions last.
/// `with_deleted`: the platform's `deleted` row too, before `versions` -- the
/// guard leaves it out and takes its names from `additions`.
fn bulk_stage_rows<'a>(
    metadata_objects: &'a [PreparedMetadataObjectStage],
    common_modules: &'a [PreparedCommonModuleObjectStage],
    versions_blob: &'a [u8],
    additions: &'a StageAdditions,
    with_deleted: bool,
) -> Vec<BulkStageRow<'a>> {
    let mut rows = Vec::new();
    for object in metadata_objects {
        // An empty descriptor blob: the target's own row stays (#395).
        if !object.metadata_blob.is_empty() {
            rows.push(BulkStageRow {
                file_name: &object.object_id,
                requires_config_row: !additions.new_ids.contains(&object.object_id),
                blob: &object.metadata_blob,
            });
        }
        for body in &object.body_rows {
            rows.push(BulkStageRow {
                file_name: &body.body_id,
                requires_config_row: false,
                blob: &body.blob,
            });
        }
    }
    for module in common_modules {
        if module.stages_metadata_row() {
            rows.push(BulkStageRow {
                file_name: &module.module_id,
                requires_config_row: true,
                blob: &module.metadata_blob,
            });
        }
        if module.has_module_body {
            rows.push(BulkStageRow {
                file_name: &module.module_body_id,
                requires_config_row: true,
                blob: &module.module_blob,
            });
        }
    }
    if with_deleted && let Some(deleted) = &additions.deleted_row {
        rows.push(BulkStageRow {
            file_name: override_stage::DELETED_ROW,
            requires_config_row: false,
            blob: deleted,
        });
    }
    rows.push(BulkStageRow {
        file_name: "versions",
        requires_config_row: true,
        blob: versions_blob,
    });
    rows
}

/// Writes the rows in bcp's native format for a table of
/// `FileName nvarchar(128), Kind tinyint, DataSize bigint, PartNo int,
/// BinaryData varbinary(max)`, all NOT NULL: a 2-byte byte count and the
/// UTF-16LE name, one byte, eight bytes, four bytes, then an 8-byte byte count
/// and the bytes -- the layout `bcp queryout -n` gives. A row larger than
/// `CONFIG_ROW_PART_BYTES` is written as several lines, one per part.
fn write_bulk_stage_rows(path: &Path, rows: &[BulkStageRow<'_>]) -> Result<()> {
    write_bulk_stage_rows_in_parts(path, rows, CONFIG_ROW_PART_BYTES)
}

/// The bytes of a stored row that one Config row holds: the platform's own
/// import writes a row larger than this in parts of this size, each part row
/// carrying the whole row's `DataSize` (`docs/import/patch-mode.md` section 7).
const CONFIG_ROW_PART_BYTES: usize = 10_000_000;

/// A stored row cut into the parts a Config table keeps: `(PartNo, bytes)`;
/// an empty row is one empty part.
fn bulk_stage_parts(blob: &[u8], part_bytes: usize) -> impl Iterator<Item = (i32, &[u8])> {
    let count = blob.len().div_ceil(part_bytes).max(1);
    (0..count).map(move |part| {
        let start = part * part_bytes;
        let end = (start + part_bytes).min(blob.len());
        (part as i32, &blob[start..end])
    })
}

/// How many Config rows (parts) the staged rows make.
fn bulk_stage_part_count(rows: &[BulkStageRow<'_>]) -> usize {
    rows.iter()
        .map(|row| row.blob.len().div_ceil(CONFIG_ROW_PART_BYTES).max(1))
        .sum()
}

/// A base-free stage writes all source parts with attributes zero. Derive
/// its receipt from the very same bulk parts sent to the SQL writer.
fn base_free_stage_identity(
    rows: &[BulkStageRow<'_>],
) -> Result<ibcmd_config_apply::snapshot::StageIdentity> {
    ibcmd_config_apply::snapshot::StageIdentity::from_parts(rows.iter().flat_map(|row| {
        bulk_stage_parts(row.blob, CONFIG_ROW_PART_BYTES)
            .map(move |(part, bytes)| (row.file_name, part as u32, 0, row.blob.len() as u64, bytes))
    }))
}

fn write_bulk_stage_rows_in_parts(
    path: &Path,
    rows: &[BulkStageRow<'_>],
    part_bytes: usize,
) -> Result<()> {
    use std::io::Write;
    let file =
        fs::File::create(path).with_context(|| format!("failed to create {}", path.display()))?;
    let mut out = std::io::BufWriter::with_capacity(8 << 20, file);
    for row in rows {
        let name = row.file_name.encode_utf16().collect::<Vec<_>>();
        if name.len() > 128 {
            bail!(
                "Config file name longer than 128 characters: {}",
                row.file_name
            );
        }
        for (part, bytes) in bulk_stage_parts(row.blob, part_bytes) {
            out.write_all(&((name.len() * 2) as u16).to_le_bytes())?;
            for unit in &name {
                out.write_all(&unit.to_le_bytes())?;
            }
            out.write_all(&[u8::from(row.requires_config_row)])?;
            out.write_all(&(row.blob.len() as i64).to_le_bytes())?;
            out.write_all(&part.to_le_bytes())?;
            out.write_all(&(bytes.len() as i64).to_le_bytes())?;
            out.write_all(bytes)?;
        }
    }
    out.flush()
        .with_context(|| format!("failed to write {}", path.display()))
}

fn bulk_stage_table_name(database: &str) -> String {
    format!(
        "ibcmd_rs_stage_{}_{}",
        sanitize_file_part(database),
        std::process::id()
    )
}

fn build_bulk_stage_prepare_sql(table: &str) -> String {
    // Native storage file names are exact identifiers. tempdb can have a
    // different collation from the actual infobase; keep the stage's grouping
    // and both Config joins independent of either database's default.
    format!(
        "SET NOCOUNT ON;\n\
         USE tempdb;\n\
         IF OBJECT_ID(N'tempdb.dbo.{name}', N'U') IS NOT NULL DROP TABLE dbo.{table};\n\
         CREATE TABLE dbo.{table} (FileName nvarchar(128) COLLATE Latin1_General_100_BIN2 NOT NULL, Kind tinyint NOT NULL, DataSize bigint NOT NULL, PartNo int NOT NULL, BinaryData varbinary(max) NOT NULL);\n",
        name = quote_string(&quote_ident(table)),
        table = quote_ident(table),
    )
}

/// The per-row batches' semantics in one statement: `root` and `version`
/// copied from Config, every staged row taking its Attributes from the Config
/// row of the same name (required for Kind 1, else 0), PartNo 0, and the
/// same final row count. SQL Server also pads text equality with spaces, even
/// under BIN2; compare the actual UTF-16 byte lengths as part of the identity.
fn build_bulk_stage_apply_sql(
    database: &str,
    table: &str,
    staged_rows: usize,
    expected_total_rows: usize,
    require_empty_config_save: bool,
) -> String {
    let sql = build_bulk_stage_apply_body(
        database,
        table,
        staged_rows,
        expected_total_rows,
        require_empty_config_save,
    );
    crate::mssql_live_continue::guard_pending_live(database, &sql)
}

fn build_bulk_stage_apply_body(
    database: &str,
    table: &str,
    staged_rows: usize,
    expected_total_rows: usize,
    require_empty_config_save: bool,
) -> String {
    let stage = format!("tempdb.dbo.{}", quote_ident(table));
    let empty_stage_guard = if require_empty_config_save {
        "IF EXISTS (SELECT 1 FROM dbo.ConfigSave WITH (UPDLOCK, HOLDLOCK))\n    THROW 55006, 'import files cannot replace an existing ConfigSave stage', 1;\n"
    } else {
        ""
    };
    let timestamps = crate::mssql_config_apply::sqlgen::timestamp_declarations();
    let sql = format!(
        "SET NOCOUNT ON;\n\
         SET XACT_ABORT ON;\n\
         USE {db};\n\
         IF (SELECT COUNT_BIG(*) FROM {stage}) <> {staged_rows}\n\
             THROW 55002, 'bcp loaded an unexpected number of staged rows', 1;\n\
         IF EXISTS (SELECT 1 FROM {stage} GROUP BY FileName, DataSize HAVING SUM(DATALENGTH(BinaryData)) <> DataSize)\n\
             THROW 55003, 'A staged row lost bytes on its way in', 1;\n\
         IF EXISTS (SELECT 1 FROM {stage} s WHERE s.Kind = 1 AND NOT EXISTS\n\
                    (SELECT 1 FROM dbo.Config c WHERE c.FileName COLLATE Latin1_General_100_BIN2 = s.FileName AND DATALENGTH(c.FileName) = DATALENGTH(s.FileName) AND c.PartNo = 0))\n\
             THROW 55001, 'A staged metadata row has no Config row to take its attributes from', 1;\n\
         BEGIN TRAN;\n\
         {timestamps}{empty_stage_guard}DELETE FROM dbo.ConfigSave;\n\
         INSERT INTO dbo.ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
         SELECT FileName, @now, @now, Attributes, DataSize, BinaryData, PartNo\n\
         FROM dbo.Config\n\
         WHERE FileName IN (N'root', N'version') AND PartNo = 0;\n\
         IF @@ROWCOUNT <> 2 THROW 55000, 'Unexpected number of stable Config rows copied into ConfigSave', 1;\n\
         INSERT INTO dbo.ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
         SELECT s.FileName, @now, @now, ISNULL(c.Attributes, 0), s.DataSize, s.BinaryData, s.PartNo\n\
         FROM {stage} s\n\
         LEFT JOIN dbo.Config c ON c.FileName COLLATE Latin1_General_100_BIN2 = s.FileName AND DATALENGTH(c.FileName) = DATALENGTH(s.FileName) AND c.PartNo = 0;\n\
         IF (SELECT COUNT_BIG(*) FROM dbo.ConfigSave) <> {expected_total_rows}\n\
             THROW 56999, 'Unexpected ConfigSave row count after source tree staging', 1;\n\
         COMMIT;\n\
         DROP TABLE {stage};\n",
        db = quote_ident(database),
    );
    sql
}

fn bulk_stage_paths(base: Option<&PathBuf>, database: &str) -> (PathBuf, PathBuf, PathBuf) {
    let first = batch_stage_script_path(base, database, "source_objects", 0);
    let parent = first.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = first
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("stage_source_objects")
        .trim_end_matches("_batch1")
        .to_string();
    (
        parent.join(format!("{stem}_bulk_rows.bcp")),
        parent.join(format!("{stem}_bulk_prepare.sql")),
        parent.join(format!("{stem}_bulk_apply.sql")),
    )
}

/// `bcp in` of a native-format rows file into the tempdb staging table (the
/// `--sqlcmd` path).
fn bcp_in_stage_command(sql: &SqlExec, bcp: &Path, table: &str, file: &Path) -> Command {
    let mut command = Command::new(bcp);
    command
        .arg(table)
        .arg("in")
        .arg(file)
        .arg("-S")
        .arg(sql.server())
        .arg("-n");
    if sql.trust_server_certificate() {
        command.arg("-u");
    }
    command
        .arg("-a")
        .arg("65535")
        .arg("-b")
        .arg("2000")
        .arg("-h")
        .arg("TABLOCK");
    match sql.user() {
        Some(user) => {
            command.arg("-U").arg(user);
            if let Some(password) = sql.password() {
                command.arg("-P").arg(password);
            }
        }
        None => {
            command.arg("-T");
        }
    }
    command
}

fn bcp_in_stage_rows(sql: &SqlExec, bcp: &Path, table: &str, file: &Path) -> Result<()> {
    run_bcp(bcp_in_stage_command(sql, bcp, table, file))
}

/// Whether a bulk stage writes its rows as a bcp native-format file: the
/// `--sqlcmd` path loads it with `bcp in`, and `--script-only` leaves it
/// beside the scripts; the built-in client sends the rows from memory.
fn bulk_stage_rows_file_needed(sql: &SqlExec, script_only: bool) -> bool {
    script_only || sql.tools().is_some()
}

/// Runs a bulk stage whose scripts and rows are ready: the prepare script
/// (the tempdb table), the rows into it, then the apply script (the guarded
/// move into ConfigSave). The tempdb table is dropped when a step fails.
fn run_bulk_stage(
    sql: &SqlExec,
    table: &str,
    rows: &[BulkStageRow<'_>],
    rows_path: &Path,
    prepare_path: &Path,
    apply_path: &Path,
) -> Result<()> {
    run_sql_file(sql, prepare_path)?;
    let loaded = timed_stage_step("rows into the tempdb table", || {
        load_bulk_stage_rows(sql, table, rows, rows_path)
    })
    .and_then(|()| timed_stage_step("apply into ConfigSave", || run_sql_file(sql, apply_path)));
    if let Err(error) = loaded {
        let drop = format!(
            "IF OBJECT_ID(N'tempdb.dbo.{name}', N'U') IS NOT NULL DROP TABLE tempdb.dbo.{table};",
            name = quote_string(&quote_ident(table)),
            table = quote_ident(table),
        );
        let _ = run_sql(sql, &drop);
        return Err(error);
    }
    if sql.tools().is_some() {
        let _ = fs::remove_file(rows_path);
    }
    Ok(())
}

/// Runs one SQL step of a stage; with `IBCMD_RS_STAGE_TIMING` set, says how
/// long it took.
fn timed_stage_step<R>(label: &str, step: impl FnOnce() -> Result<R>) -> Result<R> {
    let started = std::time::Instant::now();
    let result = step();
    if stage_timing::enabled() {
        eprintln!(
            "stage timing: {label} in {:.1} s",
            started.elapsed().as_secs_f64()
        );
    }
    result
}

/// The staged rows into the tempdb table: from memory through the built-in
/// client, or with `bcp in` from the rows file.
fn load_bulk_stage_rows(
    sql: &SqlExec,
    table: &str,
    rows: &[BulkStageRow<'_>],
    rows_path: &Path,
) -> Result<()> {
    ensure_online("write the staged rows")?;
    let qualified = format!("tempdb.dbo.{}", quote_ident(table));
    let client = match sql.backend() {
        SqlBackend::Tools(tools) => {
            return bcp_in_stage_rows(sql, &tools.bcp, &qualified, rows_path);
        }
        SqlBackend::Client(client) => client,
    };
    let lengths = rows
        .iter()
        .map(|row| {
            i64::try_from(row.blob.len())
                .with_context(|| format!("staged row {} is too large", row.file_name))
        })
        .collect::<Result<Vec<_>>>()?;
    let mut values = Vec::with_capacity(rows.len());
    for (row, length) in rows.iter().zip(&lengths) {
        for (part, bytes) in bulk_stage_parts(row.blob, CONFIG_ROW_PART_BYTES) {
            values.push(vec![
                SqlParam::Text(row.file_name),
                SqlParam::U8(u8::from(row.requires_config_row)),
                SqlParam::I64(*length),
                SqlParam::I32(part),
                SqlParam::Binary(bytes),
            ]);
        }
    }
    let written = client
        .write_rows(
            &qualified,
            &["FileName", "Kind", "DataSize", "PartNo", "BinaryData"],
            &values,
        )
        .with_context(|| format!("failed to write the staged rows into {qualified}"))?;
    if written != values.len() as u64 {
        bail!("{qualified} took {written} of {} staged rows", values.len());
    }
    Ok(())
}

/// The bulk load: every staged row loaded into a tempdb table (the 1C
/// database's own schema is never touched), then moved into ConfigSave by
/// one guarded transaction. With `--script-only` the rows file and both
/// scripts are written and nothing runs.
fn stage_source_rows_bulk(
    args: &MssqlStageSourceObjectsArgs,
    sql: &SqlExec,
    metadata_objects: &[PreparedMetadataObjectStage],
    common_modules: &[PreparedCommonModuleObjectStage],
    versions_blob: &[u8],
    additions: &StageAdditions,
    snapshot: Option<&ibcmd_sql::mssql_import::ImportSnapshot>,
) -> Result<Vec<PathBuf>> {
    let rows = bulk_stage_rows(
        metadata_objects,
        common_modules,
        versions_blob,
        additions,
        true,
    );
    let (rows_path, prepare_path, apply_path) =
        bulk_stage_paths(args.script_output.as_ref(), &args.database);
    if let Some(parent) = rows_path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let table = bulk_stage_table_name(&args.database);
    if bulk_stage_rows_file_needed(sql, args.script_only) {
        write_bulk_stage_rows(&rows_path, &rows)?;
    }
    fs::write(&prepare_path, build_bulk_stage_prepare_sql(&table))
        .with_context(|| format!("failed to write {}", prepare_path.display()))?;
    // `root` and `version` join the staged rows in ConfigSave.
    let staged_parts = bulk_stage_part_count(&rows);
    let expected_total_rows = staged_parts + 2;
    let build = if snapshot.is_some() {
        build_bulk_stage_apply_body
    } else {
        build_bulk_stage_apply_sql
    };
    let statements = build(
        &args.database,
        &table,
        staged_parts,
        expected_total_rows,
        args.native_files.is_some(),
    );
    fs::write(
        &apply_path,
        import_guard::protect(snapshot, &args.database, &table, &rows, statements)?,
    )
    .with_context(|| format!("failed to write {}", apply_path.display()))?;
    if !args.script_only {
        run_bulk_stage(sql, &table, &rows, &rows_path, &prepare_path, &apply_path)?;
    }
    Ok(vec![prepare_path, apply_path])
}

#[derive(Debug, Clone)]
struct SourceStageBatch {
    metadata_objects: Vec<PreparedMetadataObjectStage>,
    common_modules: Vec<PreparedCommonModuleObjectStage>,
    row_count: usize,
}

/// Bytes of staged row data one batch script may carry before the next
/// object starts a new batch. SQL Server drops the connection on a batch
/// larger than 65 536 network packets (256 MiB at sqlcmd's default 4 KiB
/// packet), and a batch travels as UTF-16 text in which every row byte is two
/// hex digits, so N bytes of rows are about 4N bytes on the wire. ERP УХ's
/// common templates (add-in drivers of 20-61 MB each) put 743 MB of rows into
/// one batch of 500 objects: a 1.49 GB script the server refused. An object
/// larger than the cap gets a batch of its own (sqlcmd then runs with the
/// largest packet it can negotiate; see `sqlcmd_file_command_with_auth`).
const SOURCE_STAGE_BATCH_MAX_ROW_BYTES: usize = 32 * 1024 * 1024;

fn build_source_stage_batches(
    metadata_objects: Vec<PreparedMetadataObjectStage>,
    common_modules: Vec<PreparedCommonModuleObjectStage>,
    batch_size: usize,
) -> Vec<SourceStageBatch> {
    build_source_stage_batches_within(
        metadata_objects,
        common_modules,
        batch_size,
        SOURCE_STAGE_BATCH_MAX_ROW_BYTES,
    )
}

/// Objects in source-path order, at most `batch_size` per batch, and a batch
/// closes before its rows would pass `max_row_bytes` (a single larger object
/// still gets a batch, alone).
fn build_source_stage_batches_within(
    metadata_objects: Vec<PreparedMetadataObjectStage>,
    common_modules: Vec<PreparedCommonModuleObjectStage>,
    batch_size: usize,
    max_row_bytes: usize,
) -> Vec<SourceStageBatch> {
    let mut items = metadata_objects
        .into_iter()
        .map(SourceStageItem::Metadata)
        .chain(
            common_modules
                .into_iter()
                .map(SourceStageItem::CommonModule),
        )
        .collect::<Vec<_>>();
    items.sort_by(|left, right| left.path().cmp(right.path()));

    let mut batches = Vec::new();
    let mut current = SourceStageBatch {
        metadata_objects: Vec::new(),
        common_modules: Vec::new(),
        row_count: 0,
    };
    let mut current_items = 0usize;
    let mut current_bytes = 0usize;

    for item in items {
        let item_bytes = item.row_bytes();
        let over_bytes = current_items > 0 && current_bytes + item_bytes > max_row_bytes;
        if current_items == batch_size || over_bytes {
            batches.push(current);
            current = SourceStageBatch {
                metadata_objects: Vec::new(),
                common_modules: Vec::new(),
                row_count: 0,
            };
            current_items = 0;
            current_bytes = 0;
        }
        current_bytes += item_bytes;
        match item {
            SourceStageItem::Metadata(object) => {
                current.row_count +=
                    usize::from(!object.metadata_blob.is_empty()) + object.body_rows.len();
                current.metadata_objects.push(object);
            }
            SourceStageItem::CommonModule(module) => {
                current.row_count += module.row_count();
                current.common_modules.push(module);
            }
        }
        current_items += 1;
    }

    if current_items > 0 {
        batches.push(current);
    }

    batches
}

fn source_stage_change_ids(
    metadata_objects: &[PreparedMetadataObjectStage],
    common_modules: &[PreparedCommonModuleObjectStage],
) -> Vec<String> {
    metadata_objects
        .iter()
        .flat_map(|object| {
            (!object.metadata_blob.is_empty())
                .then(|| object.object_id.clone())
                .into_iter()
                .chain(object.body_rows.iter().map(|body| body.body_id.clone()))
        })
        .chain(common_modules.iter().flat_map(|module| module.row_ids()))
        .collect()
}

#[derive(Debug, Clone)]
struct ExpectedSourceConfigDigest {
    file_name: String,
    kind: String,
    path: PathBuf,
    sha256: String,
    blob: Vec<u8>,
}

fn source_config_digest_parity_report(
    metadata_objects: &[PreparedMetadataObjectStage],
    common_modules: &[PreparedCommonModuleObjectStage],
    versions: Option<(String, String, Vec<u8>)>,
    config_blobs: &[BinaryBlobRow],
    source_root: &Path,
) -> MssqlSourceConfigDigestParityReport {
    let expected =
        expected_source_config_digests(metadata_objects, common_modules, versions, source_root);
    write_staged_rows_for_virtual_cycle(&expected);
    compare_expected_source_config_digests(&expected, config_blobs, source_root)
}

/// The virtual load cycle, first half: when `IBCMD_RS_WRITE_STAGED_ROWS_DIR`
/// names a directory, every row this dry run would stage is written there as
/// `<file name>.bin`, the exact stored bytes. `mssql-dump-config` run with
/// `IBCMD_RS_ROW_OVERRIDE_DIR` on that directory then exports them in place
/// of the database's rows -- a load followed by an export, without writing
/// to SQL. The versions row is left out: its new generation uuids are the
/// load's bookkeeping, not source content.
fn write_staged_rows_for_virtual_cycle(expected: &[ExpectedSourceConfigDigest]) {
    let Some(dir) = std::env::var_os("IBCMD_RS_WRITE_STAGED_ROWS_DIR").map(PathBuf::from) else {
        return;
    };
    if let Err(error) = fs::create_dir_all(&dir) {
        eprintln!("failed to create {}: {error}", dir.display());
        return;
    }
    for row in expected.iter().filter(|row| row.kind != "versions") {
        let path = dir.join(format!("{}.bin", row.file_name));
        if let Err(error) = fs::write(&path, &row.blob) {
            eprintln!("failed to write {}: {error}", path.display());
        }
    }
}

fn expected_source_config_digests(
    metadata_objects: &[PreparedMetadataObjectStage],
    common_modules: &[PreparedCommonModuleObjectStage],
    versions: Option<(String, String, Vec<u8>)>,
    source_root: &Path,
) -> Vec<ExpectedSourceConfigDigest> {
    let mut rows = Vec::new();
    for object in metadata_objects {
        rows.push(ExpectedSourceConfigDigest {
            file_name: object.object_id.clone(),
            kind: format!("metadata:{}", object.kind),
            path: object.xml.clone(),
            sha256: object.metadata_blob_sha256.clone(),
            blob: object.metadata_blob.clone(),
        });
        for body in &object.body_rows {
            rows.push(ExpectedSourceConfigDigest {
                file_name: body.body_id.clone(),
                kind: "metadata_body".to_string(),
                path: body.path.clone(),
                sha256: body.blob_sha256.clone(),
                blob: body.blob.clone(),
            });
        }
    }
    for module in common_modules {
        rows.push(ExpectedSourceConfigDigest {
            file_name: module.module_id.clone(),
            kind: "common_module_metadata".to_string(),
            path: module.xml.clone(),
            sha256: module.metadata_blob_sha256.clone(),
            blob: module.metadata_blob.clone(),
        });
        if module.has_module_body {
            rows.push(ExpectedSourceConfigDigest {
                file_name: module.module_body_id.clone(),
                kind: "common_module_body".to_string(),
                path: module.text.clone(),
                sha256: module.module_blob_sha256.clone(),
                blob: module.module_blob.clone(),
            });
        }
    }
    if let Some((file_name, sha256, blob)) = versions {
        rows.push(ExpectedSourceConfigDigest {
            file_name,
            kind: "versions".to_string(),
            path: source_root.join("versions"),
            sha256,
            blob,
        });
    }
    rows.sort_by(|left, right| left.file_name.cmp(&right.file_name));
    rows
}

fn compare_expected_source_config_digests(
    expected: &[ExpectedSourceConfigDigest],
    config_blobs: &[BinaryBlobRow],
    source_root: &Path,
) -> MssqlSourceConfigDigestParityReport {
    let actual_by_file = config_blobs
        .iter()
        .map(|row| (row.file_name.as_str(), row))
        .collect::<BTreeMap<_, _>>();
    let expected_files = expected
        .iter()
        .map(|row| row.file_name.as_str())
        .collect::<BTreeSet<_>>();

    let mut matched_rows = 0usize;
    let mut missing_rows = 0usize;
    let mut different_rows = 0usize;
    let mut plain_matched_rows = 0usize;
    let mut plain_different_rows = 0usize;
    let mut plain_compare_errors = 0usize;
    let mut differences = Vec::new();
    for row in expected {
        match actual_by_file.get(row.file_name.as_str()).copied() {
            Some(actual_row) => {
                let actual_blob = decode_hex(&actual_row.binary_hex);
                let actual_sha256 = actual_blob.as_ref().ok().map(|blob| hex_sha256(blob));
                let compressed_matches = actual_sha256
                    .as_deref()
                    .is_some_and(|actual| actual.eq_ignore_ascii_case(&row.sha256));
                if compressed_matches {
                    matched_rows += 1;
                } else {
                    different_rows += 1;
                }

                let expected_plain_sha256 = source_config_semantic_sha256(row, &row.blob).ok();
                let actual_plain_sha256 = actual_blob
                    .as_ref()
                    .ok()
                    .and_then(|blob| source_config_semantic_sha256(row, blob).ok());
                let plain_matches = expected_plain_sha256
                    .as_deref()
                    .zip(actual_plain_sha256.as_deref())
                    .is_some_and(|(expected, actual)| expected.eq_ignore_ascii_case(actual));
                if plain_matches {
                    plain_matched_rows += 1;
                } else if expected_plain_sha256.is_some() && actual_plain_sha256.is_some() {
                    plain_different_rows += 1;
                } else {
                    plain_compare_errors += 1;
                }

                if compressed_matches && plain_matches {
                    continue;
                }
                differences.push(MssqlSourceConfigDigestDifference {
                    file_name: row.file_name.clone(),
                    kind: row.kind.clone(),
                    path: source_relative_path(source_root, &row.path),
                    expected_sha256: row.sha256.clone(),
                    actual_sha256,
                    expected_plain_sha256,
                    actual_plain_sha256,
                    category: if compressed_matches {
                        "plain_different".to_string()
                    } else if plain_matches {
                        "compressed_different".to_string()
                    } else {
                        "different".to_string()
                    },
                });
            }
            None => {
                missing_rows += 1;
                differences.push(MssqlSourceConfigDigestDifference {
                    file_name: row.file_name.clone(),
                    kind: row.kind.clone(),
                    path: source_relative_path(source_root, &row.path),
                    expected_sha256: row.sha256.clone(),
                    actual_sha256: None,
                    expected_plain_sha256: source_config_semantic_sha256(row, &row.blob).ok(),
                    actual_plain_sha256: None,
                    category: "missing".to_string(),
                });
            }
        }
    }
    differences.sort_by(|left, right| {
        left.category
            .cmp(&right.category)
            .then_with(|| left.path.cmp(&right.path))
            .then_with(|| left.file_name.cmp(&right.file_name))
    });

    MssqlSourceConfigDigestParityReport {
        expected_rows: expected.len(),
        matched_rows,
        missing_rows,
        different_rows,
        plain_matched_rows,
        plain_different_rows,
        plain_compare_errors,
        extra_config_rows: actual_by_file
            .keys()
            .filter(|file_name| !expected_files.contains(**file_name))
            .count(),
        differences,
    }
}

fn source_config_semantic_sha256(row: &ExpectedSourceConfigDigest, blob: &[u8]) -> Result<String> {
    if row.path.extension().and_then(|value| value.to_str()) == Some("bsl") {
        return module_blob_text_sha256(blob);
    }
    if row.path.file_name().and_then(|value| value.to_str()) == Some("Picture.xml") {
        return raw_deflated_first_base64_payload_sha256(blob);
    }
    if row.path.file_name().and_then(|value| value.to_str()) == Some("Help.xml") {
        return raw_deflated_help_content_sha256(blob);
    }
    raw_deflated_plain_sha256(blob)
}

fn source_stage_batch_reports(batches: &[SourceStageBatch]) -> Vec<MssqlSourceParityBatchReport> {
    let mut running_rows = 0usize;
    batches
        .iter()
        .enumerate()
        .map(|(index, batch)| {
            running_rows += batch.row_count;
            let include_stable_rows = index == 0;
            let include_versions_row = index + 1 == batches.len();
            // `root` and `version` are copied by the first batch and stay in
            // ConfigSave for every later one.
            let expected_total_rows = running_rows + 2 + if include_versions_row { 1 } else { 0 };
            MssqlSourceParityBatchReport {
                index,
                metadata_objects: batch.metadata_objects.len(),
                common_modules: batch.common_modules.len(),
                staged_rows: batch.row_count,
                running_staged_rows: running_rows,
                include_stable_rows,
                include_versions_row,
                expected_total_rows,
            }
        })
        .collect()
}

fn source_relative_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn filter_source_paths_by_prefix(
    paths: Vec<PathBuf>,
    root: &Path,
    prefixes: &[String],
) -> Vec<PathBuf> {
    if prefixes.is_empty() {
        return paths;
    }
    let normalized_prefixes = prefixes
        .iter()
        .map(|prefix| prefix.replace('\\', "/").trim_matches('/').to_string())
        .collect::<Vec<_>>();
    paths
        .into_iter()
        .filter(|path| {
            let relative = source_relative_path(root, path);
            normalized_prefixes.iter().any(|prefix| {
                relative == *prefix
                    || relative == format!("{prefix}.xml")
                    || relative.starts_with(&format!("{prefix}/"))
            })
        })
        .collect()
}

#[derive(Debug, Clone)]
enum SourceStageItem {
    Metadata(PreparedMetadataObjectStage),
    CommonModule(PreparedCommonModuleObjectStage),
}

impl SourceStageItem {
    fn path(&self) -> &Path {
        match self {
            SourceStageItem::Metadata(object) => &object.xml,
            SourceStageItem::CommonModule(module) => &module.xml,
        }
    }

    /// Bytes of the rows this object stages (what its batch script carries
    /// as hex literals).
    fn row_bytes(&self) -> usize {
        match self {
            SourceStageItem::Metadata(object) => {
                object.metadata_blob.len()
                    + object
                        .body_rows
                        .iter()
                        .map(|body| body.blob.len())
                        .sum::<usize>()
            }
            SourceStageItem::CommonModule(module) => {
                module.metadata_blob.len()
                    + if module.has_module_body {
                        module.module_blob.len()
                    } else {
                        0
                    }
            }
        }
    }
}

fn default_stage_script_path(database: &str, name: &str) -> PathBuf {
    PathBuf::from(format!(
        r"C:\temp\ibcmd-rs\stage_{}_{}.sql",
        sanitize_file_part(database),
        sanitize_file_part(name)
    ))
}

fn batch_stage_script_path(
    base: Option<&PathBuf>,
    database: &str,
    name: &str,
    batch_index: usize,
) -> PathBuf {
    if let Some(base) = base {
        let parent = base.parent().unwrap_or_else(|| Path::new(""));
        let stem = base
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or(name);
        let extension = base
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("sql");
        return parent.join(format!(
            "{stem}_batch{batch}.{}",
            extension,
            batch = batch_index + 1
        ));
    }
    default_stage_script_path(database, &format!("{name}_batch{}", batch_index + 1))
}

fn sanitize_file_part(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

fn infer_common_module_text_path(xml: &Path) -> PathBuf {
    SourceAssetRegistry
        .source_path(xml, "CommonModule", SourceAssetRole::Module)
        .expect("common-module route is registered")
}

fn infer_style_body_path(xml: &Path) -> PathBuf {
    let style_name = xml.file_stem().unwrap_or_default();
    xml.parent()
        .unwrap_or_else(|| Path::new(""))
        .join(style_name)
        .join("Ext")
        .join("Style.xml")
}

fn infer_common_picture_body_path(xml: &Path) -> PathBuf {
    SourceAssetRegistry
        .source_path(xml, "CommonPicture", SourceAssetRole::Picture)
        .expect("common-picture route is registered")
}

fn infer_scheduled_job_schedule_path(xml: &Path) -> PathBuf {
    let job_name = xml.file_stem().unwrap_or_default();
    xml.parent()
        .unwrap_or_else(|| Path::new(""))
        .join(job_name)
        .join("Ext")
        .join("Schedule.xml")
}

fn infer_object_help_body_path(xml: &Path, owner_family: &str) -> PathBuf {
    SourceAssetRegistry.help_source_path(xml, owner_family)
}

fn infer_object_module_body_path(xml: &Path, owner_family: &str, suffix: &str) -> PathBuf {
    SourceAssetRegistry
        .source_path_by_suffix(xml, owner_family, suffix)
        .expect("module suffix is returned only for a registered route")
}

fn infer_configuration_ext_body_path(xml: &Path, file_name: &str) -> PathBuf {
    xml.parent()
        .unwrap_or_else(|| Path::new(""))
        .join("Ext")
        .join(file_name)
}

fn infer_form_body_path(xml: &Path) -> PathBuf {
    xml.with_extension("").join("Ext").join("Form.xml")
}

fn infer_form_module_body_path(xml: &Path) -> PathBuf {
    SourceAssetRegistry
        .source_path(xml, "Form", SourceAssetRole::FormModule)
        .expect("form-module route is registered")
}

fn infer_role_rights_body_path(xml: &Path) -> PathBuf {
    xml.with_extension("").join("Ext").join("Rights.xml")
}

fn infer_command_interface_body_path(xml: &Path, owner_family: &str) -> PathBuf {
    SourceAssetRegistry
        .source_path(xml, owner_family, SourceAssetRole::CommandInterface)
        .expect("command-interface suffix is returned only for a registered route")
}

fn infer_additional_indexes_body_path(xml: &Path) -> PathBuf {
    xml.with_extension("")
        .join("Ext")
        .join("AdditionalIndexes.xml")
}

fn infer_exchange_plan_content_body_path(xml: &Path) -> PathBuf {
    xml.with_extension("").join("Ext").join("Content.xml")
}

fn infer_predefined_data_body_path(xml: &Path) -> PathBuf {
    xml.with_extension("").join("Ext").join("Predefined.xml")
}

fn infer_business_process_flowchart_body_path(xml: &Path) -> PathBuf {
    xml.with_extension("").join("Ext").join("Flowchart.xml")
}

fn infer_xdto_package_body_path(xml: &Path) -> PathBuf {
    SourceAssetRegistry
        .source_path(xml, "XDTOPackage", SourceAssetRole::Package)
        .expect("XDTO-package route is registered")
}

fn infer_interface_body_path(xml: &Path) -> PathBuf {
    SourceAssetRegistry
        .source_path(xml, "Interface", SourceAssetRole::InterfaceBody)
        .expect("Interface body route is registered")
}

fn infer_ws_reference_definition_path(xml: &Path) -> PathBuf {
    let reference_name = xml.file_stem().unwrap_or_default();
    xml.parent()
        .unwrap_or_else(|| Path::new(""))
        .join(reference_name)
        .join("Ext")
        .join("WSDefinition.xml")
}

fn infer_raw_deflated_template_body_path(xml: &Path, template_type: &str) -> Option<PathBuf> {
    if ibcmd_schema::external_named::is_geographical_schema_template_type(template_type) {
        return Some(xml.with_extension("").join("Ext").join("Template.xml"));
    }
    let file_name = match template_type {
        "DataCompositionAppearanceTemplate" => "Template.xml",
        "DataCompositionSchema" => "Template.xml",
        "GraphicalSchema" => "Template.xml",
        "TextDocument" => "Template.txt",
        _ => return None,
    };
    Some(xml.with_extension("").join("Ext").join(file_name))
}

fn infer_binary_template_body_path(xml: &Path) -> PathBuf {
    xml.with_extension("").join("Ext").join("Template.bin")
}

fn infer_html_template_body_path(xml: &Path) -> PathBuf {
    xml.with_extension("").join("Ext").join("Template.xml")
}

fn infer_spreadsheet_template_body_path(xml: &Path) -> PathBuf {
    xml.with_extension("").join("Ext").join("Template.xml")
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0F) as usize] as char);
    }
    output
}

fn decode_hex(value: &str) -> Result<Vec<u8>> {
    let bytes = value.as_bytes();
    if bytes.len() % 2 != 0 {
        return Err(anyhow!("hex string has odd length"));
    }
    let mut output = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let high = hex_nibble(pair[0])?;
        let low = hex_nibble(pair[1])?;
        output.push((high << 4) | low);
    }
    Ok(output)
}

fn hex_nibble(value: u8) -> Result<u8> {
    match value {
        b'0'..=b'9' => Ok(value - b'0'),
        b'a'..=b'f' => Ok(value - b'a' + 10),
        b'A'..=b'F' => Ok(value - b'A' + 10),
        _ => Err(anyhow!("invalid hex digit {}", value as char)),
    }
}

fn qualified_table(database: &str, table: &str) -> String {
    format!("{}.dbo.{}", quote_ident(database), quote_ident(table))
}

/// `file_name` in the folder of `source`, a file path on the database
/// server: SQL Server on Windows spells it with `\\`, on Linux with `/`,
/// whatever the platform this client runs on, so the folder is cut at the last
/// separator of either kind and the separator kept.
fn sibling_path(source: &str, file_name: &str) -> Result<String> {
    let cut = source
        .rfind(['\\', '/'])
        .ok_or_else(|| anyhow!("cannot find parent path for {source}"))?;
    Ok(format!("{}{file_name}", &source[..=cut]))
}

fn quote_ident(value: &str) -> String {
    format!("[{}]", value.replace(']', "]]"))
}

fn quote_string(value: &str) -> String {
    value.replace('\'', "''")
}

fn quote_string_path(path: &Path) -> String {
    quote_string(&path.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::{
        BinaryBlobRow, BulkStageRow, ColumnShape, CommonModuleStageSpec, ConfigSaveRowDigest,
        DeltaBundleManifest, PreparedCommonModuleObjectStage, PreparedCommonModuleStage,
        PreparedMetadataBodyStage, PreparedMetadataObjectStage, StorageBundleManifest,
        StorageTableManifest, TableShape, activate_staged_main, build_bulk_stage_apply_sql,
        build_source_stage_batches, build_source_stage_batches_within, bulk_stage_part_count,
        bulk_stage_parts, compare_shapes, compare_storage_table_manifests, diff_activation_rows,
        encode_hex, filter_source_paths_by_prefix, infer_common_module_text_path,
        is_root_common_module_xml, is_root_metadata_xml, is_stage_metadata_xml, quote_ident,
        quote_string, require_non_lab_confirmation, source_common_module_xmls,
        source_metadata_xmls, source_stage_batch_reports, source_xml_version_from_bytes,
        sqlcmd_file_command, validate_delta_manifest, validate_selected_source_versions,
        validate_storage_manifest, write_bulk_stage_rows, write_bulk_stage_rows_in_parts,
    };
    use crate::cli::{
        InfobaseConfigSourceVersion, MssqlActivateStagedMainArgs, MssqlMainActivationModeArg,
    };
    use crate::compiler::bodies::template::TemplateKind;
    #[cfg(feature = "mssql-live-tests")]
    use crate::module_blob::parse_simple_metadata_xml_properties;
    use crate::module_blob::{
        CommonModuleProperties, MetadataSourceContext, ReturnValuesReuse,
        SimpleMetadataXmlProperties, hex_sha256, module_blob_text_sha256,
        pack_help_blob_from_parts, pack_moxel_spreadsheet_blob_from_xml_with_source,
        pack_raw_deflated_blob_from_bytes, pack_style_body_blob_from_xml,
        raw_deflated_first_base64_payload_sha256, raw_deflated_plain_sha256,
    };
    use crate::mssql_platform_profile::MssqlNativePlatformProfile;

    #[test]
    fn runtime_profile_verification_fails_before_main_stage_read() {
        let args = MssqlActivateStagedMainArgs {
            managed_worker: Default::default(),
            managed_observe_thin_client: false,
            retain_for_undo: false,
            live_checkpoint: false,
            live_compact_recovery: false,
            platform_profile: MssqlNativePlatformProfile::Platform8_5_1_1150,
            sqlcmd_trust_cert: false,
            sqlcmd: Some(PathBuf::from("must-not-run-sqlcmd")),
            bcp_executable: Some(PathBuf::from("must-not-run-bcp")),
            server: "must-not-connect".to_owned(),
            sql_user: None,
            sql_pwd: None,
            sql_pwd_env: "MUST_NOT_READ".to_owned(),
            database: "must_not_connect".to_owned(),
            mode: MssqlMainActivationModeArg::Exclusive,
            dry_run: false,
            allow_non_lab: true,
            script_output: None,
            recovery_output: None,
            tail_log_output: None,
            interrupt_sessions: false,
            rac: PathBuf::from("must-not-run-rac"),
            ras_endpoint: "must-not-connect".to_owned(),
            cluster_id: None,
            infobase_id: None,
            infobase_user: None,
            infobase_pwd: None,
        };
        let error = activate_staged_main(&args).expect_err("unverified write must fail closed");
        assert!(error.to_string().contains("explicitly unsupported"));
    }
    #[cfg(feature = "mssql-live-tests")]
    use crate::mssql_dump::extract_moxel_spreadsheet_xml;
    use crate::source::{SourceFile, SourceKind, SourceManifest};
    use crate::v8_container::{V8Element, build_v8_container, make_v8_element_header};
    #[cfg(feature = "mssql-live-tests")]
    use anyhow::Context;
    #[cfg(feature = "mssql-live-tests")]
    use flate2::read::DeflateDecoder;
    use std::collections::BTreeMap;
    use std::fs;
    #[cfg(feature = "mssql-live-tests")]
    use std::io::Read;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    /// #416 (F-18), on a lab database that holds online generations
    /// (`IBCMD_RS_DYNGEN_DB`): the `versions` row a stage builds the next
    /// generation from is the active generation's, not the plain one.
    ///
    /// ```text
    /// IBCMD_RS_DYNGEN_DB=ibcmd_rs_05_ui_v3 cargo test --locked -p ibcmd-rs --lib --no-default-features \
    ///     --features mssql-live-tests the_stage_reads_the_versions_row -- --ignored --nocapture
    /// ```
    #[cfg(feature = "mssql-live-tests")]
    #[test]
    #[ignore = "reads a lab database: set IBCMD_RS_DYNGEN_DB"]
    fn the_stage_reads_the_versions_row_the_platform_reads() -> anyhow::Result<()> {
        let Some(database) = std::env::var_os("IBCMD_RS_DYNGEN_DB") else {
            return Ok(());
        };
        let database = database.to_string_lossy().into_owned();
        let sql = crate::sql::SqlExec::from_options(crate::sql::SqlOptions::integrated(
            "localhost",
            None,
        ))?;
        // `{1,<count>,<generation>...}` (with a byte order mark): the last one is the active one.
        let marker = super::fetch_config_blob(&sql, &database, "DynamicallyUpdated")?;
        let marker = String::from_utf8_lossy(&marker).into_owned();
        let active = marker
            .trim_matches(|c: char| {
                !(c.is_ascii_hexdigit() || c == '-' || c == ',' || c == '{' || c == '}')
            })
            .trim_matches(['{', '}'])
            .split(',')
            .next_back()
            .map(str::to_owned)
            .filter(|generation| generation.len() == 36)
            .expect("a generation history");
        let active_versions =
            super::fetch_config_blob(&sql, &database, &format!("versions_dynupdate_{active}"))?;
        let read = super::fetch_config_blob(&sql, &database, "versions")?;
        assert!(
            read == active_versions,
            "the stage reads the plain `versions` row, not versions_dynupdate_{active}"
        );
        Ok(())
    }

    /// A SQL handle for unit tests: any request it gets fails.
    fn test_sql() -> crate::sql::SqlExec {
        crate::sql::SqlExec::detached("a unit test must not reach SQL Server")
    }

    /// The `--sqlcmd` path's handle, for tests of the command lines it builds.
    fn tools_sql(login: Option<(&str, &str)>) -> crate::sql::SqlExec {
        crate::sql::SqlExec::from_options(crate::sql::SqlOptions {
            user: login.map(|(user, _)| user),
            password: login.map(|(_, password)| password),
            ..crate::sql::SqlOptions::integrated("localhost", Some(Path::new("sqlcmd")))
        })
        .unwrap()
    }

    fn test_compile_axes() -> crate::compiler::CompileAxes {
        super::legacy_non_xml_compile_axes()
    }

    fn test_simple_metadata_properties(
        kind: &str,
        uuid: &str,
        name: &str,
    ) -> SimpleMetadataXmlProperties {
        SimpleMetadataXmlProperties {
            kind: kind.to_string(),
            uuid: uuid.to_string(),
            name: name.to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        }
    }

    fn test_common_module_properties(uuid: &str, name: &str) -> CommonModuleProperties {
        CommonModuleProperties {
            uuid: uuid.to_string(),
            name: name.to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
            global: false,
            client_managed_application: false,
            server: true,
            external_connection: false,
            client_ordinary_application: false,
            server_call: false,
            privileged: false,
            return_values_reuse: ReturnValuesReuse::DontUse,
        }
    }

    #[cfg(feature = "mssql-live-tests")]
    fn inflate_raw_deflate_for_test(input: &[u8]) -> anyhow::Result<Vec<u8>> {
        let mut decoder = DeflateDecoder::new(input);
        let mut output = Vec::new();
        decoder.read_to_end(&mut output)?;
        Ok(output)
    }

    #[cfg(feature = "mssql-live-tests")]
    fn first_diff_offset(left: &str, right: &str) -> Option<usize> {
        let mut offset = 0usize;
        let mut left_chars = left.chars();
        let mut right_chars = right.chars();
        loop {
            match (left_chars.next(), right_chars.next()) {
                (Some(left_char), Some(right_char)) if left_char == right_char => {
                    offset += left_char.len_utf8();
                }
                (Some(_), Some(_)) => return Some(offset),
                (None, None) => return None,
                _ => return Some(offset),
            }
        }
    }

    #[cfg(feature = "mssql-live-tests")]
    fn excerpt_around_offset(text: &str, offset: usize, radius: usize) -> String {
        let mut start = offset.saturating_sub(radius).min(text.len());
        while start > 0 && !text.is_char_boundary(start) {
            start -= 1;
        }
        let mut end = (offset + radius).min(text.len());
        while end < text.len() && !text.is_char_boundary(end) {
            end += 1;
        }
        text[start..end].replace('\r', "\\r").replace('\n', "\\n")
    }

    #[cfg(feature = "mssql-live-tests")]
    fn print_raw_token_diagnostics(label: &str, text: &str, token: &str) {
        let count = text.matches(token).count();
        println!("{label}_count[{token}]={count}");
        if let Some(offset) = text.find(token) {
            println!(
                "{label}_excerpt[{token}]={}",
                excerpt_around_offset(text, offset, 160)
            );
        }
    }

    #[cfg(feature = "mssql-live-tests")]
    fn print_number_format_slot_diagnostics(label: &str, text: &str) {
        let Some(debug) = crate::mssql_dump::debug_moxel_number_format_usage(text) else {
            println!("{label}_number_format_slots=unavailable");
            return;
        };
        let slot_summaries = debug
            .slots
            .iter()
            .enumerate()
            .map(|(index, slot)| format!("{index}:{slot}"))
            .collect::<Vec<_>>()
            .join("; ");
        println!("{label}_number_format_slots={slot_summaries}");
        let usage_summaries = debug
            .format_slot_indices
            .iter()
            .enumerate()
            .filter_map(|(index, slot)| slot.map(|slot| format!("{}->{}", index + 1, slot)))
            .collect::<Vec<_>>()
            .join(", ");
        println!("{label}_number_format_usages={usage_summaries}");
    }

    #[cfg(feature = "mssql-live-tests")]
    fn print_moxel_spreadsheet_summary(label: &str, blob: &[u8]) {
        let Some(summary) = crate::mssql_dump::debug_moxel_spreadsheet_summary_from_blob(blob)
        else {
            println!("{label}_spreadsheet_summary=unavailable");
            return;
        };
        println!(
            "{label}_spreadsheet_summary=columns:{} column_slots:{} source_offset:{} default_format:{:?} column_formats:{} body_formats:{}",
            summary.column_count,
            summary.column_format_slots,
            summary.source_column_format_offset,
            summary.default_format_index,
            summary.column_formats_len,
            summary.formats_len
        );
        println!(
            "{label}_number_format_indices={}",
            summary
                .number_format_indices
                .iter()
                .map(|index| index.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        );
        println!("{label}_first_columns={}", summary.first_columns.join(", "));
        println!("{label}_first_rows={}", summary.first_rows.join(", "));
    }

    #[cfg(feature = "mssql-live-tests")]
    fn spreadsheet_format_blocks(xml: &str) -> Vec<String> {
        let mut blocks = Vec::new();
        let mut cursor = 0usize;
        while let Some(start_rel) = xml[cursor..].find("<format>") {
            let start = cursor + start_rel;
            let Some(end_rel) = xml[start..].find("</format>") else {
                break;
            };
            let end = start + end_rel + "</format>".len();
            blocks.push(xml[start..end].to_string());
            cursor = end;
        }
        blocks
    }

    #[cfg(feature = "mssql-live-tests")]
    fn find_format_index_with_fragments(xml: &str, fragments: &[&str]) -> Option<usize> {
        spreadsheet_format_blocks(xml)
            .iter()
            .position(|block| fragments.iter().all(|fragment| block.contains(fragment)))
            .map(|index| index + 1)
    }

    #[cfg(feature = "mssql-live-tests")]
    fn live_compare_native_and_packed_spreadsheet_template(
        source_root: &Path,
        owner_xml: &Path,
        template_xml: &Path,
    ) -> anyhow::Result<()> {
        let source = MetadataSourceContext::new(source_root.to_path_buf());
        let owner_bytes = fs::read(owner_xml)
            .with_context(|| format!("failed to read owner XML {}", owner_xml.display()))?;
        let properties = parse_simple_metadata_xml_properties(&owner_bytes)
            .with_context(|| format!("failed to parse owner XML {}", owner_xml.display()))?;
        let body_id = format!("{}.0", properties.uuid);
        let object_refs = source.moxel_object_refs()?;
        let native_blob = super::fetch_config_blob(&test_sql(), "ut_ibcmd", &body_id)?;
        let applied_blob =
            super::fetch_config_blob(&test_sql(), "ut_ibcmd_sweep_01", &body_id).ok();
        let local_rows = super::prepare_spreadsheet_template_body_row(
            &test_sql(),
            "ut_ibcmd",
            owner_xml,
            &properties,
            Some(&source),
            &test_compile_axes(),
        )?;
        let local_blob = local_rows
            .first()
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "local pack produced no body rows for {}",
                    template_xml.display()
                )
            })?
            .blob
            .clone();
        let baseline_xml = fs::read_to_string(template_xml)
            .with_context(|| format!("failed to read template XML {}", template_xml.display()))?;
        let native_xml = extract_moxel_spreadsheet_xml(&native_blob, &object_refs)
            .ok_or_else(|| anyhow::anyhow!("failed to extract native MOXCEL {}", body_id))?;
        let local_xml = extract_moxel_spreadsheet_xml(&local_blob, &object_refs)
            .ok_or_else(|| anyhow::anyhow!("failed to extract local MOXCEL {}", body_id))?;
        let applied_xml = applied_blob
            .as_ref()
            .and_then(|blob| extract_moxel_spreadsheet_xml(blob, &object_refs));
        let native_text = String::from_utf8(inflate_raw_deflate_for_test(&native_blob)?)
            .context("native MOXCEL is not valid UTF-8")?;
        let local_text = String::from_utf8(inflate_raw_deflate_for_test(&local_blob)?)
            .context("local MOXCEL is not valid UTF-8")?;
        let applied_text = applied_blob
            .as_ref()
            .and_then(|blob| inflate_raw_deflate_for_test(blob).ok())
            .and_then(|bytes| String::from_utf8(bytes).ok());
        let interesting_format_index = find_format_index_with_fragments(
            &baseline_xml,
            &[
                "<backColor>style:FieldBackColor</backColor>",
                "<drawingBorder>4</drawingBorder>",
            ],
        )
        .unwrap_or(0);
        let baseline_blocks = spreadsheet_format_blocks(&baseline_xml);
        let native_blocks = spreadsheet_format_blocks(&native_xml);
        let local_blocks = spreadsheet_format_blocks(&local_xml);
        println!("template={}", template_xml.display());
        println!("body_id={body_id}");
        println!(
            "blob_sizes native={} local={} applied={}",
            native_blob.len(),
            local_blob.len(),
            applied_blob.as_ref().map(|blob| blob.len()).unwrap_or(0)
        );
        println!(
            "blob_sha256 native={} local={} applied={}",
            hex_sha256(&native_blob),
            hex_sha256(&local_blob),
            applied_blob
                .as_ref()
                .map(|blob| hex_sha256(blob))
                .unwrap_or_else(|| "unavailable".to_string())
        );
        println!(
            "raw_field_back_color_code_count native={} local={} applied={}",
            native_text.matches("{-10}").count(),
            local_text.matches("{-10}").count(),
            applied_text
                .as_ref()
                .map(|text| text.matches("{-10}").count())
                .unwrap_or(0)
        );
        print_moxel_spreadsheet_summary("native_raw", &native_blob);
        print_moxel_spreadsheet_summary("local_raw", &local_blob);
        if let Some(applied_blob) = applied_blob.as_ref() {
            print_moxel_spreadsheet_summary("applied_raw", applied_blob);
        }
        for token in ["ДФ=dd.MM.yyyy", "ЧДЦ=2", "ЧЦ=10; ЧДЦ=4", "БЛ=; БИ=√"] {
            print_raw_token_diagnostics("native_raw", &native_text, token);
            print_raw_token_diagnostics("local_raw", &local_text, token);
            if let Some(applied_text) = applied_text.as_ref() {
                print_raw_token_diagnostics("applied_raw", applied_text, token);
            }
        }
        print_number_format_slot_diagnostics("native_raw", &native_text);
        print_number_format_slot_diagnostics("local_raw", &local_text);
        if let Some(applied_text) = applied_text.as_ref() {
            print_number_format_slot_diagnostics("applied_raw", applied_text);
        }
        if let Some(offset) = native_text.find("{-10}") {
            println!(
                "native_field_back_color_excerpt={}",
                excerpt_around_offset(&native_text, offset, 160)
            );
        }
        if let Some(offset) = local_text.find("{-10}") {
            println!(
                "local_field_back_color_excerpt={}",
                excerpt_around_offset(&local_text, offset, 160)
            );
        }
        if let Some(applied_text) = applied_text.as_ref()
            && let Some(offset) = applied_text.find("{-10}")
        {
            println!(
                "applied_field_back_color_excerpt={}",
                excerpt_around_offset(applied_text, offset, 160)
            );
        }
        println!(
            "xml_equal baseline_vs_native={} baseline_vs_local={} baseline_vs_applied={} native_vs_local={} local_vs_applied={}",
            baseline_xml == native_xml,
            baseline_xml == local_xml,
            applied_xml.as_ref() == Some(&baseline_xml),
            native_xml == local_xml,
            applied_xml.as_ref() == Some(&local_xml)
        );
        println!(
            "format_index_with_field_back_color_and_drawing_border={interesting_format_index}"
        );
        if interesting_format_index > 0 {
            let index = interesting_format_index - 1;
            let baseline_block = baseline_blocks.get(index).cloned().unwrap_or_default();
            let native_block = native_blocks.get(index).cloned().unwrap_or_default();
            let local_block = local_blocks.get(index).cloned().unwrap_or_default();
            println!(
                "baseline_format[{interesting_format_index}]={}",
                baseline_block
            );
            println!("native_format[{interesting_format_index}]={}", native_block);
            println!("local_format[{interesting_format_index}]={}", local_block);
            println!(
                "baseline_format_index_in_native={}",
                native_blocks
                    .iter()
                    .position(|block| block == &baseline_block)
                    .map(|value| value + 1)
                    .unwrap_or(0)
            );
            println!(
                "baseline_format_index_in_local={}",
                local_blocks
                    .iter()
                    .position(|block| block == &baseline_block)
                    .map(|value| value + 1)
                    .unwrap_or(0)
            );
            let nearby_start = index.saturating_sub(2);
            let nearby_end = (index + 3).min(local_blocks.len());
            for nearby_index in nearby_start..nearby_end {
                println!(
                    "local_nearby_format[{}]={}",
                    nearby_index + 1,
                    local_blocks.get(nearby_index).cloned().unwrap_or_default()
                );
            }
            println!(
                "local_first_field_back_color_index={}",
                local_blocks
                    .iter()
                    .position(|block| block.contains("<backColor>style:FieldBackColor</backColor>"))
                    .map(|value| value + 1)
                    .unwrap_or(0)
            );
            println!(
                "local_first_drawing_border_4_index={}",
                local_blocks
                    .iter()
                    .position(|block| block.contains("<drawingBorder>4</drawingBorder>"))
                    .map(|value| value + 1)
                    .unwrap_or(0)
            );
        }
        match first_diff_offset(&native_text, &local_text) {
            Some(offset) => {
                println!("raw_text_first_diff_offset={offset}");
                println!(
                    "native_excerpt={}",
                    excerpt_around_offset(&native_text, offset, 160)
                );
                println!(
                    "local_excerpt={}",
                    excerpt_around_offset(&local_text, offset, 160)
                );
            }
            None => println!("raw_text_first_diff_offset=none"),
        }
        if let Some(applied_text) = applied_text.as_ref() {
            match first_diff_offset(&local_text, applied_text) {
                Some(offset) => {
                    println!("local_vs_applied_raw_text_first_diff_offset={offset}");
                    println!(
                        "local_vs_applied_local_excerpt={}",
                        excerpt_around_offset(&local_text, offset, 160)
                    );
                    println!(
                        "local_vs_applied_applied_excerpt={}",
                        excerpt_around_offset(applied_text, offset, 160)
                    );
                }
                None => println!("local_vs_applied_raw_text_first_diff_offset=none"),
            }
        }
        Ok(())
    }

    fn test_metadata_stage_object(
        kind: &str,
        uuid: &str,
        name: &str,
        xml: &str,
        body_paths: &[&str],
    ) -> PreparedMetadataObjectStage {
        PreparedMetadataObjectStage {
            object_id: uuid.to_string(),
            kind: kind.to_string(),
            xml: PathBuf::from(xml),
            properties: test_simple_metadata_properties(kind, uuid, name),
            metadata_plain_bytes: 1,
            metadata_blob: vec![0x10, 0x20, 0x30],
            metadata_blob_sha256: "meta".to_string(),
            body_rows: body_paths
                .iter()
                .enumerate()
                .map(|(index, path)| PreparedMetadataBodyStage {
                    body_id: format!("{uuid}.{index}"),
                    path: PathBuf::from(path),
                    blob: vec![index as u8, 0xAA],
                    blob_sha256: format!("body-{index}"),
                })
                .collect(),
        }
    }

    #[test]
    fn a_patch_stage_prepares_the_objects_of_every_root_folder_but_the_common_modules() {
        for (folder, _) in crate::metadata_model::index::ROOT_COLLECTIONS {
            let path = format!("{folder}/Object.xml");
            assert_eq!(
                super::is_root_metadata_xml(&path),
                *folder != "CommonModules",
                "{folder}"
            );
        }
        // The 8.5 folder of the palette colors, at any case; nested and stray folders are not roots.
        assert!(super::is_root_metadata_xml("PaletteColors/Color.xml"));
        assert!(super::is_root_metadata_xml("palettecolors/Color.xml"));
        assert!(!super::is_root_metadata_xml("Forms/Form.xml"));
        assert!(!super::is_root_metadata_xml("Catalogs/X/Ext/Y.xml"));
    }

    #[test]
    fn a_delta_stage_stages_only_the_rows_whose_source_differs() {
        use super::{StageAdditions, bulk_stage_rows, delta_stage, source_stage_change_ids};
        use std::collections::HashSet;
        let root = Path::new("R");
        let object = || {
            test_metadata_stage_object(
                "Catalog",
                "u1",
                "X",
                "R/Catalogs/X.xml",
                &[
                    "R/Catalogs/X/Ext/ObjectModule.bsl",
                    "R/Catalogs/Y/Ext/Other.bsl",
                    "R/Catalogs/X/Ext/Predefined.xml",
                ],
            )
        };
        let none = |_: &str| delta_stage::Pending::No;
        let no_ids = HashSet::new();

        // Only the descriptor file differs: its row is staged and no body is.
        let mut delta = delta_stage::Delta::for_test(&["catalogs/x.xml"], &[], &[]);
        let mut only_descriptor = object();
        assert!(delta.trim_object(root, &mut only_descriptor, &no_ids, &none, None));
        assert!(!only_descriptor.metadata_blob.is_empty());
        assert!(only_descriptor.body_rows.is_empty());

        // Only an independent module differs: unchanged sibling bodies and descriptor stay.
        let mut delta =
            delta_stage::Delta::for_test(&["catalogs/x/ext/objectmodule.bsl"], &[], &[]);
        let mut only_module = object();
        assert!(delta.trim_object(root, &mut only_module, &no_ids, &none, None));
        assert!(only_module.metadata_blob.is_empty());
        assert_eq!(
            only_module
                .body_rows
                .iter()
                .map(|body| body.body_id.as_str())
                .collect::<Vec<_>>(),
            ["u1.0"]
        );
        // The rows a stage writes leave the emptied descriptor out.
        let additions = StageAdditions::default();
        let staged = only_module.clone();
        let rows = bulk_stage_rows(
            std::slice::from_ref(&staged),
            &[],
            b"versions",
            &additions,
            false,
        );
        assert_eq!(
            rows.iter().map(|row| row.file_name).collect::<Vec<_>>(),
            ["u1.0", "versions"]
        );
        assert_eq!(
            source_stage_change_ids(std::slice::from_ref(&staged), &[]),
            ["u1.0"]
        );

        let batches = build_source_stage_batches(vec![staged], vec![], 500);
        let batch = &batches[0];
        let report = &source_stage_batch_reports(&batches)[0];
        assert_eq!(report.expected_total_rows, 4);
        let script = super::build_stage_source_objects_sql(
            "test",
            &batch.metadata_objects,
            &[],
            b"versions",
            super::StableStageRows::Copy,
            true,
            report.expected_total_rows,
        );
        assert!(!script.contains("SELECT N'u1'"));
        assert!(script.contains("u1.0"));

        // Nothing differs: nothing is left.
        let mut delta = delta_stage::Delta::for_test(&[], &[], &[]);
        let mut unchanged = object();
        assert!(!delta.trim_object(root, &mut unchanged, &no_ids, &none, None));
        assert_eq!(delta.stats.rows_left_out, 4);

        // The guard said a file of the object differs from the tree: every row is staged.
        let mut delta = delta_stage::Delta::for_test(&[], &[], &[]).with_units(&["catalogs/x.xml"]);
        assert!(delta.widen(&[super::stage_guard::FileDifference {
            path: "Catalogs/X/Ext/Help/ru.html".to_string(),
            difference: super::stage_guard::Difference::OnlyInTree,
        }]));
        let mut widened = object();
        assert!(delta.trim_object(root, &mut widened, &no_ids, &none, None));
        assert!(!widened.metadata_blob.is_empty());
        assert_eq!(widened.body_rows.len(), 3);
    }

    #[test]
    fn a_delta_stage_takes_a_common_module_row_by_row() {
        use super::delta_stage;
        use std::collections::HashSet;
        let root = Path::new("R");
        let module = || {
            test_common_module_stage_object(
                "m1",
                "M",
                "R/CommonModules/M.xml",
                "R/CommonModules/M/Ext/Module.bsl",
            )
        };
        let none = |_: &str| delta_stage::Pending::No;
        let mut delta = delta_stage::Delta::for_test(&["commonmodules/m/ext/module.bsl"], &[], &[]);
        let mut edited = module();
        assert!(delta.trim_module(root, &mut edited, &HashSet::new(), &none, None));
        assert_eq!(edited.row_ids(), ["m1.0"]);
        assert_eq!(edited.row_count(), 1);
        let script = super::build_stage_source_objects_sql(
            "test",
            &[],
            &[edited],
            b"versions",
            super::StableStageRows::Copy,
            true,
            4,
        );
        assert!(!script.contains("SELECT N'm1'"));
        assert!(script.contains("SELECT N'm1.0'"));

        let mut delta = delta_stage::Delta::for_test(&["commonmodules/m.xml"], &[], &[]);
        let mut renamed = module();
        assert!(delta.trim_module(root, &mut renamed, &HashSet::new(), &none, None));
        assert_eq!(renamed.row_ids(), ["m1"]);

        let mut delta = delta_stage::Delta::for_test(&[], &[], &[]);
        let mut unchanged = module();
        assert!(!delta.trim_module(root, &mut unchanged, &HashSet::new(), &none, None));

        let files = ["commonmodules/m.xml", "commonmodules/m/ext/module.bsl"];
        let mut delta = delta_stage::Delta::for_test(&files, &[], &[]);
        let mut candidate = module();
        candidate.metadata_blob = crate::module_blob::deflate_raw(b"descriptor").unwrap();
        candidate.module_blob = crate::module_blob::deflate_raw(b"module").unwrap();
        let stored = std::collections::HashMap::from([
            (
                "m1".into(),
                std::sync::Arc::new(candidate.metadata_blob.clone()),
            ),
            (
                "m1.0".into(),
                std::sync::Arc::new(candidate.module_blob.clone()),
            ),
        ]);
        let mut changed = candidate.clone();
        assert!(!delta.trim_module(root, &mut candidate, &HashSet::new(), &none, Some(&stored)));
        changed.module_blob = crate::module_blob::deflate_raw(b"modified").unwrap();
        assert!(delta.trim_module(root, &mut changed, &HashSet::new(), &none, Some(&stored)));
        assert_eq!(changed.row_ids(), ["m1.0"]);
    }

    fn test_common_module_stage_object(
        uuid: &str,
        name: &str,
        xml: &str,
        text: &str,
    ) -> PreparedCommonModuleObjectStage {
        PreparedCommonModuleObjectStage {
            module_id: uuid.to_string(),
            module_body_id: format!("{uuid}.0"),
            has_module_body: true,
            xml: PathBuf::from(xml),
            text: PathBuf::from(text),
            properties: test_common_module_properties(uuid, name),
            metadata_plain_bytes: 1,
            metadata_blob: vec![0x40, 0x50],
            metadata_blob_sha256: "module-meta".to_string(),
            text_bytes: 4,
            module_blob: vec![0x60, 0x70, 0x80],
            module_blob_sha256: "module-body".to_string(),
        }
    }

    fn binary_module_container_for_test(storage_version: u32) -> Vec<u8> {
        let mut inner = build_v8_container(&[
            V8Element {
                name: "info".to_string(),
                header: make_v8_element_header("info"),
                data: b"\xEF\xBB\xBF{3,1,0,\"\",0}".to_vec(),
            },
            V8Element {
                name: "image".to_string(),
                header: make_v8_element_header("image"),
                data: b"compiled-module-image".to_vec(),
            },
        ])
        .unwrap();
        inner[8..12].copy_from_slice(&storage_version.to_le_bytes());
        inner
    }

    fn sample_schedule_xml() -> &'static [u8] {
        br#"<?xml version="1.0" encoding="UTF-8"?>
<JobSchedule xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" xmlns:ent="http://v8.1c.ru/8.1/data/enterprise" version="2.20">
	<Schedule BeginDate="0001-01-01" EndDate="0001-01-01" BeginTime="08:00:00" EndTime="17:00:00" CompletionTime="00:00:00" CompletionInterval="0" RepeatPeriodInDay="60" RepeatPause="0" WeekDayInMonth="0" DayInMonth="1" WeeksPeriod="1" DaysRepeatPeriod="0">
		<ent:WeekDays>6 7</ent:WeekDays>
		<ent:Months>1 2 3 4 5 6 7 8 9 10 11 12</ent:Months>
	</Schedule>
</JobSchedule>
"#
    }

    fn sample_ext_picture_xml(file_name: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<ExtPicture xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.17">
	<Picture>
		<xr:Abs>{file_name}</xr:Abs>
	</Picture>
</ExtPicture>
"#
        )
    }

    #[test]
    fn fresh_spreadsheet_import_uses_modern_fonts_even_with_carried_form_layout() {
        let xml = br#"<document xmlns:pal="http://v8.1c.ru/8.1/data/ui/colors/palette"/>"#;
        let original = b"MOXCEL\xef\xbb\xbf{0,\r\n{7,3,2,90,1,100},\"keep\"}";
        let modern = b"MOXCEL\xef\xbb\xbf{0,\r\n{8,3,2,90,1,100},\"keep\"}";
        let mut source = MetadataSourceContext::new(std::path::PathBuf::new());
        let compile = |xml: &[u8], source: &MetadataSourceContext| {
            let packed = crate::module_blob::deflate_raw(original).unwrap();
            let output =
                super::spreadsheet_template_for_platform(xml, packed, Some(source)).unwrap();
            crate::module_blob::inflate_raw(&output).unwrap()
        };
        ibcmd_form_writer::with_container_settings(Vec::new, true, || {
            assert_eq!(compile(xml, &source), original.as_slice());
            source.enable_fresh_import_2_21();
            assert_eq!(compile(xml, &source), modern.as_slice());
            assert_eq!(compile(b"<document/>", &source), original.as_slice());
        });
    }

    fn sample_spreadsheet_template_xml() -> &'static [u8] {
        br#"<?xml version="1.0" encoding="UTF-8"?>
<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet" xmlns:v8="http://v8.1c.ru/8.1/data/core">
	<columns>
		<size>1</size>
	</columns>
	<rowsItem>
		<index>0</index>
		<row>
			<c>
				<c>
					<f>0</f>
					<tl>
						<v8:item>
							<v8:lang>en</v8:lang>
							<v8:content>Total</v8:content>
						</v8:item>
					</tl>
				</c>
			</c>
		</row>
	</rowsItem>
</document>
"#
    }

    fn sample_html_template_xml() -> &'static [u8] {
        br#"<?xml version="1.0" encoding="UTF-8"?>
<Help xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" version="2.20">
	<Page>index</Page>
</Help>
"#
    }

    fn sample_data_composition_template_xml() -> Vec<u8> {
        // Local/DataSetObject with one xs:string field, written the way the
        // export writes a source document: the loader only accepts a body
        // the exporter reads back as the file it was compiled from.
        let lines = [
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>",
            "<DataCompositionSchema xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\" xmlns:dcscom=\"http://v8.1c.ru/8.1/data-composition-system/common\" xmlns:dcscor=\"http://v8.1c.ru/8.1/data-composition-system/core\" xmlns:dcsset=\"http://v8.1c.ru/8.1/data-composition-system/settings\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">",
            "\t<dataSource>",
            "\t\t<name>Source1</name>",
            "\t\t<dataSourceType>Local</dataSourceType>",
            "\t</dataSource>",
            "\t<dataSet xsi:type=\"DataSetObject\">",
            "\t\t<name>Rows</name>",
            "\t\t<field xsi:type=\"DataSetFieldField\">",
            "\t\t\t<dataPath>Name</dataPath>",
            "\t\t\t<field>Name</field>",
            "\t\t\t<valueType>",
            "\t\t\t\t<v8:Type>xs:string</v8:Type>",
            "\t\t\t\t<v8:StringQualifiers>",
            "\t\t\t\t\t<v8:Length>20</v8:Length>",
            "\t\t\t\t\t<v8:AllowedLength>Variable</v8:AllowedLength>",
            "\t\t\t\t</v8:StringQualifiers>",
            "\t\t\t</valueType>",
            "\t\t</field>",
            "\t\t<dataSource>Source1</dataSource>",
            "\t\t<objectName>Rows</objectName>",
            "\t</dataSet>",
            "\t<settingsVariant>",
            "\t\t<dcsset:name>Main</dcsset:name>",
            "\t\t<dcsset:presentation xsi:type=\"v8:LocalStringType\">",
            "\t\t\t<v8:item>",
            "\t\t\t\t<v8:lang>ru</v8:lang>",
            "\t\t\t\t<v8:content>Main</v8:content>",
            "\t\t\t</v8:item>",
            "\t\t</dcsset:presentation>",
            "\t\t<dcsset:settings xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" xmlns:web=\"http://v8.1c.ru/8.1/data/ui/colors/web\" xmlns:win=\"http://v8.1c.ru/8.1/data/ui/colors/windows\">",
            "\t\t\t<dcsset:item xsi:type=\"dcsset:StructureItemGroup\">",
            "\t\t\t\t<dcsset:order>",
            "\t\t\t\t\t<dcsset:item xsi:type=\"dcsset:OrderItemAuto\"/>",
            "\t\t\t\t</dcsset:order>",
            "\t\t\t\t<dcsset:selection>",
            "\t\t\t\t\t<dcsset:item xsi:type=\"dcsset:SelectedItemAuto\"/>",
            "\t\t\t\t</dcsset:selection>",
            "\t\t\t</dcsset:item>",
            "\t\t</dcsset:settings>",
            "\t</settingsVariant>",
            "</DataCompositionSchema>",
        ];
        lines.join("\r\n").into_bytes()
    }

    fn sample_style_body_xml() -> &'static [u8] {
        br#"<?xml version="1.0" encoding="UTF-8"?>
<Style xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" xmlns:web="http://v8.1c.ru/8.1/data/ui/colors/web" version="2.21">
	<Item name="FormBackColor">
		<Color>web:Cream</Color>
	</Item>
</Style>
"#
    }

    fn sample_raw_command_interface_xml() -> &'static [u8] {
        br#"<?xml version="1.0" encoding="UTF-8"?>
<CommandInterface xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.20">
	<CommandsVisibility>
		<Command name="100:aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
			<Visibility><xr:Common>true</xr:Common></Visibility>
		</Command>
	</CommandsVisibility>
</CommandInterface>
"#
    }

    #[test]
    fn versions_dependency_uses_the_exact_config_key() {
        let required = super::classify_versions_dependency(&test_compile_axes(), 3).unwrap();
        assert_eq!(required.as_str(), "versions");
    }

    #[test]
    fn unsupported_metadata_dialect_blocks_before_sqlcmd() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-unsupported-dialect-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let xml_path = root.join("Documents").join("Order.xml");
        fs::create_dir_all(xml_path.parent().unwrap()).unwrap();
        fs::write(
            &xml_path,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.23">
  <Document uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
    <Properties><Name>Order</Name></Properties>
  </Document>
</MetaDataObject>"#,
        )
        .unwrap();

        let error =
            super::prepare_metadata_object_stage(&test_sql(), "missing-database", xml_path, None)
                .unwrap_err();

        assert!(error.to_string().contains("unsupported metadata XML"));
        assert!(error.to_string().contains("XML dialect 2.23"));
    }

    const MANAGED_FORM_DESCRIPTOR: &[u8] = b"<MetaDataObject><CommonForm><Properties><FormType>Managed</FormType></Properties></CommonForm></MetaDataObject>";

    #[test]
    fn unsupported_form_dialect_blocks_before_base_fetch() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-unsupported-form-dialect-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let metadata_xml = root.join("CommonForms").join("Item.xml");
        let body_path = root
            .join("CommonForms")
            .join("Item")
            .join("Ext")
            .join("Form.xml");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::write(
            &body_path,
            br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"/>"#,
        )
        .unwrap();
        let properties = test_simple_metadata_properties(
            "CommonForm",
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
            "Item",
        );
        let axes =
            super::mssql_compile_axes(ibcmd_core::version::XmlDialect::parse("2.23").unwrap());

        let error = super::prepare_form_body_row(
            &test_sql(),
            "missing-database",
            &metadata_xml,
            MANAGED_FORM_DESCRIPTOR,
            &properties,
            None,
            &axes,
            None,
        )
        .unwrap_err();

        assert!(error.to_string().contains("unsupported Form body"));
        assert!(error.to_string().contains("XML dialect 2.23"));
    }

    #[test]
    fn new_form_without_services_uses_the_source_template() -> anyhow::Result<()> {
        let root = crate::test_scratch::TestScratch::new("form-without-services");
        let metadata = root.join("CommonForms/Item.xml");
        let form = root.join("CommonForms/Item/Ext/Form.xml");
        fs::create_dir_all(form.parent().unwrap())?;
        fs::write(&form, r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform"/>"#)?;
        let mut original = None;
        for version in ["2.20", "2.21", "2.22"] {
            let descriptor = format!(
                r#"<MetaDataObject version="{version}"><CommonForm uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa"><Properties><Name>Item</Name><FormType>Managed</FormType></Properties></CommonForm></MetaDataObject>"#
            );
            fs::write(&metadata, &descriptor)?;
            let xml = descriptor.as_bytes();
            let rows = super::prepare_form_body_row(
                &crate::sql::SqlExec::detached(super::BASE_FREE_MISSING_ROW),
                "",
                &metadata,
                xml,
                &super::parse_simple_metadata_xml_properties(xml)?,
                None,
                &super::mssql_compile_axes_from_metadata_xml(xml)?,
                None,
            )?;
            let body = crate::module_blob::parse_form_body_blob(&rows[0].blob)?;
            assert!(body.layout.starts_with("{50,"), "{version}");
            assert_eq!(body.trailing_fields, 4);
            if let Some(expected) = &original {
                assert_eq!(&rows[0].blob, expected, "{version}");
            } else {
                original = Some(rows[0].blob.clone());
            }
        }
        Ok(())
    }

    #[test]
    fn compact_group_readiness_matches_staging() -> anyhow::Result<()> {
        let root = crate::test_scratch::TestScratch::new("compact-group-readiness");
        let metadata = root.join("CommonForms/Item.xml");
        let form = root.join("CommonForms/Item/Ext/Form.xml");
        fs::create_dir_all(form.parent().unwrap())?;
        let descriptor = br#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21"><CommonForm uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa"><Properties><Name>Item</Name><FormType>Managed</FormType></Properties></CommonForm></MetaDataObject>"#;
        fs::write(&metadata, descriptor)?;
        let bar = r#"<AutoCommandBar name="Bar" id="-1"/>"#;
        for (version, services, ready) in [
            ("", "", false),
            (r#" version="2.21""#, "", false),
            (r#" version="2.20""#, "", true),
            ("", bar, true),
        ] {
            fs::write(
                &form,
                format!(
                    r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform"{version}>{services}<ChildItems><UsualGroup name="Section" id="1"/></ChildItems></Form>"#
                ),
            )?;
            let report = super::source_bootstrap_readiness_report(
                &root,
                std::slice::from_ref(&metadata),
                &[],
            )?;
            let row = report
                .rows
                .iter()
                .find(|r| r.row_kind == "form_body")
                .unwrap();
            let staged = super::prepare_form_body_row(
                &crate::sql::SqlExec::detached(super::BASE_FREE_MISSING_ROW),
                "",
                &metadata,
                descriptor,
                &super::parse_simple_metadata_xml_properties(descriptor)?,
                None,
                &super::mssql_compile_axes_from_metadata_xml(descriptor)?,
                None,
            );
            if ready {
                assert_eq!(row.generation, "can_generate_without_base_blob");
                assert!(!row.current_staging_fetches_base_blob);
                assert_eq!(staged?.len(), 1);
                continue;
            }
            assert_eq!(row.generation, "requires_base_blob");
            assert!(row.current_staging_fetches_base_blob);
            let reason = format!("{:#}", staged.unwrap_err());
            assert!(reason.contains("no auto command bar"), "{reason}");
            for detail in [
                "UsualGroup",
                "AutoCommandBar",
                "ContextMenu",
                "ExtendedTooltip",
            ] {
                assert!(reason.contains(detail), "{reason}");
                assert!(row.reason.contains(detail), "{}", row.reason);
            }
        }
        Ok(())
    }

    #[test]
    fn main_form_refusal_names_the_form_and_the_unsupported_property() -> anyhow::Result<()> {
        let root = crate::test_scratch::TestScratch::new("form-refusal");
        let metadata = root.join("CommonForms/Item.xml");
        let form = root.join("CommonForms/Item/Ext/Form.xml");
        fs::create_dir_all(form.parent().unwrap())?;
        let descriptor = br#"<MetaDataObject version="2.22"><CommonForm uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa"><Properties><Name>Item</Name><FormType>Managed</FormType></Properties></CommonForm></MetaDataObject>"#;
        fs::write(&metadata, descriptor)?;
        fs::write(
            form,
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform"><FutureSetting/></Form>"#,
        )?;
        let error = super::prepare_form_body_row(
            &crate::sql::SqlExec::detached(super::BASE_FREE_MISSING_ROW),
            "",
            &metadata,
            descriptor,
            &super::parse_simple_metadata_xml_properties(descriptor)?,
            None,
            &super::mssql_compile_axes_from_metadata_xml(descriptor)?,
            None,
        )
        .unwrap_err();
        let reason = format!("{error:#}");
        assert!(reason.contains("2.22 form Item"), "{reason}");
        assert!(reason.contains("FutureSetting"), "{reason}");
        Ok(())
    }

    #[test]
    fn versionless_form_uses_the_descriptors_command_layout() -> anyhow::Result<()> {
        let root =
            std::env::temp_dir().join(format!("ibcmd-form-version-{}", uuid::Uuid::new_v4()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let metadata = root.join("CommonForms/Item.xml");
        let form = root.join("CommonForms/Item/Ext/Form.xml");
        fs::create_dir_all(form.parent().unwrap())?;
        let properties = test_simple_metadata_properties(
            "CommonForm",
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
            "Item",
        );
        let source = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform"><AutoCommandBar name="FormCommandBar" id="-1"/><Commands><Command name="Run" id="1000001"><Action>Start</Action><Action callType="After">Finish</Action></Command></Commands></Form>"#;
        let stage = |version: &str, source: &str| -> anyhow::Result<_> {
            fs::write(&form, source)?;
            let descriptor = format!(
                r#"<MetaDataObject version="{version}"><CommonForm><Properties><ObjectBelonging>Own</ObjectBelonging><FormType>Managed</FormType></Properties></CommonForm></MetaDataObject>"#
            );
            fs::write(&metadata, &descriptor)?;
            let mut issues = Vec::new();
            let rows = super::prepare_form_body_row(
                &crate::sql::SqlExec::detached(super::BASE_FREE_MISSING_ROW),
                "",
                &metadata,
                descriptor.as_bytes(),
                &properties,
                None,
                &super::mssql_compile_axes_from_metadata_xml(descriptor.as_bytes())?,
                Some(super::FormWarnings::Bootstrap(
                    super::empty_stage::BootstrapWarnings {
                        root: &root,
                        fresh_import: false,
                        issues: &mut issues,
                    },
                )),
            )?;
            if version == "2.22" {
                assert_eq!(issues.len(), 1);
                assert_eq!(issues[0].element, "CommonForms/Item/Ext/Form.xml");
                assert!(issues[0].message.contains("Start"));
                assert!(!issues[0].message.contains("Finish"));
            } else {
                assert!(issues.is_empty());
            }
            Ok(rows)
        };
        for version in ["2.20", "2.21", "2.22"] {
            let rows = stage(version, source)?;
            let body = crate::module_blob::parse_form_body_blob(&rows[0].blob)?;
            assert_eq!(
                ibcmd_form_body::layout_8_5_1::is_form_body_8_5_1(&body),
                version != "2.20"
            );
            let command = &body.trailing[2];
            assert_eq!(command.contains(r#""Start",3,0,0,"#), version != "2.22");
            assert_eq!(command.contains(r#""Finish",3,0,0,"#), version == "2.22");
            assert_eq!(
                command.contains(r#",2,0,"Finish",1,0,2}"#),
                version == "2.20"
            );
            assert_eq!(
                command.contains(r#",2,0,"Finish",1,0,2,0,0}"#),
                version == "2.21"
            );
        }
        let unknown = source.replace(
            "<Action>Start",
            "<Shortcut>UnknownKey</Shortcut><Action>Start",
        );
        let error = stage("2.21", &unknown).unwrap_err();
        assert!(format!("{error:#}").contains("UnknownKey"), "{error:#}");
        let no_bar = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform"><ShowCommandBar>false</ShowCommandBar></Form>"#;
        assert!(stage("2.21", no_bar).is_err());
        Ok(())
    }

    #[test]
    fn descriptor_controls_ordinary_command_storage_without_a_snapshot() -> anyhow::Result<()> {
        let root = std::env::temp_dir().join(format!("ibcmd-form-slots-{}", uuid::Uuid::new_v4()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let metadata = root.join("CommonForms/Item.xml");
        let form = root.join("CommonForms/Item/Ext/Form.xml");
        fs::create_dir_all(form.parent().unwrap())?;
        let properties = test_simple_metadata_properties(
            "CommonForm",
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
            "Item",
        );
        let axes = super::mssql_compile_axes(ibcmd_core::version::XmlDialect::parse("2.22")?);
        for events in [
            "",
            r#"<Events><Event name="OnOpen" callType="After">Open</Event></Events>"#,
        ] {
            fs::write(
                &form,
                format!(
                    r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.22"><AutoCommandBar name="FormCommandBar" id="-1"/>{events}<Commands><Command name="Run" id="1000001"><Action callType="After">Finish</Action><Action>Start</Action></Command></Commands></Form>"#
                ),
            )?;
            for status in ["Own", "Adopted"] {
                let descriptor = format!(
                    "<MetaDataObject><CommonForm><Properties><ObjectBelonging>{status}</ObjectBelonging><FormType>Managed</FormType></Properties></CommonForm></MetaDataObject>"
                );
                fs::write(&metadata, &descriptor)?;
                let rows = super::prepare_form_body_row(
                    &crate::sql::SqlExec::detached(super::BASE_FREE_MISSING_ROW),
                    "",
                    &metadata,
                    descriptor.as_bytes(),
                    &properties,
                    None,
                    &axes,
                    None,
                )?;
                let plain = String::from_utf8(crate::module_blob::inflate_raw(&rows[0].blob)?)?;
                assert!(plain.contains(r#""Start",3,0,0,"#));
                assert_eq!(
                    plain.contains(r#",2,0,"Finish",1,0,2,0,0}"#),
                    status == "Adopted",
                    "{plain}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn prepares_evidenced_marker_50_form_in_base_free_import() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-form-base-free-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let metadata_xml = root.join("CommonForms").join("Item.xml");
        let ext = root.join("CommonForms").join("Item").join("Ext");
        let form_path = ext.join("Form.xml");
        let module_path = ext.join("Form").join("Module.bsl");
        fs::create_dir_all(module_path.parent().unwrap()).unwrap();
        fs::write(&metadata_xml, MANAGED_FORM_DESCRIPTOR).unwrap();
        fs::write(
            &form_path,
            br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><ChildItems><Button name="Run" id="1"/></ChildItems></Form>"#,
        )
        .unwrap();
        fs::write(&module_path, b"Procedure Run()\r\nEndProcedure").unwrap();
        let properties = test_simple_metadata_properties(
            "CommonForm",
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
            "Item",
        );

        let rows = super::prepare_form_body_row(
            &crate::sql::SqlExec::detached(super::BASE_FREE_MISSING_ROW),
            "missing-database",
            &metadata_xml,
            MANAGED_FORM_DESCRIPTOR,
            &properties,
            None,
            &test_compile_axes(),
            None,
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.0");
        assert_eq!(rows[0].path, form_path);
        let registry = crate::profile_registry::load_bundled_profile_registry().unwrap();
        let effective = registry
            .get(&ibcmd_core::artifact::ProfileId::parse("platform-8.3.27.1989").unwrap())
            .unwrap();
        let profile =
            crate::compiler::bodies::form::ManagedFormCodecProfile::from_effective(effective)
                .unwrap();
        let decoded =
            crate::compiler::bodies::form::decode_managed_form(&profile, &rows[0].blob).unwrap();
        assert_eq!(decoded.module_text(), "Procedure Run()\r\nEndProcedure");
        assert!(decoded.parsed().layout.starts_with("{50,"));
    }

    #[test]
    fn external_form_command_without_source_resolver_falls_back_to_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-form-external-command-base-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let metadata_xml = root.join("CommonForms").join("Item.xml");
        let form_path = root
            .join("CommonForms")
            .join("Item")
            .join("Ext")
            .join("Form.xml");
        fs::create_dir_all(form_path.parent().unwrap()).unwrap();
        fs::write(&metadata_xml, MANAGED_FORM_DESCRIPTOR).unwrap();
        fs::write(
            &form_path,
            br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><ChildItems><Button name="Run" id="1"><CommandName>CommonCommand.Run</CommandName></Button></ChildItems></Form>"#,
        )
        .unwrap();
        let properties = test_simple_metadata_properties(
            "CommonForm",
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
            "Item",
        );
        // The base row is asked for: the handle refuses the request.
        let error = super::prepare_form_body_row(
            &test_sql(),
            "missing-database",
            &metadata_xml,
            MANAGED_FORM_DESCRIPTOR,
            &properties,
            None,
            &test_compile_axes(),
            None,
        )
        .unwrap_err();

        assert!(
            format!("{error:#}").contains("a unit test must not reach SQL Server"),
            "unexpected error: {error:#}"
        );
    }

    #[test]
    fn readable_command_interface_fetches_the_required_base_key() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-readable-command-interface-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let owner_xml = root.join("Subsystems").join("Sales.xml");
        let body_path = root
            .join("Subsystems")
            .join("Sales")
            .join("Ext")
            .join("CommandInterface.xml");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::write(&owner_xml, b"<Subsystem/>").unwrap();
        fs::write(
            &body_path,
            br#"<CommandInterface xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.20">
  <CommandsVisibility>
    <Command name="Catalog.Products.StandardCommand.OpenList">
      <Visibility><xr:Common>true</xr:Common></Visibility>
    </Command>
  </CommandsVisibility>
</CommandInterface>"#,
        )
        .unwrap();
        let properties = test_simple_metadata_properties(
            "Subsystem",
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
            "Sales",
        );

        let error = super::prepare_command_interface_body_row(
            &test_sql(),
            "missing-database",
            &owner_xml,
            &properties,
            None,
            &test_compile_axes(),
        )
        .unwrap_err();

        assert!(
            format!("{error:#}").contains("a unit test must not reach SQL Server"),
            "unexpected error: {error:#}"
        );
    }

    #[test]
    fn quotes_sql_identifier_and_string() {
        assert_eq!(quote_ident("a]b"), "[a]]b]");
        assert_eq!(quote_string("a'b"), "a''b");
    }

    #[test]
    fn bulk_stage_rows_are_written_in_bcp_native_layout() {
        let path =
            std::env::temp_dir().join(format!("ibcmd-rs-bulk-layout-{}.bcp", std::process::id()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&path);
        let rows = [
            BulkStageRow {
                file_name: "ab",
                requires_config_row: true,
                blob: &[1, 2, 3],
            },
            BulkStageRow {
                file_name: "Я",
                requires_config_row: false,
                blob: &[],
            },
        ];
        write_bulk_stage_rows(&path, &rows).unwrap();
        let bytes = fs::read(&path).unwrap();
        let _ = fs::remove_file(&path);
        let mut expected = vec![4, 0, b'a', 0, b'b', 0, 1];
        expected.extend_from_slice(&3i64.to_le_bytes());
        expected.extend_from_slice(&0i32.to_le_bytes());
        expected.extend_from_slice(&3i64.to_le_bytes());
        expected.extend_from_slice(&[1, 2, 3]);
        expected.extend_from_slice(&[2, 0, 0x2f, 0x04, 0]);
        expected.extend_from_slice(&0i64.to_le_bytes());
        expected.extend_from_slice(&0i32.to_le_bytes());
        expected.extend_from_slice(&0i64.to_le_bytes());
        assert_eq!(bytes, expected);
    }

    #[test]
    fn a_large_row_is_written_in_parts_that_each_carry_the_whole_size() {
        let path =
            std::env::temp_dir().join(format!("ibcmd-rs-bulk-parts-{}.bcp", std::process::id()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&path);
        let blob = [1u8, 2, 3, 4, 5, 6, 7, 8, 9, 10];
        let rows = [BulkStageRow {
            file_name: "a",
            requires_config_row: false,
            blob: &blob,
        }];
        write_bulk_stage_rows_in_parts(&path, &rows, 4).unwrap();
        let bytes = fs::read(&path).unwrap();
        let _ = fs::remove_file(&path);
        let mut expected = Vec::new();
        for (part, chunk) in blob.chunks(4).enumerate() {
            expected.extend_from_slice(&[2, 0, b'a', 0, 0]);
            expected.extend_from_slice(&10i64.to_le_bytes());
            expected.extend_from_slice(&(part as i32).to_le_bytes());
            expected.extend_from_slice(&(chunk.len() as i64).to_le_bytes());
            expected.extend_from_slice(chunk);
        }
        assert_eq!(bytes, expected);
        // 4 + 4 + 2 bytes: three parts, and the platform's size makes one.
        assert_eq!(bulk_stage_parts(&blob, 4).count(), 3);
        assert_eq!(bulk_stage_part_count(&rows), 1);
        assert_eq!(bulk_stage_parts(&[], 4).count(), 1);
    }

    #[test]
    fn files_stage_bulk_refuses_a_stage_created_after_the_early_check() {
        let sql = build_bulk_stage_apply_sql("Db", "ibcmd_rs_stage_Db_1", 10, 12, true);
        let transaction = sql.find("BEGIN TRAN;").unwrap();
        let refusal = sql.find("FROM dbo.ConfigSave WITH (UPDLOCK, HOLDLOCK)")
            .expect("native import must check ConfigSave again while holding the write transaction lock");
        let delete = sql.find("DELETE FROM dbo.ConfigSave;").unwrap();
        assert!(transaction < refusal && refusal < delete);
        let ordinary = build_bulk_stage_apply_sql("Db", "ibcmd_rs_stage_Db_1", 10, 12, false);
        assert!(!ordinary.contains("FROM dbo.ConfigSave WITH (UPDLOCK, HOLDLOCK)"));
    }

    #[test]
    fn bulk_stage_apply_sql_keeps_the_per_row_guards() {
        let sql = build_bulk_stage_apply_sql("Db", "ibcmd_rs_stage_Db_1", 10, 12, false);
        assert!(sql.contains("USE [Db];"));
        assert!(sql.contains(&crate::mssql_config_apply::sqlgen::timestamp_declarations()));
        assert!(
            sql.contains("SELECT FileName, @now, @now, Attributes, DataSize, BinaryData, PartNo")
        );
        assert!(sql.contains("SELECT s.FileName, @now, @now, ISNULL(c.Attributes, 0)"));
        assert!(sql.contains("FROM tempdb.dbo.[ibcmd_rs_stage_Db_1]) <> 10"));
        assert!(sql.contains("WHERE FileName IN (N'root', N'version') AND PartNo = 0;"));
        assert!(sql.contains("ISNULL(c.Attributes, 0)"));
        assert!(sql.contains("s.Kind = 1 AND NOT EXISTS"));
        assert!(sql.contains("FROM dbo.ConfigSave) <> 12"));
        let drop = sql
            .find("DROP TABLE tempdb.dbo.[ibcmd_rs_stage_Db_1];")
            .unwrap();
        assert!(sql.find("COMMIT;").unwrap() < drop);
        assert!(drop < sql.find("sp_releaseapplock").unwrap());
        assert!(sql.find("THROW 57269").unwrap() < sql.find("DELETE FROM dbo.ConfigSave").unwrap());
    }

    #[test]
    fn bulk_stage_uses_exact_file_name_identity_across_database_collations() {
        // An actual local SQL Server uses Latin1_General_CI_AS in tempdb
        // and Cyrillic_General_CI_AS in the newly created infobase. Neither
        // setting may dictate the identity of a staged native file name.
        let prepare = super::build_bulk_stage_prepare_sql("ibcmd_rs_stage_Db_1");
        assert!(
            prepare.contains("FileName nvarchar(128) COLLATE Latin1_General_100_BIN2 NOT NULL")
        );
        let apply = build_bulk_stage_apply_sql("Db", "ibcmd_rs_stage_Db_1", 10, 12, true);
        assert_eq!(
            apply
                .matches("c.FileName COLLATE Latin1_General_100_BIN2 = s.FileName")
                .count(),
            2,
            "both existence and attribute joins must use the same exact identity"
        );
        assert!(!apply.contains("c.FileName = s.FileName"));
        assert_eq!(
            apply
                .matches("DATALENGTH(c.FileName) = DATALENGTH(s.FileName)")
                .count(),
            2
        );
    }

    #[test]
    fn bcp_command_adds_trust_cert_only_when_requested() {
        use std::path::Path;
        let collect_args = |trust: bool| -> Vec<String> {
            super::bcp_command(
                Path::new("bcp"),
                "db.dbo.ConfigSave",
                "out",
                Path::new("out.bcp"),
                "localhost",
                trust,
            )
            .get_args()
            .map(|arg| arg.to_string_lossy().to_string())
            .collect()
        };

        let without = collect_args(false);
        assert!(without.contains(&"-T".to_string()));
        assert!(without.contains(&"-n".to_string()));
        assert!(
            !without.contains(&"-u".to_string()),
            "default invocation must not pass -u (rejected by bcp 13)"
        );

        let with = collect_args(true);
        assert!(
            with.contains(&"-u".to_string()),
            "--bcp-trust-cert must add -u for bcp 18+"
        );
    }

    #[test]
    fn reads_source_xml_version_from_metadata_object_root() {
        let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <CommonModule uuid="11111111-1111-4111-8111-111111111111"/>
</MetaDataObject>"#;

        assert_eq!(
            source_xml_version_from_bytes(xml).unwrap(),
            Some("2.21".to_string())
        );
    }

    #[test]
    fn staging_rejects_observed_legacy_xml_dialects() {
        for version in ["2.17", "2.18", "2.19"] {
            let xml = format!(r#"<MetaDataObject version="{version}"/>"#);
            let error = super::mssql_compile_axes_from_metadata_xml(xml.as_bytes()).unwrap_err();
            assert_eq!(
                error.to_string(),
                format!("SQL staging does not support XML dialect {version}")
            );
        }
    }

    #[test]
    fn validates_selected_source_xml_version_before_staging() {
        let dir = std::env::temp_dir().join(format!(
            "ibcmd-rs-source-version-test-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&dir);
        fs::create_dir_all(&dir).unwrap();
        let xml = dir.join("CommonModule.xml");
        fs::write(
            &xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20">
  <CommonModule uuid="11111111-1111-4111-8111-111111111111">
    <Properties><Name>Module</Name></Properties>
  </CommonModule>
</MetaDataObject>"#,
        )
        .unwrap();

        validate_selected_source_versions(
            std::slice::from_ref(&xml),
            InfobaseConfigSourceVersion::V2_20,
        )
        .unwrap();
        let error = validate_selected_source_versions(
            std::slice::from_ref(&xml),
            InfobaseConfigSourceVersion::V2_21,
        )
        .unwrap_err();

        assert!(error.to_string().contains("source XML version mismatch"));
    }

    #[test]
    fn selects_root_objects_from_scanned_source_tree() {
        let manifest = SourceManifest {
            root: PathBuf::from(r"C:\sources"),
            generated_at_unix: 0,
            files: vec![
                SourceFile {
                    path: "CommonModules/Foo.xml".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::MetadataXml,
                    xml_root: Some("CommonModule".to_string()),
                    object_hint: Some("CommonModules/Foo".to_string()),
                },
                SourceFile {
                    path: "CommonModules/Foo/Ext/Module.bsl".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::Module,
                    xml_root: None,
                    object_hint: Some("CommonModules/Foo".to_string()),
                },
                SourceFile {
                    path: "Bots/Notify.xml".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::MetadataXml,
                    xml_root: Some("Bot".to_string()),
                    object_hint: Some("Bots/Notify".to_string()),
                },
                SourceFile {
                    path: "CommonModules/Foo/Ext/Module.xml".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::MetadataXml,
                    xml_root: Some("CommonModule".to_string()),
                    object_hint: Some("CommonModules/Foo".to_string()),
                },
                SourceFile {
                    path: "Ext/CommandInterface.xml".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::MetadataXml,
                    xml_root: Some("CommandInterface".to_string()),
                    object_hint: Some("Ext".to_string()),
                },
                SourceFile {
                    path: "Reports/Sales/Templates/Main.xml".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::Template,
                    xml_root: Some("MetaDataObject".to_string()),
                    object_hint: Some("Reports/Sales".to_string()),
                },
                SourceFile {
                    path: "Reports/Sales/Templates/Main/Ext/Template.xml".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::Template,
                    xml_root: Some("document".to_string()),
                    object_hint: Some("Reports/Sales".to_string()),
                },
                SourceFile {
                    path: "Catalogs/Products/Forms/ItemForm.xml".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::Form,
                    xml_root: Some("MetaDataObject".to_string()),
                    object_hint: Some("Catalogs/Products".to_string()),
                },
                SourceFile {
                    path: "Catalogs/Products/Forms/ItemForm/Ext/Form.xml".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::Form,
                    xml_root: Some("Form".to_string()),
                    object_hint: Some("Catalogs/Products".to_string()),
                },
                SourceFile {
                    path: "Configuration.xml".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::ConfigurationRoot,
                    xml_root: Some("Configuration".to_string()),
                    object_hint: Some("Configuration".to_string()),
                },
            ],
        };

        let metadata = manifest
            .files
            .iter()
            .filter(|file| is_root_metadata_xml(&file.path))
            .map(|file| file.path.as_str())
            .collect::<Vec<_>>();
        let modules = manifest
            .files
            .iter()
            .filter(|file| is_root_common_module_xml(&file.path))
            .map(|file| file.path.as_str())
            .collect::<Vec<_>>();

        assert_eq!(metadata, vec!["Bots/Notify.xml"]);
        assert!(!is_root_metadata_xml("Ext/CommandInterface.xml"));
        assert!(is_stage_metadata_xml("Reports/Sales/Templates/Main.xml"));
        assert!(!is_stage_metadata_xml(
            "Reports/Sales/Templates/Main/Ext/Template.xml"
        ));
        assert!(is_stage_metadata_xml(
            "Catalogs/Products/Forms/ItemForm.xml"
        ));
        assert!(!is_stage_metadata_xml(
            "Catalogs/Products/Forms/ItemForm/Ext/Form.xml"
        ));
        assert!(is_stage_metadata_xml("Configuration.xml"));
        assert!(is_stage_metadata_xml(
            "CalculationRegisters/Payroll/Recalculations/Result.xml"
        ));
        assert!(!is_stage_metadata_xml(
            "CalculationRegisters/Payroll/Recalculations/Result/Ext/Help.xml"
        ));
        assert!(!is_stage_metadata_xml(
            "AccountingRegisters/Payroll/Recalculations/Result.xml"
        ));
        assert_eq!(modules, vec!["CommonModules/Foo.xml"]);
    }

    #[test]
    fn selects_source_tree_stage_candidates() {
        let manifest = SourceManifest {
            root: PathBuf::from(r"C:\sources"),
            generated_at_unix: 0,
            files: vec![
                SourceFile {
                    path: "Bots/Notify.xml".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::MetadataXml,
                    xml_root: Some("Bot".to_string()),
                    object_hint: Some("Bots/Notify".to_string()),
                },
                SourceFile {
                    path: "Bots/Notify/Ext/Module.bsl".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::Module,
                    xml_root: None,
                    object_hint: Some("Bots/Notify".to_string()),
                },
                SourceFile {
                    path: "CommonModules/Foo.xml".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::MetadataXml,
                    xml_root: Some("CommonModule".to_string()),
                    object_hint: Some("CommonModules/Foo".to_string()),
                },
                SourceFile {
                    path: "CommonModules/Foo/Ext/Module.bsl".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::Module,
                    xml_root: None,
                    object_hint: Some("CommonModules/Foo".to_string()),
                },
                SourceFile {
                    path: "CommonModules/Foo/Ext/Module.xml".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::MetadataXml,
                    xml_root: Some("CommonModule".to_string()),
                    object_hint: Some("CommonModules/Foo".to_string()),
                },
                SourceFile {
                    path: "Styles/Theme.xml".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::MetadataXml,
                    xml_root: Some("Style".to_string()),
                    object_hint: Some("Styles/Theme".to_string()),
                },
                SourceFile {
                    path: "DataProcessors/Import/Templates/Schema.xml".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::Template,
                    xml_root: Some("MetaDataObject".to_string()),
                    object_hint: Some("DataProcessors/Import".to_string()),
                },
                SourceFile {
                    path: "DataProcessors/Import/Templates/Schema/Ext/Template.xml".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::Template,
                    xml_root: Some("document".to_string()),
                    object_hint: Some("DataProcessors/Import".to_string()),
                },
                SourceFile {
                    path: "Catalogs/Products/Forms/ItemForm.xml".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::Form,
                    xml_root: Some("MetaDataObject".to_string()),
                    object_hint: Some("Catalogs/Products".to_string()),
                },
                SourceFile {
                    path: "Catalogs/Products/Forms/ItemForm/Ext/Form.xml".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::Form,
                    xml_root: Some("Form".to_string()),
                    object_hint: Some("Catalogs/Products".to_string()),
                },
                SourceFile {
                    path: "Configuration.xml".to_string(),
                    size_bytes: 1,
                    sha256: "aa".to_string(),
                    kind: SourceKind::ConfigurationRoot,
                    xml_root: Some("Configuration".to_string()),
                    object_hint: Some("Configuration".to_string()),
                },
            ],
        };

        let metadata_xmls = source_metadata_xmls(&manifest, std::path::Path::new(r"C:\sources"));
        let common_module_xmls =
            source_common_module_xmls(&manifest, std::path::Path::new(r"C:\sources"));

        assert_eq!(
            metadata_xmls
                .iter()
                .map(|path| path.to_string_lossy().replace('\\', "/"))
                .collect::<Vec<_>>(),
            vec![
                "C:/sources/Bots/Notify.xml",
                "C:/sources/Styles/Theme.xml",
                "C:/sources/DataProcessors/Import/Templates/Schema.xml",
                "C:/sources/Catalogs/Products/Forms/ItemForm.xml",
                "C:/sources/Configuration.xml"
            ]
        );
        assert_eq!(
            common_module_xmls
                .iter()
                .map(|path| path.to_string_lossy().replace('\\', "/"))
                .collect::<Vec<_>>(),
            vec!["C:/sources/CommonModules/Foo.xml"]
        );
    }

    #[test]
    fn compare_detects_same_shapes() {
        let table = TableShape {
            table_name: "Config".to_string(),
            row_count: 1,
            row_checksum: Some(42),
            columns: vec![ColumnShape {
                name: "FileName".to_string(),
                type_name: "nvarchar".to_string(),
                max_length: 256,
                precision: 0,
                scale: 0,
                is_nullable: false,
            }],
        };

        let report = compare_shapes("left", "right", &[table.clone()], &[table]);
        assert!(report.same);
        assert_eq!(report.summary.left_tables, 1);
        assert_eq!(report.summary.right_tables, 1);
    }

    #[test]
    fn compare_detects_checksum_differences() {
        let left = TableShape {
            table_name: "Config".to_string(),
            row_count: 1,
            row_checksum: Some(1),
            columns: vec![],
        };
        let right = TableShape {
            table_name: "Config".to_string(),
            row_count: 1,
            row_checksum: Some(2),
            columns: vec![],
        };

        let report = compare_shapes("left", "right", &[left], &[right]);
        assert!(!report.same);
        assert_eq!(report.summary.checksum_differences, 1);
        assert!(
            report
                .differences
                .iter()
                .any(|difference| difference.kind == "checksum")
        );
    }

    #[test]
    fn compare_storage_table_manifests_checks_row_counts_and_checksums() {
        let expected = StorageTableManifest {
            table_name: "ConfigSave".to_string(),
            file_name: "ConfigSave.bcp".to_string(),
            row_count: 2,
            binary_bytes: 128,
            row_checksum: Some(42),
        };
        let actual = StorageTableManifest {
            table_name: "ConfigSave".to_string(),
            file_name: "ConfigSave.bcp".to_string(),
            row_count: 2,
            binary_bytes: 128,
            row_checksum: Some(42),
        };

        compare_storage_table_manifests(&expected, &actual).unwrap();
    }

    #[test]
    fn compare_storage_table_manifests_rejects_checksum_differences() {
        let expected = StorageTableManifest {
            table_name: "ConfigSave".to_string(),
            file_name: "ConfigSave.bcp".to_string(),
            row_count: 2,
            binary_bytes: 128,
            row_checksum: Some(42),
        };
        let actual = StorageTableManifest {
            table_name: "ConfigSave".to_string(),
            file_name: "ConfigSave.bcp".to_string(),
            row_count: 2,
            binary_bytes: 128,
            row_checksum: Some(41),
        };

        let error = compare_storage_table_manifests(&expected, &actual).unwrap_err();
        assert!(error.to_string().contains("row checksum mismatch"));
    }

    #[test]
    fn validate_storage_manifest_accepts_checksum_backed_bundles() {
        let manifest = StorageBundleManifest {
            source_database: Some("Demo".to_string()),
            format: "mssql-native-bcp-v1".to_string(),
            tables: vec![
                StorageTableManifest {
                    table_name: "ConfigSave".to_string(),
                    file_name: "ConfigSave.bcp".to_string(),
                    row_count: 2,
                    binary_bytes: 128,
                    row_checksum: Some(42),
                },
                StorageTableManifest {
                    table_name: "Params".to_string(),
                    file_name: "Params.bcp".to_string(),
                    row_count: 1,
                    binary_bytes: 64,
                    row_checksum: Some(7),
                },
            ],
        };

        validate_storage_manifest(&manifest).unwrap();
    }

    #[test]
    fn validate_storage_manifest_rejects_missing_required_tables() {
        let manifest = StorageBundleManifest {
            source_database: None,
            format: "mssql-native-bcp-v1".to_string(),
            tables: vec![StorageTableManifest {
                table_name: "ConfigSave".to_string(),
                file_name: "ConfigSave.bcp".to_string(),
                row_count: 2,
                binary_bytes: 128,
                row_checksum: Some(42),
            }],
        };

        let error = validate_storage_manifest(&manifest).unwrap_err();
        assert!(error.to_string().contains("missing required table Params"));
    }

    #[test]
    fn validate_delta_manifest_accepts_row_digests_and_checksum() {
        let manifest = DeltaBundleManifest {
            source_database: Some("Demo".to_string()),
            format: "mssql-configsave-delta-v1".to_string(),
            table: StorageTableManifest {
                table_name: "ConfigSave".to_string(),
                file_name: "ConfigSave.bcp".to_string(),
                row_count: 2,
                binary_bytes: 128,
                row_checksum: Some(42),
            },
            rows: vec![
                ConfigSaveRowDigest {
                    file_name: "root".to_string(),
                    part_no: 0,
                    data_size: 64,
                    binary_bytes: 64,
                    sha256: "aa".repeat(32),
                },
                ConfigSaveRowDigest {
                    file_name: "version".to_string(),
                    part_no: 0,
                    data_size: 64,
                    binary_bytes: 64,
                    sha256: "bb".repeat(32),
                },
            ],
        };

        validate_delta_manifest(&manifest).unwrap();
    }

    #[test]
    fn validate_delta_manifest_rejects_row_count_mismatches() {
        let manifest = DeltaBundleManifest {
            source_database: None,
            format: "mssql-configsave-delta-v1".to_string(),
            table: StorageTableManifest {
                table_name: "ConfigSave".to_string(),
                file_name: "ConfigSave.bcp".to_string(),
                row_count: 3,
                binary_bytes: 128,
                row_checksum: Some(42),
            },
            rows: vec![ConfigSaveRowDigest {
                file_name: "root".to_string(),
                part_no: 0,
                data_size: 64,
                binary_bytes: 64,
                sha256: "aa".repeat(32),
            }],
        };

        let error = validate_delta_manifest(&manifest).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("delta manifest row_count 3 does not match digest rows 1")
        );
    }

    #[test]
    fn recovery_artifacts_are_written_once_and_whole() {
        let root = std::env::temp_dir().join(format!("ibcmd-rs-artifact-{}", uuid::Uuid::new_v4()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let path = root.join("nested").join("recovery.json");
        super::write_new_or_identical(&path, b"{\"rows\":1}").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"{\"rows\":1}");
        super::write_new_or_identical(&path, b"{\"rows\":1}").unwrap();
        let error = super::write_new_or_identical(&path, b"{\"rows\":2}").unwrap_err();
        assert!(
            error
                .chain()
                .any(|cause| cause.to_string().contains("refusing to overwrite"))
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"{\"rows\":1}");
        let left = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect::<Vec<_>>();
        assert_eq!(left, [std::ffi::OsString::from("recovery.json")]);
    }

    #[test]
    fn concurrent_recovery_writers_preserve_the_winners_bytes() {
        for _ in 0..4 {
            let root = std::env::temp_dir()
                .join(format!("ibcmd-rs-artifact-race-{}", uuid::Uuid::new_v4()));
            let _scratch = crate::test_scratch::TestScratch::adopt(&root);
            std::fs::create_dir_all(&root).unwrap();
            let path = root.join("recovery.json");
            let barrier = std::sync::Arc::new(std::sync::Barrier::new(8));
            let handles = (0..8_u8)
                .map(|writer| {
                    let path = path.clone();
                    let barrier = barrier.clone();
                    std::thread::spawn(move || {
                        let bytes = vec![writer; 512 * 1024];
                        barrier.wait();
                        (writer, super::write_new_or_identical(&path, &bytes).is_ok())
                    })
                })
                .collect::<Vec<_>>();
            let winners = handles
                .into_iter()
                .map(|handle| handle.join().unwrap())
                .filter(|(_, succeeded)| *succeeded)
                .map(|(writer, _)| writer)
                .collect::<Vec<_>>();
            assert_eq!(
                winners.len(),
                1,
                "only one distinct artifact may be published"
            );
            assert!(
                std::fs::read(&path).unwrap() == vec![winners[0]; 512 * 1024],
                "the published bytes must belong to the successful writer"
            );
            assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
        }
    }

    /// A path written the Windows way (`Catalogs\Products.xml`), in the
    /// separators of the platform the test runs on: the inference functions
    /// join components, so the expectation has to be components too.
    fn native_path(windows_spelling: &str) -> std::path::PathBuf {
        windows_spelling
            .replace('\\', std::path::MAIN_SEPARATOR_STR)
            .into()
    }

    #[test]
    fn infers_common_module_text_path_from_xml_path() {
        assert_eq!(
            infer_common_module_text_path(
                native_path(r"CommonModules\РаботаСБанкамиВызовСервера.xml").as_path()
            ),
            native_path(r"CommonModules\РаботаСБанкамиВызовСервера\Ext\Module.bsl")
        );
    }

    #[test]
    fn infers_raw_deflated_metadata_body_paths() {
        assert_eq!(
            super::infer_common_picture_body_path(
                native_path(r"CommonPictures\Address.xml").as_path()
            ),
            native_path(r"CommonPictures\Address\Ext\Picture.xml")
        );
        assert_eq!(
            super::infer_object_help_body_path(
                native_path(r"Catalogs\Products.xml").as_path(),
                "Catalog"
            ),
            native_path(r"Catalogs\Products\Ext\Help.xml")
        );
        assert_eq!(
            super::infer_xdto_package_body_path(
                native_path(r"XDTOPackages\Exchange.xml").as_path()
            ),
            native_path(r"XDTOPackages\Exchange\Ext\Package.bin")
        );
        assert_eq!(
            super::infer_ws_reference_definition_path(
                native_path(r"WSReferences\UpdateFiles.xml").as_path()
            ),
            native_path(r"WSReferences\UpdateFiles\Ext\WSDefinition.xml")
        );
    }

    #[test]
    fn infers_help_body_ids_for_objects_and_forms() {
        let object = SimpleMetadataXmlProperties {
            kind: "Catalog".to_string(),
            uuid: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string(),
            name: "Products".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        };
        let form = SimpleMetadataXmlProperties {
            kind: "Form".to_string(),
            uuid: "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb".to_string(),
            name: "ItemForm".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        };
        let common_form = SimpleMetadataXmlProperties {
            kind: "CommonForm".to_string(),
            uuid: "cccccccc-cccc-4ccc-cccc-cccccccccccc".to_string(),
            name: "SharedForm".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        };

        assert_eq!(
            super::infer_help_body_id(&object),
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.1"
        );
        for (kind, suffix) in [
            ("InformationRegister", "0"),
            ("Subsystem", "0"),
            ("CommonCommand", "1"),
            ("BusinessProcess", "5"),
            ("ChartOfAccounts", "5"),
        ] {
            assert_eq!(
                super::infer_help_body_id_for_kind(kind, "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa"),
                format!("aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.{suffix}"),
                "{kind}"
            );
        }
        assert_eq!(
            super::infer_help_body_id(&form),
            "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb.1"
        );
        assert_eq!(
            super::infer_help_body_id(&common_form),
            "cccccccc-cccc-4ccc-cccc-cccccccccccc.1"
        );
    }

    #[test]
    fn resolves_legacy_object_help_body_id_when_preferred_is_absent() {
        let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
        let module = pack_raw_deflated_blob_from_bytes(b"{4,{59,0},\"module\",{0}}").unwrap();
        let legacy_help =
            pack_help_blob_from_parts(&[("ru".to_string(), b"old".to_vec())], &[]).unwrap();
        let current_help =
            pack_help_blob_from_parts(&[("ru".to_string(), b"new".to_vec())], &[]).unwrap();
        let mut rows = vec![
            BinaryBlobRow {
                file_name: format!("{uuid}.0"),
                data_size: module.blob.len() as i64,
                binary_hex: encode_hex(&module.blob),
            },
            BinaryBlobRow {
                file_name: format!("{uuid}.5"),
                data_size: legacy_help.blob.len() as i64,
                binary_hex: encode_hex(&legacy_help.blob),
            },
        ];

        assert_eq!(
            super::resolve_help_body_id_from_config_rows("Catalog", uuid, &rows).as_deref(),
            Some("aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.5")
        );

        rows.push(BinaryBlobRow {
            file_name: format!("{uuid}.1"),
            data_size: current_help.blob.len() as i64,
            binary_hex: encode_hex(&current_help.blob),
        });
        assert_eq!(
            super::resolve_help_body_id_from_config_rows("Catalog", uuid, &rows).as_deref(),
            Some("aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.1")
        );
    }

    #[test]
    fn maps_object_module_body_suffixes_for_load() {
        assert_eq!(
            super::object_module_body_suffixes("Catalog"),
            &[("0", "ObjectModule.bsl"), ("3", "ManagerModule.bsl")]
        );
        assert_eq!(
            super::object_module_body_suffixes("InformationRegister"),
            &[("1", "RecordSetModule.bsl"), ("2", "ManagerModule.bsl")]
        );
        assert_eq!(
            super::object_module_body_suffixes("AccountingRegister"),
            &[("6", "RecordSetModule.bsl"), ("7", "ManagerModule.bsl")]
        );
        assert_eq!(
            super::object_module_body_suffixes("Constant"),
            &[("0", "ValueManagerModule.bsl"), ("1", "ManagerModule.bsl")]
        );
        assert_eq!(
            super::object_module_body_suffixes("CommonCommand"),
            &[("2", "CommandModule.bsl")]
        );
        assert_eq!(
            super::object_module_body_suffixes("FilterCriterion"),
            &[("0", "ManagerModule.bsl")]
        );
        assert_eq!(
            super::object_module_body_suffixes("IntegrationService"),
            &[("0", "Module.bsl")]
        );
        assert_eq!(
            super::object_module_body_suffixes("HTTPService"),
            &[("0", "Module.bsl")]
        );
        assert_eq!(
            super::object_module_body_suffixes("WebService"),
            &[("0", "Module.bsl")]
        );
        assert_eq!(
            super::object_module_body_suffixes("Configuration"),
            &[
                ("0", "OrdinaryApplicationModule.bsl"),
                ("5", "ExternalConnectionModule.bsl"),
                ("6", "ManagedApplicationModule.bsl"),
                ("7", "SessionModule.bsl")
            ]
        );
        assert!(super::object_module_body_suffixes("Role").is_empty());
    }

    #[test]
    fn maps_additional_indexes_body_suffixes_for_load() {
        // The three suffixes the repository has native evidence for:
        // `docs/evidence/issue-625-catalog-additional-indexes-20261108.md`
        // and `docs/sfc-coverage-assessment.md` name Catalog `.1d`,
        // Document `.3` and AccumulationRegister `.4`, and
        // `tests/fixtures/coverage/*/corpus-catalog-additional-index/` records
        // the re-exported Catalog body. The other families of the closed map,
        // InformationRegister included, have no committed native evidence and
        // are deliberately not asserted here.
        assert_eq!(super::additional_indexes_body_suffix("Document"), Some("3"));
        assert_eq!(
            super::additional_indexes_body_suffix("AccumulationRegister"),
            Some("4")
        );
        assert_eq!(super::additional_indexes_body_suffix("Catalog"), Some("1d"));
        assert_eq!(super::additional_indexes_body_suffix("CommonModule"), None);
        assert_eq!(
            super::infer_additional_indexes_body_path(
                native_path(r"Documents\Order.xml").as_path()
            ),
            native_path(r"Documents\Order\Ext\AdditionalIndexes.xml")
        );
    }

    #[test]
    fn infers_object_module_body_paths() {
        assert_eq!(
            super::infer_object_module_body_path(
                native_path(r"Catalogs\Products.xml").as_path(),
                "Catalog",
                "0"
            ),
            native_path(r"Catalogs\Products\Ext\ObjectModule.bsl")
        );
        assert_eq!(
            super::infer_object_module_body_path(
                native_path(r"InformationRegisters\Prices.xml").as_path(),
                "InformationRegister",
                "1"
            ),
            native_path(r"InformationRegisters\Prices\Ext\RecordSetModule.bsl")
        );
        assert_eq!(
            super::infer_object_module_body_path(
                native_path(r"Configuration.xml").as_path(),
                "Configuration",
                "6"
            ),
            native_path(r"Ext\ManagedApplicationModule.bsl")
        );
    }

    #[test]
    fn infers_configuration_ext_body_paths() {
        assert_eq!(
            super::infer_configuration_ext_body_path(
                native_path(r"Configuration.xml").as_path(),
                "Splash.xml"
            ),
            native_path(r"Ext\Splash.xml")
        );
        assert_eq!(
            super::infer_configuration_ext_body_path(
                native_path(r"Configuration.xml").as_path(),
                "ParentConfigurations.bin"
            ),
            native_path(r"Ext\ParentConfigurations.bin")
        );
        assert_eq!(
            super::infer_configuration_ext_body_path(
                native_path(r"Configuration.xml").as_path(),
                "MobileClientSignature.bin"
            ),
            native_path(r"Ext\MobileClientSignature.bin")
        );
        assert_eq!(
            super::infer_configuration_ext_body_path(
                native_path(r"Configuration.xml").as_path(),
                "CommandInterface.xml"
            ),
            native_path(r"Ext\CommandInterface.xml")
        );
        assert_eq!(
            super::infer_configuration_ext_body_path(
                native_path(r"Configuration.xml").as_path(),
                "HomePageWorkArea.xml"
            ),
            native_path(r"Ext\HomePageWorkArea.xml")
        );
        assert_eq!(
            super::infer_configuration_ext_body_path(
                native_path(r"Configuration.xml").as_path(),
                "ClientApplicationInterface.xml"
            ),
            native_path(r"Ext\ClientApplicationInterface.xml")
        );
        assert_eq!(
            super::infer_configuration_ext_body_path(
                native_path(r"Configuration.xml").as_path(),
                "StandaloneConfigurationContent.bin"
            ),
            native_path(r"Ext\StandaloneConfigurationContent.bin")
        );
    }

    #[test]
    fn infers_form_body_paths() {
        assert_eq!(
            super::infer_form_body_path(
                native_path(r"Catalogs\Products\Forms\ItemForm.xml").as_path()
            ),
            native_path(r"Catalogs\Products\Forms\ItemForm\Ext\Form.xml")
        );
        assert_eq!(
            super::infer_form_module_body_path(
                native_path(r"CommonForms\SharedForm.xml").as_path()
            ),
            native_path(r"CommonForms\SharedForm\Ext\Form\Module.bsl")
        );
    }

    #[test]
    fn infers_role_rights_body_path() {
        assert_eq!(
            super::infer_role_rights_body_path(native_path(r"Roles\Editor.xml").as_path()),
            native_path(r"Roles\Editor\Ext\Rights.xml")
        );
    }

    #[test]
    fn compares_expected_source_config_digests() {
        let root = PathBuf::from("C:/src");
        let expected_a = pack_raw_deflated_blob_from_bytes(b"a").unwrap().blob;
        let expected_b = pack_raw_deflated_blob_from_bytes(b"b").unwrap().blob;
        let expected_c = pack_raw_deflated_blob_from_bytes(b"c").unwrap().blob;
        let expected = vec![
            super::ExpectedSourceConfigDigest {
                file_name: "a.0".to_string(),
                kind: "metadata:Catalog".to_string(),
                path: root.join("Catalogs/A.xml"),
                sha256: hex_sha256(&expected_a),
                blob: expected_a.clone(),
            },
            super::ExpectedSourceConfigDigest {
                file_name: "b.0".to_string(),
                kind: "metadata_body".to_string(),
                path: root.join("Catalogs/B/Ext/Form.xml"),
                sha256: hex_sha256(&expected_b),
                blob: expected_b,
            },
            super::ExpectedSourceConfigDigest {
                file_name: "c.0".to_string(),
                kind: "common_module_body".to_string(),
                path: root.join("CommonModules/C/Ext/Module.bsl"),
                sha256: hex_sha256(&expected_c),
                blob: expected_c,
            },
        ];
        let actual_a = expected_a;
        let actual_b = pack_raw_deflated_blob_from_bytes(b"other").unwrap().blob;
        let actual = vec![
            BinaryBlobRow {
                file_name: "a.0".to_string(),
                data_size: actual_a.len() as i64,
                binary_hex: encode_hex(&actual_a),
            },
            BinaryBlobRow {
                file_name: "b.0".to_string(),
                data_size: actual_b.len() as i64,
                binary_hex: encode_hex(&actual_b),
            },
            BinaryBlobRow {
                file_name: "extra.0".to_string(),
                data_size: 1,
                binary_hex: "EE".to_string(),
            },
        ];

        let report = super::compare_expected_source_config_digests(&expected, &actual, &root);

        assert_eq!(report.expected_rows, 3);
        assert_eq!(report.matched_rows, 1);
        assert_eq!(report.missing_rows, 1);
        assert_eq!(report.different_rows, 1);
        assert_eq!(report.plain_matched_rows, 1);
        assert_eq!(report.plain_different_rows, 1);
        assert_eq!(report.extra_config_rows, 1);
        assert_eq!(
            report
                .differences
                .iter()
                .map(|difference| difference.category.as_str())
                .collect::<Vec<_>>(),
            vec!["different", "missing"]
        );
        assert_eq!(report.differences[0].path, "Catalogs/B/Ext/Form.xml");
        assert_eq!(report.differences[1].path, "CommonModules/C/Ext/Module.bsl");
    }

    #[test]
    fn reports_source_stage_batch_accounting() {
        let metadata_objects = vec![
            PreparedMetadataObjectStage {
                object_id: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string(),
                kind: "Catalog".to_string(),
                xml: PathBuf::from("Catalogs/A.xml"),
                properties: test_simple_metadata_properties(
                    "Catalog",
                    "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
                    "A",
                ),
                metadata_plain_bytes: 1,
                metadata_blob: vec![1],
                metadata_blob_sha256: "aa".to_string(),
                body_rows: vec![
                    PreparedMetadataBodyStage {
                        body_id: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.0".to_string(),
                        path: PathBuf::from("Catalogs/A/Ext/Predefined.xml"),
                        blob: vec![2],
                        blob_sha256: "bb".to_string(),
                    },
                    PreparedMetadataBodyStage {
                        body_id: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.1".to_string(),
                        path: PathBuf::from("Catalogs/A/Ext/Help.xml"),
                        blob: vec![3],
                        blob_sha256: "cc".to_string(),
                    },
                ],
            },
            PreparedMetadataObjectStage {
                object_id: "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb".to_string(),
                kind: "Enum".to_string(),
                xml: PathBuf::from("Enums/B.xml"),
                properties: test_simple_metadata_properties(
                    "Enum",
                    "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb",
                    "B",
                ),
                metadata_plain_bytes: 1,
                metadata_blob: vec![4],
                metadata_blob_sha256: "dd".to_string(),
                body_rows: Vec::new(),
            },
        ];
        let common_modules = vec![PreparedCommonModuleObjectStage {
            module_id: "cccccccc-cccc-4ccc-cccc-cccccccccccc".to_string(),
            module_body_id: "cccccccc-cccc-4ccc-cccc-cccccccccccc.0".to_string(),
            has_module_body: true,
            xml: PathBuf::from("CommonModules/C.xml"),
            text: PathBuf::from("CommonModules/C/Ext/Module.bsl"),
            properties: test_common_module_properties("cccccccc-cccc-4ccc-cccc-cccccccccccc", "C"),
            metadata_plain_bytes: 1,
            metadata_blob: vec![5],
            metadata_blob_sha256: "ee".to_string(),
            text_bytes: 1,
            module_blob: vec![6],
            module_blob_sha256: "ff".to_string(),
        }];

        let batches = build_source_stage_batches(metadata_objects, common_modules, 2);
        let reports = source_stage_batch_reports(&batches);

        assert_eq!(reports.len(), 2);
        assert_eq!(reports[0].metadata_objects, 1);
        assert_eq!(reports[0].common_modules, 1);
        assert_eq!(reports[0].staged_rows, 5);
        assert_eq!(reports[0].running_staged_rows, 5);
        assert!(reports[0].include_stable_rows);
        assert!(!reports[0].include_versions_row);
        assert_eq!(reports[0].expected_total_rows, 7);
        assert_eq!(reports[1].metadata_objects, 1);
        assert_eq!(reports[1].common_modules, 0);
        assert_eq!(reports[1].staged_rows, 1);
        assert_eq!(reports[1].running_staged_rows, 6);
        assert!(!reports[1].include_stable_rows);
        assert!(reports[1].include_versions_row);
        assert_eq!(reports[1].expected_total_rows, 9);
    }

    #[test]
    fn reports_source_stage_batch_accounting_across_three_batches() {
        let metadata_objects = vec![
            test_metadata_stage_object(
                "Catalog",
                "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
                "A",
                "Catalogs/A.xml",
                &["Catalogs/A/Ext/Predefined.xml", "Catalogs/A/Ext/Help.xml"],
            ),
            test_metadata_stage_object(
                "Catalog",
                "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb",
                "B",
                "Catalogs/B.xml",
                &["Catalogs/B/Ext/Help.xml"],
            ),
            test_metadata_stage_object(
                "Enum",
                "cccccccc-cccc-4ccc-cccc-cccccccccccc",
                "C",
                "Catalogs/C.xml",
                &[],
            ),
        ];
        let common_modules = vec![
            test_common_module_stage_object(
                "dddddddd-dddd-4ddd-dddd-dddddddddddd",
                "D",
                "CommonModules/D.xml",
                "CommonModules/D/Ext/Module.bsl",
            ),
            test_common_module_stage_object(
                "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee",
                "E",
                "CommonModules/E.xml",
                "CommonModules/E/Ext/Module.bsl",
            ),
        ];

        let batches = build_source_stage_batches(metadata_objects, common_modules, 2);
        let reports = source_stage_batch_reports(&batches);

        assert_eq!(reports.len(), 3);

        assert_eq!(reports[0].staged_rows, 5);
        assert_eq!(reports[0].running_staged_rows, 5);
        assert!(reports[0].include_stable_rows);
        assert!(!reports[0].include_versions_row);
        assert_eq!(reports[0].expected_total_rows, 7);

        assert_eq!(reports[1].staged_rows, 3);
        assert_eq!(reports[1].running_staged_rows, 8);
        assert!(!reports[1].include_stable_rows);
        assert!(!reports[1].include_versions_row);
        assert_eq!(reports[1].expected_total_rows, 10);

        assert_eq!(reports[2].staged_rows, 2);
        assert_eq!(reports[2].running_staged_rows, 10);
        assert!(!reports[2].include_stable_rows);
        assert!(reports[2].include_versions_row);
        assert_eq!(reports[2].expected_total_rows, 13);
    }

    fn five_stage_objects_of_7_5_3_5_5_bytes() -> (
        Vec<PreparedMetadataObjectStage>,
        Vec<PreparedCommonModuleObjectStage>,
    ) {
        // Row bytes: metadata blob 3 + 2 per body row; module 2 + 3.
        let metadata_objects = vec![
            test_metadata_stage_object(
                "Catalog",
                "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
                "A",
                "Catalogs/A.xml",
                &["Catalogs/A/Ext/Predefined.xml", "Catalogs/A/Ext/Help.xml"],
            ),
            test_metadata_stage_object(
                "Catalog",
                "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb",
                "B",
                "Catalogs/B.xml",
                &["Catalogs/B/Ext/Help.xml"],
            ),
            test_metadata_stage_object(
                "Enum",
                "cccccccc-cccc-4ccc-cccc-cccccccccccc",
                "C",
                "Catalogs/C.xml",
                &[],
            ),
        ];
        let common_modules = vec![
            test_common_module_stage_object(
                "dddddddd-dddd-4ddd-dddd-dddddddddddd",
                "D",
                "CommonModules/D.xml",
                "CommonModules/D/Ext/Module.bsl",
            ),
            test_common_module_stage_object(
                "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee",
                "E",
                "CommonModules/E.xml",
                "CommonModules/E/Ext/Module.bsl",
            ),
        ];
        (metadata_objects, common_modules)
    }

    #[test]
    fn closes_a_source_stage_batch_before_its_rows_pass_the_byte_cap() {
        let (metadata_objects, common_modules) = five_stage_objects_of_7_5_3_5_5_bytes();
        let batches = build_source_stage_batches_within(metadata_objects, common_modules, 500, 10);
        let reports = source_stage_batch_reports(&batches);

        // A (7) | B + C (5 + 3) | D + E (5 + 5): the object count never caps.
        let ids = batches
            .iter()
            .map(|batch| {
                batch
                    .metadata_objects
                    .iter()
                    .map(|object| object.properties.name.clone())
                    .chain(
                        batch
                            .common_modules
                            .iter()
                            .map(|module| module.properties.name.clone()),
                    )
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        assert_eq!(ids, vec![vec!["A"], vec!["B", "C"], vec!["D", "E"]]);
        assert_eq!(
            reports
                .iter()
                .map(|report| report.staged_rows)
                .collect::<Vec<_>>(),
            vec![3, 3, 4]
        );
        assert_eq!(
            reports
                .iter()
                .map(|report| report.expected_total_rows)
                .collect::<Vec<_>>(),
            vec![5, 8, 13]
        );
        assert!(reports[0].include_stable_rows);
        assert!(reports[2].include_versions_row);
    }

    #[test]
    fn gives_an_object_larger_than_the_byte_cap_a_batch_of_its_own() {
        let (metadata_objects, common_modules) = five_stage_objects_of_7_5_3_5_5_bytes();
        let batches = build_source_stage_batches_within(metadata_objects, common_modules, 500, 4);
        let reports = source_stage_batch_reports(&batches);

        assert_eq!(batches.len(), 5);
        assert!(
            batches
                .iter()
                .all(|batch| batch.metadata_objects.len() + batch.common_modules.len() == 1)
        );
        assert_eq!(reports.last().unwrap().running_staged_rows, 10);
        assert_eq!(reports.last().unwrap().expected_total_rows, 13);
    }

    #[test]
    fn default_source_stage_batches_keep_small_objects_together() {
        let (metadata_objects, common_modules) = five_stage_objects_of_7_5_3_5_5_bytes();
        let batches = build_source_stage_batches(metadata_objects, common_modules, 500);
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].row_count, 10);
    }

    #[test]
    fn sqlcmd_script_command_asks_for_the_largest_packet() {
        let sql = tools_sql(None);
        let command = sqlcmd_file_command(
            &sql,
            sql.tools().unwrap(),
            Path::new("F:/scripts/batch1.sql"),
        );
        let args = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        let packet = args
            .iter()
            .position(|arg| arg == "-a")
            .expect("-a is passed");
        assert_eq!(args[packet + 1], "32767");
    }

    #[test]
    fn builds_source_tree_stage_sql_with_correct_multi_batch_guards() {
        let metadata_objects = vec![
            test_metadata_stage_object(
                "Catalog",
                "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
                "A",
                "Catalogs/A.xml",
                &["Catalogs/A/Ext/Predefined.xml", "Catalogs/A/Ext/Help.xml"],
            ),
            test_metadata_stage_object(
                "Catalog",
                "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb",
                "B",
                "Catalogs/B.xml",
                &["Catalogs/B/Ext/Help.xml"],
            ),
            test_metadata_stage_object(
                "Enum",
                "cccccccc-cccc-4ccc-cccc-cccccccccccc",
                "C",
                "Catalogs/C.xml",
                &[],
            ),
        ];
        let common_modules = vec![
            test_common_module_stage_object(
                "dddddddd-dddd-4ddd-dddd-dddddddddddd",
                "D",
                "CommonModules/D.xml",
                "CommonModules/D/Ext/Module.bsl",
            ),
            test_common_module_stage_object(
                "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee",
                "E",
                "CommonModules/E.xml",
                "CommonModules/E/Ext/Module.bsl",
            ),
        ];

        let batches = build_source_stage_batches(metadata_objects, common_modules, 2);
        let reports = source_stage_batch_reports(&batches);
        let versions_blob = [0xDE, 0xAD, 0xBE, 0xEF];

        let first_sql = super::build_stage_source_objects_sql(
            "TestDb",
            &batches[0].metadata_objects,
            &batches[0].common_modules,
            &versions_blob,
            super::StableStageRows::Copy,
            reports[0].include_versions_row,
            reports[0].expected_total_rows,
        );
        let middle_sql = super::build_stage_source_objects_sql(
            "TestDb",
            &batches[1].metadata_objects,
            &batches[1].common_modules,
            &versions_blob,
            super::StableStageRows::Skip,
            reports[1].include_versions_row,
            reports[1].expected_total_rows,
        );
        let last_sql = super::build_stage_source_objects_sql(
            "TestDb",
            &batches[2].metadata_objects,
            &batches[2].common_modules,
            &versions_blob,
            super::StableStageRows::Skip,
            reports[2].include_versions_row,
            reports[2].expected_total_rows,
        );

        assert!(first_sql.contains("DELETE FROM ConfigSave;"));
        assert!(first_sql.contains("WHERE FileName IN (N'root', N'version')"));
        assert!(!first_sql.contains("N'versions'"));
        assert!(first_sql.contains("IF (SELECT COUNT_BIG(*) FROM ConfigSave) <> 7"));

        assert!(!middle_sql.contains("DELETE FROM ConfigSave;"));
        assert!(!middle_sql.contains("WHERE FileName IN (N'root', N'version')"));
        assert!(!middle_sql.contains("N'versions'"));
        assert!(middle_sql.contains("N'cccccccc-cccc-4ccc-cccc-cccccccccccc'"));
        assert!(middle_sql.contains("N'dddddddd-dddd-4ddd-dddd-dddddddddddd.0'"));
        assert!(middle_sql.contains("IF (SELECT COUNT_BIG(*) FROM ConfigSave) <> 10"));

        assert!(!last_sql.contains("DELETE FROM ConfigSave;"));
        assert!(!last_sql.contains("WHERE FileName IN (N'root', N'version')"));
        assert!(last_sql.contains("N'versions'"));
        assert!(last_sql.contains("0xDEADBEEF"));
        assert!(last_sql.contains("N'eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee.0'"));
        assert!(last_sql.contains("IF (SELECT COUNT_BIG(*) FROM ConfigSave) <> 13"));
    }

    #[test]
    fn filters_source_paths_by_prefix() {
        let root = native_path(r"C:\sources");
        let paths = vec![
            native_path(r"C:\sources\Catalogs\Products.xml"),
            native_path(r"C:\sources\Catalogs\Products\Forms\ItemForm.xml"),
            native_path(r"C:\sources\Catalogs\Services.xml"),
            native_path(r"C:\sources\CommonModules\Utils.xml"),
        ];

        let filtered = filter_source_paths_by_prefix(
            paths,
            &root,
            &[
                "Catalogs/Products".to_string(),
                r"CommonModules\Utils".to_string(),
            ],
        );

        assert_eq!(
            filtered
                .iter()
                .map(|path| path.to_string_lossy().replace('\\', "/"))
                .collect::<Vec<_>>(),
            vec![
                "C:/sources/Catalogs/Products.xml",
                "C:/sources/Catalogs/Products/Forms/ItemForm.xml",
                "C:/sources/CommonModules/Utils.xml"
            ]
        );
    }

    #[test]
    fn classifies_source_parity_prepare_failures() {
        let (category, config_file_name) =
            super::classify_source_parity_error("Config row not found: object-id.5");
        assert_eq!(category, "missing_config_row");
        assert_eq!(config_file_name.as_deref(), Some("object-id.5"));

        let (category, config_file_name) = super::classify_source_parity_error(
            "failed to pack Role rights Roles/Admin/Ext/Rights.xml",
        );
        assert_eq!(category, "pack_error");
        assert_eq!(config_file_name, None);

        let (category, _) =
            super::classify_source_parity_error("unsupported Help page name: ../bad");
        assert_eq!(category, "unsupported_source");

        assert_eq!(
            super::classify_version_patch_error("versions entry not found: root"),
            "unsupported_versions_shape"
        );
    }

    #[test]
    fn source_parity_prepare_failure_keeps_error_chain_in_message() {
        let error = anyhow::anyhow!("inner failure").context("outer context");
        let failure =
            super::source_parity_prepare_failure("metadata_object", "A.xml".into(), error);

        assert_eq!(failure.message, "outer context: inner failure");
        assert_eq!(failure.category, "other");
    }

    #[test]
    fn summarizes_source_parity_prepare_failures_by_category() {
        let failures = vec![
            super::MssqlSourceParityPrepareFailure {
                kind: "metadata_object".to_string(),
                path: "Catalogs/A.xml".to_string(),
                category: "missing_config_row".to_string(),
                config_file_name: Some("a.0".to_string()),
                message: "Config row not found: a.0".to_string(),
            },
            super::MssqlSourceParityPrepareFailure {
                kind: "metadata_object".to_string(),
                path: "Catalogs/B.xml".to_string(),
                category: "missing_config_row".to_string(),
                config_file_name: Some("b.0".to_string()),
                message: "Config row not found: b.0".to_string(),
            },
            super::MssqlSourceParityPrepareFailure {
                kind: "common_module".to_string(),
                path: "CommonModules/C.xml".to_string(),
                category: "pack_error".to_string(),
                config_file_name: None,
                message: "failed to pack module".to_string(),
            },
        ];

        assert_eq!(
            super::source_parity_failure_summary(&failures),
            vec![
                super::MssqlSourceParityFailureSummary {
                    category: "missing_config_row".to_string(),
                    count: 2,
                },
                super::MssqlSourceParityFailureSummary {
                    category: "pack_error".to_string(),
                    count: 1,
                },
            ]
        );
    }

    #[test]
    fn reports_bootstrap_readiness_for_selected_source_rows() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-bootstrap-readiness-test-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let catalog_xml = root.join("Catalogs").join("Products.xml");
        let catalog_ext = root.join("Catalogs").join("Products").join("Ext");
        let module_xml = root.join("CommonModules").join("Utils.xml");
        let module_ext = root.join("CommonModules").join("Utils").join("Ext");
        fs::create_dir_all(&catalog_ext).unwrap();
        fs::create_dir_all(&module_ext).unwrap();
        fs::write(
            &catalog_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <Catalog uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
    <Properties><Name>Products</Name></Properties>
  </Catalog>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(catalog_ext.join("Predefined.xml"), b"<PredefinedData/>").unwrap();
        fs::write(
            catalog_ext.join("ObjectModule.bsl"),
            b"Procedure A()\nEndProcedure",
        )
        .unwrap();
        fs::write(catalog_ext.join("Help.xml"), b"<Help/>").unwrap();
        fs::write(
            &module_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <CommonModule uuid="bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb">
    <Properties>
      <Name>Utils</Name>
      <Global>false</Global>
      <ClientManagedApplication>false</ClientManagedApplication>
      <Server>true</Server>
      <ExternalConnection>false</ExternalConnection>
      <ClientOrdinaryApplication>false</ClientOrdinaryApplication>
      <ServerCall>false</ServerCall>
      <Privileged>false</Privileged>
      <ReturnValuesReuse>DontUse</ReturnValuesReuse>
    </Properties>
  </CommonModule>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            module_ext.join("Module.bsl"),
            b"Procedure B()\nEndProcedure",
        )
        .unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&catalog_xml),
            std::slice::from_ref(&module_xml),
        )
        .unwrap();

        assert_eq!(report.selected_objects, 2);
        assert_eq!(report.config_rows, 7);
        assert_eq!(report.rows_requiring_base_blob, 4);
        assert_eq!(report.rows_generatable_without_base_blob, 3);
        assert_eq!(report.current_staging_rows_fetching_base_blob, 4);
        assert_eq!(report.objects_requiring_base_blob, 2);
        assert_eq!(report.objects_fully_generatable_without_base_blob, 0);

        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "metadata_xml")
            .unwrap();
        assert_eq!(row.generation, "requires_base_blob");
        assert!(row.current_staging_fetches_base_blob);
        assert!(
            row.reason
                .contains("metadata XML requires active base blob")
        );
        assert!(
            row.reason.contains(
                "incremental staging compiles or patches against the active metadata blob"
            )
        );
        assert!(row.reason.contains("full Catalog metadata compiler"));

        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "common_module_metadata")
            .unwrap();
        assert_eq!(row.generation, "requires_base_blob");
        assert!(row.current_staging_fetches_base_blob);
        assert!(
            row.reason
                .contains("CommonModule metadata XML requires active base blob")
        );
        assert!(
            row.reason
                .contains("compiles CommonModule metadata through ibcmd-metadata-model")
        );

        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "predefined_data_body")
            .unwrap();
        assert_eq!(
            row.config_file_name,
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.1c"
        );
        assert_eq!(row.generation, "requires_base_blob");
        assert!(row.current_staging_fetches_base_blob);

        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "help_body")
            .unwrap();
        assert_eq!(
            row.config_file_name,
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.1"
        );
        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(row.source_path, "Catalogs/Products/Ext/Help.xml");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("without reading active Config rows"));

        let row = report
            .rows
            .iter()
            .find(|row| {
                row.row_kind == "common_module_body"
                    && row.config_file_name == "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb.0"
            })
            .unwrap();
        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(row.source_path, "CommonModules/Utils/Ext/Module.bsl");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("without reading the active Config row"));

        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "versions")
            .unwrap();
        assert_eq!(row.config_file_name, "versions");
        assert_eq!(row.generation, "requires_base_blob");
        assert!(row.current_staging_fetches_base_blob);
        assert!(
            row.reason
                .contains("versions row requires active base blob")
        );
        assert!(row.reason.contains("6 selected Config row(s)"));
        assert!(
            row.reason
                .contains("standard root/version/versions entries")
        );
        assert!(row.reason.contains("FileName-to-generation-UUID map"));
        assert!(row.reason.contains("unchanged row set"));
        assert!(row.reason.contains("database-specific GUIDs"));
    }

    #[test]
    fn reports_metadata_xml_with_child_objects_base_blocker() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-metadata-xml-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let processor_xml = root.join("DataProcessors").join("Loader.xml");
        fs::create_dir_all(processor_xml.parent().unwrap()).unwrap();
        fs::write(
            &processor_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <DataProcessor uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
    <Properties><Name>Loader</Name></Properties>
    <ChildObjects>
      <Command uuid="bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb">
        <Properties><Name>Load</Name></Properties>
      </Command>
      <Form uuid="cccccccc-cccc-4ccc-cccc-cccccccccccc">
        <Properties><Name>Main</Name></Properties>
      </Form>
    </ChildObjects>
  </DataProcessor>
</MetaDataObject>"#,
        )
        .unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&processor_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "metadata_xml")
            .unwrap();

        assert_eq!(row.generation, "requires_base_blob");
        assert!(row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("DataProcessor metadata XML Loader"));
        assert!(row.reason.contains("1 direct Properties child element(s)"));
        assert!(row.reason.contains("2 ChildObjects entries"));
        assert!(row.reason.contains("Command=1"));
        assert!(row.reason.contains("Form=1"));
        assert!(row.reason.contains("serialized child-object indexes"));
    }

    #[test]
    fn reports_exchange_plan_content_readiness_without_base_fetch() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-exchange-content-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let exchange_xml = root.join("ExchangePlans").join("Sync.xml");
        let content_path = root
            .join("ExchangePlans")
            .join("Sync")
            .join("Ext")
            .join("Content.xml");
        fs::create_dir_all(content_path.parent().unwrap()).unwrap();
        fs::write(
            &exchange_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <ExchangePlan uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
    <Properties><Name>Sync</Name></Properties>
  </ExchangePlan>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            &content_path,
            br#"<ExchangePlanContent xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" version="2.20"/>"#,
        )
        .unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&exchange_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "exchange_plan_content_body")
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(row.source_path, "ExchangePlans/Sync/Ext/Content.xml");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("without reading the active Config row"));
    }

    #[test]
    fn reports_predefined_data_with_precise_base_blocker() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-predefined-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let catalog_xml = root.join("Catalogs").join("Products.xml");
        let predefined_path = root
            .join("Catalogs")
            .join("Products")
            .join("Ext")
            .join("Predefined.xml");
        fs::create_dir_all(predefined_path.parent().unwrap()).unwrap();
        fs::write(
            &catalog_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <Catalog uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
    <Properties><Name>Products</Name></Properties>
  </Catalog>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            &predefined_path,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<PredefinedData xmlns="http://v8.1c.ru/8.3/xcf/predef" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:type="CatalogPredefinedItems" version="2.20">
	<Item id="bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb">
		<Name>Folder</Name>
		<Code>F</Code>
		<Description>Folder description</Description>
		<IsFolder>true</IsFolder>
		<ChildItems>
			<Item id="cccccccc-cccc-4ccc-cccc-cccccccccccc">
				<Name>Item</Name>
				<Code>I</Code>
				<Description>Item description</Description>
				<IsFolder>false</IsFolder>
			</Item>
		</ChildItems>
	</Item>
</PredefinedData>
"#,
        )
        .unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&catalog_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "predefined_data_body")
            .unwrap();

        assert_eq!(row.generation, "requires_base_blob");
        assert!(row.current_staging_fetches_base_blob);
        assert_eq!(
            row.config_file_name,
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.1c"
        );
        assert_eq!(row.source_path, "Catalogs/Products/Ext/Predefined.xml");
        assert!(
            row.reason
                .contains("Predefined.xml requires active base blob")
        );
        assert!(row.reason.contains("2 predefined items"));
        assert!(row.reason.contains("1 root row"));
        assert!(row.reason.contains("patches existing base rows"));
        assert!(row.reason.contains("8 editable value fields"));
        assert!(row.reason.contains("child table counts"));
        assert!(row.reason.contains("type UUID slots"));
    }

    #[test]
    fn reports_module_only_form_body_with_precise_base_blocker() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-form-module-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let form_xml = root.join("CommonForms").join("Item.xml");
        let module_path = root
            .join("CommonForms")
            .join("Item")
            .join("Ext")
            .join("Form")
            .join("Module.bsl");
        fs::create_dir_all(module_path.parent().unwrap()).unwrap();
        fs::write(
            &form_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <CommonForm uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
    <Properties><Name>Item</Name></Properties>
  </CommonForm>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(&module_path, b"Procedure OnOpen()\nEndProcedure").unwrap();

        let report =
            super::source_bootstrap_readiness_report(&root, std::slice::from_ref(&form_xml), &[])
                .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "form_body")
            .unwrap();

        assert_eq!(row.generation, "requires_base_blob");
        assert!(row.current_staging_fetches_base_blob);
        assert_eq!(row.source_path, "CommonForms/Item/Ext/Form/Module.bsl");
        assert!(row.reason.contains("Form body source is absent"));
        assert!(row.reason.contains("marker-50 source model"));
    }

    #[test]
    fn reports_sectionless_form_body_as_base_free_marker_50() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-form-empty-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let metadata_xml = root.join("CommonForms").join("Item.xml");
        let body_path = root
            .join("CommonForms")
            .join("Item")
            .join("Ext")
            .join("Form.xml");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::write(
            &metadata_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <CommonForm uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
    <Properties><Name>Item</Name></Properties>
  </CommonForm>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            &body_path,
            br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"/>"#,
        )
        .unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&metadata_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "form_body")
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert!(!row.current_staging_fetches_base_blob);
        assert_eq!(row.source_path, "CommonForms/Item/Ext/Form.xml");
        assert!(row.reason.contains("marker-50 body codec"));
        assert!(row.reason.contains("without reading an active Config row"));
    }

    #[test]
    fn reports_embedded_form_asset_blocker_in_readiness_audit() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-form-section-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let metadata_xml = root.join("CommonForms").join("Item.xml");
        let body_path = root
            .join("CommonForms")
            .join("Item")
            .join("Ext")
            .join("Form.xml");
        let asset_path = body_path
            .with_extension("")
            .join("Items")
            .join("Logo")
            .join("Picture.png");
        fs::create_dir_all(asset_path.parent().unwrap()).unwrap();
        fs::write(
            &metadata_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <CommonForm uuid="bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb">
    <Properties><Name>Item</Name></Properties>
  </CommonForm>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            &body_path,
            br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">
	<Width>480</Width>
	<Attributes>
		<Attribute name="Object" id="1">
			<Type><Type>cfg:CatalogObject.Products</Type></Type>
		</Attribute>
	</Attributes>
	<Commands>
		<Command name="Do" id="2"/>
	</Commands>
	<ChildItems>
		<Button name="Run" id="3"/>
	</ChildItems>
</Form>"#,
        )
        .unwrap();
        fs::write(&asset_path, b"PNG").unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&metadata_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "form_body")
            .unwrap();

        assert_eq!(row.generation, "requires_base_blob");
        assert_eq!(row.source_path, "CommonForms/Item/Ext/Form.xml");
        assert!(row.reason.contains("1 source asset file"));
        assert!(row.reason.contains("embedded Form item assets"));
    }

    #[test]
    fn reports_role_rights_body_with_precise_base_blocker() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-role-rights-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let role_xml = root.join("Roles").join("Editor.xml");
        let rights_path = root
            .join("Roles")
            .join("Editor")
            .join("Ext")
            .join("Rights.xml");
        fs::create_dir_all(rights_path.parent().unwrap()).unwrap();
        fs::write(
            &role_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <Role uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
    <Properties><Name>Editor</Name></Properties>
  </Role>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            &rights_path,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<Rights xmlns="http://v8.1c.ru/8.2/roles" version="2.20">
	<setForNewObjects>true</setForNewObjects>
	<setForAttributesByDefault>false</setForAttributesByDefault>
	<independentRightsOfChildObjects>true</independentRightsOfChildObjects>
	<object>
		<name>Catalog.Products</name>
		<right>
			<name>Read</name>
			<value>true</value>
			<restrictionByCondition><condition>WHERE TRUE</condition></restrictionByCondition>
		</right>
	</object>
	<restrictionTemplate>
		<name>OwnerOnly</name>
		<condition>WHERE Owner = &amp;CurrentUser</condition>
	</restrictionTemplate>
</Rights>"#,
        )
        .unwrap();

        let report =
            super::source_bootstrap_readiness_report(&root, std::slice::from_ref(&role_xml), &[])
                .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "role_rights_body")
            .unwrap();

        assert_eq!(row.generation, "requires_base_blob");
        assert!(row.current_staging_fetches_base_blob);
        assert_eq!(row.source_path, "Roles/Editor/Ext/Rights.xml");
        assert!(
            row.reason
                .contains("Role Rights.xml requires active base blob")
        );
        assert!(row.reason.contains("base Role object table order"));
        assert!(row.reason.contains("platform right UUID slots"));
        assert!(row.reason.contains("restricted-right payload shape"));
        assert!(row.reason.contains("restriction templates"));
    }

    #[test]
    fn reports_business_process_flowchart_body_with_precise_base_blocker() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-flowchart-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let process_xml = root.join("BusinessProcesses").join("Approval.xml");
        let flowchart_path = root
            .join("BusinessProcesses")
            .join("Approval")
            .join("Ext")
            .join("Flowchart.xml");
        fs::create_dir_all(flowchart_path.parent().unwrap()).unwrap();
        fs::write(
            &process_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <BusinessProcess uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
    <Properties><Name>Approval</Name></Properties>
  </BusinessProcess>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            &flowchart_path,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<GraphicalSchema xmlns="http://v8.1c.ru/8.3/xcf/gsrc" version="2.20">
	<Items>
		<Start id="bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb">
			<Properties>
				<Name>Start</Name>
				<TabOrder>0</TabOrder>
				<Event name="BeforeStart">BeforeStartHandler</Event>
			</Properties>
		</Start>
		<Activity id="cccccccc-cccc-4ccc-cccc-cccccccccccc">
			<Properties>
				<Name>Approve</Name>
				<TabOrder>1</TabOrder>
				<Explanation>Approve the request</Explanation>
				<TaskDescription>Review and approve</TaskDescription>
				<Event name="OnExecute">OnExecuteHandler</Event>
			</Properties>
		</Activity>
	</Items>
</GraphicalSchema>"#,
        )
        .unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&process_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "flowchart_body")
            .unwrap();

        assert_eq!(row.generation, "requires_base_blob");
        assert!(row.current_staging_fetches_base_blob);
        assert_eq!(
            row.source_path,
            "BusinessProcesses/Approval/Ext/Flowchart.xml"
        );
        assert!(
            row.reason
                .contains("BusinessProcess Flowchart.xml requires active base blob")
        );
        assert!(row.reason.contains("Activity=1"));
        assert!(row.reason.contains("Start=1"));
        assert!(row.reason.contains("serialized item table order"));
        assert!(row.reason.contains("event handlers"));
        assert!(row.reason.contains("task descriptions"));
    }

    #[test]
    fn prepares_object_help_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-help-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let catalog_xml = root.join("Catalogs").join("Products.xml");
        let body_path = root
            .join("Catalogs")
            .join("Products")
            .join("Ext")
            .join("Help.xml");
        let page_path = body_path.with_extension("").join("ru.html");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::create_dir_all(page_path.parent().unwrap()).unwrap();
        fs::write(&catalog_xml, b"<Catalog/>").unwrap();
        fs::write(
            &body_path,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<Help xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" version="2.20">
	<Page>ru</Page>
</Help>
"#,
        )
        .unwrap();
        fs::write(&page_path, b"<html></html>").unwrap();
        let properties = test_simple_metadata_properties(
            "Catalog",
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
            "Products",
        );

        let rows = super::prepare_object_help_body_row(
            &test_sql(),
            "missing-database",
            &catalog_xml,
            &properties,
            None,
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.1");
        assert_eq!(rows[0].path, body_path);
    }

    #[test]
    fn reports_filter_criterion_manager_module_readiness_without_base_fetch() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-filter-criterion-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let filter_xml = root.join("FilterCriteria").join("Important.xml");
        let filter_ext = root.join("FilterCriteria").join("Important").join("Ext");
        fs::create_dir_all(&filter_ext).unwrap();
        fs::write(
            &filter_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <FilterCriterion uuid="eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee">
    <Properties><Name>Important</Name></Properties>
  </FilterCriterion>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            filter_ext.join("ManagerModule.bsl"),
            b"Procedure ApplyFilter()\nEndProcedure",
        )
        .unwrap();

        let report =
            super::source_bootstrap_readiness_report(&root, std::slice::from_ref(&filter_xml), &[])
                .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "module_body")
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(
            row.config_file_name,
            "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee.0"
        );
        assert_eq!(
            row.source_path,
            "FilterCriteria/Important/Ext/ManagerModule.bsl"
        );
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("without reading the active Config row"));
    }

    #[test]
    fn reports_web_service_module_readiness_without_base_fetch() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-web-service-module-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let service_xml = root.join("WebServices").join("Orders.xml");
        let service_ext = root.join("WebServices").join("Orders").join("Ext");
        fs::create_dir_all(&service_ext).unwrap();
        fs::write(
            &service_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <WebService uuid="dddddddd-dddd-4ddd-dddd-dddddddddddd">
    <Properties><Name>Orders</Name></Properties>
  </WebService>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            service_ext.join("Module.bsl"),
            b"Procedure ProcessRequest()\nEndProcedure",
        )
        .unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&service_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "module_body")
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(
            row.config_file_name,
            "dddddddd-dddd-4ddd-dddd-dddddddddddd.0"
        );
        assert_eq!(row.source_path, "WebServices/Orders/Ext/Module.bsl");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("V8 container from source BSL"));
        assert!(row.reason.contains("without reading the active Config row"));
    }

    #[test]
    fn reports_configuration_application_module_readiness_without_base_fetch() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-configuration-module-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let configuration_xml = root.join("Configuration.xml");
        let ext = root.join("Ext");
        fs::create_dir_all(&ext).unwrap();
        fs::write(
            &configuration_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <Configuration uuid="ffffffff-ffff-4fff-ffff-ffffffffffff">
    <Properties><Name>Main</Name></Properties>
  </Configuration>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            ext.join("ManagedApplicationModule.bsl"),
            b"Procedure BeforeStart()\nEndProcedure",
        )
        .unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&configuration_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.config_file_name == "ffffffff-ffff-4fff-ffff-ffffffffffff.6")
            .unwrap();

        assert_eq!(row.row_kind, "module_body");
        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(row.source_path, "Ext/ManagedApplicationModule.bsl");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("configuration application module"));
        assert!(row.reason.contains("root Ext/*.bsl"));
        assert!(row.reason.contains("without reading active Config rows"));
    }

    #[test]
    fn measured_selected_module_compiles_without_reading_invalid_sibling_bodies() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-family345-selected-{}",
            uuid::Uuid::new_v4()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let ext = root.join("Catalogs/Products/Ext");
        fs::create_dir_all(&ext).unwrap();
        let text = b"Procedure OnWrite()\nEndProcedure";
        fs::write(ext.join("ObjectModule.bsl"), text).unwrap();
        // A selected directory fails at the real file read. Arbitrary bytes
        // are not a justified negative for the legacy ModuleText codec.
        fs::create_dir(ext.join("ManagerModule.bsl")).unwrap();
        fs::write(ext.join("Help.xml"), b"unreadable unrelated help").unwrap();
        let properties = test_simple_metadata_properties(
            "Catalog",
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
            "Products",
        );
        let selected = vec!["Catalogs/Products/Ext/ObjectModule.bsl".to_owned()];
        let rows = super::prepare_measured_selected_module_rows(
            &root,
            &selected,
            &properties,
            &test_compile_axes(),
        )
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.0");
        assert_eq!(
            module_blob_text_sha256(&rows[0].blob).unwrap(),
            hex_sha256(text)
        );
        let bad = vec!["Catalogs/Products/Ext/ManagerModule.bsl".to_owned()];
        assert!(
            super::prepare_measured_selected_module_rows(
                &root,
                &bad,
                &properties,
                &test_compile_axes()
            )
            .is_err()
        );
        let unmeasured = vec!["InformationRegisters/R/Ext/RecordSetModule.bsl".to_owned()];
        assert!(
            super::prepare_measured_selected_module_rows(
                &root,
                &unmeasured,
                &properties,
                &test_compile_axes()
            )
            .is_err()
        );
    }

    #[test]
    fn measured_configuration_modules_compile_only_the_selected_physical_body() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-config-module-body-{}",
            uuid::Uuid::new_v4()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let ext = root.join("Ext");
        fs::create_dir_all(&ext).unwrap();
        fs::create_dir(ext.join("SessionModule.bsl")).unwrap();
        let properties = test_simple_metadata_properties(
            "Configuration",
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
            "Test",
        );
        let group = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
        let descriptor = format!(
            "<xr:ContainedObject><xr:ClassId>{}</xr:ClassId><xr:ObjectId>{group}</xr:ObjectId></xr:ContainedObject>",
            ibcmd_schema::metadata_record_upgrades::ConfigurationRecordLayout::PROPERTIES_CLASS_ID
        );
        for (file, suffix) in [
            ("ManagedApplicationModule.bsl", ".6"),
            ("ExternalConnectionModule.bsl", ".5"),
        ] {
            let content = "Procedure Selected()\nEndProcedure";
            fs::write(ext.join(file), content).unwrap();
            let selected = [format!("Ext/{file}")];
            let rows = super::prepare_measured_selected_module_rows_with_source(
                &root,
                &selected,
                &properties,
                descriptor.as_bytes(),
                &test_compile_axes(),
                None,
            )
            .unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].body_id, format!("{group}{suffix}"));
            assert_eq!(
                module_blob_text_sha256(&rows[0].blob).unwrap(),
                hex_sha256(content.as_bytes())
            );
        }
    }

    #[test]
    fn configuration_module_source_locks_an_empty_stage_and_returns_the_committed_image() {
        let script = super::build_stage_source_objects_sql(
            "TestDb",
            &[],
            &[],
            b"versions",
            super::StableStageRows::CopyAndCapture("-- initial source dependency preimages\n"),
            true,
            4,
        );
        let lock = script.find("WITH (TABLOCKX, HOLDLOCK)").unwrap();
        let delete = script.find("DELETE FROM ConfigSave").unwrap();
        let snapshot = script.find("INTO #ibcmd_exact_source_stage").unwrap();
        let commit = script.find("COMMIT;").unwrap();
        let result = script
            .find("FROM #ibcmd_exact_source_stage ORDER BY")
            .unwrap();
        let owner = script
            .find("-- initial source dependency preimages")
            .unwrap();
        assert!(
            lock < owner
                && owner < delete
                && delete < snapshot
                && snapshot < commit
                && commit < result
        );
    }

    #[test]
    fn prepares_object_module_body_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-object-module-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let catalog_xml = root.join("Catalogs").join("Products.xml");
        let body_path = root
            .join("Catalogs")
            .join("Products")
            .join("Ext")
            .join("ObjectModule.bsl");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::write(&catalog_xml, b"<Catalog/>").unwrap();
        let text = b"Procedure OnWrite()\nEndProcedure";
        fs::write(&body_path, text).unwrap();
        let properties = test_simple_metadata_properties(
            "Catalog",
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
            "Products",
        );

        let rows = super::prepare_object_module_body_rows(
            &test_sql(),
            "missing-database",
            &catalog_xml,
            &properties,
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.0");
        assert_eq!(rows[0].path, body_path);
        assert_eq!(
            module_blob_text_sha256(&rows[0].blob).unwrap(),
            hex_sha256(text)
        );
    }

    #[test]
    fn bootstrap_and_import_keep_the_optional_queue_manager_module() -> anyhow::Result<()> {
        let root = crate::test_scratch::TestScratch::new("queue-module");
        let metadata = root.join("Queues/Jobs.xml");
        let relative = "Queues/Jobs/Ext/ManagerModule.bsl";
        let module = root.join(relative);
        let xml = br#"<MetaDataObject version="2.22"><Queue uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa"><Properties><Name>Jobs</Name></Properties></Queue></MetaDataObject>"#;
        fs::create_dir_all(module.parent().unwrap())?;
        fs::write(&metadata, xml)?;
        let properties = super::parse_simple_metadata_xml_properties(xml)?;
        let axes = super::mssql_compile_axes_from_metadata_xml(xml)?;
        let expected = format!("{}.1", properties.uuid);

        for text in [
            None,
            Some(b"\xef\xbb\xbf".as_slice()),
            Some(b"// queue\r\n".as_slice()),
        ] {
            if let Some(bytes) = text {
                fs::write(&module, bytes)?;
            }
            let source = MetadataSourceContext::new(root.to_path_buf());
            let planned = super::metadata_body_bootstrap_rows(
                &root,
                &source,
                &metadata,
                xml,
                &properties,
                "Queues/Jobs",
            )?;
            let rows = super::prepare_metadata_body_rows(
                &test_sql(),
                "",
                &metadata,
                xml,
                &properties,
                Some(&source),
                &axes,
                None,
            )?;
            let Some(bytes) = text else {
                assert!(planned.is_empty() && rows.is_empty());
                continue;
            };
            assert_eq!(planned.len(), 1);
            assert_eq!(planned[0].config_file_name, expected);
            assert_eq!(planned[0].source_path, relative);
            assert!(!planned[0].current_staging_fetches_base_blob);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].body_id, expected);
            assert_eq!(rows[0].path, module);
            assert_eq!(module_blob_text_sha256(&rows[0].blob)?, hex_sha256(bytes));
        }
        Ok(())
    }

    #[test]
    fn packs_recalculation_record_set_module_under_its_own_uuid() {
        let root =
            std::env::temp_dir().join(format!("ibcmd-recalculation-{}", uuid::Uuid::new_v4()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let owner = root.join("CalculationRegisters/Payroll/Recalculations/BaseData");
        let body = owner.join("Ext/RecordSetModule.bsl");
        fs::create_dir_all(body.parent().unwrap()).unwrap();
        let text = b"Function Marker() Export\nReturn 1;\nEndFunction";
        fs::write(&body, text).unwrap();
        let uuid = "22222222-2222-4222-8222-222222222222";
        let rows = super::prepare_object_module_body_rows(
            &test_sql(),
            "missing-database",
            &owner.with_extension("xml"),
            &test_simple_metadata_properties("Recalculation", uuid, "BaseData"),
            &test_compile_axes(),
        )
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, format!("{uuid}.0"));
        assert_eq!(rows[0].path, body);
        assert_eq!(
            module_blob_text_sha256(&rows[0].blob).unwrap(),
            hex_sha256(text)
        );
    }

    #[test]
    fn prepares_configuration_application_module_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-configuration-module-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let configuration_xml = root.join("Configuration.xml");
        let body_path = root.join("Ext").join("ManagedApplicationModule.bsl");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::write(&configuration_xml, b"<Configuration/>").unwrap();
        let text = b"Procedure BeforeStart()\nEndProcedure";
        fs::write(&body_path, text).unwrap();
        let properties = test_simple_metadata_properties(
            "Configuration",
            "ffffffff-ffff-4fff-ffff-ffffffffffff",
            "Main",
        );

        let rows = super::prepare_object_module_body_rows(
            &test_sql(),
            "missing-database",
            &configuration_xml,
            &properties,
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "ffffffff-ffff-4fff-ffff-ffffffffffff.6");
        assert_eq!(rows[0].path, body_path);
        assert_eq!(
            module_blob_text_sha256(&rows[0].blob).unwrap(),
            hex_sha256(text)
        );
    }

    #[test]
    fn reports_common_module_binary_container_readiness_without_base_fetch() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-common-module-bin-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let module_xml = root.join("CommonModules").join("BinaryModule.xml");
        let module_ext = root.join("CommonModules").join("BinaryModule").join("Ext");
        fs::create_dir_all(&module_ext).unwrap();
        fs::write(
            &module_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <CommonModule uuid="bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb">
    <Properties>
      <Name>BinaryModule</Name>
      <Global>false</Global>
      <ClientManagedApplication>false</ClientManagedApplication>
      <Server>true</Server>
      <ExternalConnection>false</ExternalConnection>
      <ClientOrdinaryApplication>false</ClientOrdinaryApplication>
      <ServerCall>false</ServerCall>
      <Privileged>false</Privileged>
      <ReturnValuesReuse>DontUse</ReturnValuesReuse>
    </Properties>
  </CommonModule>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            module_ext.join("Module.bin"),
            binary_module_container_for_test(2),
        )
        .unwrap();

        let report =
            super::source_bootstrap_readiness_report(&root, &[], std::slice::from_ref(&module_xml))
                .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "common_module_body")
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(row.source_path, "CommonModules/BinaryModule/Ext/Module.bin");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains(".bin V8 container"));
    }

    #[test]
    fn prepares_binary_object_module_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-object-module-bin-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let processor_xml = root.join("DataProcessors").join("BinaryProcessor.xml");
        let body_path = root
            .join("DataProcessors")
            .join("BinaryProcessor")
            .join("Ext")
            .join("ObjectModule.bin");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::write(&processor_xml, b"<DataProcessor/>").unwrap();
        let container = binary_module_container_for_test(2);
        fs::write(&body_path, &container).unwrap();
        let properties = test_simple_metadata_properties(
            "DataProcessor",
            "cccccccc-cccc-4ccc-cccc-cccccccccccc",
            "BinaryProcessor",
        );

        let rows = super::prepare_object_module_body_rows(
            &test_sql(),
            "missing-database",
            &processor_xml,
            &properties,
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "cccccccc-cccc-4ccc-cccc-cccccccccccc.0");
        assert_eq!(rows[0].path, body_path);
        assert_eq!(
            raw_deflated_plain_sha256(&rows[0].blob).unwrap(),
            hex_sha256(&container)
        );
    }

    #[test]
    fn prepares_web_service_module_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-web-service-module-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let service_xml = root.join("WebServices").join("Orders.xml");
        let body_path = root
            .join("WebServices")
            .join("Orders")
            .join("Ext")
            .join("Module.bsl");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::write(&service_xml, b"<WebService/>").unwrap();
        let text = b"Procedure ProcessRequest()\nEndProcedure";
        fs::write(&body_path, text).unwrap();
        let properties = test_simple_metadata_properties(
            "WebService",
            "dddddddd-dddd-4ddd-dddd-dddddddddddd",
            "Orders",
        );

        let rows = super::prepare_object_module_body_rows(
            &test_sql(),
            "missing-database",
            &service_xml,
            &properties,
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "dddddddd-dddd-4ddd-dddd-dddddddddddd.0");
        assert_eq!(rows[0].path, body_path);
        assert_eq!(
            module_blob_text_sha256(&rows[0].blob).unwrap(),
            hex_sha256(text)
        );
    }

    #[test]
    fn prepares_filter_criterion_manager_module_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-filter-criterion-module-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let filter_xml = root.join("FilterCriteria").join("Important.xml");
        let body_path = root
            .join("FilterCriteria")
            .join("Important")
            .join("Ext")
            .join("ManagerModule.bsl");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::write(&filter_xml, b"<FilterCriterion/>").unwrap();
        let text = b"Procedure ApplyFilter()\nEndProcedure";
        fs::write(&body_path, text).unwrap();
        let properties = test_simple_metadata_properties(
            "FilterCriterion",
            "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee",
            "Important",
        );

        let rows = super::prepare_object_module_body_rows(
            &test_sql(),
            "missing-database",
            &filter_xml,
            &properties,
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee.0");
        assert_eq!(rows[0].path, body_path);
        assert_eq!(
            module_blob_text_sha256(&rows[0].blob).unwrap(),
            hex_sha256(text)
        );
    }

    #[test]
    fn prepares_nested_command_module_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-nested-command-module-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let xml_path = root.join("DataProcessors").join("Loader.xml");
        let body_path = root
            .join("DataProcessors")
            .join("Loader")
            .join("Commands")
            .join("Load")
            .join("Ext")
            .join("CommandModule.bsl");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <DataProcessor uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
    <Properties><Name>Loader</Name></Properties>
    <ChildObjects>
      <Command uuid="bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb">
        <Properties><Name>Load</Name></Properties>
      </Command>
    </ChildObjects>
  </DataProcessor>
</MetaDataObject>"#;
        fs::write(&xml_path, xml).unwrap();
        let text = b"Procedure CommandProcessing()\nEndProcedure";
        fs::write(&body_path, text).unwrap();
        let properties = test_simple_metadata_properties(
            "DataProcessor",
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
            "Loader",
        );

        let rows = super::prepare_nested_command_module_body_rows(
            &test_sql(),
            "missing-database",
            &xml_path,
            xml,
            &properties,
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb.2");
        assert_eq!(rows[0].path, body_path);
        assert_eq!(
            module_blob_text_sha256(&rows[0].blob).unwrap(),
            hex_sha256(text)
        );
    }

    #[test]
    fn reports_raw_deflated_body_as_currently_base_free() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-raw-bootstrap-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let package_xml = root.join("XDTOPackages").join("Exchange.xml");
        let package_ext = root.join("XDTOPackages").join("Exchange").join("Ext");
        fs::create_dir_all(&package_ext).unwrap();
        fs::write(
            &package_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <XDTOPackage uuid="cccccccc-cccc-4ccc-cccc-cccccccccccc">
    <Properties><Name>Exchange</Name></Properties>
  </XDTOPackage>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(package_ext.join("Package.bin"), b"raw-package-body").unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&package_xml),
            &[],
        )
        .unwrap();

        assert_eq!(report.config_rows, 3);
        assert_eq!(report.rows_requiring_base_blob, 2);
        assert_eq!(report.rows_generatable_without_base_blob, 1);
        assert_eq!(report.current_staging_rows_fetching_base_blob, 2);

        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "raw_deflated_body")
            .unwrap();
        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(
            row.config_file_name,
            "cccccccc-cccc-4ccc-cccc-cccccccccccc.0"
        );
        assert_eq!(row.source_path, "XDTOPackages/Exchange/Ext/Package.bin");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("without reading the active Config row"));
    }

    #[test]
    fn reports_ws_reference_definition_body_as_currently_base_free() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-ws-reference-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let reference_xml = root.join("WSReferences").join("UpdateFiles.xml");
        let reference_ext = root.join("WSReferences").join("UpdateFiles").join("Ext");
        fs::create_dir_all(&reference_ext).unwrap();
        fs::write(
            &reference_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <WSReference uuid="bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb">
    <Properties><Name>UpdateFiles</Name></Properties>
  </WSReference>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(reference_ext.join("WSDefinition.xml"), b"<definitions/>").unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&reference_xml),
            &[],
        )
        .unwrap();

        assert_eq!(report.config_rows, 3);
        assert_eq!(report.rows_requiring_base_blob, 2);
        assert_eq!(report.rows_generatable_without_base_blob, 1);
        assert_eq!(report.current_staging_rows_fetching_base_blob, 2);

        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "ws_reference_definition_body")
            .unwrap();
        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(
            row.config_file_name,
            "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb.0"
        );
        assert_eq!(
            row.source_path,
            "WSReferences/UpdateFiles/Ext/WSDefinition.xml"
        );
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("without reading the active Config row"));
    }

    #[test]
    fn active_document_patch_preserves_unselected_rows_and_checks_writes() {
        let root = std::env::temp_dir().join(format!("ibcmd-rs-active-{}", uuid::Uuid::new_v4()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let relative = "CommonTemplates/Sample.xml";
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let id = "dddddddd-dddd-4ddd-dddd-dddddddddddd";
        let body = format!("{id}.0");
        let database = "missing-database";
        for (version, stored) in [
            ("2.20", true),
            ("2.20", false),
            ("2.21", true),
            ("2.21", false),
            ("2.22", true),
            ("2.22", false),
        ] {
            let xml = format!(
                r#"<MetaDataObject version="{version}"><CommonTemplate uuid="{id}"><Properties>
                <Name>Sample</Name><TemplateType>ActiveDocument</TemplateType>
                </Properties></CommonTemplate></MetaDataObject>"#
            );
            fs::write(&path, &xml).unwrap();
            let source = MetadataSourceContext::new(root.clone());
            let mut rows = std::collections::HashMap::new();
            if stored {
                rows.insert(body.clone(), vec![1, 2, 3]);
            }
            super::offline_compile::with_test_rows(&root, rows, |sql| {
                let candidates = |plan: &super::override_stage::Plan| {
                    super::metadata_patch_candidates(
                        sql,
                        database,
                        &root,
                        &source,
                        plan,
                        vec![path.clone()],
                    )
                };
                let mut plan = super::override_stage::Plan::default();
                let paths = candidates(&plan).unwrap();
                assert_eq!(paths.as_slice(), std::slice::from_ref(&path));
                let prepares = |difference: &str| {
                    use super::stage_guard::{Difference, FileDifference, TargetComparison};
                    let comparison = TargetComparison {
                        differences: vec![FileDifference {
                            path: difference.into(),
                            difference: Difference::Changed { leaves: vec![] },
                        }],
                        compared: 3,
                        identical: 2,
                        seconds: 0.0,
                    };
                    let mut overrides = super::override_stage::Plan::default();
                    overrides.changed.push((id.into(), relative.into()));
                    let super::delta_stage::Outcome::Active(delta) =
                        super::delta_stage::plan_for_comparison(
                            &root,
                            &[&paths[0], &root.join("CommonModules/Edit.xml")],
                            &mut overrides,
                            &Default::default(),
                            comparison,
                        )
                        .unwrap()
                    else {
                        panic!("both files have an owner");
                    };
                    assert_eq!(overrides.changed.is_empty(), difference != relative);
                    delta.prepares(&root, &paths[0])
                };
                assert!(!prepares("CommonModules/Edit/Ext/Module.bsl"));
                assert_eq!(
                    super::read_config_blob(sql, database, &body).unwrap(),
                    stored.then(|| vec![1, 2, 3])
                );

                assert!(prepares(relative));
                let patch = super::prepare_template_body_row(
                    sql,
                    database,
                    &paths[0],
                    xml.as_bytes(),
                    &test_simple_metadata_properties("CommonTemplate", id, "Sample"),
                    Some(&source),
                    &super::mssql_compile_axes_from_metadata_xml(xml.as_bytes()).unwrap(),
                );
                // A new descriptor bypasses the patch loop, even with a stale body.
                plan.added.push(relative.to_owned());
                let addition = candidates(&plan);
                if version == "2.20" && !stored {
                    assert!(patch.unwrap().is_empty());
                    assert!(addition.unwrap().is_empty());
                } else {
                    for error in [patch.unwrap_err(), addition.unwrap_err()] {
                        let message = error.to_string();
                        assert!(message.contains("ActiveDocument"), "{message}");
                        if version == "2.20" {
                            assert!(message.contains(&body));
                        }
                    }
                }
            });
        }
    }

    #[test]
    fn active_document_bootstrap_skips_only_absent_bodies_on_85() {
        let root = std::env::temp_dir().join(format!("ibcmd-rs-active-{}", uuid::Uuid::new_v4()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let sql = crate::sql::SqlExec::detached(super::BASE_FREE_MISSING_ROW);
        let id = "dddddddd-dddd-4ddd-dddd-dddddddddddd";
        for (kind, folder) in [
            ("CommonTemplate", "CommonTemplates"),
            ("Template", "Catalogs/Items/Templates"),
        ] {
            for version in ["2.21", "2.22"] {
                let tree = root.join(version);
                let source = MetadataSourceContext::new(tree.clone());
                let path = tree.join(folder).join("Sample.xml");
                let xml = format!(
                    r#"<MetaDataObject version="{version}"><{kind} uuid="{id}"><Properties>
                    <Name>Sample</Name><TemplateType>ActiveDocument</TemplateType>
                    </Properties></{kind}></MetaDataObject>"#
                );
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(&path, &xml).unwrap();
                let properties = test_simple_metadata_properties(kind, id, "Sample");
                let axes = super::mssql_compile_axes_from_metadata_xml(xml.as_bytes()).unwrap();
                let stage = || {
                    super::prepare_template_body_row(
                        &sql,
                        "missing-database",
                        &path,
                        xml.as_bytes(),
                        &properties,
                        Some(&source),
                        &axes,
                    )
                };
                let inspect = || {
                    super::template_bootstrap_rows(
                        &tree,
                        &source,
                        &path,
                        xml.as_bytes(),
                        &properties,
                        &format!("{kind}.Sample"),
                    )
                    .unwrap()
                };
                assert!(stage().unwrap().is_empty());
                assert!(inspect().is_empty());
                let ext = path.with_extension("").join("Ext");
                fs::create_dir_all(&ext).unwrap();
                fs::write(ext.join("Template.bin"), b"opaque").unwrap();
                assert!(stage().is_err());
                assert_eq!(inspect()[0].generation, "requires_base_blob");
            }
        }
    }

    #[test]
    fn active_document_only_stages_the_declaration_when_no_body_exists() {
        let root = std::env::temp_dir().join(format!("ibcmd-rs-active-{}", uuid::Uuid::new_v4()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let context = MetadataSourceContext::new(root.clone());
        let id = "dddddddd-dddd-4ddd-dddd-dddddddddddd";
        for (kind, folder) in [
            ("CommonTemplate", "CommonTemplates"),
            ("Template", "Catalogs/Items/Templates"),
        ] {
            let path = root.join(folder).join("Sample.xml");
            let xml = format!(
                r#"<MetaDataObject version="2.20"><{kind} uuid="{id}"><Properties>
                <Name>Sample</Name><TemplateType>ActiveDocument</TemplateType>
                </Properties></{kind}></MetaDataObject>"#
            );
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &xml).unwrap();
            let properties = test_simple_metadata_properties(kind, id, "Sample");
            let stage = |sql: &crate::sql::SqlExec| {
                super::prepare_template_body_row(
                    sql,
                    "missing-database",
                    &path,
                    xml.as_bytes(),
                    &properties,
                    None,
                    &test_compile_axes(),
                )
            };
            let inspect = || {
                super::template_bootstrap_rows(
                    &root,
                    &context,
                    &path,
                    xml.as_bytes(),
                    &properties,
                    &format!("{kind}.Sample"),
                )
                .unwrap()
            };
            let empty = crate::sql::SqlExec::detached(super::BASE_FREE_MISSING_ROW);
            assert!(stage(&empty).unwrap().is_empty());
            super::offline_compile::with_test_rows(&root, Default::default(), |sql| {
                assert!(stage(sql).unwrap().is_empty());
            });
            let body = format!("{id}.0");
            super::offline_compile::with_test_rows(
                &root,
                [(body.clone(), vec![1])].into(),
                |sql| {
                    let error = stage(sql).unwrap_err().to_string();
                    assert!(error.contains("ActiveDocument") && error.contains(&body));
                    let error = super::check_active_document_targets(
                        sql,
                        "missing-database",
                        std::slice::from_ref(&path),
                        Some(&context),
                    )
                    .unwrap_err();
                    assert!(error.to_string().contains(&body));
                },
            );
            assert!(inspect().is_empty());
            let held = || {
                let tree =
                    crate::mssql_source_change::HeldSourceRoot::open_compiler_operation(&root)
                        .unwrap();
                let canonical = tree
                    .canonical_root()
                    .join(path.strip_prefix(&root).unwrap());
                let source = MetadataSourceContext::with_original_source(std::sync::Arc::new(tree));
                super::is_bodyless_active_document(
                    &canonical,
                    xml.as_bytes(),
                    "ActiveDocument",
                    Some(&source),
                    true,
                )
                .unwrap()
            };
            assert!(held());
            assert!(
                !super::is_bodyless_active_document(
                    &path,
                    xml.replace("2.20", "2.23").as_bytes(),
                    "ActiveDocument",
                    None,
                    true,
                )
                .unwrap()
            );

            let ext = path.with_extension("").join("Ext");
            fs::create_dir_all(&ext).unwrap();
            fs::write(ext.join("Template.bin"), b"opaque").unwrap();
            assert!(!held());
            assert!(stage(&empty).is_err());
            assert_eq!(inspect()[0].generation, "requires_base_blob");
        }
    }

    #[test]
    fn reports_raw_template_body_as_currently_base_free() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-raw-template-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let template_xml = root.join("CommonTemplates").join("SharedText.xml");
        let template_ext = root.join("CommonTemplates").join("SharedText").join("Ext");
        fs::create_dir_all(&template_ext).unwrap();
        fs::write(
            &template_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <CommonTemplate uuid="dddddddd-dddd-4ddd-dddd-dddddddddddd">
    <Properties>
      <Name>SharedText</Name>
      <TemplateType>TextDocument</TemplateType>
    </Properties>
  </CommonTemplate>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(template_ext.join("Template.txt"), b"template-body").unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&template_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "template_raw_body")
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(
            row.config_file_name,
            "dddddddd-dddd-4ddd-dddd-dddddddddddd.0"
        );
        assert_eq!(
            row.source_path,
            "CommonTemplates/SharedText/Ext/Template.txt"
        );
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("without reading the active Config row"));
    }

    #[test]
    fn reports_spreadsheet_template_body_as_currently_base_free() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-spreadsheet-template-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let template_xml = root.join("CommonTemplates").join("Table.xml");
        let template_ext = root.join("CommonTemplates").join("Table").join("Ext");
        fs::create_dir_all(&template_ext).unwrap();
        fs::write(
            &template_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <CommonTemplate uuid="dddddddd-dddd-4ddd-dddd-dddddddddddd">
    <Properties>
      <Name>Table</Name>
      <TemplateType>SpreadsheetDocument</TemplateType>
    </Properties>
  </CommonTemplate>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            template_ext.join("Template.xml"),
            sample_spreadsheet_template_xml(),
        )
        .unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&template_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "template_spreadsheet_body")
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(
            row.config_file_name,
            "dddddddd-dddd-4ddd-dddd-dddddddddddd.0"
        );
        assert_eq!(row.source_path, "CommonTemplates/Table/Ext/Template.xml");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("without reading the active Config row"));
    }

    #[test]
    fn reports_html_template_body_as_currently_base_free() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-html-template-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let template_xml = root.join("CommonTemplates").join("Web.xml");
        let template_ext = root.join("CommonTemplates").join("Web").join("Ext");
        fs::create_dir_all(&template_ext).unwrap();
        fs::write(
            &template_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <CommonTemplate uuid="dddddddd-dddd-4ddd-dddd-dddddddddddd">
    <Properties>
      <Name>Web</Name>
      <TemplateType>HTMLDocument</TemplateType>
    </Properties>
  </CommonTemplate>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            template_ext.join("Template.xml"),
            sample_html_template_xml(),
        )
        .unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&template_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "template_html_body")
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(
            row.config_file_name,
            "dddddddd-dddd-4ddd-dddd-dddddddddddd.0"
        );
        assert_eq!(row.source_path, "CommonTemplates/Web/Ext/Template.xml");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("without reading an active base blob"));
    }

    #[test]
    fn reports_style_body_as_currently_base_free() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-style-body-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let style_xml = root.join("Styles").join("Main.xml");
        let style_ext = root.join("Styles").join("Main").join("Ext");
        fs::create_dir_all(&style_ext).unwrap();
        fs::write(
            &style_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <Style uuid="eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee">
    <Properties><Name>Main</Name></Properties>
  </Style>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(style_ext.join("Style.xml"), sample_style_body_xml()).unwrap();

        let report =
            super::source_bootstrap_readiness_report(&root, std::slice::from_ref(&style_xml), &[])
                .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "style_body")
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(
            row.config_file_name,
            "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee.0"
        );
        assert_eq!(row.source_path, "Styles/Main/Ext/Style.xml");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("without reading the active Config row"));
    }

    #[test]
    fn reports_binary_template_body_as_currently_base_free() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-binary-template-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let template_xml = root.join("CommonTemplates").join("Archive.xml");
        let template_ext = root.join("CommonTemplates").join("Archive").join("Ext");
        fs::create_dir_all(&template_ext).unwrap();
        fs::write(
            &template_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <CommonTemplate uuid="dddddddd-dddd-4ddd-dddd-dddddddddddd">
    <Properties>
      <Name>Archive</Name>
      <TemplateType>BinaryData</TemplateType>
    </Properties>
  </CommonTemplate>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(template_ext.join("Template.bin"), b"PK\x03\x04").unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&template_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "template_binary_body")
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(
            row.config_file_name,
            "dddddddd-dddd-4ddd-dddd-dddddddddddd.0"
        );
        assert_eq!(row.source_path, "CommonTemplates/Archive/Ext/Template.bin");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("without reading the active Config row"));
    }

    #[test]
    fn reports_common_picture_body_as_currently_base_free() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-common-picture-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let picture_xml = root.join("CommonPictures").join("Logo.xml");
        let picture_ext = root.join("CommonPictures").join("Logo").join("Ext");
        let picture_body = picture_ext.join("Picture.xml");
        let picture_file = picture_ext.join("Picture").join("logo.png");
        fs::create_dir_all(picture_file.parent().unwrap()).unwrap();
        fs::write(
            &picture_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <CommonPicture uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
    <Properties><Name>Logo</Name></Properties>
  </CommonPicture>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(&picture_body, sample_ext_picture_xml("logo.png")).unwrap();
        fs::write(&picture_file, b"PNG").unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&picture_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "picture_body")
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(
            row.config_file_name,
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.0"
        );
        assert_eq!(row.source_path, "CommonPictures/Logo/Ext/Picture.xml");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("without reading the active Config row"));
    }

    #[test]
    fn reports_additional_indexes_body_as_currently_base_free() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-additional-indexes-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let document_xml = root.join("Documents").join("Order.xml");
        let document_ext = root.join("Documents").join("Order").join("Ext");
        fs::create_dir_all(&document_ext).unwrap();
        fs::write(
            &document_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <Document uuid="eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee">
    <Properties><Name>Order</Name></Properties>
  </Document>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            document_ext.join("AdditionalIndexes.xml"),
            b"<AdditionalIndexes/>",
        )
        .unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&document_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "additional_indexes_body")
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(
            row.config_file_name,
            "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee.3"
        );
        assert_eq!(row.source_path, "Documents/Order/Ext/AdditionalIndexes.xml");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("without reading the active Config row"));
    }

    #[test]
    fn reports_unmapped_additional_indexes_body_with_precise_blocker() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-additional-indexes-unmapped-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        // A Subsystem cannot own additional indexes, so the readiness report
        // walks it (it is a root metadata XML) but the body has no mapping and
        // must stay a precise fail-closed blocker.
        let subsystem_xml = root.join("Subsystems").join("Sales.xml");
        let subsystem_ext = root.join("Subsystems").join("Sales").join("Ext");
        fs::create_dir_all(&subsystem_ext).unwrap();
        fs::write(
            &subsystem_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <Subsystem uuid="abababab-abab-4bab-abab-abababababab">
    <Properties><Name>Sales</Name></Properties>
  </Subsystem>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            subsystem_ext.join("AdditionalIndexes.xml"),
            b"<AdditionalIndexes/>",
        )
        .unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&subsystem_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "additional_indexes_body_unmapped")
            .unwrap();

        assert_eq!(row.generation, "requires_base_blob");
        assert_eq!(
            row.config_file_name,
            "abababab-abab-4bab-abab-abababababab.<unknown>"
        );
        assert_eq!(
            row.source_path,
            "Subsystems/Sales/Ext/AdditionalIndexes.xml"
        );
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("Subsystem"));
        assert!(row.reason.contains("confirmed Config.FileName suffix"));
        assert!(row.reason.contains("current staging skips"));
    }

    #[test]
    fn reports_command_interface_readable_refs_with_precise_base_blocker() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-command-interface-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let subsystem_xml = root.join("Subsystems").join("Sales.xml");
        let command_interface_path = root
            .join("Subsystems")
            .join("Sales")
            .join("Ext")
            .join("CommandInterface.xml");
        fs::create_dir_all(command_interface_path.parent().unwrap()).unwrap();
        fs::write(
            &subsystem_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <Subsystem uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
    <Properties><Name>Sales</Name></Properties>
  </Subsystem>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            &command_interface_path,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<CommandInterface xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.20">
	<CommandsVisibility>
		<Command name="Catalog.Products.StandardCommand.OpenList">
			<Visibility><xr:Common>true</xr:Common></Visibility>
		</Command>
		<Command name="100:bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb">
			<Visibility><xr:Common>false</xr:Common></Visibility>
		</Command>
	</CommandsVisibility>
</CommandInterface>
"#,
        )
        .unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&subsystem_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "command_interface_body")
            .unwrap();

        assert_eq!(row.generation, "requires_base_blob");
        assert!(row.current_staging_fetches_base_blob);
        assert_eq!(
            row.config_file_name,
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.1"
        );
        assert_eq!(row.source_path, "Subsystems/Sales/Ext/CommandInterface.xml");
        assert!(
            row.reason
                .contains("CommandInterface.xml requires active base blob")
        );
        // The source tree declares no `Catalogs/Products.xml`, so the name
        // does not resolve and the writer refuses the file by that name.
        assert!(
            row.reason
                .contains("Catalog.Products.StandardCommand.OpenList")
        );
    }

    #[test]
    fn reports_common_command_raw_command_interface_readiness_without_base_fetch() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-common-command-interface-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let command_xml = root.join("CommonCommands").join("Offline.xml");
        let command_interface_path = root
            .join("CommonCommands")
            .join("Offline")
            .join("Ext")
            .join("CommandInterface.xml");
        fs::create_dir_all(command_interface_path.parent().unwrap()).unwrap();
        fs::write(
            &command_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <CommonCommand uuid="cccccccc-cccc-4ccc-cccc-cccccccccccc">
    <Properties><Name>Offline</Name></Properties>
  </CommonCommand>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(&command_interface_path, sample_raw_command_interface_xml()).unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&command_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "command_interface_body")
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(
            row.config_file_name,
            "cccccccc-cccc-4ccc-cccc-cccccccccccc.0"
        );
        assert_eq!(
            row.source_path,
            "CommonCommands/Offline/Ext/CommandInterface.xml"
        );
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("raw command references"));
    }

    #[test]
    fn reports_scheduled_job_schedule_body_as_currently_base_free() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-scheduled-job-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let job_xml = root.join("ScheduledJobs").join("LoadRates.xml");
        let job_ext = root.join("ScheduledJobs").join("LoadRates").join("Ext");
        fs::create_dir_all(&job_ext).unwrap();
        fs::write(
            &job_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <ScheduledJob uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
    <Properties><Name>LoadRates</Name></Properties>
  </ScheduledJob>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(job_ext.join("Schedule.xml"), sample_schedule_xml()).unwrap();

        let report =
            super::source_bootstrap_readiness_report(&root, std::slice::from_ref(&job_xml), &[])
                .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "schedule_body")
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(
            row.config_file_name,
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.0"
        );
        assert_eq!(row.source_path, "ScheduledJobs/LoadRates/Ext/Schedule.xml");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("without reading the active Config row"));
    }

    #[test]
    fn prepares_raw_deflated_body_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-raw-body-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let body_path = root
            .join("XDTOPackages")
            .join("Exchange")
            .join("Ext")
            .join("Package.bin");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        let body = b"raw-package-body";
        fs::write(&body_path, body).unwrap();
        let properties = test_simple_metadata_properties(
            "XDTOPackage",
            "cccccccc-cccc-4ccc-cccc-cccccccccccc",
            "Exchange",
        );

        let rows = super::prepare_raw_deflated_body_row(
            &test_sql(),
            "missing-database",
            body_path.clone(),
            &properties,
            "XDTOPackage body",
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "cccccccc-cccc-4ccc-cccc-cccccccccccc.0");
        assert_eq!(rows[0].path, body_path);
        assert_eq!(
            raw_deflated_plain_sha256(&rows[0].blob).unwrap(),
            hex_sha256(body)
        );
    }

    #[test]
    fn prepares_xdto_package_body_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-xdto-package-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let xml_path = root.join("XDTOPackages").join("Exchange.xml");
        let body_path = root
            .join("XDTOPackages")
            .join("Exchange")
            .join("Ext")
            .join("Package.bin");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <XDTOPackage uuid="cccccccc-cccc-4ccc-cccc-cccccccccccc">
    <Properties><Name>Exchange</Name></Properties>
  </XDTOPackage>
</MetaDataObject>"#;
        let body = b"raw-package-body";
        fs::write(&xml_path, xml).unwrap();
        fs::write(&body_path, body).unwrap();
        let properties = test_simple_metadata_properties(
            "XDTOPackage",
            "cccccccc-cccc-4ccc-cccc-cccccccccccc",
            "Exchange",
        );

        let rows = super::prepare_metadata_body_rows(
            &test_sql(),
            "missing-database",
            &xml_path,
            xml,
            &properties,
            None,
            &test_compile_axes(),
            None,
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "cccccccc-cccc-4ccc-cccc-cccccccccccc.0");
        assert_eq!(rows[0].path, body_path);
        assert_eq!(
            raw_deflated_plain_sha256(&rows[0].blob).unwrap(),
            hex_sha256(body)
        );
    }

    #[test]
    fn prepares_ws_reference_definition_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-ws-reference-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let body_path = root
            .join("WSReferences")
            .join("UpdateFiles")
            .join("Ext")
            .join("WSDefinition.xml");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        let body = b"<definitions name=\"UpdateFiles\"/>";
        fs::write(&body_path, body).unwrap();
        let properties = test_simple_metadata_properties(
            "WSReference",
            "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb",
            "UpdateFiles",
        );

        let rows = super::prepare_raw_deflated_body_row(
            &test_sql(),
            "missing-database",
            body_path.clone(),
            &properties,
            "WSReference definition",
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb.0");
        assert_eq!(rows[0].path, body_path);
        assert_eq!(
            raw_deflated_plain_sha256(&rows[0].blob).unwrap(),
            hex_sha256(body)
        );
    }

    #[test]
    fn prepares_additional_indexes_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-additional-indexes-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let document_xml = root.join("Documents").join("Order.xml");
        let body_path = root
            .join("Documents")
            .join("Order")
            .join("Ext")
            .join("AdditionalIndexes.xml");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::write(&document_xml, b"<Document/>").unwrap();
        let body = b"<AdditionalIndexes/>";
        fs::write(&body_path, body).unwrap();
        let properties = test_simple_metadata_properties(
            "Document",
            "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee",
            "Order",
        );

        let rows = super::prepare_additional_indexes_body_row(
            &test_sql(),
            "missing-database",
            &document_xml,
            &properties,
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee.3");
        assert_eq!(rows[0].path, body_path);
        // Compiled to the platform's brace text, not stored as the XML.
        assert_eq!(
            raw_deflated_plain_sha256(&rows[0].blob).unwrap(),
            hex_sha256("\u{feff}{1,\r\n{0}\r\n}".as_bytes())
        );
        let _ = body;
    }

    #[test]
    fn rejects_unmapped_additional_indexes_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-additional-indexes-unmapped-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        // A Subsystem cannot own additional indexes: its body file still
        // reaches the staging path, which must refuse it rather than guess a
        // Config.FileName suffix or read the active Config row.
        let subsystem_xml = root.join("Subsystems").join("Sales.xml");
        let body_path = root
            .join("Subsystems")
            .join("Sales")
            .join("Ext")
            .join("AdditionalIndexes.xml");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::write(&subsystem_xml, b"<Subsystem/>").unwrap();
        fs::write(&body_path, b"<AdditionalIndexes/>").unwrap();
        let properties = test_simple_metadata_properties(
            "Subsystem",
            "abababab-abab-4bab-abab-abababababab",
            "Sales",
        );

        let error = super::prepare_additional_indexes_body_row(
            &test_sql(),
            "missing-database",
            &subsystem_xml,
            &properties,
            &test_compile_axes(),
        )
        .unwrap_err();

        assert!(error.to_string().contains("unsupported AdditionalIndexes"));
    }

    #[test]
    fn prepares_binary_template_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-binary-template-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let template_xml = root.join("CommonTemplates").join("Archive.xml");
        let body_path = root
            .join("CommonTemplates")
            .join("Archive")
            .join("Ext")
            .join("Template.bin");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::write(&template_xml, b"<CommonTemplate/>").unwrap();
        fs::write(&body_path, b"PK\x03\x04").unwrap();
        let properties = test_simple_metadata_properties(
            "CommonTemplate",
            "dddddddd-dddd-4ddd-dddd-dddddddddddd",
            "Archive",
        );

        let rows = super::prepare_binary_template_body_row(
            &test_sql(),
            "missing-database",
            &template_xml,
            &properties,
            TemplateKind::BinaryData,
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "dddddddd-dddd-4ddd-dddd-dddddddddddd.0");
        assert_eq!(rows[0].path, body_path);
        assert_eq!(
            raw_deflated_plain_sha256(&rows[0].blob).unwrap(),
            hex_sha256("\u{feff}{1,\r\n{#base64:UEsDBA==}\r\n}".as_bytes())
        );
        assert_eq!(
            crate::compiler::bodies::template::decode_compatible_template(
                TemplateKind::BinaryData,
                &rows[0].blob,
            )
            .unwrap()
            .exact_bytes(),
            Some(b"PK\x03\x04".as_slice())
        );
    }

    #[test]
    fn dcs_picture_import_refuses_a_standard_picture_shadowed_by_configuration() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-dcs-picture-kind-{}",
            uuid::Uuid::new_v4()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        fs::create_dir_all(root.join("CommonPictures")).unwrap();
        fs::write(root.join("CommonPictures/Information.xml"), br#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21"><CommonPicture uuid="11111111-2222-4333-8444-555555555555"><Properties><Name>Information</Name></Properties></CommonPicture></MetaDataObject>"#).unwrap();
        let source = decode_base64_fixture(include_str!(concat!(
            "../tests/fixtures/native-evidence/8.3.27.2214/",
            "dcs-output-parameters/native-template.xml.b64"
        )));
        let stored = String::from_utf8(source).unwrap().replace(
            "<dcscor:value xsi:type=\"xs:string\">Probe Title</dcscor:value>",
            "<dcscor:value xsi:type=\"v8ui:Picture\" ref=\"v8ui:Information\"/>",
        );
        let source = stored.replace(
            "<dcscor:value xsi:type=\"v8ui:Picture\" ref=\"v8ui:Information\"/>",
            "<dcscor:value xmlns:d6p1=\"http://v8.1c.ru/8.3/xcf/readable\" xsi:type=\"d6p1:Picture\">\r\n\t\t\t\t\t\t<d6p1:Ref>StdPicture.Information</d6p1:Ref>\r\n\t\t\t\t\t\t<d6p1:LoadTransparent>true</d6p1:LoadTransparent>\r\n\t\t\t\t\t</dcscor:value>",
        );
        let context = MetadataSourceContext::new(root.clone());
        assert!(super::compile_dcs_template_body(stored.as_bytes(), Some(&context)).is_ok());
        assert!(
            super::compile_dcs_template_body(source.as_bytes(), Some(&context)).is_err(),
            "the single StdPicture must not become the external CommonPicture of the same name"
        );
        let common = source.replace("StdPicture.Information", "CommonPicture.Information");
        assert!(super::compile_dcs_template_body(common.as_bytes(), Some(&context)).is_ok());
        assert!(super::compile_dcs_template_body(source.as_bytes(), None).is_err());
        fs::remove_file(root.join("CommonPictures/Information.xml")).unwrap();
        let context = MetadataSourceContext::new(root.clone());
        assert!(super::compile_dcs_template_body(source.as_bytes(), Some(&context)).is_ok());
        assert!(super::compile_dcs_template_body(common.as_bytes(), Some(&context)).is_err());
    }

    #[test]
    fn review_distinct_dcs_pngs_compile_export_and_compile_without_a_sidecar() {
        let native = String::from_utf8(decode_base64_fixture(include_str!(concat!(
            "../tests/fixtures/native-evidence/8.3.27.2214/",
            "dcs-output-parameters/native-template.xml.b64"
        ))))
        .unwrap();
        let marker = "<dcscor:value xsi:type=\"xs:string\">Probe Title</dcscor:value>";
        let at = native.find(marker).unwrap();
        let start = native[..at].rfind("<dcscor:item ").unwrap();
        let end = at + native[at..].find("</dcscor:item>").unwrap() + "</dcscor:item>".len();
        let item = &native[start..end];
        let png = ibcmd_1c_text::decode_base64_mime("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a5tUAAAAASUVORK5CYII=").unwrap();
        let mut other = png.clone();
        other.push(0);
        let payloads = [
            ibcmd_1c_text::encode_base64(&png),
            ibcmd_1c_text::encode_base64(&other),
        ];
        let mut items = String::new();
        for encoded in &payloads {
            let value = ibcmd_schema::dcs_inline_picture_xml("dcscor:value", encoded);
            items.push_str(&item.replace(marker, value.trim_end_matches(['\r', '\n'])));
            items.push_str("\r\n\t\t\t\t");
        }
        let source = format!(
            "{}{}{}",
            &native[..start],
            items.trim_end_matches(['\r', '\n', '\t']),
            &native[end..]
        );
        let compiled = super::compile_dcs_template_body(source.as_bytes(), None).unwrap();
        let body = crate::compiler::bodies::dcs::decode_compatible_dcs(
            crate::compiler::bodies::dcs::DcsTemplateKind::Schema,
            &compiled,
        )
        .unwrap();
        let exported =
            crate::mssql_dump::normalize_data_composition_schema_template_documents_with_profiles(
                &body.documents(),
                &BTreeMap::new(),
                &BTreeMap::new(),
                &ibcmd_core::artifact::ProfileId::parse("provider:mssql-legacy").unwrap(),
                &ibcmd_core::artifact::ProfileId::parse("xml-2.21").unwrap(),
            )
            .unwrap();
        let xml = String::from_utf8(exported).unwrap();
        for payload in &payloads {
            assert_eq!(xml.matches(payload).count(), 1);
        }
        assert_eq!(
            ibcmd_compiler::compiler::bodies::dcs_2_21::extract_absolute_png_values(&xml).unwrap(),
            None
        );
        assert_eq!(
            super::compile_dcs_template_body(xml.as_bytes(), None).unwrap(),
            compiled
        );
    }

    #[test]
    fn review_dcs_audit_and_import_share_companion_validation() {
        let root = crate::test_scratch::TestScratch::new("ibcmd-review-dcs-companion");
        let owner_path = root.join("CommonTemplates/Schema.xml");
        let body_path = root.join("CommonTemplates/Schema/Ext/Template.xml");
        let png_path = body_path
            .with_extension("")
            .join(ibcmd_schema::DCS_PICTURE_PNG_FILE);
        fs::create_dir_all(png_path.parent().unwrap()).unwrap();
        let owner = br#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21"><CommonTemplate uuid="dddddddd-dddd-4ddd-dddd-dddddddddddd"><Properties><Name>Schema</Name><TemplateType>DataCompositionSchema</TemplateType></Properties></CommonTemplate></MetaDataObject>"#;
        fs::write(&owner_path, owner).unwrap();
        let native = String::from_utf8(decode_base64_fixture(include_str!(concat!(
            "../tests/fixtures/native-evidence/8.3.27.2214/",
            "dcs-output-parameters/native-template.xml.b64"
        ))))
        .unwrap();
        let value = ibcmd_schema::dcs_absolute_picture_xml(
            "dcscor:value",
            "d6p1",
            "http://v8.1c.ru/8.3/xcf/readable",
        );
        let value = value
            .trim_end_matches(['\r', '\n'])
            .replace("\r\n", "\r\n\t\t\t\t\t");
        let xml = native.replace(
            "<dcscor:value xsi:type=\"xs:string\">Probe Title</dcscor:value>",
            &value,
        );
        fs::write(&body_path, &xml).unwrap();
        let properties = test_simple_metadata_properties(
            "CommonTemplate",
            "dddddddd-dddd-4ddd-dddd-dddddddddddd",
            "Schema",
        );
        let png = ibcmd_1c_text::decode_base64_mime("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a5tUAAAAASUVORK5CYII=").unwrap();
        for companion in [None, Some(b"invalid PNG".as_slice()), Some(png.as_slice())] {
            if let Some(bytes) = companion {
                fs::write(&png_path, bytes).unwrap();
            } else if png_path.exists() {
                fs::remove_file(&png_path).unwrap();
            }
            let context = MetadataSourceContext::new(root.to_path_buf());
            let production =
                super::compile_dcs_template_file(&body_path, xml.as_bytes(), Some(&context));
            assert_eq!(
                production.is_ok(),
                companion == Some(png.as_slice()),
                "{production:?}"
            );
            let rows = super::template_bootstrap_rows(
                &root,
                &context,
                &owner_path,
                owner,
                &properties,
                "CommonTemplate.Schema",
            )
            .unwrap();
            assert_eq!(
                rows.iter().all(|r| r.generation != "requires_base_blob"),
                production.is_ok(),
                "{rows:?}"
            );
        }
    }

    #[test]
    fn prepares_evidenced_dcs_template_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-dcs-template-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let template_xml = root.join("CommonTemplates").join("Schema.xml");
        let body_path = root
            .join("CommonTemplates")
            .join("Schema")
            .join("Ext")
            .join("Template.xml");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        let owner = br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <CommonTemplate uuid="dddddddd-dddd-4ddd-dddd-dddddddddddd">
    <Properties><Name>Schema</Name><TemplateType>DataCompositionSchema</TemplateType></Properties>
  </CommonTemplate>
</MetaDataObject>"#;
        fs::write(&template_xml, owner).unwrap();
        fs::write(&body_path, sample_data_composition_template_xml()).unwrap();
        let properties = test_simple_metadata_properties(
            "CommonTemplate",
            "dddddddd-dddd-4ddd-dddd-dddddddddddd",
            "Schema",
        );

        let rows = super::prepare_template_body_row(
            &test_sql(),
            "missing-database",
            &template_xml,
            owner,
            &properties,
            None,
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].path, body_path);
        let decoded = crate::compiler::bodies::template::decode_compatible_template(
            TemplateKind::DataCompositionSchema,
            &rows[0].blob,
        )
        .unwrap();
        assert_eq!(
            decoded.data_composition().unwrap().layout(),
            crate::compiler::bodies::dcs::DcsBodyLayout::NativeThreeDocument
        );
        let exported =
            crate::mssql_dump::normalize_data_composition_schema_template_documents_with_profiles(
                &decoded.data_composition().unwrap().documents(),
                &BTreeMap::new(),
                &BTreeMap::new(),
                &ibcmd_core::artifact::ProfileId::parse("provider:mssql-legacy").unwrap(),
                &ibcmd_core::artifact::ProfileId::parse("xml-2.20").unwrap(),
            )
            .unwrap();
        assert!(
            String::from_utf8(exported)
                .unwrap()
                .contains("<name>Source1</name>")
        );
    }

    fn decode_base64_fixture(encoded: &str) -> Vec<u8> {
        let mut output = Vec::new();
        let mut quartet = [0u8; 4];
        let mut length = 0usize;
        for byte in encoded.bytes().filter(|byte| !byte.is_ascii_whitespace()) {
            quartet[length] = match byte {
                b'A'..=b'Z' => byte - b'A',
                b'a'..=b'z' => byte - b'a' + 26,
                b'0'..=b'9' => byte - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                b'=' => 64,
                _ => panic!("invalid fixture base64 byte {byte}"),
            };
            length += 1;
            if length == 4 {
                output.push((quartet[0] << 2) | (quartet[1] >> 4));
                if quartet[2] != 64 {
                    output.push((quartet[1] << 4) | (quartet[2] >> 2));
                }
                if quartet[3] != 64 {
                    output.push((quartet[2] << 6) | quartet[3]);
                }
                length = 0;
            }
        }
        assert_eq!(length, 0, "fixture base64 must contain complete quartets");
        output
    }

    /// `template_bootstrap_rows` (the dry-run bootstrap-feasibility route,
    /// distinct from the live-staging `prepare_template_body_row` pipeline)
    /// resolves a custom-StyleItem reference through the source tree's own
    /// `StyleItems/<Name>.xml` objects, the way the loader does. Without a
    /// matching `StyleItems/CorpusAccent.xml` sibling the reference is stored
    /// by name -- a spelling the exporter reads back the same, so the body
    /// still compiles; once that sibling exists, it is stored by the style
    /// item's uuid, as the platform stores it.
    #[test]
    fn template_bootstrap_resolves_custom_style_item_reference_from_source_root() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-dcs-style-item-bootstrap-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let template_xml = root.join("CommonTemplates").join("AreaProbe.xml");
        let body_path = root
            .join("CommonTemplates")
            .join("AreaProbe")
            .join("Ext")
            .join("Template.xml");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        let owner = br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <CommonTemplate uuid="eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee">
    <Properties><Name>AreaProbe</Name><TemplateType>DataCompositionSchema</TemplateType></Properties>
  </CommonTemplate>
</MetaDataObject>"#;
        fs::write(&template_xml, owner).unwrap();
        let native_template = decode_base64_fixture(include_str!(concat!(
            "../tests/fixtures/native-evidence/8.3.27.2214/",
            "dcs-area-style-item-uuid/native-template.xml.b64"
        )));
        fs::write(&body_path, &native_template).unwrap();
        let properties = test_simple_metadata_properties(
            "CommonTemplate",
            "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee",
            "AreaProbe",
        );

        // Without a StyleItems/CorpusAccent.xml sibling in source_root the
        // reference has no uuid to be stored by, so it is stored by name.
        let rows_without_style_item = super::template_bootstrap_rows(
            &root,
            &MetadataSourceContext::new(root.clone()),
            &template_xml,
            owner,
            &properties,
            "CommonTemplates/AreaProbe",
        )
        .unwrap();
        assert!(
            rows_without_style_item
                .iter()
                .any(|row| row.row_kind == "template_dcs_body"
                    && row.generation == "can_generate_without_base_blob"),
            "a by-name style reference reads back the same: {rows_without_style_item:?}"
        );
        let by_name = super::compile_dcs_template_body(
            &native_template,
            Some(&MetadataSourceContext::new(root.clone())),
        )
        .unwrap();
        let by_name = crate::compiler::families::native::inflate(&by_name).unwrap();
        let by_name = String::from_utf8_lossy(&by_name);
        assert!(by_name.contains(":CorpusAccent</value>"));
        assert!(!by_name.contains("0:4a9d8536-ff59-4a90-a1cf-646d241dc53c"));

        // With the source tree's own StyleItems/<Name>.xml object present
        // (the same genuine bytes the fixture manifest retains as
        // `native_style_item`), the bootstrap route builds the resolver
        // itself and the DCS body compiles base-free.
        fs::create_dir_all(root.join("StyleItems")).unwrap();
        let native_style_item = decode_base64_fixture(include_str!(concat!(
            "../tests/fixtures/native-evidence/8.3.27.2214/",
            "dcs-area-style-item-uuid/native-style-item.xml.b64"
        )));
        fs::write(
            root.join("StyleItems").join("CorpusAccent.xml"),
            &native_style_item,
        )
        .unwrap();

        let rows_with_style_item = super::template_bootstrap_rows(
            &root,
            &MetadataSourceContext::new(root.clone()),
            &template_xml,
            owner,
            &properties,
            "CommonTemplates/AreaProbe",
        )
        .unwrap();
        let by_uuid = super::compile_dcs_template_body(
            &native_template,
            Some(&MetadataSourceContext::new(root.clone())),
        )
        .unwrap();
        let by_uuid = crate::compiler::families::native::inflate(&by_uuid).unwrap();
        assert!(
            String::from_utf8_lossy(&by_uuid).contains("0:4a9d8536-ff59-4a90-a1cf-646d241dc53c")
        );
        assert!(
            rows_with_style_item
                .iter()
                .any(|row| row.row_kind == "template_dcs_body"
                    && row.generation == "can_generate_without_base_blob"),
            "expected a base-free template_dcs_body row once StyleItems/CorpusAccent.xml is present: {rows_with_style_item:?}"
        );
        assert!(
            rows_with_style_item
                .iter()
                .all(|row| !row.reason.contains("DCS bootstrap is blocked")),
            "resolver built from StyleItems/CorpusAccent.xml must unblock the DCS bootstrap row: {rows_with_style_item:?}"
        );
    }

    #[test]
    fn style_reference_types_from_source_root_scans_multiple_objects_and_skips_bad_ones() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-style-reference-scan-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);

        // No StyleItems directory at all: empty map, not an error.
        assert_eq!(
            crate::module_blob::style_reference_types_from_source_root(&root),
            BTreeMap::new()
        );

        fs::create_dir_all(root.join("StyleItems")).unwrap();
        let native_style_item = decode_base64_fixture(include_str!(concat!(
            "../tests/fixtures/native-evidence/8.3.27.2214/",
            "dcs-area-style-item-uuid/native-style-item.xml.b64"
        )));
        fs::write(
            root.join("StyleItems").join("CorpusAccent.xml"),
            &native_style_item,
        )
        .unwrap();
        // A second, genuine-shaped object with a different uuid/name.
        fs::write(
            root.join("StyleItems").join("Secondary.xml"),
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20">
	<StyleItem uuid="11111111-2222-4333-8444-555555555555">
		<Properties>
			<Name>Secondary</Name>
			<Type>Color</Type>
			<Value xsi:type="v8ui:Color">web:Blue</Value>
		</Properties>
	</StyleItem>
</MetaDataObject>"#,
        )
        .unwrap();
        // A malformed sibling and a non-XML sibling must be skipped, not
        // treated as a hard error for the whole scan.
        fs::write(
            root.join("StyleItems").join("Malformed.xml"),
            b"not xml at all",
        )
        .unwrap();
        fs::write(root.join("StyleItems").join("readme.txt"), b"ignored").unwrap();

        let map = crate::module_blob::style_reference_types_from_source_root(&root);
        assert_eq!(map.len(), 2);
        assert_eq!(
            map.get("4a9d8536-ff59-4a90-a1cf-646d241dc53c")
                .map(String::as_str),
            Some("CorpusAccent")
        );
        assert_eq!(
            map.get("11111111-2222-4333-8444-555555555555")
                .map(String::as_str),
            Some("Secondary")
        );
    }

    #[test]
    fn unknown_template_kind_blocks_staging_and_readiness() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-unknown-template-kind-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let template_xml = root.join("CommonTemplates").join("Future.xml");
        fs::create_dir_all(template_xml.parent().unwrap()).unwrap();
        let owner = br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <CommonTemplate uuid="dddddddd-dddd-4ddd-dddd-dddddddddddd">
    <Properties><Name>Future</Name><TemplateType>FutureTemplate</TemplateType></Properties>
  </CommonTemplate>
</MetaDataObject>"#;
        fs::write(&template_xml, owner).unwrap();
        let properties = test_simple_metadata_properties(
            "CommonTemplate",
            "dddddddd-dddd-4ddd-dddd-dddddddddddd",
            "Future",
        );

        let error = super::prepare_template_body_row(
            &test_sql(),
            "missing-database",
            &template_xml,
            owner,
            &properties,
            None,
            &test_compile_axes(),
        )
        .unwrap_err();
        assert!(error.to_string().contains("FutureTemplate"));

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&template_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "template_unsupported_body")
            .unwrap();
        assert_eq!(row.generation, "requires_base_blob");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("FutureTemplate"));
    }

    #[test]
    fn prepares_base_free_spreadsheet_template_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-spreadsheet-template-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let template_xml = root.join("CommonTemplates").join("Table.xml");
        let body_path = root
            .join("CommonTemplates")
            .join("Table")
            .join("Ext")
            .join("Template.xml");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::write(&template_xml, b"<CommonTemplate/>").unwrap();
        fs::write(&body_path, sample_spreadsheet_template_xml()).unwrap();
        let properties = test_simple_metadata_properties(
            "CommonTemplate",
            "dddddddd-dddd-4ddd-dddd-dddddddddddd",
            "Table",
        );

        let rows = super::prepare_spreadsheet_template_body_row(
            &crate::sql::SqlExec::detached(super::BASE_FREE_MISSING_ROW),
            "missing-database",
            &template_xml,
            &properties,
            None,
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "dddddddd-dddd-4ddd-dddd-dddddddddddd.0");
        assert_eq!(rows[0].path, body_path);
        let expected = pack_moxel_spreadsheet_blob_from_xml_with_source(
            sample_spreadsheet_template_xml(),
            None,
        )
        .unwrap();
        assert_eq!(rows[0].blob, expected.blob);
        assert_eq!(rows[0].blob_sha256, hex_sha256(&rows[0].blob));
    }

    #[cfg(feature = "mssql-live-tests")]
    #[test]
    #[ignore = "requires local SQL Server databases and research corpus"]
    fn live_compares_native_and_packed_avansovy_spreadsheet_template_blobs() -> anyhow::Result<()> {
        let source_root =
            PathBuf::from(r"E:\ibcmd_lab\roundtrip\ut_ibcmd_roundtrip_smoke\baseline");
        if !source_root.is_dir() {
            return Ok(());
        }
        let templates_root = source_root
            .join("Documents")
            .join("АвансовыйОтчет")
            .join("Templates");
        let cases = [
            (
                templates_root.join("ПФ_MXL_АвансовыйОтчет_ru.xml"),
                templates_root
                    .join("ПФ_MXL_АвансовыйОтчет_ru")
                    .join("Ext")
                    .join("Template.xml"),
            ),
            (
                templates_root.join("ПФ_MXL_АвансовыйОтчетВИностраннойВалюте_ru.xml"),
                templates_root
                    .join("ПФ_MXL_АвансовыйОтчетВИностраннойВалюте_ru")
                    .join("Ext")
                    .join("Template.xml"),
            ),
        ];
        for (owner_xml, template_xml) in cases {
            live_compare_native_and_packed_spreadsheet_template(
                &source_root,
                &owner_xml,
                &template_xml,
            )?;
        }
        Ok(())
    }

    #[cfg(feature = "mssql-live-tests")]
    #[test]
    #[ignore = "requires local SQL Server databases and research corpus"]
    fn live_compares_native_and_packed_dossier_financial_analysis_spreadsheet_template_blobs()
    -> anyhow::Result<()> {
        let source_root = PathBuf::from(
            r"E:\ibcmd_lab\roundtrip\issue32-sweep-20260701-0918-full\ut_ibcmd_sweep_baseline",
        );
        if !source_root.is_dir() {
            return Ok(());
        }
        let owner_xml = source_root
            .join("Reports")
            .join("ДосьеКонтрагента")
            .join("Templates")
            .join("ФинансовыйАнализ.xml");
        let template_xml = source_root
            .join("Reports")
            .join("ДосьеКонтрагента")
            .join("Templates")
            .join("ФинансовыйАнализ")
            .join("Ext")
            .join("Template.xml");
        live_compare_native_and_packed_spreadsheet_template(
            &source_root,
            &owner_xml,
            &template_xml,
        )?;
        Ok(())
    }

    #[test]
    fn prepares_html_template_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-html-template-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let template_xml = root.join("CommonTemplates").join("Web.xml");
        let body_path = root
            .join("CommonTemplates")
            .join("Web")
            .join("Ext")
            .join("Template.xml");
        let page_path = body_path.with_extension("").join("index.html");
        fs::create_dir_all(page_path.parent().unwrap()).unwrap();
        fs::write(&template_xml, b"<CommonTemplate/>").unwrap();
        fs::write(&body_path, sample_html_template_xml()).unwrap();
        fs::write(&page_path, b"<html><body>hello</body></html>").unwrap();
        let properties = test_simple_metadata_properties(
            "CommonTemplate",
            "dddddddd-dddd-4ddd-dddd-dddddddddddd",
            "Web",
        );

        let rows = super::prepare_html_template_body_row(
            &test_sql(),
            "missing-database",
            &template_xml,
            &properties,
            None,
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "dddddddd-dddd-4ddd-dddd-dddddddddddd.0");
        assert_eq!(rows[0].path, body_path);
        let expected = pack_help_blob_from_parts(
            &[(
                "index".to_string(),
                b"<html><body>hello</body></html>".to_vec(),
            )],
            &[],
        )
        .unwrap();
        assert_eq!(rows[0].blob, expected.blob);
        assert_eq!(rows[0].blob_sha256, hex_sha256(&rows[0].blob));
    }

    #[test]
    fn prepares_style_body_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-style-body-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let style_xml = root.join("Styles").join("Main.xml");
        let body_path = root
            .join("Styles")
            .join("Main")
            .join("Ext")
            .join("Style.xml");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::write(&style_xml, b"<Style/>").unwrap();
        fs::write(&body_path, sample_style_body_xml()).unwrap();
        let properties = test_simple_metadata_properties(
            "Style",
            "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee",
            "Main",
        );
        let source = MetadataSourceContext::new(root.clone());

        let rows = super::prepare_style_body_row(
            &test_sql(),
            "missing-database",
            &style_xml,
            &properties,
            Some(&source),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee.0");
        assert_eq!(rows[0].path, body_path);
        let expected =
            pack_style_body_blob_from_xml(sample_style_body_xml(), Some(&source)).unwrap();
        assert_eq!(rows[0].blob, expected.blob);
        assert_eq!(rows[0].blob_sha256, hex_sha256(&rows[0].blob));
    }

    #[test]
    fn prepares_common_picture_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-common-picture-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let picture_xml = root.join("CommonPictures").join("Logo.xml");
        let picture_body = root
            .join("CommonPictures")
            .join("Logo")
            .join("Ext")
            .join("Picture.xml");
        let picture_file = picture_body.with_extension("").join("logo.png");
        fs::create_dir_all(picture_file.parent().unwrap()).unwrap();
        fs::write(&picture_xml, b"<CommonPicture/>").unwrap();
        fs::write(&picture_body, sample_ext_picture_xml("logo.png")).unwrap();
        fs::write(&picture_file, b"PNG").unwrap();
        let properties = test_simple_metadata_properties(
            "CommonPicture",
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
            "Logo",
        );

        let rows = super::prepare_common_picture_body_row(
            &test_sql(),
            "missing-database",
            &picture_xml,
            &properties,
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.0");
        assert_eq!(rows[0].path, picture_body);
        assert_eq!(
            raw_deflated_first_base64_payload_sha256(&rows[0].blob).unwrap(),
            hex_sha256(b"PNG")
        );
    }

    #[test]
    fn prepares_exchange_plan_content_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-exchange-plan-content-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let exchange_xml = root.join("ExchangePlans").join("Sync.xml");
        let content_path = root
            .join("ExchangePlans")
            .join("Sync")
            .join("Ext")
            .join("Content.xml");
        fs::create_dir_all(content_path.parent().unwrap()).unwrap();
        fs::create_dir_all(root.join("Catalogs")).unwrap();
        fs::create_dir_all(root.join("InformationRegisters")).unwrap();
        fs::write(&exchange_xml, b"<ExchangePlan/>").unwrap();
        fs::write(
            root.join("Catalogs/Customers.xml"),
            br#"<MetaDataObject><Catalog uuid="bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb"><Properties><Name>Customers</Name></Properties></Catalog></MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            root.join("InformationRegisters/Prices.xml"),
            br#"<MetaDataObject><InformationRegister uuid="cccccccc-cccc-4ccc-cccc-cccccccccccc"><Properties><Name>Prices</Name></Properties></InformationRegister></MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            &content_path,
            br#"<ExchangePlanContent xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" version="2.20">
	<Item>
		<Metadata>Catalog.Customers</Metadata>
		<AutoRecord>Deny</AutoRecord>
	</Item>
	<Item>
		<Metadata>InformationRegister.Prices</Metadata>
		<AutoRecord>Auto</AutoRecord>
	</Item>
</ExchangePlanContent>
"#,
        )
        .unwrap();
        let properties = test_simple_metadata_properties(
            "ExchangePlan",
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
            "Sync",
        );
        let source = MetadataSourceContext::new(root.clone());

        let rows = super::prepare_exchange_plan_content_body_row(
            &test_sql(),
            "missing-database",
            &exchange_xml,
            &properties,
            Some(&source),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.1");
        assert_eq!(rows[0].path, content_path);
        assert_eq!(
            raw_deflated_plain_sha256(&rows[0].blob).unwrap(),
            hex_sha256(
                "\u{feff}{2,2,bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb,0,cccccccc-cccc-4ccc-cccc-cccccccccccc,2,0}"
                    .as_bytes()
            )
        );
    }

    #[test]
    fn prepares_scheduled_job_schedule_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-scheduled-job-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let job_xml = root.join("ScheduledJobs").join("LoadRates.xml");
        let body_path = root
            .join("ScheduledJobs")
            .join("LoadRates")
            .join("Ext")
            .join("Schedule.xml");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::write(&job_xml, b"<ScheduledJob/>").unwrap();
        fs::write(&body_path, sample_schedule_xml()).unwrap();
        let properties = test_simple_metadata_properties(
            "ScheduledJob",
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
            "LoadRates",
        );

        let rows = super::prepare_scheduled_job_body_row(
            &test_sql(),
            "missing-database",
            &job_xml,
            &properties,
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.0");
        assert_eq!(rows[0].path, body_path);
        assert_eq!(
            raw_deflated_plain_sha256(&rows[0].blob).unwrap(),
            hex_sha256(
                "\u{feff}{00010101000000,00010101000000,00010101080000,00010101170000,00010101000000,0,60,0,2,6,7,0,1,12,1,2,3,4,5,6,7,8,9,10,11,12,1,0,0}"
                    .as_bytes(),
            )
        );
    }

    #[test]
    fn reports_configuration_picture_body_as_currently_base_free() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-configuration-picture-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let configuration_xml = root.join("Configuration.xml");
        let splash_xml = root.join("Ext").join("Splash.xml");
        let splash_file = root.join("Ext").join("Splash").join("splash.png");
        fs::create_dir_all(splash_file.parent().unwrap()).unwrap();
        fs::write(
            &configuration_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <Configuration uuid="ffffffff-ffff-4fff-ffff-ffffffffffff">
    <Properties><Name>Main</Name></Properties>
  </Configuration>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(&splash_xml, sample_ext_picture_xml("splash.png")).unwrap();
        fs::write(&splash_file, b"SPLASH").unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&configuration_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| {
                row.row_kind == "configuration_picture_body"
                    && row.config_file_name == "ffffffff-ffff-4fff-ffff-ffffffffffff.2"
            })
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(row.source_path, "Ext/Splash.xml");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("without reading the active Config row"));
    }

    #[test]
    fn prepares_configuration_picture_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-configuration-picture-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let body_path = root.join("Ext").join("Splash.xml");
        let picture_file = body_path.with_extension("").join("splash.png");
        fs::create_dir_all(picture_file.parent().unwrap()).unwrap();
        fs::write(&body_path, sample_ext_picture_xml("splash.png")).unwrap();
        fs::write(&picture_file, b"SPLASH").unwrap();
        let properties = test_simple_metadata_properties(
            "Configuration",
            "ffffffff-ffff-4fff-ffff-ffffffffffff",
            "Main",
        );

        let rows = super::prepare_configuration_ext_picture_body_row(
            &test_sql(),
            "missing-database",
            &properties,
            body_path.clone(),
            "2",
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "ffffffff-ffff-4fff-ffff-ffffffffffff.2");
        assert_eq!(rows[0].path, body_path);
        assert_eq!(
            raw_deflated_first_base64_payload_sha256(&rows[0].blob).unwrap(),
            hex_sha256(b"SPLASH")
        );
    }

    #[test]
    fn reports_main_section_picture_body_as_currently_base_free() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-main-section-picture-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let configuration_xml = root.join("Configuration.xml");
        let body_path = root.join("Ext").join("MainSectionPicture.xml");
        let picture_file = body_path.with_extension("").join("main.png");
        fs::create_dir_all(picture_file.parent().unwrap()).unwrap();
        fs::write(
            &configuration_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <Configuration uuid="ffffffff-ffff-4fff-ffff-ffffffffffff">
    <Properties><Name>Main</Name></Properties>
  </Configuration>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(&body_path, sample_ext_picture_xml("main.png")).unwrap();
        fs::write(&picture_file, b"MAIN-SECTION").unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&configuration_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| {
                row.row_kind == "configuration_picture_body"
                    && row.config_file_name == "ffffffff-ffff-4fff-ffff-ffffffffffff.c"
            })
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(row.source_path, "Ext/MainSectionPicture.xml");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("without reading the active Config row"));
    }

    #[test]
    fn prepares_extension_logo_from_source_zip_under_the_module_group() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-extension-logo-no-base-{}",
            uuid::Uuid::new_v4()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let body_path = root.join("Ext/Logo.xml");
        let picture_file = body_path.with_extension("").join("Picture.zip");
        fs::create_dir_all(picture_file.parent().unwrap()).unwrap();
        let configuration = root.join("Configuration.xml");
        fs::write(&configuration,br#"<MetaDataObject><Configuration><InternalInfo><xr:ContainedObject><xr:ClassId>9cd510cd-abfc-11d4-9434-004095e12fc7</xr:ClassId><xr:ObjectId>aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa</xr:ObjectId></xr:ContainedObject></InternalInfo></Configuration></MetaDataObject>"#).unwrap();
        fs::write(&body_path, sample_ext_picture_xml("Picture.zip")).unwrap();
        fs::write(&picture_file, b"ZIP-SOURCE-PAYLOAD").unwrap();
        let properties = test_simple_metadata_properties(
            "Configuration",
            "ffffffff-ffff-4fff-ffff-ffffffffffff",
            "Main",
        );
        let rows = super::prepare_configuration_asset_body_rows(
            &test_sql(),
            "missing-database",
            &configuration,
            &properties,
            None,
            &test_compile_axes(),
        )
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.1");
        assert_eq!(
            raw_deflated_first_base64_payload_sha256(&rows[0].blob).unwrap(),
            hex_sha256(b"ZIP-SOURCE-PAYLOAD")
        );
    }

    #[test]
    fn prepares_main_section_picture_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-main-section-picture-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let body_path = root.join("Ext").join("MainSectionPicture.xml");
        let picture_file = body_path.with_extension("").join("main.png");
        fs::create_dir_all(picture_file.parent().unwrap()).unwrap();
        fs::write(&body_path, sample_ext_picture_xml("main.png")).unwrap();
        fs::write(&picture_file, b"MAIN-SECTION").unwrap();
        let properties = test_simple_metadata_properties(
            "Configuration",
            "ffffffff-ffff-4fff-ffff-ffffffffffff",
            "Main",
        );

        let rows = super::prepare_configuration_asset_body_rows(
            &test_sql(),
            "missing-database",
            &root.join("Configuration.xml"),
            &properties,
            None,
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "ffffffff-ffff-4fff-ffff-ffffffffffff.c");
        assert_eq!(rows[0].path, body_path);
        assert_eq!(
            raw_deflated_first_base64_payload_sha256(&rows[0].blob).unwrap(),
            hex_sha256(b"MAIN-SECTION")
        );
    }

    #[test]
    fn reports_configuration_binary_body_as_currently_base_free() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-configuration-binary-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let configuration_xml = root.join("Configuration.xml");
        let ext = root.join("Ext");
        fs::create_dir_all(&ext).unwrap();
        fs::write(
            &configuration_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <Configuration uuid="ffffffff-ffff-4fff-ffff-ffffffffffff">
    <Properties><Name>Main</Name></Properties>
  </Configuration>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(ext.join("ParentConfigurations.bin"), b"parent-configs").unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&configuration_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "configuration_binary_body")
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(
            row.config_file_name,
            "ffffffff-ffff-4fff-ffff-ffffffffffff.4"
        );
        assert_eq!(row.source_path, "Ext/ParentConfigurations.bin");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("inflated raw-deflated source bytes"));
        assert!(row.reason.contains("without reading the active Config row"));
    }

    #[test]
    fn supplier_import_rejects_ambiguous_or_incomplete_records() {
        let a = "11111111-1111-4111-8111-111111111111";
        let b = "22222222-2222-4222-8222-222222222222";
        for (id, name, count) in [
            (a, "Second", 0),
            (b, "FIRST", 0),
            (b, "../Other", 0),
            (b, "Second", 1),
        ] {
            let list = format!(
                r#"{{6,0,2,{a},0,{b},"1","A","First",0,{id},0,{a},"2","B","{name}",{count}}}"#
            );
            let error = super::parse_parent_configuration_list(list.as_bytes()).unwrap_err();
            assert!(
                error.to_string().contains("invalid or ambiguous supplier"),
                "{error}"
            );
        }
    }

    #[test]
    fn prepares_parent_configurations_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-parent-configurations-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let configuration_xml = root.join("Configuration.xml");
        let body_path = root.join("Ext").join("ParentConfigurations.bin");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        let body = b"parent-configs";
        fs::write(&body_path, body).unwrap();
        let properties = test_simple_metadata_properties(
            "Configuration",
            "ffffffff-ffff-4fff-ffff-ffffffffffff",
            "Main",
        );

        let rows = super::prepare_configuration_asset_body_rows(
            &test_sql(),
            "missing-database",
            &configuration_xml,
            &properties,
            None,
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "ffffffff-ffff-4fff-ffff-ffffffffffff.4");
        assert_eq!(rows[0].path, body_path);
        assert_ne!(rows[0].blob, body);
        assert_eq!(
            raw_deflated_plain_sha256(&rows[0].blob).unwrap(),
            hex_sha256(body)
        );
    }

    const HOME_PAGE_WORK_AREA_XML: &[u8] = b"\xef\xbb\xbf<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<HomePageWorkArea xmlns=\"http://v8.1c.ru/8.3/xcf/extrnprops\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n\t<WorkingAreaTemplate>TwoColumnsVariableWidth</WorkingAreaTemplate>\r\n\t<LeftColumn>\r\n\t\t<Item>\r\n\t\t\t<Form>0c03f54c-e251-4dc9-85cb-f1c23b377597</Form>\r\n\t\t\t<Height>10</Height>\r\n\t\t\t<Visibility>\r\n\t\t\t\t<xr:Common>true</xr:Common>\r\n\t\t\t</Visibility>\r\n\t\t</Item>\r\n\t</LeftColumn>\r\n\t<RightColumn>\r\n\t</RightColumn>\r\n</HomePageWorkArea>";

    #[test]
    fn reports_home_page_work_area_body_as_currently_base_free() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-home-page-work-area-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let configuration_xml = root.join("Configuration.xml");
        let ext = root.join("Ext");
        fs::create_dir_all(&ext).unwrap();
        fs::write(
            &configuration_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <Configuration uuid="ffffffff-ffff-4fff-ffff-ffffffffffff">
    <Properties><Name>Main</Name></Properties>
  </Configuration>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(ext.join("HomePageWorkArea.xml"), HOME_PAGE_WORK_AREA_XML).unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&configuration_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "configuration_home_page_work_area_body")
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(
            row.config_file_name,
            "ffffffff-ffff-4fff-ffff-ffffffffffff.8"
        );
        assert_eq!(row.source_path, "Ext/HomePageWorkArea.xml");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("HomePageWorkArea.xml"));
        assert!(row.reason.contains("without reading the active Config row"));
    }

    #[test]
    fn compiles_home_page_work_area_to_the_stored_brace_text() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-home-page-work-area-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let body_path = root.join("Ext").join("HomePageWorkArea.xml");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::write(&body_path, HOME_PAGE_WORK_AREA_XML).unwrap();
        let properties = test_simple_metadata_properties(
            "Configuration",
            "ffffffff-ffff-4fff-ffff-ffffffffffff",
            "Main",
        );

        let rows = super::prepare_configuration_interface_asset_body_row(
            &properties,
            body_path.clone(),
            "8",
            super::InterfaceAssetSource::HomePageWorkArea,
            "HomePageWorkArea",
            None,
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "ffffffff-ffff-4fff-ffff-ffffffffffff.8");
        assert_eq!(rows[0].path, body_path);
        assert_eq!(
            raw_deflated_plain_sha256(&rows[0].blob).unwrap(),
            hex_sha256(
                b"\xef\xbb\xbf{1,2,1,\r\n{0,\r\n{0,0c03f54c-e251-4dc9-85cb-f1c23b377597},10,\r\n{0,\r\n{0,\r\n{\"B\",1},0}\r\n}\r\n},0,2}"
            )
        );
    }

    #[test]
    fn reports_raw_command_interface_body_as_currently_base_free() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-command-interface-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let subsystem_xml = root.join("Subsystems").join("Admin.xml");
        let subsystem_ext = root.join("Subsystems").join("Admin").join("Ext");
        fs::create_dir_all(&subsystem_ext).unwrap();
        fs::write(
            &subsystem_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <Subsystem uuid="eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee">
    <Properties><Name>Admin</Name></Properties>
  </Subsystem>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            subsystem_ext.join("CommandInterface.xml"),
            sample_raw_command_interface_xml(),
        )
        .unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&subsystem_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "command_interface_body")
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(
            row.config_file_name,
            "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee.1"
        );
        assert_eq!(row.source_path, "Subsystems/Admin/Ext/CommandInterface.xml");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("raw command references"));
    }

    #[test]
    fn prepares_raw_command_interface_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-command-interface-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let subsystem_xml = root.join("Subsystems").join("Admin.xml");
        let body_path = root
            .join("Subsystems")
            .join("Admin")
            .join("Ext")
            .join("CommandInterface.xml");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::write(&subsystem_xml, b"<Subsystem/>").unwrap();
        fs::write(&body_path, sample_raw_command_interface_xml()).unwrap();
        let properties = test_simple_metadata_properties(
            "Subsystem",
            "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee",
            "Admin",
        );

        let rows = super::prepare_command_interface_body_row(
            &test_sql(),
            "missing-database",
            &subsystem_xml,
            &properties,
            None,
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee.1");
        assert_eq!(rows[0].path, body_path);
        assert_eq!(
            raw_deflated_plain_sha256(&rows[0].blob).unwrap(),
            hex_sha256(
                b"\xef\xbb\xbf{7,1,1,\r\n{100,aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa},\r\n{0,\r\n{0,\r\n{\"B\",1},0}\r\n},0,0,0,0,0}"
            )
        );
    }

    #[test]
    fn prepares_common_command_raw_command_interface_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-common-command-interface-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let common_command_xml = root.join("CommonCommands").join("Offline.xml");
        let body_path = root
            .join("CommonCommands")
            .join("Offline")
            .join("Ext")
            .join("CommandInterface.xml");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::write(&common_command_xml, b"<CommonCommand/>").unwrap();
        fs::write(&body_path, sample_raw_command_interface_xml()).unwrap();
        let properties = test_simple_metadata_properties(
            "CommonCommand",
            "cccccccc-cccc-4ccc-cccc-cccccccccccc",
            "Offline",
        );

        let rows = super::prepare_command_interface_body_row(
            &test_sql(),
            "missing-database",
            &common_command_xml,
            &properties,
            None,
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "cccccccc-cccc-4ccc-cccc-cccccccccccc.0");
        assert_eq!(rows[0].path, body_path);
        assert_eq!(
            raw_deflated_plain_sha256(&rows[0].blob).unwrap(),
            hex_sha256(
                b"\xef\xbb\xbf{7,1,1,\r\n{100,aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa},\r\n{0,\r\n{0,\r\n{\"B\",1},0}\r\n},0,0,0,0,0}"
            )
        );
    }

    #[test]
    fn reports_configuration_raw_command_interface_body_as_currently_base_free() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-configuration-command-interface-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let configuration_xml = root.join("Configuration.xml");
        let ext = root.join("Ext");
        fs::create_dir_all(&ext).unwrap();
        fs::write(
            &configuration_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <Configuration uuid="ffffffff-ffff-4fff-ffff-ffffffffffff">
    <Properties><Name>Main</Name></Properties>
  </Configuration>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            ext.join("CommandInterface.xml"),
            sample_raw_command_interface_xml(),
        )
        .unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&configuration_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "configuration_command_interface_body")
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(
            row.config_file_name,
            "ffffffff-ffff-4fff-ffff-ffffffffffff.a"
        );
        assert_eq!(row.source_path, "Ext/CommandInterface.xml");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("raw command references"));
    }

    #[test]
    fn prepares_configuration_raw_command_interface_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-configuration-command-interface-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let body_path = root.join("Ext").join("CommandInterface.xml");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::write(&body_path, sample_raw_command_interface_xml()).unwrap();
        let properties = test_simple_metadata_properties(
            "Configuration",
            "ffffffff-ffff-4fff-ffff-ffffffffffff",
            "Main",
        );

        let rows = super::prepare_configuration_command_interface_body_row(
            &test_sql(),
            "missing-database",
            &properties,
            body_path.clone(),
            "a",
            None,
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "ffffffff-ffff-4fff-ffff-ffffffffffff.a");
        assert_eq!(rows[0].path, body_path);
        assert_eq!(
            raw_deflated_plain_sha256(&rows[0].blob).unwrap(),
            hex_sha256(
                b"\xef\xbb\xbf{7,1,1,\r\n{100,aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa},\r\n{0,\r\n{0,\r\n{\"B\",1},0}\r\n},0,0,0,0,0}"
            )
        );
    }

    #[test]
    fn reports_configuration_raw_main_section_command_interface_body_as_currently_base_free() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-configuration-main-section-command-interface-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let configuration_xml = root.join("Configuration.xml");
        let ext = root.join("Ext");
        fs::create_dir_all(&ext).unwrap();
        fs::write(
            &configuration_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <Configuration uuid="ffffffff-ffff-4fff-ffff-ffffffffffff">
    <Properties><Name>Main</Name></Properties>
  </Configuration>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            ext.join("MainSectionCommandInterface.xml"),
            sample_raw_command_interface_xml(),
        )
        .unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&configuration_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| {
                row.row_kind == "configuration_command_interface_body"
                    && row.source_path == "Ext/MainSectionCommandInterface.xml"
            })
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(
            row.config_file_name,
            "ffffffff-ffff-4fff-ffff-ffffffffffff.9"
        );
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("raw command references"));
    }

    #[test]
    fn prepares_configuration_raw_main_section_command_interface_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-configuration-main-section-command-interface-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let body_path = root.join("Ext").join("MainSectionCommandInterface.xml");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::write(&body_path, sample_raw_command_interface_xml()).unwrap();
        let properties = test_simple_metadata_properties(
            "Configuration",
            "ffffffff-ffff-4fff-ffff-ffffffffffff",
            "Main",
        );

        let rows = super::prepare_configuration_command_interface_body_row(
            &test_sql(),
            "missing-database",
            &properties,
            body_path.clone(),
            "9",
            None,
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "ffffffff-ffff-4fff-ffff-ffffffffffff.9");
        assert_eq!(rows[0].path, body_path);
        assert_eq!(
            raw_deflated_plain_sha256(&rows[0].blob).unwrap(),
            hex_sha256(
                b"\xef\xbb\xbf{7,1,1,\r\n{100,aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa},\r\n{0,\r\n{0,\r\n{\"B\",1},0}\r\n},0,0,0,0,0}"
            )
        );
    }

    const CLIENT_APPLICATION_INTERFACE_XML: &[u8] = b"\xef\xbb\xbf<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<ClientApplicationInterface xmlns=\"http://v8.1c.ru/8.2/managed-application/core\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:type=\"InterfaceLayouter\">\r\n\t<panelDef id=\"b553047f-c9aa-4157-978d-448ecad24248\"/>\r\n\t<panelDef id=\"8e10648b-f52d-4ec2-b4dd-87de33778d95\"/>\r\n</ClientApplicationInterface>";

    #[test]
    fn reports_client_application_interface_body_as_base_free() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-configuration-client-interface-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let configuration_xml = root.join("Configuration.xml");
        let ext = root.join("Ext");
        fs::create_dir_all(&ext).unwrap();
        fs::write(
            &configuration_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <Configuration uuid="ffffffff-ffff-4fff-ffff-ffffffffffff">
    <Properties><Name>Main</Name></Properties>
  </Configuration>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            ext.join("ClientApplicationInterface.xml"),
            CLIENT_APPLICATION_INTERFACE_XML,
        )
        .unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&configuration_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| {
                row.row_kind == "configuration_client_application_interface_body"
                    && row.config_file_name == "ffffffff-ffff-4fff-ffff-ffffffffffff.b"
            })
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(row.source_path, "Ext/ClientApplicationInterface.xml");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("without reading the active Config row"));
    }

    #[test]
    fn compiles_client_application_interface_to_the_stored_brace_text() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-configuration-client-interface-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let body_path = root.join("Ext").join("ClientApplicationInterface.xml");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        fs::write(&body_path, CLIENT_APPLICATION_INTERFACE_XML).unwrap();
        let properties = test_simple_metadata_properties(
            "Configuration",
            "ffffffff-ffff-4fff-ffff-ffffffffffff",
            "Main",
        );

        let rows = super::prepare_configuration_interface_asset_body_row(
            &properties,
            body_path.clone(),
            "b",
            super::InterfaceAssetSource::ClientApplicationInterface,
            "ClientApplicationInterface",
            None,
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "ffffffff-ffff-4fff-ffff-ffffffffffff.b");
        assert_eq!(
            raw_deflated_plain_sha256(&rows[0].blob).unwrap(),
            hex_sha256(
                b"\xef\xbb\xbf{1,\r\n{0,1,\r\n{0,0}\r\n},\r\n{0,2,\r\n{0,0}\r\n},\r\n{0,3,\r\n{0,0}\r\n},\r\n{0,4,\r\n{0,0}\r\n},2,\r\n{b553047f-c9aa-4157-978d-448ecad24248,0},1,\r\n{8e10648b-f52d-4ec2-b4dd-87de33778d95,1,\"\"},0}"
            )
        );
    }

    #[test]
    fn reports_mobile_client_signature_body_as_currently_base_free() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-mobile-client-signature-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let configuration_xml = root.join("Configuration.xml");
        let ext = root.join("Ext");
        fs::create_dir_all(&ext).unwrap();
        fs::write(
            &configuration_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <Configuration uuid="ffffffff-ffff-4fff-ffff-ffffffffffff">
    <Properties><Name>Main</Name></Properties>
  </Configuration>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            ext.join("MobileClientSignature.bin"),
            b"{2,\"\",\"\",{0},0}",
        )
        .unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&configuration_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| {
                row.row_kind == "configuration_raw_body"
                    && row.config_file_name == "ffffffff-ffff-4fff-ffff-ffffffffffff.10"
            })
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(row.source_path, "Ext/MobileClientSignature.bin");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("without reading the active Config row"));
    }

    #[test]
    fn prepares_mobile_client_signature_without_fetching_base_blob() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-mobile-client-signature-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let body_path = root.join("Ext").join("MobileClientSignature.bin");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        let body = b"{2,\"\",\"\",{0},0}";
        fs::write(&body_path, body).unwrap();
        let properties = test_simple_metadata_properties(
            "Configuration",
            "ffffffff-ffff-4fff-ffff-ffffffffffff",
            "Main",
        );

        let rows = super::prepare_configuration_raw_deflated_body_row(
            &test_sql(),
            "missing-database",
            &properties,
            body_path.clone(),
            "10",
            "MobileClientSignature",
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "ffffffff-ffff-4fff-ffff-ffffffffffff.10");
        assert_eq!(rows[0].path, body_path);
        assert_eq!(
            raw_deflated_plain_sha256(&rows[0].blob).unwrap(),
            hex_sha256(body)
        );
    }

    #[test]
    fn reports_standalone_configuration_content_body_as_currently_base_free() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-standalone-content-readiness-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let configuration_xml = root.join("Configuration.xml");
        let ext = root.join("Ext");
        fs::create_dir_all(&ext).unwrap();
        fs::write(
            &configuration_xml,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <Configuration uuid="ffffffff-ffff-4fff-ffff-ffffffffffff">
    <Properties><Name>Main</Name></Properties>
  </Configuration>
</MetaDataObject>"#,
        )
        .unwrap();
        fs::write(
            ext.join("StandaloneConfigurationContent.bin"),
            br#"<StandaloneContent version="2.21"/>"#,
        )
        .unwrap();

        let report = super::source_bootstrap_readiness_report(
            &root,
            std::slice::from_ref(&configuration_xml),
            &[],
        )
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.row_kind == "configuration_standalone_content_body")
            .unwrap();

        assert_eq!(row.generation, "can_generate_without_base_blob");
        assert_eq!(
            row.config_file_name,
            "ffffffff-ffff-4fff-ffff-ffffffffffff.f"
        );
        assert_eq!(row.source_path, "Ext/StandaloneConfigurationContent.bin");
        assert!(!row.current_staging_fetches_base_blob);
        assert!(row.reason.contains("without reading the active Config row"));
    }

    #[test]
    fn compiles_standalone_configuration_content_to_the_stored_brace_text() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-standalone-content-no-fetch-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let body_path = root.join("Ext").join("StandaloneConfigurationContent.bin");
        fs::create_dir_all(body_path.parent().unwrap()).unwrap();
        // Even an empty document ending on a line break gets the platform's
        // full exchange defaults when imported from XML.
        let body = b"\xef\xbb\xbf<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<StandaloneContent xmlns=\"http://v8.1c.ru/8.3/xcf/extrnprops\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n</StandaloneContent>\r\n";
        fs::write(&body_path, body).unwrap();
        let properties = test_simple_metadata_properties(
            "Configuration",
            "ffffffff-ffff-4fff-ffff-ffffffffffff",
            "Main",
        );

        let rows = super::prepare_configuration_interface_asset_body_row(
            &properties,
            body_path.clone(),
            "f",
            super::InterfaceAssetSource::StandaloneContent,
            "StandaloneConfigurationContent",
            None,
            &test_compile_axes(),
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body_id, "ffffffff-ffff-4fff-ffff-ffffffffffff.f");
        assert_eq!(rows[0].path, body_path);
        assert_eq!(
            raw_deflated_plain_sha256(&rows[0].blob).unwrap(),
            hex_sha256(
                b"\xef\xbb\xbf{2,0,0,0,00000000-0000-0000-0000-000000000000,1,300,1000,0,0}"
            )
        );
    }

    #[test]
    fn infers_command_interface_body_path_and_suffix() {
        assert_eq!(
            super::infer_command_interface_body_path(
                native_path(r"Subsystems\Admin.xml").as_path(),
                "Subsystem"
            ),
            native_path(r"Subsystems\Admin\Ext\CommandInterface.xml")
        );
        assert_eq!(
            super::command_interface_body_suffix("CommonCommand"),
            Some("0")
        );
        assert_eq!(super::command_interface_body_suffix("Subsystem"), Some("1"));
        assert_eq!(super::command_interface_body_suffix("Catalog"), None);
    }

    #[test]
    fn infers_exchange_plan_content_body_path() {
        assert_eq!(
            super::infer_exchange_plan_content_body_path(
                native_path(r"ExchangePlans\Sync.xml").as_path()
            ),
            native_path(r"ExchangePlans\Sync\Ext\Content.xml")
        );
    }

    #[test]
    fn infers_predefined_data_body_path_and_suffix() {
        assert_eq!(
            super::infer_predefined_data_body_path(native_path(r"Catalogs\Products.xml").as_path()),
            native_path(r"Catalogs\Products\Ext\Predefined.xml")
        );
        assert_eq!(super::predefined_data_body_suffix("Catalog"), Some("1c"));
        assert_eq!(
            super::predefined_data_body_suffix("ChartOfCharacteristicTypes"),
            Some("7")
        );
        assert_eq!(super::predefined_data_body_suffix("Document"), None);
    }

    #[test]
    fn infers_business_process_flowchart_body_path() {
        assert_eq!(
            super::infer_business_process_flowchart_body_path(
                native_path(r"BusinessProcesses\Approval.xml").as_path()
            ),
            native_path(r"BusinessProcesses\Approval\Ext\Flowchart.xml")
        );
    }

    #[test]
    fn finds_nested_command_module_sources_from_owner_xml() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-nested-command-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let xml_path = root.join("DataProcessors/Scanning.xml");
        let module_path =
            root.join("DataProcessors/Scanning/Commands/ScanSheet/Ext/CommandModule.bsl");
        std::fs::create_dir_all(module_path.parent().unwrap()).unwrap();
        std::fs::write(&module_path, "Procedure Run()\nEndProcedure\n").unwrap();

        let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <DataProcessor uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
    <Properties>
      <Name>Scanning</Name>
    </Properties>
    <ChildObjects>
      <Command uuid="bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb">
        <Properties>
          <Name>ScanSheet</Name>
        </Properties>
      </Command>
    </ChildObjects>
  </DataProcessor>
</MetaDataObject>
"#;
        std::fs::create_dir_all(xml_path.parent().unwrap()).unwrap();
        std::fs::write(&xml_path, xml).unwrap();
        let properties = SimpleMetadataXmlProperties {
            kind: "DataProcessor".to_string(),
            uuid: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string(),
            name: "Scanning".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        };

        let sources = super::nested_command_module_sources(&xml_path, xml, &properties).unwrap();

        assert_eq!(
            sources,
            vec![super::NestedCommandModuleSource {
                command_id: "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb".to_string(),
                command_name: "ScanSheet".to_string(),
                body_path: module_path,
            }]
        );
    }

    #[test]
    fn parses_nested_command_ids_by_name() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
  <Task uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
    <ChildObjects>
      <Command uuid="BBBBBBBB-BBBB-4BBB-BBBB-BBBBBBBBBBBB">
        <Properties>
          <Name>ВсеЗадачи</Name>
        </Properties>
      </Command>
    </ChildObjects>
  </Task>
</MetaDataObject>
"#
        .as_bytes();

        let commands = super::parse_nested_command_ids_by_name(xml).unwrap();

        assert_eq!(
            commands.get("ВсеЗадачи").map(String::as_str),
            Some("bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb")
        );
    }

    #[test]
    fn infers_raw_deflated_template_body_paths() {
        assert_eq!(
            super::infer_raw_deflated_template_body_path(
                native_path(r"CommonTemplates\SharedText.xml").as_path(),
                "TextDocument"
            ),
            Some(native_path(r"CommonTemplates\SharedText\Ext\Template.txt"))
        );
        assert_eq!(
            super::infer_raw_deflated_template_body_path(
                native_path(r"DataProcessors\ImportData\Templates\Schema.xml").as_path(),
                "DataCompositionSchema"
            ),
            Some(native_path(
                r"DataProcessors\ImportData\Templates\Schema\Ext\Template.xml"
            ))
        );
        assert_eq!(
            super::infer_raw_deflated_template_body_path(
                native_path(r"CommonTemplates\ReportAppearance.xml").as_path(),
                "DataCompositionAppearanceTemplate"
            ),
            Some(native_path(
                r"CommonTemplates\ReportAppearance\Ext\Template.xml"
            ))
        );
        assert_eq!(
            super::infer_raw_deflated_template_body_path(
                native_path(r"DataProcessors\Routes\Templates\RouteSchema.xml").as_path(),
                "GraphicalSchema"
            ),
            Some(native_path(
                r"DataProcessors\Routes\Templates\RouteSchema\Ext\Template.xml"
            ))
        );
        assert_eq!(
            super::infer_raw_deflated_template_body_path(
                native_path(r"CommonTemplates\Table.xml").as_path(),
                "SpreadsheetDocument"
            ),
            None
        );
        assert_eq!(
            super::infer_spreadsheet_template_body_path(
                native_path(r"CommonTemplates\Table.xml").as_path()
            ),
            native_path(r"CommonTemplates\Table\Ext\Template.xml")
        );
        assert_eq!(
            super::infer_binary_template_body_path(
                native_path(r"CommonTemplates\Archive.xml").as_path()
            ),
            native_path(r"CommonTemplates\Archive\Ext\Template.bin")
        );
        assert_eq!(
            super::infer_html_template_body_path(
                native_path(r"Catalogs\Products\Templates\Description.xml").as_path()
            ),
            native_path(r"Catalogs\Products\Templates\Description\Ext\Template.xml")
        );
    }

    #[test]
    fn defaults_stage_script_path_with_sanitized_parts() {
        let path = super::default_stage_script_path("Test Db]", "common modules/2");

        assert_eq!(
            path,
            PathBuf::from(r"C:\temp\ibcmd-rs\stage_Test_Db__common_modules_2.sql")
        );
    }

    #[test]
    fn sanitizes_file_parts_for_paths() {
        assert_eq!(
            super::sanitize_file_part("Db name[]/2026"),
            "Db_name___2026"
        );
        assert_eq!(super::sanitize_file_part("safe-name_1"), "safe-name_1");
    }

    #[test]
    fn derives_sibling_path_from_source_parent() {
        let path = super::sibling_path(r"C:\temp\source\db.mdf", "target.mdf").unwrap();

        assert_eq!(path, r"C:\temp\source\target.mdf");
        assert_eq!(
            super::sibling_path("/var/opt/mssql/data/db.mdf", "target.mdf").unwrap(),
            "/var/opt/mssql/data/target.mdf"
        );
        assert!(super::sibling_path("db.mdf", "target.mdf").is_err());
    }

    #[test]
    fn qualifies_table_names_with_database() {
        assert_eq!(
            super::qualified_table("Test Db]", "ConfigSave"),
            "[Test Db]]].dbo.[ConfigSave]"
        );
    }

    #[test]
    fn quotes_paths_for_sql_string_literals() {
        let path = PathBuf::from(r"C:\temp\O'Brien\backup.bak");

        assert_eq!(
            super::quote_string_path(&path),
            r"C:\temp\O''Brien\backup.bak"
        );
    }

    #[test]
    fn builds_metadata_object_stage_sql_with_expected_row_counts() {
        let prepared = vec![PreparedMetadataObjectStage {
            object_id: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string(),
            kind: "CommonPicture".to_string(),
            xml: PathBuf::from("CommonPictures/TestPicture.xml"),
            properties: SimpleMetadataXmlProperties {
                kind: "CommonPicture".to_string(),
                uuid: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string(),
                name: "TestPicture".to_string(),
                synonyms: Vec::new(),
                comment: String::new(),
            },
            metadata_plain_bytes: 12,
            metadata_blob: vec![0x01, 0x23, 0x45],
            metadata_blob_sha256: "deadbeef".to_string(),
            body_rows: Vec::new(),
        }];

        let sql = super::build_stage_metadata_objects_sql("TestDb", &prepared, &[0xAA, 0xBB]);

        assert!(sql.contains("USE [TestDb];"));
        assert!(sql.contains("IF @@ROWCOUNT <> 2 THROW 54000"));
        assert!(sql.contains("N'aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa'"));
        assert!(sql.contains("0x012345"));
        assert!(sql.contains("0xAABB"));
        assert!(sql.contains("IF (SELECT COUNT_BIG(*) FROM ConfigSave) <> 4"));
    }

    #[test]
    fn builds_metadata_object_stage_sql_with_body_rows() {
        let prepared = vec![PreparedMetadataObjectStage {
            object_id: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string(),
            kind: "Style".to_string(),
            xml: PathBuf::from("Styles/Main.xml"),
            properties: SimpleMetadataXmlProperties {
                kind: "Style".to_string(),
                uuid: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string(),
                name: "Main".to_string(),
                synonyms: Vec::new(),
                comment: String::new(),
            },
            metadata_plain_bytes: 12,
            metadata_blob: vec![0x01, 0x23, 0x45],
            metadata_blob_sha256: "deadbeef".to_string(),
            body_rows: vec![PreparedMetadataBodyStage {
                body_id: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.0".to_string(),
                path: PathBuf::from("Styles/Main/Ext/Style.xml"),
                blob: vec![0xAA, 0xBB, 0xCC],
                blob_sha256: "feedface".to_string(),
            }],
        }];

        let sql = super::build_stage_metadata_objects_sql("TestDb", &prepared, &[0xDD, 0xEE]);

        assert!(sql.contains("N'aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa'"));
        assert!(sql.contains("N'aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.0'"));
        assert!(sql.contains("0x012345"));
        assert!(sql.contains("0xAABBCC"));
        assert!(sql.contains("DECLARE @metadata_body_blob_0_0 varbinary(max) = 0xAABBCC;"));
        assert!(sql.contains("DECLARE @metadata_body_rows_0_0 int = @@ROWCOUNT"));
        assert!(sql.contains("VALUES (N'aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.0', DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), 0, 3, @metadata_body_blob_0_0, 0);"));
        assert!(sql.contains("IF @metadata_body_rows_0_0 <> 1 THROW 54501"));
        assert_eq!(sql.matches("0xAABBCC").count(), 1);
        assert!(sql.contains("IF (SELECT COUNT_BIG(*) FROM ConfigSave) <> 5"));
    }

    #[test]
    fn builds_source_tree_stage_sql_with_metadata_body_rows() {
        let metadata = vec![PreparedMetadataObjectStage {
            object_id: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string(),
            kind: "Style".to_string(),
            xml: PathBuf::from("Styles/Main.xml"),
            properties: SimpleMetadataXmlProperties {
                kind: "Style".to_string(),
                uuid: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string(),
                name: "Main".to_string(),
                synonyms: Vec::new(),
                comment: String::new(),
            },
            metadata_plain_bytes: 12,
            metadata_blob: vec![0x01, 0x23, 0x45],
            metadata_blob_sha256: "deadbeef".to_string(),
            body_rows: vec![PreparedMetadataBodyStage {
                body_id: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.0".to_string(),
                path: PathBuf::from("Styles/Main/Ext/Style.xml"),
                blob: vec![0xAA, 0xBB, 0xCC],
                blob_sha256: "feedface".to_string(),
            }],
        }];

        let sql = super::build_stage_source_objects_sql(
            "TestDb",
            &metadata,
            &[],
            &[0xDD, 0xEE],
            super::StableStageRows::Copy,
            true,
            5,
        );

        assert!(sql.contains("N'aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.0'"));
        assert!(sql.contains("0xAABBCC"));
        assert!(sql.contains("DECLARE @metadata_body_rows_0_0 int = @@ROWCOUNT"));
        assert!(sql.contains("VALUES (N'aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.0', DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), 0, 3, @metadata_body_blob_0_0, 0);"));
        assert!(sql.contains("IF @metadata_body_rows_0_0 <> 1 THROW 55501"));
        assert!(sql.contains("IF (SELECT COUNT_BIG(*) FROM ConfigSave) <> 5"));
    }

    #[test]
    fn builds_source_tree_stage_sql_with_scheduled_job_schedule_body_row() {
        let metadata = vec![PreparedMetadataObjectStage {
            object_id: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string(),
            kind: "ScheduledJob".to_string(),
            xml: PathBuf::from("ScheduledJobs/LoadRates.xml"),
            properties: SimpleMetadataXmlProperties {
                kind: "ScheduledJob".to_string(),
                uuid: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string(),
                name: "LoadRates".to_string(),
                synonyms: Vec::new(),
                comment: String::new(),
            },
            metadata_plain_bytes: 12,
            metadata_blob: vec![0x01, 0x23, 0x45],
            metadata_blob_sha256: "deadbeef".to_string(),
            body_rows: vec![PreparedMetadataBodyStage {
                body_id: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.0".to_string(),
                path: PathBuf::from("ScheduledJobs/LoadRates/Ext/Schedule.xml"),
                blob: vec![0x10, 0x20, 0x30],
                blob_sha256: "feedface".to_string(),
            }],
        }];

        let sql = super::build_stage_source_objects_sql(
            "TestDb",
            &metadata,
            &[],
            &[0xDD, 0xEE],
            super::StableStageRows::Copy,
            true,
            5,
        );

        assert!(sql.contains("N'aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa'"));
        assert!(sql.contains("N'aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.0'"));
        assert!(sql.contains("0x102030"));
        assert!(sql.contains("DECLARE @metadata_body_rows_0_0 int = @@ROWCOUNT"));
        assert!(sql.contains("IF @metadata_body_rows_0_0 <> 1 THROW 55501"));
    }

    #[test]
    fn builds_metadata_object_stage_sql_with_multiple_objects() {
        let prepared = vec![
            PreparedMetadataObjectStage {
                object_id: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string(),
                kind: "CommonPicture".to_string(),
                xml: PathBuf::from("CommonPictures/TestPicture.xml"),
                properties: SimpleMetadataXmlProperties {
                    kind: "CommonPicture".to_string(),
                    uuid: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string(),
                    name: "TestPicture".to_string(),
                    synonyms: Vec::new(),
                    comment: String::new(),
                },
                metadata_plain_bytes: 12,
                metadata_blob: vec![0x01, 0x23, 0x45],
                metadata_blob_sha256: "deadbeef".to_string(),
                body_rows: Vec::new(),
            },
            PreparedMetadataObjectStage {
                object_id: "abababab-abab-4aba-baba-abababababab".to_string(),
                kind: "CommonAttribute".to_string(),
                xml: PathBuf::from(
                    "CommonAttributes/ОтредактированныеПредопределенныеРеквизиты.xml",
                ),
                properties: SimpleMetadataXmlProperties {
                    kind: "CommonAttribute".to_string(),
                    uuid: "abababab-abab-4aba-baba-abababababab".to_string(),
                    name: "ОтредактированныеПредопределенныеРеквизиты".to_string(),
                    synonyms: Vec::new(),
                    comment: String::new(),
                },
                metadata_plain_bytes: 14,
                metadata_blob: vec![0xAA, 0xBB, 0xCC],
                metadata_blob_sha256: "abad1dea".to_string(),
                body_rows: Vec::new(),
            },
            PreparedMetadataObjectStage {
                object_id: "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb".to_string(),
                kind: "CommonForm".to_string(),
                xml: PathBuf::from("CommonForms/ФормаОтчета.xml"),
                properties: SimpleMetadataXmlProperties {
                    kind: "CommonForm".to_string(),
                    uuid: "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb".to_string(),
                    name: "ФормаОтчета".to_string(),
                    synonyms: Vec::new(),
                    comment: String::new(),
                },
                metadata_plain_bytes: 10,
                metadata_blob: vec![0xAB, 0xCD],
                metadata_blob_sha256: "cafed00d".to_string(),
                body_rows: Vec::new(),
            },
            PreparedMetadataObjectStage {
                object_id: "cccccccc-cccc-4ccc-cccc-cccccccccccc".to_string(),
                kind: "CommonTemplate".to_string(),
                xml: PathBuf::from("CommonTemplates/СтруктураПодчиненности.xml"),
                properties: SimpleMetadataXmlProperties {
                    kind: "CommonTemplate".to_string(),
                    uuid: "cccccccc-cccc-4ccc-cccc-cccccccccccc".to_string(),
                    name: "СтруктураПодчиненности".to_string(),
                    synonyms: Vec::new(),
                    comment: String::new(),
                },
                metadata_plain_bytes: 8,
                metadata_blob: vec![0x11, 0x22, 0x33],
                metadata_blob_sha256: "f00dbabe".to_string(),
                body_rows: Vec::new(),
            },
            PreparedMetadataObjectStage {
                object_id: "dddddddd-dddd-4ddd-dddd-dddddddddddd".to_string(),
                kind: "CommonCommand".to_string(),
                xml: PathBuf::from("CommonCommands/АвтономнаяРабота.xml"),
                properties: SimpleMetadataXmlProperties {
                    kind: "CommonCommand".to_string(),
                    uuid: "dddddddd-dddd-4ddd-dddd-dddddddddddd".to_string(),
                    name: "АвтономнаяРабота".to_string(),
                    synonyms: Vec::new(),
                    comment: String::new(),
                },
                metadata_plain_bytes: 9,
                metadata_blob: vec![0x44, 0x55, 0x66],
                metadata_blob_sha256: "baadf00d".to_string(),
                body_rows: Vec::new(),
            },
            PreparedMetadataObjectStage {
                object_id: "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee".to_string(),
                kind: "CommandGroup".to_string(),
                xml: PathBuf::from("CommandGroups/Органайзер.xml"),
                properties: SimpleMetadataXmlProperties {
                    kind: "CommandGroup".to_string(),
                    uuid: "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee".to_string(),
                    name: "Органайзер".to_string(),
                    synonyms: Vec::new(),
                    comment: String::new(),
                },
                metadata_plain_bytes: 11,
                metadata_blob: vec![0x77, 0x88],
                metadata_blob_sha256: "facefeed".to_string(),
                body_rows: Vec::new(),
            },
            PreparedMetadataObjectStage {
                object_id: "ffffffff-ffff-4fff-ffff-ffffffffffff".to_string(),
                kind: "ReportObject".to_string(),
                xml: PathBuf::from("Reports/БизнесПроцессы.xml"),
                properties: SimpleMetadataXmlProperties {
                    kind: "ReportObject".to_string(),
                    uuid: "ffffffff-ffff-4fff-ffff-ffffffffffff".to_string(),
                    name: "БизнесПроцессы".to_string(),
                    synonyms: Vec::new(),
                    comment: String::new(),
                },
                metadata_plain_bytes: 13,
                metadata_blob: vec![0x99, 0xAA],
                metadata_blob_sha256: "decafbad".to_string(),
                body_rows: Vec::new(),
            },
            PreparedMetadataObjectStage {
                object_id: "99999999-9999-4999-9999-999999999999".to_string(),
                kind: "ExchangePlanObject".to_string(),
                xml: PathBuf::from("ExchangePlans/ОбновлениеИнформационнойБазы.xml"),
                properties: SimpleMetadataXmlProperties {
                    kind: "ExchangePlanObject".to_string(),
                    uuid: "99999999-9999-4999-9999-999999999999".to_string(),
                    name: "ОбновлениеИнформационнойБазы".to_string(),
                    synonyms: Vec::new(),
                    comment: String::new(),
                },
                metadata_plain_bytes: 15,
                metadata_blob: vec![0xDE, 0xAD, 0xBE, 0xEF],
                metadata_blob_sha256: "b16b00b5".to_string(),
                body_rows: Vec::new(),
            },
            PreparedMetadataObjectStage {
                object_id: "c39750ca-e33f-40c2-b830-119423d9a2ae".to_string(),
                kind: "Enum".to_string(),
                xml: PathBuf::from("Enums/ВариантыВажностиЗадачи.xml"),
                properties: SimpleMetadataXmlProperties {
                    kind: "Enum".to_string(),
                    uuid: "c39750ca-e33f-40c2-b830-119423d9a2ae".to_string(),
                    name: "ВариантыВажностиЗадачи".to_string(),
                    synonyms: Vec::new(),
                    comment: String::new(),
                },
                metadata_plain_bytes: 17,
                metadata_blob: vec![0xC3, 0x97, 0x50, 0xCA],
                metadata_blob_sha256: "0badc0de".to_string(),
                body_rows: Vec::new(),
            },
            PreparedMetadataObjectStage {
                object_id: "ad083c26-7461-4e94-b524-0174242fbd91".to_string(),
                kind: "ChartOfCharacteristicTypes".to_string(),
                xml: PathBuf::from("ChartsOfCharacteristicTypes/ОбъектыАдресацииЗадач.xml"),
                properties: SimpleMetadataXmlProperties {
                    kind: "ChartOfCharacteristicTypes".to_string(),
                    uuid: "ad083c26-7461-4e94-b524-0174242fbd91".to_string(),
                    name: "ОбъектыАдресацииЗадач".to_string(),
                    synonyms: Vec::new(),
                    comment: String::new(),
                },
                metadata_plain_bytes: 21,
                metadata_blob: vec![0x10, 0x20, 0x30, 0x40],
                metadata_blob_sha256: "c0ffee00".to_string(),
                body_rows: Vec::new(),
            },
        ];

        let sql = super::build_stage_metadata_objects_sql("TestDb", &prepared, &[0xAA, 0xBB]);

        assert!(sql.contains("IF @@ROWCOUNT <> 2 THROW 54000"));
        assert!(sql.contains("IF @@ROWCOUNT <> 1 THROW 54001"));
        assert!(sql.contains("IF @@ROWCOUNT <> 1 THROW 54002"));
        assert!(sql.contains("IF @@ROWCOUNT <> 1 THROW 54003"));
        assert!(sql.contains("IF @@ROWCOUNT <> 1 THROW 54004"));
        assert!(sql.contains("IF @@ROWCOUNT <> 1 THROW 54005"));
        assert!(sql.contains("IF @@ROWCOUNT <> 1 THROW 54006"));
        assert!(sql.contains("IF @@ROWCOUNT <> 1 THROW 54007"));
        assert!(sql.contains("IF @@ROWCOUNT <> 1 THROW 54008"));
        assert!(sql.contains("IF @@ROWCOUNT <> 1 THROW 54009"));
        assert!(sql.contains("0x012345"));
        assert!(sql.contains("0xAABBCC"));
        assert!(sql.contains("0xABCD"));
        assert!(sql.contains("0x112233"));
        assert!(sql.contains("0x445566"));
        assert!(sql.contains("0x7788"));
        assert!(sql.contains("0x99AA"));
        assert!(sql.contains("0xDEADBEEF"));
        assert!(sql.contains("0xC39750CA"));
        assert!(sql.contains("0x10203040"));
        assert!(sql.contains("0xAABB"));
        assert!(sql.contains("IF (SELECT COUNT_BIG(*) FROM ConfigSave) <> 13"));
    }

    #[test]
    fn builds_common_module_metadata_stage_sql_with_expected_row_counts() {
        let sql = super::build_stage_common_module_metadata_sql(
            "TestDb",
            "dddddddd-dddd-4ddd-dddd-dddddddddddd",
            &[0x10, 0x20, 0x30],
            &[0xAA, 0xBB],
        );

        assert!(sql.contains("USE [TestDb];"));
        assert!(sql.contains("IF @@ROWCOUNT <> 2 THROW 52000"));
        assert!(sql.contains("N'dddddddd-dddd-4ddd-dddd-dddddddddddd'"));
        assert!(sql.contains("0x102030"));
        assert!(sql.contains("0xAABB"));
        assert!(sql.contains("IF (SELECT COUNT_BIG(*) FROM ConfigSave) <> 4"));
    }

    #[test]
    fn builds_common_module_object_stage_sql_with_expected_row_counts() {
        let prepared = vec![PreparedCommonModuleObjectStage {
            module_id: "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb".to_string(),
            module_body_id: "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb.0".to_string(),
            has_module_body: true,
            xml: PathBuf::from("CommonModules/TestModule.xml"),
            text: PathBuf::from("CommonModules/TestModule/Ext/Module.bsl"),
            properties: CommonModuleProperties {
                uuid: "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb".to_string(),
                name: "TestModule".to_string(),
                synonyms: Vec::new(),
                comment: String::new(),
                global: true,
                client_managed_application: false,
                server: true,
                external_connection: false,
                client_ordinary_application: false,
                server_call: false,
                privileged: false,
                return_values_reuse: ReturnValuesReuse::DontUse,
            },
            metadata_plain_bytes: 14,
            metadata_blob: vec![0x10, 0x20],
            metadata_blob_sha256: "cafebabe".to_string(),
            text_bytes: 7,
            module_blob: vec![0xAA, 0xBB, 0xCC],
            module_blob_sha256: "feedface".to_string(),
        }];

        let sql = super::build_stage_common_module_objects_sql("TestDb", &prepared, &[0xCC, 0xDD]);

        assert!(sql.contains("USE [TestDb];"));
        assert!(sql.contains("IF @@ROWCOUNT <> 2 THROW 53000"));
        assert!(sql.contains("N'bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb'"));
        assert!(sql.contains("N'bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb.0'"));
        assert!(sql.contains("0x1020"));
        assert!(sql.contains("0xAABBCC"));
        assert!(sql.contains("0xCCDD"));
        assert!(sql.contains("IF (SELECT COUNT_BIG(*) FROM ConfigSave) <> 5"));
    }

    #[test]
    fn builds_common_module_object_stage_sql_with_multiple_modules() {
        let prepared = vec![
            PreparedCommonModuleObjectStage {
                module_id: "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb".to_string(),
                module_body_id: "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb.0".to_string(),
                has_module_body: true,
                xml: PathBuf::from("CommonModules/TestModule.xml"),
                text: PathBuf::from("CommonModules/TestModule/Ext/Module.bsl"),
                properties: CommonModuleProperties {
                    uuid: "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb".to_string(),
                    name: "TestModule".to_string(),
                    synonyms: Vec::new(),
                    comment: String::new(),
                    global: true,
                    client_managed_application: false,
                    server: true,
                    external_connection: false,
                    client_ordinary_application: false,
                    server_call: false,
                    privileged: false,
                    return_values_reuse: ReturnValuesReuse::DontUse,
                },
                metadata_plain_bytes: 14,
                metadata_blob: vec![0x10, 0x20],
                metadata_blob_sha256: "cafebabe".to_string(),
                text_bytes: 7,
                module_blob: vec![0xAA, 0xBB, 0xCC],
                module_blob_sha256: "feedface".to_string(),
            },
            PreparedCommonModuleObjectStage {
                module_id: "cccccccc-cccc-4ccc-cccc-cccccccccccc".to_string(),
                module_body_id: "cccccccc-cccc-4ccc-cccc-cccccccccccc.0".to_string(),
                has_module_body: true,
                xml: PathBuf::from("CommonModules/Batch.xml"),
                text: PathBuf::from("CommonModules/Batch/Ext/Module.bsl"),
                properties: CommonModuleProperties {
                    uuid: "cccccccc-cccc-4ccc-cccc-cccccccccccc".to_string(),
                    name: "Batch".to_string(),
                    synonyms: Vec::new(),
                    comment: String::new(),
                    global: false,
                    client_managed_application: false,
                    server: true,
                    external_connection: false,
                    client_ordinary_application: false,
                    server_call: false,
                    privileged: false,
                    return_values_reuse: ReturnValuesReuse::DuringRequest,
                },
                metadata_plain_bytes: 16,
                metadata_blob: vec![0x21, 0x43],
                metadata_blob_sha256: "b16b00b5".to_string(),
                text_bytes: 9,
                module_blob: vec![0xDD, 0xEE],
                module_blob_sha256: "decafbad".to_string(),
            },
        ];

        let sql = super::build_stage_common_module_objects_sql("TestDb", &prepared, &[0xCC, 0xDD]);

        assert!(sql.contains("IF @@ROWCOUNT <> 2 THROW 53000"));
        assert!(sql.contains("IF @@ROWCOUNT <> 1 THROW 53001"));
        assert!(sql.contains("IF @@ROWCOUNT <> 1 THROW 53002"));
        assert!(sql.contains("IF @@ROWCOUNT <> 1 THROW 53003"));
        assert!(sql.contains("0x1020"));
        assert!(sql.contains("0x2143"));
        assert!(sql.contains("0xAABBCC"));
        assert!(sql.contains("0xDDEE"));
        assert!(sql.contains("IF (SELECT COUNT_BIG(*) FROM ConfigSave) <> 7"));
    }

    #[test]
    fn builds_common_module_batch_stage_sql_with_expected_row_counts() {
        let prepared = vec![PreparedCommonModuleStage {
            spec: CommonModuleStageSpec {
                module_id: "cccccccc-cccc-4ccc-cccc-cccccccccccc".to_string(),
                text: PathBuf::from("CommonModules/Batch/Ext/Module.bsl"),
            },
            module_body_id: "cccccccc-cccc-4ccc-cccc-cccccccccccc.0".to_string(),
            text_bytes: 11,
            blob: vec![0x11, 0x22, 0x33],
            blob_sha256: "facefeed".to_string(),
        }];

        let sql = super::build_stage_common_modules_sql("TestDb", &prepared, &[0xDD, 0xEE]);

        assert!(sql.contains("USE [TestDb];"));
        assert!(sql.contains("IF @@ROWCOUNT <> 3 THROW 51000"));
        assert!(sql.contains("N'cccccccc-cccc-4ccc-cccc-cccccccccccc'"));
        assert!(sql.contains("N'cccccccc-cccc-4ccc-cccc-cccccccccccc.0'"));
        assert!(sql.contains("0x112233"));
        assert!(sql.contains("0xDDEE"));
        assert!(sql.contains("IF (SELECT COUNT_BIG(*) FROM ConfigSave) <> 5"));
    }

    #[test]
    fn builds_common_module_batch_stage_sql_with_multiple_modules() {
        let prepared = vec![
            PreparedCommonModuleStage {
                spec: CommonModuleStageSpec {
                    module_id: "cccccccc-cccc-4ccc-cccc-cccccccccccc".to_string(),
                    text: PathBuf::from("CommonModules/Batch/One/Ext/Module.bsl"),
                },
                module_body_id: "cccccccc-cccc-4ccc-cccc-cccccccccccc.0".to_string(),
                text_bytes: 11,
                blob: vec![0x11, 0x22, 0x33],
                blob_sha256: "facefeed".to_string(),
            },
            PreparedCommonModuleStage {
                spec: CommonModuleStageSpec {
                    module_id: "dddddddd-dddd-4ddd-dddd-dddddddddddd".to_string(),
                    text: PathBuf::from("CommonModules/Batch/Two/Ext/Module.bsl"),
                },
                module_body_id: "dddddddd-dddd-4ddd-dddd-dddddddddddd.0".to_string(),
                text_bytes: 13,
                blob: vec![0x44, 0x55, 0x66],
                blob_sha256: "beadfeed".to_string(),
            },
        ];

        let sql = super::build_stage_common_modules_sql("TestDb", &prepared, &[0xDD, 0xEE]);

        assert!(sql.contains("IF @@ROWCOUNT <> 4 THROW 51000"));
        assert!(sql.contains("IF @@ROWCOUNT <> 1 THROW 51001"));
        assert!(sql.contains("IF @@ROWCOUNT <> 1 THROW 51002"));
        assert!(sql.contains("0x112233"));
        assert!(sql.contains("0x445566"));
        assert!(sql.contains("0xDDEE"));
        assert!(sql.contains("IF (SELECT COUNT_BIG(*) FROM ConfigSave) <> 7"));
    }

    #[test]
    fn rejects_non_lab_destructive_actions_without_confirmation() {
        let error = require_non_lab_confirmation(false, "storage import").unwrap_err();
        assert!(error.to_string().contains("--allow-non-lab"));
    }

    #[test]
    fn sqlcmd_command_uses_integrated_auth_by_default() {
        let sql = tools_sql(None);
        let command = super::sqlcmd_command(&sql, sql.tools().unwrap(), "SELECT 1");
        let args = command
            .get_args()
            .map(|arg| arg.to_string_lossy().to_string())
            .collect::<Vec<_>>();

        assert!(args.contains(&"-E".to_string()));
        assert!(!args.contains(&"-U".to_string()));
        assert!(!args.contains(&"-P".to_string()));
    }

    #[test]
    fn review_bulk_stage_command_keeps_certificate_policy() {
        for trust in [false, true] {
            let sql = super::stage_sql_with_certificate_policy(
                Some(Path::new("must-not-run")),
                None,
                "must-not-connect",
                None,
                None,
                "MUST_NOT_READ",
                trust,
            )
            .unwrap();
            let command = super::bcp_in_stage_command(
                &sql,
                Path::new("must-not-run-bcp"),
                "scratch",
                Path::new("rows.bcp"),
            );
            let args = command
                .get_args()
                .map(|s| s.to_string_lossy().into_owned())
                .collect::<Vec<_>>();
            let mut expected = vec!["scratch", "in", "rows.bcp", "-S", "must-not-connect", "-n"];
            if trust {
                expected.push("-u");
            }
            expected.extend(["-a", "65535", "-b", "2000", "-h", "TABLOCK", "-T"]);
            assert_eq!(args, expected);
        }
    }

    #[test]
    fn guarded_online_undo_leaves_idle_pool_connections_outside_the_target() {
        let sql = super::guarded_online_undo_sql(
            "tcp:127.0.0.1,14409",
            Some("test-login"),
            Some("test-password"),
            false,
        )
        .unwrap();
        assert_eq!(sql.target().database.as_deref(), Some("master"));
        assert!(!sql.target().trust_server_certificate);
        assert!(sql.client().is_some());
    }

    #[test]
    fn activation_certificate_policy_reaches_clients_and_both_sqlcmd_builders() {
        for trust in [false, true] {
            for executable in [None, Some(Path::new("must-not-run-sqlcmd.exe"))] {
                let sql = super::stage_sql_with_certificate_policy(
                    executable,
                    None,
                    "must-not-connect",
                    None,
                    None,
                    "MUST_NOT_READ",
                    trust,
                )
                .unwrap();
                assert_eq!(sql.trust_server_certificate(), trust);
                if let Some(tools) = sql.tools() {
                    for command in [
                        super::sqlcmd_command(&sql, tools, "SELECT 1"),
                        super::sqlcmd_file_command(&sql, tools, Path::new("must-not-read.sql")),
                    ] {
                        assert_eq!(command.get_args().any(|arg| arg == "-C"), trust);
                    }
                }
            }
        }
    }

    #[test]
    fn sqlcmd_command_switches_to_sql_auth_when_user_is_present() {
        let sql = tools_sql(Some(("stage-user", "stage-secret")));
        let command = super::sqlcmd_command(&sql, sql.tools().unwrap(), "SELECT 1");
        let args = command
            .get_args()
            .map(|arg| arg.to_string_lossy().to_string())
            .collect::<Vec<_>>();

        assert!(!args.contains(&"-E".to_string()));
        assert!(args.windows(2).any(|pair| pair == ["-U", "stage-user"]));
        assert!(!args.contains(&"-P".to_string()));
        assert!(command.get_envs().any(|(name, value)| {
            name == "SQLCMDPASSWORD"
                && value
                    .and_then(|item| item.to_str())
                    .is_some_and(|item| item == "stage-secret")
        }));
    }

    #[test]
    fn activation_row_diff_keeps_insert_delete_and_changed_rows_separate() {
        let row = |file_name: &str, part_no: i32, sha256: &str| ConfigSaveRowDigest {
            file_name: file_name.to_string(),
            part_no,
            data_size: 10,
            binary_bytes: 10,
            sha256: sha256.to_string(),
        };
        let diff = diff_activation_rows(
            vec![row("old", 0, "aaa"), row("changed", 0, "bbb")],
            vec![row("changed", 0, "ccc"), row("new", 0, "ddd")],
        );

        assert_eq!(diff.inserted.len(), 1);
        assert_eq!(diff.inserted[0].file_name, "new");
        assert_eq!(diff.deleted.len(), 1);
        assert_eq!(diff.deleted[0].file_name, "old");
        assert_eq!(diff.changed.len(), 1);
        assert_eq!(diff.changed[0].before.sha256, "bbb");
        assert_eq!(diff.changed[0].after.sha256, "ccc");
    }

    #[test]
    fn a_stored_parent_configuration_row_holds_the_file_however_it_was_deflated() {
        use flate2::Compression;
        use flate2::write::DeflateEncoder;
        use std::io::Write;

        let deflate = |bytes: &[u8], level: u32| {
            let mut encoder = DeflateEncoder::new(Vec::new(), Compression::new(level));
            encoder.write_all(bytes).unwrap();
            encoder.finish().unwrap()
        };
        let cf: Vec<u8> = (0..20_000u32)
            .flat_map(|n| (n % 251).to_le_bytes())
            .collect();
        // The platform's stream and this program's differ in bytes (levels
        // stand for the two libraries), and hold the same file.
        let stored = deflate(&deflate(&cf, 9), 9);
        let ours = deflate(&deflate(&cf, 1), 1);
        assert_ne!(stored, ours);
        assert!(super::stored_row_holds_parent_configuration(&stored, &cf));
        assert!(super::stored_row_holds_parent_configuration(&ours, &cf));

        let mut other = cf.clone();
        other[100] ^= 1;
        assert!(!super::stored_row_holds_parent_configuration(
            &stored, &other
        ));
        assert!(!super::stored_row_holds_parent_configuration(
            b"not deflate",
            &cf
        ));
        // One deflate only is not the shape of the row.
        assert!(!super::stored_row_holds_parent_configuration(
            &deflate(&cf, 9),
            &cf
        ));
    }

    #[test]
    fn a_base_reason_is_cut_to_the_storage_bound() {
        let long = "блокер формы; ".repeat(600);
        let cut = super::bounded_patch_reason(&long);
        assert!(cut.len() <= ibcmd_core::storage::MAX_STORAGE_PATCH_REASON_BYTES);
        assert!(cut.ends_with(&format!("({} bytes in all)", long.len())));
        assert_eq!(super::bounded_patch_reason("short"), "short");
    }
}

#[cfg(test)]
mod onecdec_tests;

#[cfg(test)]
mod original_source_tests;
#[cfg(test)]
pub(crate) use original_source_tests::stored_form_edit;
