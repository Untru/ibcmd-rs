// Let shared integration-fixture helpers use the same crate path in unit tests.
#[cfg(test)]
extern crate self as ibcmd_rs;

pub mod adapters;
pub mod apply_check;
pub mod cancel;
pub mod cli;
pub mod commands;
pub mod compatibility;
pub mod compiler;
pub mod conversion;
pub mod dcs_template_audit;
pub mod dropin;
#[cfg(feature = "platform-oracle")]
pub mod dump_sources;
pub mod error_report;
pub mod extension;
pub mod external;
mod file_extension_export;
mod file_identity;
pub mod file_import;
mod file_infobase;
pub mod form_matrix;
pub mod form_provenance;
#[expect(
    unused_imports,
    reason = "the root keeps the path; its one reader, the exporter, names the crate"
)]
pub(crate) use ibcmd_form_schema as form_schema;
pub mod infobase;
pub mod infobase_create;
#[cfg(feature = "platform-oracle")]
pub mod infobase_oracle;
// The historical XML selector and its version axes, moved to
// `ibcmd-platform-spec`; callers keep `crate::legacy_version::…`.
pub use ibcmd_platform_spec::legacy_version;
pub mod load;
pub mod metadata_model;
// `brace_list!`, which `metadata_model::brace` exported at the crate root.
pub use ibcmd_metadata_model::brace_list;
// The owner schema facts, moved to the dump readers' crate; callers keep
// `crate::metadata_owner_graph::…`.
#[expect(
    unused_imports,
    reason = "the root keeps the path; its one reader, the exporter, names the crate"
)]
pub(crate) use ibcmd_dump_readers::metadata_owner_graph;
pub mod module_blob;
pub mod mssql;
pub mod mssql_apply;
pub(crate) use ibcmd_mssql_live::mssql_artifact;
pub mod mssql_config_apply;
mod mssql_config_apply_command;
pub mod mssql_dump;
pub mod mssql_effective_row;
pub mod mssql_extension_activation;
pub mod mssql_extension_export;
pub mod mssql_extension_load;
pub mod mssql_extension_restructure;
pub mod mssql_extension_stage;
pub mod mssql_extension_tree_load;
pub mod mssql_extensions;
pub(crate) use ibcmd_mssql_live::mssql_live_artifact;
pub mod mssql_config_recover;
pub mod mssql_live_gate;
pub mod mssql_main_activation;
mod mssql_managed_worker;
pub mod mssql_platform_profile;
pub(crate) use ibcmd_mssql_live::mssql_recovery_artifact;
pub mod mssql_source_change;
pub mod mssql_worker_switch;
pub mod mxl_line_provenance;
pub mod native_export_status;
pub mod parallel;
pub mod plan;
pub mod platform;
pub mod postgres_config_recover;
mod postgres_infobase;
#[cfg(feature = "platform-oracle")]
pub mod probe;
#[cfg(feature = "platform-oracle")]
pub mod profile;
pub mod profile_registry;
pub mod repro_upload;
pub mod restructure;
// The journal schema of the database calls, moved to `ibcmd-sql`; callers
// keep `crate::runtime_evidence_schema::…`.
// `dump_sources` (`platform-oracle`) reads it too.
#[cfg_attr(
    not(feature = "platform-oracle"),
    expect(
        unused_imports,
        reason = "the root keeps the path; its one reader, the exporter, names the crate"
    )
)]
pub(crate) use ibcmd_sql::runtime_evidence_schema;
pub mod server;
pub mod settings;
pub mod source;
pub mod source_audit;
pub(crate) mod source_listing;
pub mod source_oracle;
pub use ibcmd_sql::sql;
pub mod storage_map;
pub mod stored_objects;
pub mod templates;
pub mod trace;
mod translation_preview;
pub mod update;
// The anyhow wrapper over `ibcmd-v8`'s format-15 reader and writer, moved to
// the module blob codec's crate; callers keep `crate::v8_container::…`.
pub(crate) use ibcmd_module_blob::v8_container;

pub mod mssql_live_continue;

pub mod mcp;

#[cfg(test)]
mod test_process;
#[cfg(test)]
mod test_scratch;
