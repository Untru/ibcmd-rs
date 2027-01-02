use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result, anyhow, bail};
// The 1C braced-value and string primitives, and the small field and XML
// helpers built on them, are the `ibcmd-1c-text` crate's; `mssql_dump`'s
// modules reach them by their old names through these imports.
#[cfg(test)]
use ibcmd_1c_text::BRACE_JUMPS_MIN_TEXT;
pub(crate) use ibcmd_1c_text::parse_1c_quoted_string;
use ibcmd_1c_text::{
    decode_base64_mime, escape_xml_element_text, escape_xml_text, expect_comma_at,
    extract_base64_payload, format_1c_date_time, is_uuid_like_ascii, is_uuid_text,
    parse_1c_bool_field, parse_1c_bool_flag, parse_1c_quoted_string_with_len, parse_1c_string,
    parse_1c_synonyms, parse_non_zero_uuid, parse_uuid_field, register_brace_jumps,
    registered_header_marker, scan_1c_braced_value, skip_ascii_ws_at, split_1c_braced_fields,
    split_1c_braced_fields_bounded, uuid_like_values, xml_bool,
};
// The vocabularies of the native records (platform types and type patterns,
// standard attributes, style codes, command shortcuts) are the
// `ibcmd-1c-vocab` crate's, and so are a few payload helpers; `mssql_dump`'s
// modules reach them by their old names through these imports, at their old
// visibility. The two pattern readers that need the extension-export state
// are wrappers further down (`parse_metadata_type_pattern_element_with_builtin`,
// and `parse_form_metadata_type_pattern`, kept for tests: the form reader
// passes the state it was built with).
pub(crate) use ibcmd_1c_vocab::spellings;
pub(super) use ibcmd_1c_vocab::{
    ConstantValueType, DATA_PROCESSOR_SETTINGS_COMPOSER_TYPE_NAME,
    DATA_PROCESSOR_SETTINGS_COMPOSER_TYPE_UUID, builtin_type_reference,
};
use ibcmd_1c_vocab::{
    DCS_BUILTIN_REFERENCE_TYPE_SETS, elapsed_ms, ext_picture_file_name,
    format_type_description_value_types_xml, inflate_raw_deflate,
    information_register_decimal_is_valid, metadata_reference_is_type_set,
    metadata_type_pattern_field_type_id, metadata_type_xml_name, metadata_type_xml_namespace_attr,
    number_allowed_sign_xml, push_binary_data_qualifiers_xml, scoped_value_type,
    string_allowed_length_xml, style_item, unique_metadata_type_reference,
};
#[cfg(test)]
use ibcmd_1c_vocab::{
    ShortcutModifierStyle, format_form_metadata_types_xml,
    format_form_metadata_types_xml_with_indent, parse_common_command_shortcut_value_with_style,
    role_right_name, role_right_uuid,
};
use ibcmd_cf::archive::PackedCfArchive;
use ibcmd_cf::export::{
    StorageExportDisposition, StorageExportEntryReport, StorageExportPlan, StorageExportReport,
};
use ibcmd_core::artifact::ProfileId;
use ibcmd_core::diagnostic::MetadataSourceFailureClass;
use ibcmd_core::family::FamilyId;
use ibcmd_core::storage::StorageImage;
// The indexes a form is parsed against (`FormParseContext`'s fields) are the
// `ibcmd-form-body` crate's; `mssql_dump`'s modules reach them by their old
// names through these imports, at their old visibility. Their builders stay
// here and in `refs.rs`.
use ibcmd_form_body::{FormObjectRefIndex, MetadataCommandReference};
pub(crate) use ibcmd_form_body::{
    InformationRegisterFieldReference, InformationRegisterFieldReferenceIndex,
    InformationRegisterMasterDimensionIndex,
};
use ibcmd_format_schema::commands::{
    canonical_http_service_method_name, http_service_method_from_code,
};
use ibcmd_schema::metadata_storage_facts::DataProcessorRevision16Layout;
use ibcmd_schema::metadata_storage_facts::OwnedFormFamily;
use ibcmd_schema::{GeneratedMetadataReferenceOwnerKind, parse_generated_metadata_reference_owner};
use ibcmd_xml::schema::{MetadataOrderSection, MetadataOrderVersionPredicate};
use ibcmd_xml::{MetadataOrderError, order_metadata_features};
use quick_xml::NsReader;
use quick_xml::events::Event;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::legacy_version::InfobaseConfigSourceVersion;
use crate::metadata_owner_graph::{self as owner_graph};
use args::MssqlDumpConfigArgs;
use ibcmd_form_body::ParsedFormBodyBlob;
use ibcmd_metadata_blob::parse_form_body_blob;
use ibcmd_module_blob::{unpack_module_blob_text, unpack_plain_text_module_body};
use ibcmd_parallel as parallel;
use ibcmd_platform_spec::adapters::mssql_legacy::{
    MssqlConfigurationTableRole, MssqlExportInventoryPlan, MssqlExportInventoryScope,
    MssqlLegacyAdapter,
};

use ibcmd_dump_readers::additional_indexes;
use ibcmd_metadata_model::metadata_model::export::NameIndex;
#[doc(hidden)]
pub mod args;
pub mod cas;
mod command_interface;
pub use config_dump_info::read_config_dump_info;
#[doc(hidden)]
pub use config_dump_info::{
    NativeInventoryAttempt, NativeInventoryReuse, cf_update_versions,
    read_config_dump_info_reusing, read_config_dump_info_with_sql, validate_cf_inventory,
    validate_effective_inventory, validate_ordinary_inventory,
};
pub mod config_check;
mod config_dump_info;
mod config_rows;
pub mod config_save;
mod data_separation;
#[cfg(test)]
use ibcmd_dump_readers::configuration_properties_evidence;
mod dcs;
// The 8.5 picture-value rewrite of a schema template: `ibcmd-compiler`'s,
// beside the DCS codec that reads it.
use ibcmd_compiler::compiler::bodies::dcs_2_21;
mod dynamic_generation;
mod empty_configuration;
#[doc(hidden)]
pub mod extension;
#[expect(dead_code, reason = "moved verbatim in #559; cleanup later")]
pub(crate) mod extension_types;
mod fetch;
mod file_infobase;
mod postgres_infobase;
#[doc(hidden)]
pub use file_infobase::{
    FileInfobaseConfig, file_extension_base_from_rows, file_extension_base_provider,
    file_infobase_config, file_infobase_effective,
};
pub use postgres_infobase::{
    PostgresExportSnapshot, PostgresExtensionPropertyWriter, PostgresExtensionStageScope,
    PostgresMetadataReader, mutate_postgres_active_extension, read_postgres_active_extension,
    read_postgres_extension_registry,
};
mod form;
mod form_body;
pub use form_body::{
    FormFieldMapObservationError, FormFieldMapObservationReport,
    MAX_FORM_OBSERVER_COMPRESSED_BYTES, observe_form_field_map_blob,
    observe_form_field_map_blob_with_context,
};
mod form_body_entry;
mod form_extension;
mod form_overlay;
pub use form_overlay::{
    OverlayForms, is_overlay_form_reference, rebuild_overlay_form_row,
    rebuild_overlay_forms_with_packed,
};
#[doc(hidden)]
pub use refs::constant_row_always_used;
mod eds_export;
mod forms;
#[cfg(test)]
mod generated_type_tests;
pub use forms::{DeclaredFormType, declared_form_type_for_dependency_scan};
pub mod help_audit;
pub mod incremental;
pub mod interface_audit;
mod metadata;
#[cfg(test)]
mod metadata_order_tests;
pub mod model_export;
#[doc(hidden)]
pub mod moxel_entry;
pub mod offline_context;
mod offline_rows;
mod output_writer;
mod refs;
#[doc(hidden)]
pub mod role_rights;
#[doc(hidden)]
pub use role_rights::{role_rights_xml_from_blob, role_rights_xml_from_blob_with_source};
mod selected;
mod source_asset_diagnostics;
mod source_assets;
mod timing;
mod upgrade;

#[doc(hidden)]
pub fn fetch_main_activation_rows(
    sql: &crate::sql::SqlExec,
    database: &str,
    table: &str,
    selected_file_names: &BTreeSet<String>,
) -> Result<Vec<ibcmd_mssql_live::mssql_main_activation::MainStorageRow>> {
    // The activation compares these rows with the table inside its transaction
    // (`dbo.Config`, no view), so they are the rows as stored: never the
    // generation an export of this process resolved (#409 F-2).
    let _stored = dynamic_generation::StorageViewScope::begin(database);
    fetch::fetch_activation_rows(sql, database, table, selected_file_names)
}

/// The source of a main activation's inputs: the rows as stored ([`fetch_main_activation_rows`]).
#[derive(Debug)]
#[doc(hidden)]
pub struct StoredActivationRows;

impl ibcmd_mssql_live::mssql_main_activation::MainActivationRowSource for StoredActivationRows {
    fn fetch_rows(
        &self,
        sql: &crate::sql::SqlExec,
        database: &str,
        table: &str,
        selected: &BTreeSet<String>,
    ) -> Result<Vec<ibcmd_mssql_live::mssql_main_activation::MainStorageRow>> {
        fetch_main_activation_rows(sql, database, table, selected)
    }
}

#[doc(hidden)]
pub fn fetch_extension_activation_rows(
    sql: &crate::sql::SqlExec,
    database: &str,
    table: &str,
    prefix: &str,
    max_rows: usize,
    max_total_bytes: u64,
) -> Result<Vec<ibcmd_mssql_live::mssql_main_activation::MainStorageRow>> {
    fetch::fetch_exact_prefix_rows(sql, database, table, prefix, max_rows, max_total_bytes)?
        .into_iter()
        .map(|row| {
            let data_size = u64::try_from(row.data_size)
                .with_context(|| format!("negative DataSize for {table}.{}", row.file_name))?;
            Ok(ibcmd_mssql_live::mssql_main_activation::MainStorageRow {
                file_name: row.file_name,
                part_no: row.part_no,
                creation: row.creation,
                modified: row.modified,
                attributes: row.attributes,
                data_size,
                binary_data: row.binary,
            })
        })
        .collect()
}

#[doc(hidden)]
pub use fetch::fetch_config_part0_rows;

use command_interface::*;
pub use config_dump_info::stored_config_versions;
use config_dump_info::*;
use config_rows::*;
pub(crate) use dcs::*;
use fetch::*;
use form_body::*;
#[cfg(test)]
use form_body_entry::extract_form_body_xml_from_body;
use forms::*;
use metadata::*;
use moxel_entry::*;
#[doc(hidden)]
pub use output_writer::{FileSink, native_module_file_bytes};
use output_writer::{MssqlDumpTimingReportOutputExt, OutputWriter};
use refs::*;
use role_rights::*;
use selected::*;
use source_asset_diagnostics::cluster_source_asset_diagnostics;
use source_assets::*;

pub use ibcmd_moxel::{MxlDiagnostic, MxlDiagnosticStage};
pub use metadata::MetadataExtractionMissReason;
pub use source_asset_diagnostics::{
    SourceAssetDiagnosticCluster, SourceAssetDiagnosticClusterReport, SourceAssetDiagnosticSample,
};
/// The exporter's reading of a stored help page, which the loader's writer is
/// the inverse of and checks every page against.
#[doc(hidden)]
pub use source_assets::{
    help_link_marker_is_anchor, help_standard_picture_negative_index,
    multiple_parent_configurations, normalize_help_html, rewrite_help_links,
};

pub(crate) use form_body::FormItemTraceSink;
#[cfg(feature = "test-fixtures")]
pub(crate) use form_body_entry::render_form_body_xml_offline;
#[doc(hidden)]
pub use form_body_entry::trace_form_body_with_context;
#[doc(hidden)]
pub use form_body_entry::{
    extract_form_body_xml, extract_form_body_xml_strict, extract_import_form_xml,
    unpack_form_body_module_text,
};

#[doc(hidden)]
pub fn extract_standalone_metadata_source_xml(
    blob: &[u8],
    uuid: &str,
    expected_path: &Path,
    source_version: InfobaseConfigSourceVersion,
) -> Option<(PathBuf, Vec<u8>)> {
    use ibcmd_metadata_model::metadata_model::export::export_standalone_form_descriptor;
    use ibcmd_metadata_model::metadata_model::index::kind_of_collection;
    use ibcmd_metadata_model::metadata_model::objects::parts::Compat;

    let first_folder = expected_path.iter().next().and_then(|s| s.to_str());
    let parent_folder = expected_path
        .parent()
        .and_then(Path::file_name)
        .and_then(|s| s.to_str());
    let form_kind = first_folder
        .and_then(kind_of_collection)
        .filter(|kind| *kind == ibcmd_schema::configuration_root::COMMON_FORM_KIND)
        .or_else(|| parent_folder.and_then(kind_of_collection))?;
    let inflated = inflate_raw_deflate(blob).ok()?;
    let [major, minor, patch] =
        ibcmd_platform_spec::platform::of_xml_dialect(source_version.as_str()).release();
    let xml = export_standalone_form_descriptor(
        form_kind,
        uuid,
        &inflated,
        source_version.as_str(),
        Compat(major, minor, patch),
    )
    .ok()?;
    Some((expected_path.to_path_buf(), xml))
}
pub use moxel_entry::{MoxelChartSeriesAutomaticName, try_extract_moxel_spreadsheet_xml};
#[doc(hidden)]
pub use moxel_entry::{
    extract_inflated_moxel_spreadsheet_xml_with_line_trace, extract_moxel_spreadsheet_xml,
    extract_moxel_spreadsheet_xml_with_line_trace,
    try_extract_moxel_spreadsheet_xml_with_generated_types,
    try_extract_moxel_spreadsheet_xml_with_generated_types_and_policy,
};
#[doc(hidden)]
pub use source_assets::{source_xml_file_bytes, write_source_xml_file};

use timing::MssqlDumpTimingReportExt;
pub use timing::{
    MssqlDumpTableTimingSummary, MssqlDumpTimingReport, MssqlDumpTimingSummary,
    parse_dump_timing_summary, read_dump_timing_summaries, read_dump_timing_summary,
};

// Platform-level 1C standard pictures, not metadata UUIDs from one database.
#[expect(dead_code, reason = "moved verbatim in #559; cleanup later")]
const STD_PICTURE_USER_UUID: &str = "6ff3ddbd-56e3-4ddf-a5bf-048c1e2dfb2f";
#[expect(dead_code, reason = "moved verbatim in #559; cleanup later")]
const STD_PICTURE_LOAD_REPORT_SETTINGS_UUID: &str = "283ecabd-aaed-41d1-ad46-6cca91c29120";
#[expect(dead_code, reason = "moved verbatim in #559; cleanup later")]
const STD_PICTURE_INFORMATION_REGISTER_UUID: &str = "5b87ad1b-d8cc-43c1-b5c4-dc43613c518c";
#[expect(dead_code, reason = "moved verbatim in #559; cleanup later")]
const STD_PICTURE_SHOW_DATA_UUID: &str = "a064544f-6037-48ca-b19f-8ad63e43af23";
#[expect(dead_code, reason = "moved verbatim in #559; cleanup later")]
const STD_PICTURE_CUSTOMIZE_LIST_UUID: &str = "f04794cb-c198-4172-86c3-649386013c85";
// Platform serialized-value type IDs, independent of metadata in any infobase.
const DESIGN_TIME_REF_TYPE_UUID: &str = "5c14e26f-099b-4d37-84a6-b433d87400da";
const FIXED_ARRAY_TYPE_UUID: &str = "4500381b-db30-4a10-9db4-990038032acf";
// Platform types serialized in DataProcessor Attribute patterns. Only the one
// name whose prefix the metadata-root document fixes stays here: `Chart` at
// depth 7. SettingsComposer stays on its stricter owner-wide admission path
// below.
const MAX_METADATA_CHOICE_PARAMETER_VALUE_DEPTH: usize = 64;
const WEB_SERVICE_PARAMETER_COLLECTION_UUID: &str = "b78a00b2-2260-4ef5-a70c-17889cfee695";

#[derive(Debug, Serialize, Deserialize)]
pub struct MssqlDumpConfigReport {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    pub database: String,
    pub output_dir: PathBuf,
    pub tables: Vec<MssqlDumpedTableReport>,
    pub total_rows: usize,
    pub total_binary_bytes: usize,
    pub total_inflated_rows: usize,
    pub total_module_text_rows: usize,
    pub total_metadata_xml_rows: usize,
    pub total_source_asset_rows: usize,
    #[serde(default)]
    pub source_assets: SourceAssetCompletenessReport,
    pub timings: MssqlDumpTimingReport,
    /// What `--base` and `--sync` did (absent without them).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incremental: Option<incremental::IncrementalExportSummary>,
}

impl MssqlDumpConfigReport {
    /// Required before a selected file map can authorize publication or removals.
    /// Observational exports may retain their diagnostics without passing this gate.
    #[doc(hidden)]
    pub fn ensure_selected_complete(&self) -> Result<()> {
        anyhow::ensure!(
            !self.tables.is_empty(),
            "selected export has no completeness inventory"
        );
        for table in &self.tables {
            let metadata = &table.metadata_root_inventory;
            anyhow::ensure!(
                metadata.candidate_set_complete
                    && metadata.missing == 0
                    && metadata.expected == metadata.emitted,
                "selected metadata conversion is incomplete: {} of {} descriptors missing",
                metadata.missing,
                metadata.expected
            );
            let assets = &table.source_assets;
            // A scoped inventory proves this selection, not the rest of CONFIG.
            anyhow::ensure!(
                assets.status == SourceAssetCompletenessStatus::Complete,
                "selected source asset conversion is incomplete: {} opaque, {} missing; candidate set complete={}",
                assets.opaque,
                assets.missing,
                assets.candidate_set_complete
            );
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MssqlDumpedTableReport {
    pub table: String,
    pub rows: usize,
    pub binary_bytes: usize,
    pub inflated_rows: usize,
    pub module_text_rows: usize,
    pub metadata_xml_rows: usize,
    pub source_asset_rows: usize,
    #[serde(default)]
    pub source_assets: SourceAssetCompletenessReport,
    #[serde(default)]
    pub metadata_root_inventory: RootMetadataInventoryReport,
    pub timings: MssqlDumpTimingReport,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum SourceAssetCompletenessStatus {
    #[default]
    Unknown,
    Complete,
    Partial,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum SourceAssetCompletenessScope {
    Full,
    #[default]
    Scoped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceAssetCompletenessEntry {
    #[serde(default = "default_source_asset_family")]
    pub family: String,
    pub code: String,
    pub classification: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parse_error_class: Option<String>,
    pub table: String,
    pub source_row_id: String,
    pub asset_path: String,
    pub form_owner_reference: Option<String>,
    pub form_item_id: String,
    pub form_item_tag: String,
    pub property: String,
    pub property_profile: String,
    pub property_slot: usize,
    pub raw_length: usize,
    pub raw_sha256: String,
}

fn default_source_asset_family() -> String {
    "unknown".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceAssetCompletenessReport {
    pub schema_version: u32,
    pub scope: SourceAssetCompletenessScope,
    pub status: SourceAssetCompletenessStatus,
    pub candidate_set_complete: bool,
    pub expected: usize,
    pub emitted: usize,
    #[serde(skip)]
    native_omitted: usize,
    pub opaque: usize,
    pub missing: usize,
    pub opaque_property_count: usize,
    pub reasons: BTreeMap<String, usize>,
    pub affected_assets: Vec<SourceAssetCompletenessEntry>,
    #[serde(default)]
    pub diagnostic_clusters: SourceAssetDiagnosticClusterReport,
}

impl Default for SourceAssetCompletenessReport {
    fn default() -> Self {
        Self {
            schema_version: 2,
            scope: SourceAssetCompletenessScope::Scoped,
            status: SourceAssetCompletenessStatus::Unknown,
            candidate_set_complete: false,
            expected: 0,
            emitted: 0,
            native_omitted: 0,
            opaque: 0,
            missing: 0,
            opaque_property_count: 0,
            reasons: BTreeMap::new(),
            affected_assets: Vec::new(),
            diagnostic_clusters: SourceAssetDiagnosticClusterReport::default(),
        }
    }
}

impl SourceAssetCompletenessReport {
    fn record_emitted(&mut self) {
        self.emitted += 1;
    }

    fn record_opaque(&mut self, entries: Vec<SourceAssetCompletenessEntry>) {
        self.opaque += 1;
        self.opaque_property_count += entries.len();
        for entry in entries {
            *self.reasons.entry(entry.code.clone()).or_default() += 1;
            self.affected_assets.push(entry);
        }
    }

    fn merge(&mut self, other: &Self) {
        self.schema_version = self.schema_version.max(other.schema_version);
        self.scope = if self.scope == SourceAssetCompletenessScope::Full
            && other.scope == SourceAssetCompletenessScope::Full
        {
            SourceAssetCompletenessScope::Full
        } else {
            SourceAssetCompletenessScope::Scoped
        };
        self.candidate_set_complete &= other.candidate_set_complete;
        self.expected += other.expected;
        self.emitted += other.emitted;
        self.native_omitted += other.native_omitted;
        self.opaque += other.opaque;
        self.missing += other.missing;
        self.opaque_property_count += other.opaque_property_count;
        for (reason, count) in &other.reasons {
            *self.reasons.entry(reason.clone()).or_default() += count;
        }
        self.affected_assets
            .extend(other.affected_assets.iter().cloned());
        self.finish_counts();
    }

    fn finish_inventory(
        &mut self,
        scope: SourceAssetCompletenessScope,
        candidate_set_complete: bool,
        expected: usize,
    ) {
        self.scope = scope;
        self.candidate_set_complete = candidate_set_complete;
        let accounted = self.emitted + self.opaque;
        self.expected = expected.saturating_sub(self.native_omitted).max(accounted);
        self.missing = self.expected - accounted;
        self.finish_counts();
    }

    fn record_affected_reason(&mut self, entry: SourceAssetCompletenessEntry) {
        *self.reasons.entry(entry.code.clone()).or_default() += 1;
        self.affected_assets.push(entry);
    }

    fn finish_counts(&mut self) {
        self.schema_version = self.schema_version.max(2);
        self.status = if !self.candidate_set_complete {
            SourceAssetCompletenessStatus::Unknown
        } else if self.opaque == 0 && self.missing == 0 {
            SourceAssetCompletenessStatus::Complete
        } else {
            SourceAssetCompletenessStatus::Partial
        };
        self.affected_assets.sort_by(|left, right| {
            (
                left.asset_path.as_str(),
                left.source_row_id.as_str(),
                left.form_item_id.as_str(),
                left.property_slot,
                left.raw_sha256.as_str(),
            )
                .cmp(&(
                    right.asset_path.as_str(),
                    right.source_row_id.as_str(),
                    right.form_item_id.as_str(),
                    right.property_slot,
                    right.raw_sha256.as_str(),
                ))
        });
        self.diagnostic_clusters = cluster_source_asset_diagnostics(&self.affected_assets);
    }

    pub fn ensure_complete(&self, required: bool) -> Result<()> {
        if !required || self.status == SourceAssetCompletenessStatus::Complete {
            if !required || self.scope == SourceAssetCompletenessScope::Full {
                return Ok(());
            }
            bail!("source asset completeness proof is scoped, not full");
        }
        if !self.candidate_set_complete {
            if let Some(entry) = self.affected_assets.first() {
                bail!(
                    "source asset candidate set is incomplete: first affected {} row {} ({})",
                    entry.table,
                    entry.source_row_id,
                    entry.code
                );
            }
            bail!("source asset candidate set is incomplete");
        }
        let first = self
            .affected_assets
            .first()
            .map(|entry| {
                format!(
                    "{} (row={}, code={}, item={}, slot={}, sha256={})",
                    entry.asset_path,
                    entry.source_row_id,
                    entry.code,
                    entry.form_item_id,
                    entry.property_slot,
                    entry.raw_sha256
                )
            })
            .unwrap_or_else(unknown_diagnostic_placeholder);
        bail!(
            "source asset extraction is partial: {} opaque properties; first affected {first}",
            self.opaque
        );
    }
}

fn source_asset_audit_entry(
    table: &str,
    source_row_id: &str,
    asset: Option<&SourceAsset>,
    code: String,
    classification: &str,
) -> SourceAssetCompletenessEntry {
    let (family, asset_path, form_owner_reference) = asset.map_or_else(
        || (default_source_asset_family(), String::new(), None),
        |asset| {
            let owner = match &asset.kind {
                SourceAssetKind::Form {
                    owner_reference, ..
                } => owner_reference.clone(),
                _ => None,
            };
            (
                if matches!(&asset.kind, SourceAssetKind::Form { .. }) {
                    "form".to_string()
                } else {
                    default_source_asset_family()
                },
                asset.primary_path.to_string_lossy().replace('\\', "/"),
                owner,
            )
        },
    );
    SourceAssetCompletenessEntry {
        family,
        code,
        classification: classification.to_string(),
        parse_error_class: None,
        table: table.to_string(),
        source_row_id: source_row_id.to_string(),
        asset_path,
        form_owner_reference,
        form_item_id: String::new(),
        form_item_tag: String::new(),
        property: String::new(),
        property_profile: String::new(),
        property_slot: 0,
        raw_length: 0,
        raw_sha256: String::new(),
    }
}

/// Scope of a root-metadata inventory. A scoped export is informative only;
/// it must not be used as evidence that every root object was emitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum RootMetadataInventoryScope {
    Full,
    #[default]
    Scoped,
}

/// One expected root source XML, keyed by its metadata row UUID rather than a
/// configuration-specific object name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RootMetadataInventoryEntry {
    pub uuid: String,
    pub family: String,
    pub expected_path: String,
    pub emitted_path: Option<String>,
    pub reason: Option<MetadataExtractionMissReason>,
    /// A bounded, non-payload diagnostic captured at the source XML boundary.
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub diagnostic: Option<MetadataSourceExtractionDiagnostic>,
}

/// Provenance for a failed source XML extraction.
///
/// Values are deliberately tokens rather than parser payload: this report is
/// written to disk and must not disclose metadata text, names, or references.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MetadataSourceExtractionDiagnostic {
    pub code: String,
    pub class: MetadataSourceFailureClass,
    pub family: String,
    pub parser_stage: String,
    pub structural_signature: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field_index: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collection_index: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_index: Option<usize>,
    /// Semantic role of the collection that caused the failure.  This is a
    /// schema token (never a native marker, UUID, or object name), so it is
    /// safe to include in the persisted diagnostic ledger.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collection_role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offending_reference: Option<String>,
    /// Canonical lowercase UUID retained only after syntactic UUID validation.
    /// Raw native values are never copied into this field.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference_uuid: Option<String>,
}

impl MetadataSourceExtractionDiagnostic {
    fn legacy_option_none(
        class: MetadataSourceFailureClass,
        family: &str,
        structural_signature: &str,
    ) -> Self {
        Self::new(class, family, "legacy_option_none", structural_signature)
    }

    fn audit_missing_provenance(family: &str) -> Self {
        Self::new(
            MetadataSourceFailureClass::Unknown,
            family,
            "audit_missing_provenance",
            "missing_reason_and_extraction_provenance",
        )
    }

    fn new(
        class: MetadataSourceFailureClass,
        family: &str,
        parser_stage: &str,
        structural_signature: &str,
    ) -> Self {
        let family = bounded_diagnostic_token(family);
        let parser_stage = bounded_diagnostic_token(parser_stage);
        let structural_signature = bounded_diagnostic_token(structural_signature);
        let code_family = family.to_ascii_lowercase();
        Self {
            code: format!(
                "metadata_source.{code_family}.{}.{}",
                class.as_str(),
                parser_stage
            ),
            class,
            family,
            parser_stage,
            structural_signature,
            field_index: None,
            collection_index: None,
            item_index: None,
            collection_role: None,
            offending_reference: None,
            reference_uuid: None,
        }
    }
}

fn bounded_diagnostic_token(value: &str) -> String {
    value
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || DIAGNOSTIC_TOKEN_SEPARATORS.contains(ch))
        .take(96)
        .collect()
}

fn unknown_diagnostic_placeholder() -> String {
    format!(
        "{}{}>",
        char::from(60),
        MetadataSourceFailureClass::Unknown.as_str()
    )
}

fn password_source_marker(source: &str) -> String {
    format!("{}password-source:{source}>", char::from(60))
}

/// Serializable audit result for the root metadata XML contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RootMetadataInventoryReport {
    pub scope: RootMetadataInventoryScope,
    /// Whether the Configuration root supplied an unambiguous top-level UUID
    /// set. Strict full-export checks fail closed when this is false.
    #[serde(default)]
    pub candidate_set_complete: bool,
    pub expected: usize,
    pub emitted: usize,
    pub missing: usize,
    pub misses_by_reason: BTreeMap<String, usize>,
    pub entries: Vec<RootMetadataInventoryEntry>,
}

impl Default for RootMetadataInventoryReport {
    fn default() -> Self {
        Self {
            scope: RootMetadataInventoryScope::Scoped,
            candidate_set_complete: false,
            expected: 0,
            emitted: 0,
            missing: 0,
            misses_by_reason: BTreeMap::new(),
            entries: Vec::new(),
        }
    }
}

impl RootMetadataInventoryReport {
    /// Reject an incomplete inventory only when the caller explicitly marks
    /// this as a strict full export. Scoped and legacy exports stay
    /// observational, so existing selected probes keep their semantics.
    pub fn ensure_complete(&self, strict_full_export: bool) -> Result<()> {
        if !strict_full_export || self.scope != RootMetadataInventoryScope::Full {
            return Ok(());
        }
        if !self.candidate_set_complete {
            bail!("root metadata inventory candidate set is incomplete");
        }
        if self.missing != 0 {
            let first = self
                .entries
                .iter()
                .find(|entry| entry.emitted_path.is_none())
                .map(|entry| {
                    let reason = entry
                        .diagnostic
                        .as_ref()
                        .map(|diagnostic| diagnostic.code.as_str())
                        .or_else(|| entry.reason.map(MetadataExtractionMissReason::as_str))
                        .unwrap_or(MetadataSourceFailureClass::Unknown.as_str());
                    format!("{} ({}, reason={reason})", entry.uuid, entry.family)
                })
                .unwrap_or_else(unknown_diagnostic_placeholder);
            bail!(
                "root metadata inventory is incomplete: {} of {} missing; first missing {first}",
                self.missing,
                self.expected
            );
        }
        Ok(())
    }
}

/// Build a deterministic root-metadata audit from the selected top-level
/// candidate set and the row manifest emitted by the exporter.
fn audit_root_metadata_inventory(
    candidates: &BTreeSet<String>,
    metadata: &MetadataTextRowsAudit,
    manifests: &[MssqlDumpRowManifest],
    extraction_diagnostics: &BTreeMap<String, MetadataSourceExtractionDiagnostic>,
    scope: RootMetadataInventoryScope,
    candidate_set_complete: bool,
) -> RootMetadataInventoryReport {
    let emitted_by_uuid = manifests
        .iter()
        .filter_map(|row| {
            row.metadata_xml_path
                .as_ref()
                .map(|path| (row.file_name.as_str(), path.as_str()))
        })
        .collect::<BTreeMap<_, _>>();
    let rows_by_uuid = metadata
        .rows
        .iter()
        .map(|row| (row.file_name.as_str(), row))
        .collect::<BTreeMap<_, _>>();
    let mut misses_by_reason = BTreeMap::new();
    let mut entries = candidates
        .iter()
        .map(|uuid| {
            let row = rows_by_uuid.get(uuid.as_str()).copied();
            let is_configuration = row.is_some_and(is_configuration_metadata_row);
            let expected_path = if is_configuration {
                CONFIGURATION_XML.to_string()
            } else {
                row.and_then(|row| row.header.as_ref().zip(row.folder))
                    .map(|(header, folder)| {
                        PathBuf::from(folder)
                            .join(sanitize_source_path_segment(&header.name))
                            .with_extension("xml")
                            .to_string_lossy()
                            .replace('\\', "/")
                    })
                    .unwrap_or_default()
            };
            let emitted_path = emitted_by_uuid
                .get(uuid.as_str())
                .map(|path| (*path).to_owned());
            let family = if is_configuration {
                "Configuration".to_string()
            } else {
                row.and_then(|row| row.kind.clone())
                    .unwrap_or_else(|| "unknown".to_string())
            };
            let reason = emitted_path
                .is_none()
                .then(|| metadata.misses.get(uuid).copied())
                .flatten();
            let diagnostic = emitted_path
                .is_none()
                .then(|| extraction_diagnostics.get(uuid).cloned())
                .flatten();
            let diagnostic = if emitted_path.is_none() && reason.is_none() && diagnostic.is_none() {
                Some(MetadataSourceExtractionDiagnostic::audit_missing_provenance(&family))
            } else {
                diagnostic
            };
            if let Some(code) = diagnostic
                .as_ref()
                .map(|diagnostic| diagnostic.code.as_str())
                .or_else(|| reason.map(MetadataExtractionMissReason::as_str))
            {
                *misses_by_reason.entry(code.to_string()).or_default() += 1;
            }
            RootMetadataInventoryEntry {
                uuid: uuid.clone(),
                family,
                expected_path,
                reason,
                diagnostic,
                emitted_path,
            }
        })
        .collect::<Vec<_>>();
    entries.sort_by(|left, right| left.uuid.cmp(&right.uuid));
    let expected = entries.len();
    let emitted = entries
        .iter()
        .filter(|entry| entry.emitted_path.is_some())
        .count();
    let missing = expected.saturating_sub(emitted);
    RootMetadataInventoryReport {
        scope,
        candidate_set_complete,
        expected,
        emitted,
        missing,
        misses_by_reason,
        entries,
    }
}

/// Result of applying the existing source-family decoders to a neutral image.
#[derive(Debug, Serialize)]
pub struct StorageImageSourceExportReport {
    pub output_dir: PathBuf,
    pub source_version: String,
    pub files_written: usize,
    pub storage: StorageExportReport,
    /// The configuration model or extension manifest identifies the descriptor
    /// even when decoding failed before the writer could record a path.
    #[serde(skip)]
    pub configuration_id: Option<String>,
    /// Not the legacy per-row manifest: this is the writer's complete
    /// path ledger and typed conversion audit for a held extension tree.
    #[serde(skip)]
    pub source_receipt: Option<StorageImageSourceReceipt>,
    /// Versioned rows deliberately excluded by the ConfigDumpInfo writer.
    #[serde(skip)]
    pub inventory_omissions: BTreeSet<String>,
}

#[derive(Debug)]
pub struct StorageImageSourceReceipt {
    paths: BTreeSet<PathBuf>,
    metadata: RootMetadataInventoryReport,
    assets: SourceAssetCompletenessReport,
}

const CONFIGURATION_XML: &str = "Configuration.xml";
const CONFIGURATION_NOT_WRITTEN: &str = "Configuration.xml not written";
const MISSING_CONFIGURATION: &str =
    "Configuration.xml not written (missing or unreadable configuration descriptor)";

impl StorageImageSourceExportReport {
    fn configuration_output(
        &self,
        disposition: StorageExportDisposition,
    ) -> Option<&StorageExportEntryReport> {
        self.storage.entries.iter().find(|entry| {
            entry.disposition == disposition
                && entry.outputs.iter().any(|path| path == CONFIGURATION_XML)
        })
    }

    /// Only the extension writer retains diagnostic XML on a failed row.
    /// A consumer that requires a supported root must still reject it.
    #[doc(hidden)]
    pub fn has_diagnostic_configuration(&self) -> bool {
        self.storage.failed > 0
            && self
                .configuration_output(StorageExportDisposition::Failed)
                .is_some()
    }

    /// Check the writer's own outputs for a full configuration export. An
    /// unrelated opaque entry or a stale file cannot explain a missing root.
    pub fn missing_configuration_reason(&self) -> Option<&str> {
        if self
            .configuration_output(StorageExportDisposition::Supported)
            .is_some()
        {
            return None;
        }
        let refused_root = self
            .configuration_output(StorageExportDisposition::Failed)
            .or_else(|| {
                let id = self.configuration_id.as_deref()?;
                self.storage.entries.iter().find(|entry| {
                    entry.disposition != StorageExportDisposition::Supported
                        && entry.logical_name == id
                })
            });
        Some(
            refused_root
                .and_then(|entry| entry.message.as_deref())
                .unwrap_or(MISSING_CONFIGURATION),
        )
    }

    /// Require the whole writer's output, not the primary path in each row
    /// (a single source body may emit XML and several companion files).
    /// A written module does not prove the form itself was convertible.
    #[doc(hidden)]
    pub fn complete_source_paths(&self) -> Result<&BTreeSet<PathBuf>> {
        // A withheld asset also fails its storage row. Keep the path and
        // property diagnostic ahead of the aggregate failure count.
        if let Some(receipt) = &self.source_receipt {
            receipt.assets.ensure_complete(true)?;
        }
        anyhow::ensure!(
            self.storage.failed == 0
                && self.storage.opaque == 0
                && self.storage.supported == self.storage.logical_entries
                && !self.storage.entries.iter().any(|row| row.unaccounted())
                && self.storage.entries.len() == self.storage.logical_entries,
            "extension writer is incomplete: {} failed and {} opaque storage rows",
            self.storage.failed,
            self.storage.opaque
        );
        let receipt = self
            .source_receipt
            .as_ref()
            .context("missing extension source writer receipt")?;
        anyhow::ensure!(
            receipt.metadata.scope == RootMetadataInventoryScope::Full,
            "extension metadata receipt is scoped, not full"
        );
        receipt.metadata.ensure_complete(true)?;
        anyhow::ensure!(
            self.files_written == receipt.paths.len()
                && self
                    .storage
                    .entries
                    .iter()
                    .flat_map(|row| &row.outputs)
                    .all(|path| receipt.paths.contains(Path::new(path))),
            "extension writer omitted or added reported files"
        );
        Ok(&receipt.paths)
    }
}

struct DirectStorageExportRecord {
    logical_name: String,
    logical_key: String,
    part_count: usize,
    packed_bytes: usize,
}

#[derive(Debug, Serialize)]
struct MssqlDumpManifest {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    warnings: Vec<String>,
    server: String,
    database: String,
    source_assets: SourceAssetCompletenessReport,
    tables: Vec<MssqlDumpTableManifest>,
    subprocess_journal: Vec<SanitizedSubprocessCall>,
}

#[cfg(test)]
mod subprocess_manifest_tests {
    use super::{MssqlDumpManifest, SanitizedSubprocessCall, SourceAssetCompletenessReport};

    #[test]
    fn manifest_serializes_sanitized_subprocess_journal() {
        let manifest = MssqlDumpManifest {
            warnings: Vec::new(),
            server: "localhost".to_owned(),
            database: "test".to_owned(),
            source_assets: SourceAssetCompletenessReport::default(),
            tables: Vec::new(),
            subprocess_journal: vec![SanitizedSubprocessCall {
                executable: "sqlcmd".to_owned(),
                arguments: vec![
                    "-P".to_owned(),
                    "<password-source:environment>".to_owned(),
                    "-Q".to_owned(),
                    format!("<query-sha256:{}>", "a".repeat(64)),
                ],
                started_unix_ms: 1,
                ended_unix_ms: Some(2),
                status: "passed".to_owned(),
                exit_code: Some(0),
                timed_out: false,
                exception: None,
            }],
        };

        let json = serde_json::to_string(&manifest).unwrap();
        assert!(json.contains("\"subprocess_journal\""));
        assert!(json.contains("<password-source:environment>"));
        assert!(!json.contains("raw-password"));
        assert!(!json.contains("SELECT "));
    }
}

#[derive(Debug, Serialize)]
struct MssqlDumpTableManifest {
    table: String,
    source_assets: SourceAssetCompletenessReport,
    metadata_root_inventory: RootMetadataInventoryReport,
    rows: Vec<MssqlDumpRowManifest>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    failed_rows: Vec<FailedDumpRow>,
}

#[derive(Debug, Serialize)]
struct MssqlDumpRowManifest {
    file_name: String,
    part_no: i32,
    data_size: i64,
    binary_bytes: usize,
    binary_path: Option<String>,
    inflated_path: Option<String>,
    module_text_path: Option<String>,
    metadata_xml_path: Option<String>,
    source_asset_path: Option<String>,
    #[serde(skip)]
    emitted_help: bool,
    #[serde(skip)]
    no_file_kind: Option<&'static str>,
    #[serde(skip)]
    omission_identity: Option<String>,
    #[serde(skip)]
    omission_failure: Option<String>,
    #[serde(skip)]
    warning_detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    warning: Option<&'static str>,
}

impl MssqlDumpRowManifest {
    fn source_outputs(&self) -> Vec<String> {
        [
            self.metadata_xml_path.as_ref(),
            self.module_text_path.as_ref(),
            self.source_asset_path.as_ref(),
        ]
        .into_iter()
        .flatten()
        .cloned()
        .collect()
    }

    // A written module does not discharge a withheld Form.xml. Prefer
    // the inventory's decoder detail to the route-only diagnostic.
    fn source_failure(&self, note: Option<&str>) -> Option<String> {
        if self.no_file_kind.is_some() || self.warning == Some(ORPHAN_DESCRIPTOR) {
            return None;
        }
        let reason = note.or(self.omission_failure.as_deref())?;
        let identity = self
            .omission_identity
            .as_deref()
            .unwrap_or("kind=unknown name=unknown");
        Some(format!("{reason} [id={} {identity}]", self.file_name))
    }
}

#[doc(hidden)]
pub use export_lock::{ExportLock, ExportLocks, WARNING as EXPORT_LOCK_WARNING};

mod export_lock {
    //! Try to exclude other writers before inventory recovery and selection.
    //! The scratch lock belongs to a single stage and cannot serialize two scans.

    use std::cell::Cell;
    use std::fs;
    use std::io;
    use std::path::{Path, PathBuf};

    use anyhow::{Context, Result, ensure};

    #[cfg(not(windows))]
    type Handle = fs::File;
    #[cfg(windows)]
    type Handle = std::os::windows::io::OwnedHandle;

    /// The OS releases the handle on process exit. No entry in the tree or write
    /// permission on its parent is needed.
    pub struct ExportLock {
        pub(crate) root: PathBuf,
        handle: Option<Handle>,
    }

    pub(super) enum Outcome {
        Taken(Handle),
        Held,
        Unsupported,
    }

    pub const WARNING: &str =
        "the directory cannot be locked here, do not run two exports into it at once";

    /// One warning per command, even when it replaces multiple extension folders.
    #[derive(Default)]
    pub struct ExportLocks {
        warned: Cell<bool>,
        defer_stderr: bool,
    }

    impl ExportLocks {
        /// CF failures already print their entire JSON report on stderr.
        pub fn deferred() -> Self {
            Self {
                defer_stderr: true,
                ..Self::default()
            }
        }

        pub fn warnings(&self) -> Vec<String> {
            warnings(self.warned.get())
        }

        pub fn acquire(&self, output: &Path) -> Result<ExportLock> {
            self.acquire_with(output, lock_directory)
        }

        pub(super) fn acquire_with(
            &self,
            output: &Path,
            attempt: impl FnOnce(&Path) -> io::Result<Outcome>,
        ) -> Result<ExportLock> {
            let root = fs::canonicalize(output)?;
            ensure!(
                root.is_dir(),
                std::io::Error::new(
                    std::io::ErrorKind::NotADirectory,
                    format!(
                        "output path exists and is not a directory: {}",
                        output.display()
                    ),
                )
            );
            let handle = match attempt(&root)
                .with_context(|| format!("cannot lock export directory {}", output.display()))?
            {
                Outcome::Taken(handle) => Some(handle),
                Outcome::Held => {
                    anyhow::bail!("another export is already running in {}", output.display())
                }
                Outcome::Unsupported => {
                    if !self.warned.replace(true) && !self.defer_stderr {
                        eprintln!("[WARN] {WARNING}");
                    }
                    None
                }
            };
            Ok(ExportLock { root, handle })
        }

        /// Do not create an output just to probe the platform or validate a base.
        pub fn existing(&self, output: &Path) -> Result<Option<ExportLock>> {
            if output.try_exists()? {
                self.acquire(output).map(Some)
            } else {
                Ok(None)
            }
        }
    }

    fn warnings(unsupported: bool) -> Vec<String> {
        if unsupported {
            vec![WARNING.to_owned()]
        } else {
            Vec::new()
        }
    }

    impl ExportLock {
        pub fn acquire(output: &Path) -> Result<Self> {
            ExportLocks::default().acquire(output)
        }

        pub fn existing(output: &Path) -> Result<Option<Self>> {
            ExportLocks::default().existing(output)
        }

        pub fn warnings(&self) -> Vec<String> {
            warnings(self.handle.is_none())
        }

        pub fn check(&self, output: &Path) -> Result<()> {
            ensure!(
                fs::canonicalize(output)? == self.root,
                "export destination changed while locked: {}",
                output.display()
            );
            Ok(())
        }
    }

    // Only classify errors from the lock primitive. Opening or resolving the
    // directory must succeed even when its filesystem cannot lock directories.
    pub(super) fn classify(error: io::Error) -> io::Result<Outcome> {
        if error.kind() == io::ErrorKind::WouldBlock {
            return Ok(Outcome::Held);
        }
        // Fallback for filesystems that refuse to lock a directory opened for
        // reading. ENOTSUP may alias EOPNOTSUPP.
        #[cfg(unix)]
        if let Some(code) = error.raw_os_error()
            && [
                libc::EBADF,
                libc::ENOLCK,
                libc::EOPNOTSUPP,
                libc::ENOTSUP,
                libc::ENOSYS,
                libc::EINVAL,
            ]
            .contains(&code)
        {
            return Ok(Outcome::Unsupported);
        }
        #[cfg(windows)]
        if let Some(code) = error.raw_os_error() {
            use windows_sys::Win32::Foundation::{
                ERROR_ALREADY_EXISTS, ERROR_CALL_NOT_IMPLEMENTED, ERROR_INVALID_FUNCTION,
                ERROR_LOCK_VIOLATION, ERROR_NOT_SUPPORTED, ERROR_SHARING_VIOLATION,
            };
            match code as u32 {
                ERROR_ALREADY_EXISTS | ERROR_LOCK_VIOLATION | ERROR_SHARING_VIOLATION => {
                    return Ok(Outcome::Held);
                }
                ERROR_NOT_SUPPORTED | ERROR_INVALID_FUNCTION | ERROR_CALL_NOT_IMPLEMENTED => {
                    return Ok(Outcome::Unsupported);
                }
                _ => {}
            }
        }
        Err(error)
    }

    #[cfg(not(windows))]
    fn lock_directory(root: &Path) -> io::Result<Outcome> {
        let file = fs::File::open(root)?;
        match file.try_lock() {
            Ok(()) => Ok(Outcome::Taken(file)),
            Err(fs::TryLockError::WouldBlock) => Ok(Outcome::Held),
            Err(fs::TryLockError::Error(error)) => classify(error),
        }
    }

    // LockFileEx cannot lock a directory. Atomically create a named kernel object
    // and hold its handle for the run. No thread ownership or wait is involved.
    #[cfg(windows)]
    fn lock_directory(root: &Path) -> io::Result<Outcome> {
        use sha2::{Digest, Sha256};
        use std::os::windows::io::FromRawHandle;
        use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
        use windows_sys::Win32::System::Threading::CreateMutexW;

        let key = Sha256::digest(root.as_os_str().as_encoded_bytes());
        let name: Vec<_> = format!("Global\\ibcmd-export-{key:x}\0")
            .encode_utf16()
            .collect();
        // SAFETY: the name is NUL-terminated, attributes are default and the
        // non-inheritable handle is transferred exactly once to OwnedHandle.
        let raw = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if raw.is_null() {
            return classify(io::Error::last_os_error());
        }
        let status = unsafe { GetLastError() };
        let handle = unsafe { Handle::from_raw_handle(raw) };
        if status == ERROR_ALREADY_EXISTS {
            Ok(Outcome::Held)
        } else {
            Ok(Outcome::Taken(handle))
        }
    }
}

/// The export with no hooks. It has no reader of the stored objects, so it
/// refuses `--object`; the command line runs `crate::stored_objects`'
/// `dump_config`, which gives the export that reader.
pub fn dump_config(args: &MssqlDumpConfigArgs) -> Result<MssqlDumpConfigReport> {
    dump_config_with(args, DumpHooks::default())
}

#[doc(hidden)]
pub fn dump_config_with_sql(
    args: &MssqlDumpConfigArgs,
    sql_override: Option<crate::sql::SqlExec>,
) -> Result<MssqlDumpConfigReport> {
    dump_config_with(
        args,
        DumpHooks {
            rows_snapshot: None,
            sql: sql_override,
            object_recursion: None,
            select_objects: None,
            native_versions: false,
            sink: None,
        },
    )
}

/// What a long-lived caller (the editor server, `crate::server`, through
/// `crate::stored_objects`) hands the export besides its arguments. The
/// default is the command line's export.
#[derive(Default)]
#[doc(hidden)]
pub struct DumpHooks {
    /// Capability-checked immutable Config rows, through the existing offline reader.
    pub rows_snapshot: Option<Arc<BTreeMap<String, Arc<Vec<u8>>>>>,
    /// The database handle to read with, whose connections the caller keeps
    /// between runs, instead of one built from the arguments' login. Not
    /// used with `--rows-dir`.
    pub sql: Option<crate::sql::SqlExec>,
    /// Native objects supplies explicit recursion; None retains the custom
    /// --object contract (owned descendants, Configuration itself only).
    pub object_recursion: Option<bool>,
    /// The rows of `--object`'s objects, which the caller selects (the root's
    /// `stored_objects`, from its inventory of the stored objects). Without
    /// one, an export given `--object` is refused before it begins.
    pub select_objects: Option<ObjectSelector>,
    /// Native incremental export compares stored versions across XML headers.
    pub native_versions: bool,
    /// Where the files go instead of `output_dir`: nothing is written to the
    /// disk -- no folder prepared, no manifest, no raw rows -- and
    /// `output_dir` only names the files the sink receives.
    pub sink: Option<Arc<dyn FileSink>>,
}

/// Selects the rows of the named objects (`--object`) through the view the
/// export has begun: the table, the full names and the hooks' recursion.
#[doc(hidden)]
pub type ObjectSelector = fn(&ConfigTable<'_>, &[String], Option<bool>) -> Result<BTreeSet<String>>;

/// The Config table as a reader outside the export (`crate::stored_objects`,
/// the tree of a configuration) reads it: through the export's own reads, so
/// a `--rows-dir` folder answers as SQL Server does and an active dynamic
/// generation's rows are read under their plain names.
#[doc(hidden)]
pub struct ConfigTable<'a> {
    sql: &'a crate::sql::SqlExec,
    database: &'a str,
    main_configuration: bool,
}

impl<'a> ConfigTable<'a> {
    /// The table a running export reads: its folder active, its view begun.
    pub(crate) fn active(sql: &'a crate::sql::SqlExec, database: &'a str) -> Self {
        Self {
            sql,
            database,
            main_configuration: false,
        }
    }

    pub(crate) fn main(sql: &'a crate::sql::SqlExec, database: &'a str) -> Self {
        Self {
            sql,
            database,
            main_configuration: true,
        }
    }

    /// Fingerprint the active versions row without enumerating Config.
    /// For a single part, SQL Server can hash the bytes without sending them.
    /// Multipart rows and servers with a limited HASHBYTES use the row reader.
    #[doc(hidden)]
    pub fn plain_active_versions_digest(&self) -> Result<Option<String>> {
        use crate::sql::{SqlBackend, SqlValue};
        use sha2::{Digest, Sha256};

        if let SqlBackend::Client(client) = self.sql.backend() {
            let table = MssqlConfigurationTableRole::Current.sql_name();
            let database = quote_ident(self.database);
            let query = format!(
                "SELECT CASE WHEN COUNT_BIG(*) = 1 AND MIN(PartNo) = 0 \
                 AND DATALENGTH(MIN(FileName)) = DATALENGTH(N'versions') \
                 AND CONVERT(varbinary(max), MIN(FileName)) = CONVERT(varbinary(max), N'versions') \
                 AND MIN(DataSize) = MIN(DATALENGTH(BinaryData)) \
                 THEN MIN(CONVERT(varchar(64), HASHBYTES('SHA2_256', BinaryData), 2)) END \
                 FROM {database}.dbo.{table} \
                 WHERE FileName IN (N'versions', N'{DYNAMIC_UPDATE_MARKER_ROW}')"
            );
            if let Ok(Some(SqlValue::Text(hash))) = client.query_scalar(&query, &[]) {
                return Ok(Some(hash.to_ascii_lowercase()));
            }
        }

        let mut rows = self.rows(&BTreeSet::from([
            "versions".to_owned(),
            DYNAMIC_UPDATE_MARKER_ROW.to_owned(),
        ]))?;
        if rows.contains_key(DYNAMIC_UPDATE_MARKER_ROW) {
            return Ok(None);
        }
        Ok(rows
            .remove("versions")
            .map(|bytes| format!("{:x}", Sha256::digest(bytes))))
    }

    /// Every published row name. Installs the table's view for the reads
    /// that follow in the scope (see [`with_rows_dir_table`]).
    pub fn names(&self) -> Result<BTreeSet<String>> {
        self.names_with_storage_view().map(|(names, _)| names)
    }

    /// Stored rows belonging to one physical object in a plain active SQL view.
    #[doc(hidden)]
    pub fn active_names_under(&self, id: uuid::Uuid) -> Result<Option<BTreeSet<String>>> {
        if self.main_configuration {
            return Ok(None);
        }
        let crate::sql::SqlBackend::Client(client) = self.sql.backend() else {
            return Ok(None);
        };
        let table = MssqlConfigurationTableRole::Current.sql_name();
        let database = quote_ident(self.database);
        let id = id.to_string();
        let prefix = format!("{id}.");
        let query = format!(
            "SELECT DISTINCT FileName FROM {database}.dbo.{table} \
             WHERE FileName = N'{id}' OR FileName LIKE N'{prefix}%'"
        );
        let names = client
            .query_rows(&query, &[])?
            .into_iter()
            .map(|mut row| row.take_text(0))
            .collect::<Result<BTreeSet<_>>>()?;
        if names
            .iter()
            .any(|name| name != &id && !name.starts_with(&prefix))
        {
            return Ok(None);
        }
        Ok(Some(names))
    }

    /// Published names and whether their inventory was read without a generation marker.
    #[doc(hidden)]
    pub fn names_with_storage_view(&self) -> Result<(BTreeSet<String>, bool)> {
        let table = MssqlConfigurationTableRole::Current.sql_name();
        let headers = fetch_row_headers(self.sql, self.database, table, &BTreeSet::new())?;
        let plain_active = !self.main_configuration
            && !headers
                .iter()
                .any(|row| row.file_name == DYNAMIC_UPDATE_MARKER_ROW);
        let headers = install_storage_overlay(
            self.sql,
            self.database,
            table,
            &BTreeSet::new(),
            headers,
            self.main_configuration,
        )?;
        Ok((
            headers.into_iter().map(|header| header.file_name).collect(),
            plain_active,
        ))
    }

    /// Native selection can distinguish genuine empty PostgreSQL storage
    /// from an empty overlay of a pending/incomplete configuration. Other
    /// backends keep their existing selection protocol.
    pub fn names_for_postgres_selection(&self) -> Result<(BTreeSet<String>, bool)> {
        let names = self.names()?;
        let genuinely_empty = self.main_configuration
            && names.is_empty()
            && offline_rows::active().is_some_and(|rows| rows.empty_postgres_main());
        Ok((names, genuinely_empty))
    }

    /// The named rows as stored (raw deflate for most), each assembled from
    /// its parts; a name the table lacks is left out.
    pub fn rows(&self, names: &BTreeSet<String>) -> Result<BTreeMap<String, Vec<u8>>> {
        let mut rows = BTreeMap::<String, Vec<u8>>::new();
        if names.is_empty() {
            return Ok(rows);
        }
        let table = MssqlConfigurationTableRole::Current.sql_name();
        for row in fetch_binary_rows(self.sql, self.database, table, names, false)? {
            rows.entry(row.file_name).or_default().extend(row.binary);
        }
        Ok(rows)
    }
}

/// Runs `read` on the Config table of a folder of stored rows
/// (`--rows-dir`): the folder answers every read while it runs, and the view
/// it installs ends with it.
#[doc(hidden)]
pub fn with_rows_dir_table<T>(
    dir: &Path,
    read: impl FnOnce(&ConfigTable<'_>) -> Result<T>,
) -> Result<T> {
    let _active = offline_rows::activate(dir)?;
    let _views = dynamic_generation::StorageViewScope::begin("");
    let sql = crate::sql::SqlExec::detached("a rows folder answers every read itself");
    read(&ConfigTable::active(&sql, ""))
}

/// Runs a bounded immutable snapshot through the same offline Config table reader.
#[doc(hidden)]
pub fn with_memory_rows_table<T>(
    rows: &BTreeMap<String, Arc<Vec<u8>>>,
    read: impl FnOnce(&ConfigTable<'_>) -> Result<T>,
) -> Result<T> {
    let _active = offline_rows::activate_rows(offline_rows::OfflineRows::from_memory(
        rows.iter()
            .map(|(name, bytes)| (name.clone(), bytes.clone())),
    ))?;
    let _views = dynamic_generation::StorageViewScope::begin("");
    let sql = crate::sql::SqlExec::detached("immutable rows answer every read");
    read(&ConfigTable::active(&sql, ""))
}

#[doc(hidden)]
pub use file_infobase::FileDbReadScope;

#[cfg(feature = "test-fixtures")]
pub(crate) fn file_db_read_scope_active() -> bool {
    file_infobase::read_scope_active()
}

#[cfg(feature = "test-fixtures")]
pub(crate) fn file_db_fresh_load_count() -> usize {
    file_infobase::fresh_load_count()
}

/// Reads a real file infobase through the same effective CONFIG/CONFIGSAVE view as export.
#[doc(hidden)]
pub fn with_file_db_table<T>(
    path: &Path,
    read: impl FnOnce(&ConfigTable<'_>) -> Result<T>,
) -> Result<T> {
    let _active = offline_rows::activate_shared(file_infobase::read_rows(path)?)?;
    let _views = dynamic_generation::StorageViewScope::begin("");
    let sql = crate::sql::SqlExec::detached("a file infobase answers every read itself");
    read(&ConfigTable::active(&sql, ""))
}

/// Snapshot the same effective file database view as export, without reopening a path.
#[doc(hidden)]
pub fn file_db_rows_from_reader(
    db: &mut ibcmd_filedb::FileDb,
) -> Result<BTreeMap<String, Arc<Vec<u8>>>> {
    effective_file_db_snapshot(file_infobase::load_from_reader(db)?)
}

fn effective_file_db_snapshot(
    rows: offline_rows::OfflineRows,
) -> Result<BTreeMap<String, Arc<Vec<u8>>>> {
    ibcmd_cancel::exclusive(|| {
        let _active = offline_rows::activate_rows(rows)?;
        let _views = dynamic_generation::StorageViewScope::begin("");
        let sql = crate::sql::SqlExec::detached("a descriptor snapshot answers every read itself");
        let table = ConfigTable::active(&sql, "");
        let names = table.names()?;
        Ok(table
            .rows(&names)?
            .into_iter()
            .map(|(name, bytes)| (name, Arc::new(bytes)))
            .collect())
    })
}

#[cfg(test)]
mod descriptor_snapshot_tests {
    use super::*;
    #[cfg_attr(
        not(unix),
        expect(dead_code, reason = "moved verbatim in #559; cleanup later")
    )]
    fn snapshot(rows: BTreeMap<String, Arc<Vec<u8>>>) -> BTreeMap<String, Arc<Vec<u8>>> {
        #[cfg(unix)]
        {
            use std::{fs, io::Read};
            struct Scratch(std::path::PathBuf);
            impl Drop for Scratch {
                fn drop(&mut self) {
                    if !crate::test_scratch::keep_fixtures() {
                        let _ = fs::remove_dir_all(&self.0);
                    }
                }
            }
            let path = std::env::temp_dir()
                .join(format!("descriptor-generation-{}", uuid::Uuid::new_v4()));
            fs::create_dir(&path).unwrap();
            let scratch = Scratch(path);
            let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("tests/fixtures/file-infobase/tiny.1CD.gz");
            let mut bytes = Vec::new();
            flate2::read::GzDecoder::new(fs::File::open(fixture).unwrap())
                .read_to_end(&mut bytes)
                .unwrap();
            fs::write(scratch.0.join("1Cv8.1CD"), bytes).unwrap();
            let records = rows
                .into_iter()
                .map(|(file_name, bytes)| ibcmd_filedb::ConfigRow {
                    file_name,
                    part_no: 0,
                    creation: ibcmd_filedb::Timestamp::now_utc(),
                    modified: ibcmd_filedb::Timestamp::now_utc(),
                    attributes: 0,
                    data_size: bytes.len() as u64,
                    binary: bytes.as_ref().clone(),
                })
                .collect::<Vec<_>>();
            ibcmd_filedb::replace_config_table(&scratch.0, "CONFIG", &records).unwrap();
            ibcmd_filedb::replace_config_table(&scratch.0, "CONFIGSAVE", &[]).unwrap();
            let descriptor = fs::File::open(scratch.0.join("1Cv8.1CD")).unwrap();
            let mut db = ibcmd_filedb::FileDb::from_file(descriptor).unwrap();
            assert!(db.config_headers("CONFIGSAVE").unwrap().is_empty());
            let descriptor = file_db_rows_from_reader(&mut db).unwrap();
            drop(db);
            ibcmd_cancel::exclusive(|| -> Result<BTreeMap<String, Arc<Vec<u8>>>> {
                let read = || -> Result<BTreeMap<String, Arc<Vec<u8>>>> {
                    with_file_db_table(&scratch.0, |table| {
                        let names = table.names()?;
                        Ok(table
                            .rows(&names)?
                            .into_iter()
                            .map(|(name, bytes)| (name, Arc::new(bytes)))
                            .collect())
                    })
                };
                let fresh = read()?;
                assert_eq!(descriptor, fresh, "descriptor and path readers must agree");
                let scope = FileDbReadScope::begin(&scratch.0)?;
                let scoped = read()?;
                assert_eq!(
                    fresh, scoped,
                    "raw-row reuse must preserve the active-generation view"
                );
                drop(scope);
                Ok(scoped)
            })
            .unwrap()
        }
        #[cfg(not(unix))]
        {
            effective_file_db_snapshot(offline_rows::OfflineRows::from_memory(rows)).unwrap()
        }
    }
    #[test]
    fn snapshot_uses_active_generation_and_preserves_no_marker_semantics() {
        // Table views are process-global; isolate this canonical-reader fixture
        // from legacy SQL mocks rather than sharing their mutable state.
        const CHILD: &str = "IBCMD_DESCRIPTOR_SNAPSHOT_TEST_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "mssql_dump::descriptor_snapshot_tests::snapshot_uses_active_generation_and_preserves_no_marker_semantics", "--nocapture"])
                .env(CHILD, "1").output().unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                stdout.contains("test result: ok. 1 passed; 0 failed;"),
                "{stdout}"
            );
            return;
        }
        let generation = "b627e390-8fad-4a95-afe6-674f54813188";
        let base = "a627e390-8fad-4a95-afe6-674f54813188";
        let versions = |generation: &str, names: &[&str]| {
            let mut text = format!("{{1,{},\"\",{generation}", names.len());
            for name in names {
                text.push_str(&format!(",\"{name}\",{base}"));
            }
            text.push('}');
            use std::io::Write;
            let mut encoder =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(text.as_bytes()).unwrap();
            Arc::new(encoder.finish().unwrap())
        };
        let mut rows = BTreeMap::from([
            ("a".to_owned(), Arc::new(b"old".to_vec())),
            (
                format!("a_dynupdate_{generation}"),
                Arc::new(b"active".to_vec()),
            ),
            ("gone".to_owned(), Arc::new(b"obsolete".to_vec())),
            ("versions".to_owned(), versions(base, &["a", "gone"])),
            (
                format!("versions_dynupdate_{generation}"),
                versions(generation, &["a"]),
            ),
        ]);
        let without_marker =
            effective_file_db_snapshot(offline_rows::OfflineRows::from_memory(rows.clone()))
                .unwrap();
        assert_eq!(
            without_marker, rows,
            "no marker must preserve all raw names"
        );
        rows.insert(
            "DynamicallyUpdated".into(),
            Arc::new(format!("{{1,1,{generation}}}").into_bytes()),
        );
        let effective =
            effective_file_db_snapshot(offline_rows::OfflineRows::from_memory(rows.clone()))
                .unwrap();
        assert_eq!(effective["a"].as_slice(), b"active");
        assert_eq!(
            effective["versions"],
            rows[&format!("versions_dynupdate_{generation}")]
        );
        assert_eq!(
            effective.keys().map(String::as_str).collect::<Vec<_>>(),
            ["DynamicallyUpdated", "a", "versions"]
        );
        // The measured file-db writer refuses names longer than 43 chars;
        // generation aliases exceed that even with a one-letter stem. Do not
        // weaken that guard or manufacture an invalid index for this reader test.
        // Test the descriptor loader's empty CONFIGSAVE route independently,
        // with/no marker, and the alias read policy above with exact raw rows.
        #[cfg(unix)]
        {
            let mut plain = rows
                .into_iter()
                .filter(|(name, _)| !name.contains("_dynupdate_"))
                .collect::<BTreeMap<_, _>>();
            for marker in [true, false] {
                if !marker {
                    plain.remove("DynamicallyUpdated");
                }
                let expected = effective_file_db_snapshot(offline_rows::OfflineRows::from_memory(
                    plain.clone(),
                ))
                .unwrap();
                assert_eq!(snapshot(plain.clone()), expected);
            }
        }
    }
}

/// Runs `read` on the Config table of `database`; the view it installs ends
/// with it.
#[doc(hidden)]
pub fn with_database_table<T>(
    sql: &crate::sql::SqlExec,
    database: &str,
    read: impl FnOnce(&ConfigTable<'_>) -> Result<T>,
) -> Result<T> {
    let _views = dynamic_generation::StorageViewScope::begin(database);
    read(&ConfigTable::active(sql, database))
}

/// Main CONFIG + completed CONFIGSAVE table view through the existing read-only overlay.
#[doc(hidden)]
pub fn with_main_database_table<T>(
    sql: &crate::sql::SqlExec,
    database: &str,
    read: impl FnOnce(&ConfigTable<'_>) -> Result<T>,
) -> Result<T> {
    let _views = dynamic_generation::StorageViewScope::begin(database);
    read(&ConfigTable::main(sql, database))
}

/// [`dump_config`] with the caller's [`DumpHooks`]: the same export, the
/// same arguments.
#[doc(hidden)]
pub fn dump_config_with(
    args: &MssqlDumpConfigArgs,
    hooks: DumpHooks,
) -> Result<MssqlDumpConfigReport> {
    dump_config_with_lock(args, hooks, None)
}

/// Carry a destination lock taken before platform probing into the exporter.
#[doc(hidden)]
pub fn dump_config_with_lock(
    args: &MssqlDumpConfigArgs,
    hooks: DumpHooks,
    lock: Option<&ExportLock>,
) -> Result<MssqlDumpConfigReport> {
    dump_config_with_options(args, hooks, DescriptorScope::Export, lock)
}

/// Validate an editor's selected map using the model exporter.
#[doc(hidden)]
pub fn dump_config_with_selected_validation(
    args: &MssqlDumpConfigArgs,
    hooks: DumpHooks,
) -> Result<MssqlDumpConfigReport> {
    dump_config_with_options(args, hooks, DescriptorScope::Validate(None), None)
}

/// Point reads validate only the descriptor actually returned, on the same raw
/// row bytes as its writer. Asset/child completeness stays diagnostic here.
#[doc(hidden)]
pub fn dump_config_with_descriptor_validation(
    args: &MssqlDumpConfigArgs,
    hooks: DumpHooks,
    path: &str,
) -> Result<MssqlDumpConfigReport> {
    dump_config_with_options(args, hooks, DescriptorScope::Validate(Some(path)), None)
}

#[derive(Clone, Copy)]
enum DescriptorScope<'a> {
    Export,
    Validate(Option<&'a str>),
}

fn dump_config_with_options(
    args: &MssqlDumpConfigArgs,
    hooks: DumpHooks,
    scope: DescriptorScope<'_>,
    lock: Option<&ExportLock>,
) -> Result<MssqlDumpConfigReport> {
    if args.chart_series_names != MoxelChartSeriesAutomaticName::Stored
        && (args.base.is_some() || args.sync)
    {
        bail!(
            "--chart-series-names=russian|english requires a full export without --base or --sync"
        );
    }
    if args.chart_series_names != MoxelChartSeriesAutomaticName::Stored
        && !args.extract_metadata_xml
    {
        bail!("--chart-series-names=russian|english requires --extract-metadata-xml");
    }
    if !args.objects.is_empty() && hooks.select_objects.is_none() {
        bail!(
            "--object is selected by the caller's reader of the stored objects, and this export \
             was given none"
        );
    }
    // Check before opening the journal, including runs that only write a manifest.
    if hooks.sink.is_none() && args.output_dir.is_file() {
        bail!(
            "output path exists and is not a directory: {}",
            args.output_dir.display()
        );
    }
    // Recovery may remove a completed sync marker, even for a --base patch.
    // Exclude other writers before opening the journal or reading any rows.
    let needs_lock = hooks.sink.is_none() && (args.sync || args.overwrite || args.base.is_some());
    let acquired = if needs_lock && lock.is_none() {
        ExportLock::existing(&args.output_dir)?
    } else {
        None
    };
    let destination = lock.or(acquired.as_ref());
    if let Some(lock) = destination {
        lock.check(&args.output_dir)?;
    }
    if args.overwrite && hooks.sink.is_none() {
        ibcmd_xml::source_tree::check_overwrite(&args.output_dir)?;
    }
    let password_marker = if args.sql_user.is_none() {
        password_source_marker(PASSWORD_SOURCE_NONE)
    } else if args.sql_pwd.as_ref().is_some_and(|value| !value.is_empty()) {
        password_source_marker(PASSWORD_SOURCE_INLINE)
    } else {
        password_source_marker(PASSWORD_SOURCE_ENVIRONMENT)
    };
    let subprocess_journal = begin_subprocess_journal(
        &password_marker,
        &args.server,
        &args.database,
        args.runtime_journal.as_deref(),
    )?;
    match dump_config_inner(args, hooks, scope, destination) {
        Ok(report) => {
            subprocess_journal.finish_passed()?;
            Ok(report)
        }
        Err(error) => {
            if let Err(journal_error) = subprocess_journal.finish_failed(&error) {
                return Err(error).context(format!(
                    "also failed to finalize subprocess journal: {journal_error:#}"
                ));
            }
            Err(error)
        }
    }
}

/// Export and its compatibility probe share a validating TLS policy. Explicit
/// caller-owned SqlExec hooks retain their own policy; no connection is opened here.
fn sql_for_export(
    args: &MssqlDumpConfigArgs,
    password: Option<&str>,
) -> Result<crate::sql::SqlExec> {
    crate::sql::SqlExec::from_options(crate::sql::SqlOptions {
        sqlcmd: args.sqlcmd.as_deref(),
        bcp: args.bcp_executable.as_deref(),
        server: &args.server,
        user: args.sql_user.as_deref(),
        password,
        password_env: &args.sql_pwd_env,
        trust_server_certificate: args.trust_server_certificate,
    })
}

#[cfg(test)]
mod export_tls_tests {
    use super::*;
    use clap::Parser;

    /// `mssql-dump-config`'s arguments, parsed as the command line parses
    /// them (the subcommand's name is the program name here).
    #[derive(Parser)]
    struct Command {
        #[command(flatten)]
        args: MssqlDumpConfigArgs,
    }

    #[test]
    fn export_sql_constructor_validates_certificates_for_built_in_and_external_backends() {
        for external in [false, true] {
            let mut argv = vec![
                "ibcmd-rs",
                "mssql-dump-config",
                "--server",
                "sql.example.invalid",
                "--database",
                "demo",
                "--sql-user",
                "fixture-user",
                "--sql-pwd",
                "fixture-password",
                "--output-dir",
                "unused",
            ];
            if external {
                argv.extend(["--sqlcmd", "sqlcmd"]);
            }
            let args = Command::try_parse_from(&argv[1..]).unwrap().args;
            let sql = sql_for_export(&args, args.sql_pwd.as_deref()).unwrap();
            assert!(
                !sql.trust_server_certificate(),
                "export/probe must validate certificates"
            );
            assert_eq!(sql.tools().is_some(), external);
            assert_eq!(sql.user(), Some("fixture-user"));
        }
    }
}

#[cfg(test)]
mod object_selector_tests {
    use super::*;
    use clap::Parser;

    #[derive(Parser)]
    struct Command {
        #[command(flatten)]
        args: MssqlDumpConfigArgs,
    }

    /// Without a selector, an export given `--object` is refused before it
    /// writes anything: no journal, no output folder.
    #[test]
    fn an_object_export_without_a_selector_is_refused_before_it_writes() {
        let scratch = crate::test_scratch::TestScratch::new("object-selector");
        let out = scratch.join("out");
        let journal = scratch.join("journal.json");
        let mut argv = vec!["mssql-dump-config".into(), "--rows-dir".into()];
        argv.push(scratch.join("rows").into_os_string());
        argv.extend(["--object".into(), "Catalog.Банки".into()]);
        argv.extend(["--runtime-journal".into(), journal.clone().into_os_string()]);
        argv.extend(["-o".into(), out.clone().into_os_string()]);
        let args = Command::try_parse_from(argv).unwrap().args;

        let error = dump_config(&args).unwrap_err();

        assert_eq!(
            error.to_string(),
            "--object is selected by the caller's reader of the stored objects, and this export \
             was given none"
        );
        assert!(!out.exists() && !journal.exists());
    }
}

fn dump_config_inner(
    args: &MssqlDumpConfigArgs,
    hooks: DumpHooks,
    scope: DescriptorScope<'_>,
    destination: Option<&ExportLock>,
) -> Result<MssqlDumpConfigReport> {
    let replacing = hooks.sink.is_none() && args.overwrite && !profile_indexes_only();
    let has_existing_tree = || -> Result<bool> {
        Ok(args.output_dir.try_exists()?
            && fs::read_dir(&args.output_dir)
                .with_context(|| {
                    format!("cannot read output directory {}", args.output_dir.display())
                })?
                .next()
                .transpose()?
                .is_some())
    };
    // Reserve the actual sibling before reading the snapshot. The destination
    // itself may be writable even when its parent is not.
    let reserve_diagnostics = args.collect_all_source_asset_diagnostics
        && args.write_manifest
        && (args.require_complete_root_metadata || args.require_complete_source_assets);
    let mut diagnostics = (reserve_diagnostics && replacing && has_existing_tree()?)
        .then(|| CandidateDirectory::reserve(&args.output_dir))
        .transpose()?;
    // Lab aid: `IBCMD_RS_EXTENSION_MODE=1` runs this export as an extension
    // export's converters run (rows written by `IBCMD_RS_EXTENSION_NORMALIZED_ROWS_OUT`),
    // to probe one row without a database.
    let _extension_probe = std::env::var_os("IBCMD_RS_EXTENSION_MODE")
        .filter(|value| !value.is_empty())
        .map(|_| extension::activate(extension::ExtensionContext::default()))
        .transpose()?;
    // `--rows-dir`: every Config read of this run comes from the folder and
    // no query reaches a server.
    let _offline_rows = if let Some(rows) = &hooks.rows_snapshot {
        Some(offline_rows::activate_rows(
            offline_rows::OfflineRows::from_memory(
                rows.iter()
                    .map(|(name, bytes)| (name.clone(), bytes.clone())),
            ),
        )?)
    } else {
        match (&args.rows_dir, &args.file_infobase) {
            (Some(dir), _) => {
                if args.include_config_save {
                    bail!("--rows-dir reads the Config table only; drop --include-config-save");
                }
                Some(offline_rows::activate(dir)?)
            }
            // `--file-infobase` (#373): the file infobase's rows, its completed
            // ConfigSave stage folded in, answer every read the same way.
            (None, Some(path)) => {
                if args.include_config_save {
                    bail!(
                        "--file-infobase publishes the main configuration; drop --include-config-save"
                    );
                }
                Some(offline_rows::activate_shared(file_infobase::read_rows(
                    path,
                )?)?)
            }
            // PostgreSQL rows are retained by the resolving operation and consumed once.
            (None, None) if args.postgres.is_some() => {
                if args.include_config_save {
                    bail!("a PostgreSQL export publishes the main configuration");
                }
                let target = args.postgres.as_ref().expect("checked above");
                Some(offline_rows::activate_shared(
                    postgres_infobase::load_published(target, args.postgres_snapshot.as_ref())?,
                )?)
            }
            (None, None) => {
                if args.database.trim().is_empty() {
                    bail!("--database is required unless --rows-dir or --file-infobase is given");
                }
                None
            }
        }
    };
    let legacy_adapter = MssqlLegacyAdapter::from_legacy_selector(args.source_version);
    let source_version = legacy_adapter.legacy_selector().ok_or_else(|| {
        anyhow!(
            "legacy MSSQL dump does not support XML dialect {}",
            legacy_adapter.xml_dialect()
        )
    })?;
    let mut selected_file_names =
        selected_file_names_from_args(&args.file_names, &args.file_name_lists)?;
    validate_root_metadata_gate_options(
        args.require_complete_root_metadata,
        args.extract_metadata_xml,
        &selected_file_names,
    )?;
    validate_source_asset_gate_options(
        args.require_complete_source_assets,
        args.extract_metadata_xml,
        args.no_binary_rows,
        &selected_file_names,
    )?;
    validate_collect_all_source_asset_diagnostics_options(
        args.collect_all_source_asset_diagnostics,
        args.extract_metadata_xml,
        args.no_binary_rows,
        &selected_file_names,
    )?;
    // Into a sink nothing is written: the output folder only names the files.
    let to_disk = hooks.sink.is_none();
    let write_binary_rows = to_disk && args.write_binary_rows && !args.no_binary_rows;
    if args.sync || args.base.is_some() {
        if !to_disk {
            bail!("--base and --sync update an output folder; an export into memory has none");
        }
        if !selected_file_names.is_empty()
            || !args.objects.is_empty()
            || !args.extract_metadata_xml
            || !args.extract_module_text
            || write_binary_rows
            || args.include_config_save
            || args.overwrite
        {
            bail!(
                "--base and --sync update a source export of the whole configuration: give \
                 --extract-metadata-xml --extract-module-text --no-binary-rows, and no \
                 --file-name, --file-name-list, --object, --include-config-save or --overwrite"
            );
        }
    }
    // For a new tree, wait until the source is readable. Take the lock
    // before the first inventory lookup, including a concurrently created tree.
    let created = if to_disk && destination.is_none() && (args.sync || args.overwrite) {
        incremental::prepare_output_dir(&args.output_dir)?;
        Some(ExportLock::acquire(&args.output_dir)?)
    } else {
        None
    };
    let destination = destination.or(created.as_ref());
    // `--base`/`--sync` (#362), read before anything is written: the base may
    // be the folder's own ConfigDumpInfo.xml.
    let incremental =
        incremental::IncrementalExport::load(args.base.as_deref(), args.sync, &args.output_dir)?
            .map(|plan| {
                if hooks.native_versions {
                    plan.use_native_versions()
                } else {
                    plan
                }
            });
    if incremental.is_some() {
        if !hooks.native_versions {
            incremental::prepare_output_dir(&args.output_dir)?;
        }
    } else if to_disk && !args.overwrite {
        prepare_output_dir(&args.output_dir, false)?;
    }
    // Each run resolves the dynamic generation of the database it was given and
    // its view ends with it: the reads that follow in this process (the
    // activation's) see the rows as they are stored (#409 F-2).
    let _views = dynamic_generation::StorageViewScope::begin(&args.database);

    let mut table_roles = vec![MssqlConfigurationTableRole::Current];
    if args.include_config_save {
        table_roles.push(MssqlConfigurationTableRole::Saved);
    }

    let password = sql_password(
        args.sql_user.as_deref(),
        args.sql_pwd.as_deref(),
        &args.sql_pwd_env,
    );
    // `--rows-dir` answers every read from its folder; no login is needed.
    let sql = if args.rows_dir.is_some() {
        crate::sql::SqlExec::detached("--rows-dir reads every row from its folder")
    } else if args.file_infobase.is_some() {
        crate::sql::SqlExec::detached("--file-infobase reads every row from the file infobase")
    } else if args.postgres.is_some() {
        crate::sql::SqlExec::detached("every row was read from the PostgreSQL database")
    } else if let Some(sql) = hooks.sql.clone() {
        sql
    } else {
        sql_for_export(args, password.as_deref())?
    };

    // `--object`: the rows of the named objects, as the editor server
    // selects them (`crate::stored_objects`), read through the view just
    // begun.
    if !args.objects.is_empty() {
        let table = if hooks.object_recursion.is_some() && args.main_configuration {
            ConfigTable::main(&sql, &args.database)
        } else {
            ConfigTable::active(&sql, &args.database)
        };
        let select_objects = hooks
            .select_objects
            .expect("an export given --object without a selector is refused first");
        selected_file_names.extend(select_objects(
            &table,
            &args.objects,
            hooks.object_recursion,
        )?);
    }

    let mut reports = Vec::new();
    let mut manifest_tables = Vec::new();
    let mut missing_files = Vec::new();
    let mut warnings = destination.map(ExportLock::warnings).unwrap_or_default();
    let mut total_timings = MssqlDumpTimingReport::default();
    let mut incremental_summary = None;
    let write_manifest = to_disk && args.write_manifest;
    // A body can fail after descriptor preflight. Hold both tables and their
    // manifest together until all rows have converted. Profiling writes only
    // its manifest and must never withdraw a source tree.
    let existing_tree = (replacing
        || (incremental.is_some() && args.collect_all_source_asset_diagnostics && write_manifest))
        && has_existing_tree()?;
    let overwrite = if replacing && existing_tree {
        if reserve_diagnostics && diagnostics.is_none() {
            diagnostics = Some(CandidateDirectory::reserve(&args.output_dir)?);
        }
        Some(crate::overwrite::Overwrite::prepare_locked(
            destination.context("missing overwrite lock")?,
        )?)
    } else {
        None
    };
    let output_dir = overwrite.as_ref().map_or_else(
        || args.output_dir.clone(),
        crate::overwrite::Overwrite::tree,
    );
    let before_publication = |error: anyhow::Error| {
        if overwrite.is_some() {
            error.context(
                "The previous export was kept. To inspect any partial output, \
                 export into a separate empty directory",
            )
        } else {
            error
        }
    };
    // An object selection remains a selection even if it yields no rows.
    let has_selection = !selected_file_names.is_empty() || !args.objects.is_empty();
    let mut current_descriptors =
        (args.include_config_save && args.extract_metadata_xml && !has_selection).then(Vec::new);
    for role in table_roles {
        let inventory_plan = MssqlExportInventoryPlan::new(
            role,
            has_selection,
            args.extract_metadata_xml,
            args.extract_module_text,
            write_binary_rows,
            !args.include_config_save,
        );
        let table = role.sql_name();
        let dumped = dump_table_rows_streamed(
            &sql,
            &args.database,
            &selected_file_names,
            inventory_plan,
            current_descriptors.as_mut(),
            &output_dir,
            to_disk && args.overwrite && role == MssqlConfigurationTableRole::Current,
            write_binary_rows,
            args.inflate,
            args.extract_module_text,
            args.extract_metadata_xml,
            source_version,
            args.chart_series_names,
            args.collect_all_source_asset_diagnostics,
            hooks.sink.clone(),
            args.main_configuration && !args.include_config_save,
            args.rows_dir.is_some() && role == MssqlConfigurationTableRole::Current,
            incremental
                .as_ref()
                .filter(|_| role == MssqlConfigurationTableRole::Current),
            hooks.object_recursion.is_some() && !args.objects.is_empty(),
            scope,
        );
        let mut dumped = dumped.map_err(before_publication)?;
        if dumped.incremental.is_some() {
            incremental_summary = dumped.incremental.take();
        }
        if inventory_plan.is_strict_current_identity()
            && args.require_complete_root_metadata
            && !args.collect_all_source_asset_diagnostics
        {
            dumped
                .metadata_root_inventory
                .ensure_complete(true)
                .context(format!(
                    "strict full {} root metadata check failed",
                    MssqlConfigurationTableRole::Current.sql_name()
                ))
                .map_err(before_publication)?;
        }
        warnings.append(&mut dumped.skipped_warnings);
        warnings.extend(dumped.rows.iter().filter_map(|row| {
            let code = row.warning?;
            let detail = match code {
                UNRESOLVED_PARENT_LIST => row.warning_detail.as_deref().unwrap_or(code),
                UNRESOLVED_PARENT_BODY => "vendor .cf has no unique supplier name",
                _ => "no source file written",
            };
            let identity = row
                .omission_identity
                .as_deref()
                .unwrap_or("kind=Configuration");
            Some(format!(
                "{code}: {detail} [id={} {identity}]",
                row.file_name
            ))
        }));
        reports.push(MssqlDumpedTableReport {
            table: table.to_string(),
            rows: dumped.rows.len(),
            binary_bytes: dumped.binary_bytes,
            inflated_rows: dumped.inflated_rows,
            module_text_rows: dumped.module_text_rows,
            metadata_xml_rows: dumped.metadata_xml_rows,
            source_asset_rows: dumped.source_asset_rows,
            source_assets: dumped.source_assets.clone(),
            metadata_root_inventory: dumped.metadata_root_inventory.clone(),
            timings: dumped.timings.clone(),
        });
        total_timings.add_assign(&dumped.timings);
        missing_files.extend(dumped.failed_rows.iter().map(|row| row.message.clone()));
        if write_manifest {
            manifest_tables.push(MssqlDumpTableManifest {
                table: table.to_string(),
                source_assets: dumped.source_assets,
                metadata_root_inventory: dumped.metadata_root_inventory,
                rows: dumped.rows,
                failed_rows: dumped.failed_rows,
            });
        }
    }
    let subprocess_journal = current_subprocess_calls();
    let mut source_assets = reports
        .first()
        .map(|report| report.source_assets.clone())
        .unwrap_or_default();
    for report in reports.iter().skip(1) {
        source_assets.merge(&report.source_assets);
    }

    let checks = if args.collect_all_source_asset_diagnostics {
        let root_metadata_inventory = reports
            .iter()
            .find(|report| report.table == MssqlConfigurationTableRole::Current.sql_name())
            .map(|report| &report.metadata_root_inventory);
        ensure_collect_all_strict_gates(
            root_metadata_inventory,
            args.require_complete_root_metadata,
            &source_assets,
            args.require_complete_source_assets,
            missing_files,
        )
    } else {
        source_assets
            .ensure_complete(args.require_complete_source_assets)
            .context("strict full source asset check failed")
    };

    if write_manifest {
        let manifest = MssqlDumpManifest {
            warnings: warnings.clone(),
            server: args.server.clone(),
            database: args.database.clone(),
            source_assets: source_assets.clone(),
            tables: manifest_tables,
            subprocess_journal,
        };
        let manifest_json = serde_json::to_string_pretty(&manifest)?;
        // Incremental writes have their own stage. A failed candidate must
        // never overwrite the manifest of the tree that survived the run.
        if existing_tree
            && args.collect_all_source_asset_diagnostics
            && let Err(error) = checks
        {
            let error = before_publication(error);
            let saved = diagnostics
                .map_or_else(|| CandidateDirectory::reserve(&args.output_dir), Ok)
                .and_then(|dir| dir.save(&manifest_json));
            return Err(match saved {
                Ok(path) => error.context(format!("Candidate manifest: {}", path.display())),
                Err(cause) => error.context(format!("Cannot save candidate manifest: {cause:#}")),
            });
        }
        let manifest_path = output_dir.join("manifest.json");
        fs::write(&manifest_path, manifest_json)
            .with_context(|| format!("failed to write {}", manifest_path.display()))
            .map_err(before_publication)?;
    }
    checks.map_err(before_publication)?;
    if let Some(stage) = overwrite {
        stage.publish()?;
    }

    Ok(MssqlDumpConfigReport {
        warnings,
        database: args.database.clone(),
        output_dir: args.output_dir.clone(),
        total_rows: reports.iter().map(|table| table.rows).sum(),
        total_binary_bytes: reports.iter().map(|table| table.binary_bytes).sum(),
        total_inflated_rows: reports.iter().map(|table| table.inflated_rows).sum(),
        total_module_text_rows: reports.iter().map(|table| table.module_text_rows).sum(),
        total_metadata_xml_rows: reports.iter().map(|table| table.metadata_xml_rows).sum(),
        total_source_asset_rows: reports.iter().map(|table| table.source_asset_rows).sum(),
        source_assets,
        timings: total_timings,
        tables: reports,
        incremental: incremental_summary,
    })
}

/// Each strict refusal leaves a separate manifest with server and database
/// names. Operators keep these directories out of Git and remove them after review.
struct CandidateDirectory(PathBuf);

impl CandidateDirectory {
    fn reserve(output: &Path) -> Result<Self> {
        let output = fs::canonicalize(output)?;
        let dir = output
            .parent()
            .context("no parent directory for the diagnostic export")?
            .join(format!(".ibcmd-diagnostics-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).with_context(|| {
            format!(
                "--collect-all-source-asset-diagnostics cannot create {} beside the export",
                dir.display()
            )
        })?;
        Ok(Self(dir))
    }

    fn save(&self, manifest: &str) -> Result<PathBuf> {
        let path = self.0.join("manifest.json");
        use std::io::Write;
        let mut target = fs::File::create_new(&path)
            .with_context(|| format!("cannot create {}", path.display()))?;
        target
            .write_all(manifest.as_bytes())
            .with_context(|| format!("cannot write {}", path.display()))?;
        Ok(path)
    }
}

impl Drop for CandidateDirectory {
    fn drop(&mut self) {
        // Remove only an unused reservation. A saved report keeps its directory.
        let _ = fs::remove_dir(&self.0);
    }
}

/// The rows an active dynamic generation of the Config table publishes under
/// another name, published name -> the alias row that holds its current
/// content (`versions` -> `versions_dynupdate_<generation>`). `marker` is the
/// payload of the `DynamicallyUpdated` row, `None` when the table has none.
/// A stage bases the rows it patches on these, so the ids it keeps are the
/// ones the storage now publishes.
#[doc(hidden)]
pub fn dynamic_generation_aliases<'a>(
    marker: Option<&[u8]>,
    file_names: impl IntoIterator<Item = &'a str>,
) -> Result<BTreeMap<String, String>> {
    let Some(marker) = marker else {
        return Ok(BTreeMap::new());
    };
    let history = dynamic_generation::dynamic_generation_history(marker)
        .ok_or_else(|| anyhow!("{} is not a generation history", DYNAMIC_UPDATE_MARKER_ROW))?;
    let overlay = dynamic_generation::storage_generation_overlay(&history, file_names);
    Ok(overlay
        .renames()
        .iter()
        .map(|(alias, published)| (published.clone(), alias.clone()))
        .collect())
}

/// The rows a state export starts from.
#[doc(hidden)]
pub enum StateBase<'a> {
    /// Nothing is stored: the staged rows are the whole configuration (a
    /// stage for an empty infobase, offline).
    Nothing,
    /// The caller already holds a checked, complete immutable Config snapshot.
    Memory(&'a BTreeMap<String, Arc<Vec<u8>>>),
    /// A folder of `<FileName>__part<N>.bin` files: the Config table as the
    /// lab keeps it (`IBCMD_RS_BASE_ROWS_DIR`).
    Folder(&'a Path),
    /// The Config table of a database, every part of every row.
    Database {
        sql: &'a crate::sql::SqlExec,
        database: &'a str,
    },
    /// The Config table of a database as a stage has already read it: part 0
    /// of every row. Only the rows stored in more than one part are read
    /// again, for their other parts -- the read of the whole table took
    /// 195 s on ERP УХ.
    Prefetched {
        part0: &'a std::collections::HashMap<String, Arc<Vec<u8>>>,
        sql: &'a crate::sql::SqlExec,
        database: &'a str,
    },
}

/// A row a stage writes into ConfigSave: its file name and stored bytes.
#[doc(hidden)]
pub struct StagedRow<'a> {
    pub file_name: &'a str,
    pub bytes: &'a [u8],
}

/// What exporting a staged state did.
#[derive(Debug, Clone, Default)]
#[doc(hidden)]
pub struct StateExportReport {
    /// Rows of the state: the stored ones as the storage publishes them, the
    /// staged ones in place of theirs.
    pub state_rows: usize,
    /// Milliseconds spent reading the stored rows and building the state.
    pub read_ms: u64,
    /// Milliseconds the export took.
    pub export_ms: u64,
}

/// Exports the configuration a stage would leave -- `staged` over the stored
/// rows (see [`offline_rows::OfflineRows::with_staged`]) -- through the model
/// export into `sink`, as the platform's export of that state would write it.
/// Nothing is written to disk and no query reaches a server but the one read
/// of the stored rows; `output_root` only names the files (the sink receives
/// `output_root` joined with each relative path). `ConfigDumpInfo.xml` is not
/// produced: it holds generation ids no stage keeps.
/// The caller must own the engine lock throughout this operation, as it uses
/// the same process-wide offline rows and storage views as editor exports.
#[doc(hidden)]
pub fn export_staged_state(
    base: StateBase<'_>,
    staged: &[StagedRow<'_>],
    removed: &[String],
    source_version: InfobaseConfigSourceVersion,
    output_root: &Path,
    sink: Arc<dyn FileSink>,
) -> Result<StateExportReport> {
    let started = Instant::now();
    // The state is exported from memory under no database's name; whatever that
    // export resolves ends with it.
    let _detached = dynamic_generation::StorageViewScope::begin("");
    let stored = match base {
        StateBase::Nothing => offline_rows::OfflineRows::from_memory(std::iter::empty()),
        StateBase::Memory(rows) => offline_rows::OfflineRows::from_memory(
            rows.iter()
                .map(|(name, bytes)| (name.clone(), Arc::clone(bytes))),
        ),
        StateBase::Folder(dir) => offline_rows::OfflineRows::load(dir)?,
        StateBase::Database { sql, database } => {
            // Every stored row: `with_staged` folds the generation history itself.
            let _stored = dynamic_generation::StorageViewScope::begin(database);
            offline_rows::OfflineRows::from_memory(
                fetch_all_config_rows(sql, database)?
                    .into_iter()
                    .map(|row| (row.file_name, Arc::new(row.binary))),
            )
        }
        StateBase::Prefetched {
            part0,
            sql,
            database,
        } => {
            let _stored = dynamic_generation::StorageViewScope::begin(database);
            let mut rows = part0
                .iter()
                .map(|(file_name, bytes)| (file_name.clone(), Arc::clone(bytes)))
                .collect::<BTreeMap<_, _>>();
            for row in fetch_multi_part_config_rows(sql, database)? {
                rows.insert(row.file_name, Arc::new(row.binary));
            }
            offline_rows::OfflineRows::from_memory(rows)
        }
    };
    let state = stored.with_staged(
        staged
            .iter()
            .map(|row| (row.file_name.to_owned(), Arc::new(row.bytes.to_vec()))),
        removed,
    )?;
    // The inventory can retire old base rows, never an incoming body.
    if let Some(row) = staged.iter().find(|row| !state.contains(row.file_name)) {
        bail!("Config versions does not list staged row {}", row.file_name);
    }
    let state_rows = state.len();
    let read_ms = elapsed_ms(started);

    let export_started = Instant::now();
    let dumped = {
        let _active = offline_rows::activate_rows(state)?;
        let sql = crate::sql::SqlExec::detached("a staged state is exported from memory");
        let plan = MssqlExportInventoryPlan::new(
            MssqlConfigurationTableRole::Current,
            false,
            true,
            true,
            false,
            false,
        );
        dump_table_rows_streamed(
            &sql,
            "",
            &BTreeSet::new(),
            plan,
            None,
            output_root,
            false,
            false,
            false,
            true,
            true,
            source_version,
            MoxelChartSeriesAutomaticName::Stored,
            false,
            Some(sink),
            // The state is the rows of the memory, not a database's tables.
            false,
            false,
            None,
            false,
            // The overlay is the complete post-import state. The platform accepts
            // references to removed objects even in descriptors outside the patch.
            DescriptorScope::Export,
        )
    };
    dumped?;
    Ok(StateExportReport {
        state_rows,
        read_ms,
        export_ms: elapsed_ms(export_started),
    })
}

/// Every row of the Config table, assembled from its parts, read the way the
/// export reads it: in batches of contiguous names, each on several
/// connections when the client allows.
fn fetch_all_config_rows(
    sql: &crate::sql::SqlExec,
    database: &str,
) -> Result<Vec<BinaryConfigRow>> {
    let table = MssqlConfigurationTableRole::Current.sql_name();
    let headers = fetch_row_headers(sql, database, table, &BTreeSet::new())?;
    let file_names = headers
        .iter()
        .map(|header| header.file_name.clone())
        .collect::<BTreeSet<_>>();
    let mut rows = Vec::with_capacity(file_names.len());
    for batch in build_dump_file_name_batches(&headers, &file_names) {
        let selected = batch.into_iter().collect::<BTreeSet<_>>();
        rows.extend(fetch_binary_rows(sql, database, table, &selected, true)?);
    }
    Ok(rows)
}

/// Complete active bodies for verifying a live full-tree stage before publication.
#[doc(hidden)]
pub fn active_config_bodies(
    sql: &crate::sql::SqlExec,
    database: &str,
) -> Result<BTreeMap<String, Arc<Vec<u8>>>> {
    let _stored = dynamic_generation::StorageViewScope::begin(database);
    let mut bodies = BTreeMap::new();
    for row in fetch_all_config_rows(sql, database)? {
        anyhow::ensure!(
            bodies.insert(row.file_name, Arc::new(row.binary)).is_none(),
            "duplicate active body"
        );
    }
    Ok(bodies)
}

/// One row of the Config table whole (its parts assembled), or `None` when
/// the table has no row of that name.
#[doc(hidden)]
pub fn fetch_config_row_whole(
    sql: &crate::sql::SqlExec,
    database: &str,
    file_name: &str,
) -> Result<Option<Vec<u8>>> {
    let table = MssqlConfigurationTableRole::Current.sql_name();
    let selected = BTreeSet::from([file_name.to_string()]);
    let rows = fetch_binary_rows(sql, database, table, &selected, false)?;
    Ok(rows
        .into_iter()
        .find(|row| row.file_name == file_name)
        .map(|row| row.binary))
}

/// The rows of the Config table that are stored in more than one part, each
/// assembled from all its parts.
fn fetch_multi_part_config_rows(
    sql: &crate::sql::SqlExec,
    database: &str,
) -> Result<Vec<BinaryConfigRow>> {
    let table = MssqlConfigurationTableRole::Current.sql_name();
    let headers = fetch_row_headers(sql, database, table, &BTreeSet::new())?;
    let multi = headers
        .iter()
        .filter(|header| header.part_no > 0)
        .map(|header| header.file_name.clone())
        .collect::<BTreeSet<_>>();
    if multi.is_empty() {
        return Ok(Vec::new());
    }
    fetch_binary_rows(sql, database, table, &multi, true)
}

fn ensure_collect_all_strict_gates(
    root_metadata_inventory: Option<&RootMetadataInventoryReport>,
    require_complete_root_metadata: bool,
    source_assets: &SourceAssetCompletenessReport,
    require_complete_source_assets: bool,
    mut failures: Vec<String>,
) -> Result<()> {
    if require_complete_root_metadata {
        let root_result = root_metadata_inventory
            .ok_or_else(|| anyhow!("current Config root metadata report is missing"))
            .and_then(|report| report.ensure_complete(true));
        if let Err(error) = root_result {
            failures.push(format!(
                "strict full {} root metadata check failed: {error:#}",
                MssqlConfigurationTableRole::Current.sql_name()
            ));
        }
    }
    if let Err(error) = source_assets.ensure_complete(require_complete_source_assets) {
        failures.push(format!("strict full source asset check failed: {error:#}"));
    }
    if failures.is_empty() {
        Ok(())
    } else {
        bail!(
            "strict completeness checks failed:\n- {}",
            failures.join("\n- ")
        )
    }
}

#[cfg(test)]
mod collect_all_strict_gate_tests {
    use super::{
        RootMetadataInventoryReport, RootMetadataInventoryScope, SourceAssetCompletenessReport,
        SourceAssetCompletenessScope, ensure_collect_all_strict_gates, source_asset_audit_entry,
    };
    use std::collections::BTreeMap;

    #[test]
    fn collect_all_reports_every_requested_strict_gate_failure() {
        let root = RootMetadataInventoryReport {
            scope: RootMetadataInventoryScope::Full,
            candidate_set_complete: true,
            expected: 1,
            emitted: 0,
            missing: 1,
            misses_by_reason: BTreeMap::new(),
            entries: Vec::new(),
        };
        let mut source = SourceAssetCompletenessReport::default();
        source.record_opaque(vec![source_asset_audit_entry(
            "Config",
            "row-id",
            None,
            "source.form.rejected".to_owned(),
            "rejected",
        )]);
        source.finish_inventory(SourceAssetCompletenessScope::Full, true, 1);

        let error = ensure_collect_all_strict_gates(Some(&root), true, &source, true, Vec::new())
            .unwrap_err()
            .to_string();

        assert!(error.contains("strict full Config root metadata check failed"));
        assert!(error.contains("strict full source asset check failed"));
    }

    #[test]
    fn collect_all_accepts_complete_requested_strict_gates() {
        let root = RootMetadataInventoryReport {
            scope: RootMetadataInventoryScope::Full,
            candidate_set_complete: true,
            expected: 0,
            emitted: 0,
            missing: 0,
            misses_by_reason: BTreeMap::new(),
            entries: Vec::new(),
        };
        let mut source = SourceAssetCompletenessReport::default();
        source.finish_inventory(SourceAssetCompletenessScope::Full, true, 0);

        ensure_collect_all_strict_gates(Some(&root), true, &source, true, Vec::new()).unwrap();
    }
}

fn validate_source_asset_gate_options(
    require_complete_source_assets: bool,
    extract_metadata_xml: bool,
    no_binary_rows: bool,
    selected_file_names: &BTreeSet<String>,
) -> Result<()> {
    if !require_complete_source_assets {
        return Ok(());
    }
    if !extract_metadata_xml {
        bail!("--require-complete-source-assets requires --extract-metadata-xml");
    }
    if !no_binary_rows {
        bail!("--require-complete-source-assets requires --no-binary-rows");
    }
    if !selected_file_names.is_empty() {
        bail!("--require-complete-source-assets requires a full Config export");
    }
    Ok(())
}

fn validate_collect_all_source_asset_diagnostics_options(
    collect_all_source_asset_diagnostics: bool,
    extract_metadata_xml: bool,
    no_binary_rows: bool,
    selected_file_names: &BTreeSet<String>,
) -> Result<()> {
    if !collect_all_source_asset_diagnostics {
        return Ok(());
    }
    if !extract_metadata_xml {
        bail!("--collect-all-source-asset-diagnostics requires --extract-metadata-xml");
    }
    if !no_binary_rows {
        bail!("--collect-all-source-asset-diagnostics requires --no-binary-rows");
    }
    if !selected_file_names.is_empty() {
        bail!("--collect-all-source-asset-diagnostics requires a full Config export");
    }
    Ok(())
}

#[cfg(test)]
mod source_asset_diagnostic_option_tests {
    use std::collections::BTreeSet;

    use super::validate_collect_all_source_asset_diagnostics_options;

    #[test]
    fn collect_all_requires_full_source_asset_diagnostic_scope() {
        let selected = BTreeSet::from(["aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string()]);
        assert!(
            validate_collect_all_source_asset_diagnostics_options(
                true,
                true,
                true,
                &BTreeSet::new()
            )
            .is_ok()
        );
        assert!(
            validate_collect_all_source_asset_diagnostics_options(
                true,
                false,
                true,
                &BTreeSet::new()
            )
            .is_err()
        );
        assert!(
            validate_collect_all_source_asset_diagnostics_options(
                true,
                true,
                false,
                &BTreeSet::new()
            )
            .is_err()
        );
        assert!(
            validate_collect_all_source_asset_diagnostics_options(true, true, true, &selected)
                .is_err()
        );
    }
}

fn validate_root_metadata_gate_options(
    require_complete_root_metadata: bool,
    extract_metadata_xml: bool,
    selected_file_names: &BTreeSet<String>,
) -> Result<()> {
    if !require_complete_root_metadata {
        return Ok(());
    }
    if !extract_metadata_xml {
        bail!("--require-complete-root-metadata requires --extract-metadata-xml");
    }
    if !selected_file_names.is_empty() {
        bail!(
            "--require-complete-root-metadata requires a full Config export without --file-name or --file-name-list"
        );
    }
    Ok(())
}

const fn root_metadata_inventory_scope(
    plan: MssqlExportInventoryPlan,
) -> RootMetadataInventoryScope {
    match plan.root_metadata_scope() {
        MssqlExportInventoryScope::Full => RootMetadataInventoryScope::Full,
        MssqlExportInventoryScope::Scoped => RootMetadataInventoryScope::Scoped,
    }
}

const fn source_asset_inventory_scope(
    plan: MssqlExportInventoryPlan,
) -> SourceAssetCompletenessScope {
    match plan.source_asset_scope() {
        MssqlExportInventoryScope::Full => SourceAssetCompletenessScope::Full,
        MssqlExportInventoryScope::Scoped => SourceAssetCompletenessScope::Scoped,
    }
}

/// Projects an adapter-owned plan once for either row-processing boundary.
/// Eager and streamed paths must not independently recreate this decision.
const fn inventory_scopes(
    plan: MssqlExportInventoryPlan,
) -> (RootMetadataInventoryScope, SourceAssetCompletenessScope) {
    (
        root_metadata_inventory_scope(plan),
        source_asset_inventory_scope(plan),
    )
}

/// Exports a provider-neutral storage image through the same family decoders
/// used by the direct MSSQL path. The input contains no SQL connection or
/// process assumptions; callers may obtain it from CF or another adapter.
pub fn export_storage_image_to_source(
    image: &StorageImage,
    output_dir: &Path,
    overwrite: bool,
    source_version: InfobaseConfigSourceVersion,
) -> Result<StorageImageSourceExportReport> {
    let plan = StorageExportPlan::from_image(image);
    let mut rows = Vec::with_capacity(plan.records().len());
    let mut records = Vec::with_capacity(plan.records().len());
    let mut decoder_names = BTreeSet::new();
    for record in plan.records() {
        if !decoder_names.insert(record.logical_name()) {
            bail!(
                "storage records with distinct keys reuse decoder name `{}`",
                record.logical_name()
            );
        }
        let payload = record.packed_payload().with_context(|| {
            format!(
                "failed to materialize storage record `{}`",
                record.logical_key()
            )
        })?;
        let data_size = i64::try_from(payload.len()).with_context(|| {
            format!(
                "storage record `{}` is too large for the legacy row boundary",
                record.logical_key()
            )
        })?;
        let packed_bytes = payload.len();
        rows.push(config_row_from_binary(BinaryConfigRow {
            file_name: record.logical_name().to_owned(),
            part_no: 0,
            data_size,
            binary: payload.into_owned(),
        }));
        records.push(DirectStorageExportRecord {
            logical_name: record.logical_name().to_owned(),
            logical_key: record.logical_key().to_owned(),
            part_count: record.part_count(),
            packed_bytes,
        });
    }

    export_direct_storage_rows_to_source(
        rows,
        records,
        image
            .source_profile()
            .map(|profile| profile.as_str().to_owned()),
        plan.physical_entries(),
        output_dir,
        overwrite,
        source_version,
        SourceOrigin::FullCf,
        true,
    )
}

/// Exports a packed-only CF projection without constructing or eagerly
/// decoding a neutral [`StorageImage`]. Exact CF payload bytes move into the
/// existing family-decoder pipeline once and remain bounded by the CF reader.
pub fn export_packed_cf_archive_to_source(
    archive: PackedCfArchive,
    output_dir: &Path,
    overwrite: bool,
    source_version: InfobaseConfigSourceVersion,
) -> Result<StorageImageSourceExportReport> {
    let (_, source_profile, entries) = archive.into_parts();
    let entries = entries
        .into_iter()
        .map(|entry| entry.into_parts())
        .collect();
    export_packed_rows(
        source_profile.as_str(),
        entries,
        output_dir,
        overwrite,
        source_version,
        SourceOrigin::FullCf,
    )
}

/// A complete ordinary archive proof established before source rendering.
/// Only these validated service rows and declared root forms are exempt from
/// generic descriptor and subordinate-form discovery respectively.
struct VerifiedOrdinaryCf {
    inventory_proves_absence: bool,
    service_rows: BTreeSet<String>,
    common_forms: BTreeSet<String>,
}

/// Complete, self-contained ordinary CF source publication. Validate the
/// actual archive inventory and root/descriptor graph before recognizing the
/// non-source service rows. The caller renders into a private payload
/// and publishes only the returned complete path receipt.
#[doc(hidden)]
pub fn export_verified_cf_archive_to_source(
    archive: PackedCfArchive,
    output_dir: &Path,
    source_version: InfobaseConfigSourceVersion,
) -> Result<(StorageImageSourceExportReport, BTreeSet<PathBuf>)> {
    let (_, source_profile, entries) = archive.into_parts();
    export_verified_ordinary_cf_entries_to_source(
        source_profile.as_str(),
        entries.into_iter().map(|entry| entry.into_parts()),
        output_dir,
        source_version,
    )
}

/// Render complete strict ordinary CF rows assembled by the source compiler.
#[doc(hidden)]
pub fn export_verified_ordinary_cf_entries_to_source(
    source_profile: &str,
    entries: impl ExactSizeIterator<Item = (String, Vec<u8>)>,
    output_dir: &Path,
    source_version: InfobaseConfigSourceVersion,
) -> Result<(StorageImageSourceExportReport, BTreeSet<PathBuf>)> {
    use ibcmd_restructure::service_cache::configuration_rows as service;

    config_check::require_verified_source_environment()?;
    let mut rows = BTreeMap::new();
    let mut folded = BTreeSet::new();
    let mut order = Vec::with_capacity(entries.len());
    for (name, payload) in entries {
        anyhow::ensure!(
            folded.insert(name.to_lowercase()),
            "ambiguous CF entry {name}"
        );
        order.push(name.clone());
        anyhow::ensure!(rows.insert(name, payload).is_none(), "duplicate CF entry");
    }
    let names = rows.keys().cloned().collect();
    let inventory_proves_absence = config_dump_info::validate_cf_inventory(
        rows.get(service::VERSIONS)
            .context("CF has no versions inventory")?,
        &names,
    )?;
    let (_, descriptors) = config_check::descriptor_graph(&rows)?;
    anyhow::ensure!(
        rows.keys()
            .filter(|name| uuid::Uuid::parse_str(name).is_ok())
            .all(|name| descriptors.contains(name)),
        "ordinary CF contains an unreferenced standalone descriptor row"
    );
    let mut service_rows = [service::ROOT, service::VERSION, service::VERSIONS]
        .into_iter()
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    if let Some(deleted) = rows.get(service::DELETED) {
        validate_cf_deletion_history(deleted)?;
        service_rows.insert(service::DELETED.to_owned());
    }
    let verified = VerifiedOrdinaryCf {
        inventory_proves_absence,
        service_rows,
        common_forms: config_check::declared_common_form_ids(&rows)?,
    };
    let entries = order
        .into_iter()
        .map(|name| {
            let payload = rows
                .remove(&name)
                .context("verified CF entry disappeared")?;
            Ok((name, payload))
        })
        .collect::<Result<Vec<_>>>()?;
    let report = export_packed_rows(
        source_profile,
        entries,
        output_dir,
        false,
        source_version,
        SourceOrigin::VerifiedCf(&verified),
    )?;
    let paths = report.complete_source_paths()?.clone();
    Ok((report, paths))
}

struct CfUpdateInputs<'a> {
    changed: &'a BTreeSet<String>,
    predefined: Vec<ConfigRow>,
    supplier_ids: Vec<String>,
}

#[derive(Clone, Copy)]
enum SourceOrigin<'a> {
    FullInfobase,
    /// Restricted database rows or a database extension.
    Infobase,
    FullCf,
    VerifiedCf(&'a VerifiedOrdinaryCf),
    /// Descriptors, changed bodies and supplier lists. Unchanged supplier
    /// payloads stay out of the render, but their names remain available.
    CfUpdate(&'a CfUpdateInputs<'a>),
    /// Detached CF entries or a standalone CFE.
    Standalone,
    External(&'a ForeignReferences),
}

/// A stamped descriptor and its bodies belong to another object space.
/// A substring alone is insufficient to suppress a row from source discovery.
fn cf_dynamic_alias(name: &str) -> bool {
    use ibcmd_compiler_families::compiler::families::assets::ConfigRowId;
    use ibcmd_restructure::service_cache::configuration_rows::DYNAMIC_ALIAS_INFIX;

    let Some((base, tail)) = name.split_once(DYNAMIC_ALIAS_INFIX) else {
        return false;
    };
    let generation = tail.split_once('.').map_or(tail, |(id, _)| id);
    is_uuid_like_ascii(base.as_bytes())
        && is_uuid_like_ascii(generation.as_bytes())
        && (tail == generation || ConfigRowId::parse(name).is_ok())
}

#[cfg(test)]
#[test]
fn alias_accounting_requires_both_uuids_and_a_valid_suffix() {
    let id = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    assert!(cf_dynamic_alias(&format!("{id}_dynupdate_{id}.1c")));
    for name in [
        format!("other_dynupdate_{id}"),
        format!("{id}_dynupdate_other"),
        format!("{id}_dynupdate_{id}."),
        format!("{id}_dynupdate_{id}.1.extra"),
    ] {
        assert!(!cf_dynamic_alias(&name));
    }
}

/// Only archive service identities are structural. A suffix, a missing
/// owner or a failed decoder never proves a native omission.
fn cf_service_kind(name: &str, source: SourceOrigin<'_>) -> Option<&'static str> {
    use ibcmd_restructure::service_cache::configuration_rows as service;

    match source {
        SourceOrigin::FullInfobase
        | SourceOrigin::FullCf
        | SourceOrigin::VerifiedCf(_)
        | SourceOrigin::CfUpdate(_) => {}
        SourceOrigin::External(_) => {
            return match name {
                service::ROOT => Some("ExternalRoot"),
                service::VERSION => Some("ExternalVersion"),
                service::VERSIONS => Some("ExternalVersions"),
                _ => None,
            };
        }
        _ => return None,
    }
    match name {
        service::ROOT => Some("ConfigurationRoot"),
        service::VERSION => Some("ConfigurationVersion"),
        service::VERSIONS => Some("ConfigurationVersions"),
        service::DELETED => Some("DeletionList"),
        config_dump_info::DYNAMIC_UPDATE_SERVICE_NAME => Some("DynamicUpdateMarker"),
        _ => None,
    }
}

// Removal history in a CF snapshot has no source file, regardless of
// its length. A database preparation has separate activation rules.
fn validate_cf_deletion_history(packed: &[u8]) -> Result<()> {
    let plain = ibcmd_restructure::configuration_service::inflate_complete_row(packed)?;
    for (_, flag) in ibcmd_module_blob::parse_deleted_plain(&plain)? {
        ibcmd_module_blob::DeletedEntryKind::from_wire(flag)
            .with_context(|| format!("unclassified deletion flag {flag}"))?;
    }
    Ok(())
}

fn validate_cf_service(row: &ConfigRow, source: SourceOrigin<'_>) -> Result<()> {
    use ibcmd_restructure::configuration_service as protocol;
    use ibcmd_restructure::service_cache::configuration_rows as service;

    if !matches!(
        source,
        SourceOrigin::FullCf | SourceOrigin::CfUpdate(_) | SourceOrigin::VerifiedCf(_)
    ) {
        return Ok(());
    }
    // The versions map has its own manifest and inventory checks.
    let plain = || protocol::inflate_complete_row(&row.binary_bytes()?);
    match row.file_name.as_str() {
        service::ROOT => {
            protocol::parse_root_plain(&plain()?)?;
        }
        service::VERSION => {
            protocol::parse_version_plain(&plain()?)?;
        }
        service::DELETED if !matches!(source, SourceOrigin::VerifiedCf(_)) => {
            validate_cf_deletion_history(&row.binary_bytes()?)?;
        }
        config_dump_info::DYNAMIC_UPDATE_SERVICE_NAME => anyhow::ensure!(
            dynamic_generation::dynamic_generation_history(&row.binary_bytes()?).is_some(),
            "invalid dynamic generation history"
        ),
        _ => {}
    }
    Ok(())
}

const UNKNOWN_STORAGE_ROW: &str = "unknown_storage_row";
const ORPHAN_DESCRIPTOR: &str = "orphan_descriptor";
const UNRESOLVED_PARENT_LIST: &str = "unresolved_parent_configurations";
const UNRESOLVED_PARENT_BODY: &str = "unresolved_parent_configuration_body";

/// An object with a stored header can outlive its entry in the configuration
/// roster. External data sources index their children separately.
#[derive(Default)]
struct OrphanDescriptors {
    // Retain labels for diagnostics only, including sync without conversion.
    unclaimed: BTreeMap<String, String>,
    uncertainty: Option<String>,
}

impl OrphanDescriptors {
    fn from_plan(
        plan: Option<&model_export::ModelPlan>,
        metadata: &[MetadataTextRow],
        eds: Option<&eds_export::EdsExport<'_>>,
    ) -> Self {
        let Some(plan) = plan.filter(|plan| plan.has_root()) else {
            return Self::default();
        };
        let unclaimed = metadata
            .iter()
            .filter_map(|row| {
                let header = row.header.as_ref()?;
                if plan.kind_of(&row.file_name).is_some()
                    || eds
                        .and_then(|index| index.reference_name(&row.file_name))
                        .is_some()
                {
                    return None;
                }
                let label = match &row.kind {
                    Some(kind) => format!("{kind}.{}", header.name),
                    None => header.name.clone(),
                };
                Some((row.file_name.clone(), label))
            })
            .collect::<BTreeMap<_, _>>();
        if unclaimed.is_empty() {
            return Self::default();
        }
        Self {
            unclaimed,
            uncertainty: plan.verify_ownership(metadata).err().map(|e| e.to_string()),
        }
    }

    // A verified 2.22 inventory can retain a managed form body after both
    // its declaration and descriptor disappear. Check ownership before
    // fetching any candidate payloads from a streamed source.
    fn detached_form_candidates<'a>(
        &self,
        plan: &model_export::ModelPlan,
        metadata: &[MetadataTextRow],
        names: &'a BTreeSet<String>,
        claimed: impl Fn(&str, &str) -> bool,
    ) -> BTreeMap<&'a str, &'a str> {
        use ibcmd_compiler_families::compiler::families::assets::{
            SourceAssetRegistry, SourceAssetRole,
        };
        let mut candidates = BTreeMap::new();
        if self.uncertainty.is_some() || !plan.has_root() {
            return candidates;
        }
        let Some(route) = SourceAssetRegistry.route("Form", SourceAssetRole::FormModule) else {
            return candidates;
        };
        for name in names {
            let Some(owner) = name.strip_suffix(route.suffix()) else {
                continue;
            };
            if !is_uuid_like_ascii(owner.as_bytes())
                || names.contains(owner)
                || plan.kind_of(owner).is_some()
                || claimed(owner, name)
                || names
                    .range(format!("{owner}.")..)
                    .take_while(|name| name.starts_with(owner))
                    .nth(1)
                    .is_some()
            {
                continue;
            }
            candidates.insert(name.as_str(), owner);
        }
        if !candidates.is_empty() && plan.verify_ownership(metadata).is_err() {
            candidates.clear();
        }
        candidates
    }

    fn record_detached_form(&mut self, owner: &str, bytes: &[u8]) -> bool {
        if !is_detached_form_body(bytes) {
            return false;
        }
        self.unclaimed
            .insert(owner.into(), "detached form body".into());
        true
    }

    fn unclaimed_row(&self, id: &str) -> bool {
        self.unclaimed
            .contains_key(id.split_once('.').map_or(id, |(owner, _)| owner))
    }

    fn contains_row(&self, id: &str) -> bool {
        self.uncertainty.is_none() && self.unclaimed_row(id)
    }

    fn uncertainty_for(&self, id: &str) -> Option<&str> {
        self.uncertainty
            .as_deref()
            .filter(|_| self.unclaimed_row(id))
    }

    fn retain_live<T>(&self, paths: &mut BTreeMap<String, T>) {
        if !self.unclaimed.is_empty() && self.uncertainty.is_none() {
            paths.retain(|id, _| !self.contains_row(id));
        }
    }

    // Drop detached claims before checking collisions. Preserve the explicit
    // no-file classification for common templates in the accounting pass.
    fn filter_references(
        &self,
        modules: &mut BTreeMap<String, PathBuf>,
        forms: &mut BTreeMap<String, FormSourceReference>,
        templates: &mut BTreeMap<String, TemplateSourceReference>,
        subsystems: &mut BTreeMap<String, SubsystemSourceReference>,
    ) {
        self.retain_live(modules);
        self.retain_live(forms);
        self.retain_live(subsystems);
        if !self.unclaimed.is_empty() && self.uncertainty.is_none() {
            templates.retain(|id, template| template.orphaned || !self.contains_row(id));
        }
    }
}

fn is_detached_form_body(bytes: &[u8]) -> bool {
    use ibcmd_compiler::compiler::bodies::form::decode_compatible_managed_form;

    let Ok(body) = decode_compatible_managed_form(bytes) else {
        return false;
    };
    let parsed = body.parsed();
    if parsed.revision != ibcmd_form_body::FormBodyRevision::V4
        || !form::layout_8_5_1::has_valid_form_body_8_5_1_trailer(parsed)
    {
        return false;
    }
    // Five blocks followed by an optional second layout and the end flag.
    match parsed.trailing.as_slice() {
        [_, _, _, _, _, present, end] => {
            parse_1c_bool_flag(present) == Some(false) && parse_1c_bool_flag(end) == Some(false)
        }
        [_, _, _, _, _, present, nested, end] => {
            parse_1c_bool_flag(present) == Some(true)
                && parse_1c_bool_flag(end) == Some(false)
                && ibcmd_form_body::parse_form_body_plain(nested).is_ok_and(|inner| {
                    form::layout_8_5_1::has_valid_form_body_8_5_1_trailer(&inner)
                })
        }
        _ => false,
    }
}

impl DumpRowContext<'_> {
    // ConfigDumpInfo names both the header group and the fixed alias
    // even when a reduced update has no application module to index.
    fn is_configuration_group(&self, owner: &str) -> bool {
        self.configuration_module_groups.contains(owner)
            || config_dump_info::is_configuration_alias(owner, self.object_refs)
    }

    fn owner_kind(&self, owner: &str) -> Option<&str> {
        self.model_export
            .and_then(|model| model.declared_kind(owner))
            .or_else(|| {
                self.is_configuration_group(owner)
                    .then_some("Configuration")
            })
            .or_else(|| self.form_refs.contains_key(owner).then_some("Form"))
            .or_else(|| {
                self.subsystem_refs
                    .contains_key(owner)
                    .then_some("Subsystem")
            })
            .or_else(|| self.body_owners.get(owner).map(|body| body.kind.as_str()))
    }

    fn row_error_context(&self, id: &str) -> String {
        format!(
            "failed to export {} row {id} [{}]",
            self.table,
            self.row_identity(id)
        )
    }

    fn account_source_row(
        &self,
        dumped: &mut DumpedRow,
        source: SourceOrigin<'_>,
        templates: &BTreeMap<String, TemplateSourceReference>,
        diagnostics: &BTreeMap<String, String>,
        discovery: &BTreeMap<String, String>,
    ) {
        let row = &mut dumped.manifest;
        if row.metadata_xml_path.is_some()
            || row.source_asset_path.is_some()
            || row.no_file_kind.is_some()
        {
            return;
        }
        let id = row.file_name.as_str();
        let owner = id.split_once('.').map_or(id, |(owner, _)| owner);
        if templates
            .get(owner)
            .is_some_and(|template| template.orphaned)
        {
            row.no_file_kind = Some("OrphanCommonTemplate");
            return;
        }
        if self.orphans.contains_row(id) {
            row.omission_identity = Some(self.row_identity(id));
            row.warning = Some(ORPHAN_DESCRIPTOR);
            return;
        }
        if row.module_text_path.is_none() {
            if cf_service_kind(id, source).is_some()
                || (matches!(source, SourceOrigin::FullInfobase) && cf_dynamic_alias(id))
            {
                return;
            }
            row.omission_identity = Some(self.row_identity(id));
            let diagnosis = diagnostics.get(id).map(String::as_str);
            let miss = discovery.get(id).map(String::as_str);
            self.classify_omission(row, source, diagnosis, miss);
        } else if !dumped.source_assets.affected_assets.is_empty() {
            row.omission_identity = Some(self.row_identity(id));
        }
    }

    /// A recognized descriptor or routed companion owes a file. An unknown
    /// suffix alone cannot establish that obligation, even on a known owner.
    fn classify_omission(
        &self,
        row: &mut MssqlDumpRowManifest,
        source: SourceOrigin<'_>,
        diagnostic: Option<&str>,
        discovery: Option<&str>,
    ) {
        use ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry;

        let id = row.file_name.as_str();
        let (owner, suffix) = id
            .split_once('.')
            .map_or((id, None), |(base, suffix)| (base, Some(suffix)));
        let root = self
            .model_export
            .and_then(model_export::ModelExport::configuration_id);
        let declared = self
            .model_export
            .and_then(|model| model.declared_kind(owner));
        let eds = self
            .eds_export
            .and_then(|index| index.reference_name(owner));
        let kind = self.owner_kind(owner);
        if let Some(message) = diagnostic {
            row.omission_failure = Some(message.to_owned());
        } else if discovery == Some(source_assets::TEMPLATE_TYPE_MISS) {
            row.omission_failure = Some(source_assets::TEMPLATE_TYPE_MISS.to_owned());
        } else if let Some(route) = kind
            .zip(suffix)
            .and_then(|(kind, suffix)| SourceAssetRegistry.route_by_suffix(kind, suffix))
        {
            row.omission_failure = Some(format!("{} not written", route.relative_path()));
        } else if (suffix.is_none() && (declared.is_some() || eds.is_some()))
            || self.module_text_paths.contains_key(id)
            || self.source_assets.contains_key(id)
            || self.refused_output_paths.metadata_xml.contains_key(id)
            || self.refused_output_paths.module_text.contains_key(id)
        {
            row.omission_failure = Some("required source file not written".to_owned());
        } else {
            // The external adapter sets the qualified owner only after
            // decoding the main row and requires its XML before publication.
            let external = matches!(source, SourceOrigin::External(refs)
                if refs.external_help_owner.is_some());
            if root.is_none() && !external {
                return;
            }
            row.warning = Some(
                if (root == Some(owner) || self.is_configuration_group(owner))
                    && suffix.is_some_and(|id| is_uuid_like_ascii(id.as_bytes()))
                {
                    UNRESOLVED_PARENT_BODY
                } else {
                    UNKNOWN_STORAGE_ROW
                },
            );
        }
    }

    /// Preserve the graph's declared kind even if the descriptor reader
    /// failed. For a companion, identify its owner and retain the full row id.
    fn row_identity(&self, id: &str) -> String {
        let owner = id.split_once('.').map_or(id, |(base, _)| base);
        if self.orphans.contains_row(id) && !self.metadata_texts_by_file_name.contains_key(owner) {
            return "kind=Form name=detached form body".into();
        }
        let kind = self.owner_kind(owner);
        let owner = if self.is_configuration_group(owner) {
            self.model_export
                .and_then(model_export::ModelExport::configuration_id)
                .unwrap_or(owner)
        } else {
            owner
        };
        let row = self.metadata_texts_by_file_name.get(owner);
        let body = self.body_owners.get(owner);
        let kind = kind
            .or_else(|| row.and_then(|row| row.kind.as_deref()))
            .unwrap_or("unknown");
        let name = self
            .asset_names
            .name(owner)
            .filter(|name| *name != kind)
            .or_else(|| self.object_refs.get(owner).map(String::as_str))
            .or_else(|| body.map(|owner| owner.canonical_name.as_str()))
            .or_else(|| self.orphans.unclaimed.get(owner).map(String::as_str))
            .or_else(|| {
                row.and_then(|row| row.header.as_ref())
                    .map(|h| h.name.as_str())
            })
            .unwrap_or("unknown");
        match self.orphans.uncertainty_for(id) {
            Some(reason) => format!("kind={kind} name={name} ownership unknown ({reason})"),
            None => format!("kind={kind} name={name}"),
        }
    }
}

fn config_versions_blob(rows: &[ConfigRow]) -> Result<Option<Cow<'_, [u8]>>> {
    let mut entries = rows
        .iter()
        .filter(|row| row.file_name == STAGE_INVENTORY_ROW);
    let Some(row) = entries.next() else {
        return Ok(None);
    };
    if row.part_no != 0 {
        bail!("Config versions row has unsupported PartNo {}", row.part_no);
    }
    if entries.next().is_some() {
        bail!("Config versions row was fetched more than once");
    }
    row.binary_bytes()
        .context("Config versions row is not valid hex")
        .map(Some)
}

/// References into a configuration that is not part of the exported
/// storage: an external data processor/report names configuration objects
/// and types through its `copyinfo` (`crate::external`). Merged into the
/// reference and type indexes without overriding anything the storage
/// itself defines.
#[derive(Clone, Debug, Default)]
pub struct ForeignReferences {
    /// Metadata object uuid → `Kind.Name`.
    pub objects: BTreeMap<String, String>,
    /// Generated type id → (`cfg:Kind.Name`, InternalInfo category).
    pub types: Vec<(String, String, String)>,
    /// Internal row identity of the adapted external report, if present.
    pub external_report_owner: Option<String>,
    /// Internal qualified name of a standalone EPF/ERF. Only links resolved
    /// from stored UUIDs use its external spelling in an exported help page.
    pub external_help_owner: Option<String>,
}

/// Detached entries and adapted external objects supply no configuration inventory.
/// Use [`export_packed_cf_archive_to_source`] for a whole archive.
pub fn export_packed_entries_to_source(
    source_profile: &str,
    entries: Vec<(String, Vec<u8>)>,
    output_dir: &Path,
    overwrite: bool,
    source_version: InfobaseConfigSourceVersion,
    foreign: Option<&ForeignReferences>,
) -> Result<StorageImageSourceExportReport> {
    export_packed_rows(
        source_profile,
        entries,
        output_dir,
        overwrite,
        source_version,
        foreign.map_or(SourceOrigin::Standalone, SourceOrigin::External),
    )
}

/// A partial CF render needs the original archive before it can publish.
/// This signal is only returned before writing the first file.
#[doc(hidden)]
#[derive(Debug)]
pub struct FullCfExportRequired(&'static str);

impl std::fmt::Display for FullCfExportRequired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for FullCfExportRequired {}

/// Render a main CF update into scratch. Never treat the reduced set as
/// evidence of absence. The caller retains the archive for a full retry.
#[doc(hidden)]
pub fn export_cf_update_to_source(
    source_profile: &str,
    entries: Vec<(String, Vec<u8>)>,
    changed: &BTreeSet<String>,
    scratch: &Path,
    source_version: InfobaseConfigSourceVersion,
) -> Result<StorageImageSourceExportReport> {
    use ibcmd_compiler_families::compiler::families::assets::{
        ConfigRowId, SourceAssetRegistry, SourceAssetRole,
    };
    use ibcmd_metadata_model::metadata_model::{
        export::names::predefined_suffix, index::ROOT_COLLECTIONS,
    };

    // Supplier files are named by a separate list. A subset can omit either
    // side of the join and cannot account for a rename or a changed body.
    if changed.iter().any(|name| {
        name.split_once('.').is_some_and(|(owner, id)| {
            is_uuid_like_ascii(owner.as_bytes()) && is_uuid_like_ascii(id.as_bytes())
        })
    }) {
        return Err(FullCfExportRequired("supplier lists and bodies require a full export").into());
    }

    // A suffix alone does not establish ownership. Keep candidates packed
    // until the same owner indexes as a full export select the actual lists.
    let suffixes = ROOT_COLLECTIONS
        .iter()
        .filter_map(|(_, kind)| predefined_suffix(kind))
        .collect::<BTreeSet<_>>();
    let list = SourceAssetRegistry
        .route("Configuration", SourceAssetRole::ParentConfigurations)
        .expect("registered configuration supplier list");
    // As in full discovery, a descriptor of its own disqualifies a
    // configuration group. Do not render unrelated, unchanged bodies.
    let mut list_owners = entries
        .iter()
        .filter_map(|(name, _)| name.strip_suffix(list.suffix()))
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    for (name, _) in &entries {
        list_owners.remove(name);
    }
    let mut subset = Vec::new();
    let mut retained = CfUpdateInputs {
        changed,
        predefined: Vec::new(),
        supplier_ids: Vec::new(),
    };
    for (name, payload) in entries {
        if !name.contains('.') || changed.contains(&name) {
            subset.push((name, payload));
        } else if let Some((_, suffix)) = name.split_once('.') {
            if is_uuid_like_ascii(suffix.as_bytes()) && !cf_dynamic_alias(&name) {
                retained.supplier_ids.push(name);
            } else if name.ends_with(list.suffix())
                && ConfigRowId::parse(&name).is_ok_and(|id| list_owners.contains(id.owner()))
            {
                subset.push((name, payload));
            } else if suffixes.contains(suffix) {
                retained.predefined.push(packed_config_row(name, payload)?);
            }
        }
    }
    export_packed_rows(
        source_profile,
        subset,
        scratch,
        false,
        source_version,
        SourceOrigin::CfUpdate(&retained),
    )
}

fn packed_config_row(name: String, payload: Vec<u8>) -> Result<ConfigRow> {
    let data_size = i64::try_from(payload.len())
        .with_context(|| format!("CF record `{name}` is too large for the row boundary"))?;
    Ok(config_row_from_binary(BinaryConfigRow {
        file_name: name,
        part_no: 0,
        data_size,
        binary: payload,
    }))
}

fn export_packed_rows(
    source_profile: &str,
    entries: Vec<(String, Vec<u8>)>,
    output_dir: &Path,
    overwrite: bool,
    source_version: InfobaseConfigSourceVersion,
    source: SourceOrigin<'_>,
) -> Result<StorageImageSourceExportReport> {
    let physical_entries = entries.len();
    let mut rows = Vec::with_capacity(physical_entries);
    let mut records = Vec::with_capacity(physical_entries);
    for (name, payload) in entries {
        let packed_bytes = payload.len();
        rows.push(packed_config_row(name.clone(), payload)?);
        records.push(DirectStorageExportRecord {
            logical_name: name.clone(),
            logical_key: name,
            part_count: 1,
            packed_bytes,
        });
    }

    export_direct_storage_rows_to_source(
        rows,
        records,
        Some(source_profile.to_owned()),
        physical_entries,
        output_dir,
        overwrite,
        source_version,
        source,
        true,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "moved verbatim in #559; cleanup later"
)]
fn export_direct_storage_rows_to_source(
    mut rows: Vec<ConfigRow>,
    records: Vec<DirectStorageExportRecord>,
    source_profile: Option<String>,
    physical_entries: usize,
    output_dir: &Path,
    overwrite: bool,
    source_version: InfobaseConfigSourceVersion,
    source: SourceOrigin<'_>,
    write_dump_info: bool,
) -> Result<StorageImageSourceExportReport> {
    if !overwrite {
        prepare_output_dir(output_dir, false)?;
    }
    // Keep aliases in the receipt, outside the live descriptor and asset indexes.
    let ordinary_cf = matches!(source, SourceOrigin::FullCf | SourceOrigin::CfUpdate(_));
    if ordinary_cf {
        rows.retain(|row| !cf_dynamic_alias(&row.file_name));
    }
    // ConfigDumpInfo eligibility describes the requested outputs. Only the
    // source can tell us whether all unchanged bodies came with the rows.
    let config_dump_info_plan = MssqlExportInventoryPlan::new(
        MssqlConfigurationTableRole::Current,
        false,
        true,
        true,
        false,
        true,
    );
    let dumped = dump_table_rows_with_options_mode(
        output_dir,
        overwrite,
        MssqlConfigurationTableRole::Current.sql_name(),
        rows,
        false,
        false,
        true,
        true,
        source_version,
        RootMetadataInventoryScope::Full,
        SourceAssetCompletenessScope::Full,
        true,
        false,
        write_dump_info && config_dump_info_plan.config_dump_info_eligible(),
        source,
    )?;
    let successful = dumped
        .rows
        .into_iter()
        .map(|manifest| (manifest.file_name.clone(), manifest))
        .collect::<BTreeMap<_, _>>();
    let failed = dumped
        .failed_rows
        .into_iter()
        .map(|failure| (failure.file_name, failure.message))
        .collect::<BTreeMap<_, _>>();
    let notes = export_entry_notes(&dumped.metadata_root_inventory, &dumped.source_assets);

    let mut entries = Vec::with_capacity(records.len());
    for record in &records {
        if let Some(message) = failed.get(&record.logical_name) {
            entries.push(StorageExportEntryReport::failed_packed(
                record.logical_name.clone(),
                record.logical_key.clone(),
                record.part_count,
                record.packed_bytes,
                message.clone(),
            ));
            continue;
        }
        let row = successful.get(&record.logical_name);
        let outputs = row
            .map(MssqlDumpRowManifest::source_outputs)
            .unwrap_or_default();
        let note = export_entry_note(notes.get(&record.logical_name), &outputs);
        if let Some(message) = row.and_then(|row| row.source_failure(note.as_deref())) {
            let mut entry = StorageExportEntryReport::failed_packed(
                record.logical_name.clone(),
                record.logical_key.clone(),
                record.part_count,
                record.packed_bytes,
                message,
            );
            entry.outputs = outputs;
            entries.push(entry);
            continue;
        }
        let no_file_kind = if ordinary_cf && row.is_none() && cf_dynamic_alias(&record.logical_name)
        {
            Some("DynamicUpdateAlias")
        } else {
            row.and_then(|row| row.no_file_kind)
        };
        let service = row.and_then(|_| cf_service_kind(&record.logical_name, source));
        let verified = matches!(source, SourceOrigin::VerifiedCf(proof)
            if proof.service_rows.contains(&record.logical_name));
        // Preserve strict mode's distinction between a structural row and
        // an independently verified service row.
        if outputs.is_empty() && no_file_kind.is_none() && !verified {
            let message = if let Some(kind) = service {
                format!("{kind} service record has no individual source file")
            } else {
                let identity = row
                    .and_then(|row| row.omission_identity.as_deref())
                    .unwrap_or("kind=unknown name=unknown");
                let reason = note.as_deref().unwrap_or_else(|| {
                    if row.and_then(|row| row.warning) == Some(UNRESOLVED_PARENT_BODY) {
                        "no unique supplier name in ParentConfigurations.bin, vendor .cf not written"
                    } else {
                        "no source file written"
                    }
                });
                format!("{reason} [id={} {identity}]", record.logical_name)
            };
            let mut entry = StorageExportEntryReport::opaque_packed(
                record.logical_name.clone(),
                record.logical_key.clone(),
                record.part_count,
                record.packed_bytes,
                message,
            );
            entry.no_file_kind = service;
            entry.warning = row.and_then(|row| row.warning);
            entries.push(entry);
        } else {
            let mut entry = StorageExportEntryReport::supported_packed(
                record.logical_name.clone(),
                record.logical_key.clone(),
                record.part_count,
                record.packed_bytes,
                outputs,
            );
            if entry.outputs.is_empty() {
                entry.no_file_kind = no_file_kind.or(service);
                entry.message = match no_file_kind {
                    Some(EMPTY_HELP) => Some("Help has no pages".to_owned()),
                    Some(EMPTY_COMMAND_INTERFACE) => Some("Command interface is empty".to_owned()),
                    Some(EMPTY_PREDEFINED_DATA) => Some("Predefined data has no items".to_owned()),
                    Some(EMPTY_AGGREGATES) => Some("Aggregates table has no rows".to_owned()),
                    _ => None,
                };
            }
            if let Some(row) = row
                && let Some(code) = row.warning
            {
                entry.disposition = StorageExportDisposition::Opaque;
                entry.warning = Some(code);
                let detail = row.warning_detail.as_deref().unwrap_or(code);
                entry.message = Some(format!("{detail} [id={}]", record.logical_name));
            }
            entries.push(entry);
        }
    }

    let files_written = count_output_files(output_dir)?;
    let source_receipt = dumped
        .written_source_paths
        .map(|written| {
            let paths = written
                .into_iter()
                .map(|path| {
                    let path = path.strip_prefix(output_dir)?.to_path_buf();
                    let normal_components = path
                        .components()
                        .all(|component| matches!(component, std::path::Component::Normal(_)));
                    anyhow::ensure!(
                        !path.as_os_str().is_empty() && normal_components,
                        "unclassified extension writer output path"
                    );
                    Ok(path)
                })
                .collect::<Result<BTreeSet<_>>>()?;
            Ok::<_, anyhow::Error>(StorageImageSourceReceipt {
                paths,
                metadata: dumped.metadata_root_inventory,
                assets: dumped.source_assets,
            })
        })
        .transpose()?;

    Ok(StorageImageSourceExportReport {
        output_dir: output_dir.to_path_buf(),
        source_version: source_version.as_str().to_owned(),
        files_written,
        configuration_id: dumped.configuration_id,
        source_receipt,
        inventory_omissions: dumped.inventory_omissions,
        storage: StorageExportReport::from_parts(
            source_profile,
            physical_entries,
            records.len(),
            entries,
        ),
    })
}

/// What an export left out, by storage entry: a metadata object whose XML was
/// not written and a source asset (a form's `Form.xml`) withheld as opaque.
/// Without it the entry reads "supported" (its module was written) or carries
/// the generic opaque message, and nothing says what is missing.
fn export_entry_notes(
    inventory: &RootMetadataInventoryReport,
    source_assets: &SourceAssetCompletenessReport,
) -> BTreeMap<String, Vec<(String, String)>> {
    let mut notes = BTreeMap::<String, Vec<(String, String)>>::new();
    for entry in &inventory.entries {
        if entry.emitted_path.is_some() {
            continue;
        }
        let reason = entry
            .reason
            .map_or("unknown", MetadataExtractionMissReason::as_str);
        let detail = entry
            .diagnostic
            .as_ref()
            .map(|diagnostic| {
                // The signature, and the collection and item it names, say
                // which member stopped the reader.
                let mut detail =
                    format!(", {}: {}", diagnostic.code, diagnostic.structural_signature);
                if let Some(role) = &diagnostic.collection_role {
                    detail.push_str(&format!(", {role}"));
                }
                for (what, index) in [
                    ("field", diagnostic.field_index),
                    (
                        "item",
                        diagnostic.collection_index.or(diagnostic.item_index),
                    ),
                ] {
                    if let Some(index) = index {
                        detail.push_str(&format!(" {what} {index}"));
                    }
                }
                detail
            })
            .unwrap_or_default();
        // An object whose header does not read has no name, so no path: name
        // its kind and uuid instead.
        let what = if entry.expected_path.is_empty() {
            format!("{} {}", entry.family, entry.uuid)
        } else {
            entry.expected_path.clone()
        };
        notes.entry(entry.uuid.clone()).or_default().push((
            entry.expected_path.clone(),
            format!("{what} not written ({reason}{detail})"),
        ));
    }
    // A diagnostic about an asset that was written anyway, or about no asset
    // at all, is not an omission; `export_entry_note` drops the former.
    let mut withheld = BTreeMap::<(String, String), BTreeSet<String>>::new();
    for asset in &source_assets.affected_assets {
        if asset.asset_path.is_empty() {
            continue;
        }
        withheld
            .entry((asset.source_row_id.clone(), asset.asset_path.clone()))
            .or_default()
            .insert(asset.code.clone());
    }
    for ((row, path), codes) in withheld {
        let note = format!(
            "{path} withheld ({})",
            codes.into_iter().collect::<Vec<_>>().join(", ")
        );
        notes.entry(row).or_default().push((path, note));
    }
    notes
}

/// The notes of one entry about files it did not write.
fn export_entry_note(notes: Option<&Vec<(String, String)>>, outputs: &[String]) -> Option<String> {
    let written = |path: &str| {
        outputs
            .iter()
            .any(|output| output.replace('\\', "/") == path.replace('\\', "/"))
    };
    let notes = notes?
        .iter()
        .filter(|(path, _)| !written(path))
        .map(|(_, note)| note.as_str())
        .collect::<Vec<_>>();
    (!notes.is_empty()).then(|| notes.join("; "))
}

#[derive(Default)]
struct DumpedTable {
    skipped_warnings: Vec<String>,
    rows: Vec<MssqlDumpRowManifest>,
    failed_rows: Vec<FailedDumpRow>,
    configuration_id: Option<String>,
    binary_bytes: usize,
    inflated_rows: usize,
    module_text_rows: usize,
    metadata_xml_rows: usize,
    source_asset_rows: usize,
    source_assets: SourceAssetCompletenessReport,
    metadata_root_inventory: RootMetadataInventoryReport,
    /// Actual successful writes from the held extension Source renderer.
    written_source_paths: Option<Vec<PathBuf>>,
    inventory_omissions: BTreeSet<String>,
    timings: MssqlDumpTimingReport,
    /// What `--base`/`--sync` did, when the export was given them.
    incremental: Option<incremental::IncrementalExportSummary>,
}

#[derive(Debug, Serialize)]
struct FailedDumpRow {
    file_name: String,
    message: String,
}

struct DumpedRow {
    manifest: MssqlDumpRowManifest,
    binary_bytes: usize,
    inflated_rows: usize,
    module_text_rows: usize,
    metadata_xml_rows: usize,
    source_asset_rows: usize,
    source_assets: SourceAssetCompletenessReport,
    metadata_xml_diagnostic: Option<MetadataSourceExtractionDiagnostic>,
    model_fallback: Option<String>,
    timings: MssqlDumpTimingReport,
}

fn export_empty_dcs_picture_spelling() -> ibcmd_schema::dcs_picture_values::EmptyPictureSpelling {
    use ibcmd_schema::dcs_picture_values::EmptyPictureSpelling;
    if ibcmd_platform_spec::platform::export_writes_readable_empty_dcs_picture() {
        EmptyPictureSpelling::Readable
    } else {
        EmptyPictureSpelling::Stored
    }
}

struct DumpRowContext<'a> {
    fail_on_model_fallback: bool,
    orphans: &'a OrphanDescriptors,
    /// `--model-export`: descriptors of the modelled kinds go through it.
    model_export: Option<&'a model_export::ModelExport>,
    /// Asset readers also see positive identities on routes without a full model.
    asset_names: &'a NameIndex,
    /// ExternalDataSource root/child rows, which carry their own owner chain.
    eds_export: Option<&'a eds_export::EdsExport<'a>>,
    output_dir: &'a Path,
    /// Every file of the row goes through it.
    output: &'a OutputWriter,
    table: &'a str,
    source_version: InfobaseConfigSourceVersion,
    chart_series_names: MoxelChartSeriesAutomaticName,
    empty_dcs_picture: ibcmd_schema::dcs_picture_values::EmptyPictureSpelling,
    write_binary_rows: bool,
    inflate: bool,
    extract_module_text: bool,
    extract_metadata_xml: bool,
    collect_all_source_asset_diagnostics: bool,
    selected_metadata_validator: Option<&'a model_export::ModelExport>,
    requested_descriptor: Option<(&'a str, &'a model_export::ModelExport)>,
    refused_output_paths: &'a ReferenceOutputCollisions,
    module_text_paths: &'a BTreeMap<String, PathBuf>,
    source_assets: &'a BTreeMap<String, SourceAsset>,
    metadata_texts_by_file_name: &'a BTreeMap<&'a str, &'a MetadataTextRow>,
    command_refs: &'a BTreeMap<String, String>,
    metadata_refs: &'a BTreeMap<String, MetadataCommandReference>,
    /// The very same table, shared rather than borrowed, for the one reader
    /// that has to carry it into a per-form index: what a target metadata
    /// object declares about its own standard commands is configuration-wide.
    metadata_command_facts: &'a Arc<BTreeMap<String, MetadataCommandReference>>,
    type_index: &'a BTreeMap<String, String>,
    type_index_collisions: &'a BTreeSet<String>,
    /// Type ids the object carries from outside its configuration, see
    /// MetadataTypeIndexes::foreign.
    foreign_type_ids: &'a BTreeSet<String>,
    moxel_generated_types: &'a BTreeMap<String, String>,
    dcs_type_index: &'a DcsTypeIndex,
    object_refs: &'a BTreeMap<String, String>,
    metadata_object_refs: &'a BTreeMap<String, String>,
    configuration_root_object_refs: &'a BTreeMap<String, String>,
    predefined_item_refs: &'a BTreeMap<String, String>,
    /// The object reference index a form is parsed against: the plain one with
    /// the owner-qualified predefined-item names laid over it.  A design-time
    /// reference in a form names a predefined item of an arbitrary object, and
    /// a predefined item is not a metadata object, so the plain index cannot
    /// name it.  The two key spaces are disjoint -- a predefined-item key is
    /// `owner-value:<owner>:<uuid>`, never a bare identifier -- so every
    /// existing lookup through this index answers exactly as before.
    form_object_refs: &'a BTreeMap<String, String>,
    /// Reverse lookups over `form_object_refs`, built once per export.
    form_object_ref_index: &'a FormObjectRefIndex<'a>,
    role_rights_object_refs: &'a BTreeMap<String, String>,
    metadata_order: &'a BTreeMap<String, usize>,
    /// Each top-level object's position inside its own Configuration root
    /// child family. The style body writer orders its items by it.
    configuration_root_child_order: &'a BTreeMap<String, usize>,
    field_refs: &'a BTreeMap<String, String>,
    field_type_refs: &'a Arc<BTreeMap<String, String>>,
    information_register_field_refs: &'a InformationRegisterFieldReferenceIndex,
    information_register_master_dimensions: &'a Arc<InformationRegisterMasterDimensionIndex>,
    /// What every table declares about the existence of its own standard
    /// attributes, and which tables each common attribute is a field of. A
    /// dynamic list's resolvable-field universe is built from these.
    metadata_field_declarations: &'a MetadataFieldDeclarationIndex,
    help_refs: &'a BTreeMap<String, String>,
    standalone_refs: &'a StandaloneContentReferences,
    form_refs: &'a BTreeMap<String, FormSourceReference>,
    subsystem_refs: &'a BTreeMap<String, SubsystemSourceReference>,
    file_names: &'a BTreeSet<String>,
    body_owners: &'a BTreeMap<String, BodyOwnerSourceReference>,
    configuration_module_groups: &'a BTreeSet<String>,
    /// Whether written forms declare `xmlns:dcssch` on their root; follows the
    /// configuration's compatibility mode.
    forms_declare_dcs_schema_namespace: bool,
    /// What written forms spell by the configuration's compatibility mode.
    form_compatibility: FormCompatibility,
    template_font_scale: AbsoluteFontScale,
}

#[cfg(test)]
fn dump_table_rows(
    output_dir: &Path,
    table: &str,
    rows: Vec<ConfigRow>,
    inflate: bool,
    extract_module_text: bool,
    extract_metadata_xml: bool,
) -> Result<DumpedTable> {
    dump_table_rows_with_options(
        output_dir,
        table,
        rows,
        true,
        inflate,
        extract_module_text,
        extract_metadata_xml,
        InfobaseConfigSourceVersion::V2_20,
    )
}

#[cfg(test)]
fn dump_table_rows_with_source_version(
    output_dir: &Path,
    table: &str,
    rows: Vec<ConfigRow>,
    inflate: bool,
    extract_module_text: bool,
    extract_metadata_xml: bool,
    source_version: InfobaseConfigSourceVersion,
) -> Result<DumpedTable> {
    dump_table_rows_with_options(
        output_dir,
        table,
        rows,
        true,
        inflate,
        extract_module_text,
        extract_metadata_xml,
        source_version,
    )
}

#[cfg(test)]
#[expect(
    clippy::too_many_arguments,
    reason = "moved verbatim in #559; cleanup later"
)]
fn dump_table_rows_with_options(
    output_dir: &Path,
    table: &str,
    rows: Vec<ConfigRow>,
    write_binary_rows: bool,
    inflate: bool,
    extract_module_text: bool,
    extract_metadata_xml: bool,
    source_version: InfobaseConfigSourceVersion,
) -> Result<DumpedTable> {
    dump_table_rows_with_options_mode(
        output_dir,
        false,
        table,
        rows,
        write_binary_rows,
        inflate,
        extract_module_text,
        extract_metadata_xml,
        source_version,
        RootMetadataInventoryScope::Scoped,
        SourceAssetCompletenessScope::Scoped,
        false,
        false,
        false,
        SourceOrigin::Infobase,
    )
}

#[cfg(test)]
fn dump_table_rows_with_collect_all_source_asset_diagnostics(
    output_dir: &Path,
    table: &str,
    rows: Vec<ConfigRow>,
    extract_module_text: bool,
) -> Result<DumpedTable> {
    dump_table_rows_with_options_mode(
        output_dir,
        false,
        table,
        rows,
        false,
        false,
        extract_module_text,
        true,
        InfobaseConfigSourceVersion::V2_20,
        RootMetadataInventoryScope::Full,
        SourceAssetCompletenessScope::Full,
        false,
        true,
        false,
        SourceOrigin::Infobase,
    )
}

#[allow(clippy::too_many_arguments)]
fn dump_table_rows_with_options_mode(
    output_dir: &Path,
    replace_output: bool,
    table: &str,
    rows: Vec<ConfigRow>,
    write_binary_rows: bool,
    inflate: bool,
    extract_module_text: bool,
    extract_metadata_xml: bool,
    source_version: InfobaseConfigSourceVersion,
    inventory_scope: RootMetadataInventoryScope,
    source_asset_scope: SourceAssetCompletenessScope,
    continue_on_row_error: bool,
    collect_all_source_asset_diagnostics: bool,
    generate_config_dump_info: bool,
    source: SourceOrigin<'_>,
) -> Result<DumpedTable> {
    prepare_dump_rows(
        output_dir,
        replace_output,
        table,
        rows,
        write_binary_rows,
        inflate,
        extract_module_text,
        extract_metadata_xml,
        source_version,
        inventory_scope,
        source_asset_scope,
        continue_on_row_error,
        collect_all_source_asset_diagnostics,
        generate_config_dump_info,
        source,
        None,
    )?
    .context("missing export report")
}

#[allow(clippy::too_many_arguments)]
fn prepare_dump_rows(
    output_dir: &Path,
    replace_output: bool,
    table: &str,
    mut rows: Vec<ConfigRow>,
    write_binary_rows: bool,
    inflate: bool,
    extract_module_text: bool,
    extract_metadata_xml: bool,
    source_version: InfobaseConfigSourceVersion,
    inventory_scope: RootMetadataInventoryScope,
    source_asset_scope: SourceAssetCompletenessScope,
    continue_on_row_error: bool,
    collect_all_source_asset_diagnostics: bool,
    generate_config_dump_info: bool,
    source: SourceOrigin<'_>,
    overlay: Option<&mut form_overlay::Batch<'_>>,
) -> Result<Option<DumpedTable>> {
    let foreign = match source {
        SourceOrigin::External(refs) => Some(refs),
        _ => None,
    };
    let verified_cf = match source {
        SourceOrigin::VerifiedCf(receipt) => Some(receipt),
        _ => None,
    };
    let mut file_names_owned = rows
        .iter()
        .map(|row| row.file_name.clone())
        .collect::<BTreeSet<_>>();
    let overlay_inputs = if let Some(batch) = overlay.as_deref() {
        let inputs = audit_model_rows(&rows, extract_metadata_xml, None, Some(batch));
        batch.add_predefined(&inputs.0.rows, &mut rows, &mut file_names_owned)?;
        Some(inputs)
    } else {
        None
    };
    let mut versions_blob = config_versions_blob(&rows)?;
    let check_archive = || {
        check_reference_inventory(
            versions_blob.as_deref(),
            &file_names_owned,
            VersionsBlobOrigin::CfStorageImage,
            InventoryRequirement::AllowExtraRows,
        )
    };
    let inventory_verified = match source {
        SourceOrigin::VerifiedCf(receipt) => receipt.inventory_proves_absence,
        SourceOrigin::FullCf => check_archive()
            .context("ConfigDumpInfo.xml not written [id=versions kind=Service name=versions]")?,
        // Detached entries may be a subset exported to fresh scratch.
        // Check any supplied list before allowing them to replace a tree.
        SourceOrigin::Standalone if replace_output => {
            check_archive()?;
            false
        }
        _ => false,
    };
    let needs_standalone_refs =
        file_names_have_standalone_content_asset(file_names_owned.iter().map(String::as_str));
    let needs_source_layout_refs = !write_binary_rows;
    let standalone_required_refs = if needs_standalone_refs && !extract_metadata_xml {
        standalone_content_reference_uuids_from_config_rows(&rows)
    } else {
        BTreeSet::new()
    };
    let (mut metadata_audit, mut descriptor_inputs) = if let Some(inputs) = overlay_inputs {
        inputs
    } else if extract_metadata_xml
        || extract_module_text
        || needs_standalone_refs
        || needs_source_layout_refs
    {
        audit_for_model(&rows, extract_metadata_xml)
    } else {
        Default::default()
    };
    if let Some(verified) = verified_cf {
        // These service rows are completely validated, not unrecognized
        // metadata or assets. Keep every other discovery miss for the
        // ordinary strict full-source completeness proof.
        metadata_audit
            .misses
            .retain(|name, _| !verified.service_rows.contains(name));
    }
    let metadata_texts = &metadata_audit.rows;
    validate_index_header_revisions(metadata_texts)?;
    if extract_metadata_xml && inventory_scope == RootMetadataInventoryScope::Full {
        validate_interfaces_with_inputs(
            metadata_texts,
            &mut descriptor_inputs,
            source_version.as_str(),
        )?;
    }
    let metadata_texts_by_file_name = metadata_texts
        .iter()
        .map(|row| (row.file_name.as_str(), row))
        .collect::<BTreeMap<_, _>>();
    let mut eds_export = extract_metadata_xml
        .then(|| eds_export::build(metadata_texts, source_version.as_str(), &descriptor_inputs))
        .flatten();
    if let Some(eds) = &eds_export {
        eds.take_rendering_from(&mut descriptor_inputs);
    }
    let configuration_module_groups =
        configuration_module_groups(&file_names_owned, metadata_texts);
    let active_extension = extension::active();
    let mut model_plan = extract_metadata_xml.then(|| {
        model_export::ModelPlan::from_rows(
            &rows,
            metadata_texts,
            source_version,
            true,
            std::mem::take(&mut descriptor_inputs),
            (inventory_verified && active_extension.is_none()).then_some(&file_names_owned),
        )
    });
    // Detached entries can be a subset. A standalone extension has its own
    // manifest and runs with the extension context active.
    // Overlay selects bodies but has the complete descriptor inventory.
    let detached = overlay.is_none()
        && matches!(source, SourceOrigin::Standalone)
        && active_extension.is_none();
    let mut orphans = OrphanDescriptors::from_plan(
        model_plan.as_ref().filter(|_| !detached),
        metadata_texts,
        eds_export.as_ref(),
    );
    // Some field and type indexes read the text slice directly. Give them
    // the same proven owners as the source-path and descriptor readers.
    let live_texts;
    let metadata_texts = if overlay.is_some() && !orphans.unclaimed.is_empty() {
        live_texts = metadata_texts
            .iter()
            .filter(|row| !orphans.contains_row(&row.file_name))
            .cloned()
            .collect::<Vec<_>>();
        &live_texts
    } else {
        metadata_texts
    };
    let inputs = model_plan
        .as_ref()
        .map_or(&descriptor_inputs, |plan| &plan.inputs);
    let mut sources =
        eds_export::SourceRows::new(metadata_texts, eds_export.as_ref()).with_orphans(&orphans);
    let refs_for_standalone =
        extract_metadata_xml || needs_standalone_refs || needs_source_layout_refs;
    if refs_for_standalone || extract_module_text {
        sources.prepare_owner_index(inputs);
    }
    let (
        (mut module_text_paths, command_refs),
        (
            (metadata_refs, metadata_type_indexes),
            (mut form_refs, (mut template_refs, mut subsystem_refs)),
        ),
    ) = parallel::install(|| {
        rayon::join(
            || {
                rayon::join(
                    || {
                        if extract_module_text {
                            module_body_paths_from_texts_with_forms(
                                &rows,
                                &sources,
                                &configuration_module_groups,
                                None,
                            )
                        } else {
                            BTreeMap::new()
                        }
                    },
                    || {
                        if extract_metadata_xml {
                            build_command_interface_reference_index_from_sources(&sources)
                        } else {
                            BTreeMap::new()
                        }
                    },
                )
            },
            || {
                rayon::join(
                    || {
                        rayon::join(
                            || {
                                Arc::new(if extract_metadata_xml {
                                    build_metadata_command_reference_index_from_sources(&sources)
                                } else {
                                    BTreeMap::new()
                                })
                            },
                            || {
                                if extract_metadata_xml || needs_source_layout_refs {
                                    build_source_type_indexes(&sources, |_| {})
                                } else {
                                    MetadataTypeIndexes::default()
                                }
                            },
                        )
                    },
                    || {
                        rayon::join(
                            || {
                                if refs_for_standalone {
                                    build_form_refs_for_rows(&sources)
                                } else {
                                    BTreeMap::new()
                                }
                            },
                            || {
                                rayon::join(
                                    || {
                                        if refs_for_standalone {
                                            build_template_refs_for_rows(&rows, &sources)
                                        } else {
                                            BTreeMap::new()
                                        }
                                    },
                                    || {
                                        if refs_for_standalone {
                                            build_subsystem_refs_for_rows(&sources)
                                        } else {
                                            BTreeMap::new()
                                        }
                                    },
                                )
                            },
                        )
                    },
                )
            },
        )
    })?;
    orphans.filter_references(
        &mut module_text_paths,
        &mut form_refs,
        &mut template_refs,
        &mut subsystem_refs,
    );
    let mut metadata_type_indexes = metadata_type_indexes;
    if let Some(foreign) = foreign {
        merge_foreign_type_references(&mut metadata_type_indexes, foreign);
    }
    respell_any_ib_ref_by_compatibility(&mut metadata_type_indexes, metadata_texts, source_version);
    let MetadataTypeIndexes {
        references: type_index,
        reference_collisions: type_index_collisions,
        dcs: dcs_type_index,
        foreign: foreign_type_ids,
    } = metadata_type_indexes;
    let moxel_generated_types =
        build_moxel_generated_type_index(&type_index, &type_index_collisions);
    let children = (extract_metadata_xml || needs_source_layout_refs)
        .then(|| child_references_by_row(metadata_texts));
    let MetadataObjectReferenceIndexes {
        references: object_refs,
        reused_references,
        resolutions: _object_ref_resolutions,
        ordered_aliases,
    } = if let Some(children) = children.as_deref() {
        let mut indexes = build_metadata_object_reference_indexes_with_children(
            &sources,
            children,
            inputs,
            eds_export.as_ref(),
        );
        if let Some(foreign) = foreign {
            for (uuid, reference) in &foreign.objects {
                indexes.or_insert(uuid.clone(), reference.clone());
            }
        }
        indexes
    } else if needs_standalone_refs {
        MetadataObjectReferenceIndexes::from_legacy(
            &build_standalone_object_reference_index_from_texts(
                metadata_texts,
                &standalone_required_refs,
                &form_refs,
                &template_refs,
                &subsystem_refs,
            ),
        )
    } else {
        MetadataObjectReferenceIndexes::default()
    };
    sources.finish_owner_index();
    // Only XML output also needs the nested headers for the field index.
    let field_children = children.filter(|_| extract_metadata_xml);
    let field_extension = extension::active();
    if let Some(extension) = field_extension.as_deref() {
        extension.note_indexes(&type_index, &object_refs);
    }
    let (
        ((configuration_root_object_refs, role_rights_object_refs), (metadata_order, field_refs)),
        (
            (field_type_refs, type_set_leaves),
            (
                (information_register_master_dimensions, metadata_field_declarations),
                (help_refs, mut body_owners),
            ),
        ),
    ) = parallel::install(|| {
        rayon::join(
            || {
                rayon::join(
                    || {
                        rayon::join(
                            || {
                                if extract_metadata_xml {
                                    build_configuration_root_object_reference_index_from_texts(
                                        metadata_texts,
                                        &object_refs,
                                    )
                                } else {
                                    BTreeMap::new()
                                }
                            },
                            || build_role_rights_object_reference_index(&object_refs, &form_refs),
                        )
                    },
                    || {
                        rayon::join(
                            || {
                                if extract_metadata_xml || needs_source_layout_refs {
                                    build_metadata_order_index_from_texts(metadata_texts)
                                } else {
                                    BTreeMap::new()
                                }
                            },
                            || {
                                field_children.map_or_else(BTreeMap::new, |children| {
                                    build_metadata_field_reference_index_with_children(
                                        metadata_texts,
                                        Some(&children),
                                    )
                                })
                            },
                        )
                    },
                )
            },
            || {
                rayon::join(
                    || {
                        rayon::join(
                            || {
                                Arc::new(if extract_metadata_xml {
                                    build_metadata_field_type_reference_index_from_texts(
                                        metadata_texts,
                                        &type_index,
                                        &reused_references,
                                    )
                                } else {
                                    BTreeMap::new()
                                })
                            },
                            || {
                                // One index, two readers: the information-register
                                // value-owner route and `<FillValue>` both need it.
                                if extract_metadata_xml {
                                    build_metadata_type_set_leaf_index_from_texts(
                                        metadata_texts,
                                        &type_index,
                                    )
                                } else {
                                    MetadataTypeSetLeafIndex::new()
                                }
                            },
                        )
                    },
                    || {
                        rayon::join(
                            || {
                                rayon::join(
                                    || {
                                        Arc::new(if extract_metadata_xml {
                                            build_information_register_master_dimension_index_from_texts(
                                                metadata_texts,
                                                &type_index,
                                                &object_refs,
                                                &form_refs,
                                                XML_2_21_PRESERVES_RAW_REGISTER_DATA_PATHS && source_version == InfobaseConfigSourceVersion::V2_21,
                                            )
                                        } else {
                                            InformationRegisterMasterDimensionIndex::new()
                                        })
                                    },
                                    || {
                                        if extract_metadata_xml {
                                            build_metadata_field_declaration_index_from_texts(
                                                metadata_texts,
                                                &object_refs,
                                                &type_index,
                                                field_extension.as_deref(),
                                            )
                                            .written_as(source_version)
                                            .withholding_register_dimensions(
                                                !form_compatibility_from_texts(
                                                    metadata_texts,
                                                    source_version,
                                                )
                                                .no_main_table_default_picture_marked,
                                            )
                                        } else {
                                            MetadataFieldDeclarationIndex::default()
                                        }
                                    },
                                )
                            },
                            || {
                                rayon::join(
                                    || {
                                        if extract_metadata_xml {
                                            build_help_reference_index(
                                                &object_refs,
                                                &form_refs,
                                                &template_refs,
                                                &subsystem_refs,
                                            )
                                        } else {
                                            BTreeMap::new()
                                        }
                                    },
                                    || {
                                        if extract_metadata_xml || needs_source_layout_refs {
                                            build_body_owner_source_index_for_rows(
                                                &sources,
                                                &subsystem_refs,
                                            )
                                        } else {
                                            BTreeMap::new()
                                        }
                                    },
                                )
                            },
                        )
                    },
                )
            },
        )
    })?;
    orphans.retain_live(&mut body_owners);
    let mut help_refs = help_refs;
    if let Some(owner) = foreign.and_then(|refs| refs.external_help_owner.as_deref()) {
        externalize_help_references(&mut help_refs, owner);
    }
    let mut metadata_field_declarations = metadata_field_declarations;
    if let Some(extension) = field_extension {
        extension.inherit_table_fields(&mut metadata_field_declarations, &object_refs)?;
    }
    let information_register_field_refs = if extract_metadata_xml {
        build_information_register_field_reference_index_from_texts(
            metadata_texts,
            &type_index,
            &type_set_leaves,
        )
    } else {
        BTreeMap::new()
    };
    let mut source_assets = source_asset_paths_with_indexes(
        &rows,
        &sources,
        &configuration_module_groups,
        &command_refs,
        &metadata_refs,
        &object_refs,
        &field_refs,
        &type_index,
        &form_refs,
        &template_refs,
        &subsystem_refs,
    );
    let extension_forms = active_extension
        .as_deref()
        .filter(|_| matches!(source, SourceOrigin::Infobase))
        .map(|context| extension_common_forms(metadata_texts, &file_names_owned, context));
    let source_asset_diagnostics = form_owner_diagnostics(
        &sources,
        verified_cf
            .map(|verified| &verified.common_forms)
            .or(extension_forms.as_ref()),
    );
    let rows_by_file_name = rows
        .iter()
        .map(|row| (row.file_name.as_str(), row))
        .collect::<BTreeMap<_, _>>();
    let lists = source_assets::parent_configuration_list_ids(&source_assets);
    if !lists.is_empty() {
        let mut names = rows_by_file_name.keys().copied().collect::<BTreeSet<_>>();
        if let SourceOrigin::CfUpdate(inputs) = source {
            if lists.iter().any(|id| inputs.changed.contains(id)) {
                return Err(FullCfExportRequired("a supplier list changed").into());
            }
            names.extend(inputs.supplier_ids.iter().map(String::as_str));
        }
        let list_texts = lists
            .into_iter()
            .filter_map(|id| {
                let bytes = rows_by_file_name.get(id.as_str())?.binary_bytes().ok()?;
                Some((id, source_assets::inflated_row_text(&bytes)?))
            })
            .collect();
        source_assets::insert_parent_configuration_assets(
            &mut source_assets,
            &list_texts,
            &names,
            metadata_texts,
        );
        // Retained names prove presence, but this render owes no vendor files.
        if matches!(source, SourceOrigin::CfUpdate(_)) {
            source_assets.retain(|id, _| file_names_owned.contains(id));
        }
    }
    let mut source_asset_discovery_misses = source_asset_discovery_misses(
        &sources,
        &file_names_owned.iter().map(String::as_str).collect(),
        &configuration_module_groups,
        &rows_by_file_name,
        &command_refs,
        &metadata_refs,
        &object_refs,
        &field_refs,
        &type_index,
        &subsystem_refs,
        &form_refs,
        &template_refs,
    );
    if let Some(verified) = verified_cf {
        source_asset_discovery_misses.retain(|name, _| !verified.service_rows.contains(name));
    }
    let standalone_refs = if needs_standalone_refs
        && source_assets
            .values()
            .any(|asset| matches!(asset.kind, SourceAssetKind::StandaloneContent))
    {
        if extract_metadata_xml {
            build_standalone_content_references(
                metadata_texts,
                &configuration_root_object_refs,
                &form_refs,
                &template_refs,
                &subsystem_refs,
            )
        } else {
            build_standalone_content_references_for_uuids(
                metadata_texts,
                &standalone_required_refs,
                &build_configuration_root_object_reference_index_from_texts(
                    metadata_texts,
                    &object_refs,
                ),
                &form_refs,
                &template_refs,
                &subsystem_refs,
            )
        }
    } else {
        StandaloneContentReferences::default()
    };
    let standalone_refs = {
        let mut refs = standalone_refs;
        refs.storage_record_uuids =
            storage_record_uuids_from_file_names(file_names_owned.iter().map(String::as_str));
        refs
    };
    let (list_inputs, needs_predefined_item_refs) = match source {
        SourceOrigin::CfUpdate(inputs) => {
            let retained = inputs.predefined.as_slice();
            if !predefined_data_body_file_names(&body_owners).is_disjoint(&file_names_owned) {
                return Err(FullCfExportRequired("a predefined item list changed").into());
            }
            let candidates = retained.iter().map(|row| row.file_name.clone()).collect();
            (
                retained,
                predefined_data_needs_item_references(&candidates, &body_owners),
            )
        }
        _ => (
            rows.as_slice(),
            predefined_data_needs_item_references(&file_names_owned, &body_owners),
        ),
    };
    // Form export has its own forward predefined-item index below. Building
    // descriptor XML for inverse name lookup is only necessary for edits.
    let predefined_item_refs = if needs_predefined_item_refs && overlay.is_none() {
        build_predefined_item_reference_index(list_inputs, &body_owners, &type_index, &object_refs)?
    } else {
        BTreeMap::new()
    };
    let metadata_value_owner_file_names = eager_metadata_value_owner_file_names(metadata_texts);
    let mut metadata_value_owner_ids = selected_metadata_predefined_owner_ids(
        metadata_texts,
        &metadata_value_owner_file_names,
        &type_index,
        &object_refs,
        &body_owners,
    );
    metadata_value_owner_ids.extend(business_process_flowchart_predefined_owner_ids(
        &rows,
        &business_process_flowchart_file_names(metadata_texts),
        &type_index,
        &object_refs,
        &body_owners,
    ));
    let metadata_value_body_owners = body_owners
        .iter()
        .filter(|(uuid, _)| metadata_value_owner_ids.contains(*uuid))
        .map(|(uuid, owner)| (uuid.clone(), owner.clone()))
        .collect::<BTreeMap<_, _>>();
    let metadata_value_predefined_item_refs = if overlay.is_some() {
        BTreeMap::new()
    } else {
        build_predefined_item_reference_index(
            list_inputs,
            &metadata_value_body_owners,
            &type_index,
            &object_refs,
        )?
    };
    let configuration_root_child_order =
        build_configuration_root_child_order_from_texts(metadata_texts);
    let mut form_object_refs = object_refs.clone();
    form_object_refs.extend(build_form_predefined_item_reference_index(
        list_inputs,
        &body_owners,
        &type_index,
        &object_refs,
    ));
    let inherited_tables = if let Some(extension) = extension::active() {
        extension.inherit_form_metadata_children(&mut form_object_refs)?
    } else {
        BTreeSet::new()
    };
    let form_object_ref_index = FormObjectRefIndex::new(&form_object_refs)
        .with_inherited_tables(inherited_tables)
        .with_reused_references(reused_references);
    let mut metadata_object_refs = object_refs.clone();
    extend_metadata_owner_value_references(&mut metadata_object_refs, &predefined_item_refs)?;
    extend_metadata_owner_value_references(
        &mut metadata_object_refs,
        &metadata_value_predefined_item_refs,
    )?;
    // A path claimed by two storage entries is a refusal about those entries,
    // not about the export: both are withheld and named, and everything that
    // claims its path alone is still produced.
    let mut source_asset_diagnostics = source_asset_diagnostics;
    if inventory_verified
        && source_version == InfobaseConfigSourceVersion::V2_22
        && active_extension.is_none()
        && rows.len() == file_names_owned.len()
        && let Some(plan) = model_plan.as_ref()
    {
        let candidates = orphans.detached_form_candidates(
            plan,
            metadata_texts,
            &file_names_owned,
            |owner, name| {
                configuration_module_groups.contains(owner)
                    || config_dump_info::is_configuration_alias(owner, &object_refs)
                    || metadata_object_refs.contains_key(owner)
                    || form_refs.contains_key(owner)
                    || body_owners.contains_key(owner)
                    || source_assets.contains_key(name)
                    || module_text_paths.contains_key(name)
                    || eds_export
                        .as_ref()
                        .and_then(|eds| eds.reference_name(owner))
                        .is_some()
            },
        );
        for row in &rows {
            if row.part_no == 0
                && let Some(owner) = candidates.get(row.file_name.as_str())
                && let Ok(bytes) = row.binary_bytes()
            {
                orphans.record_detached_form(owner, &bytes);
            }
        }
    }
    orphans.retain_live(&mut source_assets);
    orphans.retain_live(&mut source_asset_diagnostics);
    orphans.retain_live(&mut source_asset_discovery_misses);
    for (file_name, message) in
        colliding_source_asset_paths(&source_assets, &source_asset_diagnostics)
    {
        source_assets.remove(&file_name);
        source_asset_diagnostics.insert(file_name, message);
    }
    // Forms, templates, subsystems, and canonical module bodies each resolve
    // their own output path through their own reference index, never through
    // `source_assets`, so two rows that resolve to the identical path there
    // are invisible to the check above and would otherwise race a writer. The
    // same row uuid can be a claimant on more than one route at once (a
    // form's body is both a source asset and a module-text owner, each with
    // its own target path), so refusal is tracked per route rather than by a
    // single flat file-name key: refusing a colliding module path must not
    // also withhold that row's unrelated, non-colliding source asset.
    let mut reference_collisions = colliding_reference_output_paths(
        &source_assets,
        &form_refs,
        &template_refs,
        &subsystem_refs,
        &module_text_paths,
    );
    for (file_name, message) in std::mem::take(&mut reference_collisions.source_assets) {
        if source_assets.remove(&file_name).is_some() {
            source_asset_diagnostics.insert(file_name, message);
        }
    }

    let mut field_rows = Vec::new();
    let overlay_plan = if overlay.is_some() {
        model_plan.take()
    } else {
        None
    };
    let model_export = if let Some(plan) = model_plan {
        if plan.has_descriptors() {
            let predefined_names = plan.predefined_body_file_names();
            if matches!(source, SourceOrigin::CfUpdate(_))
                && !predefined_names.is_disjoint(&file_names_owned)
            {
                // A changed list can alter references in unchanged descriptors.
                return Err(FullCfExportRequired("a predefined item list changed").into());
            }
            let predefined_rows: Vec<ConfigRow> = list_inputs
                .iter()
                .filter(|row| predefined_names.contains(&row.file_name))
                .cloned()
                .collect();
            let legacy = model_export::LegacyNames {
                include_config_save: false,
                orphans: &orphans,
                object_refs: &object_refs,
                type_index: &type_index,
                form_refs: &form_refs,
                template_refs: &template_refs,
            };
            let complete = plan.names_from_rows_alone(metadata_texts);
            field_rows = field_reference_rows(&plan, &rows);
            match model_export::ModelExport::build(
                plan,
                &rows,
                metadata_texts,
                &predefined_rows,
                (!complete || foreign.is_some()).then_some(&legacy),
                foreign,
                active_extension.as_deref(),
            ) {
                Ok(built) => Some(built),
                Err(_) if continue_on_row_error && !matches!(source, SourceOrigin::CfUpdate(_)) => {
                    None
                }
                Err(error) => return Err(error),
            }
        } else {
            None
        }
    } else {
        None
    };
    if overlay.is_none()
        && let Some(model) = &model_export
    {
        if matches!(source, SourceOrigin::CfUpdate(_)) {
            model.validate_references_with(&file_names_owned, |error| {
                error.context(FullCfExportRequired(
                    "descriptor references require the complete CF inventory",
                ))
            })?;
        } else {
            model.validate_reference_publication(&file_names_owned)?;
        }
        validate_selected_fields(model, &field_rows, &file_names_owned)?;
    }
    // A row's own write error stays that row's: this path can go on past a
    // failed row, so its files are written on the row's thread.
    // Standalone CFE deliberately omits ConfigDumpInfo.xml, but a full
    // extension source export still needs the same actual writer receipt.
    // Recording the paths is independent of adding that database-only file.
    let capture_source_receipt = (generate_config_dump_info && verified_cf.is_some())
        || (extension::active().is_some()
            && inventory_scope == RootMetadataInventoryScope::Full
            && source_asset_scope == SourceAssetCompletenessScope::Full);
    let output = match overlay.as_deref() {
        Some(batch) => batch.writer(),
        None => OutputWriter::inline().with_existing_folder(output_dir),
    };
    let output = if capture_source_receipt {
        output.recording_written()
    } else {
        output
    };
    let mode = configuration_compatibility_mode_from_texts(metadata_texts, source_version);
    let asset_files = reference_asset_files(
        &file_names_owned,
        &source_assets,
        &body_owners,
        &configuration_module_groups,
    );
    if let (Some(eds), Some(model)) = (&mut eds_export, &model_export) {
        eds.bind_configuration(model.names());
    }
    let asset_names = model_export::asset_names(
        model_export.as_ref(),
        &file_names_owned,
        metadata_texts,
        eds_export.as_ref(),
        &asset_files,
    );
    // Only edited forms need to bind configuration names into the EDS index.
    let overlay_eds = if overlay.is_some() {
        eds_export.take()
    } else {
        None
    };
    let context = DumpRowContext {
        orphans: &orphans,
        asset_names: &asset_names,
        output: &output,
        fail_on_model_fallback: overlay.is_some()
            || (model_export.is_some() && model_export::fail_on_fallback()),
        model_export: model_export.as_ref(),
        eds_export: eds_export.as_ref(),
        output_dir,
        table,
        source_version,
        chart_series_names: MoxelChartSeriesAutomaticName::Stored,
        empty_dcs_picture: export_empty_dcs_picture_spelling(),
        write_binary_rows,
        inflate,
        extract_module_text,
        extract_metadata_xml,
        collect_all_source_asset_diagnostics,
        selected_metadata_validator: None,
        requested_descriptor: None,
        refused_output_paths: &reference_collisions,
        module_text_paths: &module_text_paths,
        source_assets: &source_assets,
        metadata_texts_by_file_name: &metadata_texts_by_file_name,
        command_refs: &command_refs,
        metadata_refs: &metadata_refs,
        metadata_command_facts: &metadata_refs,
        type_index: &type_index,
        type_index_collisions: &type_index_collisions,
        foreign_type_ids: &foreign_type_ids,
        moxel_generated_types: &moxel_generated_types,
        dcs_type_index: &dcs_type_index,
        object_refs: &object_refs,
        metadata_object_refs: &metadata_object_refs,
        configuration_root_object_refs: &configuration_root_object_refs,
        predefined_item_refs: &predefined_item_refs,
        form_object_refs: &form_object_refs,
        form_object_ref_index: &form_object_ref_index,
        role_rights_object_refs: &role_rights_object_refs,
        metadata_order: &metadata_order,
        configuration_root_child_order: &configuration_root_child_order,
        field_refs: &field_refs,
        field_type_refs: &field_type_refs,
        information_register_field_refs: &information_register_field_refs,
        information_register_master_dimensions: &information_register_master_dimensions,
        metadata_field_declarations: &metadata_field_declarations,
        help_refs: &help_refs,
        standalone_refs: &standalone_refs,
        form_refs: &form_refs,
        subsystem_refs: &subsystem_refs,
        file_names: &file_names_owned,
        body_owners: &body_owners,
        configuration_module_groups: &configuration_module_groups,
        forms_declare_dcs_schema_namespace: forms_declare_dcs_schema_namespace(mode.as_deref()),
        template_font_scale: template_font_scale(source, metadata_texts, source_version),
        form_compatibility: form_compatibility_from_texts(metadata_texts, source_version),
    };
    if let Some(batch) = overlay {
        // Reuse the complete export indexes, before any filesystem operation.
        batch.rebuild(
            &context,
            &rows,
            metadata_texts,
            overlay_plan.context("missing overlay plan")?,
            &ordered_aliases,
            overlay_eds,
        )?;
        return Ok(None);
    }
    for row in &rows {
        if asset_files.contains(&row.file_name) {
            let bytes = match row.binary_bytes() {
                Ok(bytes) => bytes,
                Err(_) if continue_on_row_error => continue,
                Err(error) => return Err(error).context(row.file_name.clone()),
            };
            context.validate_asset_references(&row.file_name, &bytes, continue_on_row_error)?;
        }
    }
    if replace_output {
        prepare_output_dir(output_dir, true)?;
    }
    prepare_dump_output(
        output_dir,
        table,
        false,
        write_binary_rows,
        inflate,
        extract_module_text,
    )?;
    let dumped_rows = parallel::install(|| {
        rows.par_iter()
            .map(|row| dump_table_row(&context, row))
            .collect::<Vec<_>>()
    })?;

    let mut manifests = Vec::with_capacity(dumped_rows.len());
    let mut binary_bytes = 0;
    let mut inflated_rows = 0;
    let mut module_text_rows = 0;
    let mut metadata_xml_rows = 0;
    let mut source_asset_rows = 0;
    let mut source_asset_completeness = SourceAssetCompletenessReport::default();
    let mut metadata_extraction_diagnostics = BTreeMap::new();
    let mut model_fallbacks = BTreeMap::new();
    let mut failed_rows = Vec::new();
    for (row, dumped) in rows.iter().zip(dumped_rows) {
        let mut dumped = match dumped {
            Ok(dumped) => dumped,
            Err(error) if continue_on_row_error => {
                failed_rows.push(FailedDumpRow {
                    file_name: row.file_name.clone(),
                    message: format!("{error:#}"),
                });
                continue;
            }
            Err(error) => return Err(error),
        };
        if source_asset_discovery_misses
            .get(&row.file_name)
            .map(String::as_str)
            == Some(ACCUMULATION_REGISTER_AGGREGATES_EMPTY)
        {
            dumped.manifest.no_file_kind = Some(EMPTY_AGGREGATES);
        }
        dumped
            .manifest
            .reconcile_empty_body(&mut source_asset_discovery_misses);
        if continue_on_row_error || orphans.contains_row(&dumped.manifest.file_name) {
            context.account_source_row(
                &mut dumped,
                source,
                &template_refs,
                &source_asset_diagnostics,
                &source_asset_discovery_misses,
            );
        }
        if continue_on_row_error && let Err(error) = validate_cf_service(row, source) {
            failed_rows.push(FailedDumpRow {
                file_name: row.file_name.clone(),
                message: format!("{error:#}"),
            });
        }
        binary_bytes += dumped.binary_bytes;
        inflated_rows += dumped.inflated_rows;
        module_text_rows += dumped.module_text_rows;
        metadata_xml_rows += dumped.metadata_xml_rows;
        source_asset_rows += dumped.source_asset_rows;
        source_asset_completeness.merge(&dumped.source_assets);
        if let Some(diagnostic) = dumped.metadata_xml_diagnostic {
            metadata_extraction_diagnostics.insert(row.file_name.clone(), diagnostic);
        }
        if let Some(reason) = dumped.model_fallback {
            model_fallbacks.insert(row.file_name.clone(), reason);
        }
        manifests.push(dumped.manifest);
    }
    model_export::check_fallbacks(model_fallbacks)?;
    if let Some(extension) = extension::active() {
        for (file_name, diagnostic) in &metadata_extraction_diagnostics {
            extension.note_diagnostic(file_name, extension::describe_diagnostic(diagnostic));
        }
    }
    for (source_row_id, reason) in &source_asset_discovery_misses {
        source_asset_completeness.record_affected_reason(source_asset_audit_entry(
            table,
            source_row_id,
            source_assets.get(source_row_id),
            format!("source_asset.discovery.{reason}"),
            "source_asset_candidate_missing",
        ));
    }
    orphans.retain_live(&mut metadata_audit.misses);
    for (source_row_id, reason) in &metadata_audit.misses {
        source_asset_completeness.record_affected_reason(source_asset_audit_entry(
            table,
            source_row_id,
            source_assets.get(source_row_id),
            format!(
                "source_asset.discovery.metadata_decode_miss.{}",
                reason.as_str()
            ),
            "source_asset_candidate_missing",
        ));
    }
    for source_row_id in source_asset_diagnostics.keys() {
        source_asset_completeness.record_affected_reason(source_asset_audit_entry(
            table,
            source_row_id,
            source_assets.get(source_row_id),
            "source_asset.form_owner_resolution.uncertain".to_string(),
            "source_asset_identity_uncertain",
        ));
    }
    source_asset_completeness.finish_inventory(
        source_asset_scope,
        source_asset_discovery_misses.is_empty()
            && metadata_audit.misses.is_empty()
            && source_asset_diagnostics.is_empty(),
        source_assets.len() + source_asset_discovery_misses.len() + metadata_audit.misses.len(),
    );

    let mut inventory_omissions = BTreeSet::new();
    // Incremental renders omit retained bodies. Their caller updates the
    // destination inventory instead of constructing one from the subset.
    if generate_config_dump_info && !matches!(source, SourceOrigin::CfUpdate(_)) {
        // Fragments without a snapshot envelope have no inventory. Once
        // the archive supplies a root or version, require the versions map.
        let snapshot = matches!(source, SourceOrigin::FullCf | SourceOrigin::VerifiedCf(_));
        if snapshot
            && versions_blob.is_none()
            && let Some(service) = ["root", "version"]
                .into_iter()
                .find(|name| file_names_owned.contains(*name))
        {
            failed_rows.push(FailedDumpRow {
                file_name: service.to_owned(),
                message: "ConfigDumpInfo.xml not written: snapshot has no versions row".to_owned(),
            });
        }
        let mut versions_origin = VersionsBlobOrigin::CfStorageImage;
        if versions_blob.is_none()
            && !rows.iter().any(|row| row.file_name == "root")
            && let Some(row) = rows.iter().find(|row| row.file_name == "configinfo")
            && row.part_no == 0
        {
            versions_blob = Some(
                row.binary_bytes()
                    .context("configinfo row is not valid hex")?,
            );
            versions_origin = VersionsBlobOrigin::ExtensionConfigInfo;
        }

        let mut emitted_source_asset_paths = BTreeMap::<String, PathBuf>::new();
        for manifest in &manifests {
            let Some(path) = manifest.source_asset_path.as_ref().map(PathBuf::from) else {
                continue;
            };
            if let Some(previous) =
                emitted_source_asset_paths.insert(manifest.file_name.clone(), path.clone())
                && previous != path
            {
                bail!(
                    "Config source asset {} was emitted to both {} and {}",
                    manifest.file_name,
                    previous.display(),
                    path.display()
                );
            }
        }
        if let Some(versions_blob) = versions_blob {
            let written = write_config_dump_info(
                &output,
                output_dir,
                source_version,
                &versions_blob,
                versions_origin,
                if snapshot {
                    ConfigDumpInfoPartialInventoryPolicy::Fail
                } else {
                    ConfigDumpInfoPartialInventoryPolicy::Skip
                },
                ConfigDumpInfoInventory {
                    cf_rows: Some(&rows_by_file_name),
                    emitted_rows: &manifests,
                    orphans: &orphans,
                    file_names: &file_names_owned,
                    metadata_texts: &metadata_audit.rows,
                    object_refs: &object_refs,
                    eds_export: eds_export.as_ref(),
                    form_refs: &form_refs,
                    template_refs: &template_refs,
                    subsystem_refs: &subsystem_refs,
                    module_text_paths: &module_text_paths,
                    source_assets: &source_assets,
                    emitted_source_asset_paths: &emitted_source_asset_paths,
                    configuration_module_groups: &configuration_module_groups,
                },
            );
            // A full snapshot must get a positive writer result. Keep the
            // diagnostic on the service entry alongside all other row errors.
            let result = written.and_then(|emitted| {
                if let Some(inventory) = emitted {
                    inventory_omissions = inventory.omitted;
                } else {
                    anyhow::ensure!(!snapshot, "incomplete snapshot inventory");
                }
                Ok(())
            });
            if let Err(error) = result {
                let entry = if versions_origin == VersionsBlobOrigin::ExtensionConfigInfo {
                    "configinfo"
                } else {
                    "versions"
                };
                failed_rows.push(FailedDumpRow {
                    file_name: entry.to_string(),
                    message: format!("ConfigDumpInfo.xml not written: {error:#}"),
                });
            }
        } else if let Some(extension) = extension::active()
            && let Some(packed_sha1) = extension.packed_sha1()
        {
            // A configuration extension has no `versions` row: its CAS
            // manifest holds the digest of every row instead.
            let written = config_dump_info::write_extension_config_dump_info(
                &output,
                output_dir,
                source_version,
                packed_sha1,
                ConfigDumpInfoPartialInventoryPolicy::Fail,
                ConfigDumpInfoInventory {
                    cf_rows: None,
                    emitted_rows: &manifests,
                    orphans: &orphans,
                    file_names: &file_names_owned,
                    metadata_texts: &metadata_audit.rows,
                    object_refs: &object_refs,
                    eds_export: eds_export.as_ref(),
                    form_refs: &form_refs,
                    template_refs: &template_refs,
                    subsystem_refs: &subsystem_refs,
                    module_text_paths: &module_text_paths,
                    source_assets: &source_assets,
                    emitted_source_asset_paths: &emitted_source_asset_paths,
                    configuration_module_groups: &configuration_module_groups,
                },
            )?;
            anyhow::ensure!(written, "ConfigDumpInfo.xml not written for extension");
        }
    }

    let metadata_root_inventory = if extract_metadata_xml {
        let indexed_roots = configuration_root_metadata_file_names_from_texts(&metadata_audit.rows);
        let (candidates, candidate_set_complete) = selected_root_metadata_candidates(
            &metadata_audit,
            &file_names_owned,
            inventory_scope,
            indexed_roots.as_ref(),
        );
        audit_root_metadata_inventory(
            &candidates,
            &metadata_audit,
            &manifests,
            &metadata_extraction_diagnostics,
            inventory_scope,
            candidate_set_complete,
        )
    } else {
        RootMetadataInventoryReport::default()
    };
    for failure in &mut failed_rows {
        let id = &failure.file_name;
        let identity = if cf_service_kind(id, source).is_some() {
            format!("kind=Service name={id}")
        } else {
            context.row_identity(id)
        };
        failure.message.push_str(&format!(" [id={id} {identity}]"));
    }
    let (_, written_paths) = output.finish_with_written()?;
    Ok(Some(DumpedTable {
        skipped_warnings: Vec::new(),
        rows: manifests,
        failed_rows,
        configuration_id: model_export
            .as_ref()
            .and_then(model_export::ModelExport::configuration_id)
            .map(str::to_owned),
        binary_bytes,
        inflated_rows,
        module_text_rows,
        metadata_xml_rows,
        source_asset_rows,
        source_assets: source_asset_completeness,
        metadata_root_inventory,
        inventory_omissions,
        written_source_paths: capture_source_receipt.then_some(written_paths),
        timings: MssqlDumpTimingReport::default(),
        incremental: None,
    }))
}

fn read_native_inventory_versions(
    sql: &crate::sql::SqlExec,
    database: &str,
    table: &str,
) -> Result<BinaryConfigRow> {
    fetch_binary_rows(
        sql,
        database,
        table,
        &BTreeSet::from([STAGE_INVENTORY_ROW.to_owned()]),
        false,
    )?
    .into_iter()
    .find(|row| row.file_name == STAGE_INVENTORY_ROW && row.part_no == 0)
    .ok_or_else(|| anyhow!("full Config export has no versions row"))
}

impl ConfigDumpInfoInventory<'_> {
    // Native sync skips unlisted bodies when the inventory matches. Report
    // what the index establishes without pretending to have decoded them.
    fn skipped_sync_warnings(
        &self,
        current: &config_dump_info::CurrentVersions,
        names: &BTreeMap<String, String>,
    ) -> Vec<String> {
        let mut warnings = Vec::new();
        for id in current.tail.keys() {
            let owner = id.split_once('.').map_or(id.as_str(), |(owner, _)| owner);
            if cf_service_kind(id, SourceOrigin::FullInfobase).is_some()
                || cf_dynamic_alias(id)
                || self
                    .template_refs
                    .get(owner)
                    .is_some_and(|template| template.orphaned)
            {
                continue;
            }
            if self.orphans.contains_row(id) {
                let name = &self.orphans.unclaimed[owner];
                warnings.push(format!(
                    "{ORPHAN_DESCRIPTOR}: skipped by sync [id={id} name={name}]"
                ));
                continue;
            }
            if let Err(error) = config_dump_info::config_dump_top_name(
                id,
                names,
                self.module_text_paths,
                self.source_assets,
                self.emitted_source_asset_paths,
            ) {
                warnings.push(format!(
                    "{UNKNOWN_STORAGE_ROW}: skipped by sync [id={id}] {error}"
                ));
            } else {
                warnings.push(config_dump_info::uncounted_warning(id));
            }
        }
        for id in current.vendors.keys() {
            if !self.source_assets.contains_key(id) {
                warnings.push(format!(
                    "{UNRESOLVED_PARENT_BODY}: vendor .cf has no unique supplier name [id={id}]"
                ));
            }
        }
        warnings
    }
}

fn native_inventory_table_report(timings: MssqlDumpTimingReport) -> DumpedTable {
    DumpedTable {
        skipped_warnings: Vec::new(),
        rows: Vec::new(),
        failed_rows: Vec::new(),
        configuration_id: None,
        binary_bytes: 0,
        inflated_rows: 0,
        module_text_rows: 0,
        metadata_xml_rows: 0,
        source_asset_rows: 0,
        source_assets: SourceAssetCompletenessReport::default(),
        metadata_root_inventory: RootMetadataInventoryReport::default(),
        inventory_omissions: BTreeSet::new(),
        written_source_paths: None,
        timings,
        incremental: None,
    }
}

#[expect(
    clippy::drop_non_drop,
    clippy::redundant_locals,
    clippy::too_many_arguments,
    reason = "moved verbatim in #559; cleanup later"
)]
fn dump_table_rows_streamed(
    sql: &crate::sql::SqlExec,
    database: &str,
    selected_file_names: &BTreeSet<String>,
    inventory_plan: MssqlExportInventoryPlan,
    mut current_descriptors: Option<&mut Vec<ConfigRow>>,
    output_dir: &Path,
    replace_output: bool,
    write_binary_rows: bool,
    inflate: bool,
    extract_module_text: bool,
    extract_metadata_xml: bool,
    source_version: InfobaseConfigSourceVersion,
    chart_series_names: MoxelChartSeriesAutomaticName,
    collect_all_source_asset_diagnostics: bool,
    sink: Option<Arc<dyn FileSink>>,
    main_configuration: bool,
    empty_configuration_from_rows: bool,
    incremental: Option<&incremental::IncrementalExport>,
    selected_object_export: bool,
    scope: DescriptorScope<'_>,
) -> Result<DumpedTable> {
    let requested_descriptor = match scope {
        DescriptorScope::Export => None,
        DescriptorScope::Validate(path) => path,
    };
    let table = inventory_plan.role().sql_name();
    let inventory_only = sink.as_ref().is_some_and(|sink| sink.inventory_only());
    let generate_config_dump_info = inventory_plan.config_dump_info_eligible();
    if incremental.is_some() && (!generate_config_dump_info || sink.is_some()) {
        bail!(
            "--base and --sync need the export of the whole configuration that writes \
             ConfigDumpInfo.xml"
        );
    }
    let (inventory_scope, source_asset_scope) = inventory_scopes(inventory_plan);
    let headers_started = Instant::now();
    // A point read needs the whole SQL inventory to resolve ConfigSave,
    // but only the selected published rows belong to the conversion.
    let whole_view = main_configuration
        && sink.is_some()
        && !selected_object_export
        && !selected_file_names.is_empty()
        && offline_rows::active().is_none();
    let all = BTreeSet::new();
    let filter = if whole_view {
        &all
    } else {
        selected_file_names
    };
    let headers = fetch_row_headers(sql, database, table, filter)?;
    // Everything below reads the configuration an active dynamic generation
    // publishes; without one this leaves the headers and every later query
    // exactly as they were.
    let mut headers = if selected_object_export && main_configuration {
        headers
    } else {
        install_storage_overlay(sql, database, table, filter, headers, main_configuration)?
    };
    if whole_view {
        headers.retain(|row| selected_file_names.contains(&row.file_name));
    }
    let fetch_headers_ms = elapsed_ms(headers_started);
    let mut timings = MssqlDumpTimingReport {
        fetch_headers_ms,
        fetch_headers_sqlcmd_ms: fetch_headers_ms,
        ..MssqlDumpTimingReport::default()
    };
    // An infobase right after `infobase create`: no row at all (#469). The
    // platform exports the default configuration it makes up for it.
    let default_language = (headers.is_empty()
        && (main_configuration || empty_configuration_from_rows)
        && generate_config_dump_info
        && extract_metadata_xml
        && selected_file_names.is_empty())
    .then(empty_configuration::interface_language)
    .transpose()?;
    if let Some(language) = default_language {
        // Empty storage still owns native full-export validation. A reference
        // containing removed rows must refuse before publishing defaults.
        let mut selection = incremental::RowSelection::default();
        let mut publication = None;
        if let Some(plan) = incremental {
            selection = plan.select_for_export(
                &BTreeMap::new(),
                Some(&incremental::ConfigurationNames::default()),
                source_version,
            )?;
            plan.check_previous(output_dir, &mut selection)?;
            if plan.native_sync() && selection.full_reason.is_none() {
                let mut report = native_inventory_table_report(timings);
                report.incremental = Some(plan.summary(0, Vec::new(), &selection));
                return Ok(report);
            }
            if plan.is_native() {
                incremental::prepare_output_dir(output_dir)?;
            }
            publication = Some(plan.prepare_publication(output_dir, &selection)?);
        }
        prepare_dump_output(
            output_dir,
            table,
            replace_output,
            write_binary_rows,
            inflate,
            extract_module_text,
        )?;
        let output = match sink {
            Some(sink) => OutputWriter::from_env_to_sink(sink),
            None => OutputWriter::from_env().with_existing_folder(output_dir),
        };
        let mut output = if let Some(plan) = incremental {
            output.stage(output_dir, plan.native_sync())?
        } else {
            output
        };
        let inventory = empty_configuration::write(&output, output_dir, source_version, language)?;
        output.drain()?;
        output.write(output_dir.join(incremental::CONFIG_DUMP_INFO), inventory)?;
        let removed = publication
            .map(|publication| output.publish(publication))
            .transpose()?
            .unwrap_or_default();
        let written = output.finish()?;
        timings.add_output_write(&written);
        let incremental =
            incremental.map(|plan| plan.summary(written.files as usize, removed, &selection));
        let mut source_assets = SourceAssetCompletenessReport::default();
        source_assets.finish_inventory(source_asset_scope, true, 0);
        let metadata_root_inventory = RootMetadataInventoryReport {
            scope: inventory_scope,
            candidate_set_complete: true,
            ..RootMetadataInventoryReport::default()
        };
        return Ok(DumpedTable {
            skipped_warnings: Vec::new(),
            rows: Vec::new(),
            failed_rows: Vec::new(),
            configuration_id: None,
            binary_bytes: 0,
            inflated_rows: 0,
            module_text_rows: 0,
            metadata_xml_rows: 0,
            source_asset_rows: 0,
            source_assets,
            metadata_root_inventory,
            inventory_omissions: BTreeSet::new(),
            written_source_paths: None,
            timings,
            incremental,
        });
    }
    let prepare_started = Instant::now();
    let prepare_cpu = process_cpu_ms();
    let mut file_names = headers
        .iter()
        .map(|row| row.file_name.clone())
        .collect::<BTreeSet<_>>();
    let needs_standalone_refs =
        file_names_have_standalone_content_asset(file_names.iter().map(String::as_str));
    let standalone_body_file_names = if needs_standalone_refs && !extract_metadata_xml {
        standalone_content_asset_file_names(file_names.iter().map(String::as_str))
    } else {
        BTreeSet::new()
    };
    let metadata_file_names = file_names
        .iter()
        .filter(|file_name| !file_name.contains('.'))
        .cloned()
        .collect::<BTreeSet<_>>();
    let metadata_fetch_started = Instant::now();
    let metadata_fetch_cpu = process_cpu_ms();
    let mut metadata_fetch_used_bcp = false;
    let needs_source_layout_refs = !write_binary_rows;
    let check_inventory = !inventory_only && extension::active().is_none();
    if check_inventory && replace_output && !selected_file_names.is_empty() {
        // A selection can replace a directory. Check the complete view of
        // the table, but never use it to infer absence in selected rows.
        let names = fetch_row_headers(sql, database, table, &BTreeSet::new())?
            .into_iter()
            .map(|row| row.file_name)
            .collect::<BTreeSet<_>>();
        if names.contains(STAGE_INVENTORY_ROW) {
            let versions = read_native_inventory_versions(sql, database, table)?;
            check_reference_inventory(
                Some(&versions.binary),
                &names,
                VersionsBlobOrigin::MssqlConfigTable,
                InventoryRequirement::AllowExtraRows,
            )?;
        }
    }
    let check_full_inventory = check_inventory
        && selected_file_names.is_empty()
        && (replace_output || inventory_scope == RootMetadataInventoryScope::Full);
    let mut metadata_rows = if extract_metadata_xml
        || extract_module_text
        || needs_standalone_refs
        || needs_source_layout_refs
    {
        if selected_file_names.is_empty() {
            metadata_fetch_used_bcp = true;
            fetch_metadata_rows(sql, database, table)?
        } else if metadata_file_names.is_empty() {
            Vec::new()
        } else {
            metadata_fetch_used_bcp = true;
            fetch_config_rows(sql, database, table, &metadata_file_names)?
        }
    } else if check_full_inventory && file_names.contains(STAGE_INVENTORY_ROW) {
        // A binary-only overwrite otherwise reads no metadata at all.
        metadata_fetch_used_bcp = true;
        let versions = read_native_inventory_versions(sql, database, table)?;
        vec![config_row_from_binary(versions)]
    } else {
        Vec::new()
    };
    let elapsed = elapsed_ms(metadata_fetch_started);
    timings.prepare_metadata_fetch_ms += elapsed;
    cpu_add(&mut timings, "prepare.metadata_fetch", metadata_fetch_cpu);
    if metadata_fetch_used_bcp {
        timings.prepare_metadata_fetch_bcp_ms += elapsed;
    }
    // The dotless metadata read includes the effective versions row, after
    // generation and stage overlays. Check it before any narrower index read
    // and before an overwrite can publish a replacement.
    let mut early_versions_blob = None;
    let inventory_verified = if check_full_inventory {
        let blob = config_versions_blob(&metadata_rows)?;
        let requirement = if incremental.is_some() {
            InventoryRequirement::Incremental
        } else if generate_config_dump_info {
            InventoryRequirement::Exact
        } else {
            InventoryRequirement::AllowExtraRows
        };
        let verified = check_reference_inventory(
            blob.as_deref(),
            &file_names,
            VersionsBlobOrigin::MssqlConfigTable,
            requirement,
        )?;
        // Selection and ConfigDumpInfo must use the same checked generation.
        if verified && incremental.is_some() {
            early_versions_blob = blob.map(Cow::into_owned);
        }
        verified
    } else {
        false
    };
    let inventory_reuse = sink.as_deref().and_then(FileSink::inventory_reuse);
    let inventory_input_hashes = inventory_reuse.map(|_| {
        let start = PartClock::start();
        let hashes = (
            native_headers_digest(&headers),
            native_rows_digest(&metadata_rows),
        );
        detail_ms(&mut timings, "inventory.input_hashes", start);
        hashes
    });
    if let Some((headers, metadata)) = inventory_input_hashes
        && let Some((verified, xml)) = inventory_reuse.and_then(NativeInventoryAttempt::cached)
        && (verified.format, verified.headers, verified.metadata)
            == (source_version, headers, metadata)
    {
        // Re-read the effective main view. The metadata and exact header
        // sequence determine the routes and the parent-list selection.
        let start = PartClock::start();
        let versions = read_native_inventory_versions(sql, database, table)?;
        let parents = if verified.parent_files.is_empty() {
            Vec::new()
        } else {
            fetch_config_rows(sql, database, table, &verified.parent_files)?
        };
        detail_ms(&mut timings, "inventory.verification_reads", start);
        if native_versions_digest(&versions) == verified.versions
            && native_rows_digest(&parents) == verified.parents
        {
            sink.as_ref().unwrap().accept(
                &output_dir.join(ibcmd_xml::config_dump_info::FILE_NAME),
                &xml,
            )?;
            timings.prepare_indexes_ms = elapsed_ms(prepare_started);
            return Ok(native_inventory_table_report(timings));
        }
    }
    let standalone_body_rows = if !standalone_body_file_names.is_empty() {
        let metadata_fetch_started = Instant::now();
        let rows = fetch_config_rows(sql, database, table, &standalone_body_file_names)?;
        let elapsed = elapsed_ms(metadata_fetch_started);
        timings.prepare_metadata_fetch_ms += elapsed;
        timings.prepare_metadata_fetch_bcp_ms += elapsed;
        rows
    } else {
        Vec::new()
    };
    let standalone_required_refs = if needs_standalone_refs && !extract_metadata_xml {
        standalone_content_reference_uuids_from_config_rows(&standalone_body_rows)
    } else {
        BTreeSet::new()
    };
    let selected_metadata_rows = if extract_metadata_xml
        || extract_module_text
        || needs_standalone_refs
        || needs_source_layout_refs
    {
        metadata_rows
            .iter()
            .filter(|row| metadata_file_names.contains(&row.file_name))
            .cloned()
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let metadata_texts_started = Instant::now();
    let (selected_metadata_audit, mut descriptor_inputs) = if extract_metadata_xml
        || extract_module_text
        || needs_standalone_refs
        || needs_source_layout_refs
    {
        audit_for_model(
            &selected_metadata_rows,
            extract_metadata_xml
                && !inventory_only
                && incremental.is_none()
                && !profile_indexes_only(),
        )
    } else {
        Default::default()
    };
    let selected_metadata_texts = &selected_metadata_audit.rows;
    timings.prepare_metadata_texts_ms += elapsed_ms(metadata_texts_started);
    let selected_configuration_index_needs =
        selected_configuration_source_asset_index_needs_with_metadata(
            &file_names,
            selected_metadata_texts,
        );
    let selected_metadata_index_needs = if selected_configuration_index_needs.is_none() {
        selected_metadata_source_reference_index_needs(selected_metadata_texts)
    } else {
        None
    };
    // Selected native exports validate descriptor values against the model's
    // root/owned identities even when only one object will be converted.
    let natural_broad_metadata_indexes = selected_file_names.is_empty()
        || selected_configuration_index_needs
            .is_some_and(SourceReferenceIndexNeeds::needs_broad_metadata_without_command_refs)
        || selected_metadata_index_needs
            .is_some_and(SourceReferenceIndexNeeds::needs_broad_metadata)
        || needs_standalone_refs
        || (selected_configuration_index_needs.is_none()
            && selected_metadata_index_needs.is_none()
            && selected_export_needs_broad_metadata_indexes(
                extract_module_text,
                &file_names,
                selected_metadata_texts,
            ));
    let selected_has_descriptor_rows = !inventory_only
        && extract_metadata_xml
        && selected_metadata_texts
            .iter()
            .any(|row| !row.file_name.contains('.'));
    let broad_metadata_indexes_without_command_refs = selected_object_export
        || requested_descriptor.is_some()
        || selected_has_descriptor_rows
        || natural_broad_metadata_indexes;
    let mut selected_configuration_body_rows = Vec::new();
    if !broad_metadata_indexes_without_command_refs
        && extract_metadata_xml
        && selected_configuration_index_needs
            .is_some_and(|needs| needs.command_refs || needs.metadata_refs)
    {
        let metadata_fetch_started = Instant::now();
        selected_configuration_body_rows = fetch_config_rows(sql, database, table, &file_names)?;
        let elapsed = elapsed_ms(metadata_fetch_started);
        timings.prepare_metadata_fetch_ms += elapsed;
        timings.prepare_metadata_fetch_bcp_ms += elapsed;
    }
    let selected_command_interface_refs =
        if selected_configuration_index_needs.is_some_and(|needs| needs.command_refs) {
            selected_configuration_command_interface_command_refs(&selected_configuration_body_rows)
        } else {
            Some(BTreeSet::new())
        };
    let mut broad_metadata_indexes = broad_metadata_indexes_without_command_refs;
    if selected_command_interface_refs.is_none() {
        broad_metadata_indexes = true;
    }
    let model_writer_enabled = extract_metadata_xml;
    if broad_metadata_indexes && !selected_file_names.is_empty() {
        let metadata_fetch_started = Instant::now();
        metadata_rows = fetch_metadata_rows(sql, database, table)?;
        let elapsed = elapsed_ms(metadata_fetch_started);
        timings.prepare_metadata_fetch_ms += elapsed;
        timings.prepare_metadata_fetch_bcp_ms += elapsed;
    } else if extract_metadata_xml
        && selected_configuration_index_needs
            .is_some_and(|needs| needs.command_refs || needs.metadata_refs)
    {
        let metadata_fetch_started = Instant::now();
        let targeted_metadata_file_names =
            selected_configuration_direct_metadata_reference_file_names(
                &selected_configuration_body_rows,
            );
        let mut metadata_fetch_used_bcp = false;
        if !targeted_metadata_file_names.is_empty() {
            metadata_fetch_used_bcp = true;
            metadata_rows = fetch_config_rows(sql, database, table, &targeted_metadata_file_names)?;
        }
        let elapsed = elapsed_ms(metadata_fetch_started);
        timings.prepare_metadata_fetch_ms += elapsed;
        if metadata_fetch_used_bcp {
            timings.prepare_metadata_fetch_bcp_ms += elapsed;
        }
        if selected_configuration_index_needs.is_some_and(|needs| needs.command_refs) {
            let metadata_texts_started = Instant::now();
            let direct_metadata_texts = build_metadata_text_rows(&metadata_rows);
            let direct_command_refs =
                build_command_interface_reference_index_from_texts(&direct_metadata_texts);
            let direct_metadata_refs =
                build_metadata_command_reference_index_from_texts(&direct_metadata_texts);
            let unresolved_command_refs = unresolved_command_interface_reference_uuids(
                selected_command_interface_refs
                    .as_ref()
                    .expect("checked selected command interface refs"),
                &direct_command_refs,
                &direct_metadata_refs,
            );
            timings.prepare_metadata_texts_ms += elapsed_ms(metadata_texts_started);
            if !unresolved_command_refs.is_empty() {
                let metadata_fetch_started = Instant::now();
                let broad_metadata_rows = fetch_metadata_rows(sql, database, table)?;
                let elapsed = elapsed_ms(metadata_fetch_started);
                timings.prepare_metadata_fetch_ms += elapsed;
                timings.prepare_metadata_fetch_bcp_ms += elapsed;
                let metadata_texts_started = Instant::now();
                let (owner_rows, resolved_uuids) = selected_owner_metadata_rows_for_uuids(
                    &broad_metadata_rows,
                    &unresolved_command_refs,
                );
                if !owner_rows.is_empty() {
                    metadata_rows = merge_config_rows_by_file_name(metadata_rows, owner_rows);
                }
                if !unresolved_command_refs.is_subset(&resolved_uuids) {
                    metadata_rows = broad_metadata_rows;
                    broad_metadata_indexes = true;
                }
                timings.prepare_metadata_texts_ms += elapsed_ms(metadata_texts_started);
            }
        }
    }
    if !selected_file_names.is_empty()
        && !broad_metadata_indexes
        && !selected_metadata_rows.is_empty()
    {
        let metadata_texts_started = Instant::now();
        let selected_form_file_names = form_metadata_file_names(selected_metadata_texts);
        let direct_metadata_file_names =
            selected_metadata_direct_reference_file_names(selected_metadata_texts);
        timings.prepare_metadata_texts_ms += elapsed_ms(metadata_texts_started);
        if !direct_metadata_file_names.is_empty() {
            let metadata_fetch_started = Instant::now();
            let direct_metadata_rows =
                fetch_config_rows(sql, database, table, &direct_metadata_file_names)?;
            let mut direct_form_file_names =
                form_metadata_file_names(&build_metadata_text_rows(&direct_metadata_rows));
            direct_form_file_names.extend(selected_form_file_names.iter().cloned());
            let elapsed = elapsed_ms(metadata_fetch_started);
            timings.prepare_metadata_fetch_ms += elapsed;
            timings.prepare_metadata_fetch_bcp_ms += elapsed;
            let resolved = direct_metadata_rows
                .iter()
                .map(|row| row.file_name.clone())
                .collect::<BTreeSet<_>>();
            let unresolved = direct_metadata_file_names
                .into_iter()
                .filter(|file_name| !resolved.contains(file_name))
                .collect::<BTreeSet<_>>();
            metadata_rows = merge_config_rows_by_file_name(metadata_rows, direct_metadata_rows);
            if !unresolved.is_empty() || !direct_form_file_names.is_empty() {
                let metadata_fetch_started = Instant::now();
                let broad_metadata_rows = fetch_metadata_rows(sql, database, table)?;
                let elapsed = elapsed_ms(metadata_fetch_started);
                timings.prepare_metadata_fetch_ms += elapsed;
                timings.prepare_metadata_fetch_bcp_ms += elapsed;
                let metadata_texts_started = Instant::now();
                let (owner_rows, _) =
                    selected_owner_metadata_rows_for_uuids(&broad_metadata_rows, &unresolved);
                if !owner_rows.is_empty() {
                    metadata_rows = merge_config_rows_by_file_name(metadata_rows, owner_rows);
                }
                let form_owner_rows = selected_form_owner_metadata_rows(
                    &broad_metadata_rows,
                    &direct_form_file_names,
                );
                if !form_owner_rows.is_empty() {
                    metadata_rows = merge_config_rows_by_file_name(metadata_rows, form_owner_rows);
                }
                timings.prepare_metadata_texts_ms += elapsed_ms(metadata_texts_started);
            }
        } else if !selected_form_file_names.is_empty() {
            let metadata_fetch_started = Instant::now();
            let broad_metadata_rows = fetch_metadata_rows(sql, database, table)?;
            let elapsed = elapsed_ms(metadata_fetch_started);
            timings.prepare_metadata_fetch_ms += elapsed;
            timings.prepare_metadata_fetch_bcp_ms += elapsed;
            let metadata_texts_started = Instant::now();
            let form_owner_rows =
                selected_form_owner_metadata_rows(&broad_metadata_rows, &selected_form_file_names);
            if !form_owner_rows.is_empty() {
                metadata_rows = merge_config_rows_by_file_name(metadata_rows, form_owner_rows);
            }
            timings.prepare_metadata_texts_ms += elapsed_ms(metadata_texts_started);
        }
    }
    if !selected_file_names.is_empty() && !broad_metadata_indexes {
        let fetch_selected_rows_started = Instant::now();
        let selected_body_rows = fetch_config_rows(sql, database, table, &file_names)?;
        let elapsed = elapsed_ms(fetch_selected_rows_started);
        timings.prepare_metadata_fetch_ms += elapsed;
        timings.prepare_metadata_fetch_bcp_ms += elapsed;

        let metadata_texts_started = Instant::now();
        let direct_body_metadata_file_names =
            selected_body_direct_reference_file_names(&selected_body_rows);
        timings.prepare_metadata_texts_ms += elapsed_ms(metadata_texts_started);
        if !direct_body_metadata_file_names.is_empty() {
            let metadata_fetch_started = Instant::now();
            let direct_metadata_rows =
                fetch_config_rows(sql, database, table, &direct_body_metadata_file_names)?;
            let elapsed = elapsed_ms(metadata_fetch_started);
            timings.prepare_metadata_fetch_ms += elapsed;
            timings.prepare_metadata_fetch_bcp_ms += elapsed;
            let resolved = direct_metadata_rows
                .iter()
                .map(|row| row.file_name.clone())
                .collect::<BTreeSet<_>>();
            let unresolved = direct_body_metadata_file_names
                .into_iter()
                .filter(|file_name| !resolved.contains(file_name))
                .collect::<BTreeSet<_>>();
            metadata_rows = merge_config_rows_by_file_name(metadata_rows, direct_metadata_rows);
            if !unresolved.is_empty() {
                let metadata_fetch_started = Instant::now();
                let broad_metadata_rows = fetch_metadata_rows(sql, database, table)?;
                let elapsed = elapsed_ms(metadata_fetch_started);
                timings.prepare_metadata_fetch_ms += elapsed;
                timings.prepare_metadata_fetch_bcp_ms += elapsed;
                let metadata_texts_started = Instant::now();
                let (owner_rows, _) =
                    selected_owner_metadata_rows_for_uuids(&broad_metadata_rows, &unresolved);
                if !owner_rows.is_empty() {
                    metadata_rows = merge_config_rows_by_file_name(metadata_rows, owner_rows);
                }
                timings.prepare_metadata_texts_ms += elapsed_ms(metadata_texts_started);
            }
        }
    }
    let mut supplemental_owner_rows = Vec::new();
    if !selected_file_names.is_empty() && !broad_metadata_indexes && !metadata_rows.is_empty() {
        let mut known_metadata_file_names = metadata_rows
            .iter()
            .map(|row| row.file_name.clone())
            .collect::<BTreeSet<_>>();
        let mut frontier_rows = metadata_rows.clone();
        loop {
            let metadata_texts_started = Instant::now();
            let frontier_texts = build_metadata_text_rows(&frontier_rows);
            timings.prepare_metadata_texts_ms += elapsed_ms(metadata_texts_started);
            let next_metadata_file_names =
                selected_metadata_direct_reference_file_names(&frontier_texts)
                    .into_iter()
                    .filter(|file_name| !known_metadata_file_names.contains(file_name))
                    .collect::<BTreeSet<_>>();
            if next_metadata_file_names.is_empty() {
                break;
            }

            let metadata_fetch_started = Instant::now();
            let fetched_rows = fetch_config_rows(sql, database, table, &next_metadata_file_names)?;
            let elapsed = elapsed_ms(metadata_fetch_started);
            timings.prepare_metadata_fetch_ms += elapsed;
            timings.prepare_metadata_fetch_bcp_ms += elapsed;
            if fetched_rows.is_empty() {
                break;
            }

            frontier_rows = fetched_rows
                .iter()
                .filter(|row| known_metadata_file_names.insert(row.file_name.clone()))
                .cloned()
                .collect::<Vec<_>>();
            if frontier_rows.is_empty() {
                break;
            }
            metadata_rows = merge_config_rows_by_file_name(metadata_rows, fetched_rows);
        }

        let metadata_texts_started = Instant::now();
        let supplemental_metadata_file_names = build_metadata_text_rows(&metadata_rows)
            .into_iter()
            .filter(|row| row.kind.as_deref() == Some("Subsystem"))
            .map(|row| row.file_name)
            .filter(|file_name| !metadata_file_names.contains(file_name))
            .collect::<BTreeSet<_>>();
        timings.prepare_metadata_texts_ms += elapsed_ms(metadata_texts_started);
        if !supplemental_metadata_file_names.is_empty() {
            let metadata_fetch_started = Instant::now();
            supplemental_owner_rows =
                fetch_metadata_owner_rows(sql, database, table, &supplemental_metadata_file_names)?;
            let elapsed = elapsed_ms(metadata_fetch_started);
            timings.prepare_metadata_fetch_ms += elapsed;
            timings.prepare_metadata_fetch_bcp_ms += elapsed;
            file_names.extend(supplemental_metadata_file_names);
            file_names.extend(
                supplemental_owner_rows
                    .iter()
                    .map(|row| row.file_name.clone()),
            );
        }
    }

    let mut write_index_rows = rows_for_source_indexes(&headers, &selected_metadata_rows);
    if !metadata_rows.is_empty() {
        write_index_rows = merge_config_rows_by_file_name(write_index_rows, metadata_rows.clone());
    }
    if !supplemental_owner_rows.is_empty() {
        write_index_rows =
            merge_config_rows_by_file_name(write_index_rows, supplemental_owner_rows.clone());
    }
    // Keep the header batches, writer and audit scoped to the requested table.
    // Only the lookup indexes can borrow descriptors from the other table.
    let include_config_save = current_descriptors.is_some();
    let complete_ownership =
        inventory_scope == RootMetadataInventoryScope::Full || include_config_save;
    if let Some(current) =
        current_descriptors.take_if(|_| inventory_plan.role() == MssqlConfigurationTableRole::Saved)
        && !headers.is_empty()
    {
        metadata_rows = saved_index_rows(std::mem::take(current), metadata_rows);
    }
    let metadata_texts_started = Instant::now();
    let index_metadata_texts = if !(extract_metadata_xml
        || extract_module_text
        || needs_standalone_refs
        || needs_source_layout_refs)
    {
        Cow::Borrowed(&[][..])
    } else if broad_metadata_indexes
        || (selected_configuration_index_needs.is_some() && !metadata_rows.is_empty())
    {
        metadata_for_index(
            &metadata_rows,
            &selected_metadata_rows,
            selected_metadata_texts,
            &mut descriptor_inputs,
        )
    } else {
        Cow::Borrowed(selected_metadata_texts.as_slice())
    };
    if let Some(current) = current_descriptors {
        *current = selected_metadata_rows;
    }
    validate_index_header_revisions(&index_metadata_texts)?;
    timings.prepare_metadata_texts_ms += elapsed_ms(metadata_texts_started);
    if extract_metadata_xml && inventory_scope == RootMetadataInventoryScope::Full {
        validate_interfaces_with_inputs(
            &index_metadata_texts,
            &mut descriptor_inputs,
            source_version.as_str(),
        )?;
    }
    // `--model-export`: what each row is, from the rows alone and before the
    // legacy indexes, so the ones only the legacy descriptor converters of
    // modelled kinds read are left out. The index needs the whole row set;
    // a run that fetched part of it stays legacy.
    let plan_started = Instant::now();
    let plan_cpu = process_cpu_ms();
    // Inventory-only reads must resolve the same ownership as the writers.
    let build_plan = extract_metadata_xml && broad_metadata_indexes;
    // Sync selects rows only after indexing the effective Current table.
    // A check or point read can also have that whole view. Selected headers
    // and a separate ConfigSave cannot rule out omitted rows.
    let source = if build_plan
        && inventory_scope == RootMetadataInventoryScope::Full
        && inventory_verified
        && selected_file_names.is_empty()
        && !selected_object_export
    {
        SourceOrigin::FullInfobase
    } else {
        SourceOrigin::Infobase
    };
    let mut model_plan = build_plan.then(|| {
        model_export::ModelPlan::from_rows(
            &metadata_rows,
            &index_metadata_texts,
            source_version,
            false,
            std::mem::take(&mut descriptor_inputs),
            matches!(source, SourceOrigin::FullInfobase).then_some(&file_names),
        )
    });
    timings.prepare_model_index_ms += elapsed_ms(plan_started);
    cpu_add(&mut timings, "prepare.model_plan", plan_cpu);
    let reference_indexes_started = Instant::now();
    let reference_indexes_cpu = process_cpu_ms();
    let metadata_texts_by_file_name = index_metadata_texts
        .iter()
        .map(|row| (row.file_name.as_str(), row))
        .collect::<BTreeMap<_, _>>();
    let inputs = model_plan
        .as_ref()
        .map_or(&descriptor_inputs, |plan| &plan.inputs);
    let mut eds_export = extract_metadata_xml
        .then(|| eds_export::build(&index_metadata_texts, source_version.as_str(), inputs))
        .flatten();
    let configuration_module_groups =
        configuration_module_groups(&file_names, &index_metadata_texts);
    let mut orphans = OrphanDescriptors::from_plan(
        model_plan.as_ref().filter(|_| complete_ownership),
        &index_metadata_texts,
        eds_export.as_ref(),
    );
    let mut sources = eds_export::SourceRows::new(&index_metadata_texts, eds_export.as_ref())
        .with_orphans(&orphans);

    let index_part_started = Instant::now();
    let index_part_cpu = process_cpu_ms();
    let mut source_reference_needs = selected_configuration_index_needs
        .or(selected_metadata_index_needs)
        .unwrap_or_else(SourceReferenceIndexNeeds::full);
    // The extension root resolves ChildObjects through the object reference
    // index even when the stream contains only UUID-named descriptors.
    if extract_metadata_xml && extension::active().is_some() {
        source_reference_needs.object_refs = true;
    }
    let build_selected_local_refs = extract_metadata_xml && !selected_file_names.is_empty();
    let command_refs = if extract_metadata_xml
        && (source_reference_needs.command_refs || build_selected_local_refs)
    {
        build_command_interface_reference_index_from_sources(&sources)
    } else {
        BTreeMap::new()
    };
    timings.prepare_command_refs_ms += elapsed_ms(index_part_started);
    cpu_add(&mut timings, "prepare.command_refs", index_part_cpu);
    let index_part_started = Instant::now();
    let index_part_cpu = process_cpu_ms();
    let metadata_refs = Arc::new(
        if extract_metadata_xml
            && (source_reference_needs.metadata_refs || build_selected_local_refs)
        {
            build_metadata_command_reference_index_from_sources(&sources)
        } else {
            BTreeMap::new()
        },
    );
    timings.prepare_metadata_refs_ms += elapsed_ms(index_part_started);
    cpu_add(&mut timings, "prepare.metadata_refs", index_part_cpu);
    let index_part_started = Instant::now();
    let index_part_cpu = process_cpu_ms();
    let mut metadata_type_indexes = if (extract_metadata_xml || needs_source_layout_refs)
        && (source_reference_needs.type_index || build_selected_local_refs)
    {
        build_source_type_indexes(&sources, |_| {})
    } else {
        MetadataTypeIndexes::default()
    };
    respell_any_ib_ref_by_compatibility(
        &mut metadata_type_indexes,
        &index_metadata_texts,
        source_version,
    );
    let MetadataTypeIndexes {
        references: type_index,
        reference_collisions: type_index_collisions,
        dcs: dcs_type_index,
        foreign: _,
    } = metadata_type_indexes;
    let moxel_generated_types =
        build_moxel_generated_type_index(&type_index, &type_index_collisions);
    timings.prepare_type_index_ms += elapsed_ms(index_part_started);
    cpu_add(&mut timings, "prepare.type_index", index_part_cpu);
    let index_part_started = Instant::now();
    let index_part_cpu = process_cpu_ms();
    let form_refs_complete = (extract_metadata_xml
        && (source_reference_needs.form_refs
            || source_reference_needs.object_refs
            || build_selected_local_refs))
        || needs_standalone_refs;
    let need_object_refs = (extract_metadata_xml || needs_source_layout_refs)
        && (source_reference_needs.object_refs || build_selected_local_refs);
    let need_template_refs = (extract_metadata_xml
        && (source_reference_needs.template_refs || build_selected_local_refs))
        || needs_standalone_refs;
    if form_refs_complete || need_template_refs || need_object_refs || extract_module_text {
        sources.prepare_owner_index(inputs);
    }
    let mut form_refs = if form_refs_complete {
        build_form_refs_for_rows(&sources)
    } else {
        BTreeMap::new()
    };
    timings.prepare_form_refs_ms += elapsed_ms(index_part_started);
    cpu_add(&mut timings, "prepare.form_refs", index_part_cpu);
    let index_part_started = Instant::now();
    let index_part_cpu = process_cpu_ms();
    let mut module_text_paths = if extract_module_text {
        module_body_paths_from_texts_with_forms(
            &write_index_rows,
            &sources,
            &configuration_module_groups,
            form_refs_complete.then_some(&form_refs),
        )
    } else {
        BTreeMap::new()
    };
    timings.prepare_module_paths_ms += elapsed_ms(index_part_started);
    cpu_add(&mut timings, "prepare.module_paths", index_part_cpu);
    let index_part_started = Instant::now();
    let index_part_cpu = process_cpu_ms();
    let mut template_refs = if need_template_refs {
        build_template_refs_for_rows(&metadata_rows, &sources)
    } else {
        BTreeMap::new()
    };
    timings.prepare_template_refs_ms += elapsed_ms(index_part_started);
    cpu_add(&mut timings, "prepare.template_refs", index_part_cpu);
    let index_part_started = Instant::now();
    let index_part_cpu = process_cpu_ms();
    let mut subsystem_refs = if (extract_metadata_xml
        && (source_reference_needs.subsystem_refs || build_selected_local_refs))
        || needs_standalone_refs
    {
        build_subsystem_refs_for_rows(&sources)
    } else {
        BTreeMap::new()
    };
    orphans.filter_references(
        &mut module_text_paths,
        &mut form_refs,
        &mut template_refs,
        &mut subsystem_refs,
    );
    timings.prepare_subsystem_refs_ms += elapsed_ms(index_part_started);
    cpu_add(&mut timings, "prepare.subsystem_refs", index_part_cpu);
    let index_part_started = Instant::now();
    let index_part_cpu = process_cpu_ms();
    // Reuse the object index's nested headers for field names and
    // standalone content without forcing the scan for narrower exports.
    let child_references = std::cell::OnceCell::new();
    let row_children =
        || child_references.get_or_init(|| child_references_by_row(&index_metadata_texts));
    let detail_started = PartClock::start();
    let MetadataObjectReferenceIndexes {
        references: object_refs,
        reused_references,
        resolutions: _object_ref_resolutions,
        ..
    } = if need_object_refs {
        let children = row_children();
        detail_ms(&mut timings, "object_refs.children", detail_started);
        build_metadata_object_reference_indexes_with_children(
            &sources,
            children,
            inputs,
            eds_export.as_ref(),
        )
    } else if needs_standalone_refs {
        MetadataObjectReferenceIndexes::from_legacy(
            &build_standalone_object_reference_index_from_texts(
                &index_metadata_texts,
                &standalone_required_refs,
                &form_refs,
                &template_refs,
                &subsystem_refs,
            ),
        )
    } else {
        MetadataObjectReferenceIndexes::default()
    };
    sources.finish_owner_index();
    if !selected_object_export
        && requested_descriptor.is_none()
        && let (Some(eds), Some(plan)) = (&eds_export, &mut model_plan)
    {
        eds.take_rendering_from(&mut plan.inputs);
    }
    // EDS retains only its selected rows. Other partial-export inputs can go.
    drop(descriptor_inputs);
    detail_ms(&mut timings, "object_refs.index", detail_started);
    let detail_started = PartClock::start();
    let configuration_root_object_refs = if extract_metadata_xml {
        build_configuration_root_object_reference_index_from_texts(
            &index_metadata_texts,
            &object_refs,
        )
    } else {
        BTreeMap::new()
    };
    let role_rights_object_refs =
        build_role_rights_object_reference_index(&object_refs, &form_refs);
    detail_ms(
        &mut timings,
        "object_refs.root_and_role_copies",
        detail_started,
    );
    timings.prepare_object_refs_ms += elapsed_ms(index_part_started);
    cpu_add(&mut timings, "prepare.object_refs", index_part_cpu);
    let metadata_order = if (extract_metadata_xml || needs_source_layout_refs)
        && source_reference_needs.metadata_order
    {
        build_metadata_order_index_from_texts(&index_metadata_texts)
    } else {
        BTreeMap::new()
    };
    let index_part_started = Instant::now();
    let index_part_cpu = process_cpu_ms();
    let field_part_started = Instant::now();
    let field_part_cpu = process_cpu_ms();
    let field_refs = if extract_metadata_xml && source_reference_needs.field_refs {
        build_metadata_field_reference_index_with_children(
            &index_metadata_texts,
            child_references.get().map(Vec::as_slice),
        )
    } else {
        BTreeMap::new()
    };
    timings.prepare_field_names_ms += elapsed_ms(field_part_started);
    cpu_add(
        &mut timings,
        "prepare.field_refs.field_names",
        field_part_cpu,
    );
    let field_part_started = Instant::now();
    let field_part_cpu = process_cpu_ms();
    // Source asset routing needs field names even for ConfigDumpInfo.
    // Field types and declarations are used only by body conversion, after
    // the inventory-only return.
    let build_field_conversion_indexes =
        !inventory_only && extract_metadata_xml && source_reference_needs.field_refs;
    let field_type_refs = Arc::new(if build_field_conversion_indexes {
        build_metadata_field_type_reference_index_from_texts(
            &index_metadata_texts,
            &type_index,
            &reused_references,
        )
    } else {
        BTreeMap::new()
    });
    timings.prepare_field_types_ms += elapsed_ms(field_part_started);
    cpu_add(
        &mut timings,
        "prepare.field_refs.field_types",
        field_part_cpu,
    );
    let field_part_started = Instant::now();
    let field_part_cpu = process_cpu_ms();
    // One index, two readers -- see the sibling construction site.
    let type_set_leaves = if extract_metadata_xml && !inventory_only {
        build_metadata_type_set_leaf_index_from_texts(&index_metadata_texts, &type_index)
    } else {
        MetadataTypeSetLeafIndex::new()
    };
    timings.prepare_type_set_leaves_ms += elapsed_ms(field_part_started);
    cpu_add(
        &mut timings,
        "prepare.field_refs.type_set_leaves",
        field_part_cpu,
    );
    let field_part_started = Instant::now();
    let field_part_cpu = process_cpu_ms();
    let information_register_field_refs = if build_field_conversion_indexes {
        build_information_register_field_reference_index_from_texts(
            &index_metadata_texts,
            &type_index,
            &type_set_leaves,
        )
    } else {
        BTreeMap::new()
    };
    timings.prepare_register_fields_ms += elapsed_ms(field_part_started);
    cpu_add(
        &mut timings,
        "prepare.field_refs.register_fields",
        field_part_cpu,
    );
    let field_part_started = Instant::now();
    let field_part_cpu = process_cpu_ms();
    let information_register_master_dimensions = Arc::new(if build_field_conversion_indexes {
        build_information_register_master_dimension_index_from_texts(
            &index_metadata_texts,
            &type_index,
            &object_refs,
            &form_refs,
            XML_2_21_PRESERVES_RAW_REGISTER_DATA_PATHS
                && source_version == InfobaseConfigSourceVersion::V2_21,
        )
    } else {
        InformationRegisterMasterDimensionIndex::new()
    });
    timings.prepare_master_dimensions_ms += elapsed_ms(field_part_started);
    cpu_add(
        &mut timings,
        "prepare.field_refs.master_dimensions",
        field_part_cpu,
    );
    let field_part_started = Instant::now();
    let field_part_cpu = process_cpu_ms();
    let field_extension = extension::active();
    let mut metadata_field_declarations = if build_field_conversion_indexes {
        build_metadata_field_declaration_index_from_texts(
            &index_metadata_texts,
            &object_refs,
            &type_index,
            field_extension.as_deref(),
        )
        .written_as(source_version)
        .withholding_register_dimensions(
            !form_compatibility_from_texts(&index_metadata_texts, source_version)
                .no_main_table_default_picture_marked,
        )
    } else {
        MetadataFieldDeclarationIndex::default()
    };
    if let Some(extension) = field_extension {
        extension.inherit_table_fields(&mut metadata_field_declarations, &object_refs)?;
    }
    timings.prepare_field_declarations_ms += elapsed_ms(field_part_started);
    cpu_add(
        &mut timings,
        "prepare.field_refs.field_declarations",
        field_part_cpu,
    );
    timings.prepare_field_refs_ms += elapsed_ms(index_part_started);
    cpu_add(&mut timings, "prepare.field_refs", index_part_cpu);
    let index_part_started = Instant::now();
    let index_part_cpu = process_cpu_ms();
    let detail_started = PartClock::start();
    let mut source_assets = source_asset_paths_with_indexes(
        &write_index_rows,
        &sources,
        &configuration_module_groups,
        &command_refs,
        &metadata_refs,
        &object_refs,
        &field_refs,
        &type_index,
        &form_refs,
        &template_refs,
        &subsystem_refs,
    );
    detail_ms(&mut timings, "source_assets.paths", detail_started);
    let detail_started = PartClock::start();
    // The index rows are headers here, so the parent-configuration list the
    // vendor `.cf` files are named from is fetched on its own.
    let parent_list_ids = source_assets::parent_configuration_list_ids(&source_assets)
        .into_iter()
        .collect::<BTreeSet<_>>();
    let mut inventory_parents_digest = native_rows_digest(&[]);
    if !parent_list_ids.is_empty() {
        let list_rows = fetch_config_rows(sql, database, table, &parent_list_ids)?;
        if inventory_reuse.is_some() {
            inventory_parents_digest = native_rows_digest(&list_rows);
        }
        let list_texts = list_rows
            .iter()
            .filter(|row| row.part_no == 0)
            .filter_map(|row| {
                let bytes = row.binary_bytes().ok()?;
                Some((
                    row.file_name.clone(),
                    source_assets::inflated_row_text(&bytes)?,
                ))
            })
            .collect::<BTreeMap<_, _>>();
        let index_file_names = write_index_rows
            .iter()
            .map(|row| row.file_name.as_str())
            .collect::<BTreeSet<_>>();
        source_assets::insert_parent_configuration_assets(
            &mut source_assets,
            &list_texts,
            &index_file_names,
            sources.texts,
        );
    }
    detail_ms(
        &mut timings,
        "source_assets.parent_configurations",
        detail_started,
    );
    let detail_started = PartClock::start();
    let source_asset_diagnostics = form_owner_diagnostics(&sources, None);
    detail_ms(
        &mut timings,
        "source_assets.form_owner_diagnostics",
        detail_started,
    );
    let detail_started = PartClock::start();
    let write_rows_by_file_name = write_index_rows
        .iter()
        .map(|row| (row.file_name.as_str(), row))
        .collect::<BTreeMap<_, _>>();
    // Only a broader fetch can supply different owners from the selected rows.
    let selected_sources = (!selected_file_names.is_empty()
        && matches!(index_metadata_texts, Cow::Owned(_)))
    .then(|| {
        let selected = eds_export::SourceRows::new(selected_metadata_texts, None);
        if let Some(plan) = model_plan.as_ref() {
            selected.prepare_owner_index(&plan.inputs);
        }
        selected
    });
    let mut source_asset_discovery_misses = source_asset_discovery_misses(
        selected_sources.as_ref().unwrap_or(&sources),
        &file_names.iter().map(String::as_str).collect(),
        &configuration_module_groups,
        &write_rows_by_file_name,
        &command_refs,
        &metadata_refs,
        &object_refs,
        &field_refs,
        &type_index,
        &subsystem_refs,
        &form_refs,
        &template_refs,
    );
    drop(selected_sources);
    detail_ms(
        &mut timings,
        "source_assets.discovery_misses",
        detail_started,
    );
    timings.prepare_source_assets_ms += elapsed_ms(index_part_started);
    cpu_add(&mut timings, "prepare.source_assets", index_part_cpu);
    let index_part_started = Instant::now();
    let index_part_cpu = process_cpu_ms();
    let help_refs = if extract_metadata_xml
        && (source_reference_needs.help_refs || build_selected_local_refs)
    {
        build_help_reference_index(&object_refs, &form_refs, &template_refs, &subsystem_refs)
    } else {
        BTreeMap::new()
    };
    timings.prepare_help_refs_ms += elapsed_ms(index_part_started);
    cpu_add(&mut timings, "prepare.help_refs", index_part_cpu);
    let index_part_started = Instant::now();
    let index_part_cpu = process_cpu_ms();
    let standalone_refs = if (needs_standalone_refs
        || (extract_metadata_xml && source_reference_needs.standalone_refs))
        && source_assets
            .values()
            .any(|asset| matches!(asset.kind, SourceAssetKind::StandaloneContent))
    {
        if extract_metadata_xml {
            build_standalone_content_references_with_children(
                &index_metadata_texts,
                &configuration_root_object_refs,
                &form_refs,
                &template_refs,
                &subsystem_refs,
                row_children(),
            )
        } else {
            build_standalone_content_references_for_uuids(
                &index_metadata_texts,
                &standalone_required_refs,
                &build_configuration_root_object_reference_index_from_texts(
                    &index_metadata_texts,
                    &object_refs,
                ),
                &form_refs,
                &template_refs,
                &subsystem_refs,
            )
        }
    } else {
        StandaloneContentReferences::default()
    };
    let standalone_refs = {
        let mut refs = standalone_refs;
        refs.storage_record_uuids = storage_record_uuids_from_file_names(
            headers.iter().map(|header| header.file_name.as_str()),
        );
        refs
    };
    timings.prepare_standalone_refs_ms += elapsed_ms(index_part_started);
    cpu_add(&mut timings, "prepare.standalone_refs", index_part_cpu);
    // A path claimed by two storage entries is a refusal about those entries,
    // not about the export: both are withheld and named, and everything that
    // claims its path alone is still produced.
    let mut source_assets = source_assets;
    let mut source_asset_diagnostics = source_asset_diagnostics;
    orphans.retain_live(&mut source_assets);
    orphans.retain_live(&mut source_asset_diagnostics);
    orphans.retain_live(&mut source_asset_discovery_misses);
    if !selected_file_names.is_empty()
        || inventory_plan.role() == MssqlConfigurationTableRole::Saved
    {
        // Broad indexes supply references, not extra selected candidates.
        source_assets.retain(|name, _| file_names.contains(name));
        source_asset_diagnostics.retain(|name, _| file_names.contains(name));
    }
    if let Some(plan) = model_plan.as_ref() {
        source_asset_diagnostics.retain(|name, _| {
            !name
                .strip_suffix(".0")
                .is_some_and(|descriptor| plan.is_unowned_common_form(descriptor))
        });
    }

    for (file_name, message) in
        colliding_source_asset_paths(&source_assets, &source_asset_diagnostics)
    {
        source_assets.remove(&file_name);
        source_asset_diagnostics.insert(file_name, message);
    }
    // See the identical comment in `dump_table_rows_with_options_mode`: forms,
    // templates, subsystems, and canonical module bodies resolve their output
    // path outside `source_assets`, so extend the same refusal to those
    // routes here too.
    let mut reference_collisions = colliding_reference_output_paths(
        &source_assets,
        &form_refs,
        &template_refs,
        &subsystem_refs,
        &module_text_paths,
    );
    for (file_name, message) in std::mem::take(&mut reference_collisions.source_assets) {
        if source_assets.remove(&file_name).is_some() {
            source_asset_diagnostics.insert(file_name, message);
        }
    }
    timings.prepare_reference_indexes_ms += elapsed_ms(reference_indexes_started);
    cpu_add(
        &mut timings,
        "prepare.reference_indexes",
        reference_indexes_cpu,
    );
    // Native export info/status need the same inventory and writer as a full
    // export, but never fetch or convert the body batches below.
    if inventory_only {
        let blob = read_native_inventory_versions(sql, database, table)?;
        let output = OutputWriter::from_env_to_sink(sink.clone().unwrap());
        let write_started = PartClock::start();
        write_config_dump_info(
            &output,
            output_dir,
            source_version,
            &blob.binary,
            VersionsBlobOrigin::MssqlConfigTable,
            ConfigDumpInfoPartialInventoryPolicy::Fail,
            ConfigDumpInfoInventory {
                cf_rows: None,
                emitted_rows: &[],
                orphans: &orphans,
                file_names: &file_names,
                metadata_texts: &index_metadata_texts,
                object_refs: &object_refs,
                eds_export: eds_export.as_ref(),
                form_refs: &form_refs,
                template_refs: &template_refs,
                subsystem_refs: &subsystem_refs,
                module_text_paths: &module_text_paths,
                source_assets: &source_assets,
                emitted_source_asset_paths: &BTreeMap::new(),
                configuration_module_groups: &configuration_module_groups,
            },
        )?
        .context("incomplete database inventory")?;
        output.finish()?;
        detail_ms(&mut timings, "inventory.render", write_started);
        if let Some(reuse) = inventory_reuse
            && let Some((headers, metadata)) = inventory_input_hashes
        {
            reuse.record(NativeInventoryInputs {
                format: source_version,
                headers,
                metadata,
                versions: native_versions_digest(&blob),
                parent_files: parent_list_ids,
                parents: inventory_parents_digest,
            });
        }
        timings.prepare_indexes_ms = elapsed_ms(prepare_started);
        return Ok(native_inventory_table_report(timings));
    }

    // Predefined values are resolved for body writers. ConfigDumpInfo only
    // needs their source paths, already collected above.
    let body_indexes_started = Instant::now();
    let body_indexes_cpu = process_cpu_ms();
    let index_part_started = Instant::now();
    let index_part_cpu = process_cpu_ms();
    let mut body_owners = if (extract_metadata_xml
        && (source_reference_needs.body_owners || build_selected_local_refs))
        || needs_source_layout_refs
    {
        build_body_owner_source_index_for_rows(&sources, &subsystem_refs)
    } else {
        BTreeMap::new()
    };
    orphans.retain_live(&mut body_owners);
    timings.prepare_body_owners_ms += elapsed_ms(index_part_started);
    cpu_add(&mut timings, "prepare.body_owners", index_part_cpu);
    let needs_predefined_item_refs =
        predefined_data_needs_item_references(&file_names, &body_owners);
    let (predefined_item_refs, all_predefined_rows) = if needs_predefined_item_refs {
        let predefined_body_file_names = predefined_data_body_file_names(&body_owners);
        let metadata_fetch_started = Instant::now();
        let rows = if predefined_body_file_names.is_empty() {
            Vec::new()
        } else {
            fetch_config_rows(sql, database, table, &predefined_body_file_names)?
        };
        let elapsed = elapsed_ms(metadata_fetch_started);
        timings.prepare_metadata_fetch_ms += elapsed;
        if !predefined_body_file_names.is_empty() {
            timings.prepare_metadata_fetch_bcp_ms += elapsed;
        }
        let refs =
            build_predefined_item_reference_index(&rows, &body_owners, &type_index, &object_refs)?;
        (refs, Some(rows))
    } else {
        (BTreeMap::new(), None)
    };
    let value_items_started = Instant::now();
    // When the index above covers every owner that stores predefined data,
    // it already holds every owner-qualified item the metadata values and
    // flowcharts could name, built the same way: the value owners' subset
    // below would only repeat its entries into `metadata_object_refs`
    // (owner-qualified keys do not depend on which other owners are read).
    let items_covered = all_predefined_rows.is_some();
    let metadata_value_owner_file_names =
        streamed_metadata_value_owner_file_names(&index_metadata_texts, selected_file_names);
    let mut owner_ids = if items_covered {
        BTreeSet::new()
    } else {
        selected_metadata_predefined_owner_ids(
            &index_metadata_texts,
            &metadata_value_owner_file_names,
            &type_index,
            &object_refs,
            &body_owners,
        )
    };
    let flowchart_file_names = if items_covered {
        BTreeSet::new()
    } else {
        business_process_flowchart_file_names(&index_metadata_texts)
    };
    if !flowchart_file_names.is_empty() {
        let flowchart_fetch_started = Instant::now();
        let flowchart_rows = fetch_config_rows(sql, database, table, &flowchart_file_names)?;
        timings.prepare_metadata_fetch_ms += elapsed_ms(flowchart_fetch_started);
        timings.prepare_metadata_fetch_bcp_ms += elapsed_ms(flowchart_fetch_started);
        owner_ids.extend(business_process_flowchart_predefined_owner_ids(
            &flowchart_rows,
            &flowchart_file_names,
            &type_index,
            &object_refs,
            &body_owners,
        ));
    }
    let required_body_owners = body_owners
        .iter()
        .filter(|(uuid, _)| owner_ids.contains(*uuid))
        .map(|(uuid, owner)| (uuid.clone(), owner.clone()))
        .collect::<BTreeMap<_, _>>();
    let body_file_names = predefined_data_body_file_names(&required_body_owners);
    let metadata_fetch_started = Instant::now();
    let rows = if body_file_names.is_empty() {
        Vec::new()
    } else {
        fetch_config_rows(sql, database, table, &body_file_names)?
    };
    let elapsed = elapsed_ms(metadata_fetch_started);
    timings.prepare_metadata_fetch_ms += elapsed;
    if !body_file_names.is_empty() {
        timings.prepare_metadata_fetch_bcp_ms += elapsed;
    }
    let metadata_value_predefined_item_refs = build_predefined_item_reference_index(
        &rows,
        &required_body_owners,
        &type_index,
        &object_refs,
    )?;
    timings.prepare_value_predefined_items_ms += elapsed_ms(value_items_started);
    let configuration_root_child_order =
        build_configuration_root_child_order_from_texts(&index_metadata_texts);
    // A form names a predefined item of *any* object, not only of the objects
    // whose own metadata XML needs predefined names, so the form index is
    // built over every owner that stores a predefined-data body rather than
    // over the subset `required_body_owners` narrows to.
    //
    // Evidence: ERP УХ 3.3.3.3 selects 27 owners for its metadata values, and
    // the five owners its forms name predefined items of --
    // `Catalog.ТерриториальныеУсловияПФР`, `Catalog.ВидыВычетовНДФЛ`,
    // `Catalog.СостоянияПроцессов`,
    // `ChartOfCharacteristicTypes.СтатьиРасходов` and
    // `ChartOfCharacteristicTypes.АналитикиСтатейБюджетов` -- are none of
    // them, so all 19 of those references were written as the identifier pair
    // the platform keeps only for a reference it cannot name.
    let form_predefined_file_names = predefined_data_body_file_names(&body_owners);
    let form_predefined_rows = if let Some(all_rows) = all_predefined_rows {
        all_rows
    } else if form_predefined_file_names
        .iter()
        .all(|name| body_file_names.contains(name))
    {
        Vec::new()
    } else {
        let form_predefined_fetch_started = Instant::now();
        let fetched = fetch_config_rows(sql, database, table, &form_predefined_file_names)?;
        let elapsed = elapsed_ms(form_predefined_fetch_started);
        timings.prepare_metadata_fetch_ms += elapsed;
        timings.prepare_metadata_fetch_bcp_ms += elapsed;
        fetched
    };
    let mut form_object_refs = object_refs.clone();
    form_object_refs.extend(build_form_predefined_item_reference_index(
        if form_predefined_rows.is_empty() {
            &rows
        } else {
            &form_predefined_rows
        },
        &body_owners,
        &type_index,
        &object_refs,
    ));
    let inherited_tables = if let Some(extension) = extension::active() {
        extension.inherit_form_metadata_children(&mut form_object_refs)?
    } else {
        BTreeSet::new()
    };
    let form_object_ref_index = FormObjectRefIndex::new(&form_object_refs)
        .with_inherited_tables(inherited_tables)
        .with_reused_references(reused_references);
    let mut metadata_object_refs = object_refs.clone();
    extend_metadata_owner_value_references(&mut metadata_object_refs, &predefined_item_refs)?;
    extend_metadata_owner_value_references(
        &mut metadata_object_refs,
        &metadata_value_predefined_item_refs,
    )?;
    // Incremental selection and ConfigDumpInfo need the same answer as
    // conversion. Retain the checked bytes so conversion cannot read a
    // different generation of a body we agreed to omit.
    let mut checked = BTreeMap::new();
    if matches!(source, SourceOrigin::FullInfobase)
        && source_version == InfobaseConfigSourceVersion::V2_22
        && headers.len() == file_names.len()
        && let Some(plan) = model_plan.as_ref()
    {
        let candidates = orphans.detached_form_candidates(
            plan,
            &index_metadata_texts,
            &file_names,
            |owner, name| {
                configuration_module_groups.contains(owner)
                    || config_dump_info::is_configuration_alias(owner, &object_refs)
                    || metadata_object_refs.contains_key(owner)
                    || form_refs.contains_key(owner)
                    || body_owners.contains_key(owner)
                    || source_assets.contains_key(name)
                    || module_text_paths.contains_key(name)
                    || eds_export
                        .as_ref()
                        .and_then(|eds| eds.reference_name(owner))
                        .is_some()
            },
        );
        if !candidates.is_empty() {
            let files = candidates.keys().map(|name| (*name).to_owned()).collect();
            for batch in build_dump_file_name_batches(&headers, &files) {
                let selected = batch.into_iter().collect();
                for row in fetch_binary_rows(sql, database, table, &selected, false)? {
                    if row.part_no == 0
                        && let Some(owner) = candidates.get(row.file_name.as_str())
                        && orphans.record_detached_form(owner, &row.binary)
                    {
                        checked.insert(row.file_name.clone(), row);
                    }
                }
            }
            orphans.retain_live(&mut source_asset_diagnostics);
            orphans.retain_live(&mut source_asset_discovery_misses);
        }
    }
    timings.prepare_reference_indexes_ms += elapsed_ms(body_indexes_started);
    cpu_add(&mut timings, "prepare.reference_indexes", body_indexes_cpu);

    // `--model-export`: the descriptors of the modelled kinds are decoded
    // from their rows; names come from an index of the whole row set, so a
    // run that fetched only part of it keeps the legacy converters.
    let mut field_rows = Vec::new();
    let mut model = if let Some(plan) = model_plan {
        let started = Instant::now();
        let model_cpu = process_cpu_ms();
        let predefined_names = plan.predefined_body_file_names();
        let predefined_rows = if predefined_names.is_empty() {
            Vec::new()
        } else {
            fetch_config_rows(sql, database, table, &predefined_names)?
        };
        // The legacy indexes fill in only while some kind's rows cannot
        // name themselves yet.
        let legacy = model_export::LegacyNames {
            include_config_save,
            orphans: &orphans,
            object_refs: &object_refs,
            type_index: &type_index,
            form_refs: &form_refs,
            template_refs: &template_refs,
        };
        let complete = plan.names_from_rows_alone(&index_metadata_texts);
        field_rows = field_reference_rows(&plan, &metadata_rows);
        let active_extension = extension::active();
        let model = model_export::ModelExport::build(
            plan,
            &metadata_rows,
            &index_metadata_texts,
            &predefined_rows,
            (!complete).then_some(&legacy),
            None,
            active_extension.as_deref(),
        )?;
        timings.prepare_model_index_ms += elapsed_ms(started);
        cpu_add(&mut timings, "prepare.model_index", model_cpu);
        model.log_summary(elapsed_ms(started));
        Some(model)
    } else {
        None
    };
    timings.prepare_indexes_ms = elapsed_ms(prepare_started);
    cpu_add(&mut timings, "prepare", prepare_cpu);
    if profile_indexes_only() {
        // The caller can still publish a profiling manifest. No source
        // files are being published, so keep any existing export intact.
        if replace_output {
            incremental::prepare_output_dir(output_dir)?;
        }
        return Ok(DumpedTable {
            skipped_warnings: Vec::new(),
            rows: Vec::new(),
            failed_rows: Vec::new(),
            configuration_id: None,
            binary_bytes: 0,
            inflated_rows: 0,
            module_text_rows: 0,
            metadata_xml_rows: 0,
            source_asset_rows: 0,
            source_assets: SourceAssetCompletenessReport::default(),
            metadata_root_inventory: RootMetadataInventoryReport::default(),
            inventory_omissions: BTreeSet::new(),
            written_source_paths: None,
            timings,
            incremental: None,
        });
    }

    if extract_metadata_xml && inventory_plan.is_strict_current_identity() {
        use ibcmd_restructure::service_cache::configuration_rows as service;

        let root = model
            .as_ref()
            .and_then(model_export::ModelExport::configuration_id);
        if inventory_scope == RootMetadataInventoryScope::Full {
            if root.is_none_or(|id| !file_names.contains(id)) {
                bail!(MISSING_CONFIGURATION);
            }
        } else if root.is_none()
            && let Some(row) = metadata_rows
                .iter()
                .find(|row| row.file_name == service::ROOT)
        {
            // An unreadable selected descriptor cannot identify itself. The
            // service row still tells whether the selection includes it.
            use ibcmd_restructure::configuration_service::{
                inflate_complete_row, parse_root_plain,
            };
            let owner = inflate_complete_row(&row.binary_bytes()?)
                .and_then(|plain| parse_root_plain(&plain))
                .context("cannot locate Configuration.xml")?;
            if file_names.contains(&owner.configuration_uuid) {
                bail!("{CONFIGURATION_NOT_WRITTEN} (unreadable configuration descriptor)");
            }
        }
    }

    // `--base`/`--sync` (#362): the rows of the entries the base lists with
    // their version and name are not converted. The batches below leave
    // out the versions row already checked against the effective headers.
    let mut skipped_warnings = Vec::new();
    let (mut selection, restore_only) = match incremental {
        Some(plan) => {
            let started = PartClock::start();
            let blob = early_versions_blob
                .as_deref()
                .context("incremental export requires a verified Config inventory")?;
            let no_emitted_paths = BTreeMap::new();
            let inventory = ConfigDumpInfoInventory {
                cf_rows: None,
                emitted_rows: &[],
                orphans: &orphans,
                file_names: &file_names,
                metadata_texts: &index_metadata_texts,
                object_refs: &object_refs,
                eds_export: eds_export.as_ref(),
                form_refs: &form_refs,
                template_refs: &template_refs,
                subsystem_refs: &subsystem_refs,
                module_text_paths: &module_text_paths,
                source_assets: &source_assets,
                emitted_source_asset_paths: &no_emitted_paths,
                configuration_module_groups: &configuration_module_groups,
            };
            // The names ConfigDumpInfo.xml will give the rows and their
            // parts; unreadable, every row is converted.
            let canonical = canonical_reference_names(&inventory).ok();
            let current = current_config_versions(
                blob,
                &orphans,
                &file_names,
                canonical.as_ref().unwrap_or(&BTreeMap::new()),
            )?;
            let names = canonical.and_then(|rows| {
                let version_ids = current
                    .listed
                    .keys()
                    .chain(current.tail.keys())
                    .chain(current.vendors.keys())
                    .map(String::as_str)
                    .collect();
                let mut parts = child_reference_names(&inventory, &rows, &version_ids)
                    .ok()
                    .flatten()?;
                parts.retain(|(owner, _), _| current.listed.contains_key(owner));
                let rows = if plan.is_native() {
                    config_dump_info::current_versioned_names(
                        &inventory,
                        plan.base_row_ids()
                            .filter(|id| current.listed.contains_key(*id)),
                        &rows,
                    )
                    .ok()?
                } else {
                    rows
                };
                Some(incremental::ConfigurationNames { rows, parts })
            });
            let mut selection =
                plan.select_for_export(&current.listed, names.as_ref(), source_version)?;
            plan.check_previous(output_dir, &mut selection)?;
            // Older exports could record the root version without writing its XML.
            let missing_root = model
                .as_ref()
                .and_then(model_export::ModelExport::configuration_id)
                .filter(|id| {
                    plan.sync
                        && selection.unchanged.contains(*id)
                        && !output_dir.join(CONFIGURATION_XML).is_file()
                });
            // Native sync compares only what the platform inventory lists.
            // Neither vendor bodies nor an uncounted tail need a refresh
            // when the only work is restoring the missing root.
            let unchanged_sync = plan.native_sync()
                && selection.full_reason.is_none()
                && selection.changed.is_empty();
            if unchanged_sync {
                if let Some(names) = &names {
                    skipped_warnings = inventory.skipped_sync_warnings(&current, &names.rows);
                }
            } else if plan.sync && !current.tail.is_empty() && selection.full_reason.is_none() {
                // A tail may contain an entire object with no previous
                // name, version or parts.
                selection.require_full("uncounted rows have no previous versions".to_owned());
            } else if let Some(names) = &names {
                plan.refresh_references(
                    &mut selection,
                    incremental::ReferenceInputs {
                        output_dir,
                        render: &|row| {
                            let bytes = write_rows_by_file_name
                                .get(row.file_name.as_str())
                                .context("missing stored descriptor")?
                                .binary_bytes()?;
                            let rendered = model
                                .as_ref()
                                .and_then(|model| model.export_row(row, &bytes))
                                .context("no comparable descriptor projection")??;
                            Ok(source_xml_file_bytes(rendered.xml, source_version))
                        },
                        names,
                        descriptors: &metadata_texts_by_file_name,
                        predefined: if form_predefined_rows.is_empty() {
                            &rows
                        } else {
                            &form_predefined_rows
                        },
                        assets: &source_assets,
                        headers: &headers,
                    },
                    |ids| fetch_binary_rows(sql, database, table, ids, false),
                )?;
            }
            // Supplier lists were already read for the index. An unchanged
            // list can still name a missing body when other rows changed.
            if plan.sync {
                for id in &parent_list_ids {
                    if (unchanged_sync || selection.unchanged.contains(id))
                        && let Some(SourceAssetKind::UnresolvedParentList(detail)) =
                            source_assets.get(id).map(|asset| &asset.kind)
                    {
                        skipped_warnings
                            .push(format!("{UNRESOLVED_PARENT_LIST}: {detail} [id={id}]"));
                    }
                }
            }
            if unchanged_sync && missing_root.is_none() {
                let mut report = native_inventory_table_report(timings);
                report.skipped_warnings = skipped_warnings;
                report.incremental = Some(plan.summary(0, Vec::new(), &selection));
                return Ok(report);
            }
            // A missing file is not a changed reference target. Comparing
            // it with the previous descriptor would force a full rewrite.
            if let Some(id) = missing_root {
                selection.include(id);
            }
            // Native refusal must precede even creating the output directory.
            if plan.is_native() {
                incremental::prepare_output_dir(output_dir)?;
            }
            detail_ms(&mut timings, "incremental_selection", started);
            (Some(selection), unchanged_sync)
        }
        None => (None, false),
    };
    // A skipped row is left out of the batches, which then read their rows
    // by name: a range of names would read the skipped rows between them.
    use ibcmd_restructure::service_cache::configuration_rows;
    let mut convert_file_names = match &selection {
        Some(selection) if restore_only => selection.changed.clone(),
        Some(selection) => file_names
            .iter()
            .filter(|name| {
                name.as_str() != configuration_rows::VERSIONS
                    && !selection.unchanged.contains(*name)
            })
            .cloned()
            .collect::<BTreeSet<_>>(),
        None => file_names.clone(),
    };
    // With no listed changes, only unlisted payloads need conversion.
    // Raw row output still needs the service records.
    if !inflate
        && selection.as_ref().is_some_and(|s| {
            s.full_reason.is_none() && s.changed.is_empty() && s.removed.is_empty()
        })
    {
        convert_file_names.remove(configuration_rows::ROOT);
        convert_file_names.remove(configuration_rows::VERSION);
    }
    let fail_on_model_fallback = model_writer_enabled && model_export::fail_on_fallback();
    if model_writer_enabled && let Some(model) = &mut model {
        if inventory_scope == RootMetadataInventoryScope::Scoped && extension::active().is_none() {
            model.validate_references_with(&convert_file_names, |error| {
                error.context(
                    "this selection cannot prove a target is absent. Run a full export of the configuration",
                )
            })?;
        } else {
            model.validate_reference_publication(&convert_file_names)?;
        }
        validate_selected_fields(model, &field_rows, &convert_file_names)?;
        if let Err(error) = model.prepare_configuration(
            &convert_file_names,
            &metadata_rows,
            &metadata_texts_by_file_name,
        ) {
            let error = error.context(CONFIGURATION_NOT_WRITTEN);
            if fail_on_model_fallback
                && let Err(refusal) =
                    model_export::check_fallbacks(model.invalid_values(&convert_file_names))
            {
                return Err(error.context(refusal));
            }
            return Err(error);
        }
    }
    let publication = incremental
        .zip(selection.as_ref())
        .map(|(plan, selection)| plan.prepare_publication(output_dir, selection))
        .transpose()?;
    let use_range_filter = selected_file_names.is_empty() && incremental.is_none();
    // This path indexes no foreign references: every type it sees belongs to
    // the configuration being written.
    let foreign_type_ids = BTreeSet::new();

    // The files go to writer threads of their own, so a worker converting a
    // row does not wait on the disk (`IBCMD_RS_OUTPUT_WRITERS`). With a sink
    // they go to the sink instead and nothing is written.
    let output = match sink {
        Some(sink) => OutputWriter::from_env_to_sink(sink),
        None => OutputWriter::from_env().with_existing_folder(output_dir),
    };
    let mut output = if let Some(plan) = incremental {
        output.stage(output_dir, plan.native_sync())?
    } else {
        output
    };
    let mode = configuration_compatibility_mode_from_texts(&index_metadata_texts, source_version);
    let asset_files = reference_asset_files(
        &convert_file_names,
        &source_assets,
        &body_owners,
        &configuration_module_groups,
    );
    if let (Some(eds), Some(model)) = (&mut eds_export, &model) {
        eds.bind_configuration(model.names());
    }
    let asset_names = model_export::asset_names(
        model.as_ref(),
        &file_names,
        &index_metadata_texts,
        eds_export.as_ref(),
        &asset_files,
    );
    let context = DumpRowContext {
        orphans: &orphans,
        asset_names: &asset_names,
        output: &output,
        fail_on_model_fallback,
        model_export: model.as_ref().filter(|_| model_writer_enabled),
        eds_export: eds_export.as_ref(),
        output_dir,
        table,
        source_version,
        chart_series_names,
        empty_dcs_picture: export_empty_dcs_picture_spelling(),
        write_binary_rows,
        inflate,
        extract_module_text,
        extract_metadata_xml,
        collect_all_source_asset_diagnostics,
        selected_metadata_validator: model.as_ref().filter(|_| selected_object_export),
        requested_descriptor: requested_descriptor.zip(model.as_ref()),
        refused_output_paths: &reference_collisions,
        module_text_paths: &module_text_paths,
        source_assets: &source_assets,
        metadata_texts_by_file_name: &metadata_texts_by_file_name,
        command_refs: &command_refs,
        metadata_refs: &metadata_refs,
        metadata_command_facts: &metadata_refs,
        type_index: &type_index,
        type_index_collisions: &type_index_collisions,
        foreign_type_ids: &foreign_type_ids,
        moxel_generated_types: &moxel_generated_types,
        dcs_type_index: &dcs_type_index,
        object_refs: &object_refs,
        metadata_object_refs: &metadata_object_refs,
        configuration_root_object_refs: &configuration_root_object_refs,
        predefined_item_refs: &predefined_item_refs,
        form_object_refs: &form_object_refs,
        form_object_ref_index: &form_object_ref_index,
        role_rights_object_refs: &role_rights_object_refs,
        metadata_order: &metadata_order,
        configuration_root_child_order: &configuration_root_child_order,
        field_refs: &field_refs,
        field_type_refs: &field_type_refs,
        information_register_field_refs: &information_register_field_refs,
        information_register_master_dimensions: &information_register_master_dimensions,
        metadata_field_declarations: &metadata_field_declarations,
        help_refs: &help_refs,
        standalone_refs: &standalone_refs,
        form_refs: &form_refs,
        subsystem_refs: &subsystem_refs,
        file_names: &file_names,
        body_owners: &body_owners,
        configuration_module_groups: &configuration_module_groups,
        forms_declare_dcs_schema_namespace: forms_declare_dcs_schema_namespace(mode.as_deref()),
        template_font_scale: template_font_scale(source, &index_metadata_texts, source_version),
        form_compatibility: form_compatibility_from_texts(&index_metadata_texts, source_version),
    };

    let mut manifests = Vec::with_capacity(file_names.len());
    let mut binary_bytes = 0;
    let mut inflated_rows = 0;
    let mut module_text_rows = 0;
    let mut metadata_xml_rows = 0;
    let mut source_asset_rows = 0;
    let mut source_asset_completeness = SourceAssetCompletenessReport::default();
    let mut metadata_extraction_diagnostics = BTreeMap::new();
    let mut model_fallbacks = BTreeMap::new();
    let mut versions_blob = early_versions_blob;
    let file_name_batches = build_dump_file_name_batches(&headers, &convert_file_names);
    // Each batch is read while the one before it is being converted: the
    // read waits on SQL Server, the conversion keeps the worker pool busy, and
    // the journal of requests stays on this thread.
    let mut read_batch = |chunk: &[String],
                          use_range_filter: bool,
                          timings: &mut MssqlDumpTimingReport|
     -> Result<Vec<BinaryConfigRow>> {
        crate::cancel::check()?;
        let selected = chunk.iter().cloned().collect::<BTreeSet<_>>();
        let fetch_started = Instant::now();
        let fetch_cpu = process_cpu_ms();
        let rows = fetch_binary_rows(sql, database, table, &selected, use_range_filter)
            .with_context(|| {
                let first = chunk.first().map(String::as_str).unwrap_or("<empty>");
                let last = chunk.last().map(String::as_str).unwrap_or("<empty>");
                format!("failed to fetch {table} rows batch {first}..{last}")
            })?;
        let elapsed = elapsed_ms(fetch_started);
        timings.fetch_rows_ms += elapsed;
        cpu_add(timings, "fetch_rows", fetch_cpu);
        timings.fetch_rows_bcp_ms += elapsed;
        timings.fetch_row_batches += 1;
        if let Some(selection) = &mut selection {
            selection.reads.conversion_rows += rows.len();
        }
        timings.fetch_row_batch_max_rows = timings.fetch_row_batch_max_rows.max(rows.len() as u64);
        let batch_binary_bytes = rows.iter().map(|row| row.binary.len() as u64).sum::<u64>();
        timings.fetch_row_batch_max_binary_bytes = timings
            .fetch_row_batch_max_binary_bytes
            .max(batch_binary_bytes);
        if generate_config_dump_info {
            for row in rows.iter().filter(|row| row.file_name == "versions") {
                if row.part_no != 0 {
                    bail!("Config versions row has unsupported PartNo {}", row.part_no);
                }
                if versions_blob.replace(row.binary.clone()).is_some() {
                    bail!("Config versions row was fetched more than once");
                }
            }
        }
        Ok(rows)
    };
    // Read just the reference-bearing assets before overwrite. Keep their
    // compressed bytes so a second database read cannot change the decision.
    for batch in build_dump_file_name_batches(&headers, &asset_files) {
        for row in read_batch(&batch, false, &mut timings)? {
            context
                .validate_asset_references(&row.file_name, &row.binary, false)
                .with_context(|| context.row_error_context(&row.file_name))?;
            let name = row.file_name.clone();
            if checked.insert(name.clone(), row).is_some() {
                bail!("duplicate source asset row {name}");
            }
        }
    }
    for name in &asset_files {
        if !checked.contains_key(name) {
            bail!("missing source asset row {name}");
        }
    }
    prepare_dump_output(
        output_dir,
        table,
        replace_output,
        write_binary_rows,
        // Staged writes create their own folders on publication.
        inflate && incremental.is_none(),
        extract_module_text,
    )?;
    let mut fetch_batch = |chunk: &[String], timings: &mut MssqlDumpTimingReport| {
        if !chunk.iter().any(|name| checked.contains_key(name)) {
            return read_batch(chunk, use_range_filter, timings);
        }
        let mut ready = Vec::new();
        let mut pending = Vec::new();
        for name in chunk {
            if let Some(row) = checked.remove(name) {
                ready.push(row);
            } else {
                pending.push(name.clone());
            }
        }
        if !pending.is_empty() {
            ready.extend(read_batch(&pending, use_range_filter, timings)?);
            ready.sort_by(|a, b| a.file_name.cmp(&b.file_name));
        }
        Ok(ready)
    };
    std::thread::scope(|scope| -> Result<()> {
        let mut next = match file_name_batches.first() {
            Some(chunk) => Some(fetch_batch(chunk, &mut timings)?),
            None => None,
        };
        let mut index = 0usize;
        while let Some(rows) = next.take() {
            index += 1;
            let context = &context;
            let converting = scope.spawn(move || {
                let process_started = Instant::now();
                let process_cpu = process_cpu_ms();
                // Plain parallel map: dispatching the largest rows first started
                // every big spreadsheet of a chunk at once and made each 3-4x
                // slower.
                let dumped_rows = parallel::install(|| {
                    rows.par_iter()
                        .map(|row| {
                            let result = dump_table_binary_row(context, row);
                            if generate_config_dump_info
                                || replace_output
                                || inventory_plan.role() == MssqlConfigurationTableRole::Saved
                            {
                                result.with_context(|| context.row_error_context(&row.file_name))
                            } else {
                                result
                            }
                        })
                        .collect::<Vec<_>>()
                });
                (dumped_rows, elapsed_ms(process_started), process_cpu)
            });
            let fetched = file_name_batches
                .get(index)
                .map(|chunk| fetch_batch(chunk, &mut timings));
            let (dumped_rows, process_wall_ms, process_cpu) = converting
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            timings.process_rows_wall_ms += process_wall_ms;
            cpu_add(&mut timings, "process_rows", process_cpu);
            for dumped in dumped_rows? {
                let mut dumped = dumped?;
                dumped
                    .manifest
                    .reconcile_empty_body(&mut source_asset_discovery_misses);
                // Both tables report skipped descriptors even when the combined
                // export has no checkpoint. Keep failure gates checkpoint-only.
                if generate_config_dump_info
                    || orphans.contains_row(&dumped.manifest.file_name)
                    || (include_config_save && orphans.unclaimed_row(&dumped.manifest.file_name))
                {
                    context.account_source_row(
                        &mut dumped,
                        SourceOrigin::FullInfobase,
                        &template_refs,
                        &source_asset_diagnostics,
                        &source_asset_discovery_misses,
                    );
                }
                binary_bytes += dumped.binary_bytes;
                inflated_rows += dumped.inflated_rows;
                module_text_rows += dumped.module_text_rows;
                metadata_xml_rows += dumped.metadata_xml_rows;
                source_asset_rows += dumped.source_asset_rows;
                source_asset_completeness.merge(&dumped.source_assets);
                if let Some(diagnostic) = dumped.metadata_xml_diagnostic {
                    // A row fetched again after indexing may have changed.
                    // Never checkpoint a checked descriptor the writer did not emit.
                    if context
                        .model_export
                        .is_some_and(|m| m.has_checked_references(&dumped.manifest.file_name))
                    {
                        bail!(
                            "{}: descriptor XML was not written ({})",
                            dumped.manifest.file_name,
                            diagnostic.code
                        );
                    }
                    metadata_extraction_diagnostics
                        .insert(dumped.manifest.file_name.clone(), diagnostic);
                }
                if let Some(reason) = dumped.model_fallback {
                    model_fallbacks.insert(dumped.manifest.file_name.clone(), reason);
                }
                timings.add_assign(&dumped.timings);
                manifests.push(dumped.manifest);
            }
            next = fetched.transpose()?;
        }
        Ok(())
    })?;
    model_export::check_fallbacks(model_fallbacks)?;
    // Check this writer's receipt before advancing ConfigDumpInfo or pruning
    // the tree. An unchanged root or an index-only dependency is not an output.
    if let Some(id) = context
        .model_export
        .and_then(model_export::ModelExport::configuration_id)
        && convert_file_names.contains(id)
        && !manifests.iter().any(|row| {
            row.file_name == id && row.metadata_xml_path.as_deref() == Some(CONFIGURATION_XML)
        })
    {
        let reason = metadata_extraction_diagnostics
            .get(id)
            .map(|diagnostic| diagnostic.code.as_str())
            .unwrap_or("descriptor row was not emitted");
        bail!("{CONFIGURATION_NOT_WRITTEN} ({id}): {reason}");
    }
    // Native object selection must also cover nested descriptors, which the
    // top-level root inventory intentionally does not count. Diagnostics for
    // module/body/service rows are not descriptor-conversion failures.
    if selected_object_export
        && let Some((_, diagnostic)) = metadata_extraction_diagnostics.iter().find(|(name, _)| {
            selected_metadata_texts.iter().any(|row| {
                row.file_name == **name
                    && ((row.header.is_some() && row.kind.is_some())
                        || is_configuration_metadata_row(row))
            })
        })
    {
        bail!(
            "selected metadata conversion is incomplete: {} ({})",
            diagnostic.family,
            diagnostic.code
        );
    }
    let mut metadata_discovery_misses = selected_metadata_audit.misses.clone();
    orphans.retain_live(&mut metadata_discovery_misses);
    let mut additional_help_assets = 0;
    if selected_object_export {
        // Streaming discovery has headers for bodies that will be fetched later.
        // Only an emitted help asset at the resolved path can clear its probe miss.
        validate_selected_output_paths(manifests.iter().flat_map(|row| {
            [
                row.source_asset_path.as_deref(),
                row.metadata_xml_path.as_deref(),
                row.module_text_path.as_deref(),
            ]
            .into_iter()
            .flatten()
        }))?;
        for row in &manifests {
            additional_help_assets +=
                usize::from(row.emitted_help && !source_assets.contains_key(&row.file_name));
            if matches!(
                source_asset_discovery_misses
                    .get(&row.file_name)
                    .map(String::as_str),
                Some(source_assets::FORM_HELP_DISCOVERY_MISS | source_assets::HELP_DISCOVERY_MISS)
            ) && row.emitted_help
            {
                source_asset_discovery_misses.remove(&row.file_name);
            }
            // The owner graph names the template family. Require the descriptor
            // writer to have published its exact path before clearing recognition.
            if metadata_discovery_misses.get(&row.file_name)
                == Some(&MetadataExtractionMissReason::Family)
                && let Some(template) = template_refs.get(&row.file_name)
                && row.metadata_xml_path.as_deref().map(Path::new) == Some(&template.relative_path)
            {
                metadata_discovery_misses.remove(&row.file_name);
            }
        }
    }
    for (source_row_id, reason) in &source_asset_discovery_misses {
        source_asset_completeness.record_affected_reason(source_asset_audit_entry(
            table,
            source_row_id,
            source_assets.get(source_row_id),
            format!("source_asset.discovery.{reason}"),
            "source_asset_candidate_missing",
        ));
    }
    for (source_row_id, reason) in &metadata_discovery_misses {
        source_asset_completeness.record_affected_reason(source_asset_audit_entry(
            table,
            source_row_id,
            source_assets.get(source_row_id),
            format!(
                "source_asset.discovery.metadata_decode_miss.{}",
                reason.as_str()
            ),
            "source_asset_candidate_missing",
        ));
    }
    for source_row_id in source_asset_diagnostics.keys() {
        source_asset_completeness.record_affected_reason(source_asset_audit_entry(
            table,
            source_row_id,
            source_assets.get(source_row_id),
            "source_asset.form_owner_resolution.uncertain".to_string(),
            "source_asset_identity_uncertain",
        ));
    }
    source_asset_completeness.finish_inventory(
        source_asset_scope,
        source_asset_discovery_misses.is_empty()
            && metadata_discovery_misses.is_empty()
            && source_asset_diagnostics.is_empty(),
        source_assets.len()
            + additional_help_assets
            + source_asset_discovery_misses.len()
            + metadata_discovery_misses.len(),
    );

    let metadata_root_inventory = if extract_metadata_xml {
        let indexed_roots =
            configuration_root_metadata_file_names_from_texts(&index_metadata_texts);
        let (candidates, candidate_set_complete) = selected_root_metadata_candidates(
            &selected_metadata_audit,
            &metadata_file_names,
            inventory_scope,
            indexed_roots.as_ref(),
        );
        audit_root_metadata_inventory(
            &candidates,
            &selected_metadata_audit,
            &manifests,
            &metadata_extraction_diagnostics,
            inventory_scope,
            candidate_set_complete,
        )
    } else {
        RootMetadataInventoryReport::default()
    };
    let mut failed_rows = Vec::new();
    if generate_config_dump_info {
        // The root audit also sees unchanged descriptors in an incremental
        // run. Only converted rows can have failed to write this time.
        let notes = export_entry_notes(&metadata_root_inventory, &source_asset_completeness);
        for row in &manifests {
            let note = notes
                .get(&row.file_name)
                .and_then(|entries| export_entry_note(Some(entries), &row.source_outputs()));
            if let Some(message) = row.source_failure(note.as_deref()) {
                failed_rows.push(FailedDumpRow {
                    file_name: row.file_name.clone(),
                    message,
                });
            }
        }
    }
    if !failed_rows.is_empty() && !collect_all_source_asset_diagnostics {
        let messages = failed_rows
            .iter()
            .map(|row| row.message.as_str())
            .collect::<Vec<_>>();
        bail!("{}", messages.join("\n"));
    }
    drop(context);
    output.drain()?;
    // Keep the candidate diagnostics, but never checkpoint or publish a
    // partial tree while the caller is still assembling the manifest.
    if generate_config_dump_info && failed_rows.is_empty() {
        let started = Instant::now();
        let mut emitted_source_asset_paths = BTreeMap::<String, PathBuf>::new();
        for manifest in &manifests {
            let Some(path) = manifest.source_asset_path.as_ref().map(PathBuf::from) else {
                continue;
            };
            if let Some(previous) =
                emitted_source_asset_paths.insert(manifest.file_name.clone(), path.clone())
                && previous != path
            {
                bail!(
                    "Config source asset {} was emitted to both {} and {}",
                    manifest.file_name,
                    previous.display(),
                    path.display()
                );
            }
        }
        // A row left out names itself by its role in the base, which its
        // conversion would have written (`RowSelection::role_hints`).
        if let Some(selection) = &selection {
            for (id, role) in &selection.role_hints {
                emitted_source_asset_paths
                    .entry(id.clone())
                    .or_insert_with(|| PathBuf::from(format!("{role}.xml")));
            }
        }
        let written = write_config_dump_info(
            &output,
            output_dir,
            source_version,
            versions_blob
                .as_deref()
                .ok_or_else(|| anyhow!("full Config export has no versions row"))?,
            VersionsBlobOrigin::MssqlConfigTable,
            ConfigDumpInfoPartialInventoryPolicy::Fail,
            ConfigDumpInfoInventory {
                cf_rows: None,
                emitted_rows: &manifests,
                orphans: &orphans,
                file_names: &file_names,
                metadata_texts: &index_metadata_texts,
                object_refs: &object_refs,
                eds_export: eds_export.as_ref(),
                form_refs: &form_refs,
                template_refs: &template_refs,
                subsystem_refs: &subsystem_refs,
                module_text_paths: &module_text_paths,
                source_assets: &source_assets,
                emitted_source_asset_paths: &emitted_source_asset_paths,
                configuration_module_groups: &configuration_module_groups,
            },
        )?;
        skipped_warnings.extend(written.context("incomplete database inventory")?.warnings);
        timings.source_asset_config_dump_info_cpu_ms += elapsed_ms(started);
    }

    let removed_files = publication
        .filter(|_| failed_rows.is_empty())
        .map(|publication| output.publish(publication))
        .transpose()?
        .unwrap_or_default();
    let written = output.finish()?;
    timings.add_output_write(&written);
    let incremental = incremental
        .zip(selection.as_ref())
        .map(|(plan, selection)| plan.summary(written.files as usize, removed_files, selection));
    Ok(DumpedTable {
        skipped_warnings,
        rows: manifests,
        failed_rows,
        configuration_id: None,
        binary_bytes,
        inflated_rows,
        module_text_rows,
        metadata_xml_rows,
        source_asset_rows,
        source_assets: source_asset_completeness,
        metadata_root_inventory,
        inventory_omissions: BTreeSet::new(),
        written_source_paths: None,
        timings,
        incremental,
    })
}

/// A compiled form body to export in place of the stored one, if the
/// round-trip override directory holds one for this row.
fn form_body_override(file_name: &str) -> Option<String> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    let dir = DIR
        .get_or_init(|| std::env::var_os("IBCMD_RS_FORM_BODY_OVERRIDE_DIR").map(PathBuf::from))
        .as_ref()?;
    fs::read_to_string(dir.join(format!("{file_name}.txt"))).ok()
}

/// CPU time the whole process has used so far (all threads), in ms.
#[cfg(windows)]
fn process_cpu_ms() -> u64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: the pseudo handle of the current process and four writable
    // FILETIMEs are all GetProcessTimes asks for.
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    };
    if ok == 0 {
        return 0;
    }
    let ticks =
        |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    // 100-nanosecond ticks.
    (ticks(kernel) + ticks(user)) / 10_000
}

#[cfg(not(windows))]
fn process_cpu_ms() -> u64 {
    0
}

/// A phase's start: wall clock and the process CPU used so far.
#[derive(Clone, Copy)]
struct PartClock {
    wall: Instant,
    cpu: u64,
}

impl PartClock {
    fn start() -> Self {
        Self {
            wall: Instant::now(),
            cpu: process_cpu_ms(),
        }
    }
}

/// Adds the process CPU used since `cpu_started` to the named phase.
fn cpu_add(timings: &mut MssqlDumpTimingReport, name: &str, cpu_started: u64) {
    *timings.cpu_ms.entry(name.to_string()).or_default() +=
        process_cpu_ms().saturating_sub(cpu_started);
}

/// Adds the wall time and the CPU since `started` to the named part of the
/// index phase.
fn detail_ms(timings: &mut MssqlDumpTimingReport, name: &str, started: PartClock) {
    *timings
        .prepare_detail_ms
        .entry(name.to_string())
        .or_default() += elapsed_ms(started.wall);
    cpu_add(timings, &format!("prepare.{name}"), started.cpu);
}

/// `IBCMD_RS_PROFILE_INDEXES_ONLY=1`: stop a streamed export after its index
/// phase (lab profiling of that phase; no rows are written).
fn profile_indexes_only() -> bool {
    std::env::var("IBCMD_RS_PROFILE_INDEXES_ONLY").is_ok_and(|value| value.trim() == "1")
}

fn micros(started: Instant) -> u64 {
    started.elapsed().as_micros().min(u128::from(u64::MAX)) as u64
}

fn build_dump_file_name_batches(
    headers: &[ConfigRowHeader],
    file_names: &BTreeSet<String>,
) -> Vec<Vec<String>> {
    if file_names.is_empty() {
        return Vec::new();
    }
    let mut file_sizes = BTreeMap::<&str, u64>::new();
    for header in headers {
        file_sizes
            .entry(header.file_name.as_str())
            .and_modify(|size| *size = (*size).max(header.data_size.max(0) as u64))
            .or_insert(header.data_size.max(0) as u64);
    }

    let mut batches = Vec::new();
    let mut current = Vec::new();
    let mut current_bytes = 0u64;
    for file_name in file_names {
        let file_bytes = file_sizes
            .get(file_name.as_str())
            .copied()
            .unwrap_or_default();
        let would_exceed_bytes = current_bytes > 0
            && current_bytes.saturating_add(file_bytes) > SQLCMD_DUMP_BATCH_MAX_DATA_BYTES;
        let would_exceed_count = current.len() >= SQLCMD_DUMP_FILE_BATCH_SIZE;
        if !current.is_empty() && (would_exceed_bytes || would_exceed_count) {
            batches.push(std::mem::take(&mut current));
            current_bytes = 0;
        }
        current.push(file_name.clone());
        current_bytes = current_bytes.saturating_add(file_bytes);
    }
    if !current.is_empty() {
        batches.push(current);
    }
    batches
}

fn validate_selected_output_paths<'a>(paths: impl IntoIterator<Item = &'a str>) -> Result<()> {
    let mut written = BTreeSet::new();
    for path in paths {
        let normalized = path.replace('\\', "/");
        anyhow::ensure!(
            written.insert(normalized),
            "selected export emitted a duplicate path: {path}"
        );
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn selected_output_rejects_two_help_rows_for_one_owner() {
    let help = "Documents/Test/Forms/Test/Ext/Help.xml";
    assert!(validate_selected_output_paths([help, "Documents/Test/Ext/Help.xml"]).is_ok());
    let alias = help.replace('/', "\\");
    assert!(validate_selected_output_paths([help, &alias]).is_err());
}

fn rows_for_source_indexes(
    headers: &[ConfigRowHeader],
    metadata_rows: &[ConfigRow],
) -> Vec<ConfigRow> {
    let metadata_file_names = metadata_rows
        .iter()
        .map(|row| row.file_name.as_str())
        .collect::<BTreeSet<_>>();
    let mut rows = metadata_rows.to_vec();
    let mut seen = BTreeSet::<&str>::new();
    for header in headers {
        if metadata_file_names.contains(header.file_name.as_str())
            || !seen.insert(header.file_name.as_str())
        {
            continue;
        }
        rows.push(ConfigRow {
            file_name: header.file_name.clone(),
            part_no: header.part_no,
            data_size: header.data_size,
            binary_hex: String::new(),
            #[cfg(not(test))]
            binary: None,
        });
    }
    rows
}

#[derive(Default)]
struct MetadataTextRowsAudit {
    rows: Vec<MetadataTextRow>,
    misses: BTreeMap<String, MetadataExtractionMissReason>,
}

fn build_metadata_text_rows_audited(rows: &[ConfigRow]) -> MetadataTextRowsAudit {
    audit_for_model(rows, false).0
}

fn audit_for_model(
    rows: &[ConfigRow],
    prepare_xml: bool,
) -> (MetadataTextRowsAudit, model_export::DescriptorInputs) {
    audit_model_rows(rows, prepare_xml, None, None)
}

#[expect(
    clippy::nonminimal_bool,
    reason = "moved verbatim in #559; cleanup later"
)]
fn audit_model_rows(
    rows: &[ConfigRow],
    prepare_xml: bool,
    reused: Option<&HashMap<&str, (&ConfigRow, &MetadataTextRow)>>,
    overlay: Option<&form_overlay::Batch<'_>>,
) -> (MetadataTextRowsAudit, model_export::DescriptorInputs) {
    let mut audit = MetadataTextRowsAudit::default();
    let mut descriptor_inputs = model_export::DescriptorInputs::default();
    // `map` over this indexed iterator collects in source order, so only the
    // expensive independent inflate/parse work is parallel; collision and
    // diagnostic ordering below remains byte-for-byte deterministic.
    let row_audits = parallel::install_memory_bound_or_inline(|| {
        rows.par_iter()
            .map(|row| {
                if row.file_name.contains('.') {
                    return None;
                }
                let Ok(bytes) = row.binary_bytes() else {
                    let miss = MetadataExtractionMiss {
                        file_name: row.file_name.clone(),
                        reason: MetadataExtractionMissReason::Inflate,
                    };
                    return Some((MetadataTextRowAudit::Miss(miss), None));
                };
                if let Some(&(previous, text)) =
                    reused.and_then(|map| map.get(row.file_name.as_str()))
                    && previous == row
                {
                    return Some((MetadataTextRowAudit::Extracted(text.clone()), None));
                }
                if let Some(plain) = overlay.and_then(|batch| batch.plain(&row.file_name, &bytes)) {
                    return Some(metadata::audit_plain(
                        &row.file_name,
                        bytes,
                        prepare_xml,
                        true,
                        plain.to_vec(),
                    ));
                }
                Some(metadata::audit_with_original(
                    &row.file_name,
                    bytes,
                    prepare_xml,
                    reused.is_none(),
                ))
            })
            .collect::<Vec<_>>()
    });
    for (row_audit, input) in row_audits.into_iter().flatten() {
        match row_audit {
            MetadataTextRowAudit::Extracted(mut metadata) => {
                if let Some(input) = input {
                    descriptor_inputs.insert(metadata.file_name.clone(), *input);
                }
                normalize_direct_form_metadata(&mut metadata);
                audit.rows.push(metadata);
            }
            MetadataTextRowAudit::ExtractedWithWarning(mut metadata, miss) => {
                if let Some(input) = input {
                    descriptor_inputs.insert(metadata.file_name.clone(), *input);
                }
                let recognized_configuration = is_configuration_metadata_row(&metadata);
                let recognized_direct_form = normalize_direct_form_metadata(&mut metadata);
                if !recognized_configuration
                    && !(recognized_direct_form
                        && miss.reason == MetadataExtractionMissReason::Family)
                {
                    audit.misses.entry(miss.file_name).or_insert(miss.reason);
                }
                audit.rows.push(metadata);
            }
            MetadataTextRowAudit::Miss(miss) => {
                audit.misses.entry(miss.file_name).or_insert(miss.reason);
            }
        }
    }
    correct_metadata_kinds_from_root(&mut audit);
    (audit, descriptor_inputs)
}

/// The kind of every top-level object as the configuration root lists it:
/// each family `{<class>,<count>,<uuids>…}` names the kind of its members.
/// A row's own kind is guessed from its record's version code, which older
/// editions share across kinds (an exchange plan stored as `{35,…}` read as
/// a chart of calculation types in БСП 3.1 and ДО; an unreadable common form
/// as a common picture) -- the root is the configuration's own statement.
fn correct_metadata_kinds_from_root(audit: &mut MetadataTextRowsAudit) {
    let Some(layout) = audit
        .rows
        .iter()
        .find_map(|row| parse_configuration_root_layout(&row.text, &row.file_name))
    else {
        return;
    };
    // Use only the declared families of validated sections. A nested list
    // in a property is not a declaration of top-level objects.
    let mut kinds = HashMap::new();
    for family in layout.child_families {
        if let Some(kind) = family.kind {
            for uuid in family.children {
                kinds.entry(uuid).or_insert(kind);
            }
        }
    }
    for row in &mut audit.rows {
        let Some(kind) = kinds.get(&row.file_name) else {
            continue;
        };
        if row.kind.as_deref() == Some(kind) {
            continue;
        }
        let Some(folder) = root_family_folder(kind) else {
            continue;
        };
        row.kind = Some((*kind).to_string());
        row.folder = Some(folder);
        if audit.misses.get(&row.file_name) == Some(&MetadataExtractionMissReason::Family) {
            audit.misses.remove(&row.file_name);
        }
    }
}

/// The folder of a root family's kind (the plural the platform lays out).
#[doc(hidden)]
pub fn root_family_folder(kind: &str) -> Option<&'static str> {
    ibcmd_metadata_model::metadata_model::index::collection_of_kind(kind)
}

fn normalize_direct_form_metadata(metadata: &mut MetadataTextRow) -> bool {
    if !is_direct_code14_form_metadata_text(&metadata.text, &metadata.file_name) {
        return false;
    }
    metadata.kind = Some("Form".to_string());
    metadata.folder = None;
    true
}

fn is_configuration_metadata_row(metadata: &MetadataTextRow) -> bool {
    parse_configuration_reference_text_for_row(&metadata.text, &metadata.file_name).is_some()
}

/// A broader fetch can change the root, order, or contents even when the
/// number of rows is unchanged. Only reuse the audit of the exact input.
fn metadata_for_index<'a>(
    rows: &[ConfigRow],
    selected: &[ConfigRow],
    audited: &'a [MetadataTextRow],
    inputs: &mut model_export::DescriptorInputs,
) -> Cow<'a, [MetadataTextRow]> {
    if rows == selected {
        return Cow::Borrowed(audited);
    }
    if inputs.is_empty() {
        return Cow::Owned(build_metadata_text_rows(rows));
    }
    let selected_by_name = selected
        .iter()
        .map(|row| (row.file_name.as_str(), row))
        .collect::<HashMap<_, _>>();
    let mut reused = HashMap::new();
    if selected_by_name.len() == selected.len() {
        for row in audited {
            if let Some(&source) = selected_by_name.get(row.file_name.as_str()) {
                reused.insert(row.file_name.as_str(), (source, row));
            }
        }
    }
    let (index, dependencies) = audit_model_rows(rows, true, Some(&reused), None);
    inputs.extend(dependencies);
    Cow::Owned(index.rows)
}

fn build_metadata_text_rows(rows: &[ConfigRow]) -> Vec<MetadataTextRow> {
    build_metadata_text_rows_audited(rows).rows
}

fn selected_root_metadata_candidates(
    metadata: &MetadataTextRowsAudit,
    selected_file_names: &BTreeSet<String>,
    scope: RootMetadataInventoryScope,
    indexed_root_file_names: Option<&BTreeSet<String>>,
) -> (BTreeSet<String>, bool) {
    let decoded_roots = metadata
        .rows
        .iter()
        .filter(|row| row.folder.is_some() || is_configuration_metadata_row(row))
        .map(|row| row.file_name.clone())
        .collect::<BTreeSet<_>>();
    if scope == RootMetadataInventoryScope::Full {
        return indexed_root_file_names
            .cloned()
            .map(|candidates| (candidates, true))
            .unwrap_or((decoded_roots, false));
    }

    if let Some(indexed) = indexed_root_file_names {
        let candidates = selected_file_names
            .intersection(indexed)
            .filter(|file_name| is_uuid_text(file_name))
            .cloned()
            .collect::<BTreeSet<_>>();
        return (candidates, true);
    }

    let candidates = decoded_roots
        .into_iter()
        .filter(|file_name| selected_file_names.contains(file_name))
        .collect::<BTreeSet<_>>();
    let has_ambiguous_miss = metadata.misses.keys().any(|file_name| {
        selected_file_names.contains(file_name)
            && is_uuid_text(file_name)
            && !candidates.contains(file_name)
    });
    (candidates, !has_ambiguous_miss)
}

fn form_metadata_file_names(rows: &[MetadataTextRow]) -> BTreeSet<String> {
    rows.iter()
        .filter(|row| {
            is_form_metadata_text(&row.text, &row.file_name)
                || is_direct_code14_form_metadata_text(&row.text, &row.file_name)
        })
        .map(|row| row.file_name.clone())
        .collect()
}

fn selected_form_owner_metadata_rows(
    rows: &[ConfigRow],
    form_file_names: &BTreeSet<String>,
) -> Vec<ConfigRow> {
    if form_file_names.is_empty() {
        return Vec::new();
    }
    let owner_file_names = build_metadata_text_rows(rows)
        .into_iter()
        .filter(|row| {
            row.kind.as_deref().is_some_and(metadata_kind_can_own_forms)
                && owned_form_uuid_values_matching(&row.text, form_file_names)
                    .is_some_and(|references| !references.is_empty())
        })
        .map(|row| row.file_name)
        .collect::<BTreeSet<_>>();
    rows.iter()
        .filter(|row| owner_file_names.contains(&row.file_name))
        .cloned()
        .collect()
}

fn selected_metadata_predefined_owner_ids(
    rows: &[MetadataTextRow],
    selected_file_names: &BTreeSet<String>,
    type_index: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
    body_owners: &BTreeMap<String, BodyOwnerSourceReference>,
) -> BTreeSet<String> {
    let mut owners = BTreeSet::new();
    for row in rows {
        if !matches!(
            row.kind.as_deref(),
            Some("InformationRegister" | "Catalog" | "Document")
        ) || !selected_file_names.contains(&row.file_name)
        {
            continue;
        }
        collect_predefined_owner_ids_in_value(
            &row.text,
            type_index,
            object_refs,
            body_owners,
            &mut owners,
        );
    }
    owners
}

fn collect_predefined_owner_ids_in_value(
    text: &str,
    type_index: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
    body_owners: &BTreeMap<String, BodyOwnerSourceReference>,
    owners: &mut BTreeSet<String>,
) {
    let mut pending = vec![text];
    while let Some(value) = pending.pop() {
        if let Some((owner_uuid, value_uuid)) =
            parse_information_register_design_time_ref_ids(value)
            && !information_register_uuid_is_zero(&owner_uuid)
            && !information_register_uuid_is_zero(&value_uuid)
            && let Some(owner_reference) = information_register_design_time_owner_reference(
                &owner_uuid,
                type_index,
                object_refs,
            )
            && !object_refs.get(&value_uuid).is_some_and(|reference| {
                information_register_reference_belongs_to_owner(&owner_reference, reference)
            })
        {
            let mut matches = body_owners
                .keys()
                .filter(|candidate| object_refs.get(*candidate) == Some(&owner_reference));
            if let (Some(owner_metadata_uuid), None) = (matches.next().cloned(), matches.next()) {
                owners.insert(owner_metadata_uuid);
            }
        }
        let Some(fields) = split_1c_braced_fields(value, 0) else {
            continue;
        };
        pending.extend(
            fields
                .into_iter()
                .filter(|field| field.trim_start().starts_with('{')),
        );
    }
}

/// Business-process flowcharts are the one source asset carrying design-time
/// references to predefined items (addressing-attribute values); their owners
/// must join the predefined-item reference index the same way metadata-text
/// owners do.
fn business_process_flowchart_file_names(metadata_texts: &[MetadataTextRow]) -> BTreeSet<String> {
    metadata_texts
        .iter()
        .filter(|row| row.kind.as_deref() == Some("BusinessProcess"))
        .map(|row| format!("{}.7", row.file_name))
        .collect()
}

fn business_process_flowchart_predefined_owner_ids(
    flowchart_rows: &[ConfigRow],
    flowchart_file_names: &BTreeSet<String>,
    type_index: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
    body_owners: &BTreeMap<String, BodyOwnerSourceReference>,
) -> BTreeSet<String> {
    let mut owners = BTreeSet::new();
    for row in flowchart_rows {
        if !flowchart_file_names.contains(&row.file_name) {
            continue;
        }
        let Ok(bytes) = row.binary_bytes() else {
            continue;
        };
        let Ok(inflated) = inflate_raw_deflate(&bytes) else {
            continue;
        };
        let Ok(text) = String::from_utf8(inflated) else {
            continue;
        };
        collect_predefined_owner_ids_in_value(
            text.trim_start_matches('\u{feff}'),
            type_index,
            object_refs,
            body_owners,
            &mut owners,
        );
    }
    owners
}

fn metadata_value_owner_file_names(rows: &[MetadataTextRow]) -> BTreeSet<String> {
    rows.iter()
        .filter(|row| {
            matches!(
                row.kind.as_deref(),
                Some("InformationRegister" | "Catalog" | "Document")
            )
        })
        .map(|row| row.file_name.clone())
        .collect()
}

fn eager_metadata_value_owner_file_names(rows: &[MetadataTextRow]) -> BTreeSet<String> {
    metadata_value_owner_file_names(rows)
}

fn streamed_metadata_value_owner_file_names(
    rows: &[MetadataTextRow],
    selected_file_names: &BTreeSet<String>,
) -> BTreeSet<String> {
    if selected_file_names.is_empty() {
        metadata_value_owner_file_names(rows)
    } else {
        selected_file_names.clone()
    }
}

/// ConfigSave contains changes. A saved descriptor supersedes the current
/// one, but an unchanged owner (including the root) still supplies its list.
fn saved_index_rows(mut current: Vec<ConfigRow>, saved: Vec<ConfigRow>) -> Vec<ConfigRow> {
    current.retain(|row| is_uuid_text(&row.file_name));
    merge_config_rows_by_file_name(current, saved)
}

fn merge_config_rows_by_file_name(
    mut left: Vec<ConfigRow>,
    right: Vec<ConfigRow>,
) -> Vec<ConfigRow> {
    let mut rows = BTreeMap::<String, ConfigRow>::new();
    for row in left.drain(..).chain(right) {
        rows.insert(row.file_name.clone(), row);
    }
    rows.into_values().collect()
}

// Only these descriptors can contain owner-relative database field paths.
// Keep borrowed rows across index construction, including rows whose audit
// could not infer a kind without the root descriptor.
fn field_reference_rows<'a>(
    plan: &model_export::ModelPlan,
    rows: &'a [ConfigRow],
) -> Vec<&'a ConfigRow> {
    let kinds = ibcmd_format_schema::ObjectKind::ALL
        .iter()
        .copied()
        .filter(|kind| ibcmd_ir::db_object_codec::db_wire_spec(*kind).is_some())
        .map(ibcmd_format_schema::ObjectKind::xml_name)
        .collect::<BTreeSet<_>>();
    rows.iter()
        .filter(|row| {
            plan.kind_of(&row.file_name)
                .is_some_and(|kind| kinds.contains(kind))
        })
        .collect()
}

fn invalid_field_reference(error: &anyhow::Error) -> bool {
    matches!(
        error.downcast_ref::<ibcmd_ir::InvalidWireValue>(),
        Some(ibcmd_ir::InvalidWireValue::FieldReference { .. })
    )
}

fn validate_selected_fields(
    model: &model_export::ModelExport,
    rows: &[&ConfigRow],
    selected: &BTreeSet<String>,
) -> Result<()> {
    // Matching bytes reuse the indexed result. Leave other diagnostics to the
    // ordinary row policy. The caller chooses which references need validation.
    for row in rows {
        if selected.contains(&row.file_name)
            && let Err(error) =
                model.validate_descriptor_values(&row.file_name, &row.binary_bytes()?)
            && invalid_field_reference(&error)
        {
            return Err(error).context(row.file_name.clone());
        }
    }
    Ok(())
}

fn dump_table_row(context: &DumpRowContext<'_>, row: &ConfigRow) -> Result<DumpedRow> {
    let bytes = row
        .binary_bytes()
        .with_context(|| format!("failed to decode {} row {}", context.table, row.file_name))?;
    dump_table_row_bytes(context, &row.file_name, row.part_no, row.data_size, &bytes)
}

fn dump_table_binary_row(context: &DumpRowContext<'_>, row: &BinaryConfigRow) -> Result<DumpedRow> {
    // A stopped operation (`crate::cancel`) converts no further row.
    crate::cancel::check()?;
    dump_table_row_bytes(
        context,
        &row.file_name,
        row.part_no,
        row.data_size,
        &row.binary,
    )
}

fn dump_table_row_bytes(
    context: &DumpRowContext<'_>,
    file_name: &str,
    part_no: i32,
    data_size: i64,
    bytes: &[u8],
) -> Result<DumpedRow> {
    let mut timings = MssqlDumpTimingReport::default();
    if bytes.len() != data_size as usize {
        bail!(
            "{} row {} DataSize {} does not match BinaryData length {}",
            context.table,
            file_name,
            data_size,
            bytes.len()
        );
    }

    let safe_name = safe_storage_file_name(file_name, part_no);
    let binary_relative = if context.write_binary_rows {
        Some(PathBuf::from(context.table).join(format!("{safe_name}.bin")))
    } else {
        None
    };
    if context.write_binary_rows {
        let started = Instant::now();
        let binary_path = context
            .output_dir
            .join(binary_relative.as_ref().expect("binary path is present"));
        context
            .output
            .write(&binary_path, bytes)
            .with_context(|| format!("failed to write {}", binary_path.display()))?;
        timings.binary_write_cpu_ms += elapsed_ms(started);
    }

    let mut inflated_rows = 0;
    let inflated_relative = if context.inflate {
        let started = Instant::now();
        match inflate_raw_deflate(bytes) {
            Ok(inflated) => {
                let relative = PathBuf::from(format!("{}_inflated", context.table))
                    .join(format!("{safe_name}.txt"));
                let path = context.output_dir.join(&relative);
                context
                    .output
                    .write(&path, inflated)
                    .with_context(|| format!("failed to write {}", path.display()))?;
                inflated_rows = 1;
                timings.inflate_cpu_ms += elapsed_ms(started);
                Some(relative.to_string_lossy().replace('\\', "/"))
            }
            Err(_) => {
                timings.inflate_cpu_ms += elapsed_ms(started);
                None
            }
        }
    } else {
        None
    };

    // Keep raw inspection output, but never render a detached descriptor or
    // any part of its body (a form row can produce both XML and a module).
    let orphan = context.orphans.contains_row(file_name);
    let static_source_asset = context.source_assets.get(file_name).filter(|_| !orphan);
    let parsed_form_body = if matches!(
        static_source_asset.map(|asset| &asset.kind),
        Some(SourceAssetKind::Form { .. })
    ) {
        let started = Instant::now();
        // The round-trip instrument: when `IBCMD_RS_FORM_BODY_OVERRIDE_DIR`
        // names a directory holding `<file name>.txt`, that plain body -- one
        // the native form writer compiled from the source -- is exported in
        // place of the stored one. Everything else in the export stays the
        // database's, so a `source-diff` against the native tree measures
        // exactly whether a compiled body exports back to its `Form.xml`.
        let parsed = match form_body_override(file_name) {
            Some(plain) => ibcmd_form_body::parse_form_body_plain(&plain).ok(),
            None => parse_form_body_blob(bytes).ok(),
        };
        timings.form_body_parse_cpu_ms += elapsed_ms(started);
        parsed
    } else {
        None
    };

    let mut metadata_xml_rows = 0;
    let mut metadata_xml_diagnostic = None;
    let mut model_row = false;
    let mut model_fallback = None;
    let metadata_xml_relative = if context.extract_metadata_xml && !orphan {
        let started = Instant::now();
        let eds = eds_export::extract_eds_row(context.eds_export, file_name, bytes)?;
        let modelled = context
            .metadata_texts_by_file_name
            .get(file_name)
            // Preserve explicit validation of selected and requested rows.
            .filter(|_| {
                eds.is_none()
                    || context.selected_metadata_validator.is_some()
                    || context.requested_descriptor.is_some()
            })
            .and_then(|row| {
                context
                    .selected_metadata_validator
                    .or(context.model_export)
                    .and_then(|model| model.export_row(row, bytes))
            });
        // The root has no fallback. The database path propagates the failure,
        // and the CF path retains it in the report for this storage entry.
        let modelled = match modelled {
            Some(Err(error))
                if context
                    .model_export
                    .and_then(model_export::ModelExport::configuration_id)
                    == Some(file_name) =>
            {
                return Err(error)
                    .with_context(|| format!("{CONFIGURATION_NOT_WRITTEN} ({file_name})"));
            }
            // A field belonging to another object cannot be exported by falling
            // back to another reader. Keep the typed refusal for the caller.
            Some(Err(error)) if invalid_field_reference(&error) => {
                return Err(error).context(file_name.to_owned());
            }
            other => other,
        };
        // A rendered descriptor has already passed the same model decoder.
        // Keep explicit validation for fallbacks and non-rendered paths.
        let rendered = matches!(modelled, Some(Ok(_)));
        if !rendered && let Some(validator) = context.selected_metadata_validator {
            validator
                .validate_descriptor_values(file_name, bytes)
                .context("selected metadata conversion is incomplete")?;
        }
        if context.selected_metadata_validator.is_some()
            && let Some(Err(error)) = &modelled
            && error.is::<ibcmd_metadata_model::metadata_model::export::values::UnsupportedDescriptorValue>()
        {
            return Err(anyhow!(
                "selected metadata conversion is incomplete: {error}"
            ));
        }
        let mut validated_requested = false;
        if !rendered
            && context.selected_metadata_validator.is_none()
            && let Some((requested, validator)) = context.requested_descriptor
            && validator
                .validation_path(
                    file_name,
                    context
                        .metadata_texts_by_file_name
                        .get(file_name)
                        .and_then(|row| row.header.as_ref()),
                )
                .as_deref()
                == Some(Path::new(requested))
        {
            validated_requested = true;
            validator.validate_descriptor_values(file_name, bytes)?;
        }
        let modelled = context.model_export.and(modelled);
        let extracted = if let Some(result) = eds {
            result
        } else if context
            .refused_output_paths
            .metadata_xml
            .contains_key(file_name)
        {
            // Two rows resolved to the identical canonical descriptor path
            // (`colliding_reference_output_paths` -- a form, template, or
            // subsystem whose own XML lands on a path another row also
            // claims). The platform writes neither, so this exporter must
            // not pick a nondeterministic winner between runs either: fail
            // closed instead of computing and writing either row's XML.
            Err(MetadataSourceExtractionDiagnostic::legacy_option_none(
                MetadataSourceFailureClass::Unsupported,
                "unknown",
                "output_path_collision",
            ))
        } else if context.fail_on_model_fallback
            && let Some(Err(error)) = &modelled
        {
            model_fallback = Some(format!("{error:#}"));
            Err(MetadataSourceExtractionDiagnostic::legacy_option_none(
                MetadataSourceFailureClass::Unsupported,
                "unknown",
                "metadata_model_fallback_refused",
            ))
        } else if let Some(Ok(modelled)) = modelled {
            timings.model_metadata_xml_rows += 1;
            timings.model_metadata_xml_convert_us += micros(started);
            model_row = true;
            Ok(modelled)
        } else if let Some(Err(error)) = modelled {
            model_export::report_fallback(file_name, &error);
            timings.model_fallback_rows += 1;
            let family = context
                .metadata_texts_by_file_name
                .get(file_name)
                .and_then(|row| row.kind.as_deref())
                .unwrap_or("unknown");
            Err(MetadataSourceExtractionDiagnostic::legacy_option_none(
                MetadataSourceFailureClass::Unknown,
                family,
                "metadata_model_export_failed",
            ))
        } else if let Some(extension) = extension::active()
            && let Some(row) = context.metadata_texts_by_file_name.get(file_name)
            && let Some(root_result) = extension::root::extension_root_xml(
                &extension,
                &row.text,
                file_name,
                context.configuration_root_object_refs,
                context.source_version,
            )
            .transpose()
        {
            match root_result {
                Ok(xml) => Ok(ExtractedMetadataSourceXml {
                    relative_path: PathBuf::from(CONFIGURATION_XML),
                    xml: xml.into_bytes(),
                }),
                Err(rejection) => {
                    extension.note_diagnostic(file_name, rejection.to_string());
                    Err(MetadataSourceExtractionDiagnostic::legacy_option_none(
                        MetadataSourceFailureClass::Unsupported,
                        "configuration",
                        rejection.signature(),
                    ))
                }
            }
        } else if let Some(row) = context.metadata_texts_by_file_name.get(file_name) {
            Err(classify_unextracted_metadata_row(row, context.form_refs))
        } else {
            Err(MetadataSourceExtractionDiagnostic::legacy_option_none(
                MetadataSourceFailureClass::Unknown,
                "unknown",
                "metadata_row_unavailable",
            ))
        };
        timings.metadata_xml_convert_us += micros(started);
        match extracted {
            Ok(extracted) => {
                if !rendered
                    && context.selected_metadata_validator.is_none()
                    && let Some((requested, validator)) = context.requested_descriptor
                    && extracted.relative_path == Path::new(requested)
                    && !validated_requested
                {
                    // The bytes are this converter's input, never a second source
                    // read after returning an Arc from the observational cache.
                    validator.validate_descriptor_values(file_name, bytes)?;
                }
                let path = context.output_dir.join(&extracted.relative_path);
                if let Some(parent) = path.parent() {
                    context
                        .output
                        .create_dir_all(parent)
                        .with_context(|| format!("failed to create {}", parent.display()))?;
                }
                context
                    .output
                    .write_xml(&path, extracted.xml, context.source_version)?;
                metadata_xml_rows = 1;
                timings.metadata_xml_cpu_ms += elapsed_ms(started);
                if model_row {
                    timings.model_metadata_xml_cpu_ms += elapsed_ms(started);
                }
                Some(extracted.relative_path.to_string_lossy().replace('\\', "/"))
            }
            Err(diagnostic) => {
                metadata_xml_diagnostic = Some(diagnostic);
                timings.metadata_xml_cpu_ms += elapsed_ms(started);
                None
            }
        }
    } else {
        None
    };

    let mut source_asset_rows = 0;
    let mut emitted_help = false;
    let mut no_file_kind = None;
    let mut source_assets = SourceAssetCompletenessReport::default();
    let source_asset_relative = if metadata_xml_relative.is_none() && !orphan {
        let started = Instant::now();
        let dynamic_asset;
        let asset = match context.source_assets.get(file_name) {
            Some(asset) => Some(asset),
            None => {
                dynamic_asset = dynamic_source_asset(context, file_name, bytes);
                dynamic_asset.as_ref()
            }
        };
        match asset {
            Some(asset) => {
                let form_owner_reference = match &asset.kind {
                    SourceAssetKind::Form {
                        owner_reference, ..
                    } => owner_reference.clone(),
                    _ => None,
                };
                let written = write_source_asset(
                    context,
                    file_name,
                    asset,
                    bytes,
                    parsed_form_body.as_ref(),
                    &mut timings,
                )?;
                let (emitted, primary_path, form_diagnostics, typed_rejection) = match written {
                    WrittenSourceAsset::NativeOmission(kind) => {
                        no_file_kind = Some(kind);
                        // Only indexed assets contribute to the expected count.
                        source_assets.native_omitted += usize::from(static_source_asset.is_some());
                        (None, asset.primary_path.clone(), Vec::new(), None)
                    }
                    WrittenSourceAsset::Emitted {
                        primary_path,
                        diagnostics,
                    } => (Some(true), primary_path, diagnostics, None),
                    WrittenSourceAsset::OpaqueNotEmitted {
                        primary_path,
                        diagnostics,
                    } => (Some(false), primary_path, diagnostics, None),
                    WrittenSourceAsset::RejectedNotEmitted {
                        primary_path,
                        diagnostics,
                    } => (Some(false), primary_path, diagnostics, None),
                    WrittenSourceAsset::TypedRejectionNotEmitted {
                        primary_path,
                        family,
                        code,
                        classification,
                        raw_length,
                        raw_sha256,
                    } => (
                        Some(false),
                        primary_path,
                        Vec::new(),
                        Some((family, code, classification, raw_length, raw_sha256)),
                    ),
                };
                if emitted == Some(false)
                    && form_diagnostics.is_empty()
                    && typed_rejection.is_none()
                {
                    bail!(
                        "source asset {} was suppressed without an opaque diagnostic",
                        primary_path.display()
                    );
                }
                let emitted = emitted == Some(true);
                source_asset_rows = usize::from(emitted);
                let asset_path = primary_path.to_string_lossy().replace('\\', "/");
                let mut diagnostics = form_diagnostics
                    .into_iter()
                    .map(|diagnostic| SourceAssetCompletenessEntry {
                        family: "form".to_string(),
                        code: diagnostic.code.to_string(),
                        classification: diagnostic.classification.to_string(),
                        parse_error_class: diagnostic.parse_error_class.map(str::to_string),
                        table: context.table.to_string(),
                        source_row_id: file_name.to_string(),
                        asset_path: asset_path.clone(),
                        form_owner_reference: form_owner_reference.clone(),
                        form_item_id: diagnostic.form_item_id,
                        form_item_tag: diagnostic.form_item_tag.to_string(),
                        property: diagnostic.property.to_string(),
                        property_profile: diagnostic.property_profile.to_string(),
                        property_slot: diagnostic.property_slot,
                        raw_length: diagnostic.raw_length,
                        raw_sha256: diagnostic.raw_sha256,
                    })
                    .collect::<Vec<_>>();
                if let Some((family, code, classification, raw_length, raw_sha256)) =
                    typed_rejection
                {
                    // One entry per refused asset: the codec classified the
                    // whole body, not an individual property slot.
                    diagnostics.push(SourceAssetCompletenessEntry {
                        family: family.to_string(),
                        code: code.to_string(),
                        classification: classification.to_string(),
                        parse_error_class: None,
                        table: context.table.to_string(),
                        source_row_id: file_name.to_string(),
                        asset_path: asset_path.clone(),
                        form_owner_reference: form_owner_reference.clone(),
                        form_item_id: String::new(),
                        form_item_tag: String::new(),
                        property: String::new(),
                        property_profile: String::new(),
                        property_slot: 0,
                        raw_length,
                        raw_sha256,
                    });
                }
                if emitted && diagnostics.is_empty() {
                    source_assets.record_emitted();
                    emitted_help = matches!(asset.kind, SourceAssetKind::Help);
                } else if !diagnostics.is_empty() {
                    source_assets.record_opaque(diagnostics);
                }
                let elapsed = elapsed_ms(started);
                timings.source_asset_cpu_ms += elapsed;
                timings.add_source_asset_kind(&asset.kind, elapsed);
                emitted.then_some(asset_path)
            }
            None => {
                // Discovery may have only a header or no renderable asset.
                no_file_kind = empty_body_kind(context, file_name, bytes);
                timings.source_asset_cpu_ms += elapsed_ms(started);
                None
            }
        }
    } else {
        None
    };

    let mut module_text_rows = 0;
    // A decoded descriptor cannot also be a BSL container. Its module body
    // has a separate storage row, which still follows the normal path.
    let module_text_relative = if context.extract_module_text && !model_row && !orphan {
        let started = Instant::now();
        let module_text = match unpack_module_blob_text(bytes) {
            Ok(text) => Some(text),
            Err(_) if let Some(body) = parsed_form_body.as_ref() => {
                form_body_module_text_bytes(body)
            }
            Err(_) if context.module_text_paths.contains_key(file_name) => {
                unpack_form_body_module_text(bytes).or_else(|| unpack_plain_text_module_body(bytes))
            }
            Err(_) => None,
        };
        match module_text {
            Some(_)
                if context
                    .refused_output_paths
                    .module_text
                    .contains_key(file_name) =>
            {
                // Two rows resolved to the identical canonical module path
                // (`colliding_reference_output_paths`); the platform writes
                // neither, and picking a winner would be nondeterministic
                // between runs of this same binary. Disclosed as an opaque
                // entry in the top-level export report, not a written file.
                timings.module_text_cpu_ms += elapsed_ms(started);
                None
            }
            Some(text) => {
                let relative = match context.module_text_paths.get(file_name).cloned() {
                    Some(relative) => Some(relative),
                    // No canonical owner path. `write_binary_rows` is this
                    // pipeline's existing signal for "raw/debug MSSQL storage
                    // dump" (see `needs_source_layout_refs` above): that mode
                    // keeps the historical `{table}_module_text/*.bsl`
                    // fallback for forensic inspection. A strict source
                    // export (`write_binary_rows == false`, i.e. `cf export`
                    // and `infobase config export`) never takes it: the
                    // platform does not have this path at all -- confirmed by
                    // its absence from every native reference tree -- so
                    // writing it here was always a debug-tool convenience
                    // leaking into the parity-graded output, not a real
                    // export path. Fail closed instead and disclose through
                    // the opaque entry, matching the "not emitted" reasoning
                    // recorded for the owning object's own metadata XML.
                    None if context.write_binary_rows => Some(
                        PathBuf::from(format!("{}_module_text", context.table))
                            .join(format!("{safe_name}.bsl")),
                    ),
                    None => None,
                };
                match relative {
                    Some(relative) => {
                        let path = context.output_dir.join(&relative);
                        if let Some(parent) = path.parent() {
                            context.output.create_dir_all(parent).with_context(|| {
                                format!("failed to create {}", parent.display())
                            })?;
                        }
                        context
                            .output
                            .write_module(&path, text, !context.write_binary_rows)
                            .with_context(|| format!("failed to write {}", path.display()))?;
                        module_text_rows = 1;
                        timings.module_text_cpu_ms += elapsed_ms(started);
                        Some(relative.to_string_lossy().replace('\\', "/"))
                    }
                    None => {
                        timings.module_text_cpu_ms += elapsed_ms(started);
                        None
                    }
                }
            }
            None => {
                timings.module_text_cpu_ms += elapsed_ms(started);
                None
            }
        }
    } else {
        None
    };

    let warning_detail = static_source_asset.and_then(|asset| match &asset.kind {
        SourceAssetKind::UnresolvedParentList(detail) => Some(detail.clone()),
        _ => None,
    });
    Ok(DumpedRow {
        manifest: MssqlDumpRowManifest {
            file_name: file_name.to_string(),
            part_no,
            data_size,
            binary_bytes: bytes.len(),
            binary_path: binary_relative.map(|path| path.to_string_lossy().replace('\\', "/")),
            inflated_path: inflated_relative,
            module_text_path: module_text_relative,
            metadata_xml_path: metadata_xml_relative,
            source_asset_path: source_asset_relative,
            emitted_help,
            no_file_kind,
            omission_identity: None,
            omission_failure: None,
            warning: warning_detail.as_ref().map(|_| UNRESOLVED_PARENT_LIST),
            warning_detail,
        },
        binary_bytes: bytes.len(),
        inflated_rows,
        module_text_rows,
        metadata_xml_rows,
        source_asset_rows,
        source_assets,
        metadata_xml_diagnostic,
        model_fallback,
        timings,
    })
}

#[derive(Debug)]
struct ExchangePlanContentItem {
    metadata_id: String,
    metadata: String,
    auto_record: &'static str,
}

struct BusinessProcessFlowchart {
    scheme: FlowchartScheme,
    items: Vec<FlowchartItem>,
}

impl BusinessProcessFlowchart {
    /// Every picture an item carries inline, as the sidecar file the platform
    /// writes beside the scheme: `<asset stem>/Items/<item name>/<file name>`.
    /// Evidence: ERP УХ `DataProcessors/ВыполнениеМаршрутныхЛистов/Templates/
    /// МетодикаББВ/Ext/Template/Items/Декорация11/Picture.png` and the 69 other
    /// inline pictures of that corpus, all reproduced byte-for-byte from the
    /// `#base64:` payload of the item's picture record.
    fn picture_files(&self) -> Vec<(String, String, Vec<u8>)> {
        self.items
            .iter()
            .filter_map(|item| match &item.properties.picture {
                FlowchartPicture::Embedded {
                    file_name, data, ..
                } => Some((item.name.clone(), file_name.clone(), data.clone())),
                _ => None,
            })
            .collect()
    }
}

/// Root properties of the graphical scheme, read off the header record.
struct FlowchartScheme {
    back_color: String,
    grid_enabled: bool,
    grid_horizontal_step: String,
    grid_vertical_step: String,
    draw_grid_mode: &'static str,
    print_parameters: FlowchartPrintParameters,
}

struct FlowchartPrintParameters {
    paper: Option<String>,
    orientation: Option<&'static str>,
    collate: Option<String>,
    copies: Option<String>,
    paper_source: Option<String>,
    top_margin: String,
    left_margin: String,
    bottom_margin: String,
    right_margin: String,
    black_and_white: bool,
    fit_page_mode: &'static str,
}

struct FlowchartItem {
    tag: &'static str,
    id: String,
    uuid: Option<String>,
    name: String,
    title: Vec<(String, String)>,
    tab_order: String,
    properties: FlowchartItemProperties,
    events: Vec<FlowchartEvent>,
}

/// The style record every item carries: `{7, back, line, text, font,
/// tooltip, halign, valign, picture location, zorder, hyperlink,
/// transparent, 0, 0}`. The three colours are one and the same
/// control-colour value the form writer reads, in the order back / line /
/// text. Slots 7, 8 and 10 were pinned to `1`, `1` and `0` while the only
/// evidence was `BusinessProcess.Flowchart`; the 1 594 `Decoration` items of
/// ERP УХ's `GraphicalSchema` templates vary all three and name them:
/// `VerticalAlign`, `PictureLocation`, `Hyperlink`.
struct FlowchartItemStyle {
    back_color: String,
    line_color: String,
    text_color: String,
    font: FlowchartFont,
    tooltip: Vec<(String, String)>,
    horizontal_align: &'static str,
    vertical_align: &'static str,
    picture_location: &'static str,
    group_number: i32,
    z_order: String,
    hyperlink: bool,
    transparent: bool,
}

/// A `{4, 0, {0}, style, width, gap, uuid, 0}` record: the same shape serves
/// a connection line's `<Line>` and a shape item's `<Border>`.
struct FlowchartLineRecord {
    style: &'static str,
    width: String,
    gap: bool,
}

/// The picture slot of an item. `Ref` is a standard or common picture named
/// by UUID; `Embedded` carries the image bytes inline and is published as a
/// sidecar file next to the scheme.
enum FlowchartPicture {
    Empty,
    Ref {
        reference: String,
        load_transparent: bool,
    },
    Embedded {
        file_name: String,
        data: Vec<u8>,
        load_transparent: bool,
    },
}

struct FlowchartCase {
    name: String,
    description: Vec<(String, String)>,
    back_color: String,
}

struct FlowchartItemProperties {
    style: FlowchartItemStyle,
    location: Option<FlowchartLocation>,
    pivot_points: Vec<FlowchartPoint>,
    manually_moved_segments: Vec<FlowchartSegment>,
    from: Option<FlowchartConnectionEnd>,
    to: Option<FlowchartConnectionEnd>,
    decorative_line: bool,
    line: Option<FlowchartLineRecord>,
    border: Option<FlowchartLineRecord>,
    picture: FlowchartPicture,
    picture_size: &'static str,
    shape: Option<&'static str>,
    text_location: &'static str,
    begin_arrow: &'static str,
    end_arrow: &'static str,
    explanation: Option<String>,
    task_description: Option<String>,
    group: bool,
    has_addressing_attributes: bool,
    addressing_attributes: Vec<FlowchartAddressingAttribute>,
    cases: Vec<FlowchartCase>,
    subprocess: Option<String>,
    true_port_index: Option<String>,
    false_port_index: Option<String>,
}

struct FlowchartSegment {
    index: String,
    start: FlowchartPoint,
    end: FlowchartPoint,
}

struct FlowchartAddressingAttribute {
    reference: String,
    value: FlowchartAddressingAttributeValue,
}

enum FlowchartAddressingAttributeValue {
    Nil,
    String(String),
    DesignTimeRef(String),
}

struct FlowchartLocation {
    left: String,
    top: String,
    right: String,
    bottom: String,
}

struct FlowchartPoint {
    x: String,
    y: String,
}

struct FlowchartConnectionEnd {
    item: String,
    port_index: String,
}

/// A font record `{7, kind, mask, reference, <members>, 1, scale}`: `mask`
/// is a bitmask naming which optional members follow, and the platform
/// writes exactly the attributes the mask selects -- bit 2 `height`, bit 4
/// the weight behind `bold`, bit 8 `italic`, bit 16 `underline`, bit 32
/// `strikeout`. Read off all 3 305 style records of ERP УХ and
/// Документооборот КОРП; `{7,1,46,{0},100,400,0,0,1,100}` (mask 46 = 2+4+8+32)
/// is the discriminating case -- the platform writes `height`, `bold`,
/// `italic` and `strikeout` and no `underline` at all.
struct FlowchartFont {
    reference: String,
    kind: &'static str,
    height: Option<String>,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strikeout: Option<bool>,
    scale: Option<String>,
}

struct FlowchartEvent {
    name: &'static str,
    handler: Option<String>,
}

struct FlowchartBase {
    id: String,
    uuid: Option<String>,
    name: String,
    title: Vec<(String, String)>,
    tab_order: String,
}

/// Per-asset tally for the two lists that omit unresolved entries even
/// when a partial inventory cannot prove their absence.
struct AssetReferences<'a> {
    names: Option<&'a NameIndex>,
    omitted: usize,
}

impl<'a> AssetReferences<'a> {
    fn new(names: Option<&'a NameIndex>) -> Self {
        Self { names, omitted: 0 }
    }

    fn omit(&mut self, id: &str) -> bool {
        if self.names.is_some_and(|names| names.known_object(id)) {
            return false;
        }
        self.omitted += 1;
        true
    }

    fn warning(&self, path: &Path) -> Option<String> {
        if self.omitted == 0 {
            return None;
        }
        let diagnostic = self.names?.name_pass_diagnostic();
        (!diagnostic.is_empty()).then(|| {
            let noun = if self.omitted == 1 {
                "entry"
            } else {
                "entries"
            };
            format!(
                "warning: {}: omitted {} unresolved {noun}{diagnostic}",
                path.display(),
                self.omitted
            )
        })
    }
}

fn parse_exchange_plan_content_blob(
    bytes: &[u8],
    object_refs: &BTreeMap<String, String>,
    type_index: &BTreeMap<String, String>,
    _metadata_order: &BTreeMap<String, usize>,
    base: Option<&extension::ResolvedIndexes>,
    references: &mut AssetReferences<'_>,
) -> Result<Vec<ExchangePlanContentItem>> {
    let inflated = inflate_raw_deflate(bytes).context("failed to inflate ExchangePlanContent")?;
    let text = String::from_utf8(inflated).context("ExchangePlanContent is not valid UTF-8")?;
    let fields = split_1c_braced_fields(text.trim_start_matches('\u{feff}'), 0)
        .context("ExchangePlanContent body is not a braced 1C value")?;
    let marker = fields
        .first()
        .map(|field| field.trim())
        .context("ExchangePlanContent body is empty")?;
    // Marker `1` (an older platform's) keeps the same item run without the
    // trailing member.
    if marker != "2" && marker != "1" {
        bail!("unsupported ExchangePlanContent marker {marker}, expected 2");
    }
    let count = fields
        .get(1)
        .context("ExchangePlanContent body has no item count")?
        .trim()
        .parse::<usize>()
        .context("ExchangePlanContent item count is not numeric")?;
    let mut items = Vec::with_capacity(count);
    let mut index = 2usize;
    for item_index in 0..count {
        let object_slot = fields
            .get(index)
            .with_context(|| format!("ExchangePlanContent item {item_index} has no metadata id"))?;
        let object_id = parse_uuid_field(object_slot.trim()).with_context(|| {
            format!(
                "ExchangePlanContent item {item_index} metadata id is not a UUID: {}",
                object_slot.trim()
            )
        })?;
        let auto_record_slot = fields.get(index + 1).with_context(|| {
            format!("ExchangePlanContent item {item_index} has no AutoRecord value")
        })?;
        let auto_record = exchange_plan_auto_record_xml(auto_record_slot.trim());
        // A content slot whose metadata id names nothing in the configuration
        // is dropped, not fatal. Both of `uh`'s unfinished exchange plans
        // prove it by count: `ОбновлениеЧерезКопию` declares 5383 slots, 18 of
        // them name ids that occur nowhere in the native tree, and the
        // platform writes exactly 5365 `<Item>`s; `НалоговыйМониторинг`
        // declares 4212, one is unresolvable, and the platform writes 4211.
        // Every other exchange plan of the corpus resolves all of its slots
        // and loses nothing.
        let Some(metadata) = object_refs
            .get(&object_id)
            .or_else(|| type_index.get(&object_id))
            .or_else(|| base.and_then(|index| index.object_refs.get(&object_id)))
            .or_else(|| base.and_then(|index| index.type_index.get(&object_id)))
            .cloned()
        else {
            if !references.omit(&object_id) {
                bail!("ExchangePlanContent item {item_index}: no name for uuid {object_id}");
            }
            index += 2;
            continue;
        };
        items.push(ExchangePlanContentItem {
            metadata_id: object_id,
            metadata,
            auto_record,
        });
        index += 2;
    }

    items.sort_by(|left, right| left.metadata_id.cmp(&right.metadata_id));

    Ok(items)
}

fn parse_business_process_flowchart_blob(
    bytes: &[u8],
    object_refs: &BTreeMap<String, String>,
    metadata_object_refs: &BTreeMap<String, String>,
    type_index: &BTreeMap<String, String>,
    type_index_collisions: &BTreeSet<String>,
    source_version: InfobaseConfigSourceVersion,
) -> Result<BusinessProcessFlowchart> {
    let inflated = inflate_raw_deflate(bytes).context("failed to inflate flowchart payload")?;
    let text = String::from_utf8(inflated).context("flowchart payload is not valid UTF-8")?;
    // An 8.5 flowchart differs from its 8.3.27 spelling only in its colour and
    // font tuples (BSP `BusinessProcesses/Задание`, member for member). The
    // stored spelling does not follow the XML being written: a configuration
    // exported as 2.20 can hold flowcharts in the 8.5 tuples (20 of one 8.3.27
    // corpus, `BusinessProcesses/Задание` among them), so the down-conversion
    // runs on every text -- an 8.3.27 text carries none of those tuples.
    let _ = source_version;
    let text =
        form::layout_8_5_1::down_convert_primitives_8_5_1_text(text.trim_start_matches('\u{feff}'))
            .unwrap_or(text);
    parse_business_process_flowchart_text_with_types(
        text.trim_start_matches('\u{feff}'),
        object_refs,
        metadata_object_refs,
        type_index,
        type_index_collisions,
    )
}

#[cfg(test)]
fn parse_business_process_flowchart_text(
    text: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<BusinessProcessFlowchart> {
    parse_business_process_flowchart_text_with_types(
        text,
        object_refs,
        object_refs,
        &BTreeMap::new(),
        &BTreeSet::new(),
    )
    .ok()
}

/// Structural, object-ref-free proof that raw-deflated text is a graphical-
/// scheme blob in the brace-tuple grammar `parse_business_process_
/// flowchart_text_with_types` decodes (shared by `BusinessProcess.
/// Flowchart` and, per the misclassification this function's caller in
/// `refs.rs` exists to fix, standalone `GraphicalSchema` Template bodies
/// too): the leading `"5"` discriminator plus a declared item count whose
/// implied record length exactly matches the text's own top-level field
/// count -- the same length check the real parser performs, factored out
/// so type-inference time (before the owning family's reference indexes
/// exist) and parse time can never drift apart. Returns the split fields
/// and declared item count on success so callers that go on to do the full
/// parse do not have to re-split the text.
fn flowchart_grammar_fields(text: &str) -> Option<(Vec<&str>, usize)> {
    use ibcmd_schema::graphical_scheme;
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.first()?.trim() != graphical_scheme::BODY_MARKER {
        return None;
    }
    let item_count = fields
        .get(graphical_scheme::ITEM_COUNT)?
        .trim()
        .parse::<usize>()
        .ok()?;
    // The record closes with one numeric field after the item pairs -- the
    // scheme's id counter; all seven evidenced flowcharts carry it and it is
    // not part of the exported XML.
    let trailer_index = graphical_scheme::item_counter_index(item_count)?;
    if fields.len() != trailer_index.checked_add(1)? {
        return None;
    }
    Some((fields, item_count))
}

/// Cheap, object-ref-free type-inference check: does this raw-deflated
/// template body look like a graphical-scheme blob in the flowchart
/// grammar? Used by `refs::infer_template_type_from_body` to recognize the
/// non-XML representation of a `GraphicalSchema` Template body (evidenced
/// on real ERP UH bytes -- see `output-path-collisions-and-module-text-
/// fallback-20260825.md` -- as the cause of every one of that corpus's
/// `extra` Template.txt files: the body defaulted to `TextDocument`
/// because none of `infer_template_type_from_body`'s three positive
/// markers recognized this shape). Does not attempt the full parse -- no
/// object refs are available yet at this point in the pipeline -- so a
/// body that passes this check can still fail to decode at write time,
/// which is a typed failure (fail-closed), not a silent wrong-content
/// default.
pub(super) fn looks_like_graphical_scheme_blob_text(text: &str) -> bool {
    flowchart_grammar_fields(text).is_some()
}

fn parse_business_process_flowchart_text_with_types(
    text: &str,
    object_refs: &BTreeMap<String, String>,
    metadata_object_refs: &BTreeMap<String, String>,
    type_index: &BTreeMap<String, String>,
    type_index_collisions: &BTreeSet<String>,
) -> Result<BusinessProcessFlowchart> {
    let (fields, item_count) =
        flowchart_grammar_fields(text).ok_or_else(|| anyhow!("invalid flowchart root grammar"))?;
    let scheme = parse_flowchart_scheme(
        fields
            .get(1)
            .ok_or_else(|| anyhow!("missing flowchart scheme record"))?,
        object_refs,
    )?;
    let trailer_index = item_count
        .checked_mul(2)
        .and_then(|count| count.checked_add(3))
        .ok_or_else(|| anyhow!("flowchart item count overflow"))?;
    parse_flowchart_number(
        fields
            .get(trailer_index)
            .ok_or_else(|| anyhow!("missing flowchart trailing counter"))?,
    )
    .ok_or_else(|| anyhow!("invalid flowchart trailing counter"))?;
    let mut raw_items = Vec::<(String, String)>::with_capacity(item_count);
    let mut names = BTreeMap::<String, String>::new();
    let mut index = 3usize;
    for _ in 0..item_count {
        let code = fields
            .get(index)
            .ok_or_else(|| anyhow!("missing flowchart item code"))?
            .trim()
            .to_string();
        let body = fields
            .get(index + 1)
            .ok_or_else(|| anyhow!("missing flowchart item body"))?
            .to_string();
        let base = parse_flowchart_base(&code, &body)
            .ok_or_else(|| anyhow!("invalid flowchart item base for kind {code}"))?;
        names.insert(base.id, base.name);
        raw_items.push((code, body));
        index += 2;
    }

    let mut items = Vec::with_capacity(item_count);
    for (code, body) in raw_items {
        items.push(parse_flowchart_item(
            &code,
            &body,
            &names,
            object_refs,
            metadata_object_refs,
            type_index,
            type_index_collisions,
        )?);
    }

    Ok(BusinessProcessFlowchart { scheme, items })
}

fn parse_canonical_i64(value: &str) -> Option<i64> {
    let trimmed = value.trim();
    let parsed = trimmed.parse::<i64>().ok()?;
    (trimmed == parsed.to_string()).then_some(parsed)
}

/// Header record: `{1, back, grid_enabled, hstep, vstep, draw_grid_mode,
/// count, key, {"N",value}, ...}` where the keyed tail carries the print
/// parameters. The margins, black-and-white flag and fit-page mode are
/// required. CovPrintedFlowchart also stores paper, orientation, collate,
/// copies and paper source. Unknown keys or modes refuse the scheme.
fn parse_flowchart_scheme(
    text: &str,
    object_refs: &BTreeMap<String, String>,
) -> Result<FlowchartScheme> {
    use ibcmd_schema::graphical_scheme;
    let outer = split_1c_braced_fields(text, 0)
        .ok_or_else(|| anyhow!("invalid flowchart scheme wrapper"))?;
    if outer.len() != 1 {
        bail!("invalid flowchart scheme wrapper length {}", outer.len());
    }
    let fields = split_1c_braced_fields(outer[0], 0)
        .ok_or_else(|| anyhow!("invalid flowchart scheme tuple"))?;
    let marker = fields
        .first()
        .map(|value| value.trim())
        .ok_or_else(|| anyhow!("missing flowchart scheme version"))?;
    if marker != graphical_scheme::SCHEME_MARKER {
        bail!("unsupported flowchart scheme version {marker}");
    }
    let back_color = parse_flowchart_color(
        fields
            .get(1)
            .ok_or_else(|| anyhow!("missing flowchart scheme back color"))?,
        object_refs,
    )
    .ok_or_else(|| anyhow!("invalid flowchart scheme back color"))?;
    let grid_enabled = parse_1c_bool_field(fields.get(2).copied())
        .ok_or_else(|| anyhow!("invalid flowchart scheme grid flag"))?;
    let grid_horizontal_step = parse_flowchart_number(
        fields
            .get(graphical_scheme::HORIZONTAL_GRID_STEP)
            .ok_or_else(|| anyhow!("missing flowchart horizontal grid step"))?,
    )
    .ok_or_else(|| anyhow!("invalid flowchart horizontal grid step"))?;
    let grid_vertical_step = parse_flowchart_number(
        fields
            .get(graphical_scheme::VERTICAL_GRID_STEP)
            .ok_or_else(|| anyhow!("missing flowchart vertical grid step"))?,
    )
    .ok_or_else(|| anyhow!("invalid flowchart vertical grid step"))?;
    let draw_grid_mode = ibcmd_metadata_model::metadata_model::bodies_flowchart::grid_mode_name(
        fields
            .get(5)
            .ok_or_else(|| anyhow!("missing flowchart draw grid mode"))?
            .trim(),
    )
    .ok_or_else(|| anyhow!("unsupported flowchart draw grid mode {}", fields[5].trim()))?;
    let count = fields
        .get(6)
        .and_then(|value| value.trim().parse::<usize>().ok())
        .ok_or_else(|| anyhow!("invalid flowchart print parameter count"))?;
    if count
        .checked_mul(graphical_scheme::PRINT_PAIR_FIELDS)
        .and_then(|pairs| pairs.checked_add(7))
        != Some(fields.len())
    {
        bail!(
            "flowchart print parameter count {count} does not match {} scheme fields",
            fields.len()
        );
    }
    let mut values = BTreeMap::<i64, String>::new();
    for pair in fields[7..].chunks_exact(graphical_scheme::PRINT_PAIR_FIELDS) {
        let key = parse_canonical_i64(pair[0])
            .ok_or_else(|| anyhow!("invalid flowchart print parameter key {}", pair[0].trim()))?;
        let value = split_1c_braced_fields(pair[1], 0).ok_or_else(|| {
            anyhow!(
                "invalid flowchart print parameter key {key} value {}",
                pair[1].trim()
            )
        })?;
        if value.len() != 2 || value[0].trim() != graphical_scheme::PRINT_VALUE_QUOTED_TYPE {
            bail!(
                "unsupported flowchart print parameter key {key} value {}",
                pair[1].trim()
            );
        }
        let parsed_value = parse_flowchart_number(value[1]).ok_or_else(|| {
            anyhow!(
                "invalid numeric flowchart print parameter key {key} value {}",
                value[1].trim()
            )
        })?;
        if values.insert(key, parsed_value.clone()).is_some() {
            bail!("duplicate flowchart print parameter key {key} value {parsed_value}");
        }
    }
    let orientation = match values.remove(&graphical_scheme::PRINT_ORIENTATION) {
        None => None,
        Some(raw) => {
            let name = parse_canonical_i64(&raw).and_then(graphical_scheme::page_orientation_name);
            Some(name.ok_or_else(|| {
                anyhow!(
                    "unsupported flowchart print parameter key {} value {}",
                    graphical_scheme::PRINT_ORIENTATION,
                    raw
                )
            })?)
        }
    };
    let required_value = |values: &mut BTreeMap<i64, String>, key: i64| -> Result<String> {
        values
            .remove(&key)
            .ok_or_else(|| anyhow!("missing required flowchart print parameter key {key}"))
    };
    let paper = values.remove(&graphical_scheme::PRINT_PAPER);
    let collate = values.remove(&graphical_scheme::PRINT_COLLATE);
    let copies = values.remove(&graphical_scheme::PRINT_COPIES);
    let paper_source = values.remove(&graphical_scheme::PRINT_PAPER_SOURCE);
    let top_margin = required_value(&mut values, graphical_scheme::PRINT_TOP_MARGIN)?;
    let left_margin = required_value(&mut values, graphical_scheme::PRINT_LEFT_MARGIN)?;
    let bottom_margin = required_value(&mut values, graphical_scheme::PRINT_BOTTOM_MARGIN)?;
    let right_margin = required_value(&mut values, graphical_scheme::PRINT_RIGHT_MARGIN)?;
    let monochrome_raw = required_value(&mut values, graphical_scheme::PRINT_MONOCHROME)?;
    let black_and_white = match parse_canonical_i64(&monochrome_raw) {
        Some(0) => false,
        Some(1) => true,
        _ => bail!(
            "unsupported flowchart print parameter key {} value {}",
            graphical_scheme::PRINT_MONOCHROME,
            monochrome_raw
        ),
    };
    let fit_raw = required_value(&mut values, graphical_scheme::PRINT_FIT)?;
    let fit_page_mode = if parse_canonical_i64(&fit_raw) == Some(graphical_scheme::FIT_PAGE_AUTO) {
        graphical_scheme::FIT_PAGE_AUTO_NAME
    } else {
        bail!(
            "unsupported flowchart print parameter key {} value {}",
            graphical_scheme::PRINT_FIT,
            fit_raw
        );
    };
    if let Some((key, value)) = values.into_iter().next() {
        bail!("unsupported flowchart print parameter key {key} value {value}");
    }
    let print_parameters = FlowchartPrintParameters {
        paper,
        orientation,
        collate,
        copies,
        paper_source,
        top_margin,
        left_margin,
        bottom_margin,
        right_margin,
        black_and_white,
        fit_page_mode,
    };
    Ok(FlowchartScheme {
        back_color,
        grid_enabled,
        grid_horizontal_step,
        grid_vertical_step,
        draw_grid_mode,
        print_parameters,
    })
}

fn parse_flowchart_number(value: &str) -> Option<String> {
    let value = value.trim();
    let digits = value.strip_prefix('-').unwrap_or(value);
    (!digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| value.to_string())
}

/// A flowchart colour is the control-colour value the form reader decodes;
/// the unset shape `{3,4,{0}}`, which a form writes as no element, is the
/// scheme's `auto`.
fn parse_flowchart_color(value: &str, object_refs: &BTreeMap<String, String>) -> Option<String> {
    let fields = split_1c_braced_fields(value.trim(), 0)?;
    if fields.len() != 3 || fields.first()?.trim() != "3" {
        return None;
    }
    if fields.get(1)?.trim() == "4" {
        let payload = split_1c_braced_fields(fields.get(2)?, 0)?;
        return (payload.len() == 1 && payload.first()?.trim() == "0").then(|| "auto".to_string());
    }
    parse_form_control_color(value, object_refs)
}

fn parse_flowchart_item(
    code: &str,
    body: &str,
    names: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
    metadata_object_refs: &BTreeMap<String, String>,
    type_index: &BTreeMap<String, String>,
    type_index_collisions: &BTreeSet<String>,
) -> Result<FlowchartItem> {
    let fields =
        split_1c_braced_fields(body, 0).ok_or_else(|| anyhow!("invalid flowchart item tuple"))?;
    let base = parse_flowchart_base(code, body)
        .ok_or_else(|| anyhow!("invalid flowchart item base for kind {code}"))?;
    let mut events = Vec::new();
    let kind = parse_canonical_i64(code)
        .ok_or_else(|| anyhow!("invalid flowchart item kind code {code}"))?;
    let (tag, properties) = match kind {
        0 => (
            "Decoration",
            parse_flowchart_decoration_graphics(
                fields
                    .get(2)
                    .ok_or_else(|| anyhow!("missing decoration graphics"))?,
                object_refs,
            )?,
        ),
        1 => {
            if fields.len() != 7
                || parse_canonical_i64(fields[1])
                    != Some(ibcmd_schema::business_task::CONNECTION_VERSION)
            {
                bail!("invalid flowchart connection record");
            }
            let mut properties = parse_flowchart_line_graphics(fields[6], object_refs)?;
            let from_id = fields[2].trim();
            let to_id = fields[4].trim();
            if parse_canonical_i64(from_id) != Some(-1)
                && let Some(from) = &mut properties.from
            {
                from.item = names
                    .get(from_id)
                    .ok_or_else(|| anyhow!("unknown connection source id {from_id}"))?
                    .clone();
            }
            if parse_canonical_i64(to_id) != Some(-1)
                && let Some(to) = &mut properties.to
            {
                to.item = names
                    .get(to_id)
                    .ok_or_else(|| anyhow!("unknown connection target id {to_id}"))?
                    .clone();
            }
            properties.decorative_line = parse_1c_bool_field(Some(fields[5]))
                .ok_or_else(|| anyhow!("invalid connection decorative flag"))?;
            ("ConnectionLine", properties)
        }
        2 => {
            let properties = parse_flowchart_shape_graphics(
                fields
                    .get(2)
                    .ok_or_else(|| anyhow!("missing start shape graphics"))?,
                object_refs,
            )?;
            events = parse_flowchart_named_events(
                fields
                    .get(3)
                    .ok_or_else(|| anyhow!("missing start events"))?,
                &["BeforeStart"],
            )
            .ok_or_else(|| anyhow!("invalid start events"))?;
            ("Start", properties)
        }
        3 => {
            let properties = parse_flowchart_shape_graphics(
                fields
                    .get(2)
                    .ok_or_else(|| anyhow!("missing completion shape graphics"))?,
                object_refs,
            )?;
            events = parse_flowchart_named_events(
                fields
                    .get(3)
                    .ok_or_else(|| anyhow!("missing completion events"))?,
                &["OnComplete"],
            )
            .ok_or_else(|| anyhow!("invalid completion events"))?;
            ("Completion", properties)
        }
        4 => {
            let (mut properties, tail) = parse_flowchart_shape_graphics_with_tail(
                fields
                    .get(2)
                    .ok_or_else(|| anyhow!("missing condition shape graphics"))?,
                object_refs,
            )?;
            if tail.len() != 3 || parse_canonical_i64(tail[0]) != Some(3) {
                bail!("invalid condition shape tail");
            }
            properties.true_port_index = Some(
                parse_flowchart_number(tail[1])
                    .ok_or_else(|| anyhow!("invalid condition true port index"))?,
            );
            properties.false_port_index = Some(
                parse_flowchart_number(tail[2])
                    .ok_or_else(|| anyhow!("invalid condition false port index"))?,
            );
            events = parse_flowchart_named_events(
                fields
                    .get(3)
                    .ok_or_else(|| anyhow!("missing condition events"))?,
                &["ConditionCheck"],
            )
            .ok_or_else(|| anyhow!("invalid condition events"))?;
            ("Condition", properties)
        }
        5 => {
            let (mut properties, tail) = parse_flowchart_shape_graphics_with_tail(
                fields
                    .get(2)
                    .ok_or_else(|| anyhow!("missing activity shape graphics"))?,
                object_refs,
            )?;
            if tail.len() != 3 || parse_canonical_i64(tail[0]) != Some(3) {
                bail!("invalid activity shape tail");
            }
            // The two tail numbers are ports, not the group flag: ERP УХ's
            // graphical schemes write `{3,16,1}` on 270 activities whose
            // `<Group>` the platform exports as `false`. `Group` is the
            // activity record's own fourth field, which agrees with the
            // platform on all 353 activities of ERP УХ and Документооборот
            // КОРП.
            parse_flowchart_number(tail[1]).ok_or_else(|| anyhow!("invalid activity tail port"))?;
            parse_flowchart_number(tail[2]).ok_or_else(|| anyhow!("invalid activity tail port"))?;
            if fields.len() != 8 {
                bail!("invalid activity record length {}", fields.len());
            }
            properties.group = parse_1c_bool_field(Some(fields[4]))
                .ok_or_else(|| anyhow!("invalid activity group flag"))?;
            properties.explanation = parse_1c_string(fields[3]);
            properties.task_description = parse_1c_string(fields[7]);
            properties.has_addressing_attributes = true;
            properties.addressing_attributes = parse_flowchart_activity_addressing_attributes(
                fields[6],
                object_refs,
                metadata_object_refs,
                type_index,
                type_index_collisions,
            )
            .ok_or_else(|| anyhow!("invalid activity addressing attributes"))?;
            events = parse_flowchart_activity_events(fields[5])
                .ok_or_else(|| anyhow!("invalid activity events"))?;
            ("Activity", properties)
        }
        6 => {
            let (mut properties, tail) = parse_flowchart_shape_graphics_with_tail(
                fields
                    .get(2)
                    .ok_or_else(|| anyhow!("missing switch shape graphics"))?,
                object_refs,
            )?;
            if tail.len() < 2 || parse_canonical_i64(tail[0]) != Some(2) {
                bail!("invalid switch shape tail");
            }
            let case_count = tail[1]
                .trim()
                .parse::<usize>()
                .map_err(|_| anyhow!("invalid switch case count"))?;
            if tail.len()
                != case_count
                    .checked_mul(2)
                    .and_then(|count| count.checked_add(2))
                    .ok_or_else(|| anyhow!("switch case count overflow"))?
                || fields.len()
                    != case_count
                        .checked_add(5)
                        .ok_or_else(|| anyhow!("switch record length overflow"))?
                || fields[3].trim().parse::<usize>().ok() != Some(case_count)
            {
                bail!("mismatched switch case count");
            }
            let mut cases = Vec::with_capacity(case_count);
            for index in 0..case_count {
                cases.push(FlowchartCase {
                    name: parse_1c_string(fields[4 + index])
                        .ok_or_else(|| anyhow!("invalid switch case name"))?,
                    description: parse_flowchart_localized(tail[2 + index * 2])
                        .ok_or_else(|| anyhow!("invalid switch case description"))?,
                    back_color: parse_flowchart_color(tail[3 + index * 2], object_refs)
                        .ok_or_else(|| anyhow!("invalid switch case color"))?,
                });
            }
            properties.cases = cases;
            events = parse_flowchart_named_events(fields[4 + case_count], &["SwitchProcessing"])
                .ok_or_else(|| anyhow!("invalid switch events"))?;
            ("Switch", properties)
        }
        7 => (
            "Split",
            parse_flowchart_shape_graphics(
                fields
                    .get(2)
                    .ok_or_else(|| anyhow!("missing split shape graphics"))?,
                object_refs,
            )?,
        ),
        8 => (
            "Join",
            parse_flowchart_shape_graphics(
                fields
                    .get(2)
                    .ok_or_else(|| anyhow!("missing join shape graphics"))?,
                object_refs,
            )?,
        ),
        9 => {
            let properties = parse_flowchart_shape_graphics(
                fields
                    .get(2)
                    .ok_or_else(|| anyhow!("missing processing shape graphics"))?,
                object_refs,
            )?;
            events = parse_flowchart_named_events(
                fields
                    .get(3)
                    .ok_or_else(|| anyhow!("missing processing events"))?,
                &["Processing"],
            )
            .ok_or_else(|| anyhow!("invalid processing events"))?;
            ("Processing", properties)
        }
        10 => {
            let (mut properties, tail) = parse_flowchart_shape_graphics_with_tail(
                fields
                    .get(2)
                    .ok_or_else(|| anyhow!("missing subprocess shape graphics"))?,
                object_refs,
            )?;
            if tail.len() != 1 || parse_canonical_i64(tail[0]) != Some(1) || fields.len() != 6 {
                bail!("invalid subprocess record");
            }
            // The zero UUID is the empty subprocess the platform still writes
            // as `<Subprocess/>` (Документооборот КОРП,
            // `BusinessProcesses/КомплексныйПроцесс`); a non-zero UUID that
            // resolves to no object refuses the scheme rather than silently
            // dropping the reference.
            properties.subprocess = match parse_non_zero_uuid(fields[4].trim()) {
                Some(uuid) => Some(
                    object_refs
                        .get(&uuid)
                        .ok_or_else(|| anyhow!("unresolved subprocess reference {uuid}"))?
                        .clone(),
                ),
                None => {
                    if !is_uuid_text(fields[4].trim()) {
                        bail!("invalid subprocess reference");
                    }
                    Some(String::new())
                }
            };
            properties.task_description = parse_1c_string(fields[5]);
            events = parse_flowchart_named_events(
                fields[3],
                &[
                    "BeforeCreateTasks",
                    "OnCreateTask",
                    "OnCreateSubBusinessProcesses",
                    "OnExecute",
                    "BeforeExecute",
                    "BeforeCreateSubBusinessProcesses",
                ],
            )
            .ok_or_else(|| anyhow!("invalid subprocess events"))?;
            ("SubBusinessProcess", properties)
        }
        other => bail!("unsupported flowchart item kind {other}"),
    };

    Ok(FlowchartItem {
        tag,
        id: base.id,
        uuid: base.uuid,
        name: base.name,
        title: base.title,
        tab_order: base.tab_order,
        properties,
        events,
    })
}

/// Does an item of this code nest its base tuple one level deeper inside the
/// record head, carrying the item's UUID alongside it? Such a head reads as
/// `{{..base..},_,uuid}`; for every other code the head *is* the base tuple
/// and there is no UUID. Both the UUID read and the descent to the base tuple
/// ask this one predicate, so the two can never disagree about a code.
fn flowchart_code_has_nested_head(code: &str) -> bool {
    matches!(code, "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "10")
}

fn parse_flowchart_base(code: &str, body: &str) -> Option<FlowchartBase> {
    let fields = split_1c_braced_fields(body, 0)?;
    let head = split_1c_braced_fields(fields.first()?, 0)?;
    let nested_head = flowchart_code_has_nested_head(code);
    let uuid = if nested_head {
        head.get(2).map(|value| value.trim().to_string())
    } else {
        None
    }
    .filter(|value| is_uuid_text(value));
    let base_fields = if nested_head {
        split_1c_braced_fields(head.first()?, 0)?
    } else {
        head
    };
    let id = base_fields.get(1)?.trim().to_string();
    let title = parse_flowchart_title(base_fields.get(2)?);
    let name = parse_1c_string(base_fields.get(3)?)?;
    let tab_order = base_fields.get(4)?.trim().to_string();

    Some(FlowchartBase {
        id,
        uuid,
        name,
        title,
        tab_order,
    })
}

fn flowchart_item_properties(style: FlowchartItemStyle) -> FlowchartItemProperties {
    FlowchartItemProperties {
        style,
        location: None,
        pivot_points: Vec::new(),
        manually_moved_segments: Vec::new(),
        from: None,
        to: None,
        decorative_line: false,
        line: None,
        border: None,
        picture: FlowchartPicture::Empty,
        picture_size: "AutoSize",
        shape: None,
        text_location: "FirstSegment",
        begin_arrow: "None",
        end_arrow: "None",
        explanation: None,
        task_description: None,
        group: false,
        has_addressing_attributes: false,
        addressing_attributes: Vec::new(),
        cases: Vec::new(),
        subprocess: None,
        true_port_index: None,
        false_port_index: None,
    }
}

fn parse_flowchart_item_style(
    text: &str,
    object_refs: &BTreeMap<String, String>,
) -> Result<FlowchartItemStyle> {
    use ibcmd_schema::graphical_scheme as layout;
    let fields =
        split_1c_braced_fields(text, 0).ok_or_else(|| anyhow!("invalid flowchart style tuple"))?;
    let version = fields
        .first()
        .and_then(|value| parse_canonical_i64(value))
        .ok_or_else(|| anyhow!("invalid flowchart style version"))?;
    match (version, fields.len()) {
        (layout::STYLE_LEGACY_VERSION, layout::STYLE_LEGACY_FIELDS) => {}
        (layout::STYLE_VERSION, layout::STYLE_FIELDS) => {
            let reserved = fields[layout::STYLE_RESERVED].trim();
            if parse_canonical_i64(reserved) != Some(layout::STYLE_RESERVED_VALUE) {
                bail!("unsupported flowchart style reserved value {reserved}");
            }
        }
        (other, len) => {
            bail!("unsupported flowchart style version {other} with {len} fields");
        }
    }
    let horizontal_align = parse_canonical_i64(fields[6])
        .and_then(layout::horizontal_align_name)
        .ok_or_else(|| {
            anyhow!(
                "unsupported flowchart horizontal align {}",
                fields[6].trim()
            )
        })?;
    let vertical_align =
        ibcmd_metadata_model::metadata_model::bodies_flowchart::vertical_align_name(
            fields[7].trim(),
        )
        .ok_or_else(|| anyhow!("unsupported flowchart vertical align {}", fields[7].trim()))?;
    let picture_location = parse_canonical_i64(fields[8])
        .and_then(layout::picture_location_name)
        .ok_or_else(|| {
            anyhow!(
                "unsupported flowchart picture location {}",
                fields[8].trim()
            )
        })?;
    Ok(FlowchartItemStyle {
        back_color: parse_flowchart_color(fields[1], object_refs)
            .ok_or_else(|| anyhow!("invalid flowchart style back color"))?,
        line_color: parse_flowchart_color(fields[2], object_refs)
            .ok_or_else(|| anyhow!("invalid flowchart style line color"))?,
        text_color: parse_flowchart_color(fields[3], object_refs)
            .ok_or_else(|| anyhow!("invalid flowchart style text color"))?,
        font: parse_flowchart_font_tuple(fields[4])
            .ok_or_else(|| anyhow!("invalid flowchart style font"))?,
        tooltip: parse_flowchart_localized(fields[5])
            .ok_or_else(|| anyhow!("invalid flowchart style tooltip"))?,
        horizontal_align,
        vertical_align,
        picture_location,
        group_number: fields[layout::STYLE_GROUP_NUMBER]
            .trim()
            .parse()
            .map_err(|_| {
                anyhow!(
                    "invalid flowchart style group number {}",
                    fields[layout::STYLE_GROUP_NUMBER].trim()
                )
            })?,
        z_order: parse_flowchart_number(fields[9])
            .ok_or_else(|| anyhow!("invalid flowchart style z-order"))?,
        hyperlink: parse_1c_bool_field(Some(fields[10]))
            .ok_or_else(|| anyhow!("invalid flowchart style hyperlink flag"))?,
        transparent: parse_1c_bool_field(Some(fields[11]))
            .ok_or_else(|| anyhow!("invalid flowchart style transparent flag"))?,
    })
}

/// The `PictureSize` slot, shared by shape and decoration geometry.
fn parse_flowchart_picture_size(value: &str) -> Option<&'static str> {
    match value.trim() {
        "0" => Some("RealSize"),
        "2" => Some("Proportionally"),
        "4" => Some("AutoSize"),
        _ => None,
    }
}

/// The picture slot: `{4, kind, ...}` or legacy empty `{3, 0, {0}, "", -1, -1, 1, 0}`.
/// Kind `0` is the empty picture the platform writes as an empty element; kind `1`
/// names a standard platform picture by UUID; kind `3` carries the image inline as
/// base64 and is published beside the scheme as `Items/<item>/Picture.<ext>`.
/// Any other kind, version, or length refuses the whole scheme rather than dropping the picture.
fn parse_flowchart_picture(
    text: &str,
    object_refs: &BTreeMap<String, String>,
) -> Result<FlowchartPicture> {
    use ibcmd_schema::graphical_scheme as layout;
    let fields = split_1c_braced_fields(text, 0)
        .ok_or_else(|| anyhow!("invalid flowchart picture tuple"))?;
    let version = fields
        .first()
        .and_then(|value| parse_canonical_i64(value))
        .ok_or_else(|| anyhow!("invalid flowchart picture version"))?;
    let kind = fields
        .get(1)
        .and_then(|value| parse_canonical_i64(value))
        .ok_or_else(|| anyhow!("invalid flowchart picture kind"))?;
    let common_header_ok = fields.len() >= layout::PICTURE_LEGACY_EMPTY_FIELDS
        && fields[3].trim() == layout::EMPTY_QUOTED_STRING
        && parse_canonical_i64(fields[4]) == Some(-1)
        && parse_canonical_i64(fields[5]) == Some(-1);
    if !common_header_ok {
        bail!(
            "unsupported flowchart picture header (version {version}, kind {kind}, {} fields)",
            fields.len()
        );
    }
    match kind {
        layout::EMPTY_PICTURE_KIND => {
            let mask = split_1c_braced_fields(fields[2], 0)
                .ok_or_else(|| anyhow!("invalid empty flowchart picture mask"))?;
            let mask_ok = mask.len() == 1 && parse_canonical_i64(mask[0]) == Some(0);
            let flags_ok = parse_canonical_i64(fields[6]) == Some(1)
                && parse_canonical_i64(fields[7]) == Some(0);
            let version_ok = match (version, fields.len()) {
                (layout::PICTURE_LEGACY_VERSION, layout::PICTURE_LEGACY_EMPTY_FIELDS) => true,
                (layout::PICTURE_RECORD_VERSION, layout::PICTURE_EMPTY_FIELDS) => {
                    fields[8].trim() == layout::EMPTY_QUOTED_STRING
                }
                _ => false,
            };
            if !mask_ok || !flags_ok || !version_ok {
                bail!(
                    "unsupported empty flowchart picture version {version} with {} fields",
                    fields.len()
                );
            }
            Ok(FlowchartPicture::Empty)
        }
        layout::REF_PICTURE_KIND => {
            if version != layout::PICTURE_RECORD_VERSION
                || fields.len() != layout::PICTURE_REF_FIELDS
                || parse_canonical_i64(fields[7]) != Some(0)
                || fields[8].trim() != layout::EMPTY_QUOTED_STRING
            {
                bail!(
                    "unsupported reference flowchart picture version {version} with {} fields",
                    fields.len()
                );
            }
            let payload = split_1c_braced_fields(fields[2], 0)
                .ok_or_else(|| anyhow!("invalid reference flowchart picture payload"))?;
            let [mask, uuid] = payload.as_slice() else {
                bail!("invalid reference flowchart picture payload");
            };
            if parse_canonical_i64(mask) != Some(0) {
                bail!("invalid reference flowchart picture payload");
            }
            Ok(FlowchartPicture::Ref {
                reference: resolve_picture_reference(uuid.trim(), object_refs)
                    .ok_or_else(|| anyhow!("unknown flowchart picture {uuid}"))?,
                load_transparent: parse_1c_bool_field(Some(fields[6]))
                    .ok_or_else(|| anyhow!("invalid flowchart picture transparency flag"))?,
            })
        }
        layout::INLINE_PICTURE_KIND => {
            let mask = split_1c_braced_fields(fields[2], 0)
                .ok_or_else(|| anyhow!("invalid inline flowchart picture mask"))?;
            if version != layout::PICTURE_RECORD_VERSION
                || fields.len() != layout::PICTURE_INLINE_FIELDS
                || mask.len() != 1
                || parse_canonical_i64(mask[0]) != Some(0)
                || parse_canonical_i64(fields[8]) != Some(0)
                || fields[9].trim() != layout::EMPTY_QUOTED_STRING
            {
                bail!(
                    "unsupported inline flowchart picture version {version} with {} fields",
                    fields.len()
                );
            }
            let mut payload = fields[7].trim();
            let mut inner = split_1c_braced_fields(payload, 0)
                .ok_or_else(|| anyhow!("invalid inline flowchart picture payload"))?;
            while inner.len() == 1 && inner[0].trim_start().starts_with('{') {
                payload = inner[0].trim();
                inner = split_1c_braced_fields(payload, 0)
                    .ok_or_else(|| anyhow!("invalid nested inline flowchart picture payload"))?;
            }
            if inner.len() != 1 {
                bail!("invalid inline flowchart picture wrapper");
            }
            let encoded = inner[0]
                .trim()
                .strip_prefix(ibcmd_schema::business_task::BASE64_MARKER)
                .ok_or_else(|| anyhow!("missing inline flowchart picture base64 prefix"))?;
            let data = ibcmd_1c_text::decode_base64_mime_lenient(encoded)
                .ok_or_else(|| anyhow!("invalid inline flowchart picture base64"))?;
            let ext = flowchart_picture_extension(&data)
                .ok_or_else(|| anyhow!("unsupported inline flowchart picture format"))?;
            Ok(FlowchartPicture::Embedded {
                file_name: format!("Picture.{ext}"),
                data,
                load_transparent: parse_1c_bool_field(Some(fields[6]))
                    .ok_or_else(|| anyhow!("invalid flowchart picture transparency flag"))?,
            })
        }
        other => bail!(
            "unsupported flowchart picture kind {other} (version {version}, {} fields)",
            fields.len()
        ),
    }
}

/// The sidecar file name the platform gives an inline picture follows the
/// image's own format, not the item: PNG, JPEG and BMP are the three formats
/// the ERP УХ corpus carries.
fn flowchart_picture_extension(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if data.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else if data.starts_with(b"BM") {
        Some("bmp")
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        Some("gif")
    } else {
        None
    }
}

/// A `{4, 0, {0}, style, width, gap, uuid, 0}` record. Both the connection
/// line's own line and a shape item's border are this record; the border was
/// pinned to `Solid`/`1`/`false` while `BusinessProcess.Flowchart` was the
/// only evidence, and ERP УХ's graphical schemes carry `None` borders and
/// width-3 lines.
fn parse_flowchart_line_record(text: &str) -> Option<FlowchartLineRecord> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.len() != 8
        || fields.first()?.trim() != "4"
        || fields.get(1)?.trim() != "0"
        || fields.get(7)?.trim() != "0"
    {
        return None;
    }
    Some(FlowchartLineRecord {
        style: match fields.get(3)?.trim() {
            "0" => "None",
            "1" => "Solid",
            "2" => "Dashed",
            "3" => "Dotted",
            _ => return None,
        },
        width: parse_flowchart_number(fields.get(4)?)?,
        gap: parse_1c_bool_field(Some(fields.get(5)?))?,
    })
}

/// Shape geometry: `{style, 5, left, top, right, bottom, n, points..., 4,
/// picture, border}` wrapped as `{{geometry, tail...}}`; the tail is the
/// item kind's own record and is handed back to the caller.
fn parse_flowchart_shape_graphics_with_tail<'a>(
    text: &'a str,
    object_refs: &BTreeMap<String, String>,
) -> Result<(FlowchartItemProperties, Vec<&'a str>)> {
    let outer = split_1c_braced_fields(text, 0)
        .ok_or_else(|| anyhow!("invalid flowchart shape wrapper"))?;
    if outer.len() != 1 {
        bail!("invalid flowchart shape wrapper length {}", outer.len());
    }
    let wrapper = split_1c_braced_fields(outer[0], 0)
        .ok_or_else(|| anyhow!("invalid flowchart shape inner wrapper"))?;
    let geometry = split_1c_braced_fields(
        wrapper
            .first()
            .ok_or_else(|| anyhow!("missing flowchart shape geometry"))?,
        0,
    )
    .ok_or_else(|| anyhow!("invalid flowchart shape geometry"))?;
    if geometry.get(1).and_then(|value| parse_canonical_i64(value))
        != Some(ibcmd_schema::business_task::SHAPE_GEOMETRY_VERSION)
    {
        bail!("unsupported flowchart shape geometry version");
    }
    let style = parse_flowchart_item_style(geometry[0], object_refs)?;
    let mut properties = flowchart_item_properties(style);
    properties.location = Some(FlowchartLocation {
        left: parse_flowchart_number(
            geometry
                .get(2)
                .ok_or_else(|| anyhow!("missing shape left coordinate"))?,
        )
        .ok_or_else(|| anyhow!("invalid shape left coordinate"))?,
        top: parse_flowchart_number(
            geometry
                .get(3)
                .ok_or_else(|| anyhow!("missing shape top coordinate"))?,
        )
        .ok_or_else(|| anyhow!("invalid shape top coordinate"))?,
        right: parse_flowchart_number(
            geometry
                .get(4)
                .ok_or_else(|| anyhow!("missing shape right coordinate"))?,
        )
        .ok_or_else(|| anyhow!("invalid shape right coordinate"))?,
        bottom: parse_flowchart_number(
            geometry
                .get(5)
                .ok_or_else(|| anyhow!("missing shape bottom coordinate"))?,
        )
        .ok_or_else(|| anyhow!("invalid shape bottom coordinate"))?,
    });
    let point_count = geometry
        .get(6)
        .and_then(|value| value.trim().parse::<usize>().ok())
        .ok_or_else(|| anyhow!("invalid shape outline point count"))?;
    let rest = point_count
        .checked_mul(2)
        .and_then(|count| count.checked_add(7))
        .ok_or_else(|| anyhow!("shape outline point count overflow"))?;
    if rest.checked_add(3) != Some(geometry.len()) {
        bail!(
            "shape outline point count {point_count} does not match {} geometry fields",
            geometry.len()
        );
    }
    properties.picture_size = parse_flowchart_picture_size(geometry[rest]).ok_or_else(|| {
        anyhow!(
            "unsupported flowchart picture size {}",
            geometry[rest].trim()
        )
    })?;
    properties.picture = parse_flowchart_picture(geometry[rest + 1], object_refs)?;
    properties.border = Some(
        parse_flowchart_line_record(geometry[rest + 2])
            .ok_or_else(|| anyhow!("invalid flowchart shape border"))?,
    );
    Ok((properties, wrapper[1..].to_vec()))
}

fn parse_flowchart_shape_graphics(
    text: &str,
    object_refs: &BTreeMap<String, String>,
) -> Result<FlowchartItemProperties> {
    let (properties, tail) = parse_flowchart_shape_graphics_with_tail(text, object_refs)?;
    if tail.len() == 1 && parse_canonical_i64(tail[0]) == Some(1) {
        Ok(properties)
    } else {
        bail!("invalid flowchart shape tail")
    }
}

/// Decoration geometry: `{{style, 6, left, top, right, bottom, picture size,
/// picture, flag, shape, flip, angle}}`. `Shape` was pinned to the document
/// figure while the only evidence was `BusinessProcess.Flowchart`; ERP УХ's
/// graphical schemes carry three more figures and 1 453 shapeless
/// decorations. Flip and rotation stay pinned -- nothing in either corpus
/// varies them, so a scheme that does refuses rather than losing them.
fn parse_flowchart_decoration_graphics(
    text: &str,
    object_refs: &BTreeMap<String, String>,
) -> Result<FlowchartItemProperties> {
    let outer = split_1c_braced_fields(text, 0)
        .ok_or_else(|| anyhow!("invalid flowchart decoration wrapper"))?;
    if outer.len() != 1 {
        bail!(
            "invalid flowchart decoration wrapper length {}",
            outer.len()
        );
    }
    let geometry = split_1c_braced_fields(outer[0], 0)
        .ok_or_else(|| anyhow!("invalid flowchart decoration geometry"))?;
    if geometry.len() != 12
        || parse_canonical_i64(geometry[1])
            != Some(ibcmd_schema::graphical_scheme::DECORATION_GEOMETRY_VERSION)
        || !matches!(parse_canonical_i64(geometry[8]), Some(0 | 1))
        || parse_canonical_i64(geometry[10]) != Some(0)
        || parse_canonical_i64(geometry[11]) != Some(0)
    {
        bail!("invalid flowchart decoration geometry framing");
    }
    let style = parse_flowchart_item_style(geometry[0], object_refs)?;
    let mut properties = flowchart_item_properties(style);
    properties.location = Some(FlowchartLocation {
        left: parse_flowchart_number(geometry[2])
            .ok_or_else(|| anyhow!("invalid decoration left coordinate"))?,
        top: parse_flowchart_number(geometry[3])
            .ok_or_else(|| anyhow!("invalid decoration top coordinate"))?,
        right: parse_flowchart_number(geometry[4])
            .ok_or_else(|| anyhow!("invalid decoration right coordinate"))?,
        bottom: parse_flowchart_number(geometry[5])
            .ok_or_else(|| anyhow!("invalid decoration bottom coordinate"))?,
    });
    properties.picture_size = parse_flowchart_picture_size(geometry[6])
        .ok_or_else(|| anyhow!("unsupported decoration picture size {}", geometry[6].trim()))?;
    properties.picture = parse_flowchart_picture(geometry[7], object_refs)?;
    properties.shape = Some(
        ibcmd_metadata_model::metadata_model::bodies_flowchart::decoration_shape_name(
            geometry[9].trim(),
        )
        .ok_or_else(|| anyhow!("unsupported decoration shape {}", geometry[9].trim()))?,
    );
    Ok(properties)
}

/// Line geometry: `{{style, 6, n, points..., line, text_location, from_port,
/// to_port, m, segments..., begin_arrow, end_arrow}}` where each manually
/// moved segment is `x1, y1, x2, y2, index`.
fn parse_flowchart_line_graphics(
    text: &str,
    object_refs: &BTreeMap<String, String>,
) -> Result<FlowchartItemProperties> {
    let outer =
        split_1c_braced_fields(text, 0).ok_or_else(|| anyhow!("invalid flowchart line wrapper"))?;
    if outer.len() != 1 {
        bail!("invalid flowchart line wrapper length {}", outer.len());
    }
    let geometry = split_1c_braced_fields(outer[0], 0)
        .ok_or_else(|| anyhow!("invalid flowchart line geometry"))?;
    if geometry.get(1).and_then(|value| parse_canonical_i64(value))
        != Some(ibcmd_schema::business_task::LINE_GEOMETRY_VERSION)
    {
        bail!("unsupported flowchart line geometry version");
    }
    let style = parse_flowchart_item_style(geometry[0], object_refs)?;
    let mut properties = flowchart_item_properties(style);
    let point_count = geometry
        .get(2)
        .and_then(|value| value.trim().parse::<usize>().ok())
        .ok_or_else(|| anyhow!("invalid flowchart line pivot point count"))?;
    let mut points = Vec::with_capacity(point_count);
    let mut index = 3usize;
    for _ in 0..point_count {
        points.push(FlowchartPoint {
            x: parse_flowchart_number(
                geometry
                    .get(index)
                    .ok_or_else(|| anyhow!("missing line pivot x"))?,
            )
            .ok_or_else(|| anyhow!("invalid line pivot x"))?,
            y: parse_flowchart_number(
                geometry
                    .get(index + 1)
                    .ok_or_else(|| anyhow!("missing line pivot y"))?,
            )
            .ok_or_else(|| anyhow!("invalid line pivot y"))?,
        });
        index += 2;
    }
    properties.pivot_points = points;
    properties.line = Some(
        parse_flowchart_line_record(
            geometry
                .get(index)
                .ok_or_else(|| anyhow!("missing line record"))?,
        )
        .ok_or_else(|| anyhow!("invalid line record"))?,
    );
    properties.text_location = geometry
        .get(index + 1)
        .and_then(|value| parse_canonical_i64(value))
        .and_then(ibcmd_schema::graphical_scheme::text_location_name)
        .ok_or_else(|| anyhow!("unsupported flowchart line text location"))?;
    properties.from = Some(FlowchartConnectionEnd {
        item: String::new(),
        port_index: parse_flowchart_number(
            geometry
                .get(index + 2)
                .ok_or_else(|| anyhow!("missing line source port"))?,
        )
        .ok_or_else(|| anyhow!("invalid line source port"))?,
    });
    properties.to = Some(FlowchartConnectionEnd {
        item: String::new(),
        port_index: parse_flowchart_number(
            geometry
                .get(index + 3)
                .ok_or_else(|| anyhow!("missing line target port"))?,
        )
        .ok_or_else(|| anyhow!("invalid line target port"))?,
    });
    let segment_count = geometry
        .get(index + 4)
        .and_then(|value| value.trim().parse::<usize>().ok())
        .ok_or_else(|| anyhow!("invalid flowchart line segment count"))?;
    index += 5;
    let mut segments = Vec::with_capacity(segment_count);
    for _ in 0..segment_count {
        segments.push(FlowchartSegment {
            start: FlowchartPoint {
                x: parse_flowchart_number(
                    geometry
                        .get(index)
                        .ok_or_else(|| anyhow!("missing segment start x"))?,
                )
                .ok_or_else(|| anyhow!("invalid segment start x"))?,
                y: parse_flowchart_number(
                    geometry
                        .get(index + 1)
                        .ok_or_else(|| anyhow!("missing segment start y"))?,
                )
                .ok_or_else(|| anyhow!("invalid segment start y"))?,
            },
            end: FlowchartPoint {
                x: parse_flowchart_number(
                    geometry
                        .get(index + 2)
                        .ok_or_else(|| anyhow!("missing segment end x"))?,
                )
                .ok_or_else(|| anyhow!("invalid segment end x"))?,
                y: parse_flowchart_number(
                    geometry
                        .get(index + 3)
                        .ok_or_else(|| anyhow!("missing segment end y"))?,
                )
                .ok_or_else(|| anyhow!("invalid segment end y"))?,
            },
            index: parse_flowchart_number(
                geometry
                    .get(index + 4)
                    .ok_or_else(|| anyhow!("missing segment index"))?,
            )
            .ok_or_else(|| anyhow!("invalid segment index"))?,
        });
        index += 5;
    }
    properties.manually_moved_segments = segments;
    if geometry.len() != index + 2 {
        bail!("invalid flowchart line trailing arrow count");
    }
    properties.begin_arrow = parse_flowchart_arrow(geometry[index])
        .ok_or_else(|| anyhow!("unsupported begin arrow {}", geometry[index].trim()))?;
    properties.end_arrow = parse_flowchart_arrow(geometry[index + 1])
        .ok_or_else(|| anyhow!("unsupported end arrow {}", geometry[index + 1].trim()))?;
    Ok(properties)
}

fn parse_flowchart_arrow(value: &str) -> Option<&'static str> {
    match value.trim() {
        "0" => Some("None"),
        "1" => Some("Filled"),
        "2" => Some("Blank"),
        _ => None,
    }
}

impl Default for FlowchartFont {
    fn default() -> Self {
        Self {
            reference: "sys:DefaultGUIFont".to_string(),
            kind: "WindowsFont",
            height: None,
            bold: None,
            italic: None,
            underline: None,
            strikeout: None,
            scale: None,
        }
    }
}

/// Font tuple `{7, kind, ...}`: kind 1 is the system default GUI font, kind
/// 2 a style item with member fields, kind 3 the automatic font, which is
/// written with no reference at all.
fn parse_flowchart_font_tuple(text: &str) -> Option<FlowchartFont> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.first()?.trim() != "7" {
        return None;
    }
    let kind = fields.get(1).map(|field| field.trim()).unwrap_or("1");
    let (reference, kind_xml) = match kind {
        "1" => {
            if split_1c_braced_fields(fields.get(3)?, 0)? != vec!["0"] {
                return None;
            }
            ("sys:DefaultGUIFont".to_string(), "WindowsFont")
        }
        "2" => {
            let reference = split_1c_braced_fields(fields.get(3)?, 0)?
                .first()
                .and_then(|code| code.trim().parse::<i32>().ok())
                .and_then(style_item::font_by_code)
                .map(|item| format!("style:{}", item.name))?;
            (reference, "StyleItem")
        }
        "3" => {
            if fields.len() != 5
                || fields.get(2)?.trim() != "0"
                || fields.get(3)?.trim() != "1"
                || fields.get(4)?.trim() != "100"
            {
                return None;
            }
            return Some(FlowchartFont {
                reference: String::new(),
                kind: "AutoFont",
                ..FlowchartFont::default()
            });
        }
        _ => return None,
    };
    let mask = fields.get(2)?.trim().parse::<u32>().ok()?;
    // Only the five member bits below are evidenced; any other bit is a
    // member layout nothing in the corpus describes, so the font refuses.
    if mask & !0b11_1110 != 0 {
        return None;
    }
    let mut index = 4usize;
    let mut member = |bit: u32| -> Option<Option<&str>> {
        if mask & bit == 0 {
            return Some(None);
        }
        let value = fields.get(index)?.trim();
        index += 1;
        Some(Some(value))
    };
    let height = member(2)?;
    let weight = member(4)?;
    let italic = member(8)?;
    let underline = member(16)?;
    let strikeout = member(32)?;
    if fields.len() != index + 2 || fields.get(index)?.trim() != "1" {
        return None;
    }
    let scale = fields.get(index + 1)?.trim();
    let scale = (scale != "100").then(|| scale.to_string());
    let flag = |value: Option<&str>| -> Option<Option<bool>> {
        match value {
            None => Some(None),
            Some(raw) => parse_1c_bool_flag(raw).map(Some),
        }
    };
    Some(FlowchartFont {
        reference,
        kind: kind_xml,
        height: font_height_xml(height),
        bold: match weight {
            None => None,
            Some(raw) => Some(raw.parse::<i32>().ok()? >= 700),
        },
        italic: flag(italic)?,
        underline: flag(underline)?,
        strikeout: flag(strikeout)?,
        scale,
    })
}

/// Localized value `{1, count, {lang, content}...}` used by titles and
/// tooltips alike.
fn parse_flowchart_localized(text: &str) -> Option<Vec<(String, String)>> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.first()?.trim() != "1" {
        return None;
    }
    let count = fields.get(1)?.trim().parse::<usize>().ok()?;
    if fields.len() != count.checked_add(2)? {
        return None;
    }
    fields[2..]
        .iter()
        .map(|field| {
            let pair = split_1c_braced_fields(field, 0)?;
            if pair.len() != 2 {
                return None;
            }
            Some((
                parse_1c_string(pair.first()?)?,
                parse_1c_string(pair.get(1)?)?,
            ))
        })
        .collect()
}

fn parse_flowchart_activity_events(text: &str) -> Option<Vec<FlowchartEvent>> {
    let handlers = parse_flowchart_event_handlers(text)?;
    Some(vec![
        FlowchartEvent {
            name: "InteractiveActivationProcessing",
            handler: None,
        },
        FlowchartEvent {
            name: "BeforeCreateTasks",
            handler: handlers.get(&1).cloned(),
        },
        FlowchartEvent {
            name: "OnCreateTask",
            handler: handlers.get(&2).cloned(),
        },
        FlowchartEvent {
            name: "OnExecute",
            handler: handlers.get(&3).cloned(),
        },
        FlowchartEvent {
            name: "CheckExecutionProcessing",
            handler: handlers.get(&4).cloned(),
        },
        FlowchartEvent {
            name: "BeforeExecute",
            handler: handlers.get(&5).cloned(),
        },
        FlowchartEvent {
            name: "BeforeExecuteInteractively",
            handler: handlers.get(&6).cloned(),
        },
    ])
}

/// The activity's addressing-attribute collection `{count, {ref, value}...}`.
/// The count is declared, not fixed: ERP УХ writes four, Документооборот КОРП
/// two, and the graphical-scheme templates of both write zero -- which the
/// platform still exports as an empty `<AddressingAttributes/>` element.
fn parse_flowchart_activity_addressing_attributes(
    text: &str,
    object_refs: &BTreeMap<String, String>,
    metadata_object_refs: &BTreeMap<String, String>,
    type_index: &BTreeMap<String, String>,
    type_index_collisions: &BTreeSet<String>,
) -> Option<Vec<FlowchartAddressingAttribute>> {
    let collection = split_1c_braced_fields(text, 0)?;
    let declared = collection.first()?.trim().parse::<usize>().ok()?;
    if collection.len() != declared.checked_add(1)? {
        return None;
    }

    let mut owner = None::<String>;
    let mut references = BTreeSet::new();
    let mut attributes = Vec::with_capacity(4);
    for raw_member in &collection[1..] {
        let member = split_1c_braced_fields(raw_member, 0)?;
        if member.len() != 2 {
            return None;
        }
        let reference_uuid = parse_uuid_field(member.first()?.trim())?;
        let value = parse_flowchart_addressing_attribute_value(
            member.get(1)?,
            metadata_object_refs,
            type_index,
            type_index_collisions,
        )?;
        let Some(reference) = object_refs.get(&reference_uuid).cloned() else {
            continue;
        };
        let reference_owner = flowchart_task_addressing_attribute_owner(&reference)?;
        if owner
            .as_ref()
            .is_some_and(|expected| expected != reference_owner)
        {
            return None;
        }
        owner.get_or_insert_with(|| reference_owner.to_string());
        if !references.insert(reference.clone()) {
            return None;
        }
        attributes.push(FlowchartAddressingAttribute { reference, value });
    }
    if declared > 0 && attributes.is_empty() {
        return None;
    }
    attributes.sort_by(|left, right| left.reference.cmp(&right.reference));
    Some(attributes)
}

/// Puts every activity's addressing attributes in the order the task declares
/// them, which is the order the platform publishes. The parse sorts them by
/// name, which matched the Russian configurations of the stand and not ERP WE
/// English (`Task.PerformerTask`: `AdditionalAddressingObject`, `Performer`,
/// `MainAddressingObject`, `PerformerRole`, as in `Tasks/PerformerTask.xml`).
/// Any addressing attribute declared on the task but omitted from the
/// activity's stored collection (for instance after a stale UUID entry is
/// skipped) is materialized with `Nil`, matching Configurator's XML export.
/// The declaration order is where each attribute's uuid stands in the task's
/// own metadata row; a task or attribute the rows do not place keeps the
/// name order.
#[expect(private_interfaces, reason = "moved verbatim in #559; cleanup later")]
pub(super) fn order_flowchart_addressing_attributes(
    flowchart: &mut BusinessProcessFlowchart,
    object_refs: &BTreeMap<String, String>,
    texts: &BTreeMap<&str, &MetadataTextRow>,
) {
    let uuid_of = |reference: &str| {
        object_refs
            .iter()
            .find(|(_, name)| name.as_str() == reference)
            .map(|(uuid, _)| uuid.clone())
    };
    for item in &mut flowchart.items {
        let attributes = &mut item.properties.addressing_attributes;
        let Some(owner) = attributes
            .first()
            .and_then(|attribute| flowchart_task_addressing_attribute_owner(&attribute.reference))
            .map(str::to_string)
        else {
            continue;
        };
        let mut existing: BTreeSet<String> = attributes
            .iter()
            .map(|attribute| attribute.reference.clone())
            .collect();
        for reference in object_refs.values() {
            if flowchart_task_addressing_attribute_owner(reference) == Some(owner.as_str())
                && existing.insert(reference.clone())
            {
                attributes.push(FlowchartAddressingAttribute {
                    reference: reference.clone(),
                    value: FlowchartAddressingAttributeValue::Nil,
                });
            }
        }
        attributes.sort_by(|left, right| left.reference.cmp(&right.reference));
        let Some(text) = uuid_of(&format!("Task.{owner}"))
            .and_then(|uuid| texts.get(uuid.as_str()).map(|row| row.text.as_str()))
        else {
            continue;
        };
        // A reference in the task's properties can precede its declaration.
        // Use the same header identities as the object reference index.
        let mut declared = BTreeMap::new();
        for (identity, uuid) in metadata_header_identities(text) {
            if let Some(reference) = object_refs.get(uuid) {
                declared.entry(reference).or_insert(identity.start);
            }
        }
        let positions = attributes
            .iter()
            .map(|attribute| declared.get(&attribute.reference).copied())
            .collect::<Option<Vec<_>>>();
        let Some(positions) = positions else {
            continue;
        };
        let mut indexed = std::mem::take(attributes)
            .into_iter()
            .zip(positions)
            .collect::<Vec<_>>();
        indexed.sort_by_key(|(_, position)| *position);
        *attributes = indexed
            .into_iter()
            .map(|(attribute, _)| attribute)
            .collect();
    }
}

fn flowchart_task_addressing_attribute_owner(reference: &str) -> Option<&str> {
    let parts = reference.split('.').collect::<Vec<_>>();
    match parts.as_slice() {
        ["Task", owner, "AddressingAttribute", child] if !owner.is_empty() && !child.is_empty() => {
            Some(owner)
        }
        _ => None,
    }
}

fn parse_flowchart_addressing_attribute_value(
    value: &str,
    metadata_object_refs: &BTreeMap<String, String>,
    type_index: &BTreeMap<String, String>,
    type_index_collisions: &BTreeSet<String>,
) -> Option<FlowchartAddressingAttributeValue> {
    let fields = split_1c_braced_fields(value, 0)?;
    if fields.len() == 1 && fields.first()?.trim() == r#""U""# {
        return Some(FlowchartAddressingAttributeValue::Nil);
    }
    if fields.len() == 2
        && ibcmd_schema::graphical_scheme::is_addressing_attribute_string_marker(
            fields.first()?.trim(),
        )
    {
        let raw = fields.get(1)?.trim();
        let (decoded, consumed) = parse_1c_quoted_string_with_len(raw)?;
        return (consumed == raw.len())
            .then_some(FlowchartAddressingAttributeValue::String(decoded));
    }
    if let Some((_, value_uuid)) = parse_information_register_design_time_ref_ids(value)
        && !information_register_uuid_is_zero(&value_uuid)
    {
        // A populated reference resolves through the same owner-qualified
        // index every design-time fill value uses.
        return parse_information_register_design_time_ref(value, type_index, metadata_object_refs)
            .filter(|reference| !reference.is_empty())
            .map(FlowchartAddressingAttributeValue::DesignTimeRef);
    }
    let (owner_type_id, value_id) = parse_data_processor_design_time_fill_reference(value)?;
    if !information_register_uuid_is_zero(&value_id) {
        return None;
    }
    let type_reference =
        unique_metadata_type_reference(type_index, type_index_collisions, &owner_type_id)?;
    let owner_reference =
        parse_generated_metadata_reference_owner(type_reference)?.owner_reference();
    Some(FlowchartAddressingAttributeValue::DesignTimeRef(format!(
        "{owner_reference}.EmptyRef"
    )))
}

fn parse_flowchart_named_events(text: &str, names: &[&'static str]) -> Option<Vec<FlowchartEvent>> {
    let handlers = parse_flowchart_event_handlers(text)?;
    Some(
        names
            .iter()
            .enumerate()
            .map(|(index, name)| FlowchartEvent {
                name,
                handler: handlers.get(&(index as i32)).cloned(),
            })
            .collect(),
    )
}

fn parse_flowchart_event_handlers(text: &str) -> Option<BTreeMap<i32, String>> {
    let fields = split_1c_braced_fields(text, 0)?;
    let count = fields.first()?.trim().parse::<usize>().ok()?;
    let mut handlers = BTreeMap::new();
    for field in fields.iter().skip(1).take(count) {
        let event = split_1c_braced_fields(field, 0)?;
        let index = event.first()?.trim().parse::<i32>().ok()?;
        let handler = parse_1c_string(event.get(1)?)?;
        handlers.insert(index, handler);
    }
    Some(handlers)
}

fn parse_flowchart_title(text: &str) -> Vec<(String, String)> {
    let Some(fields) = split_1c_braced_fields(text, 0) else {
        return Vec::new();
    };
    let count = fields
        .get(1)
        .and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(0);
    fields
        .iter()
        .skip(2)
        .take(count)
        .filter_map(|field| {
            let pair = split_1c_braced_fields(field, 0)?;
            Some((
                parse_1c_string(pair.first()?)?,
                parse_1c_string(pair.get(1)?)?,
            ))
        })
        .collect()
}

fn exchange_plan_auto_record_xml(value: &str) -> &'static str {
    match value {
        "0" => "Deny",
        "1" => "Allow",
        "2" => "Auto",
        _ => "Auto",
    }
}

/// An extension's adopted exchange plan lists, after its own content, the
/// objects of the extension it changes: `N,(metadata id,state)×N`, in stored
/// order, printed as `<ExtensionProperty>` (state 2 `Modify`; fixture
/// `adopted/exchange_plan`). Nothing after the content: none.
fn parse_exchange_plan_content_extension(
    bytes: &[u8],
    object_refs: &BTreeMap<String, String>,
    type_index: &BTreeMap<String, String>,
) -> Result<Vec<(String, &'static str)>> {
    let inflated = inflate_raw_deflate(bytes).context("failed to inflate ExchangePlanContent")?;
    let text = String::from_utf8(inflated).context("ExchangePlanContent is not valid UTF-8")?;
    let fields = split_1c_braced_fields(text.trim_start_matches('\u{feff}'), 0)
        .context("ExchangePlanContent body is not a braced 1C value")?;
    let count = fields
        .get(1)
        .and_then(|field| field.trim().parse::<usize>().ok())
        .context("ExchangePlanContent item count is not numeric")?;
    // A count past the fields is not a readable body; the arithmetic below
    // never sees it.
    if count > fields.len() {
        bail!(
            "ExchangePlanContent declares {count} items but holds {} fields",
            fields.len()
        );
    }
    let at = 2 + 2 * count;
    let Some(extension_count) = fields.get(at) else {
        return Ok(Vec::new());
    };
    let extension_count = extension_count
        .trim()
        .parse::<usize>()
        .context("ExchangePlanContent extension count is not numeric")?;
    if extension_count > fields.len() || fields.len() != at + 1 + 2 * extension_count {
        bail!("ExchangePlanContent extension list does not close the body");
    }
    // The platform's order is not the stored one: listed members follow the
    // content's own stored order, the others come after in stored order
    // (fixture `adopted/exchange_plan`; a real extension, eleven members).
    // One plan of that extension prints its three in reverse, which no rule
    // tried here explains (ruling: best fit, two plans of three).
    let content_ids = fields[2..at]
        .iter()
        .step_by(2)
        .filter_map(|field| parse_uuid_field(field.trim()))
        .collect::<Vec<_>>();
    let mut pairs = fields[at + 1..].chunks_exact(2).collect::<Vec<_>>();
    pairs.sort_by_key(|pair| {
        parse_uuid_field(pair[0].trim())
            .and_then(|id| content_ids.iter().position(|content| *content == id))
            .unwrap_or(usize::MAX)
    });
    let mut out = Vec::with_capacity(extension_count);
    for pair in pairs {
        let id = parse_uuid_field(pair[0].trim()).context("ExchangePlanContent extension id")?;
        let state = match pair[1].trim() {
            "2" => "Modify",
            // Seen only in a real extension's own plan (beside a `2`), which
            // prints no list: nothing is printed then.
            "1" => return Ok(Vec::new()),
            other => bail!("ExchangePlanContent extension state {other} is not known"),
        };
        let metadata = object_refs
            .get(&id)
            .or_else(|| type_index.get(&id))
            .cloned()
            .with_context(|| format!("ExchangePlanContent extension id {id} names nothing"))?;
        out.push((metadata, state));
    }
    Ok(out)
}

#[expect(dead_code, reason = "moved verbatim in #559; cleanup later")]
fn format_exchange_plan_content_xml(items: &[ExchangePlanContentItem]) -> String {
    format_exchange_plan_content_xml_with_extension(items, &[])
}

fn format_exchange_plan_content_xml_with_extension(
    items: &[ExchangePlanContentItem],
    extension: &[(String, &'static str)],
) -> String {
    let mut xml = String::from(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<ExchangePlanContent xmlns=\"http://v8.1c.ru/8.3/xcf/extrnprops\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n",
    );
    for item in items {
        xml.push_str(&format!(
            "\t<Item>\r\n\
\t\t<Metadata>{}</Metadata>\r\n\
\t\t<AutoRecord>{}</AutoRecord>\r\n\
\t</Item>\r\n",
            escape_xml_text(&item.metadata),
            item.auto_record
        ));
    }
    if !extension.is_empty() {
        xml.push_str("\t<ExtensionProperty>\r\n");
        for (metadata, state) in extension {
            xml.push_str(&format!(
                "\t\t<Item>\r\n\t\t\t<Metadata>{}</Metadata>\r\n\t\t\t<State>{state}</State>\r\n\t\t</Item>\r\n",
                escape_xml_text(metadata)
            ));
        }
        xml.push_str("\t</ExtensionProperty>\r\n");
    }
    xml.push_str("</ExchangePlanContent>");
    xml
}

fn format_business_process_flowchart_xml(flowchart: &BusinessProcessFlowchart) -> String {
    let scheme = &flowchart.scheme;
    let mut xml = String::from(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<GraphicalSchema xmlns=\"http://v8.1c.ru/8.3/xcf/scheme\" xmlns:sch=\"http://v8.1c.ru/8.2/data/graphscheme\" xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" xmlns:web=\"http://v8.1c.ru/8.1/data/ui/colors/web\" xmlns:win=\"http://v8.1c.ru/8.1/data/ui/colors/windows\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n",
    );
    xml.push_str(&format!(
        "\t<BackColor>{}</BackColor>\r\n\
\t<GridEnabled>{}</GridEnabled>\r\n\
\t<DrawGridMode>{}</DrawGridMode>\r\n\
\t<GridHorizontalStep>{}</GridHorizontalStep>\r\n\
\t<GridVerticalStep>{}</GridVerticalStep>\r\n",
        escape_xml_element_text(&scheme.back_color),
        xml_bool(scheme.grid_enabled),
        scheme.draw_grid_mode,
        escape_xml_element_text(&scheme.grid_horizontal_step),
        escape_xml_element_text(&scheme.grid_vertical_step),
    ));
    let print = &scheme.print_parameters;
    xml.push_str("\t<PrintParameters>\r\n");
    for (name, value, typed) in [
        ("Paper", print.paper.as_deref(), true),
        ("PageOrientation", print.orientation, false),
        ("Collate", print.collate.as_deref(), true),
        ("Copies", print.copies.as_deref(), false),
        ("TopMargin", Some(print.top_margin.as_str()), false),
        ("LeftMargin", Some(print.left_margin.as_str()), false),
        ("BottomMargin", Some(print.bottom_margin.as_str()), false),
        ("RightMargin", Some(print.right_margin.as_str()), false),
        (
            "BlackAndWhite",
            Some(xml_bool(print.black_and_white)),
            false,
        ),
        ("PaperSource", print.paper_source.as_deref(), true),
        ("FitPageMode", Some(print.fit_page_mode), false),
    ] {
        if let Some(value) = value {
            let attribute = if typed {
                " xsi:type=\"xs:decimal\""
            } else {
                ""
            };
            xml.push_str(&format!("\t\t<{name}{attribute}>{value}</{name}>\r\n"));
        }
    }
    xml.push_str("\t</PrintParameters>\r\n");
    // A scheme with no items at all closes `<Items/>` in one element.
    if flowchart.items.is_empty() {
        xml.push_str("\t<Items/>\r\n</GraphicalSchema>");
        return xml;
    }
    xml.push_str("\t<Items>\r\n");
    for item in &flowchart.items {
        push_flowchart_item_xml(&mut xml, item);
    }
    xml.push_str("\t</Items>\r\n</GraphicalSchema>");
    xml
}

fn push_flowchart_item_xml(xml: &mut String, item: &FlowchartItem) {
    if let Some(uuid) = &item.uuid {
        xml.push_str(&format!(
            "\t\t<{} id=\"{}\" uuid=\"{}\">\r\n",
            item.tag,
            escape_xml_text(&item.id),
            escape_xml_text(uuid)
        ));
    } else {
        xml.push_str(&format!(
            "\t\t<{} id=\"{}\">\r\n",
            item.tag,
            escape_xml_text(&item.id)
        ));
    }
    let style = &item.properties.style;
    xml.push_str("\t\t\t<Properties>\r\n");
    xml.push_str(&format!(
        "\t\t\t\t<Name>{}</Name>\r\n",
        escape_xml_element_text(&item.name)
    ));
    push_flowchart_localized_xml(xml, "Title", &item.title);
    push_flowchart_localized_xml(xml, "ToolTip", &style.tooltip);
    xml.push_str(&format!(
        "\t\t\t\t<TabOrder>{}</TabOrder>\r\n",
        escape_xml_element_text(&item.tab_order)
    ));
    xml.push_str(&format!(
        "\t\t\t\t<BackColor>{}</BackColor>\r\n",
        escape_xml_element_text(&style.back_color)
    ));
    xml.push_str(&format!(
        "\t\t\t\t<TextColor>{}</TextColor>\r\n",
        escape_xml_element_text(&style.text_color)
    ));
    xml.push_str(&format!(
        "\t\t\t\t<LineColor>{}</LineColor>\r\n",
        escape_xml_element_text(&style.line_color)
    ));
    push_flowchart_text_element_xml(xml, "GroupNumber", &style.group_number.to_string());
    xml.push_str(&format!(
        "\t\t\t\t<ZOrder>{}</ZOrder>\r\n",
        escape_xml_element_text(&style.z_order)
    ));
    xml.push_str(&format!(
        "\t\t\t\t<Hyperlink>{}</Hyperlink>\r\n",
        xml_bool(style.hyperlink)
    ));
    xml.push_str(&format!(
        "\t\t\t\t<Transparent>{}</Transparent>\r\n",
        xml_bool(style.transparent)
    ));
    push_flowchart_font_xml(xml, &style.font);
    xml.push_str(&format!(
        "\t\t\t\t<HorizontalAlign>{}</HorizontalAlign>\r\n",
        style.horizontal_align
    ));
    xml.push_str(&format!(
        "\t\t\t\t<VerticalAlign>{}</VerticalAlign>\r\n",
        style.vertical_align
    ));
    xml.push_str(&format!(
        "\t\t\t\t<PictureLocation>{}</PictureLocation>\r\n",
        style.picture_location
    ));
    if item.tag == "ConnectionLine" {
        push_flowchart_line_properties_xml(xml, &item.properties);
    } else {
        push_flowchart_shape_properties_xml(xml, item);
    }
    xml.push_str("\t\t\t</Properties>\r\n");
    if !item.events.is_empty() {
        xml.push_str("\t\t\t<Events>\r\n");
        for event in &item.events {
            if let Some(handler) = &event.handler {
                xml.push_str(&format!(
                    "\t\t\t\t<Event name=\"{}\">{}</Event>\r\n",
                    event.name,
                    escape_xml_element_text(handler)
                ));
            } else {
                xml.push_str(&format!("\t\t\t\t<Event name=\"{}\"/>\r\n", event.name));
            }
        }
        xml.push_str("\t\t\t</Events>\r\n");
    }
    xml.push_str(&format!("\t\t</{}>\r\n", item.tag));
}

fn push_flowchart_localized_xml(xml: &mut String, tag: &str, values: &[(String, String)]) {
    push_flowchart_localized_indented_xml(xml, tag, values, "\t\t\t\t");
}

fn push_flowchart_localized_indented_xml(
    xml: &mut String,
    tag: &str,
    values: &[(String, String)],
    indent: &str,
) {
    if values.is_empty() {
        xml.push_str(&format!("{indent}<{tag}/>\r\n"));
        return;
    }
    xml.push_str(&format!("{indent}<{tag}>\r\n"));
    for (lang, content) in values {
        xml.push_str(&format!("{indent}\t<v8:item>\r\n"));
        xml.push_str(&format!(
            "{indent}\t\t<v8:lang>{}</v8:lang>\r\n",
            escape_xml_element_text(lang)
        ));
        xml.push_str(&format!(
            "{indent}\t\t<v8:content>{}</v8:content>\r\n",
            escape_xml_element_text(content)
        ));
        xml.push_str(&format!("{indent}\t</v8:item>\r\n"));
    }
    xml.push_str(&format!("{indent}</{tag}>\r\n"));
}

fn push_flowchart_font_xml(xml: &mut String, font: &FlowchartFont) {
    if font.kind == "AutoFont" {
        xml.push_str("\t\t\t\t<Font kind=\"AutoFont\"/>\r\n");
        return;
    }
    xml.push_str("\t\t\t\t<Font");
    if font.reference.starts_with("sys:") {
        xml.push_str(" xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\"");
    }
    xml.push_str(&format!(" ref=\"{}\"", escape_xml_text(&font.reference)));
    if let Some(height) = &font.height {
        xml.push_str(&format!(" height=\"{}\"", escape_xml_text(height)));
    }
    // Each style attribute appears exactly when the record's member mask
    // selected it, independently of the others.
    for (name, value) in [
        ("bold", font.bold),
        ("italic", font.italic),
        ("underline", font.underline),
        ("strikeout", font.strikeout),
    ] {
        if let Some(value) = value {
            xml.push_str(&format!(" {name}=\"{}\"", xml_bool(value)));
        }
    }
    xml.push_str(&format!(" kind=\"{}\"", font.kind));
    if let Some(scale) = &font.scale {
        xml.push_str(&format!(" scale=\"{}\"", escape_xml_text(scale)));
    }
    xml.push_str("/>\r\n");
}

fn push_flowchart_shape_properties_xml(xml: &mut String, item: &FlowchartItem) {
    if let Some(location) = &item.properties.location {
        xml.push_str(&format!(
            "\t\t\t\t<Location top=\"{}\" left=\"{}\" bottom=\"{}\" right=\"{}\"/>\r\n",
            escape_xml_text(&location.top),
            escape_xml_text(&location.left),
            escape_xml_text(&location.bottom),
            escape_xml_text(&location.right)
        ));
    }
    if let Some(border) = &item.properties.border {
        xml.push_str(&format!(
            "\t\t\t\t<Border width=\"{}\" gap=\"{}\">\r\n",
            escape_xml_text(&border.width),
            xml_bool(border.gap)
        ));
        xml.push_str(&format!(
            "\t\t\t\t\t<v8ui:style xsi:type=\"sch:ConnectorLineType\">{}</v8ui:style>\r\n",
            border.style
        ));
        xml.push_str("\t\t\t\t</Border>\r\n");
    }
    push_flowchart_picture_xml(xml, &item.properties.picture);
    xml.push_str(&format!(
        "\t\t\t\t<PictureSize>{}</PictureSize>\r\n",
        item.properties.picture_size
    ));
    if item.tag == "Activity" {
        push_flowchart_text_element_xml(
            xml,
            "TaskDescription",
            item.properties.task_description.as_deref().unwrap_or(""),
        );
        push_flowchart_text_element_xml(
            xml,
            "Explanation",
            item.properties.explanation.as_deref().unwrap_or(""),
        );
        xml.push_str(&format!(
            "\t\t\t\t<Group>{}</Group>\r\n",
            xml_bool(item.properties.group)
        ));
        if item.properties.has_addressing_attributes {
            push_flowchart_addressing_attributes_xml(xml, &item.properties.addressing_attributes);
        }
    }
    if item.tag == "SubBusinessProcess" {
        match item.properties.subprocess.as_deref() {
            Some("") | None => xml.push_str("\t\t\t\t<Subprocess/>\r\n"),
            Some(subprocess) => xml.push_str(&format!(
                "\t\t\t\t<Subprocess>{}</Subprocess>\r\n",
                escape_xml_element_text(subprocess)
            )),
        }
        push_flowchart_text_element_xml(
            xml,
            "TaskDescription",
            item.properties.task_description.as_deref().unwrap_or(""),
        );
    }
    if item.tag == "Switch" {
        for case in &item.properties.cases {
            xml.push_str("\t\t\t\t<Case>\r\n");
            xml.push_str(&format!(
                "\t\t\t\t\t<sch:name>{}</sch:name>\r\n",
                escape_xml_element_text(&case.name)
            ));
            push_flowchart_localized_indented_xml(
                xml,
                "sch:description",
                &case.description,
                "\t\t\t\t\t",
            );
            xml.push_str(&format!(
                "\t\t\t\t\t<sch:backColor>{}</sch:backColor>\r\n",
                escape_xml_element_text(&case.back_color)
            ));
            xml.push_str("\t\t\t\t</Case>\r\n");
        }
    }
    if item.tag == "Condition" {
        xml.push_str(&format!(
            "\t\t\t\t<TruePortIndex>{}</TruePortIndex>\r\n",
            item.properties.true_port_index.as_deref().unwrap_or("3")
        ));
        xml.push_str(&format!(
            "\t\t\t\t<FalsePortIndex>{}</FalsePortIndex>\r\n",
            item.properties.false_port_index.as_deref().unwrap_or("1")
        ));
    }
    if let Some(shape) = item.properties.shape {
        xml.push_str(&format!("\t\t\t\t<Shape>{shape}</Shape>\r\n"));
        xml.push_str("\t\t\t\t<FlipMode>0</FlipMode>\r\n");
        xml.push_str("\t\t\t\t<Angle xsi:type=\"xs:decimal\">0</Angle>\r\n");
    }
}

/// A property whose text is empty closes in one element.
fn push_flowchart_text_element_xml(xml: &mut String, tag: &str, value: &str) {
    if value.is_empty() {
        xml.push_str(&format!("\t\t\t\t<{tag}/>\r\n"));
        return;
    }
    xml.push_str(&format!(
        "\t\t\t\t<{tag}>{}</{tag}>\r\n",
        escape_xml_element_text(value)
    ));
}

fn push_flowchart_picture_xml(xml: &mut String, picture: &FlowchartPicture) {
    let (body, load_transparent) = match picture {
        FlowchartPicture::Empty => {
            xml.push_str("\t\t\t\t<Picture/>\r\n");
            return;
        }
        FlowchartPicture::Ref {
            reference,
            load_transparent,
        } => (
            format!(
                "\t\t\t\t\t<Ref xmlns=\"http://v8.1c.ru/8.3/xcf/readable\">{}</Ref>\r\n",
                escape_xml_element_text(reference)
            ),
            *load_transparent,
        ),
        FlowchartPicture::Embedded {
            file_name,
            load_transparent,
            ..
        } => (
            format!(
                "\t\t\t\t\t<Abs xmlns=\"http://v8.1c.ru/8.3/xcf/readable\">{}</Abs>\r\n",
                escape_xml_element_text(file_name)
            ),
            *load_transparent,
        ),
    };
    xml.push_str("\t\t\t\t<Picture>\r\n");
    xml.push_str(&body);
    xml.push_str(&format!(
        "\t\t\t\t\t<LoadTransparent xmlns=\"http://v8.1c.ru/8.3/xcf/readable\">{}</LoadTransparent>\r\n",
        xml_bool(load_transparent)
    ));
    xml.push_str("\t\t\t\t</Picture>\r\n");
}

fn push_flowchart_addressing_attributes_xml(
    xml: &mut String,
    attributes: &[FlowchartAddressingAttribute],
) {
    if attributes.is_empty() {
        xml.push_str("\t\t\t\t<AddressingAttributes/>\r\n");
        return;
    }
    xml.push_str("\t\t\t\t<AddressingAttributes>\r\n");
    for attribute in attributes {
        xml.push_str(&format!(
            "\t\t\t\t\t<AddressingAttribute ref=\"{}\">\r\n",
            escape_xml_text(&attribute.reference)
        ));
        match &attribute.value {
            FlowchartAddressingAttributeValue::Nil => {
                xml.push_str("\t\t\t\t\t\t<Value xsi:nil=\"true\"/>\r\n");
            }
            FlowchartAddressingAttributeValue::String(value) => {
                xml.push_str(
                    &ibcmd_schema::graphical_scheme::format_addressing_attribute_string_value_xml(
                        &escape_xml_element_text(value),
                    ),
                );
            }
            FlowchartAddressingAttributeValue::DesignTimeRef(reference) => {
                xml.push_str(&format!(
                    "\t\t\t\t\t\t<Value xmlns:d7p1=\"http://v8.1c.ru/8.3/xcf/readable\" xsi:type=\"d7p1:DesignTimeRef\">{}</Value>\r\n",
                    escape_xml_element_text(reference)
                ));
            }
        }
        xml.push_str("\t\t\t\t\t</AddressingAttribute>\r\n");
    }
    xml.push_str("\t\t\t\t</AddressingAttributes>\r\n");
}

fn push_flowchart_line_properties_xml(xml: &mut String, properties: &FlowchartItemProperties) {
    xml.push_str("\t\t\t\t<PivotPoints>\r\n");
    for point in &properties.pivot_points {
        xml.push_str(&format!(
            "\t\t\t\t\t<Point x=\"{}\" y=\"{}\"/>\r\n",
            escape_xml_text(&point.x),
            escape_xml_text(&point.y)
        ));
    }
    xml.push_str("\t\t\t\t</PivotPoints>\r\n");
    if !properties.manually_moved_segments.is_empty() {
        xml.push_str("\t\t\t\t<ManualyMovedSegments>\r\n");
        for segment in &properties.manually_moved_segments {
            xml.push_str(&format!(
                "\t\t\t\t\t<Segment index=\"{}\">\r\n",
                escape_xml_text(&segment.index)
            ));
            xml.push_str(&format!(
                "\t\t\t\t\t\t<Start x=\"{}\" y=\"{}\"/>\r\n",
                escape_xml_text(&segment.start.x),
                escape_xml_text(&segment.start.y)
            ));
            xml.push_str(&format!(
                "\t\t\t\t\t\t<End x=\"{}\" y=\"{}\"/>\r\n",
                escape_xml_text(&segment.end.x),
                escape_xml_text(&segment.end.y)
            ));
            xml.push_str("\t\t\t\t\t</Segment>\r\n");
        }
        xml.push_str("\t\t\t\t</ManualyMovedSegments>\r\n");
    }
    xml.push_str("\t\t\t\t<Connect>\r\n");
    push_flowchart_connection_end_xml(xml, "From", properties.from.as_ref());
    push_flowchart_connection_end_xml(xml, "To", properties.to.as_ref());
    xml.push_str("\t\t\t\t</Connect>\r\n");
    if let Some(line) = &properties.line {
        xml.push_str(&format!(
            "\t\t\t\t<Line width=\"{}\" gap=\"{}\">\r\n",
            escape_xml_text(&line.width),
            xml_bool(line.gap)
        ));
        xml.push_str(&format!(
            "\t\t\t\t\t<v8ui:style xsi:type=\"sch:ConnectorLineType\">{}</v8ui:style>\r\n",
            line.style
        ));
        xml.push_str("\t\t\t\t</Line>\r\n");
    }
    xml.push_str(&format!(
        "\t\t\t\t<DecorativeLine>{}</DecorativeLine>\r\n",
        xml_bool(properties.decorative_line)
    ));
    xml.push_str(&format!(
        "\t\t\t\t<TextLocation>{}</TextLocation>\r\n",
        properties.text_location
    ));
    xml.push_str(&format!(
        "\t\t\t\t<BeginArrow>{}</BeginArrow>\r\n",
        properties.begin_arrow
    ));
    xml.push_str(&format!(
        "\t\t\t\t<EndArrow>{}</EndArrow>\r\n",
        properties.end_arrow
    ));
}

fn push_flowchart_connection_end_xml(
    xml: &mut String,
    tag: &str,
    end: Option<&FlowchartConnectionEnd>,
) {
    let item = end.map(|end| end.item.as_str()).unwrap_or("");
    let port_index = end.map(|end| end.port_index.as_str()).unwrap_or("0");
    xml.push_str(&format!("\t\t\t\t\t<{tag}>\r\n"));
    if item.is_empty() {
        xml.push_str("\t\t\t\t\t\t<Item/>\r\n");
    } else {
        xml.push_str(&format!(
            "\t\t\t\t\t\t<Item>{}</Item>\r\n",
            escape_xml_element_text(item)
        ));
    }
    xml.push_str(&format!(
        "\t\t\t\t\t\t<PortIndex>{}</PortIndex>\r\n",
        escape_xml_element_text(port_index)
    ));
    xml.push_str(&format!("\t\t\t\t\t</{tag}>\r\n"));
}

#[allow(dead_code)]
fn module_body_paths(rows: &[ConfigRow]) -> BTreeMap<String, PathBuf> {
    let metadata_texts = build_metadata_text_rows(rows);
    let sources = eds_export::SourceRows::new(&metadata_texts, None);
    let names = rows.iter().map(|row| row.file_name.clone()).collect();
    let groups = configuration_module_groups(&names, &metadata_texts);
    module_body_paths_from_texts_with_forms(rows, &sources, &groups, None)
}

/// [`module_body_paths`], reading `form_refs` when the caller
/// already built the complete form index of these texts.
fn module_body_paths_from_texts_with_forms(
    rows: &[ConfigRow],
    sources: &eds_export::SourceRows<'_>,
    configuration_groups: &BTreeSet<String>,
    form_refs: Option<&BTreeMap<String, FormSourceReference>>,
) -> BTreeMap<String, PathBuf> {
    let metadata_texts = sources.texts;
    let file_names = rows
        .iter()
        .map(|row| row.file_name.as_str())
        .collect::<BTreeSet<_>>();
    let mut paths = BTreeMap::new();
    for group in configuration_groups {
        paths.extend(configuration_module_body_paths_of(group, &file_names));
    }

    // Read in parallel, added in row order.
    // EDS children have a nested owner directory their folder does not name.
    let eds_dirs = sources.owner_dirs();
    let per_row = |row: &MetadataTextRow| {
        let _brace_jumps = register_brace_jumps([row.text.as_str()]);
        parse_module_body_source_paths_from_metadata_text(row, &file_names, eds_dirs)
    };
    let found = parallel::install(|| metadata_texts.par_iter().map(per_row).collect::<Vec<_>>())
        .unwrap_or_else(|_| metadata_texts.iter().map(per_row).collect());
    for entries in found.into_iter().flatten() {
        paths.extend(entries);
    }
    let built;
    let form_refs = match form_refs {
        Some(form_refs) => form_refs,
        None => {
            built = build_form_refs_for_rows(sources);
            &built
        }
    };
    paths.extend(form_module_body_paths(form_refs, &file_names));
    if metadata_texts
        .iter()
        .any(|row| row.kind.as_deref() == Some("CalculationRegister"))
    {
        let route = ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
            .route("Recalculation", ibcmd_compiler_families::compiler::families::assets::SourceAssetRole::RecordSetModule)
            .expect("recalculation module route is registered");
        for (uuid, reference) in build_calculation_recalculation_reference_index(sources) {
            let body_id = format!("{uuid}{}", route.suffix());
            if file_names.contains(body_id.as_str()) {
                paths.insert(
                    body_id,
                    reference.source_directory().join(route.relative_path()),
                );
            }
        }
    }

    paths
}

/// The root module rows `<header>.<suffix>` present among `file_names`.
fn configuration_module_body_paths_of(
    header_uuid: &str,
    file_names: &BTreeSet<&str>,
) -> BTreeMap<String, PathBuf> {
    let mut paths = BTreeMap::new();
    for route in ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
        .module_routes("Configuration")
    {
        let suffix = route.suffix().trim_start_matches('.');
        let body_id = format!("{header_uuid}.{suffix}");
        if file_names.contains(body_id.as_str()) {
            paths.insert(body_id, PathBuf::from(route.relative_path()));
        }
    }
    paths
}

fn form_module_body_paths(
    form_refs: &BTreeMap<String, FormSourceReference>,
    file_names: &BTreeSet<&str>,
) -> BTreeMap<String, PathBuf> {
    let mut paths = BTreeMap::new();
    for (form_uuid, form_ref) in form_refs {
        let body_id = format!("{form_uuid}.0");
        if !file_names.contains(body_id.as_str()) {
            continue;
        }
        let mut form_dir = form_ref.relative_path.clone();
        form_dir.set_extension("");
        let route = ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
            .route(
                "Form",
                ibcmd_compiler_families::compiler::families::assets::SourceAssetRole::FormModule,
            )
            .expect("form-module route is registered");
        paths.insert(body_id, form_dir.join(route.relative_path()));
    }
    paths
}

fn is_configuration_module_group(owner: &str, suffixes: &BTreeSet<&str>) -> bool {
    let registry = ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry;
    if let Some(extension) = extension::active() {
        // An extension keeps only the blocks of its root object that it
        // overrides (the managed application module, say), not the whole set.
        return extension.is_root_header(owner)
            && registry
                .configuration_routes()
                .any(|route| suffixes.contains(route.suffix().trim_start_matches('.')));
    }
    // For a rootless selection only, look for a group that has no
    // row of its own, and a configuration need not have every module: the
    // DMIL, ISL and mon configurations have no external connection module
    // (their splash and main section pictures went unwritten while all four
    // were required). Any one module marks the group.
    registry
        .module_routes("Configuration")
        .any(|route| suffixes.contains(route.suffix().trim_start_matches('.')))
        && registry
            .configuration_routes()
            .filter(|route| {
                route.codec()
                    != ibcmd_compiler_families::compiler::families::assets::SourceAssetCodec::Module
            })
            .any(|route| suffixes.contains(route.suffix().trim_start_matches('.')))
}

#[allow(dead_code)]
fn parse_module_body_source_paths_from_metadata_blob(
    blob: &[u8],
    uuid: &str,
    file_names: &BTreeSet<&str>,
    eds_dirs: &BTreeMap<String, PathBuf>,
) -> Option<BTreeMap<String, PathBuf>> {
    let row = metadata_text_row_from_blob(uuid, blob)?;
    parse_module_body_source_paths_from_metadata_text(&row, file_names, eds_dirs)
}

fn parse_module_body_source_paths_from_metadata_text(
    row: &MetadataTextRow,
    file_names: &BTreeSet<&str>,
    eds_dirs: &BTreeMap<String, PathBuf>,
) -> Option<BTreeMap<String, PathBuf>> {
    let uuid = row.file_name.as_str();
    let kind = row.kind.as_deref()?;
    let folder = row.folder?;
    let header = row.header.as_ref()?;
    // An EDS child's modules and commands live under its nested owner
    // directory, not under the top-level `Cubes`/`Tables` folder.
    let owner_dir = eds_dirs
        .get(uuid)
        .cloned()
        .unwrap_or_else(|| PathBuf::from(folder).join(sanitize_source_path_segment(&header.name)));
    let mut paths = BTreeMap::new();
    for suffix in MODULE_BODY_SUFFIXES {
        let body_id = format!("{uuid}.{suffix}");
        if !file_names.contains(body_id.as_str()) {
            continue;
        }
        if let Some(path) = module_owner_source_path(&owner_dir, kind, suffix) {
            paths.insert(body_id, path);
        }
    }
    paths.extend(nested_command_module_source_paths(
        kind, &owner_dir, uuid, &row.text, file_names,
    ));

    Some(paths)
}

fn nested_command_module_source_paths(
    kind: &str,
    owner_dir: &Path,
    owner_uuid: &str,
    text: &str,
    file_names: &BTreeSet<&str>,
) -> BTreeMap<String, PathBuf> {
    if !metadata_kind_can_own_commands(kind) {
        return BTreeMap::new();
    }

    let mut paths = BTreeMap::new();
    for command in nested_command_headers_for_owner_from_text(kind, text, owner_uuid) {
        let body_id = format!("{}.2", command.uuid);
        if !file_names.contains(body_id.as_str()) {
            continue;
        }
        let route = ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
            .route(
                "Command",
                ibcmd_compiler_families::compiler::families::assets::SourceAssetRole::CommandModule,
            )
            .expect("nested-command module route is registered");
        let path = owner_dir
            .join("Commands")
            .join(sanitize_source_path_segment(&command.name))
            .join(route.relative_path());
        paths.insert(body_id, path);
    }

    paths
}

fn metadata_kind_can_own_commands(kind: &str) -> bool {
    ibcmd_format_schema::metadata_kind::metadata_kind_can_own_commands(kind)
}

fn metadata_kind_can_own_forms(kind: &str) -> bool {
    ibcmd_format_schema::metadata_kind::metadata_kind_can_own_forms_core(kind)
        || ibcmd_schema::external_data_source_children::is_child_kind(kind)
}

fn metadata_kind_can_own_templates(kind: &str) -> bool {
    ibcmd_format_schema::metadata_kind::metadata_kind_can_own_templates_core(kind)
        || ibcmd_schema::external_data_source_children::is_child_kind(kind)
}

fn metadata_kind_needs_form_template_reference_indexes(kind: &str) -> bool {
    matches!(kind, "Enum") || metadata_kind_uses_simple_form_template_child_objects(kind)
}

fn nested_command_headers_from_text(text: &str, owner_uuid: &str) -> Vec<MetadataHeader> {
    nested_headers_from_text_inside_object_code(text, owner_uuid, 9)
}

fn nested_command_headers_for_owner_from_text(
    owner_kind: &str,
    text: &str,
    owner_uuid: &str,
) -> Vec<MetadataHeader> {
    // Queue has no commands. A revision alone cannot override its collection roles.
    if owner_kind == ibcmd_format_schema::queue::KIND {
        return Vec::new();
    }
    nested_headers_with_offsets_from_text(text, owner_uuid, |marker_start| {
        // A command entry comes in two shapes. The long one wraps its payload
        // in `{9, …}` and its header in `{3, …}`; the short one uses `{8, …}`
        // and `{2, …}` and was invisible to the code-9 test alone -- 19 of ERP
        // УХ 3.2.12.6's 1,097 commands are written that way, among them every
        // command of `DataProcessors/ЗакрытиеПериодаМСФО`,
        // `Reports/АнализПоставок` and
        // `InformationRegisters/ВерсииОбъектовДляЕИС`, whose owners' role
        // rights therefore lost the object entirely.
        //
        // The shape is not what identifies a command; the collection it sits
        // in is. `COMMAND_COLLECTION_LIST_MARKERS` carries that measurement:
        // inside those spans there are only commands, and outside them there
        // are none. The code-9 arm is kept exactly as it was so this can only
        // add names, never move one.
        is_offset_inside_owner_command_collection(owner_kind, text, marker_start)
            || (is_offset_inside_metadata_object_code(text, marker_start, 9)
                && register_child_object_tag(owner_kind, text, marker_start).is_none())
    })
    .into_iter()
    .map(|(header, _)| header)
    .collect()
}

fn nested_metadata_headers_from_text(text: &str, owner_uuid: &str) -> Vec<MetadataHeader> {
    nested_headers_from_text(text, owner_uuid, |_| true)
}

fn nested_web_service_operation_headers_from_text(
    text: &str,
    owner_uuid: &str,
) -> Vec<MetadataHeader> {
    nested_headers_from_text_inside_object_code(text, owner_uuid, 1)
}

fn nested_headers_from_text_inside_object_code(
    text: &str,
    owner_uuid: &str,
    code: u32,
) -> Vec<MetadataHeader> {
    nested_headers_from_text(text, owner_uuid, |marker_start| {
        is_offset_inside_metadata_object_code(text, marker_start, code)
    })
}

fn nested_headers_from_text(
    text: &str,
    owner_uuid: &str,
    accepts_marker: impl Fn(usize) -> bool,
) -> Vec<MetadataHeader> {
    nested_headers_with_offsets_from_text(text, owner_uuid, accepts_marker)
        .into_iter()
        .map(|(header, _)| header)
        .collect()
}

fn nested_headers_with_offsets_from_text(
    text: &str,
    owner_uuid: &str,
    accepts_marker: impl Fn(usize) -> bool,
) -> Vec<(MetadataHeader, usize)> {
    nested_headers_matching(text, owner_uuid, |_, offset| accepts_marker(offset))
}

fn nested_headers_matching(
    text: &str,
    owner_uuid: &str,
    accepts: impl Fn(&str, usize) -> bool,
) -> Vec<(MetadataHeader, usize)> {
    let mut headers = Vec::new();
    let mut seen = BTreeSet::new();
    for (identity, uuid) in metadata_header_identities(text) {
        if uuid == owner_uuid || !accepts(uuid, identity.start) || !seen.insert(uuid) {
            continue;
        }
        if let Some(header) = parse_metadata_header_after_identity(text, uuid, identity.end) {
            headers.push((header, identity.start));
        }
    }
    headers
}

fn is_metadata_header_marker(text: &str, uuid_end: usize) -> bool {
    matches!(text.get(uuid_end..uuid_end + 2), Some("},"))
}

fn is_offset_inside_metadata_object_code(text: &str, offset: usize, code: u32) -> bool {
    let code_marker = format!("{{{code},");
    let Some(start) = text[..offset].rfind(&code_marker) else {
        return false;
    };
    scan_1c_braced_value(text, start)
        .map(|end| offset < end)
        .unwrap_or(false)
}

/// Name discovery accepts partial current descriptors. For older spellings
/// require a complete attribute body, so an unrelated enclosing record with
/// the same numeric tag cannot turn an ordinary header into an attribute.
fn is_offset_inside_attribute_body(text: &str, offset: usize) -> bool {
    use ibcmd_format_schema::basic_feature::{BODY_REV_27_SLOTS, BODY_REVISIONS};

    BODY_REVISIONS.iter().any(|revision| {
        let marker = format!("{{{},", revision.revision_tag);
        let Some(start) = text[..offset].rfind(&marker) else {
            return false;
        };
        if scan_1c_braced_value(text, start).is_none_or(|end| offset >= end) {
            return false;
        }
        if revision.arity == BODY_REV_27_SLOTS.len() {
            return true;
        }
        let Some(fields) = split_1c_braced_fields(text, start) else {
            return false;
        };
        fields.len() == revision.arity
            && attribute_header_and_pattern(&fields)
                .is_some_and(|(header, _)| header.trim().starts_with('{'))
    })
}

/// The index also sees incomplete descriptors. Read only the named slots
/// required for discovery, without decoding unrelated attribute properties.
fn attribute_header_and_pattern<'a>(fields: &[&'a str]) -> Option<(&'a str, &'a str)> {
    use ibcmd_format_schema::{SlotAccounting, basic_feature as feature};

    let body = feature::attribute_body_revision(fields.first()?.trim(), fields.len())?;
    let node = body.slot(fields, SlotAccounting::TypedHeader(feature::F_TYPE))?;
    typed_header_and_pattern(&split_1c_braced_fields(node, 0)?)
}

fn typed_header_and_pattern<'a>(typed: &[&'a str]) -> Option<(&'a str, &'a str)> {
    use ibcmd_format_schema::{SlotAccounting, basic_feature as feature};

    let layout = feature::TYPED_HEADER;
    if typed.len() != layout.arity || typed.first()?.trim() != layout.revision_tag {
        return None;
    }
    Some((
        *layout.slot(typed, SlotAccounting::Header)?,
        *layout.slot(typed, SlotAccounting::Field(feature::F_TYPE))?,
    ))
}

fn enclosing_metadata_header_for_code(
    text: &str,
    offset: usize,
    code: u32,
) -> Option<MetadataHeader> {
    metadata_header_for_code(text, offset, code, |end| offset < end)
}

fn preceding_metadata_header_for_code(
    text: &str,
    offset: usize,
    code: u32,
) -> Option<MetadataHeader> {
    metadata_header_for_code(text, offset, code, |_| true)
}

fn metadata_header_for_code(
    text: &str,
    offset: usize,
    code: u32,
    accepts_end: impl Fn(usize) -> bool,
) -> Option<MetadataHeader> {
    use ibcmd_1c_text::CURRENT_HEADER_PREFIX;

    let code_marker = format!("{{{code},");
    let mut search_end = offset;
    while let Some(start) = text[..search_end].rfind(&code_marker) {
        search_end = start;
        let Some(end) = scan_1c_braced_value(text, start) else {
            continue;
        };
        if !accepts_end(end) {
            continue;
        }
        let Some(marker_relative) = text[start..end].find(CURRENT_HEADER_PREFIX) else {
            continue;
        };
        let uuid_start = start + marker_relative + CURRENT_HEADER_PREFIX.len();
        let uuid_end = uuid_start + 36;
        let Some(uuid) = text.get(uuid_start..uuid_end) else {
            continue;
        };
        if !is_uuid_text(uuid) || !is_metadata_header_marker(text, uuid_end) {
            continue;
        }
        if let Some(header) = parse_metadata_header_from_text(text, uuid) {
            return Some(header);
        }
    }
    None
}

/// The route of a module whose owner directory is already known, so a nested
/// child (an EDS cube or table) keeps its owner chain.
fn module_owner_source_path(owner_dir: &Path, kind: &str, suffix: &str) -> Option<PathBuf> {
    module_owner_route(kind, suffix).map(|route| owner_dir.join(route.relative_path()))
}

fn module_owner_route(
    kind: &str,
    suffix: &str,
) -> Option<&'static ibcmd_compiler_families::compiler::families::assets::SourceAssetRoute> {
    ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
        .route_by_suffix(kind, suffix)
        .filter(|route| {
            route.codec()
                == ibcmd_compiler_families::compiler::families::assets::SourceAssetCodec::Module
        })
}

struct ExtractedMetadataSourceXml {
    relative_path: PathBuf,
    xml: Vec<u8>,
}

struct FormSourceReference {
    relative_path: PathBuf,
    kind: &'static str,
}

/// The leaves a named type set declares, keyed by the name the set is written
/// under (`cfg:DefinedType.X`, `cfg:Characteristic.X`).
type MetadataTypeSetLeafIndex = BTreeMap<String, Vec<ConstantValueType>>;

/// The declared `<Type>` of a chart of characteristic types -- the leaves its
/// `cfg:Characteristic.X` set stands for -- read from the same slot, with the
/// same pattern parser and the same classification the chart's own writer uses.
fn chart_of_characteristic_types_declared_value_types(
    text: &str,
    header: &MetadataHeader,
    type_index: &BTreeMap<String, String>,
) -> Option<Vec<ConstantValueType>> {
    let mut diagnostic = None;
    let owner_graph = decode_owner_graph_for_family_parser(
        owner_graph::OwnerGraphFamily::ChartOfCharacteristicTypes,
        text,
        header,
        &mut diagnostic,
    )?;
    Some(stable_partition_metadata_types(
        classify_metadata_reference_type_sets(parse_metadata_type_pattern(
            owner_graph.owner_fields.get(18)?,
            type_index,
        )?),
    ))
}

struct TemplateSourceReference {
    relative_path: PathBuf,
    template_type: &'static str,
    /// A common-template row the configuration root does not name: the
    /// platform drops such a stale store record instead of exporting it.
    orphaned: bool,
}

struct SubsystemSourceReference {
    relative_path: PathBuf,
}

/// Project only fields requested by reference consumers. Historical owners
/// need no padding because their absent data-history flags are never read here.
struct OwnerFields<'a> {
    revision: &'static ibcmd_format_schema::RevisionSpec,
    owner: Vec<&'a str>,
}

impl<'a> OwnerFields<'a> {
    fn get(&self, id: ibcmd_format_schema::FieldId) -> Option<&'a str> {
        self.slot(ibcmd_format_schema::SlotAccounting::Field(id))
    }

    fn slot(&self, slot: ibcmd_format_schema::SlotAccounting) -> Option<&'a str> {
        self.revision.slot(&self.owner, slot).copied()
    }
}

#[allow(dead_code)]
#[derive(Clone)]
struct MetadataChoiceParameterLink {
    name: String,
    data_path: String,
    value_change: &'static str,
}

#[derive(Debug, Clone, Eq, PartialEq)]
struct MetadataChoiceParameter {
    name: String,
    value: MetadataChoiceParameterValue,
}

#[derive(Debug, Clone, Eq, PartialEq)]
enum MetadataChoiceParameterValue {
    Nil,
    Boolean(bool),
    Decimal(String),
    DateTime(String),
    DesignTimeRef(String),
    FixedArray(Vec<MetadataChoiceParameterValue>),
    String(String),
}

#[allow(dead_code)]
#[derive(Clone)]
struct MetadataChildLinkByType {
    data_path: String,
    link_item: u32,
}

#[allow(dead_code)]
#[derive(Clone)]
enum MetadataChoiceForm {
    Empty,
    Reference(String),
}

#[allow(dead_code)]
#[derive(Clone)]
enum MetadataChildFillValue {
    Nil,
    Boolean(bool),
    Decimal(String),
    DateTime(String),
    DesignTimeRef(String),
    String(String),
    TypeDescription,
    /// A design-time value of a platform-defined type: the QName the platform
    /// writes in `xsi:type` and the member spelling, both read from the one
    /// table `form_choice_list_design_time_platform_value` already answers a
    /// form's choice list from.
    PlatformValue {
        type_name: &'static str,
        member: &'static str,
    },
}

#[derive(Debug, Clone, Eq, PartialEq)]
struct HttpServiceUrlTemplateProperties {
    header: MetadataHeader,
    template: String,
    methods: Vec<HttpServiceMethodProperties>,
}

#[derive(Debug, Clone, Eq, PartialEq)]
struct HttpServiceMethodProperties {
    header: MetadataHeader,
    http_method: String,
    handler: String,
}

struct StyleBodyItem {
    name: String,
    standard_order: Option<usize>,
    /// The style item's own metadata uuid, for the items the body names by
    /// identifier rather than by standard code. The configuration's child
    /// order is the platform's order for those, and only the uuid can ask
    /// for it.
    uuid: Option<String>,
    value_xml: String,
    /// Written after every other item (the 8.5 brand colour).
    trailing: bool,
}

#[derive(Debug, Clone, Eq, PartialEq)]
struct ConfigurationContainedObject {
    class_id: String,
    object_id: String,
}

#[derive(Debug, Clone, Eq, PartialEq)]
struct ConfigurationRootLayout {
    contained_objects: Vec<ConfigurationContainedObject>,
    child_families: Vec<ConfigurationFamily>,
}

#[derive(Debug, Clone, Eq, PartialEq)]
struct ConfigurationFamily {
    kind: Option<&'static str>,
    children: Vec<String>,
}

#[derive(Debug, Clone, Eq, PartialEq)]
struct ConfigurationRootChildObject {
    kind: &'static str,
    name: String,
}

#[allow(dead_code)]
fn build_metadata_type_index(rows: &[ConfigRow]) -> BTreeMap<String, String> {
    let metadata_texts = build_metadata_text_rows(rows);
    build_metadata_type_index_from_texts(&metadata_texts)
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum GeneratedTypeDcsPolicy {
    KeepId,
    Type,
    TypeSet,
}

#[derive(Debug, Clone, Eq, PartialEq)]
struct IndexedGeneratedType {
    type_id: String,
    reference: String,
    dcs_policy: GeneratedTypeDcsPolicy,
}

#[derive(Default)]
struct MetadataTypeIndexes {
    references: BTreeMap<String, String>,
    reference_collisions: BTreeSet<String>,
    dcs: DcsTypeIndex,
    /// Type ids that came from outside the exported configuration (copyinfo
    /// of an external object). The form exporter writes a <UseAlways> path
    /// through such a type as the raw <attribute id>/<code> pair, the way
    /// the platform does: no configuration is there to name it.
    foreign: BTreeSet<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum MetadataObjectReferenceResolution {
    Unique(String),
    Ambiguous,
}

#[derive(Default)]
struct MetadataObjectReferenceIndexes {
    references: BTreeMap<String, String>,
    reused_references: BTreeMap<String, BTreeSet<String>>,
    resolutions: BTreeMap<String, MetadataObjectReferenceResolution>,
    // The form lookup uses a sorted set. Descriptor export needs declaration order.
    ordered_aliases: BTreeMap<String, Vec<String>>,
}

impl MetadataObjectReferenceIndexes {
    fn observe(&mut self, uuid: &str, reference: &str) {
        let key = uuid.to_ascii_lowercase();
        match self.resolutions.entry(key) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(MetadataObjectReferenceResolution::Unique(
                    reference.to_string(),
                ));
            }
            std::collections::btree_map::Entry::Occupied(mut entry) => {
                // The ordinary lookup keeps its insertion precedence. A form
                // can disambiguate a repeated child UUID by its owner.
                let paths = self
                    .reused_references
                    .entry(entry.key().clone())
                    .or_default();
                let ordered = self.ordered_aliases.entry(entry.key().clone()).or_default();
                if let MetadataObjectReferenceResolution::Unique(first) =
                    entry.insert(MetadataObjectReferenceResolution::Ambiguous)
                {
                    ordered.push(first.clone());
                    paths.insert(first);
                }
                if paths.insert(reference.to_owned()) {
                    ordered.push(reference.to_owned());
                }
            }
        }
    }

    fn insert(&mut self, uuid: String, reference: String) {
        self.observe(&uuid, &reference);
        self.references.insert(uuid, reference);
    }

    fn or_insert(&mut self, uuid: String, reference: String) {
        self.observe(&uuid, &reference);
        self.references.entry(uuid).or_insert(reference);
    }

    fn from_legacy(references: &BTreeMap<String, String>) -> Self {
        let mut indexes = Self::default();
        for (uuid, reference) in references {
            indexes.insert(uuid.clone(), reference.clone());
        }
        indexes
    }
}

/// Generated-type id -> the reference a spreadsheet's value type publishes for
/// it.
///
/// A MOXCEL value-type descriptor `{"#",<uuid>}` names a *generated* type, not
/// a metadata object: `Reports/АнализРаспределенияНДС/Templates/Таблица` stores
/// `fcd1e4a9-753c-4260-96ee-6b847c186dc5`, which is the `TypeId` of the
/// `DocumentRef.РаспределениеНДС` generated type, and the platform publishes
/// exactly that generated type's own name. The object-reference index is keyed
/// by the metadata object's uuid and so can never answer such a descriptor.
///
/// Only the kind the corpus evidences is carried: the same corpus's other
/// descriptor, `48fa9d68-ae46-4d76-988a-88927f7a0ca6`, is the
/// `DefinedType.ДенежнаяСуммаЛюбогоЗнака` generated type and the platform
/// publishes it as `<v8:TypeId>`, so every kind but `DocumentRef` is left to
/// the identity form rather than guessed. A type id the index resolves two
/// ways decides nothing and is left out.
fn build_moxel_generated_type_index(
    type_index: &BTreeMap<String, String>,
    type_index_collisions: &BTreeSet<String>,
) -> BTreeMap<String, String> {
    type_index
        .iter()
        .filter(|(type_id, _)| !type_index_collisions.contains(*type_id))
        .filter_map(|(type_id, reference)| {
            // A MOXCEL `{"#",<uuid>}` value type names a *reference* type, and
            // the index already spells which kind each generated type is, so
            // the kind is read rather than listed. Admitting only
            // `DocumentRef.` left every other family on `<v8:TypeId>`: over the
            // MOXCEL templates of ERP УХ 3.2.12.6, 1С:УТ 11.5.27.75,
            // Документооборот КОРП 3.0.21.3 and БСП demo the platform resolves
            // 22 `CatalogRef`, 2 `DocumentRef` and 1 `EnumRef`, and the only
            // `<v8:TypeId>` it publishes anywhere in those trees is a uuid that
            // names no configuration type at all.
            reference
                .strip_prefix("cfg:")
                .filter(|name| {
                    name.split_once('.')
                        .is_some_and(|(kind, _)| kind.ends_with("Ref"))
                })
                .map(|name| (type_id.clone(), name.to_string()))
        })
        .collect()
}

fn build_metadata_type_index_from_texts(rows: &[MetadataTextRow]) -> BTreeMap<String, String> {
    build_metadata_type_indexes_from_texts(rows).references
}

fn build_metadata_type_indexes_from_texts(rows: &[MetadataTextRow]) -> MetadataTypeIndexes {
    build_metadata_type_indexes_with_warnings(rows, |_| {})
}

// Base owners are not rendered during extension export, so a rejected layout
// would otherwise leave no diagnostic explaining the missing type names.
fn build_extension_type_indexes(rows: &[MetadataTextRow]) -> MetadataTypeIndexes {
    build_metadata_type_indexes_with_warnings(rows, |message| eprintln!("{message}"))
}

fn build_metadata_type_indexes_with_warnings(
    rows: &[MetadataTextRow],
    warn: impl FnMut(String),
) -> MetadataTypeIndexes {
    build_source_type_indexes(&eds_export::SourceRows::new(rows, None), warn)
}

fn build_source_type_indexes(
    sources: &eds_export::SourceRows<'_>,
    mut warn: impl FnMut(String),
) -> MetadataTypeIndexes {
    let rows = sources.texts;
    let mut indexes = MetadataTypeIndexes::default();
    let recalculation_refs = build_calculation_recalculation_reference_index(sources);
    for (type_id, qname) in DCS_BUILTIN_REFERENCE_TYPE_SETS {
        indexes.dcs.insert(
            (*type_id).to_string(),
            DcsTypeResolution::TypeSet {
                qname: (*qname).to_string(),
            },
        );
    }
    // Each row's generated types read in parallel, merged in row order (which
    // type id a collision keeps depends on it).
    let per_row = |row: &MetadataTextRow| {
        if !sources.may_own(row) {
            return (None, None);
        }
        let mut warning = None;
        let entries = recalculation_refs
            .get(&row.file_name)
            .and_then(|recalculation_ref| {
                parse_indexed_recalculation_generated_types_from_text(row, recalculation_ref)
            })
            .or_else(|| read_indexed_generated_types(row, |message| warning = Some(message)))
            .or_else(|| parse_indexed_generated_types_from_source_xml_text(&row.text));
        (entries, warning)
    };
    let found = parallel::install(|| rows.par_iter().map(per_row).collect::<Vec<_>>())
        .unwrap_or_else(|_| rows.iter().map(per_row).collect());
    for (entries, warning) in found {
        if let Some(message) = warning {
            warn(message);
        }
        let Some(entries) = entries else { continue };
        for entry in entries {
            let type_id = entry.type_id.to_ascii_lowercase();
            if indexes
                .references
                .insert(type_id.clone(), entry.reference.clone())
                .is_some()
            {
                indexes.reference_collisions.insert(type_id.clone());
            }
            let resolution = match entry.dcs_policy {
                GeneratedTypeDcsPolicy::KeepId => DcsTypeResolution::KeepId,
                GeneratedTypeDcsPolicy::Type => DcsTypeResolution::Type {
                    qname: entry.reference,
                },
                GeneratedTypeDcsPolicy::TypeSet => DcsTypeResolution::TypeSet {
                    qname: entry.reference,
                },
            };
            indexes.dcs.insert(type_id, resolution);
        }
    }
    indexes
}

#[allow(dead_code)]
fn parse_generated_type_entries_from_blob(
    blob: &[u8],
    uuid: &str,
) -> Option<Vec<(String, String)>> {
    let inflated = inflate_raw_deflate(blob).ok()?;
    let text = String::from_utf8(inflated).ok()?;
    let text = text.trim_start_matches('\u{feff}');
    let row = MetadataTextRow {
        file_name: uuid.to_string(),
        text: text.to_string(),
        object_code: parse_metadata_object_code(text),
        header: parse_metadata_header_from_text(text, uuid),
        kind: None,
        folder: None,
    };
    parse_generated_type_entries_from_text(&row)
}

fn parse_generated_type_entries_from_text(row: &MetadataTextRow) -> Option<Vec<(String, String)>> {
    parse_indexed_generated_types_from_text(row).map(|entries| {
        entries
            .into_iter()
            .map(|entry| (entry.type_id, entry.reference))
            .collect()
    })
}

fn parse_indexed_generated_types_from_text(
    row: &MetadataTextRow,
) -> Option<Vec<IndexedGeneratedType>> {
    read_indexed_generated_types(row, |_| {})
}

fn read_indexed_generated_types(
    row: &MetadataTextRow,
    warn: impl FnOnce(String),
) -> Option<Vec<IndexedGeneratedType>> {
    let text = row.text.as_str();
    let header = row.header.as_ref()?;
    let root_fields = split_1c_braced_fields(text, 0)?;
    let object_text = *root_fields.get(1)?;
    let fields = split_1c_braced_fields(object_text, 0)?;
    let Some(mut entries) = generated_types::index_owner(row, &root_fields, &fields, header) else {
        if let (Some(kind), Some(code)) = (row.kind.as_deref(), row.object_code)
            && ibcmd_format_schema::generated_types::OWNERS
                .iter()
                .any(|owner| owner.kind.xml_name() == kind)
        {
            warn(format!(
                "warning: {kind}.{}: cannot index generated types for owner revision {code} ({} fields)",
                header.name,
                fields.len()
            ));
        }
        return Some(Vec::new());
    };
    push_indexed_tabular_section_generated_types(&mut entries, text, &header.name);

    Some(entries)
}

/// The two generated types of every tabular section of an owner, so a form
/// attribute typed by one is written by name. ЛИМС КОРП
/// `Documents/лимсПретензия/Forms/ФормаДокумента` declares a column of type
/// `cfg:DocumentTabularSection.лимсПретензия.ОтветственныеЗаАнализ` and the
/// platform writes that name; without the entry the export wrote the bare
/// type id. The DCS resolution is left as it was (`KeepId`).
fn push_indexed_tabular_section_generated_types(
    entries: &mut Vec<IndexedGeneratedType>,
    text: &str,
    owner_name: &str,
) {
    const OWNER_KINDS: [(&str, &str); 10] = [
        ("cfg:CatalogRef.", "Catalog"),
        ("cfg:DocumentRef.", "Document"),
        (
            "cfg:ChartOfCharacteristicTypesRef.",
            OwnedFormFamily::ChartOfCharacteristicTypes.as_str(),
        ),
        ("cfg:ChartOfAccountsRef.", "ChartOfAccounts"),
        ("cfg:ChartOfCalculationTypesRef.", "ChartOfCalculationTypes"),
        ("cfg:ExchangePlanRef.", "ExchangePlan"),
        ("cfg:BusinessProcessRef.", "BusinessProcess"),
        ("cfg:TaskRef.", "Task"),
        ("cfg:DataProcessorObject.", "DataProcessor"),
        ("cfg:ReportObject.", "Report"),
    ];
    let Some(kind) = entries.iter().find_map(|entry| {
        OWNER_KINDS.iter().find_map(|(prefix, kind)| {
            (entry.reference.strip_prefix(prefix) == Some(owner_name)).then_some(*kind)
        })
    }) else {
        return;
    };
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(offset) = text[from..]
        .find(ibcmd_schema::metadata_storage_facts::GeneratedTabularSectionLayout::RECORD_START)
    {
        let start = from + offset;
        from = start + 4;
        let Some(end) = matching_1c_brace(bytes, start) else {
            continue;
        };
        let Some(fields) = split_1c_braced_fields(&text[start..=end], 0) else {
            continue;
        };
        if !ibcmd_schema::metadata_storage_facts::GeneratedTabularSectionLayout::record_is_valid(
            &fields,
        ) {
            continue;
        }
        let ids = fields[1..5]
            .iter()
            .map(|field| parse_uuid_field(field))
            .collect::<Option<Vec<_>>>();
        let Some(ids) = ids else { continue };
        let Some(name) = split_1c_braced_fields(fields[5].trim(), 0)
            .filter(|outer| ibcmd_schema::metadata_storage_facts::GeneratedTabularSectionLayout::header_wrapper_is_valid(outer))
            .and_then(|outer| split_1c_braced_fields(outer[1].trim(), 0))
            .filter(|header| ibcmd_schema::metadata_storage_facts::GeneratedTabularSectionLayout::header_is_valid(header))
            .and_then(|header| parse_information_register_quoted_string(header.get(2)?))
        else {
            continue;
        };
        found.push((ids, name));
    }
    for (ids, name) in found {
        for (type_id, prefix) in [(&ids[0], "TabularSection"), (&ids[2], "TabularSectionRow")] {
            entries.push(IndexedGeneratedType {
                type_id: type_id.clone(),
                reference: format!("cfg:{kind}{prefix}.{owner_name}.{name}"),
                dcs_policy: GeneratedTypeDcsPolicy::KeepId,
            });
        }
    }
}

/// The offset of the `}` that closes the `{` at `start`, skipping quoted
/// strings (whose `""` is an escaped quote).
fn matching_1c_brace(bytes: &[u8], start: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut quoted = false;
    let mut index = start;
    while index < bytes.len() {
        let byte = bytes[index];
        if quoted {
            if byte == b'"' {
                if bytes.get(index + 1) == Some(&b'"') {
                    index += 1;
                } else {
                    quoted = false;
                }
            }
        } else if byte == b'"' {
            quoted = true;
        } else if byte == b'{' {
            depth += 1;
        } else if byte == b'}' {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(index);
            }
        }
        index += 1;
    }
    None
}

fn parse_indexed_recalculation_generated_types_from_text(
    row: &MetadataTextRow,
    recalculation_ref: &CalculationRecalculationReference,
) -> Option<Vec<IndexedGeneratedType>> {
    let header = row.header.as_ref()?;
    if row.object_code != Some(4) || header.name != recalculation_ref.recalculation_name {
        return None;
    }
    let (fields, _, _) = recalculation_object_fields(&row.text, &row.file_name)?;
    let name = format!(
        "{}.{}",
        recalculation_ref.owner_name, recalculation_ref.recalculation_name
    );
    let mut entries = Vec::new();
    for (field_index, generated_type) in [
        (1usize, "RecalculationRecord"),
        (3, "RecalculationManager"),
        (5, "RecalculationRecordSet"),
    ] {
        push_indexed_generated_type(
            &mut entries,
            &fields,
            field_index,
            generated_type,
            &name,
            GeneratedTypeDcsPolicy::Type,
        );
    }
    (entries.len() == 3).then_some(entries)
}

mod generated_types {
    //! The revision number belongs to an owner family. Only a matching layout
    //! can give a type UUID its Designer name.
    use super::{
        IndexedGeneratedType, MetadataHeader, MetadataTextRow, generated_type_dcs_policy,
        metadata_header_field_index, parse_information_register_non_zero_uuid, parse_uuid_field,
        parse_wrapped_register_owner_header, push_indexed_generated_type,
    };
    use ibcmd_format_schema::{ObjectKind, SlotAccounting, generated_types as schema};
    use std::collections::BTreeSet;

    fn valid_pairs(
        kind: ObjectKind,
        slots: &[SlotAccounting],
        fields: &[&str],
        expected: &MetadataHeader,
    ) -> bool {
        use ObjectKind::*;
        use SlotAccounting::*;
        if kind == CalculationRegister {
            let mut ids = BTreeSet::new();
            for (slot, raw) in slots.iter().zip(fields) {
                match slot {
                    WrappedHeader => {
                        let parsed = parse_wrapped_register_owner_header(raw);
                        if parsed.as_ref() != Some(expected) {
                            return false;
                        }
                    }
                    GeneratedTypeId(_) | GeneratedValueId(_) => {
                        let Some(id) = parse_information_register_non_zero_uuid(raw) else {
                            return false;
                        };
                        if !ids.insert(id.to_ascii_lowercase()) {
                            return false;
                        }
                    }
                    _ if metadata_header_field_index(&[*raw], &expected.uuid).is_some() => {
                        return false;
                    }
                    _ => {}
                }
            }
        }
        let check_all = matches!(
            kind,
            Sequence | ChartOfAccounts | ChartOfCalculationTypes | ChartOfCharacteristicTypes
        );
        slots.iter().zip(fields).all(|(slot, raw)| match slot {
            GeneratedTypeId(_) | GeneratedValueId(_) if check_all => {
                parse_uuid_field(raw).is_some()
            }
            GeneratedTypeId("Record") if kind == InformationRegister => {
                parse_uuid_field(raw).is_some()
            }
            ConstDefault(value) if kind == AccountingRegister => raw.trim() == *value,
            WrappedHeader if kind == SettingsStorage => {
                parse_wrapped_register_owner_header(raw).as_ref() == Some(expected)
            }
            _ => true,
        })
    }

    pub(super) fn index_owner(
        row: &MetadataTextRow,
        root: &[&str],
        fields: &[&str],
        header: &MetadataHeader,
    ) -> Option<Vec<IndexedGeneratedType>> {
        let code = row.object_code?;
        let position = metadata_header_field_index(fields, &row.file_name);
        let mut entries = Vec::new();
        let tag = fields.first()?.trim();
        let (owner, slots) = if let Some(index) = position {
            if tag.parse::<u32>().ok()? != code {
                return None;
            }
            schema::layout(tag, fields.len(), index).or_else(|| {
                schema::partial_layout(
                    row.kind.as_deref()?,
                    tag,
                    fields.len(),
                    index,
                    matches!(root, [_, _]),
                )
            })?
        } else {
            schema::detached_processor(row.kind.as_deref()?, root.first()?.trim(), code, fields)?
        };
        if !valid_pairs(owner.kind, slots, fields, header) {
            return None;
        }
        for (index, slot) in slots.iter().enumerate() {
            let SlotAccounting::GeneratedTypeId(category) = *slot else {
                continue;
            };
            if !owner.indexes(category) {
                continue;
            }
            let produced = owner.types.iter().find(|p| p.category == category)?;
            push_indexed_generated_type(
                &mut entries,
                fields,
                index,
                produced.designer_type_prefix,
                &header.name,
                generated_type_dcs_policy(Some(category)),
            );
        }
        Some(entries)
    }
}

fn parse_indexed_generated_types_from_source_xml_text(
    text: &str,
) -> Option<Vec<IndexedGeneratedType>> {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    if !text.starts_with('<') || !text.contains("GeneratedType") {
        return None;
    }

    let mut reader = NsReader::from_str(text);
    reader.config_mut().trim_text(true);
    let mut entries = Vec::new();
    let mut current_name = None::<String>;
    let mut current_category = None::<String>;
    let mut in_generated_type = false;
    let mut in_type_id = false;

    loop {
        match reader.read_event().ok()? {
            Event::Start(event) => {
                let (_, local) = reader.resolve_element(event.name());
                let local = local.as_ref();
                if local == b"GeneratedType" {
                    current_name = xml_attribute_value_ns(&reader, &event, "name")?;
                    current_category = xml_attribute_value_ns(&reader, &event, "category")?;
                    in_generated_type = current_name.is_some();
                } else if in_generated_type && local == b"TypeId" {
                    in_type_id = true;
                }
            }
            Event::Empty(event) => {
                let (_, local) = reader.resolve_element(event.name());
                if local.as_ref() == b"GeneratedType" {
                    current_name = None;
                    current_category = None;
                    in_generated_type = false;
                    in_type_id = false;
                }
            }
            Event::Text(event) => {
                if in_generated_type
                    && in_type_id
                    && let Some(name) = current_name.as_ref()
                    && let Ok(type_id) = event.decode()
                {
                    let type_id = type_id.trim();
                    if is_uuid_text(type_id) {
                        entries.push(IndexedGeneratedType {
                            type_id: type_id.to_string(),
                            reference: format!("cfg:{name}"),
                            dcs_policy: generated_type_dcs_policy(current_category.as_deref()),
                        });
                    }
                }
            }
            Event::End(event) => {
                let (_, local) = reader.resolve_element(event.name());
                let local = local.as_ref();
                if local == b"TypeId" {
                    in_type_id = false;
                } else if local == b"GeneratedType" {
                    current_name = None;
                    current_category = None;
                    in_generated_type = false;
                    in_type_id = false;
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }

    if entries.is_empty() {
        None
    } else {
        Some(entries)
    }
}

/// Adds the foreign generated types (never overriding a storage-defined id).
/// Below compatibility 8.3.23 the platform writes the AnyIBRef type set as
/// cfg:AnyRef (see `compatibility_mode_spells_any_ref`) -- a .cf export and an
/// infobase export alike (the streamed path used to skip it).
fn respell_any_ib_ref_by_compatibility(
    indexes: &mut MetadataTypeIndexes,
    texts: &[MetadataTextRow],
    source_version: InfobaseConfigSourceVersion,
) {
    if compatibility_mode_spells_any_ref(
        configuration_compatibility_mode_from_texts(texts, source_version).as_deref(),
    ) {
        let foreign_before = std::mem::take(&mut indexes.foreign);
        merge_foreign_type_references(
            indexes,
            &ForeignReferences {
                objects: BTreeMap::new(),
                external_report_owner: None,
                external_help_owner: None,
                types: vec![(
                    ANY_IB_REF_TYPE_ID.to_owned(),
                    "cfg:AnyRef".to_owned(),
                    "TypeSet".to_owned(),
                )],
            },
        );
        indexes.foreign = foreign_before;
    }
}

fn merge_foreign_type_references(indexes: &mut MetadataTypeIndexes, foreign: &ForeignReferences) {
    for (type_id, reference, category) in &foreign.types {
        let type_id = type_id.to_ascii_lowercase();
        if indexes.references.contains_key(&type_id) {
            continue;
        }
        // Both spellings: a form attribute may carry the id or, in an object
        // rebuilt from its own XML, the name the reference table resolved to.
        indexes.foreign.insert(type_id.clone());
        indexes.foreign.insert(reference.clone());
        // "TypeSet" names a platform type set the foreign context spells
        // differently from the built-in table (`AnyIBRef` → `AnyRef`).
        if category == "TypeSet" {
            indexes
                .references
                .insert(type_id.clone(), reference.clone());
            indexes.dcs.insert(
                type_id,
                DcsTypeResolution::TypeSet {
                    qname: reference.clone(),
                },
            );
            continue;
        }
        // A configuration object the configuration being written does not
        // define: its name lives only in the object's own `copyinfo`, and the
        // platform writes such a reference as `<v8:TypeId>`, never by name.
        // Naming it here made `cf export` of an external object disagree with
        // the platform on every configuration reference it carries, and made
        // the base-free compiler's own re-export disagree with its input tree.
        indexes
            .dcs
            .entry(type_id)
            .or_insert(DcsTypeResolution::KeepId);
    }
}

fn generated_type_dcs_policy(category: Option<&str>) -> GeneratedTypeDcsPolicy {
    match category {
        Some("DefinedType") => GeneratedTypeDcsPolicy::KeepId,
        Some("Characteristic") => GeneratedTypeDcsPolicy::TypeSet,
        _ => GeneratedTypeDcsPolicy::Type,
    }
}

fn xml_attribute_value_ns(
    reader: &NsReader<&[u8]>,
    event: &quick_xml::events::BytesStart<'_>,
    name: &str,
) -> Option<Option<String>> {
    for attribute in event.attributes().with_checks(false) {
        let attribute = attribute.ok()?;
        let (_, local) = reader.resolve_attribute(attribute.key);
        if local.as_ref() == name.as_bytes() {
            return Some(Some(
                attribute
                    .decode_and_unescape_value(reader.decoder())
                    .ok()?
                    .into_owned(),
            ));
        }
    }
    Some(None)
}

fn push_indexed_generated_type(
    entries: &mut Vec<IndexedGeneratedType>,
    fields: &[&str],
    index: usize,
    generated_type: &str,
    name: &str,
    dcs_policy: GeneratedTypeDcsPolicy,
) {
    if let Some(type_id) = fields.get(index).copied().and_then(parse_uuid_field) {
        entries.push(IndexedGeneratedType {
            type_id,
            reference: format!("cfg:{generated_type}.{name}"),
            dcs_policy,
        });
    }
}

fn classify_unextracted_metadata_row(
    row: &MetadataTextRow,
    form_refs: &BTreeMap<String, FormSourceReference>,
) -> MetadataSourceExtractionDiagnostic {
    let (class, family, signature) = if row.file_name.contains(METADATA_NAME_SEPARATOR) {
        (
            MetadataSourceFailureClass::Unsupported,
            "unknown",
            "file_name_separator",
        )
    } else if row.object_code.is_none() {
        (
            MetadataSourceFailureClass::Malformed,
            "unknown",
            "object_code_missing",
        )
    } else if row.header.is_none() {
        (
            MetadataSourceFailureClass::Malformed,
            row.kind.as_deref().unwrap_or("unknown"),
            "header_missing",
        )
    } else if row.kind.is_none() || row.folder.is_none() {
        (
            MetadataSourceFailureClass::Unsupported,
            "unknown",
            "family_unrecognized",
        )
    } else if is_direct_code14_form_metadata_text(&row.text, &row.file_name)
        && form_refs
            .get(&row.file_name)
            .is_none_or(|form_ref| form_ref.kind != OWNER_GRAPH_FORM_KIND)
    {
        (
            MetadataSourceFailureClass::Unresolved,
            "Form",
            "direct_form_owner_missing",
        )
    } else {
        (
            MetadataSourceFailureClass::Unknown,
            row.kind.as_deref().unwrap_or("unknown"),
            "legacy_option_none",
        )
    };
    MetadataSourceExtractionDiagnostic::legacy_option_none(class, family, signature)
}

fn contains_wrapped_metadata_object_code(text: &str, code: u32, uuid: &str) -> bool {
    let marker = format!("{{1,0,{uuid}}}");
    let code_marker = format!("{{{code},");
    text.contains(&marker) && text.contains(&code_marker)
}

/// Read the routing fields from the same revisions as the IR, without building
/// a second descriptor tree. An unknown numeric type still identifies a
/// template, so its existing body-based fallback remains available.
struct TemplateDeclaration {
    common: bool,
    template_type: Option<&'static str>,
}

impl MetadataTextRow {
    fn template_declaration(&self) -> Option<TemplateDeclaration> {
        self.object_code?;
        let fields = metadata_object_fields(&self.text)?;
        let declaration = template_fields(&fields, &self.file_name)?;
        if !declaration.common
            && contains_wrapped_metadata_object_code(&self.text, 9, &self.file_name)
        {
            return None;
        }
        Some(declaration)
    }
}

fn template_fields(fields: &[&str], uuid: &str) -> Option<TemplateDeclaration> {
    use ibcmd_format_schema::SlotAccounting::{ConstDefault, Field, Header};
    use ibcmd_format_schema::{basic_template, common_template};

    let tag = fields.first()?.trim();
    let (common, revision) = if let Some(owned) = basic_template::record_revision(tag) {
        (false, owned)
    } else {
        (true, common_template::record_revision(tag)?)
    };
    // The revision 2 index also sees rows with a trailing zero inside the
    // payload. The full IR decoder validates the enclosing record on export.
    if fields.len() < revision.arity
        || (revision != &basic_template::BASE.revision && fields.len() != revision.arity)
    {
        return None;
    }
    let header_index = metadata_header_field_index(fields, uuid)?;
    let mut template_type = None;
    for (index, (&slot, field)) in revision.slots.iter().zip(fields).enumerate() {
        let value = field.trim();
        match slot {
            Header if index != header_index => return None,
            Field(basic_template::F_TEMPLATE_TYPE) => {
                if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                template_type = basic_template::TEMPLATE_TYPE_VALUES
                    .from_brace(value)
                    .and_then(|entry| entry.xml);
            }
            Field(
                ibcmd_format_schema::md_object::F_ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR,
            ) => {
                ibcmd_format_schema::md_object::ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR_VALUES
                    .from_brace(value)?;
            }
            ConstDefault(expected) if value != expected => return None,
            _ => {}
        }
    }
    Some(TemplateDeclaration {
        common,
        template_type,
    })
}

/// Index consumers see partial records as well as complete descriptors. Use
/// the same slots as the IR codec without requiring a complete header tail.
fn defined_type_slot(slot: ibcmd_format_schema::SlotAccounting) -> Option<usize> {
    ibcmd_format_schema::defined_type::BASE
        .revision
        .slots
        .iter()
        .position(|stored| *stored == slot)
}

struct DefinedTypeIndexFields<'a> {
    type_id: &'a str,
    value_id: &'a str,
    header: Option<&'a str>,
    pattern: &'a str,
}

impl<'a> DefinedTypeIndexFields<'a> {
    fn from_row(row: &'a MetadataTextRow) -> Option<Self> {
        use ibcmd_format_schema::{SlotAccounting, defined_type};

        let fields = metadata_object_fields(&row.text)?;
        let field = |slot| fields.get(defined_type_slot(slot)?).copied();
        let header = defined_type_slot(SlotAccounting::Header)?;
        let pattern = field(SlotAccounting::Field(defined_type::F_TYPE))?;
        if metadata_header_field_index(&fields, &row.file_name)? != header
            || !pattern.starts_with(r#"{"Pattern""#)
        {
            return None;
        }

        let readable = field(SlotAccounting::RevisionTag)?
            == defined_type::BASE.revision.revision_tag
            && row.header.is_some();
        Some(Self {
            type_id: field(SlotAccounting::GeneratedTypeId(defined_type::KIND))?,
            value_id: field(SlotAccounting::GeneratedValueId(defined_type::KIND))?,
            header: readable.then_some(*fields.get(header)?),
            pattern,
        })
    }

    fn value_types(
        &self,
        uuid: &str,
        type_index: &BTreeMap<String, String>,
    ) -> Option<Vec<ConstantValueType>> {
        // Discovery accepts either marker, while member lookup requires the
        // ordinary identity of the requested descriptor.
        if !self.header?.contains(&format!("{{1,0,{uuid}}}")) {
            return None;
        }
        let values = parse_metadata_type_pattern(self.pattern, type_index)?;
        // An adopted defined type can keep no type of its own.
        if values.is_empty() && extension::active().is_none() && self.pattern != r#"{"Pattern"}"# {
            return None;
        }
        Some(values)
    }

    fn generated_type_id(&self) -> Option<&str> {
        (is_uuid_text(self.type_id) && is_uuid_text(self.value_id)).then_some(self.type_id)
    }
}

fn metadata_object_fields(text: &str) -> Option<Vec<&str>> {
    let root_fields = split_1c_braced_fields(text, 0)?;
    let object_text = *root_fields.get(1)?;
    split_1c_braced_fields(object_text, 0)
}

/// The index of the field carrying the object's own header tuple.
///
/// The tuple's third member is the object's uuid and its second is always
/// `0`; the first member tracks the layout of the header block the tuple
/// opens. Two are observed on platform 8.3.27.2214:
///
/// * `{1,0,<uuid>}` opens the eight-member block -- uuid tuple, `Name`,
///   `Synonym`, `Comment`, then a four-member tail `0,0,<nil uuid>,0`. This
///   is what УТ, БСП and the full ERP УХ write, and the only one the reader
///   knew.
/// * `{0,0,<uuid>}` opens a four-member block that stops after `Comment`.
///   ERP УХ's `Web_Service` and `MDM_Management` write their `Русский`
///   language this way (uuid `1912dfb1-c8bc-4fec-b692-b2d9660f569b`, 91
///   packed bytes), while the same platform writes the full ERP УХ's own
///   `Русский` (`0663bf5b-…`) as an eight-member block. Refusing the short
///   spelling dropped the object whole, and with it `ConfigDumpInfo.xml`,
///   which is written only when every entry of the platform's `versions`
///   inventory routes.
///
/// The long spelling is looked up first, so no record that already carried
/// one can change index.
fn metadata_header_field_index(fields: &[&str], uuid: &str) -> Option<usize> {
    let position = |marker: String| fields.iter().position(move |field| field.contains(&marker));
    position(format!("{{1,0,{uuid}}}")).or_else(|| position(format!("{{0,0,{uuid}}}")))
}

/// Locates the opening `{` of the counted 1C record block whose first
/// member's own content begins at `content_start` -- the position several
/// call sites reach by `text.find`-ing a marker such as `{1,0,<uuid>}` and
/// then wanting the enclosing `{<N>,<ws><marker>...}` block's start.
///
/// `N` is a layout tag whose value varies by object and platform revision
/// (see `metadata_header_field_index` for the two header-block spellings
/// it most commonly gates: an eight-member block opened by `{1,0,<uuid>}`
/// with a nine-member sibling that carries one extra trailing `0`, and
/// likewise a four/eight-member pair opened by `{0,0,<uuid>}`). Callers
/// used to `rfind` one specific literal like `"{3,"`; that finds the wrong
/// occurrence -- or none at all -- whenever a record's actual count
/// differs from whichever value the call site was written against, which
/// is exactly the fixed-arity defect this project keeps rediscovering.
/// Reading the digits back from the text instead of assuming one of them
/// closes every observed variant at once, including the case where an
/// outer wrapper happens to share the same leading digit as the inner one
/// (a plain `rfind` would then latch onto the inner, closer match).
fn enclosing_counted_block_start(text: &str, content_start: usize) -> Option<usize> {
    let prefix = text.get(..content_start)?;
    let trimmed = prefix.trim_end_matches(|ch: char| ch.is_ascii_whitespace());
    let after_comma = trimmed.strip_suffix(',')?;
    let digit_count = after_comma
        .chars()
        .rev()
        .take_while(|ch| ch.is_ascii_digit())
        .count();
    if digit_count == 0 {
        return None;
    }
    let before_digits = &after_comma[..after_comma.len() - digit_count];
    before_digits
        .ends_with('{')
        .then(|| before_digits.len() - 1)
}

fn field_starts_with(field: Option<&&str>, prefix: &str) -> bool {
    field
        .map(|value| value.trim_start().starts_with(prefix))
        .unwrap_or(false)
}

fn field_is_quoted_string(field: Option<&&str>) -> bool {
    field
        .map(|value| {
            let value = value.trim();
            value.len() >= 2 && value.starts_with('"') && value.ends_with('"')
        })
        .unwrap_or(false)
}

fn parse_exchange_plan_u32(value: &str) -> Option<u32> {
    u32::try_from(parse_information_register_usize(value)?).ok()
}

fn resolve_journal_document_reference(
    uuid: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<String> {
    let mut matches = object_refs
        .iter()
        .filter(|(candidate, _)| candidate.eq_ignore_ascii_case(uuid));
    let (_, reference) = matches.next()?;
    (matches.next().is_none() && !reference.is_empty()).then_some(reference.clone())
}

fn recalculation_object_fields<'a>(
    text: &'a str,
    uuid: &str,
) -> Option<(Vec<&'a str>, &'a str, &'a str)> {
    let root_fields = split_1c_braced_fields(text, 0)?;
    if root_fields.len() != 4 || root_fields.first()?.trim() != "1" {
        return None;
    }
    let fields = split_1c_braced_fields(root_fields.get(1)?, 0)?;
    let dimension_fields = split_1c_braced_fields(root_fields.get(3)?, 0)?;
    let dimension_count = dimension_fields.get(1)?.trim().parse::<usize>().ok()?;
    if fields.len() != 9
        || fields.first()?.trim() != "4"
        || metadata_header_field_index(&fields, uuid) != Some(7)
        || !is_recalculation_header_field(fields.get(7)?, uuid)
        || fields.get(8)?.trim() != "1"
        || !matches!(root_fields.get(2)?.trim(), "0" | "1")
        || dimension_fields.first()?.trim() != RECALCULATION_DIMENSION_LIST_MARKER
        || dimension_fields.len() != dimension_count + 2
        || !fields
            .iter()
            .skip(1)
            .take(6)
            .all(|field| parse_non_zero_uuid(field.trim()).is_some())
    {
        return None;
    }
    Some((fields, root_fields.get(2)?, root_fields.get(3)?))
}

fn is_recalculation_header_field(field: &str, uuid: &str) -> bool {
    let Some(wrapper) = split_1c_braced_fields(field, 0) else {
        return false;
    };
    if wrapper.len() != 2 || wrapper[0].trim() != "0" {
        return false;
    }
    let Some(header_fields) = split_1c_braced_fields(wrapper[1], 0) else {
        return false;
    };
    header_fields.first().map(|field| field.trim()) == Some("3")
        && metadata_header_field_index(&header_fields, uuid) == Some(1)
        && parse_metadata_header_from_text(wrapper[1], uuid).is_some()
}

fn split_information_register_braced_fields(value: &str) -> Option<Vec<&str>> {
    let value = value.trim();
    if scan_1c_braced_value(value, 0)? != value.len() {
        return None;
    }
    split_1c_braced_fields(value, 0)
}

fn parse_information_register_usize(value: &str) -> Option<usize> {
    let value = value.trim();
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

fn parse_information_register_uuid(value: &str) -> Option<String> {
    let value = value.trim();
    if value.len() != 36
        || value.bytes().enumerate().any(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte != b'-',
            _ => !byte.is_ascii_hexdigit(),
        })
    {
        return None;
    }
    Some(value.to_string())
}

#[expect(
    clippy::result_large_err,
    reason = "moved verbatim in #559; cleanup later"
)]
fn decode_owner_graph<'a>(
    family: owner_graph::OwnerGraphFamily,
    text: &'a str,
    expected_header: &MetadataHeader,
) -> std::result::Result<owner_graph::DecodedOwnerGraph<'a>, MetadataSourceExtractionDiagnostic> {
    let layout = family.layout();
    let root = split_information_register_braced_fields(text.trim_start_matches('\u{feff}'))
        .ok_or_else(|| {
            owner_graph_extraction_diagnostic(
                family,
                owner_graph::OwnerGraphDiagnosticKind::RootBracedShape,
                None,
                None,
                None,
            )
        })?;
    if root.first().map(|value| value.trim()) != Some(owner_graph::ROOT_DISCRIMINATOR) {
        return Err(owner_graph_extraction_diagnostic(
            family,
            owner_graph::OwnerGraphDiagnosticKind::RootShape,
            None,
            None,
            None,
        ));
    }
    // Catalog properties were historically exposed by a compact source row:
    // `{1,{<61 owner fields>}}`.  It contains no child inventory at all, so
    // it is not a permissive alternative to a malformed full owner graph.
    // Admit only this separately evidenced Catalog layout and materialize its
    // *declared empty* collections with the normal schema provenance.  Every
    // other family, arity, count and collection marker remains fail-closed.
    let collections = if root.len() == layout.collection_markers.len() + 3 {
        if root[2].trim() != layout.root_collection_count_token {
            return Err(owner_graph_extraction_diagnostic(
                family,
                owner_graph::OwnerGraphDiagnosticKind::RootCollectionCount,
                Some(2),
                None,
                None,
            ));
        }
        root[3..]
            .iter()
            .zip(layout.collection_layouts())
            .map(|(raw, collection_layout)| {
                decode_owner_graph_collection(family, raw, *collection_layout).map_err(
                    |mut error| {
                        error.collection_role = Some(collection_layout.role.as_str().to_owned());
                        error
                    },
                )
            })
            .collect::<std::result::Result<Vec<_>, _>>()?
    } else if matches!(family, owner_graph::OwnerGraphFamily::Catalog) && root.len() == 2 {
        layout
            .collection_layouts()
            .iter()
            .map(|layout| {
                owner_graph::DecodedOwnerCollection::new(
                    Vec::new(),
                    owner_graph::OwnerCollectionProvenance::from_layout(*layout),
                )
            })
            .collect()
    } else {
        return Err(owner_graph_extraction_diagnostic(
            family,
            owner_graph::OwnerGraphDiagnosticKind::RootShape,
            None,
            None,
            None,
        ));
    };

    let fields = split_information_register_braced_fields(root[1]).ok_or_else(|| {
        owner_graph_extraction_diagnostic(
            family,
            owner_graph::OwnerGraphDiagnosticKind::OwnerFieldsBracedShape,
            None,
            None,
            None,
        )
    })?;
    let catalog_root_layout = matches!(family, owner_graph::OwnerGraphFamily::Catalog)
        .then(|| owner_graph::CatalogPhysicalSchema::root_layout(root.len(), fields.len()))
        .flatten();
    if fields.len() != layout.owner_field_count
        && !matches!(
            catalog_root_layout,
            Some(owner_graph::CatalogRootLayout::CompactLegacy)
        )
    {
        return Err(owner_graph_extraction_diagnostic(
            family,
            owner_graph::OwnerGraphDiagnosticKind::OwnerFieldCount,
            None,
            None,
            None,
        ));
    }
    if !fields.first().is_some_and(|value| {
        layout
            .owner_discriminators
            .iter()
            .any(|candidate| value.trim() == *candidate)
    }) {
        return Err(owner_graph_extraction_diagnostic(
            family,
            owner_graph::OwnerGraphDiagnosticKind::OwnerDiscriminator,
            Some(0),
            None,
            None,
        ));
    }
    if let Some((field_index, _)) =
        layout
            .owner_reserved_fields
            .iter()
            .find(|(field_index, expected)| {
                fields.get(*field_index).map(|value| value.trim()) != Some(*expected)
            })
    {
        return Err(owner_graph_extraction_diagnostic(
            family,
            owner_graph::OwnerGraphDiagnosticKind::OwnerReservedField,
            Some(*field_index),
            None,
            None,
        ));
    }

    let parsed_header = match layout.owner_header_encoding {
        owner_graph::OwnerHeaderEncoding::Direct => {
            parse_information_register_owner_header(fields[layout.owner_header_slot])
        }
        owner_graph::OwnerHeaderEncoding::Wrapped => {
            parse_wrapped_register_owner_header(fields[layout.owner_header_slot])
        }
    }
    .ok_or_else(|| {
        owner_graph_extraction_diagnostic(
            family,
            owner_graph::OwnerGraphDiagnosticKind::OwnerHeaderShape,
            Some(layout.owner_header_slot),
            None,
            Some(owner_graph::OwnerGraphReference::OwnerHeader),
        )
    })?;
    if !parsed_header
        .uuid
        .eq_ignore_ascii_case(&expected_header.uuid)
        || parsed_header.name != expected_header.name
        || parsed_header.synonyms != expected_header.synonyms
        || parsed_header.comment != expected_header.comment
    {
        return Err(owner_graph_extraction_diagnostic(
            family,
            owner_graph::OwnerGraphDiagnosticKind::OwnerHeaderMismatch,
            Some(layout.owner_header_slot),
            None,
            Some(owner_graph::OwnerGraphReference::OwnerHeader),
        ));
    }
    if metadata_header_field_index(&fields, &expected_header.uuid) != Some(layout.owner_header_slot)
        || layout.owner_header_unique
            && fields
                .iter()
                .filter(|field| {
                    metadata_header_field_index(&[**field], &expected_header.uuid) == Some(0)
                })
                .count()
                != 1
    {
        return Err(owner_graph_extraction_diagnostic(
            family,
            owner_graph::OwnerGraphDiagnosticKind::OwnerHeaderPlacement,
            Some(layout.owner_header_slot),
            None,
            Some(owner_graph::OwnerGraphReference::OwnerHeader),
        ));
    }

    let mut identities = owner_graph::OwnerIdentityLedger::new(parsed_header.uuid.clone());
    let mut generated_types = Vec::with_capacity(layout.generated_types.len());
    for generated in layout.generated_types {
        let type_id = decode_owner_graph_uuid(
            fields[generated.type_slot],
            family,
            generated.type_slot,
            owner_graph::OwnerGraphDiagnosticKind::GeneratedTypeUuidSyntax,
            owner_graph::OwnerGraphDiagnosticKind::GeneratedTypeNilUuid,
            owner_graph::OwnerGraphReference::GeneratedType,
        )?;
        identities
            .insert_generated(
                type_id.clone(),
                generated.type_slot,
                owner_graph::GeneratedIdentityRole::Type,
            )
            .map_err(|collision| owner_graph_collision_diagnostic(family, collision))?;
        let value_id = decode_owner_graph_uuid(
            fields[generated.value_slot],
            family,
            generated.value_slot,
            owner_graph::OwnerGraphDiagnosticKind::GeneratedValueUuidSyntax,
            owner_graph::OwnerGraphDiagnosticKind::GeneratedValueNilUuid,
            owner_graph::OwnerGraphReference::GeneratedValue,
        )?;
        identities
            .insert_generated(
                value_id.clone(),
                generated.value_slot,
                owner_graph::GeneratedIdentityRole::Value,
            )
            .map_err(|collision| owner_graph_collision_diagnostic(family, collision))?;
        generated_types.push(owner_graph::DecodedGeneratedType::new(
            *generated,
            &parsed_header.name,
            type_id,
            value_id,
        ));
    }
    let generated_types =
        owner_graph::order_generated_types(family, generated_types).map_err(|_| {
            owner_graph_extraction_diagnostic(
                family,
                owner_graph::OwnerGraphDiagnosticKind::EdtFeatureOrder,
                None,
                None,
                None,
            )
        })?;
    Ok(owner_graph::DecodedOwnerGraph {
        generated_types,
        identities,
        owner_fields: fields,
        collections,
    })
}

fn decode_owner_graph_for_family_parser<'a>(
    family: owner_graph::OwnerGraphFamily,
    text: &'a str,
    expected_header: &MetadataHeader,
    diagnostic: &mut Option<MetadataSourceExtractionDiagnostic>,
) -> Option<owner_graph::DecodedOwnerGraph<'a>> {
    match decode_owner_graph(family, text, expected_header) {
        Ok(decoded) => Some(decoded),
        Err(error) => {
            *diagnostic = Some(error);
            None
        }
    }
}

const OWNER_GRAPH_FORM_KIND: &str = "Form";

#[expect(
    clippy::result_large_err,
    reason = "moved verbatim in #559; cleanup later"
)]
fn decode_owner_graph_collection<'a>(
    family: owner_graph::OwnerGraphFamily,
    raw: &'a str,
    collection_layout: owner_graph::OwnerCollectionLayout,
) -> std::result::Result<owner_graph::DecodedOwnerCollection<'a>, MetadataSourceExtractionDiagnostic>
{
    let collection_index = collection_layout.index;
    let fields = split_information_register_braced_fields(raw).ok_or_else(|| {
        owner_graph_extraction_diagnostic(
            family,
            owner_graph::OwnerGraphDiagnosticKind::CollectionBracedShape,
            None,
            Some(collection_index),
            None,
        )
    })?;
    if fields.len() < 2 {
        return Err(owner_graph_extraction_diagnostic(
            family,
            owner_graph::OwnerGraphDiagnosticKind::CollectionMinimumShape,
            None,
            Some(collection_index),
            None,
        ));
    }
    if !fields[0]
        .trim()
        .eq_ignore_ascii_case(collection_layout.marker)
    {
        return Err(owner_graph_extraction_diagnostic(
            family,
            owner_graph::OwnerGraphDiagnosticKind::CollectionMarker,
            None,
            Some(collection_index),
            Some(owner_graph::OwnerGraphReference::CollectionMarker),
        ));
    }
    let count = parse_information_register_usize(fields[1]).ok_or_else(|| {
        owner_graph_extraction_diagnostic(
            family,
            owner_graph::OwnerGraphDiagnosticKind::CollectionCount,
            None,
            Some(collection_index),
            None,
        )
    })?;
    if count.checked_add(2) != Some(fields.len()) {
        return Err(owner_graph_extraction_diagnostic(
            family,
            owner_graph::OwnerGraphDiagnosticKind::CollectionCountMismatch,
            None,
            Some(collection_index),
            None,
        ));
    }
    Ok(owner_graph::DecodedOwnerCollection::new(
        fields[2..].to_vec(),
        owner_graph::OwnerCollectionProvenance::from_layout(collection_layout),
    ))
}

#[expect(
    clippy::result_large_err,
    reason = "moved verbatim in #559; cleanup later"
)]
fn decode_owner_graph_uuid(
    raw: &str,
    family: owner_graph::OwnerGraphFamily,
    field_index: usize,
    syntax: owner_graph::OwnerGraphDiagnosticKind,
    nil: owner_graph::OwnerGraphDiagnosticKind,
    reference: owner_graph::OwnerGraphReference,
) -> std::result::Result<String, MetadataSourceExtractionDiagnostic> {
    let uuid = parse_information_register_uuid(raw).ok_or_else(|| {
        owner_graph_extraction_diagnostic(family, syntax, Some(field_index), None, Some(reference))
    })?;
    if information_register_uuid_is_zero(&uuid) {
        return Err(owner_graph_extraction_diagnostic(
            family,
            nil,
            Some(field_index),
            None,
            Some(reference),
        ));
    }
    Ok(uuid)
}

fn owner_graph_collision_diagnostic(
    family: owner_graph::OwnerGraphFamily,
    collision: owner_graph::OwnerIdentityCollision,
) -> MetadataSourceExtractionDiagnostic {
    let mut diagnostic = owner_graph_extraction_diagnostic(
        family,
        owner_graph::OwnerGraphDiagnosticKind::DuplicateIdentity,
        Some(collision.field_index),
        None,
        None,
    );
    diagnostic.offending_reference = Some(collision.previous.diagnostic_reference().to_owned());
    diagnostic
}

fn owner_graph_extraction_diagnostic(
    family: owner_graph::OwnerGraphFamily,
    kind: owner_graph::OwnerGraphDiagnosticKind,
    field_index: Option<usize>,
    collection_index: Option<usize>,
    reference: Option<owner_graph::OwnerGraphReference>,
) -> MetadataSourceExtractionDiagnostic {
    let (class, parser_stage, structural_signature) = kind.facts();
    let class = match class {
        owner_graph::OwnerGraphDiagnosticClass::Malformed => MetadataSourceFailureClass::Malformed,
        owner_graph::OwnerGraphDiagnosticClass::Unsupported => {
            MetadataSourceFailureClass::Unsupported
        }
        owner_graph::OwnerGraphDiagnosticClass::Invariant => MetadataSourceFailureClass::Invariant,
    };
    let mut diagnostic = MetadataSourceExtractionDiagnostic::new(
        class,
        family.as_str(),
        parser_stage,
        structural_signature,
    );
    diagnostic.field_index = field_index;
    diagnostic.collection_index = collection_index;
    diagnostic.offending_reference = reference.map(|value| value.as_str().to_owned());
    diagnostic
}

fn parse_information_register_non_zero_uuid(value: &str) -> Option<String> {
    let value = parse_information_register_uuid(value)?;
    (!information_register_uuid_is_zero(&value)).then_some(value)
}

fn parse_information_register_quoted_string(value: &str) -> Option<String> {
    let value = value.trim();
    let (parsed, consumed) = parse_1c_quoted_string_with_len(value)?;
    (consumed == value.len() && parsed.chars().all(is_xml_1_0_char)).then_some(parsed)
}

fn parse_information_register_owner_localized_value(value: &str) -> Option<Vec<(String, String)>> {
    let fields = split_information_register_braced_fields(value)?;
    let count = parse_information_register_usize(fields.first()?)?;
    if fields.len() != count.checked_mul(2)?.checked_add(1)? {
        return None;
    }
    let mut languages = BTreeSet::new();
    let mut values = Vec::with_capacity(count);
    for pair in fields[1..].chunks_exact(2) {
        let language = parse_information_register_quoted_string(pair[0])?;
        let content = parse_information_register_quoted_string(pair[1])?;
        if !languages.insert(language.clone()) {
            return None;
        }
        values.push((language, content));
    }
    Some(values)
}

fn parse_information_register_owner_header(value: &str) -> Option<MetadataHeader> {
    use ibcmd_format_schema::md_object::MdHeaderRevision;

    let fields = split_information_register_braced_fields(value)?;
    match MdHeaderRevision::from_tag(fields.first()?.trim())? {
        MdHeaderRevision::V4 if metadata::is_metadata_header_text(value) => {}
        MdHeaderRevision::V2 | MdHeaderRevision::V3 => validate_register_owner_tail(&fields)?,
        _ => return None,
    }
    // Compare the original spelling and line endings against the audit row.
    let identity = split_information_register_braced_fields(fields.get(1)?)?;
    if identity.len() != 3 || identity.first()?.trim() != "1" || identity.get(1)?.trim() != "0" {
        return None;
    }
    Some(MetadataHeader {
        uuid: parse_information_register_non_zero_uuid(identity.get(2)?)?,
        name: parse_information_register_quoted_string(fields.get(2)?)?,
        synonyms: parse_information_register_owner_localized_value(fields.get(3)?)?,
        comment: parse_information_register_quoted_string(fields.get(4)?)?,
    })
}

fn validate_register_owner_tail(fields: &[&str]) -> Option<()> {
    // Mirrors the header-wrapper shape `enclosing_counted_block_start`
    // (mssql_dump::mod, `ab58c3f`) already closed for the marker/rfind
    // parsers: the platform omits the trailing default `0` (and drops the
    // wrapper's own leading count from `3` to `2`) whenever the object
    // leaves this slot at default. Confirmed on real ERP УХ 3.2.12.6 data
    // (`Catalogs/АлгоритмыОпределенияБазовойДаты`, uuid
    // `0b69b382-479d-4709-bd5d-bc499e5b3bf5`, owner_header_slot 9 of the
    // Catalog owner-graph layout): an 8-member wrapper with no counterpart
    // to what used to be the hardcoded `fields.len() != 9` check below.
    // An extension's adopted object records its adoption where an own object
    // writes `0,0,<nil uuid>`: `1,N,(property uuid,state)xN,<extended object
    // uuid>` (ИТК `Catalogs/ДополнительныеОтчетыИОбработки`; see
    // `crate::extension::adoption`). Only the header's shape changes.
    let adopted = match fields.get(5)?.trim() {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    let controlled: usize = fields.get(6)?.trim().parse().ok()?;
    if controlled > fields.len() {
        return None;
    }
    // Every adopted header seen controls at least one property (ИТК x3, the
    // extension probes); an own one controls none.
    if adopted != (controlled != 0) {
        return None;
    }
    let target_index = 7 + 2 * controlled;
    let has_trailing_default = match fields.len().checked_sub(2 * controlled)? {
        9 => true,
        8 => false,
        _ => return None,
    };
    let target = parse_information_register_uuid(fields.get(target_index)?)?;
    if fields.first()?.trim() != (if has_trailing_default { "3" } else { "2" })
        || (!adopted && !information_register_uuid_is_zero(&target))
        || (has_trailing_default && fields.get(target_index + 1)?.trim() != "0")
    {
        return None;
    }
    for pair in 0..controlled {
        parse_information_register_uuid(fields.get(7 + 2 * pair)?)?;
        fields.get(8 + 2 * pair)?.trim().parse::<u8>().ok()?;
    }
    Some(())
}

fn information_register_root_collection_is_valid(value: &str) -> bool {
    let Some(fields) = split_information_register_braced_fields(value) else {
        return false;
    };
    if fields.len() < 2 || parse_information_register_non_zero_uuid(fields[0]).is_none() {
        return false;
    }
    let Some(count) = fields
        .get(1)
        .and_then(|value| parse_information_register_usize(value))
    else {
        return false;
    };
    if count == 0 {
        return fields.len() == 2;
    }
    if fields.len() != count.saturating_add(2) {
        return false;
    }
    let items = &fields[2..];
    let uuids = items
        .iter()
        .map(|value| {
            parse_information_register_non_zero_uuid(value).map(|uuid| uuid.to_ascii_lowercase())
        })
        .collect::<Option<BTreeSet<_>>>();
    if uuids.is_some_and(|uuids| uuids.len() == count) {
        return true;
    }

    let mut object_items = BTreeSet::new();
    items.iter().all(|value| {
        if !object_items.insert(value.trim()) {
            return false;
        }
        let Some(item) = split_information_register_braced_fields(value) else {
            return false;
        };
        if item.len() != 2 || item[1].trim() != "0" {
            return false;
        }
        split_information_register_braced_fields(item[0]).is_some_and(|wrapper| {
            wrapper.len() >= 2
                && parse_information_register_usize(wrapper[0]).is_some()
                && split_information_register_braced_fields(wrapper[1]).is_some()
        })
    })
}

fn parse_information_register_owner_fields<'a>(
    text: &'a str,
    expected_header: &MetadataHeader,
) -> Option<OwnerFields<'a>> {
    let root = split_information_register_braced_fields(text.trim_start_matches('\u{feff}'))?;
    if root.len() != 9
        || root.first()?.trim() != "1"
        || root.get(2)?.trim() != "6"
        || !root[3..]
            .iter()
            .all(|field| information_register_root_collection_is_valid(field))
    {
        return None;
    }
    let collection_type_ids = root[3..]
        .iter()
        .map(|field| {
            split_information_register_braced_fields(field)
                .and_then(|fields| parse_information_register_non_zero_uuid(fields.first()?))
                .map(|uuid| uuid.to_ascii_lowercase())
        })
        .collect::<Option<BTreeSet<_>>>()?;
    if collection_type_ids.len() != 6 {
        return None;
    }

    let owner = split_information_register_braced_fields(root.get(1)?)?;
    use ibcmd_format_schema::{SlotAccounting, information_register};
    let revision = information_register::owner_revision(owner.first()?.trim(), owner.len())?;
    let mut generated = BTreeSet::new();
    let mut header = None;
    for (slot, field) in revision.slots.iter().zip(&owner) {
        match slot {
            SlotAccounting::GeneratedTypeId(_) | SlotAccounting::GeneratedValueId(_) => {
                let id = parse_information_register_non_zero_uuid(field)?;
                if !generated.insert(id.to_ascii_lowercase()) {
                    return None;
                }
            }
            SlotAccounting::WrappedHeader => header = Some(*field),
            _ => {}
        }
    }

    let header_wrapper = split_information_register_braced_fields(header?)?;
    if header_wrapper.len() != 2 || header_wrapper.first()?.trim() != "0" {
        return None;
    }
    let header_field = header_wrapper.get(1)?;
    let parsed_header = parse_information_register_owner_header(header_field)?;
    if !parsed_header
        .uuid
        .eq_ignore_ascii_case(&expected_header.uuid)
        || parsed_header.name != expected_header.name
        || parsed_header.synonyms != expected_header.synonyms
        || parsed_header.comment != expected_header.comment
    {
        return None;
    }

    let matching_headers = owner
        .iter()
        .filter(|field| {
            let Some(wrapper) = split_information_register_braced_fields(field) else {
                return false;
            };
            if wrapper.len() != 2 || wrapper.first().map(|value| value.trim()) != Some("0") {
                return false;
            }
            let Some(header) = wrapper
                .get(1)
                .and_then(|value| parse_information_register_owner_header(value))
            else {
                return false;
            };
            header.uuid.eq_ignore_ascii_case(&expected_header.uuid)
        })
        .count();
    if matching_headers != 1 {
        return None;
    }

    Some(OwnerFields { revision, owner })
}

fn parse_wrapped_register_owner_header(value: &str) -> Option<MetadataHeader> {
    let wrapper = split_information_register_braced_fields(value)?;
    if wrapper.len() != 2 || wrapper.first()?.trim() != "0" {
        return None;
    }
    parse_information_register_owner_header(wrapper.get(1)?)
}

fn unique_case_insensitive_object_reference<'a>(
    uuid: &str,
    object_refs: &'a BTreeMap<String, String>,
) -> Option<&'a str> {
    let mut matches = object_refs
        .iter()
        .filter(|(candidate, _)| candidate.eq_ignore_ascii_case(uuid));
    let (_, reference) = matches.next()?;
    matches.next().is_none().then_some(reference.as_str())
}

fn register_child_object_tag(kind: &str, text: &str, marker_start: usize) -> Option<&'static str> {
    if !metadata_kind_uses_register_resources(kind) {
        return None;
    }
    // A command written in the short shape wraps its payload in `{8, …}`, and
    // the `code 8` arm below reads that as a `Resource`. The collection an
    // offset sits in is what names it -- `COMMAND_COLLECTION_LIST_MARKERS`
    // carries that measurement -- so a command collection is never a register
    // child collection. Four ERP УХ 3.2.12.6 information registers wrote such
    // a command twice: once as a header-only `<Resource>` it does not own and
    // never as the `<Command>` it is.
    if is_offset_inside_owner_command_collection(kind, text, marker_start) {
        return None;
    }
    if kind == OwnedFormFamily::InformationRegister.as_str()
        && is_offset_inside_attribute_body(text, marker_start)
    {
        if is_offset_inside_metadata_object_code(text, marker_start, 9) {
            return Some("Dimension");
        }
        if is_offset_inside_metadata_object_code(text, marker_start, 7) {
            return Some("Resource");
        }
        // Version 30 registers wrap a resource in `{6, …}` (one 8.3.27
        // corpus), so the collection class names the family instead.
        for (tag, markers) in
            ibcmd_schema::metadata_storage_facts::information_register_child_collections()
        {
            if refs::is_offset_inside_any_list_marker(text, marker_start, markers) {
                return Some(*tag);
            }
        }
    }
    if kind == "AccountingRegister"
        && is_offset_inside_register_dimension_list(text, marker_start)
        && is_offset_inside_metadata_object_code(text, marker_start, 6)
    {
        return Some("Dimension");
    }
    if kind == "AccountingRegister"
        && is_offset_inside_register_resource_list(text, marker_start)
        && is_offset_inside_metadata_object_code(text, marker_start, 2)
    {
        return Some("Resource");
    }
    if kind == "AccountingRegister"
        && is_offset_inside_accounting_register_attribute_list(text, marker_start)
        && is_offset_inside_metadata_object_code(text, marker_start, 2)
    {
        return Some("Attribute");
    }
    // AccumulationRegister writes a dedicated marker collection
    // (`b64d9a42-1642-11d6-a3c7-0050bae0a776`) for its own Attribute
    // children. The `code 4 && code 27` check below already covers the
    // long wrapper the platform writes when Indexing/FullTextSearch deviate
    // from default; it never fires for the short `{3, <body>, 0, 1}` form
    // written at default (confirmed via `cf extract` on ERP УХ 3.2.12.6,
    // AccumulationRegisters/ДанныеМСФО: 13 Attribute children, all short
    // form, all previously untagged and so dropped before reaching
    // parse_accumulation_register_attribute_payload at all). The list
    // marker alone is unambiguous -- a Dimension or Resource never sits
    // inside it -- so it does not need the inner-code guard the long form
    // uses to disambiguate from a header tuple's own leading `3`.
    if kind == "AccumulationRegister"
        && is_offset_inside_accumulation_register_attribute_list(text, marker_start)
    {
        return Some("Attribute");
    }
    if is_offset_inside_metadata_object_code(text, marker_start, 5)
        && is_offset_inside_register_resource_list(text, marker_start)
    {
        return Some("Resource");
    }
    if is_offset_inside_metadata_object_code(text, marker_start, 4)
        && is_offset_inside_attribute_body(text, marker_start)
    {
        return Some("Attribute");
    }
    if is_offset_inside_metadata_object_code(text, marker_start, 5) {
        return Some("Attribute");
    }
    if is_offset_inside_metadata_object_code(text, marker_start, 6) {
        return Some("Attribute");
    }
    if is_offset_inside_metadata_object_code(text, marker_start, 8)
        && is_offset_inside_register_dimension_list(text, marker_start)
    {
        return Some("Dimension");
    }
    if is_offset_inside_metadata_object_code(text, marker_start, 8) {
        return Some("Resource");
    }
    if is_offset_inside_metadata_object_code(text, marker_start, 10) {
        return Some("Dimension");
    }
    None
}

const METADATA_NAME_SEPARATOR: char = '.';
const DIAGNOSTIC_TOKEN_SEPARATORS: [char; 3] = ['_', '-', METADATA_NAME_SEPARATOR];
const PASSWORD_SOURCE_NONE: &str = "none";
const PASSWORD_SOURCE_INLINE: &str = "inline";
const PASSWORD_SOURCE_ENVIRONMENT: &str = "environment";

pub(super) fn parse_metadata_child_value_types_with_builtin(
    text: &str,
    marker_start: usize,
    child_uuid: &str,
    type_index: &BTreeMap<String, String>,
    builtin_reference: fn(&str) -> Option<&'static str>,
) -> Vec<ConstantValueType> {
    let Some((_, _, fields)) =
        innermost_metadata_object_fields_around_header(text, marker_start, child_uuid)
    else {
        return Vec::new();
    };

    if let Some((header, pattern)) = typed_header_and_pattern(&fields)
        && metadata_header_field_index(&[header], child_uuid).is_some()
    {
        return parse_metadata_type_pattern_with_builtin(pattern, type_index, builtin_reference)
            .unwrap_or_default();
    }

    fields
        .iter()
        .filter_map(|field| {
            parse_metadata_type_pattern_from_child_field_with_builtin(
                field,
                type_index,
                builtin_reference,
            )
        })
        .find(|value_types| !value_types.is_empty())
        .unwrap_or_default()
}

/// The owner type id and the value id one design-time-ref fill value names.
///
/// The value id is the nil UUID when the slot means the owner's empty
/// reference, and a real value id -- an enum value, a predefined item -- when
/// the slot names one concrete value.
fn parse_data_processor_design_time_fill_reference(value: &str) -> Option<(String, String)> {
    let fields = split_information_register_braced_fields(value)?;
    if fields.len() != 3
        || fields.first()?.trim() != r##""#""##
        || !fields
            .get(1)?
            .trim()
            .eq_ignore_ascii_case(DESIGN_TIME_REF_TYPE_UUID)
    {
        return None;
    }
    let reference = split_information_register_braced_fields(fields.get(2)?)?;
    if reference.len() != 3 || reference.first()?.trim() != "0" {
        return None;
    }
    let owner_type_id = parse_information_register_non_zero_uuid(reference.get(1)?)?;
    let value_id = parse_information_register_uuid(reference.get(2)?)?;
    Some((owner_type_id, value_id))
}

#[expect(
    clippy::too_many_arguments,
    reason = "moved verbatim in #559; cleanup later"
)]
fn parse_information_register_dimension_payload(
    text: &str,
    marker_start: usize,
    child_header: &MetadataHeader,
    owner_name: &str,
    type_index: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
    form_refs: &BTreeMap<String, FormSourceReference>,
    preserve_raw_data_paths: bool,
) -> Option<bool> {
    let mut parsed =
        metadata_object_field_candidates_around_header(text, marker_start, &child_header.uuid)
            .into_iter()
            .filter_map(|(record, fields)| {
                let dimension = decode_information_register_dimension(
                    (record, &fields),
                    child_header,
                    owner_name,
                    type_index,
                    object_refs,
                    form_refs,
                    preserve_raw_data_paths,
                )?;
                dimension
                    .get(ibcmd_format_schema::information_register::F_MASTER)?
                    .as_bool()
            });
    let value = parsed.next()?;
    if parsed.next().is_some() {
        return None;
    }
    Some(value)
}

/// Only the dimension index needs the wrapper's properties. The other
/// index consumers request just the type from the shared attribute body.
fn information_register_index_body<'a>(
    fields: &[&'a str],
    tag: &str,
) -> Option<(&'a str, ibcmd_format_schema::ObjectKind)> {
    use ibcmd_format_schema::{
        ObjectKind, basic_db_object::DbCollectionKind, basic_feature::attribute_wrapper_revision,
        information_register::COLLECTIONS,
    };
    let revision = fields.first()?.trim();
    let DbCollectionKind::Attributes(kind) = COLLECTIONS.iter().find(|c| c.xml_tag == tag)?.kind
    else {
        return None;
    };
    // The type index has no verified projection for attribute revision 3.
    if kind == ObjectKind::InformationRegisterAttribute && revision == "3" {
        return None;
    }
    attribute_wrapper_revision(kind, revision, fields.len())?
        .slot(fields, ibcmd_format_schema::SlotAccounting::AttributeBody)
        .copied()
        .map(|body| (body, kind))
}

/// Only the Master flag is consumed. Resolve reference-bearing fields with
/// the index's own owner, form and data-path checks below. Their validation
/// must still fail the entire dimension before any later one can move up.
fn decode_information_register_dimension(
    (record, wrapper): (&str, &[&str]),
    child_header: &MetadataHeader,
    owner_name: &str,
    type_index: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
    form_refs: &BTreeMap<String, FormSourceReference>,
    preserve_raw_data_paths: bool,
) -> Option<ibcmd_ir::IrObject> {
    use ibcmd_format_schema::{ObjectKind, ProfileId, SlotAccounting, basic_feature as feature};
    use ibcmd_ir::{db_object_codec::decode_attribute_item, typed_value::OwnerContext};
    use ibcmd_restructure::brace::{Brace, parse_row};

    struct DimensionIndex;
    impl ibcmd_ir::RefResolver for DimensionIndex {
        fn uuid_of(&self, _: &str) -> Option<&str> {
            None
        }
        fn name_of(&self, _: &str) -> Option<&str> {
            None
        }
        fn defer_indexed_fields(&self) -> bool {
            true
        }
    }

    let (common, kind) = information_register_index_body(wrapper, "Dimension")?;
    let fields = split_1c_braced_fields(common, 0)?;
    information_register_child_types(&fields, child_header, type_index, kind)?;
    let owner_kind = OwnedFormFamily::InformationRegister.as_str();
    let owner = OwnerContext {
        kind: owner_kind,
        full_name: &format!("{owner_kind}.{owner_name}"),
    };
    // The index sees the wrapper in isolation. All supported profiles share
    // these dimension fields and select their slots by stored revision.
    let item = Brace::list(vec![parse_row(record.as_bytes()).ok()?]);
    let dimension = decode_attribute_item(
        &item,
        ObjectKind::InformationRegisterDimension,
        ProfileId::V8_3_27,
        owner,
        &DimensionIndex,
    )
    .ok()?;
    let revision = feature::attribute_body_revision(fields.first()?.trim(), fields.len())?;
    for (slot, raw) in revision.slots.iter().zip(&fields) {
        let SlotAccounting::Field(field) = *slot else {
            continue;
        };
        match field {
            feature::F_MIN_VALUE | feature::F_MAX_VALUE => {
                parse_information_register_bound(raw)?;
            }
            feature::F_FILL_VALUE => {
                parse_information_register_fill_value(raw, type_index, object_refs)?;
            }
            feature::F_CHOICE_FORM => {
                parse_information_register_choice_form(raw, type_index, object_refs, form_refs)?;
            }
            feature::F_CHOICE_PARAMETER_LINKS => {
                parse_information_register_choice_parameter_links(
                    raw,
                    owner_kind,
                    owner_name,
                    object_refs,
                    preserve_raw_data_paths,
                )?;
            }
            feature::F_LINK_BY_TYPE => {
                parse_information_register_link_by_type(
                    raw,
                    owner_kind,
                    owner_name,
                    object_refs,
                    preserve_raw_data_paths,
                )?;
            }
            feature::F_CHOICE_PARAMETERS => {
                parse_information_register_choice_parameters(raw, type_index, object_refs)?;
            }
            _ => {}
        }
    }
    Some(dimension)
}

fn parse_information_register_child_value_types(
    text: &str,
    marker_start: usize,
    child_header: &MetadataHeader,
    tag: &str,
    type_index: &BTreeMap<String, String>,
) -> Option<Vec<ConstantValueType>> {
    let mut parsed =
        metadata_object_field_candidates_around_header(text, marker_start, &child_header.uuid)
            .into_iter()
            .filter_map(|(_, fields)| {
                parse_information_register_child_value_types_from_fields(
                    &fields,
                    child_header,
                    tag,
                    type_index,
                )
            });
    let value = parsed.next()?;
    if parsed.next().is_some() {
        return None;
    }
    Some(value)
}

fn parse_information_register_child_value_types_from_fields(
    fields: &[&str],
    child_header: &MetadataHeader,
    tag: &str,
    type_index: &BTreeMap<String, String>,
) -> Option<Vec<ConstantValueType>> {
    let (body, kind) = information_register_index_body(fields, tag)?;
    let common_fields = split_1c_braced_fields(body, 0)?;
    information_register_child_types(&common_fields, child_header, type_index, kind)
}

fn information_register_child_types(
    common_fields: &[&str],
    child_header: &MetadataHeader,
    type_index: &BTreeMap<String, String>,
    kind: ibcmd_format_schema::ObjectKind,
) -> Option<Vec<ConstantValueType>> {
    use ibcmd_format_schema::md_object::MdHeaderRevision;
    use ibcmd_schema::common_attribute::HEADER_IDENTITY_SLOT;

    let (header, pattern) = attribute_header_and_pattern(common_fields)?;
    let fields = split_1c_braced_fields(header, 0)?;
    let revision = MdHeaderRevision::from_tag(fields.first()?.trim())?;
    // Only dimensions support V1. Check the counted V4 tail with the
    // shared codec before comparing the original (unnormalized) strings.
    let valid = match revision {
        MdHeaderRevision::V1 => {
            kind == ibcmd_format_schema::ObjectKind::InformationRegisterDimension
                && fields.len() == revision.spec()?.fixed_arity()
                && metadata::is_metadata_header_text(header)
        }
        MdHeaderRevision::V2 | MdHeaderRevision::V3 => {
            fields.len() == revision.spec()?.fixed_arity()
        }
        MdHeaderRevision::V4 => metadata::is_metadata_header_text(header),
        _ => false,
    };
    if !valid
        || metadata_header_field_index(&fields, &child_header.uuid) != Some(HEADER_IDENTITY_SLOT)
        || parse_metadata_header_from_text(header, &child_header.uuid)? != *child_header
    {
        return None;
    }
    Some(stable_partition_metadata_types(
        parse_information_register_type_pattern(pattern, type_index)?,
    ))
}

fn parse_information_register_type_pattern(
    value: &str,
    type_index: &BTreeMap<String, String>,
) -> Option<Vec<ConstantValueType>> {
    ibcmd_1c_vocab::parse_register_type_pattern(
        value,
        type_index,
        |id| information_register_builtin_reference(id).or_else(|| builtin_type_reference(id)),
        extension_export_keeps_unresolved_type_id,
    )
    .map(classify_metadata_reference_type_sets)
}

fn information_register_builtin_reference(type_id: &str) -> Option<&'static str> {
    DCS_BUILTIN_REFERENCE_TYPE_SETS
        .iter()
        .find_map(|(candidate, reference)| (*candidate == type_id).then_some(*reference))
}

fn classify_metadata_reference_type_sets(
    value_types: Vec<ConstantValueType>,
) -> Vec<ConstantValueType> {
    value_types
        .into_iter()
        .map(|value_type| match value_type {
            ConstantValueType::Reference { reference }
                if metadata_reference_is_type_set(&reference) =>
            {
                ConstantValueType::ReferenceTypeSet { reference }
            }
            other => other,
        })
        .collect()
}

/// Moves every `TypeSet` leaf behind every ordinary `Type` leaf, keeping the
/// relative order inside each group.
///
/// This is the platform's own layout for a root metadata object's `<Type>`
/// block, not a form's. Forms have their own reader
/// (`form_body::normalize_form_type_pattern`); dropping this partition changes
/// exactly 15 of the 50 898 native files of 1C:Trade Management 11.5.27.75 -
/// six Catalogs, one ChartOfCharacteristicTypes and eight InformationRegisters
/// - and not one Form among them, so the two roles never shared this procedure.
fn stable_partition_metadata_types(value_types: Vec<ConstantValueType>) -> Vec<ConstantValueType> {
    let (mut ordinary, type_sets): (Vec<_>, Vec<_>) = value_types
        .into_iter()
        .partition(|value_type| !matches!(value_type, ConstantValueType::ReferenceTypeSet { .. }));
    ordinary.extend(type_sets);
    ordinary
}

fn parse_information_register_bound(value: &str) -> Option<Option<String>> {
    let fields = split_1c_braced_fields(value, 0)?;
    match fields.first()?.trim() {
        r#""U""# if fields.len() == 1 => Some(None),
        r#""S""# if fields.len() == 2 => Some(Some(parse_1c_quoted_string(fields.get(1)?.trim())?)),
        r#""N""# | r#""D""# | r#""B""# => parse_typed_bound_member(&fields).map(Some),
        _ => None,
    }
}

fn parse_information_register_fill_value(
    value: &str,
    type_index: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
) -> Option<MetadataChildFillValue> {
    let fields = split_1c_braced_fields(value, 0)?;
    match fields.first()?.trim() {
        r#""U""# if fields.len() == 1 => Some(MetadataChildFillValue::Nil),
        r#""S""# if fields.len() == 2 => Some(MetadataChildFillValue::String(
            parse_1c_quoted_string(fields.get(1)?.trim())?,
        )),
        r#""N""# if fields.len() == 2 => {
            let value = fields.get(1)?.trim();
            information_register_decimal_is_valid(value)
                .then(|| MetadataChildFillValue::Decimal(value.to_string()))
        }
        r#""D""# if fields.len() == 2 => {
            format_1c_date_time(fields.get(1)?.trim()).map(MetadataChildFillValue::DateTime)
        }
        r#""B""# if fields.len() == 2 => {
            parse_1c_bool_field(Some(fields.get(1)?)).map(MetadataChildFillValue::Boolean)
        }
        r##""#""## if fields.len() == 3 && design_time_ref_value_is_zero(&fields) => {
            Some(MetadataChildFillValue::DesignTimeRef(String::new()))
        }
        r##""#""## if fields.len() == 3 => {
            parse_information_register_design_time_ref(value, type_index, object_refs)
                .map(MetadataChildFillValue::DesignTimeRef)
        }
        _ => None,
    }
}

/// `{"#",<type>,{0,<nil>,<nil>}}`: a design-time value naming no object at
/// all, which the platform writes as an empty `xr:DesignTimeRef` (ERP 2.5
/// `DataProcessors/РедактированиеЭтаповПроизводства`, two attributes).
fn design_time_ref_value_is_zero(fields: &[&str]) -> bool {
    let Some(inner) = fields
        .get(2)
        .and_then(|value| split_1c_braced_fields(value.trim(), 0))
    else {
        return false;
    };
    inner.len() == 3
        && inner[0].trim() == "0"
        && information_register_uuid_is_zero(inner[1].trim())
        && information_register_uuid_is_zero(inner[2].trim())
}

fn parse_information_register_choice_form(
    value: &str,
    type_index: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
    form_refs: &BTreeMap<String, FormSourceReference>,
) -> Option<MetadataChoiceForm> {
    if let Some(uuid) = parse_uuid_field(value.trim()) {
        if information_register_uuid_is_zero(&uuid) {
            return Some(MetadataChoiceForm::Empty);
        }
        return information_register_form_reference(&uuid, form_refs)
            .map(MetadataChoiceForm::Reference);
    }
    let (owner_uuid, form_uuid) = parse_information_register_design_time_ref_ids(value)?;
    let owner_is_zero = information_register_uuid_is_zero(&owner_uuid);
    let form_is_zero = information_register_uuid_is_zero(&form_uuid);
    match (owner_is_zero, form_is_zero) {
        (true, true) => Some(MetadataChoiceForm::Empty),
        (false, false) => {
            let owner = information_register_design_time_owner_reference(
                &owner_uuid,
                type_index,
                object_refs,
            )?;
            let reference = information_register_form_reference(&form_uuid, form_refs)?;
            let expected_prefix = format!("{owner}.Form.");
            reference
                .strip_prefix(&expected_prefix)
                .is_some_and(|name| !name.is_empty() && !name.contains('.'))
                .then_some(MetadataChoiceForm::Reference(reference))
        }
        _ => None,
    }
}

fn information_register_form_reference(
    uuid: &str,
    form_refs: &BTreeMap<String, FormSourceReference>,
) -> Option<String> {
    let form = form_refs.get(uuid)?;
    if !matches!(form.kind, "Form" | "CommonForm") {
        return None;
    }
    let reference = form_source_reference_name(form)?;
    information_register_form_reference_is_valid(&reference).then_some(reference)
}

fn information_register_form_reference_is_valid(reference: &str) -> bool {
    if let Some(name) = reference.strip_prefix("CommonForm.") {
        return !name.is_empty() && !name.contains('.');
    }
    let Some((owner, form)) = reference.split_once(".Form.") else {
        return false;
    };
    let Some((kind, owner_name)) = owner.split_once('.') else {
        return false;
    };
    metadata_kind_can_own_forms(kind)
        && !owner_name.is_empty()
        && !owner_name.contains('.')
        && !form.is_empty()
        && !form.contains('.')
}

fn parse_information_register_design_time_ref(
    value: &str,
    type_index: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
) -> Option<String> {
    let (owner_uuid, value_uuid) = parse_information_register_design_time_ref_ids(value)?;
    let owner_is_zero = information_register_uuid_is_zero(&owner_uuid);
    let value_is_zero = information_register_uuid_is_zero(&value_uuid);
    match (owner_is_zero, value_is_zero) {
        (true, true) => Some(String::new()),
        (false, true) => {
            let Some(owner) = information_register_design_time_owner_reference(
                &owner_uuid,
                type_index,
                object_refs,
            ) else {
                return information_register_dangling_design_time_ref(
                    &owner_uuid,
                    &value_uuid,
                    type_index,
                    object_refs,
                );
            };
            information_register_owner_reference_is_valid(&owner)
                .then(|| format!("{owner}.EmptyRef"))
        }
        (false, false) => {
            let Some(owner) = information_register_design_time_owner_reference(
                &owner_uuid,
                type_index,
                object_refs,
            ) else {
                return information_register_dangling_design_time_ref(
                    &owner_uuid,
                    &value_uuid,
                    type_index,
                    object_refs,
                );
            };
            let qualified_key = metadata_owner_value_reference_key(&owner, &value_uuid);
            if let Some(value) = object_refs
                .get(&qualified_key)
                .or_else(|| object_refs.get(&value_uuid))
            {
                return information_register_reference_belongs_to_owner(&owner, value)
                    .then(|| value.clone());
            }
            // Only an external enum value is resolved here. Both stored UUIDs
            // must be proven by the same main-configuration index; an enum's
            // name alone is not sufficient (an unrelated configuration may
            // declare an enum with that name).
            if !owner.split_once('.').is_some_and(|(kind, _)| {
                kind == GeneratedMetadataReferenceOwnerKind::Enum.reference_token()
            }) {
                return None;
            }
            let extension = extension::active()?;
            let base = extension.base_indexes()?;
            external_enum_design_time_value(
                &owner,
                &owner_uuid,
                &value_uuid,
                type_index,
                object_refs,
                base,
            )
        }
        (true, false) => None,
    }
}

fn external_enum_design_time_value(
    owner: &str,
    owner_uuid: &str,
    value_uuid: &str,
    type_index: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
    base: &extension::ResolvedIndexes,
) -> Option<String> {
    let base_owner = parse_generated_metadata_reference_owner(base.type_index.get(owner_uuid)?)?;
    if base_owner.kind() != GeneratedMetadataReferenceOwnerKind::Enum
        || base_owner.owner_reference() != owner
        || base.object_refs.contains_key(owner_uuid)
        || type_index.contains_key(value_uuid)
        || base.type_index.contains_key(value_uuid)
        || object_refs.contains_key(value_uuid)
        || object_refs.keys().any(|key| {
            metadata_owner_value_reference_key_parts(key)
                .is_some_and(|(_, candidate)| candidate == value_uuid)
        })
    {
        return None;
    }
    let qualified_key = metadata_owner_value_reference_key(owner, value_uuid);
    let qualified = base.object_refs.get(&qualified_key);
    let bare = base.object_refs.get(value_uuid);
    if let (Some(qualified), Some(bare)) = (qualified, bare)
        && qualified != bare
    {
        return None;
    }
    let value = qualified.or(bare)?;
    if base.object_refs.keys().any(|key| {
        metadata_owner_value_reference_key_parts(key).is_some_and(|(candidate_owner, candidate)| {
            candidate == value_uuid && candidate_owner != owner
        })
    }) {
        return None;
    }
    information_register_reference_belongs_to_owner(owner, value).then(|| value.clone())
}

/// A design-time reference whose owner is unknown to every index of the
/// configuration is written by the platform as the raw `owner.value` pair,
/// the same way the form choice-list reader already reproduces it. The rule
/// is deliberately narrow: an owner that any index knows is never
/// downgraded to a raw pair, so an incomplete resolution still refuses.
///
/// The mirror case -- a named owner whose VALUE uuid no index knows -- is
/// `dangling_value_design_time_ref`, and each caller opts into it separately.
fn information_register_dangling_design_time_ref(
    owner_uuid: &str,
    value_uuid: &str,
    type_index: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
) -> Option<String> {
    let owner_known = object_refs.contains_key(owner_uuid) || type_index.contains_key(owner_uuid);
    (!owner_known).then(|| format!("{owner_uuid}.{value_uuid}"))
}

fn metadata_owner_value_reference_key(owner_reference: &str, value_uuid: &str) -> String {
    format!("owner-value:{owner_reference}:{value_uuid}")
}

fn metadata_owner_value_reference_key_parts(key: &str) -> Option<(&str, &str)> {
    let (owner_reference, value_uuid) = key.strip_prefix("owner-value:")?.rsplit_once(':')?;
    is_uuid_text(value_uuid).then_some((owner_reference, value_uuid))
}

fn metadata_owner_value_reference_key_is_valid(key: &str) -> bool {
    metadata_owner_value_reference_key_parts(key).is_some_and(|(owner_reference, _)| {
        information_register_owner_reference_is_valid(owner_reference)
    })
}

fn extend_metadata_owner_value_references(
    target: &mut BTreeMap<String, String>,
    source: &BTreeMap<String, String>,
) -> Result<()> {
    for (key, reference) in source
        .iter()
        .filter(|(key, _)| metadata_owner_value_reference_key_is_valid(key))
    {
        if let Some(previous) = target.get(key)
            && previous != reference
        {
            bail!(
                "owner-qualified metadata value {key} resolves to both {previous} and {reference}"
            );
        }
        target.insert(key.clone(), reference.clone());
    }
    Ok(())
}

fn information_register_owner_reference_is_valid(owner: &str) -> bool {
    let mut owner_parts = owner.split('.');
    let (Some(owner_kind), Some(owner_name), None) =
        (owner_parts.next(), owner_parts.next(), owner_parts.next())
    else {
        return false;
    };
    if owner_kind.is_empty() || owner_name.is_empty() {
        return false;
    }
    true
}

fn information_register_reference_belongs_to_owner(owner: &str, value: &str) -> bool {
    if !information_register_owner_reference_is_valid(owner) {
        return false;
    }
    let mut owner_parts = owner.split('.');
    let owner_kind = owner_parts.next().expect("validated owner kind");
    let owner_name = owner_parts.next().expect("validated owner name");
    let value_parts = value.split('.').collect::<Vec<_>>();
    match value_parts.as_slice() {
        [kind, name, item] => {
            owner_kind != "Enum" && *kind == owner_kind && *name == owner_name && !item.is_empty()
        }
        ["Enum", name, "EnumValue", item] => {
            owner_kind == "Enum" && *name == owner_name && !item.is_empty()
        }
        _ => false,
    }
}

fn parse_information_register_design_time_ref_ids(value: &str) -> Option<(String, String)> {
    let fields = split_1c_braced_fields(value, 0)?;
    if fields.len() != 3
        || fields.first()?.trim() != r##""#""##
        || !fields
            .get(1)?
            .trim()
            .eq_ignore_ascii_case(DESIGN_TIME_REF_TYPE_UUID)
    {
        return None;
    }
    let reference = split_1c_braced_fields(fields.get(2)?, 0)?;
    if reference.len() != 3 || reference.first()?.trim() != "0" {
        return None;
    }
    let owner_uuid = parse_uuid_field(reference.get(1)?.trim())?;
    let value_uuid = parse_uuid_field(reference.get(2)?.trim())?;
    Some((owner_uuid, value_uuid))
}

fn information_register_design_time_owner_reference(
    owner_uuid: &str,
    type_index: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
) -> Option<String> {
    if let Some(reference) = object_refs.get(owner_uuid) {
        return Some(reference.clone());
    }
    if let Some(type_reference) = type_index.get(owner_uuid) {
        return parse_generated_metadata_reference_owner(type_reference)
            .map(|owner| owner.owner_reference());
    }
    // A value of an extension may point at an object of the configuration the
    // extension extends (an empty reference to its catalog, say); the platform
    // names it through the whole configuration.
    let extension = extension::active()?;
    let base = extension.base_indexes()?;
    if let Some(reference) = base.object_refs.get(owner_uuid) {
        return Some(reference.clone());
    }
    parse_generated_metadata_reference_owner(base.type_index.get(owner_uuid)?)
        .map(|owner| owner.owner_reference())
}

fn information_register_uuid_is_zero(value: &str) -> bool {
    value == "00000000-0000-0000-0000-000000000000"
}

/// True when `value` is a well-known "ChoiceParameterLinks container" marker
/// code, the first member of `{<code>, <count>, <link>...}`.
///
/// `5006` is the only code every previously-evidenced corpus (БСП demo/base,
/// Управление торговлей) ever wrote. ERP УХ 3.2.12.6 also writes `5004` for
/// the identically-shaped, identically-consumed container -- confirmed via
/// `cf extract` raw metadata on an InformationRegister dimension
/// (`InformationRegisters/АктуальныеСтадииМероприятий`, dimension
/// `Стадия`/`Мероприятие`, both empty: `{5004,0}`) and, through the shared
/// standard-attribute reader, on the register's own `Active`/`LineNumber`/
/// `Recorder`/`Period` standard attributes. The declared count that follows
/// is read either way, so accepting both codes here is doctrine rule 7
/// (declared counter, not a fixed value/arity whitelist), not a loosened
/// non-empty-list reader.
fn is_choice_parameter_links_container_marker(value: &str) -> bool {
    matches!(value.trim(), "5006" | "5004")
}

fn parse_information_register_choice_parameter_links(
    value: &str,
    owner_kind: &str,
    owner_name: &str,
    object_refs: &BTreeMap<String, String>,
    preserve_raw_data_paths: bool,
) -> Option<Vec<MetadataChoiceParameterLink>> {
    parse_choice_parameter_link_records(value, None)?
        .into_iter()
        .map(|record| {
            Some(MetadataChoiceParameterLink {
                name: record.name,
                data_path: parse_information_register_data_path(
                    &record.segments,
                    owner_kind,
                    owner_name,
                    object_refs,
                    preserve_raw_data_paths,
                )?,
                value_change: record.value_change,
            })
        })
        .collect()
}

/// One syntactic choice-parameter-link record, before the owner family resolves
/// its data path:
///
/// ```text
/// {5006, <count>, (<name>, <path-count>, <segment>..., <value-change>)...}
/// ```
///
/// `5006` and `5004` are the two evidenced container codes (see
/// [`is_choice_parameter_links_container_marker`]). Every owner family walks the
/// record the same way; only the data-path resolution and the admitted segment
/// count differ, so they share this walker and keep their own resolver.
struct ChoiceParameterLinkRecord<'a> {
    name: String,
    segments: Vec<&'a str>,
    value_change: &'static str,
}

fn parse_choice_parameter_link_records(
    value: &str,
    max_segments: Option<usize>,
) -> Option<Vec<ChoiceParameterLinkRecord<'_>>> {
    let fields = split_1c_braced_fields(value.trim(), 0)?;
    if fields.len() < 2 || !is_choice_parameter_links_container_marker(fields.first()?) {
        return None;
    }
    let count = fields.get(1)?.trim().parse::<usize>().ok()?;
    let minimum_len = count.checked_mul(4)?.checked_add(2)?;
    if fields.len() < minimum_len {
        return None;
    }
    let mut records = Vec::with_capacity(count);
    let mut index = 2usize;
    for _ in 0..count {
        let name = parse_1c_quoted_string(fields.get(index)?.trim())?;
        index = index.checked_add(1)?;
        let path_count = fields.get(index)?.trim().parse::<usize>().ok()?;
        index = index.checked_add(1)?;
        if path_count == 0 || max_segments.is_some_and(|limit| path_count > limit) {
            return None;
        }
        let path_end = index.checked_add(path_count)?;
        let segments = fields.get(index..path_end)?.to_vec();
        index = path_end;
        let value_change = match fields.get(index)?.trim() {
            "0" => "Clear",
            "1" => "DontChange",
            _ => return None,
        };
        index = index.checked_add(1)?;
        records.push(ChoiceParameterLinkRecord {
            name,
            segments,
            value_change,
        });
    }
    (index == fields.len()).then_some(records)
}

fn parse_information_register_link_by_type(
    value: &str,
    owner_kind: &str,
    owner_name: &str,
    object_refs: &BTreeMap<String, String>,
    preserve_raw_data_paths: bool,
) -> Option<Option<MetadataChildLinkByType>> {
    let fields = split_1c_braced_fields(value, 0)?;
    if fields.first()?.trim() != "3" {
        return None;
    }
    let count = fields.get(1)?.trim().parse::<usize>().ok()?;
    let expected_len = count.checked_add(3)?;
    if fields.len() != expected_len {
        return None;
    }
    let link_item = fields.last()?.trim().parse::<u32>().ok()?;
    if link_item > 3 {
        return None;
    }
    if count == 0 {
        return (link_item == 0).then_some(None);
    }
    let path_end = 2usize.checked_add(count)?;
    Some(Some(MetadataChildLinkByType {
        data_path: parse_information_register_data_path(
            fields.get(2..path_end)?,
            owner_kind,
            owner_name,
            object_refs,
            preserve_raw_data_paths,
        )?,
        link_item,
    }))
}

/// One resolved data-path segment, tagged by whether it names something the
/// exporting object itself owns.
///
/// The distinction is what the platform writes: a link into a *foreign*
/// object's child is emitted as the raw `0:<uuid>` the record carries, never
/// as a resolved reference. Perepis of all eight stand corpora, object roots
/// only: 11 628 dotted data paths, every one of them naming a child of the
/// object being exported and written as a single segment; 61 raw paths, every
/// one of them naming a foreign object's child (18 of them two segments joined
/// by `/`); 15 bare `0`; and one dotted path naming a whole foreign object
/// (`uh` `Constant.ВидЦеныПлановойСтоимостиМатериаловРабот` links to
/// `Constant.ВалютаПлановойСебестоимостиПродукции`), which is a top-level
/// reference and not a child.
enum ResolvedDataPathSegment {
    Own(String),
    Foreign(String),
}

/// Renders resolved segments the way the platform writes them: an all-own path
/// collapses to its last segment, anything else keeps every segment raw and
/// joins them with `/`.
fn render_resolved_data_path(segments: Vec<ResolvedDataPathSegment>) -> Option<String> {
    if segments
        .iter()
        .all(|segment| matches!(segment, ResolvedDataPathSegment::Own(_)))
    {
        return match segments.into_iter().next_back()? {
            ResolvedDataPathSegment::Own(path) => Some(path),
            ResolvedDataPathSegment::Foreign(path) => Some(path),
        };
    }
    Some(
        segments
            .into_iter()
            .map(|segment| match segment {
                ResolvedDataPathSegment::Own(path) | ResolvedDataPathSegment::Foreign(path) => path,
            })
            .collect::<Vec<_>>()
            .join("/"),
    )
}

/// Classifies a resolved reference against the object that owns the record.
fn classify_resolved_data_path_reference(
    resolved: Option<&String>,
    uuid: &str,
    owner_prefix: &str,
) -> ResolvedDataPathSegment {
    match resolved {
        // A whole foreign metadata object still resolves by name: it is not a
        // child of anything, so there is no owner to disagree with.
        Some(reference)
            if reference.starts_with(owner_prefix) || reference.matches('.').count() == 1 =>
        {
            ResolvedDataPathSegment::Own(reference.clone())
        }
        _ => ResolvedDataPathSegment::Foreign(format!("0:{uuid}")),
    }
}

/// Whether the 2.21 dialect writes a register child's data-path segment as
/// the raw `0:<uuid>` instead of the resolved name. It does not: platform
/// 8.5.1.1150 resolves it exactly as 8.3.27 does (BSP 3.2.1.356
/// `InformationRegister.ДополнительныеСведения.Dimension.Свойство`, ERP УХ
/// 100 information and 39 accumulation registers), so the early assumption
/// that it kept the raw spelling is switched off rather than guessed at.
const XML_2_21_PRESERVES_RAW_REGISTER_DATA_PATHS: bool = false;

fn parse_information_register_data_path(
    fields: &[&str],
    owner_kind: &str,
    owner_name: &str,
    object_refs: &BTreeMap<String, String>,
    preserve_raw_data_paths: bool,
) -> Option<String> {
    let owner_prefix = format!("{owner_kind}.{owner_name}.");
    let segments = fields
        .iter()
        .map(|field| {
            let segment = split_1c_braced_fields(field, 0)?;
            match (segment.first()?.trim(), segment.len()) {
                ("0", 1) => Some(ResolvedDataPathSegment::Foreign("0".to_string())),
                ("0", 2) => {
                    let uuid = parse_uuid_field(segment.get(1)?.trim())?;
                    if preserve_raw_data_paths {
                        Some(ResolvedDataPathSegment::Foreign(format!("0:{uuid}")))
                    } else {
                        Some(classify_resolved_data_path_reference(
                            object_refs.get(&uuid),
                            &uuid,
                            &owner_prefix,
                        ))
                    }
                }
                (marker, 1) => {
                    // The index accepts only the canonical wire spelling of a
                    // known marker. In particular, "-02" must not mean Period.
                    let code = marker.parse::<i64>().ok()?;
                    if code.to_string() != marker {
                        return None;
                    }
                    let name =
                        ibcmd_ir::typed_value::standard_attribute_name(owner_kind, code).ok()?;
                    Some(ResolvedDataPathSegment::Own(format!(
                        "{owner_kind}.{owner_name}.StandardAttribute.{name}"
                    )))
                }
                _ => None,
            }
        })
        .collect::<Option<Vec<_>>>()?;
    render_resolved_data_path(segments)
}

fn parse_information_register_choice_parameters(
    value: &str,
    type_index: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
) -> Option<Vec<MetadataChoiceParameter>> {
    let fields = split_1c_braced_fields(value, 0)?;
    if fields.first()?.trim() != "0" {
        return None;
    }
    let count = fields.get(1)?.trim().parse::<usize>().ok()?;
    let expected_len = count.checked_mul(2)?.checked_add(2)?;
    if fields.len() != expected_len {
        return None;
    }
    let mut result = Vec::with_capacity(count);
    for pair in fields[2..].chunks_exact(2) {
        result.push(MetadataChoiceParameter {
            name: parse_1c_quoted_string(pair[0].trim())?,
            value: parse_information_register_choice_parameter_value(
                pair[1],
                type_index,
                object_refs,
            )?,
        });
    }
    Some(result)
}

fn parse_information_register_choice_parameter_value(
    value: &str,
    type_index: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
) -> Option<MetadataChoiceParameterValue> {
    parse_metadata_choice_parameter_typed_value(value, type_index, object_refs, 0)
}

fn parse_metadata_choice_parameter_typed_value(
    value: &str,
    type_index: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
    depth: usize,
) -> Option<MetadataChoiceParameterValue> {
    if depth > MAX_METADATA_CHOICE_PARAMETER_VALUE_DEPTH {
        return None;
    }
    let fields = split_1c_braced_fields(value, 0)?;
    match fields.first()?.trim() {
        r#""U""# if fields.len() == 1 => Some(MetadataChoiceParameterValue::Nil),
        r#""S""# if fields.len() == 2 => Some(MetadataChoiceParameterValue::String(
            parse_1c_quoted_string(fields.get(1)?.trim())?,
        )),
        r#""B""# if fields.len() == 2 => {
            parse_1c_bool_field(Some(fields.get(1)?)).map(MetadataChoiceParameterValue::Boolean)
        }
        r#""N""# if fields.len() == 2 => {
            let value = fields.get(1)?.trim();
            information_register_decimal_is_valid(value)
                .then(|| MetadataChoiceParameterValue::Decimal(value.to_string()))
        }
        r#""D""# if fields.len() == 2 => {
            format_1c_date_time(fields.get(1)?.trim()).map(MetadataChoiceParameterValue::DateTime)
        }
        r##""#""## if fields.len() == 3 => {
            let type_id = fields.get(1)?.trim();
            if type_id.eq_ignore_ascii_case(DESIGN_TIME_REF_TYPE_UUID) {
                return parse_information_register_design_time_ref(value, type_index, object_refs)
                    .map(MetadataChoiceParameterValue::DesignTimeRef);
            }
            if !type_id.eq_ignore_ascii_case(FIXED_ARRAY_TYPE_UUID) {
                return None;
            }
            let nested = split_1c_braced_fields(fields.get(2)?, 0)?;
            let count = nested.first()?.trim().parse::<usize>().ok()?;
            let expected_len = count.checked_add(1)?;
            if nested.len() != expected_len {
                return None;
            }
            nested
                .iter()
                .skip(1)
                .map(|value| {
                    parse_metadata_choice_parameter_typed_value(
                        value,
                        type_index,
                        object_refs,
                        depth.checked_add(1)?,
                    )
                })
                .collect::<Option<Vec<_>>>()
                .map(MetadataChoiceParameterValue::FixedArray)
        }
        _ => None,
    }
}

fn metadata_object_field_candidates_around_header<'a>(
    text: &'a str,
    marker_start: usize,
    uuid: &str,
) -> Vec<(&'a str, Vec<&'a str>)> {
    let mut search_end = marker_start;
    let mut candidates = Vec::new();
    while let Some(start) = text[..search_end].rfind('{') {
        search_end = start;
        let Some(end) = scan_1c_braced_value(text, start) else {
            continue;
        };
        if marker_start >= end {
            continue;
        }
        let Some(fields) = split_1c_braced_fields(text, start) else {
            continue;
        };
        use ibcmd_format_schema::md_object::MdHeaderRevision;
        // A BusinessProcess attribute also has wrapper tag 3.
        match fields
            .first()
            .and_then(|tag| MdHeaderRevision::from_tag(tag.trim()))
        {
            Some(MdHeaderRevision::V1) => continue,
            Some(MdHeaderRevision::V3) if has_direct_index_identity(&fields, uuid) => continue,
            Some(MdHeaderRevision::V4)
                if has_direct_index_identity(&fields, uuid)
                    && is_metadata_header_text(&text[start..end]) =>
            {
                continue;
            }
            _ => {}
        }
        if metadata_header_field_index(&fields, uuid).is_none() {
            continue;
        }
        candidates.push((&text[start..end], fields));
    }
    candidates.sort_by_key(|(record, _)| record.len());
    candidates
}

fn parse_metadata_type_pattern_from_child_field_with_builtin(
    field: &str,
    type_index: &BTreeMap<String, String>,
    builtin_reference: fn(&str) -> Option<&'static str>,
) -> Option<Vec<ConstantValueType>> {
    if let Some(value_types) =
        parse_metadata_type_pattern_with_builtin(field, type_index, builtin_reference)
    {
        return Some(value_types);
    }
    let fields = split_1c_braced_fields(field, 0)?;
    if fields.first()?.trim() != "2" {
        return None;
    }
    fields
        .iter()
        .skip(1)
        .filter_map(|field| {
            parse_metadata_type_pattern_with_builtin(field, type_index, builtin_reference)
        })
        .next()
}

fn parse_chart_direct_object_reference(
    value: &str,
    expected_kind: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<String> {
    let uuid = parse_information_register_non_zero_uuid(value)?;
    let reference = unique_case_insensitive_object_reference(&uuid, object_refs)?;
    strict_chart_owner_reference(reference, expected_kind).then(|| reference.to_string())
}

fn strict_chart_owner_reference(reference: &str, expected_kind: &str) -> bool {
    let fields = reference.split('.').collect::<Vec<_>>();
    matches!(fields.as_slice(), [kind, name] if *kind == expected_kind && !name.is_empty())
}

/// Keep the owner graph's collection, identity and revision checks before
/// projecting individual properties for command, field and predefined indexes.
fn indexed_owner_fields<'a>(
    kind: &str,
    text: &'a str,
    header: &MetadataHeader,
) -> Option<OwnerFields<'a>> {
    use ibcmd_format_schema::{business_process, catalog, document};
    use owner_graph::OwnerGraphFamily;
    let (family, revisions) = match kind {
        "Catalog" => (OwnerGraphFamily::Catalog, catalog::OWNER_REVISIONS),
        "Document" => (OwnerGraphFamily::Document, document::OWNER_REVISIONS),
        "BusinessProcess" => (
            OwnerGraphFamily::BusinessProcess,
            business_process::OWNER_REVISIONS,
        ),
        _ => return None,
    };
    let owner = decode_owner_graph(family, text, header).ok()?.owner_fields;
    let tag = owner.first()?.trim();
    // The graph already checked the physical arity. Compact catalogs share
    // the indexed prefix with the full layout but have a different tail.
    let arity = family.layout().owner_field_count;
    let revision = revisions
        .iter()
        .find(|r| r.revision_tag == tag && r.arity == arity)?;
    Some(OwnerFields { revision, owner })
}

/// The declared length of a metadata object-reference collection, read off its
/// own counter rather than off how many of its members resolve. `<Owners/>` is
/// a declared zero; an owner whose reference the index cannot name is still a
/// declared owner.
fn metadata_reference_collection_len(value: &str) -> Option<usize> {
    let fields = split_information_register_braced_fields(value)?;
    if fields.first()?.trim() != "0" {
        return None;
    }
    let count = parse_information_register_usize(fields.get(1)?)?;
    if fields.len() != count.checked_add(2)? {
        return None;
    }
    Some(count)
}

/// `CodeLength` of a catalog whose `CodeType` is `String`, read off its owner
/// record; `None` for a numeric code or a record this reader cannot place.
pub(super) fn catalog_string_code_length(text: &str, uuid: &str) -> Option<usize> {
    use ibcmd_format_schema::{basic_db_object::CODE_NUMBER_TYPE_VALUES, catalog};
    let header = parse_metadata_header_from_text(text, uuid)?;
    let fields = indexed_owner_fields("Catalog", text, &header)?;
    let code_type = parse_exchange_plan_u32(fields.get(catalog::F_CODE_TYPE)?)?;
    if CODE_NUMBER_TYPE_VALUES
        .from_brace(&code_type.to_string())?
        .xml?
        != "String"
    {
        return None;
    }
    usize::try_from(parse_exchange_plan_u32(
        fields.get(catalog::F_CODE_LENGTH)?,
    )?)
    .ok()
}

fn parse_document_journal_registered_documents(
    value: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<Vec<String>> {
    use ibcmd_format_schema::document_journal::F_REGISTERED_DOCUMENTS;
    use ibcmd_ir::db_object_codec::checked_reference_ids;

    let list = ibcmd_restructure::brace::parse_row_strict(value.trim().as_bytes()).ok()?;
    let ids = checked_reference_ids(&list, F_REGISTERED_DOCUMENTS).ok()?;
    let mut seen = BTreeSet::new();
    let mut documents = Vec::new();
    for id in ids {
        let uuid = parse_information_register_non_zero_uuid(id.ok()?)?;
        let reference = resolve_journal_document_reference(&uuid, object_refs)?;
        let name = reference.strip_prefix("Document.")?;
        if name.is_empty() || name.contains('.') || !seen.insert(reference.to_lowercase()) {
            return None;
        }
        documents.push(reference);
    }
    Some(documents)
}

/// A bound that is not a string (`{"N",0}`) travels as the string bound does,
/// behind this marker, the XML type and the marker again.
const TYPED_BOUND_MARKER: char = '\u{1}';

fn typed_bound(xsi_type: &str, text: &str) -> String {
    format!("{TYPED_BOUND_MARKER}{xsi_type}{TYPED_BOUND_MARKER}{text}")
}

/// The bound a `{"N",..}`, `{"D",..}` or `{"B",..}` member states.
fn parse_typed_bound_member(fields: &[&str]) -> Option<String> {
    if fields.len() != 2 {
        return None;
    }
    let text = fields.get(1)?.trim();
    match fields.first()?.trim() {
        r#""N""# => {
            information_register_decimal_is_valid(text).then(|| typed_bound("xs:decimal", text))
        }
        r#""D""# => format_1c_date_time(text).map(|date| typed_bound("xs:dateTime", &date)),
        r#""B""# => parse_1c_bool_flag(text)
            .map(|flag| typed_bound("xs:boolean", if flag { "true" } else { "false" })),
        _ => None,
    }
}

fn is_xml_1_0_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{0009}' | '\u{000a}' | '\u{000d}' | '\u{0020}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}'
    )
}

struct HttpServiceChildCandidate {
    start: usize,
    end: usize,
    header: MetadataHeader,
    strings: Vec<String>,
    is_method: bool,
    schema_verified_template: bool,
}

fn parse_http_service_url_templates_from_text(
    text: &str,
    owner_uuid: &str,
) -> Vec<HttpServiceUrlTemplateProperties> {
    let candidates = http_service_child_candidates_from_text(text, owner_uuid);
    let method_candidates = candidates
        .iter()
        .filter_map(|candidate| {
            if !candidate.is_method {
                return None;
            }
            let http_method = candidate.strings.first()?;
            let handler = candidate.strings.get(1)?;
            Some(HttpServiceChildCandidate {
                start: candidate.start,
                end: candidate.end,
                header: candidate.header.clone(),
                strings: vec![http_method.clone(), handler.clone()],
                is_method: true,
                schema_verified_template: false,
            })
        })
        .collect::<Vec<_>>();

    let mut seen = BTreeSet::new();
    let template_candidates = candidates
        .into_iter()
        .filter_map(|candidate| {
            let template = candidate.strings.first()?.clone();
            if candidate.is_method
                || (!candidate.schema_verified_template
                    && !is_http_service_url_template_text(&template))
                || !seen.insert(candidate.header.uuid.clone())
            {
                return None;
            }
            Some((candidate, template))
        })
        .collect::<Vec<_>>();

    template_candidates
        .iter()
        .enumerate()
        .map(|(index, (candidate, template))| {
            let next_template_start = template_candidates
                .get(index + 1)
                .map(|(next_candidate, _)| next_candidate.start)
                .unwrap_or(usize::MAX);
            let methods = method_candidates
                .iter()
                .filter(|method| {
                    method.start > candidate.start && method.start < next_template_start
                })
                .map(|method| HttpServiceMethodProperties {
                    header: method.header.clone(),
                    http_method: method.strings[0].clone(),
                    handler: method.strings[1].clone(),
                })
                .collect::<Vec<_>>();
            HttpServiceUrlTemplateProperties {
                header: candidate.header.clone(),
                template: template.clone(),
                methods,
            }
        })
        .collect()
}

#[cfg(test)]
#[test]
fn http_service_index_keeps_a_named_patch_handler() {
    use ibcmd_format_schema::http_service::{
        HTTP_METHODS_COLLECTION_ID, HTTP_URL_TEMPLATES_COLLECTION_ID,
    };

    let service = "10000000-0000-4000-8000-000000000001";
    let template = "20000000-0000-4000-8000-000000000002";
    let method = "30000000-0000-4000-8000-000000000003";
    let header = |id: &str, name: &str| {
        format!(
            r#"{{3,{{1,0,{id}}},"{name}",{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0}}"#
        )
    };
    let handler = format!(r#"{{0,"HandleEdit",10,{}}}"#, header(method, "Edit"));
    let route = format!(r#"{{0,"/items",{}}}"#, header(template, "Items"));
    let root = format!(r#"{{2,"api",{},2,20}}"#, header(service, "Api"));
    let methods = format!("{{{HTTP_METHODS_COLLECTION_ID},1,{{{handler},0}}}}");
    let routes = format!("{{{HTTP_URL_TEMPLATES_COLLECTION_ID},1,{{{route},1,{methods}}}}}");
    let text = format!("{{1,{root},1,{routes}}}");

    let templates = parse_http_service_url_templates_from_text(&text, service);
    assert_eq!(templates.len(), 1);
    assert_eq!(templates[0].methods.len(), 1);
    let entry = &templates[0].methods[0];
    assert_eq!(entry.header.name, "Edit");
    assert_eq!(entry.http_method, "PATCH");
    assert_eq!(entry.handler, "HandleEdit");
}

fn http_service_child_candidates_from_text(
    text: &str,
    owner_uuid: &str,
) -> Vec<HttpServiceChildCandidate> {
    use ibcmd_format_schema::{SlotAccounting::Header, http_service};

    let mut candidates = Vec::new();
    let mut seen = BTreeSet::new();
    for (header, marker_start) in nested_headers_with_offsets_from_text(text, owner_uuid, |_| true)
    {
        let Some((start, end, fields)) =
            innermost_metadata_object_fields_around_header(text, marker_start, &header.uuid)
        else {
            continue;
        };
        if !seen.insert(header.uuid.clone()) {
            continue;
        }
        let Some(header_index) = metadata_header_field_index(&fields, &header.uuid) else {
            continue;
        };
        // Match the same field slots as the IR without decoding the whole
        // service while indexing a potentially partial descriptor.
        let template = &http_service::URL_TEMPLATE_BASE.revision;
        let method = &http_service::METHOD_BASE.revision;
        let (strings, is_method, schema_verified_template) = if template.slots.get(header_index)
            == Some(&Header)
            && fields.first().map(|tag| tag.trim()) == Some(template.revision_tag)
            && fields.len() == template.arity
        {
            let owner = OwnerFields {
                revision: template,
                owner: fields,
            };
            let Some(template) = owner
                .get(http_service::F_TEMPLATE)
                .and_then(|value| parse_1c_quoted_string(value.trim()))
            else {
                continue;
            };
            (vec![template], false, true)
        } else if method.slots.get(header_index) == Some(&Header)
            && fields.first().map(|tag| tag.trim()) == Some(method.revision_tag)
        {
            let owner = OwnerFields {
                revision: method,
                owner: fields,
            };
            let Some(method) = owner
                .get(http_service::F_HTTP_METHOD)
                .and_then(|code| http_service_method_from_code(code.trim()))
                .or_else(|| canonical_http_service_method_name(&header.name))
            else {
                continue;
            };
            let Some(handler) = owner
                .get(http_service::F_HANDLER)
                .and_then(|value| parse_1c_quoted_string(value.trim()))
            else {
                continue;
            };
            (vec![method.to_owned(), handler], true, false)
        } else {
            // Standalone reference discovery also accepts header-first rows
            // with the method and handler already spelled as strings.
            let strings = fields
                .iter()
                .skip(header_index + 1)
                .filter_map(|field| parse_1c_quoted_string(field.trim()))
                .collect::<Vec<_>>();
            match (
                strings
                    .first()
                    .and_then(|method| canonical_http_service_method_name(method)),
                strings.get(1),
            ) {
                (Some(method), Some(handler)) => {
                    (vec![method.to_string(), handler.clone()], true, false)
                }
                _ => (strings, false, false),
            }
        };
        if strings.is_empty() {
            continue;
        }
        candidates.push(HttpServiceChildCandidate {
            start,
            end,
            header,
            strings,
            is_method,
            schema_verified_template,
        });
    }
    candidates
}

/// The `{` positions before `limit` that a backward `rfind('{')` sweep with
/// per-candidate `scan_1c_braced_value` could accept as enclosing `limit` --
/// in the sweep's own visit order (decreasing position).
///
/// Under the scanner's lexical rules (a doubled-quote 1C string literal is
/// text, a stray `}` closes nothing) an out-of-string brace either closes
/// before `limit` -- its scan starts in the same lexer phase and finds the
/// same `}`, so the sweep rejects it as non-enclosing -- or is still open at
/// `limit`, i.e. an ancestor of the offset. The only other positions the
/// sweep ever accepts are `{` bytes *inside string literals*: their scan
/// starts in the wrong phase (out-of-string) and can run to an arbitrary
/// end, so they cannot be ruled out structurally and are returned alongside
/// the ancestors to keep the fast path byte-for-byte equal to the sweep.
/// That equivalence is not hypothetical: ERP УХ 3.2.12.6 carries a common
/// form whose exported bytes flip if in-string braces are dropped from the
/// candidate set.
fn enclosing_brace_candidates_before(text: &str, limit: usize) -> Vec<usize> {
    let bytes = &text.as_bytes()[..limit.min(text.len())];
    let mut ancestors = Vec::new();
    let mut in_string_opens = Vec::new();
    let mut in_string = false;
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if in_string {
            match byte {
                b'"' => {
                    if bytes.get(index + 1) == Some(&b'"') {
                        index += 2;
                        continue;
                    }
                    in_string = false;
                }
                b'{' => in_string_opens.push(index),
                _ => {}
            }
        } else {
            match byte {
                b'"' => in_string = true,
                b'{' => ancestors.push(index),
                b'}' => {
                    ancestors.pop();
                }
                _ => {}
            }
        }
        index += 1;
    }
    let mut candidates = ancestors;
    candidates.append(&mut in_string_opens);
    candidates.sort_unstable_by(|left, right| right.cmp(left));
    candidates
}

fn innermost_metadata_object_fields_around_header<'a>(
    text: &'a str,
    marker_start: usize,
    uuid: &str,
) -> Option<(usize, usize, Vec<&'a str>)> {
    // The previous spelling walked `rfind('{')` back through *every* brace
    // of the prefix and scanned each one to ask whether it encloses
    // `marker_start` -- quadratic in object size, and the dominant
    // sequential cost of the reference-index phases
    // (docs/evidence/export-superlinear-analysis.md, место №2). One forward
    // pass now collects the only positions that sweep could ever accept
    // (see `enclosing_brace_candidates_before`); they are visited in the
    // sweep's own order with its exact strictly-smaller-`end` replacement
    // rule, so ties and pathological in-string candidates resolve
    // identically.
    let mut best: Option<(usize, usize, Vec<&'a str>)> = None;
    for start in enclosing_brace_candidates_before(text, marker_start) {
        let Some(end) = scan_1c_braced_value(text, start) else {
            continue;
        };
        if marker_start >= end {
            continue;
        }
        let Some(fields) = split_1c_braced_fields(text, start) else {
            continue;
        };
        // This walk historically passes through every 1 and 3 wrapper.
        // Only a fixed-size V2 header shares its tag with the typed record.
        use ibcmd_format_schema::md_object::MdHeaderRevision;
        match fields
            .first()
            .and_then(|tag| MdHeaderRevision::from_tag(tag.trim()))
        {
            Some(MdHeaderRevision::V1 | MdHeaderRevision::V3) => continue,
            Some(MdHeaderRevision::V2)
                if MdHeaderRevision::V2
                    .spec()
                    .is_some_and(|spec| fields.len() == spec.fixed_arity()) =>
            {
                continue;
            }
            Some(MdHeaderRevision::V4)
                if has_direct_index_identity(&fields, uuid)
                    && is_metadata_header_text(&text[start..end]) =>
            {
                continue;
            }
            _ => {}
        }
        if metadata_header_field_index(&fields, uuid).is_none() {
            continue;
        }
        if best.as_ref().map(|(_, best_end, _)| end < *best_end) != Some(false) {
            best = Some((start, end, fields));
        }
    }
    best
}

fn is_http_service_url_template_text(value: &str) -> bool {
    value.starts_with('/') || value.contains('{') || value == "*"
}

/// Exact pattern field of the typed-value wrapper that owns this header.
/// The adopted-constant compiler uses the main configuration's stored
/// pattern when the extension's own XML does not control its Type.
fn typed_metadata_value_pattern_before(text: &str, marker_start: usize) -> Option<&str> {
    // Two counted blocks separate `marker_start` from the type pattern: the
    // header-wrapper (`{2,` or `{3,`, see `enclosing_counted_block_start`)
    // and, one level out, this typed-value wrapper. A literal `rfind("{2,"`
    // here used to work only because the two counts usually differ; when a
    // record's header wrapper also happens to declare `2` (the same
    // constant-arity defect as the header-wrapper itself), the blind
    // backward search latched onto that closer, inner `{2,` instead of the
    // real outer one and read the wrong slot entirely.
    let header_wrapper_start = enclosing_counted_block_start(text, marker_start)?;
    let typed_object_start = enclosing_counted_block_start(text, header_wrapper_start)?;
    let typed_fields = split_1c_braced_fields(text, typed_object_start)?;
    typed_fields.get(2).copied()
}

/// The platform's standard pictures, named and stored through the one table
/// of the crate (`metadata_model::standard_pictures`).
pub(crate) use ibcmd_metadata_model::metadata_model::standard_pictures::standard_picture_name;
#[expect(
    unused_imports,
    reason = "Retain the original crate-internal standard-picture compatibility path"
)]
pub(crate) use ibcmd_metadata_model::metadata_model::standard_pictures::standard_picture_uuid;

/// A command's parameter type pattern, keeping an unnameable type identifier
/// instead of losing the whole list to it.
///
/// This is the rule the form pattern reader already follows
/// (`parse_form_metadata_type_pattern`): the platform preserves a type
/// identifier the configuration resolves to no name rather than discarding the
/// block. The command reader had no such fallback, so one stale identifier
/// turned the whole pattern into `None`, which `unwrap_or_default` then wrote
/// as an empty `<CommandParameterType/>`.
///
/// Evidence, ERP УХ 3.3.3.3 `Reports/АналитикаПотребностиПоДокументу`: the
/// navigation command's pattern names six types, of which the platform writes
/// four as `cfg:DocumentRef.…` and the remaining two -- `4d285bf9-…` and
/// `fa6b56de-…`, which the whole native export mentions nowhere else -- as
/// `<v8:TypeId>`. Storage interleaves them (`Type Type Type TypeId Type
/// TypeId`) and the platform writes the names first and the identifiers last,
/// so the unnameable ones are moved behind the named ones, each group keeping
/// its own order -- the same stable partition the root metadata `<Type>` block
/// already applies to its type sets.
fn parse_command_parameter_type_pattern(
    value: &str,
    type_index: &BTreeMap<String, String>,
) -> Option<Vec<ConstantValueType>> {
    let fields = split_1c_braced_fields(value, 0)?;
    if fields.first()?.trim() != r#""Pattern""# {
        return None;
    }
    let value_types = fields
        .iter()
        .skip(1)
        .map(|field| {
            parse_metadata_type_pattern_element(field, type_index).or_else(|| {
                let element = split_1c_braced_fields(field, 0)?;
                (element.first()?.trim() == r##""#""## && element.len() >= 2)
                    .then(|| parse_uuid_field(element.get(1)?.trim()))
                    .flatten()
                    .map(|type_id| ConstantValueType::TypeId { type_id })
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let (mut named, unnameable): (Vec<_>, Vec<_>) = value_types
        .into_iter()
        .partition(|value_type| !matches!(value_type, ConstantValueType::TypeId { .. }));
    named.extend(unnameable);
    Some(named)
}

pub(crate) use ibcmd_1c_vocab::COMMON_COMMAND_GROUPS;

fn common_command_group_name(uuid: &str) -> Option<&'static str> {
    let uuid = uuid.to_ascii_lowercase();
    COMMON_COMMAND_GROUPS
        .iter()
        .find(|(id, _)| *id == uuid)
        .map(|(_, name)| *name)
}

/// A style body opens with its format tag and its declared item count.
///
/// Read off the extracted `Styles/Основной/Ext/Style.xml` bodies of both
/// stand configurations that own a style -- Документооборот КОРП 3.0.21.3
/// (`{1,105,…}`, 105 members, 105 `<Item>` in the native export) and ERP УХ
/// 3.2.12.6 (`{1,231,…}`, 231 and 231). The reader previously demanded `2`
/// here, and `4`/`8` for the value tuples below, none of which any platform
/// byte on the stand writes; the style item family's own reader, which does
/// export byte-exactly, has always read the very same tuples as `3` and `7`.
const STYLE_BODY_TAG: &str = "1";
const STYLE_BODY_COLOR_TAG: &str = "3";
const STYLE_BODY_BORDER_TAG: &str = "3";
const STYLE_BODY_FONT_TAG: &str = "7";
/// Platform 8.5 writes the body one version up: tag `2`, colours `{4,<variant>,
/// {<code>},0}`, fonts `{8,...}` (the БСП 8.5 extension `_ДемоРасширение`, the
/// only style body on the 8.5 stand), and after the declared items one record
/// `{1,{0,<colour>}}` that the export prints as the item `FirstBrand`.
const STYLE_BODY_TAG_8_5_1: &str = "2";
const STYLE_BODY_FONT_TAG_8_5_1: &str = "8";
/// The only font form a style body is evidenced to carry: a reference to a
/// style item (`kind="StyleItem"`). `Absolute` and `WindowsFont` bodies would
/// need their own member layout, and neither appears on the stand.
const STYLE_BODY_FONT_STYLE_ITEM_KIND: &str = "2";

/// The order a style writes its items in: the standard items first, in the
/// platform's own fixed order, then the configuration's style items in the
/// configuration's child order.
///
/// A style body stores its members in no order the export can use -- ERP УХ
/// 3.3.3.3 stores its 202 configuration style items in almost exactly reverse
/// name order -- so the writer has always had to impose one, and it imposed
/// the name order. That is right for all but three of those 202: the platform
/// writes `ТекстСправочнойНадписи` before `ТекстПодобранногоЗначенияЦвет` and
/// `ТекстПредопределенногоЗначения`, and `ЦветСводнойСерииДиаграммы` before
/// `ЦветРамкиПоля`, none of which any name order produces.
///
/// The configuration's own child order does produce them: the 202 items of
/// `Styles/Основной/Ext/Style.xml`, in the order the platform writes them, are
/// exactly the configuration's 538 `<StyleItem>` children filtered to the 202
/// the style carries -- character for character, with no exception. Name order
/// stays the tiebreaker for an item the configuration's child index does not
/// carry, so a style read without that index writes exactly what it wrote
/// before.
#[doc(hidden)]
pub fn extract_style_body_xml(
    bytes: &[u8],
    object_refs: &BTreeMap<String, String>,
    configuration_root_child_order: &BTreeMap<String, usize>,
    source_version: InfobaseConfigSourceVersion,
) -> Result<String> {
    extract_style_body_with_model(
        bytes,
        object_refs,
        configuration_root_child_order,
        source_version,
        None,
    )
}

fn extract_style_body_with_model(
    bytes: &[u8],
    object_refs: &BTreeMap<String, String>,
    configuration_root_child_order: &BTreeMap<String, usize>,
    source_version: InfobaseConfigSourceVersion,
    model: Option<&model_export::ModelExport>,
) -> Result<String> {
    let inflated = inflate_raw_deflate(bytes)?;
    let text = String::from_utf8(inflated)?;
    let mut items = parse_style_body_items(text.trim_start_matches('\u{feff}'), object_refs, model)
        .context("failed to parse style body")?;
    items.sort_by(|left, right| {
        let configuration_order = |item: &StyleBodyItem| {
            item.uuid
                .as_ref()
                .and_then(|uuid| configuration_root_child_order.get(uuid))
                .copied()
                .unwrap_or(usize::MAX)
        };
        left.trailing
            .cmp(&right.trailing)
            .then_with(|| {
                left.standard_order
                    .unwrap_or(usize::MAX)
                    .cmp(&right.standard_order.unwrap_or(usize::MAX))
            })
            .then_with(|| configuration_order(left).cmp(&configuration_order(right)))
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            .then_with(|| left.name.cmp(&right.name))
    });
    Ok(format_style_body_xml(&items, source_version))
}

fn parse_style_body_items(
    text: &str,
    object_refs: &BTreeMap<String, String>,
    model: Option<&model_export::ModelExport>,
) -> Option<Vec<StyleBodyItem>> {
    use ibcmd_schema::metadata_storage_facts::StyleBodyLayout;
    let fields = split_1c_braced_fields(text, 0)?;
    let layout_8_5_1 = match fields.first()?.trim() {
        STYLE_BODY_TAG => false,
        STYLE_BODY_TAG_8_5_1 => true,
        _ => return None,
    };
    let declared_count = fields.get(1)?.trim().parse::<usize>().ok()?;
    // An 8.5 body may close with the brand-colour record.
    let brand = if layout_8_5_1 && fields.len() == declared_count + 3 {
        fields.last()
    } else {
        None
    };
    if fields.len() != declared_count + 2 + usize::from(brand.is_some()) {
        return None;
    }
    let mut items = Vec::new();
    let color = |value: &str| {
        let text = parse_style_body_color_value(value, object_refs, layout_8_5_1, model)?;
        Some(StyleBodyLayout::color_xml(&escape_xml_text(&text)))
    };
    for field in fields.iter().skip(2).take(declared_count) {
        let entry = split_1c_braced_fields(field, 0)?;
        let (name, standard_order, uuid) = style_body_item_name(entry.first()?, object_refs)?;
        let value = entry.get(2)?;
        let value_xml = match entry.get(1)?.trim() {
            StyleBodyLayout::VALUE_COLOR => color(value)?,
            // Only colours were measured with a deleted default style.
            // Font and border references retain their normal name resolution.
            StyleBodyLayout::VALUE_FONT => {
                parse_style_body_font_xml(value, object_refs, layout_8_5_1)?
            }
            StyleBodyLayout::VALUE_BORDER => parse_style_body_border_xml(value, object_refs)?,
            _ => return None,
        };
        // The stored count was checked above. Omit only after decoding
        // the complete entry, so a bad value cannot hide behind a lost key.
        if let Some(id) = uuid.as_deref()
            && !object_refs.contains_key(id)
        {
            match model.and_then(|model| model.names().absent_object(id)) {
                Some(true) => continue,
                Some(false) => return None,
                None => {}
            }
        }
        items.push(StyleBodyItem {
            name,
            standard_order,
            uuid,
            value_xml,
            trailing: false,
        });
    }
    // `{0}` is a brand record with no colour (`Styles/Основной` of a
    // configuration stored by 8.5), which writes nothing.
    let brand =
        brand.filter(|record| ibcmd_schema::metadata_storage_facts::style_brand_has_color(record));
    if let Some(brand) = brand {
        // `{1,{0,<colour>}}`: one colour, item 0.
        let record = split_1c_braced_fields(brand, 0)?;
        let entry = split_1c_braced_fields(record.get(1)?, 0)?;
        if record.len() != 2 || record.first()?.trim() != "1" || entry.len() != 2 {
            return None;
        }
        if entry.first()?.trim() != "0" {
            return None;
        }
        items.push(StyleBodyItem {
            name: "FirstBrand".to_string(),
            standard_order: None,
            uuid: None,
            value_xml: color(entry.get(1)?)?,
            trailing: true,
        });
    }
    Some(items)
}

fn style_body_item_name(
    key: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<(String, Option<usize>, Option<String>)> {
    let fields = split_1c_braced_fields(key, 0)?;
    if fields.len() == 1 {
        let code = fields.first()?.trim().parse::<i32>().ok()?;
        let (order, name) = style_item::order_and_name(code)?;
        return Some((name.to_string(), Some(order), None));
    }
    if fields.first()?.trim() == "0" {
        let uuid = parse_uuid_field(fields.get(1)?.trim())?;
        let name = object_refs
            .get(&uuid)
            .cloned()
            .unwrap_or_else(|| format!("StyleItem.{uuid}"));
        return Some((name, None, Some(uuid)));
    }
    None
}

fn style_body_ref_name(
    ref_value: &str,
    object_refs: &BTreeMap<String, String>,
    lookup: fn(i32) -> Option<ibcmd_1c_vocab::style_item::StyleItem>,
) -> Option<String> {
    let fields = split_1c_braced_fields(ref_value, 0)?;
    if fields.len() == 1 {
        let code = fields.first()?.trim().parse::<i32>().ok()?;
        // The expected kind is the caller's: a border code in a colour or font
        // reference is not that reference, and must stay unresolved.
        return lookup(code).map(|item| format!("style:{}", item.name));
    }
    if fields.first()?.trim() == "0" {
        let uuid = parse_uuid_field(fields.get(1)?.trim())?;
        return object_refs
            .get(&uuid)
            .and_then(|reference| reference.strip_prefix("StyleItem."))
            .map(|name| format!("style:{name}"));
    }
    None
}

fn parse_style_body_color_value(
    value: &str,
    object_refs: &BTreeMap<String, String>,
    layout_8_5_1: bool,
    model: Option<&model_export::ModelExport>,
) -> Option<String> {
    use ibcmd_schema::metadata_storage_facts::StyleBodyLayout;
    let fields = split_1c_braced_fields(value, 0)?;
    if layout_8_5_1 {
        // `{4,<variant>,{<code>},0}`, or with the variant repeated in the
        // last member -- the shape every other 8.5 colour tuple takes and the
        // one `Styles/Основной` of a configuration stored by 8.5 carries
        // (`{4,3,{-1},3}`, 161 items).
        if !ibcmd_schema::metadata_storage_facts::style_color_85_layout(&fields) {
            return None;
        }
    } else if fields.first()?.trim() != STYLE_BODY_COLOR_TAG {
        return None;
    }
    let variant = fields.get(1)?.trim().parse::<i32>().ok()?;
    let code_fields = split_1c_braced_fields(fields.get(2)?, 0)?;
    let code = code_fields.first()?.trim().parse::<i32>().ok()?;
    match variant {
        0 => parse_moxel_direct_color(&code.to_string()),
        2 => spellings::web(code),
        3 => {
            if let [tag, id] = code_fields.as_slice()
                && tag.trim() == StyleBodyLayout::ZERO
                && let Some(model) = model
            {
                let uuid = parse_non_zero_uuid(id)?.to_ascii_lowercase();
                // Losing the default style also detaches a live custom colour.
                // A different kind or an unreadable declaration still fails.
                let detached = match object_refs.get(&uuid) {
                    Some(name) if name.starts_with(StyleBodyLayout::ITEM_PREFIX) => {
                        model.absent_default_style()
                    }
                    Some(_) => return None,
                    None => model.names().absent_object(&uuid) == Some(true),
                };
                if detached {
                    return Some(format!("{}{uuid}", StyleBodyLayout::COLOR_UUID_PREFIX));
                }
            }
            style_body_ref_name(fields.get(2)?, object_refs, style_item::color_by_code)
        }
        _ => None,
    }
}

/// A style body's font value is the same physical tuple `StyleItems/*.xml`
/// carries, so it is read the same way: the mask at slot 2 declares which of
/// height/weight/italic/underline/strikeout actually follow the reference, and
/// the scale sits one past whatever the mask consumed. Reading fixed slots
/// instead only happened to work for a mask that declares all of them.
///
/// Attribute order follows the native export: reference, then the members the
/// mask declared, then `kind`, then a non-default scale -- ERP УХ 3.2.12.6
/// writes `<Font ref="style:TextFont" bold="false" italic="false"
/// underline="false" strikeout="true" kind="StyleItem"/>` for the one body
/// font on the stand whose mask declares members (`{7,2,60,{-20},400,0,0,1,
/// 1,100}`), and both configurations write `<Font ref="style:…"
/// kind="StyleItem"/>` for every mask-0 one.
fn parse_style_body_font_xml(
    value: &str,
    object_refs: &BTreeMap<String, String>,
    layout_8_5_1: bool,
) -> Option<String> {
    let fields = split_1c_braced_fields(value, 0)?;
    let font_tag = if layout_8_5_1 {
        STYLE_BODY_FONT_TAG_8_5_1
    } else {
        STYLE_BODY_FONT_TAG
    };
    if fields.first()?.trim() != font_tag
        || fields.get(1)?.trim() != STYLE_BODY_FONT_STYLE_ITEM_KIND
    {
        return None;
    }
    let mut attrs = Vec::<(&str, String)>::new();
    attrs.push((
        "ref",
        style_body_ref_name(fields.get(3)?, object_refs, style_item::font_by_code)?,
    ));

    let mask = fields.get(2)?.trim().parse::<u32>().ok()?;
    let mut cursor = 4usize;
    if let Some(height) = style_font_member(&fields, mask, STYLE_FONT_MEMBER_HEIGHT, &mut cursor)
        && let Some(height) = font_height_xml(Some(height))
    {
        attrs.push(("height", height));
    }
    if let Some(weight) = style_font_member(&fields, mask, STYLE_FONT_MEMBER_WEIGHT, &mut cursor) {
        let weight = weight.parse::<i32>().unwrap_or(STYLE_FONT_DEFAULT_WEIGHT);
        attrs.push((
            "bold",
            xml_bool(weight >= STYLE_FONT_BOLD_WEIGHT).to_string(),
        ));
    }
    for (bit, name) in [
        (STYLE_FONT_MEMBER_ITALIC, "italic"),
        (STYLE_FONT_MEMBER_UNDERLINE, "underline"),
        (STYLE_FONT_MEMBER_STRIKEOUT, "strikeout"),
    ] {
        if let Some(raw) = style_font_member(&fields, mask, bit, &mut cursor) {
            let flag = parse_1c_bool_flag(raw).unwrap_or(false);
            attrs.push((name, xml_bool(flag).to_string()));
        }
    }
    attrs.push(("kind", "StyleItem".to_string()));
    let scale = fields
        .get(cursor.saturating_add(1))
        .map(|field| field.trim())
        .unwrap_or(STYLE_FONT_DEFAULT_SCALE);
    if scale != STYLE_FONT_DEFAULT_SCALE {
        attrs.push(("scale", scale.to_string()));
    }

    Some(format_empty_style_body_value("Font", &attrs))
}

fn parse_style_body_border_xml(
    value: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<String> {
    let fields = split_1c_braced_fields(value, 0)?;
    if fields.first()?.trim() != STYLE_BODY_BORDER_TAG {
        return None;
    }
    let reference = style_body_ref_name(fields.get(2)?, object_refs, style_item::by_code)?;
    Some(format_empty_style_body_value(
        "Border",
        &[("ref", reference)],
    ))
}

fn format_empty_style_body_value(element: &str, attrs: &[(&str, String)]) -> String {
    let mut xml = format!("<{element}");
    for (name, value) in attrs {
        xml.push_str(&format!(" {name}=\"{}\"", escape_xml_text(value)));
    }
    xml.push_str("/>");
    xml
}

/// The envelope the platform writes around a style body: a byte-order mark, a
/// nine-namespace `Style` root at the export dialect, and no trailing newline
/// after `</Style>` -- exactly the frame `Styles/Основной/Ext/Style.xml`
/// carries in both stand configurations that own a style. The extra
/// palette namespace and brand trailer appear on 8.5.1.1621 and
/// 8.5.4.2145. Native 8.3.27.2214 omits both.
fn format_style_body_xml(
    items: &[StyleBodyItem],
    source_version: InfobaseConfigSourceVersion,
) -> String {
    let mut xml = String::from(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<Style xmlns=\"http://v8.1c.ru/8.3/xcf/extrnprops\" xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" xmlns:web=\"http://v8.1c.ru/8.1/data/ui/colors/web\" xmlns:win=\"http://v8.1c.ru/8.1/data/ui/colors/windows\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n",
    );
    let modern = matches!(
        source_version,
        InfobaseConfigSourceVersion::V2_21 | InfobaseConfigSourceVersion::V2_22
    );
    if modern {
        const STYLE_NAMESPACE_ATTRIBUTE: &str =
            " xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\"";
        const PALETTE_NAMESPACE_ATTRIBUTE: &str =
            " xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\"";
        if let Some(style_index) = xml.find(STYLE_NAMESPACE_ATTRIBUTE) {
            xml.insert_str(style_index, PALETTE_NAMESPACE_ATTRIBUTE);
        }
    }
    for item in items.iter().filter(|item| modern || !item.trailing) {
        xml.push_str(&format!(
            "\t<Item name=\"{}\">\r\n\t\t{}\r\n\t</Item>\r\n",
            escape_xml_text(&item.name),
            item.value_xml
        ));
    }
    xml.push_str("</Style>");
    xml
}

const STYLE_FONT_MEMBER_HEIGHT: u32 = 2;
const STYLE_FONT_MEMBER_WEIGHT: u32 = 4;
const STYLE_FONT_MEMBER_ITALIC: u32 = 8;
const STYLE_FONT_MEMBER_UNDERLINE: u32 = 16;
const STYLE_FONT_MEMBER_STRIKEOUT: u32 = 32;
const STYLE_FONT_DEFAULT_WEIGHT: i32 = 400;
const STYLE_FONT_BOLD_WEIGHT: i32 = 700;
const STYLE_FONT_DEFAULT_SCALE: &str = "100";

/// Reads the member the mask declares at `cursor`, advancing it only when
/// that member is actually present.
fn style_font_member<'a>(
    font_fields: &[&'a str],
    mask: u32,
    bit: u32,
    cursor: &mut usize,
) -> Option<&'a str> {
    if mask & bit == 0 {
        return None;
    }
    let value = font_fields.get(*cursor).map(|field| field.trim());
    *cursor = cursor.saturating_add(1);
    value
}

fn font_height_xml(raw: Option<&str>) -> Option<String> {
    let value = raw?.parse::<i32>().ok()?;
    let height = value / 10;
    if height == 0 {
        return None;
    }
    Some(height.to_string())
}

fn parse_metadata_type_pattern(
    value: &str,
    type_index: &BTreeMap<String, String>,
) -> Option<Vec<ConstantValueType>> {
    parse_metadata_type_pattern_with_builtin(value, type_index, builtin_type_reference)
}

/// [`ibcmd_1c_vocab::parse_form_metadata_type_pattern`] with the
/// extension-export state as its `keeps_unresolved_type_id`. The form reader
/// passes the state it was built with instead (`form_body::parse_form_type_pattern`).
#[cfg(test)]
fn parse_form_metadata_type_pattern(
    value: &str,
    type_index: &BTreeMap<String, String>,
) -> Option<Vec<ConstantValueType>> {
    ibcmd_1c_vocab::parse_form_metadata_type_pattern(
        value,
        type_index,
        extension_export_keeps_unresolved_type_id,
    )
}

fn parse_metadata_type_pattern_with_builtin(
    value: &str,
    type_index: &BTreeMap<String, String>,
    builtin_reference: fn(&str) -> Option<&'static str>,
) -> Option<Vec<ConstantValueType>> {
    let fields = split_1c_braced_fields(value, 0)?;
    if fields.first()?.trim() != r#""Pattern""# {
        return None;
    }
    fields
        .iter()
        .skip(1)
        .map(|field| {
            parse_metadata_type_pattern_element_with_builtin(field, type_index, builtin_reference)
                .or_else(|| {
                    let type_id = metadata_type_pattern_field_type_id(field)?;
                    (!type_id.is_empty()).then_some(ConstantValueType::TypeId { type_id })
                })
        })
        .collect()
}

fn parse_metadata_type_pattern_element(
    value: &str,
    type_index: &BTreeMap<String, String>,
) -> Option<ConstantValueType> {
    parse_metadata_type_pattern_element_with_builtin(value, type_index, builtin_type_reference)
}

/// [`ibcmd_1c_vocab::parse_metadata_type_pattern_element_with_builtin`] with
/// the extension-export state as its `keeps_unresolved_type_id`.
fn parse_metadata_type_pattern_element_with_builtin(
    value: &str,
    type_index: &BTreeMap<String, String>,
    builtin_reference: fn(&str) -> Option<&'static str>,
) -> Option<ConstantValueType> {
    ibcmd_1c_vocab::parse_metadata_type_pattern_element_with_builtin(
        value,
        type_index,
        builtin_reference,
        extension_export_keeps_unresolved_type_id,
    )
}

/// Whether a pattern element keeps a type id the configuration index and the
/// platform tables both miss: only while an extension export runs, where such
/// an id names a type of the extended configuration.
fn extension_export_keeps_unresolved_type_id() -> bool {
    extension::active().is_some()
}

fn format_full_metadata_source_xml(
    kind: &str,
    header: &MetadataHeader,
    source_version: InfobaseConfigSourceVersion,
) -> String {
    let mut xml = format!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" xmlns:app=\"http://v8.1c.ru/8.2/managed-application/core\" xmlns:cfg=\"http://v8.1c.ru/8.1/data/enterprise/current-config\" xmlns:cmi=\"http://v8.1c.ru/8.2/managed-application/cmi\" xmlns:ent=\"http://v8.1c.ru/8.1/data/enterprise\" xmlns:lf=\"http://v8.1c.ru/8.2/managed-application/logform\" xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" xmlns:web=\"http://v8.1c.ru/8.1/data/ui/colors/web\" xmlns:win=\"http://v8.1c.ru/8.1/data/ui/colors/windows\" xmlns:xen=\"http://v8.1c.ru/8.3/xcf/enums\" xmlns:xpr=\"http://v8.1c.ru/8.3/xcf/predef\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"{}\">\r\n\
\t<{kind} uuid=\"{}\">\r\n\
\t\t<Properties>\r\n\
\t\t\t<Name>{}</Name>\r\n",
        source_version.as_str(),
        escape_xml_text(&header.uuid),
        escape_xml_element_text(&header.name)
    );
    if header.synonyms.is_empty() {
        xml.push_str("\t\t\t<Synonym/>\r\n");
    } else {
        xml.push_str("\t\t\t<Synonym>\r\n");
        for (lang, content) in &header.synonyms {
            xml.push_str("\t\t\t\t<v8:item>\r\n");
            xml.push_str(&format!(
                "\t\t\t\t\t<v8:lang>{}</v8:lang>\r\n",
                escape_xml_element_text(lang)
            ));
            xml.push_str(&format!(
                "\t\t\t\t\t<v8:content>{}</v8:content>\r\n",
                escape_xml_element_text(content)
            ));
            xml.push_str("\t\t\t\t</v8:item>\r\n");
        }
        xml.push_str("\t\t\t</Synonym>\r\n");
    }
    if header.comment.is_empty() {
        xml.push_str("\t\t\t<Comment/>\r\n");
    } else {
        xml.push_str(&format!(
            "\t\t\t<Comment>{}</Comment>\r\n",
            escape_xml_element_text(&header.comment)
        ));
    }
    xml.push_str(&format!(
        "\t\t</Properties>\r\n\
\t</{kind}>\r\n\
</MetaDataObject>"
    ));
    xml
}

fn insert_configuration_internal_info_xml(
    xml: &mut String,
    contained_objects: &[ConfigurationContainedObject],
) -> Result<(), MetadataOrderError> {
    if contained_objects.is_empty() {
        return Ok(());
    }
    let Some(index) = xml.find("\t\t<Properties>\r\n") else {
        return Ok(());
    };
    let feature = "CONFIGURATION__CONTAINED_OBJECTS".to_owned();
    let ordered_features = order_metadata_features(
        "CONFIGURATION",
        MetadataOrderSection::InternalInfo,
        MetadataOrderVersionPredicate::Always,
        std::slice::from_ref(&feature),
    )?;
    let mut internal_info = "\t\t<InternalInfo>\r\n".to_string();
    for ordered_feature in ordered_features {
        if ordered_feature != feature {
            return Err(MetadataOrderError::UnknownFeature(ordered_feature));
        }
        for object in contained_objects {
            internal_info.push_str(&format!(
                "\t\t\t<xr:ContainedObject>\r\n\
\t\t\t\t<xr:ClassId>{}</xr:ClassId>\r\n\
\t\t\t\t<xr:ObjectId>{}</xr:ObjectId>\r\n\
\t\t\t</xr:ContainedObject>\r\n",
                escape_xml_element_text(&object.class_id),
                escape_xml_element_text(&object.object_id),
            ));
        }
    }
    internal_info.push_str("\t\t</InternalInfo>\r\n");
    xml.insert_str(index, &internal_info);
    Ok(())
}

fn insert_configuration_root_child_objects_xml(
    xml: &mut String,
    child_objects: &[ConfigurationRootChildObject],
) {
    let Some(index) = xml.find("\t</Configuration>") else {
        return;
    };
    if child_objects.is_empty() {
        xml.insert_str(index, "\t\t<ChildObjects/>\r\n");
        return;
    }
    let mut children = "\t\t<ChildObjects>\r\n".to_string();
    for child in child_objects {
        children.push_str(&format!(
            "\t\t\t<{}>{}</{}>\r\n",
            child.kind,
            escape_xml_element_text(&child.name),
            child.kind,
        ));
    }
    children.push_str("\t\t</ChildObjects>\r\n");
    xml.insert_str(index, &children);
}

fn push_optional_simple_property_xml(xml: &mut String, name: &str, value: Option<&str>) {
    let Some(value) = value else {
        return;
    };
    xml.push_str("\t\t\t");
    xml.push_str(&format_simple_property_xml(name, value));
    xml.push_str("\r\n");
}

fn push_localized_property(
    xml: &mut String,
    indent: &str,
    name: &str,
    values: &[(String, String)],
) {
    if values.is_empty() {
        xml.push_str(&format!("{indent}<{name}/>\r\n"));
        return;
    }
    xml.push_str(&format!("{indent}<{name}>\r\n"));
    for (lang, content) in values {
        xml.push_str(&format!("{indent}\t<v8:item>\r\n"));
        xml.push_str(&format!(
            "{indent}\t\t<v8:lang>{}</v8:lang>\r\n",
            escape_xml_element_text(lang)
        ));
        xml.push_str(&format!(
            "{indent}\t\t<v8:content>{}</v8:content>\r\n",
            escape_xml_element_text(content)
        ));
        xml.push_str(&format!("{indent}\t</v8:item>\r\n"));
    }
    xml.push_str(&format!("{indent}</{name}>\r\n"));
}

fn format_simple_property_xml(name: &str, value: &str) -> String {
    if value.is_empty() {
        format!("<{name}/>")
    } else {
        format!("<{name}>{}</{name}>", escape_xml_element_text(value))
    }
}

fn insert_metadata_properties_xml(xml: &mut String, insert: &str) {
    let marker = "\t\t</Properties>\r\n";
    if let Some(index) = xml.find(marker) {
        xml.insert_str(index, insert);
    }
}

fn format_metadata_types_xml_with_indent(
    value_types: &[ConstantValueType],
    indent: &str,
) -> String {
    let nested = format!("{indent}\t");
    let nested2 = format!("{nested}\t");
    let mut xml = format!("{indent}<Type>\r\n");
    for value_type in value_types {
        let value_type = scoped_value_type(value_type, indent.matches('\t').count() + 2);
        let tag_name = metadata_type_xml_tag(&value_type);
        let namespace_attr = metadata_type_xml_namespace_attr(&value_type);
        xml.push_str(&format!(
            "{nested}<v8:{tag_name}{namespace_attr}>{}</v8:{tag_name}>\r\n",
            metadata_type_xml_name(&value_type)
        ));
    }

    if let Some(number) = value_types.iter().find_map(|value_type| match value_type {
        ConstantValueType::Number {
            digits,
            fraction_digits,
            allowed_sign_flag,
        } => Some((*digits, *fraction_digits, *allowed_sign_flag)),
        _ => None,
    }) {
        xml.push_str(&format!("{nested}<v8:NumberQualifiers>\r\n"));
        xml.push_str(&format!("{nested2}<v8:Digits>{}</v8:Digits>\r\n", number.0));
        xml.push_str(&format!(
            "{nested2}<v8:FractionDigits>{}</v8:FractionDigits>\r\n",
            number.1
        ));
        xml.push_str(&format!(
            "{nested2}<v8:AllowedSign>{}</v8:AllowedSign>\r\n",
            number_allowed_sign_xml(number.2)
        ));
        xml.push_str(&format!("{nested}</v8:NumberQualifiers>\r\n"));
    }

    if let Some(string) = value_types.iter().find_map(|value_type| match value_type {
        ConstantValueType::String {
            length,
            allowed_length_flag,
        } => Some((
            length.unwrap_or(0),
            length.map(|_| *allowed_length_flag).unwrap_or(1),
        )),
        _ => None,
    }) {
        xml.push_str(&format!("{nested}<v8:StringQualifiers>\r\n"));
        xml.push_str(&format!("{nested2}<v8:Length>{}</v8:Length>\r\n", string.0));
        xml.push_str(&format!(
            "{nested2}<v8:AllowedLength>{}</v8:AllowedLength>\r\n",
            string_allowed_length_xml(string.1)
        ));
        xml.push_str(&format!("{nested}</v8:StringQualifiers>\r\n"));
    }

    if let Some(date_fractions) = value_types.iter().find_map(|value_type| {
        if let ConstantValueType::DateTime { date_fractions } = value_type {
            Some(*date_fractions)
        } else {
            None
        }
    }) {
        xml.push_str(&format!(
            "{nested}<v8:DateQualifiers>\r\n\
{nested2}<v8:DateFractions>{date_fractions}</v8:DateFractions>\r\n\
{nested}</v8:DateQualifiers>\r\n"
        ));
    }
    push_binary_data_qualifiers_xml(&mut xml, value_types, &nested);

    xml.push_str(&format!("{indent}</Type>\r\n"));
    xml
}

fn metadata_type_xml_tag(value_type: &ConstantValueType) -> &'static str {
    match value_type {
        ConstantValueType::Reference { reference } => constant_reference_type_tag(reference),
        ConstantValueType::ReferenceTypeSet { .. } => "TypeSet",
        ConstantValueType::TypeId { .. } => "TypeId",
        _ => "Type",
    }
}

fn constant_reference_type_tag(reference: &str) -> &'static str {
    // A defined type names a type set outright; so does a bare `cfg:<Kind>Ref`
    // without an object name. A reference that names an object
    // (`cfg:CatalogRef.Сотрудники`) is a concrete type, and a non-`cfg`
    // reference (XDTO, platform types) is always a concrete type. Measured over
    // the three reference configurations: every named reference is written as
    // `<v8:Type>`, and every `<v8:TypeSet>` is either a defined type or a bare
    // reference set.
    if reference.starts_with("cfg:DefinedType.") {
        return "TypeSet";
    }
    if let Some(rest) = reference.strip_prefix("cfg:")
        && !rest.contains('.')
        && rest.ends_with("Ref")
    {
        return "TypeSet";
    }
    "Type"
}

// The file-name segment the source tree writes for a name is
// `ibcmd-1c-text`'s; the root reaches it by this path.
pub(crate) use ibcmd_1c_text::sanitize_source_path_segment;

fn selected_file_names_from_args(
    file_names: &[String],
    file_name_lists: &[PathBuf],
) -> Result<BTreeSet<String>> {
    let mut combined = file_names.to_vec();
    for list_path in file_name_lists {
        let content = fs::read_to_string(list_path)
            .with_context(|| format!("failed to read {}", list_path.display()))?;
        combined.extend(
            content
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .map(str::to_string),
        );
    }
    Ok(expand_selected_file_names(&combined))
}

/// Every uuid that owns at least one storage row, read off the row ids.
///
/// A row id is either the record uuid or `<uuid>.<suffix>`, so the leading
/// segment names the record either way.
fn storage_record_uuids_from_file_names<'a>(
    file_names: impl IntoIterator<Item = &'a str>,
) -> BTreeSet<String> {
    file_names
        .into_iter()
        .map(|file_name| {
            file_name
                .split_once('.')
                .map_or(file_name, |(uuid, _)| uuid)
                .to_owned()
        })
        .collect()
}

/// The exact set of storage identities a selected-row export may read.
///
/// Callers that bound a change to one object use it to check that an export
/// stayed inside the selected closure: the dump reads the named identities plus
/// the documented module-body expansion of each one, and nothing else.
pub fn expanded_selected_file_names(file_names: &[String]) -> BTreeSet<String> {
    expand_selected_file_names(file_names)
}

fn expand_selected_file_names(file_names: &[String]) -> BTreeSet<String> {
    let mut selected = BTreeSet::new();
    for file_name in file_names {
        let file_name = file_name.trim();
        if file_name.is_empty() {
            continue;
        }
        selected.insert(file_name.to_string());
        if let Some(metadata_id) = metadata_id_from_module_file_name(file_name) {
            selected.insert(metadata_id.to_string());
            continue;
        }
        for suffix in MODULE_BODY_SUFFIXES {
            selected.insert(format!("{file_name}.{suffix}"));
        }
    }
    selected
}

fn metadata_id_from_module_file_name(file_name: &str) -> Option<&str> {
    let (metadata_id, suffix) = file_name.rsplit_once('.')?;
    if metadata_id.is_empty() || !MODULE_BODY_SUFFIXES.contains(&suffix) {
        return None;
    }
    Some(metadata_id)
}

const MODULE_BODY_SUFFIXES: &[&str] = &["0", "1", "2", "3", "5", "6", "7", "8", "14", "15", "16"];

// Both packed and streamed exports can reject references before the first
// write. Only replace an existing export once that validation has succeeded.
fn prepare_dump_output(
    output_dir: &Path,
    table: &str,
    require_empty: bool,
    write_binary_rows: bool,
    inflate: bool,
    extract_module_text: bool,
) -> Result<()> {
    if require_empty {
        // A streamed overwrite now targets an empty stage or a fresh
        // destination. Never clear files that appeared during preflight.
        prepare_output_dir(output_dir, false)?;
    }
    let table_dir = output_dir.join(table);
    if write_binary_rows {
        fs::create_dir_all(&table_dir)
            .with_context(|| format!("failed to create {}", table_dir.display()))?;
    }
    let inflated_dir = output_dir.join(format!("{table}_inflated"));
    if inflate {
        fs::create_dir_all(&inflated_dir)
            .with_context(|| format!("failed to create {}", inflated_dir.display()))?;
    }
    let module_text_dir = output_dir.join(format!("{table}_module_text"));
    // Only the legacy raw/debug fallback (see `dump_table_row_bytes`) ever
    // writes directly under this root; every canonical module path creates
    // its own parent directory lazily right before its own `fs::write`. A
    // strict source export (`write_binary_rows == false`) never takes that
    // fallback, so pre-creating an empty `{table}_module_text` directory
    // here would be a stray artifact with no platform counterpart.
    if extract_module_text && write_binary_rows {
        fs::create_dir_all(&module_text_dir)
            .with_context(|| format!("failed to create {}", module_text_dir.display()))?;
    }
    Ok(())
}

fn prepare_output_dir(path: &Path, overwrite: bool) -> Result<()> {
    if path.exists() {
        if !path.is_dir() {
            bail!(
                "output path exists and is not a directory: {}",
                path.display()
            );
        }
        if fs::read_dir(path)?.next().is_some() && !overwrite {
            bail!(
                "output directory is not empty: {}. Choose a separate empty directory",
                path.display()
            );
        }
        if overwrite {
            // Conversion may have taken time since preflight. Never clear
            // the only recovery copy left by an interrupted CF publication.
            ibcmd_xml::source_tree::check_overwrite(path)?;
            clear_directory(path)?;
        }
    } else {
        fs::create_dir_all(path).with_context(|| format!("failed to create {}", path.display()))?;
    }
    Ok(())
}

fn count_output_files(path: &Path) -> Result<usize> {
    WalkDir::new(path)
        .into_iter()
        .filter_entry(|entry| {
            !(entry.depth() == 1
                && entry.file_type().is_dir()
                && entry
                    .file_name()
                    .to_str()
                    .is_some_and(ibcmd_xml::source_tree::is_export_scratch))
        })
        .try_fold(0_usize, |count, entry| {
            let entry = entry.with_context(|| format!("failed to walk {}", path.display()))?;
            Ok(count + usize::from(entry.file_type().is_file()))
        })
}

fn clear_directory(path: &Path) -> Result<()> {
    for entry in fs::read_dir(path).with_context(|| format!("failed to read {}", path.display()))? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            fs::remove_dir_all(entry.path())?;
        } else {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
fn encode_hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}

fn decode_hex(hex: &str) -> Result<Vec<u8>> {
    let hex = hex.trim().strip_prefix("0x").unwrap_or(hex.trim());
    if !hex.len().is_multiple_of(2) {
        return Err(anyhow!("hex string has odd length"));
    }
    (0..hex.len())
        .step_by(2)
        .map(|index| {
            u8::from_str_radix(&hex[index..index + 2], 16)
                .with_context(|| format!("invalid hex byte at offset {index}"))
        })
        .collect()
}

impl ConfigRow {
    fn binary_bytes(&self) -> Result<Cow<'_, [u8]>> {
        #[cfg(not(test))]
        if let Some(bytes) = self.binary.as_deref() {
            return Ok(Cow::Borrowed(bytes));
        }
        decode_hex(&self.binary_hex).map(Cow::Owned)
    }

    fn binary_is_empty(&self) -> bool {
        #[cfg(not(test))]
        if let Some(bytes) = self.binary.as_deref() {
            return bytes.is_empty();
        }
        self.binary_hex.is_empty()
    }
}

#[cfg(test)]
fn extract_json_array(stdout: &str, context: &str) -> Result<String> {
    let start = stdout
        .find('[')
        .ok_or_else(|| anyhow!("{context}: sqlcmd output does not contain JSON array"))?;
    let end = stdout
        .rfind(']')
        .ok_or_else(|| anyhow!("{context}: sqlcmd output does not contain JSON array end"))?;
    if end < start {
        return Err(anyhow!("{context}: invalid JSON array boundaries"));
    }
    Ok(stdout[start..=end].to_string())
}

fn quote_ident(value: &str) -> String {
    format!("[{}]", value.replace(']', "]]"))
}

/// Resolves what the storage table publishes -- its active dynamic generation
/// and, when the run asks for the platform's main configuration, the rows a
/// completed import staged in `ConfigSave` -- makes every later query on that
/// table read it, and returns the row headers under their published names.
///
/// A table with no `DynamicallyUpdated` row and nothing staged -- every parity
/// corpus this project measures except a database an online update left
/// mid-flight -- installs nothing and gets its own headers back unchanged.
///
/// A marker this reader cannot read is an error rather than "no generation":
/// reading it as absent would publish the previous configuration silently,
/// which is the defect this exists to close.
fn install_storage_overlay(
    sql: &crate::sql::SqlExec,
    database: &str,
    table: &str,
    selected_file_names: &BTreeSet<String>,
    headers: Vec<ConfigRowHeader>,
    main_configuration: bool,
) -> Result<Vec<ConfigRowHeader>> {
    let (overlay, headers) = resolve_storage_overlay(
        sql,
        database,
        table,
        selected_file_names,
        headers,
        main_configuration,
    )?;
    if let Some(overlay) = overlay {
        dynamic_generation::install_storage_generation_overlay(database, table, overlay);
    }
    Ok(headers)
}

/// Generation-id already proved both raw inventories against its held locks.
/// Select the same effective view using those exact headers, rather than
/// silently replacing the physical census with a second unbound read.
fn install_storage_overlay_with_stage_headers(
    sql: &crate::sql::SqlExec,
    database: &str,
    table: &str,
    headers: Vec<ConfigRowHeader>,
    stage_headers: Vec<ConfigRowHeader>,
) -> Result<Vec<ConfigRowHeader>> {
    let (overlay, headers) = resolve_storage_overlay_with_stage_headers(
        sql,
        database,
        table,
        &BTreeSet::new(),
        headers,
        true,
        Some(stage_headers),
    )?;
    if let Some(overlay) = overlay {
        dynamic_generation::install_storage_generation_overlay(database, table, overlay);
    }
    Ok(headers)
}

/// The overlay [`install_storage_overlay`] installs, if there is one, and the
/// row headers under their published names. Reads the table, installs nothing.
fn resolve_storage_overlay(
    sql: &crate::sql::SqlExec,
    database: &str,
    table: &str,
    selected_file_names: &BTreeSet<String>,
    headers: Vec<ConfigRowHeader>,
    main_configuration: bool,
) -> Result<(
    Option<std::sync::Arc<dynamic_generation::StorageGenerationOverlay>>,
    Vec<ConfigRowHeader>,
)> {
    resolve_storage_overlay_with_stage_headers(
        sql,
        database,
        table,
        selected_file_names,
        headers,
        main_configuration,
        None,
    )
}

fn resolve_storage_overlay_with_stage_headers(
    sql: &crate::sql::SqlExec,
    database: &str,
    table: &str,
    selected_file_names: &BTreeSet<String>,
    headers: Vec<ConfigRowHeader>,
    main_configuration: bool,
    stage_headers: Option<Vec<ConfigRowHeader>>,
) -> Result<(
    Option<std::sync::Arc<dynamic_generation::StorageGenerationOverlay>>,
    Vec<ConfigRowHeader>,
)> {
    let history = if stage_headers.is_some() {
        // The generation-specific path has a complete, held physical
        // census; a known history row cannot disappear from its payload
        // query and be mistaken for a configuration without a history.
        generation_history_from_census(sql, database, table, &headers)?
    } else {
        generation_history(sql, database, table, selected_file_names, &headers)?
    };
    // Only a full run publishes the staged rows: a run that selected a few
    // rows by name reads them from the table, as it always did.
    let staged = if main_configuration && selected_file_names.is_empty() {
        staged_configuration(sql, database, table, stage_headers)?
    } else {
        None
    };
    if history.is_none() && staged.is_none() {
        return Ok((None, headers));
    }

    // The overlay is a property of the whole table, so a run that selected a
    // few rows by name still resolves it against every row there is.
    let inventory = if selected_file_names.is_empty() {
        None
    } else {
        Some(fetch_row_headers(sql, database, table, &BTreeSet::new())?)
    };
    let names: &[ConfigRowHeader] = inventory.as_deref().unwrap_or(&headers);
    let generations = match &history {
        Some(history) => dynamic_generation::storage_generation_overlay(
            history,
            names.iter().map(|row| row.file_name.as_str()),
        ),
        None => dynamic_generation::StorageGenerationOverlay::default(),
    };

    let mut overlay = generations.clone();
    let mut staged_headers = Vec::new();
    let mut inventoried = false;
    if let Some(staged) = staged {
        let saved = format!(
            "{}.dbo.{}",
            quote_ident(database),
            quote_ident(MssqlConfigurationTableRole::Saved.sql_name())
        );
        let candidate = generations.clone().staging(saved, staged.names.clone());
        let published = candidate
            .published_names(names.iter().map(|row| row.file_name.as_str()))
            .chain(staged.names.iter().map(String::as_str));
        // The staged `versions` is the inventory of the main configuration:
        // what it does not list is left out of the Config side, and a staged
        // row it does not list means the stage is not one this reads.
        match config_dump_info::unlisted_entries(&staged.versions, published) {
            Ok(unlisted) if unlisted.is_disjoint(&staged.names) => {
                overlay = candidate.dropping(unlisted);
                staged_headers = staged.headers;
                inventoried = true;
            }
            Ok(_) => eprintln!(
                "ConfigSave holds rows its `versions` does not list; the export publishes the Config table"
            ),
            Err(error) => eprintln!(
                "ConfigSave `versions` cannot be read ({error:#}); the export publishes the Config table"
            ),
        }
    }
    if !inventoried {
        if overlay.is_empty() {
            return Ok((None, headers));
        }
        overlay = drop_unlisted_names(sql, database, table, overlay, names)?;
    }
    let overlay = std::sync::Arc::new(overlay);

    let publish = |mut row: ConfigRowHeader| {
        if let Some(published) = overlay.published_name(&row.file_name) {
            row.file_name = published.to_owned();
            return Some(row);
        }
        if dynamic_generation::is_dynamic_generation_alias(&row.file_name)
            || overlay.hides(&row.file_name)
        {
            return None;
        }
        Some(row)
    };
    let mut published = match inventory {
        None => headers.into_iter().filter_map(publish).collect::<Vec<_>>(),
        // A run that selected names read the headers of the *stored* rows with
        // those names: for an object an online update changed, the plain rows
        // its alias hides and none of the alias rows that hold what the
        // infobase reads -- so nothing was left to export (#409 F-1). The
        // inventory lists every stored row; the selection is made on the
        // published names.
        Some(inventory) => inventory
            .into_iter()
            .filter_map(publish)
            .filter(|row| selected_file_names.contains(&row.file_name))
            .collect(),
    };
    published.extend(staged_headers);
    Ok((Some(overlay), published))
}

/// The generation history the table's `DynamicallyUpdated` row records, or
/// `None` when it has none.
fn generation_history(
    sql: &crate::sql::SqlExec,
    database: &str,
    table: &str,
    selected_file_names: &BTreeSet<String>,
    headers: &[ConfigRowHeader],
) -> Result<Option<Vec<String>>> {
    // A full run already knows every row there is, so a table without the
    // marker costs nothing at all.
    if selected_file_names.is_empty()
        && !headers
            .iter()
            .any(|row| row.file_name == DYNAMIC_UPDATE_MARKER_ROW)
    {
        return Ok(None);
    }
    let marker_name = BTreeSet::from([DYNAMIC_UPDATE_MARKER_ROW.to_owned()]);
    let marker = fetch_config_rows(sql, database, table, &marker_name)?;
    let Some(marker) = marker.into_iter().find(|row| row.part_no == 0) else {
        return Ok(None);
    };
    dynamic_generation::dynamic_generation_history(&marker.binary_bytes()?)
        .map(Some)
        .ok_or_else(|| anyhow!("{table}.{DYNAMIC_UPDATE_MARKER_ROW} is not a generation history"))
}

/// The generation-only read binds a known history payload to the already
/// verified raw header and refuses an omitted or inconsistent result.
fn generation_history_from_census(
    sql: &crate::sql::SqlExec,
    database: &str,
    table: &str,
    headers: &[ConfigRowHeader],
) -> Result<Option<Vec<String>>> {
    let Some(header) = headers
        .iter()
        .find(|row| row.file_name == DYNAMIC_UPDATE_MARKER_ROW)
    else {
        return Ok(None);
    };
    let names = BTreeSet::from([DYNAMIC_UPDATE_MARKER_ROW.to_owned()]);
    let rows = fetch_binary_rows(sql, database, table, &names, false)?;
    let [row] = rows.as_slice() else {
        bail!("known dynamic generation history payload was not confirmed");
    };
    if row.file_name != DYNAMIC_UPDATE_MARKER_ROW
        || row.part_no != 0
        || row.data_size != header.data_size
        || i64::try_from(row.binary.len())? != header.data_size
    {
        bail!("dynamic generation history payload differs from its held physical header");
    }
    dynamic_generation::dynamic_generation_history(&row.binary)
        .map(Some)
        .ok_or_else(|| anyhow!("{table}.{DYNAMIC_UPDATE_MARKER_ROW} is not a generation history"))
}

/// The generation history of `database`'s `Config` table, oldest first; empty
/// when no online generation is active. A marker this reader cannot read is an
/// error, as it is for the export.
///
/// Reads the rows as stored, whatever view an export of this process installed.
#[doc(hidden)]
pub fn active_generation_history(sql: &crate::sql::SqlExec, database: &str) -> Result<Vec<String>> {
    let _stored = dynamic_generation::StorageViewScope::begin(database);
    let marker = BTreeSet::from([DYNAMIC_UPDATE_MARKER_ROW.to_owned()]);
    Ok(generation_history(
        sql,
        database,
        MssqlConfigurationTableRole::Current.sql_name(),
        &marker,
        &[],
    )?
    .unwrap_or_default())
}

/// The row that lists a whole configuration, in `Config` and in a stage.
const STAGE_INVENTORY_ROW: &str = "versions";

/// The row an import or an apply keeps while it is not finished.
const STAGE_COMMIT_ROW: &str = "commit";

/// The suffix of a row an import or an apply has copied and not yet promoted.
const STAGE_NEW_SUFFIX: &str = ".new";

/// What a completed import left in `ConfigSave`: the main configuration.
struct StagedConfiguration {
    /// The row headers of the stage.
    headers: Vec<ConfigRowHeader>,
    /// The names it holds a row for.
    names: BTreeSet<String>,
    /// Its `versions` row, the inventory of the whole configuration.
    versions: Vec<u8>,
}

/// The main configuration staged in `ConfigSave`, when there is one.
///
/// The platform's export does not publish `Config` alone. An import stages the
/// configuration it read in `ConfigSave` -- a `versions` row that lists all of
/// it and the rows of the objects whose version changed -- and it stays there
/// until an apply moves it into `Config` and empties the table; until then the
/// export writes the staged configuration: the staged rows in place of their
/// namesakes, the staged `versions` for `ConfigDumpInfo.xml`.
///
/// A `ConfigSave` without a `versions` row, or with the `commit` marker or a
/// `.new` row of an import or an apply that did not finish, is not a stage this
/// reads: the export publishes `Config` and says so. An empty table, and a
/// database read from a folder of rows, have nothing staged.
fn staged_configuration(
    sql: &crate::sql::SqlExec,
    database: &str,
    table: &str,
    stage_headers: Option<Vec<ConfigRowHeader>>,
) -> Result<Option<StagedConfiguration>> {
    if table != MssqlConfigurationTableRole::Current.sql_name() || offline_rows::active().is_some()
    {
        return Ok(None);
    }
    let saved = MssqlConfigurationTableRole::Saved.sql_name();
    let headers = match stage_headers {
        Some(headers) => headers,
        None => fetch_row_headers(sql, database, saved, &BTreeSet::new())?,
    };
    if headers.is_empty() {
        return Ok(None);
    }
    let names = headers
        .iter()
        .map(|row| row.file_name.clone())
        .collect::<BTreeSet<_>>();
    let unfinished = names.contains(STAGE_COMMIT_ROW)
        || names.iter().any(|name| name.ends_with(STAGE_NEW_SUFFIX));
    if !names.contains(STAGE_INVENTORY_ROW) || unfinished {
        eprintln!(
            "{saved} holds no complete stage (no `versions` row, or the markers of an unfinished import or apply); the export publishes the {table} table"
        );
        return Ok(None);
    }
    let versions = fetch_binary_rows(
        sql,
        database,
        saved,
        &BTreeSet::from([STAGE_INVENTORY_ROW.to_owned()]),
        false,
    )?
    .into_iter()
    .find(|row| row.part_no == 0)
    .map(|row| row.binary)
    .ok_or_else(|| anyhow!("{saved} has a `versions` header but no part 0 of it"))?;
    Ok(Some(StagedConfiguration {
        headers,
        names,
        versions,
    }))
}

/// Leaves out the published names the active `versions` row does not list.
///
/// An online update that removes an object leaves its rows in the table: the
/// plain ones, or the aliases of the generation that wrote them. The `versions`
/// row of the newer generation no longer lists the object and the platform,
/// and so its own export, publishes nothing for it -- while this export would
/// publish the stale rows and then refuse the whole run, because the manifest
/// has names the inventory does not.
///
/// The row is read by its stored name before the overlay is installed, on the
/// clustered key of the table itself. A table without a readable `versions`
/// row keeps its overlay as it is; the export reports that row where it needs
/// it.
fn drop_unlisted_names(
    sql: &crate::sql::SqlExec,
    database: &str,
    table: &str,
    overlay: dynamic_generation::StorageGenerationOverlay,
    stored: &[ConfigRowHeader],
) -> Result<dynamic_generation::StorageGenerationOverlay> {
    let versions_row = BTreeSet::from([overlay.stored_name(STAGE_INVENTORY_ROW).to_owned()]);
    let rows = fetch_binary_rows(sql, database, table, &versions_row, false)?;
    let Some(versions) = rows.iter().find(|row| row.part_no == 0) else {
        return Ok(overlay);
    };
    let published = overlay.published_names(stored.iter().map(|row| row.file_name.as_str()));
    let Ok(unlisted) = config_dump_info::unlisted_entries(&versions.binary, published) else {
        return Ok(overlay);
    };
    Ok(overlay.dropping(unlisted))
}

/// The storage row an online update records its generation history in.
const DYNAMIC_UPDATE_MARKER_ROW: &str = "DynamicallyUpdated";

/// The expression every storage query reads from.
///
/// Without an active dynamic generation this is the table itself, exactly as
/// it always was. With one, it is a derived table that reads the configuration
/// that generation publishes -- see [`dynamic_generation`].
fn qualified_storage_table(database: &str, table: &str) -> String {
    qualified_storage_table_for(database, table, dynamic_generation::Selection::All)
}

/// [`qualified_storage_table`] for a query that keeps only `selection`: with an
/// active dynamic generation the scan under the derived table is limited to the
/// stored rows that can publish it, so a bounded read seeks instead of reading
/// the whole table (#409 F-15).
fn qualified_storage_table_for(
    database: &str,
    table: &str,
    selection: dynamic_generation::Selection<'_>,
) -> String {
    let qualified = format!("{}.dbo.{}", quote_ident(database), quote_ident(table));
    dynamic_generation::storage_table_expression_for(
        &qualified,
        dynamic_generation::storage_generation_overlay_for(database, table).as_deref(),
        selection,
    )
}

fn quote_string(value: &str) -> String {
    value.replace('\'', "''")
}

fn safe_storage_file_name(file_name: &str, part_no: i32) -> String {
    let mut safe = String::with_capacity(file_name.len() + 16);
    for ch in file_name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
            safe.push(ch);
        } else {
            safe.push('_');
        }
    }
    if safe.is_empty() {
        safe.push_str("row");
    }
    format!("{safe}__part{part_no}")
}

#[cfg(test)]
mod configuration_interface_pair_tests;
#[cfg(test)]
mod interface_root_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod external_data_source_tests;

#[cfg(test)]
#[test]
fn extension_activation_web_colors_share_the_native_dictionary() {
    for (code, name) in [(82, "Linen"), (88, "MediumGreen"), (138, "Tomato")] {
        assert_eq!(
            spellings::web(code).as_deref(),
            Some(format!("web:{name}").as_str())
        );
        assert_eq!(ibcmd_1c_vocab::web_color::by_name(name), Some(code));
    }
}
