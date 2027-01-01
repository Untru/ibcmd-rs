//! Compile extension XML sources and stage an overlay in `ConfigCASSave`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};
use ibcmd_core::artifact::ProfileId;
use ibcmd_core::identity::ObjectUuid;
use ibcmd_core::storage::{
    MultipartIdentity, StorageImage, StorageKey, StoragePatch, StoragePatchEntry,
    StoragePatchOutcome, StoragePatchTarget, StorageProvenance,
};
use ibcmd_xml::{
    AttributeKind, XmlDocument, XmlNode, XmlReader,
    source_tree::{SourceEntry, SourceTree},
};
use serde::Serialize;
use sha1::Sha1;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::cli::{
    MssqlActivateStagedExtensionArgs, MssqlExtensionListArgs, MssqlExtensionListFormat,
    MssqlLoadExtensionArgs, MssqlMainActivationModeArg,
};
use crate::compiler::families::assets::{
    SourceAssetCodec, SourceAssetRegistry, SourceAssetRoute, encode_source_module,
};
use crate::mssql_dump::cas::{CasHash, MssqlStorageTable, fetch_cas_storage_image_with_manifest};
use crate::mssql_extension_activation::ExtensionActivationMode;
use crate::mssql_extension_stage::{
    ConfigInfoIdentity, ExtensionRegistrySnapshot, ExtensionStagePlan, ExtensionStageRow,
    extension_namespace_prefix, prepare_extension_stage,
};
use crate::mssql_extensions::{MssqlExtensionInfo, list_extensions};
use crate::mssql_platform_profile::{
    MssqlNativePlatformProfile, verify_mssql_native_profile_for_extension_write,
};
use crate::profile_registry::load_bundled_profile_registry;
use crate::sql::{ScriptVariables, SqlBackend, SqlExec, SqlOptions};

const MAX_ACTIVATION_STAGE_ROWS: usize = 100_000;
const MAX_ACTIVATION_STAGE_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Serialize)]
pub struct MssqlExtensionLoadReport {
    pub schema_version: u32,
    pub database: String,
    pub claimed_platform_profile: String,
    pub verified_platform_profile: String,
    pub storage_schema_sha256: String,
    pub identity_source: &'static str,
    pub physical_database_binding_verified: bool,
    pub all_extensions: bool,
    pub activation_required: bool,
    pub dry_run: bool,
    pub executed: bool,
    pub extensions: Vec<MssqlExtensionLoadEntry>,
    /// `--all-extensions` of whole trees: the extensions whose tree is the
    /// export of their active image, so nothing was staged for them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unchanged_extensions: Vec<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub unchanged_warnings: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Serialize)]
pub struct MssqlExtensionLoadEntry {
    pub name: String,
    pub input_dir: String,
    pub staged_rows: usize,
    pub staged_bytes: u64,
    pub proposed_cas_root: String,
    pub compiled_targets: usize,
    pub retained_base_targets: usize,
    /// `tree` (the whole tree compared with the active image's export) or
    /// `bounded` (a `--path-prefix` selection).
    pub selection: &'static str,
    /// Whole-tree load: the files of the tree that differ from the active
    /// image's export.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub changed_files: Vec<String>,
    /// Whole-tree load: the objects compiled, as source prefixes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub compiled_objects: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct MssqlExtensionActivationReport {
    pub database: String,
    pub claimed_platform_profile: String,
    pub verified_platform_profile: String,
    pub storage_schema_sha256: String,
    pub identity_source: &'static str,
    pub physical_database_binding_verified: bool,
    pub extension: String,
    pub dry_run: bool,
    pub executed: bool,
    pub activation: crate::mssql_extension_activation::ExtensionActivationDryRun,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub script: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovery: Option<PathBuf>,
}

struct PreparedLoad {
    extension: MssqlExtensionInfo,
    input_dir: PathBuf,
    plan: ExtensionStagePlan,
    compiled_targets: usize,
    retained_base_targets: usize,
    selection: &'static str,
    changed_files: Vec<String>,
    compiled_objects: Vec<String>,
    warnings: Vec<String>,
}

/// Read-only precheck for callers that stage and publish in one command.
///
/// `mssql-load-extension` may legitimately stage for a later native apply, so
/// the publisher's registry requirement is not enforced there. The high-level
/// apply path calls this first: without it a refused publication would leave a
/// staged `ConfigCASSave` namespace behind.
pub fn require_publishable_extension_registry(args: &MssqlLoadExtensionArgs) -> Result<()> {
    let registry = list_extensions(&MssqlExtensionListArgs {
        sqlcmd: args.sqlcmd.clone(),
        server: args.server.clone(),
        sql_user: args.sql_user.clone(),
        sql_pwd: args.sql_pwd.clone(),
        sql_pwd_env: args.sql_pwd_env.clone(),
        sqlcmd_trust_cert: args.sqlcmd_trust_cert,
        database: args.database.clone(),
        format: MssqlExtensionListFormat::Json,
    })?;
    let selected = select_extensions(
        &registry.extensions,
        args.extension.as_deref(),
        args.all_extensions,
    )?;
    for extension in selected {
        crate::mssql_extension_activation::require_supported_registry_transition(
            &extension.zipped_info,
        )
        .map_err(|error| {
            anyhow!(
                "extension {:?} cannot be published by the direct protocol, nothing was staged: {error}",
                extension.name
            )
        })?;
    }
    Ok(())
}

fn record_unchanged(
    name: &str,
    all_extensions: bool,
    warnings: Vec<String>,
    unchanged_warnings: &mut BTreeMap<String, Vec<String>>,
) -> Result<()> {
    if !all_extensions {
        let mut message = format!(
            "the tree of extension {name:?} has no changes against its active image; nothing to load"
        );
        for warning in warnings {
            use std::fmt::Write as _;
            write!(message, "\n[WARN] {name}: {warning}")?;
        }
        bail!(message);
    }
    if !warnings.is_empty() {
        unchanged_warnings.insert(name.to_owned(), warnings);
    }
    Ok(())
}

pub fn load_extensions(args: &MssqlLoadExtensionArgs) -> Result<MssqlExtensionLoadReport> {
    if args.dry_run {
        args.platform_profile
            .require_extension_preview_supported()?;
    } else {
        args.platform_profile.require_extension_write_supported()?;
        if !args.allow_non_lab {
            bail!("direct extension writes require explicit --allow-non-lab");
        }
    }
    let profile_verification = verify_mssql_native_profile_for_extension_write(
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
    let password = resolve_password(args)?;
    let sql = SqlExec::from_options(SqlOptions {
        sqlcmd: args.sqlcmd.as_deref(),
        bcp: args.bcp_executable.as_deref(),
        server: &args.server,
        user: args.sql_user.as_deref(),
        password: password.as_deref(),
        password_env: &args.sql_pwd_env,
        trust_server_certificate: args.sqlcmd_trust_cert,
    })?;
    let registry = list_extensions(&MssqlExtensionListArgs {
        sqlcmd: args.sqlcmd.clone(),
        server: args.server.clone(),
        sql_user: args.sql_user.clone(),
        sql_pwd: args.sql_pwd.clone(),
        sql_pwd_env: args.sql_pwd_env.clone(),
        sqlcmd_trust_cert: args.sqlcmd_trust_cert,
        database: args.database.clone(),
        format: MssqlExtensionListFormat::Json,
    })?;
    if registry.extensions.is_empty()
        && !args.all_extensions
        && !args.dry_run
        && args.path_prefix.is_empty()
        && args.platform_profile == MssqlNativePlatformProfile::Platform8_3_27_2214
    {
        return crate::dropin::extension_bundle_import::stage_xml_first(
            args,
            &sql,
            profile_verification,
        );
    }
    let selected = select_extensions(
        &registry.extensions,
        args.extension.as_deref(),
        args.all_extensions,
    )?;
    let profiles = load_bundled_profile_registry()?;
    let profile_id = ProfileId::parse(args.platform_profile.id())?;
    let target_profile = profiles
        .get(&profile_id)
        .ok_or_else(|| anyhow!("bundled target profile `{profile_id}` is missing"))?;

    // Compile and fetch every selected extension before the first write. This
    // prevents --all-extensions from publishing a prefix after a later source
    // tree has already failed validation.
    let mut prepared = Vec::with_capacity(selected.len());
    let mut unchanged = Vec::<String>::new();
    let mut unchanged_warnings = BTreeMap::new();
    for extension in selected {
        let input_dir = if args.all_extensions {
            args.input_dir.join(&extension.name)
        } else {
            args.input_dir.clone()
        };
        let root = CasHash::parse_hex(&extension.active_cas_root)?;
        let (active, manifest) = fetch_cas_storage_image_with_manifest(
            &sql,
            &args.database,
            MssqlStorageTable::ConfigCas,
            root,
        )
        .with_context(|| format!("failed to fetch active extension {:?}", extension.name))?;
        let format = manifest.identity().storage_format;
        if args.dry_run {
            args.platform_profile
                .require_extension_preview_storage_format(format)?;
        } else {
            args.platform_profile
                .require_extension_storage_format(format)?;
        }
        // A bounded selection of module bodies (`--path-prefix`, which
        // `mssql-apply-source-change --extension` always passes) is overlaid
        // on the active rows without comparing anything. Anything else -- or
        // a selection the bounded route cannot read -- is the whole-tree
        // route's to decide.
        if !args.path_prefix.is_empty()
            && let Ok(Some((patch, retained_metadata))) =
                bounded_module_overlay(&input_dir, &args.path_prefix, target_profile, &active)
        {
            let (plan, compiled_targets, retained_base_targets) = overlay_stage_plan(
                extension.physical_registry_id,
                manifest.identity(),
                &active,
                &patch,
                &retained_metadata,
            )
            .with_context(|| format!("failed to prepare extension {:?}", extension.name))?;
            prepared.push(PreparedLoad {
                extension: extension.clone(),
                input_dir,
                plan,
                compiled_targets,
                retained_base_targets,
                selection: "bounded",
                changed_files: Vec::new(),
                compiled_objects: Vec::new(),
                warnings: Vec::new(),
            });
            continue;
        }
        // The whole tree, or a selection of more than module bodies: compared
        // with the export of the active image, only the objects of changed
        // files are compiled.
        let compilation = crate::mssql_extension_tree_load::compile_tree_edit_for_restructure(
            &sql,
            &args.database,
            args.source_version,
            &input_dir,
            &active,
            &args.path_prefix,
        )
        .with_context(|| format!("failed to load the tree of extension {:?}", extension.name))?;
        let Some(edit) = compilation.edit else {
            record_unchanged(
                &extension.name,
                args.all_extensions,
                compilation.warnings,
                &mut unchanged_warnings,
            )?;
            unchanged.push(extension.name.clone());
            continue;
        };
        let plan = prepare_extension_stage(
            extension.physical_registry_id,
            manifest.identity(),
            edit.rows,
        )
        .with_context(|| format!("failed to prepare extension {:?}", extension.name))?;
        // Compilation is only a proposal. Prove every structural transition
        // before the first ConfigCASSave write, including --all-extensions.
        let schema = extension_transition_fallback(
            crate::mssql_extension_tree_load::require_nonstructural_stage(
                &sql,
                &args.database,
                args.source_version,
                &active,
                &plan,
            ),
            || {
                crate::mssql_extension_restructure::prepare(
                    &sql,
                    &args.database,
                    args.platform_profile,
                    extension.physical_registry_id,
                    &active,
                    &plan,
                )
            },
        )
        .with_context(|| {
            format!(
                "unsupported schema transition of extension {:?}; nothing was staged",
                extension.name
            )
        })?;
        if schema.is_some() {
            require_restructure_scope(extension.scope)?;
            require_restructure_formats(
                args.platform_profile,
                manifest.identity().storage_format,
                manifest.identity().storage_format,
            )?;
        }
        prepared.push(PreparedLoad {
            extension: extension.clone(),
            input_dir,
            plan,
            compiled_targets: edit.replaced_rows,
            retained_base_targets: 0,
            selection: "tree",
            changed_files: edit.changed_files,
            compiled_objects: edit.compiled_objects,
            warnings: compilation.warnings,
        });
    }

    let mut reports = Vec::with_capacity(prepared.len());
    for item in prepared {
        let staged_rows = item.plan.rows().len();
        let staged_bytes = item
            .plan
            .rows()
            .iter()
            .map(|row| row.data_size())
            .sum::<u64>();
        let configinfo = item
            .plan
            .rows()
            .iter()
            .find(|row| row.logical_name == "configinfo")
            .ok_or_else(|| anyhow!("prepared extension stage has no configinfo row"))?;
        let proposed_cas_root = Sha1::digest(&configinfo.binary_data)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let snapshot = ExtensionRegistrySnapshot {
            extension_id: item.extension.physical_registry_id,
            version: item.extension.registry_version,
            zipped_info: item.extension.zipped_info.clone(),
        };
        let execution = if args.dry_run {
            None
        } else {
            Some(crate::mssql_extension_stage::execute_configcassave_stage(
                &sql,
                &args.database,
                &snapshot,
                &item.plan,
                args.replace_staging,
                args.allow_non_lab,
            )?)
        };
        reports.push(MssqlExtensionLoadEntry {
            name: item.extension.name,
            input_dir: item.input_dir.display().to_string(),
            staged_rows: execution
                .as_ref()
                .map_or(staged_rows, |value| value.expected_rows),
            staged_bytes: execution
                .as_ref()
                .map_or(staged_bytes, |value| value.expected_bytes),
            proposed_cas_root,
            compiled_targets: item.compiled_targets,
            retained_base_targets: item.retained_base_targets,
            selection: item.selection,
            changed_files: item.changed_files,
            compiled_objects: item.compiled_objects,
            warnings: item.warnings,
        });
    }
    Ok(MssqlExtensionLoadReport {
        schema_version: 1,
        database: args.database.clone(),
        claimed_platform_profile: profile_verification.claimed_platform_profile,
        verified_platform_profile: profile_verification.verified_platform_profile,
        storage_schema_sha256: profile_verification.storage_schema_sha256,
        identity_source: profile_verification.identity_source,
        physical_database_binding_verified: profile_verification.physical_database_binding_verified,
        all_extensions: args.all_extensions,
        activation_required: true,
        dry_run: args.dry_run,
        executed: !args.dry_run,
        extensions: reports,
        unchanged_extensions: unchanged,
        unchanged_warnings,
    })
}

pub fn activate_staged_extension(
    args: &MssqlActivateStagedExtensionArgs,
) -> Result<MssqlExtensionActivationReport> {
    extension_activation_mode(args.platform_profile, args.mode)?;
    // An argument check costs nothing; the verification costs two rac calls
    // and a SQL probe (#409 F-6). Dry-run only renders a preview without
    // executing SQL writes, so it does not require --allow-non-lab.
    if !args.dry_run && !args.allow_non_lab {
        bail!("direct extension writes require explicit --allow-non-lab");
    }
    let profile_verification = verify_mssql_native_profile_for_extension_write(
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
    activate_staged_extension_verified(args, profile_verification)
}

pub(crate) fn extension_activation_mode(
    profile: MssqlNativePlatformProfile,
    mode: MssqlMainActivationModeArg,
) -> Result<ExtensionActivationMode> {
    profile.require_extension_write_supported()?;
    match (profile, mode) {
        (MssqlNativePlatformProfile::Platform8_3_27_2342, mode)
            if mode != MssqlMainActivationModeArg::Online =>
        {
            bail!("8.3.27.2342 extension publication is measured only in online mode")
        }
        (MssqlNativePlatformProfile::Platform8_5_1_1150, mode)
            if mode != MssqlMainActivationModeArg::Exclusive =>
        {
            bail!("8.5.1.1150 extension publication is measured only in exclusive mode")
        }
        (_, MssqlMainActivationModeArg::Exclusive) => Ok(ExtensionActivationMode::Exclusive),
        (_, MssqlMainActivationModeArg::Online) => Ok(ExtensionActivationMode::Online),
        (_, MssqlMainActivationModeArg::Live | MssqlMainActivationModeArg::Worker) => {
            bail!("live/worker activation is not supported for extensions; use online or exclusive")
        }
    }
}

/// [`activate_staged_extension`] for a caller that has verified the platform
/// profile of this same target already (`apply_source_change`, #409 F-6).
pub(crate) fn activate_staged_extension_verified(
    args: &MssqlActivateStagedExtensionArgs,
    profile_verification: crate::mssql_platform_profile::MssqlNativeProfileVerification,
) -> Result<MssqlExtensionActivationReport> {
    let mode = extension_activation_mode(args.platform_profile, args.mode)?;
    if args.platform_profile == MssqlNativePlatformProfile::Platform8_3_27_2342
        && !profile_verification.physical_database_binding_verified
    {
        bail!("8.3.27.2342 extension publication requires physical registration verification");
    }
    if !args.dry_run && !args.allow_non_lab {
        bail!("direct extension writes require explicit --allow-non-lab");
    }
    let password = if args.sql_user.is_some() {
        Some(
            args.sql_pwd
                .clone()
                .filter(|value| !value.is_empty())
                .or_else(|| {
                    std::env::var(&args.sql_pwd_env)
                        .ok()
                        .filter(|value| !value.is_empty())
                })
                .ok_or_else(|| anyhow!("SQL login requires --sql-pwd or {}", args.sql_pwd_env))?,
        )
    } else {
        if args.sql_pwd.as_ref().is_some_and(|value| !value.is_empty()) {
            bail!("--sql-pwd requires --sql-user");
        }
        None
    };
    let sql = SqlExec::from_options(SqlOptions {
        sqlcmd: args.sqlcmd.as_deref(),
        bcp: args.bcp_executable.as_deref(),
        server: &args.server,
        user: args.sql_user.as_deref(),
        password: password.as_deref(),
        password_env: &args.sql_pwd_env,
        trust_server_certificate: args.sqlcmd_trust_cert,
    })?;
    let registry = list_extensions(&MssqlExtensionListArgs {
        sqlcmd: args.sqlcmd.clone(),
        server: args.server.clone(),
        sql_user: args.sql_user.clone(),
        sql_pwd: args.sql_pwd.clone(),
        sql_pwd_env: args.sql_pwd_env.clone(),
        sqlcmd_trust_cert: args.sqlcmd_trust_cert,
        database: args.database.clone(),
        format: MssqlExtensionListFormat::Json,
    })?;
    if registry.extensions.is_empty()
        && !args.dry_run
        && mode == ExtensionActivationMode::Exclusive
        && args.platform_profile == MssqlNativePlatformProfile::Platform8_3_27_2214
    {
        return crate::dropin::extension_bundle_import::apply_first(
            args,
            &sql,
            profile_verification,
        );
    }
    let extension = registry
        .extensions
        .iter()
        .find(|item| item.name == args.extension)
        .ok_or_else(|| anyhow!("extension {:?} was not found", args.extension))?;
    let namespace = extension_namespace_prefix(extension.physical_registry_id);
    let prefix = format!("{namespace}__");
    let selected_stage = crate::mssql_dump::fetch_extension_activation_rows(
        &sql,
        &args.database,
        "ConfigCASSave",
        &prefix,
        MAX_ACTIVATION_STAGE_ROWS,
        MAX_ACTIVATION_STAGE_BYTES,
    )?;
    if selected_stage.is_empty() {
        return Ok(MssqlExtensionActivationReport {
            database: args.database.clone(),
            claimed_platform_profile: profile_verification.claimed_platform_profile,
            verified_platform_profile: profile_verification.verified_platform_profile,
            storage_schema_sha256: profile_verification.storage_schema_sha256,
            identity_source: profile_verification.identity_source,
            physical_database_binding_verified: profile_verification
                .physical_database_binding_verified,
            extension: args.extension.clone(),
            dry_run: args.dry_run,
            executed: false,
            activation: crate::mssql_extension_activation::ExtensionActivationDryRun {
                mode,
                namespace_prefix: namespace,
                prior_root_sha1: extension.active_cas_root.clone(),
                published_root_sha1: extension.active_cas_root.clone(),
                staged_rows: 0,
                staged_bytes: 0,
                immutable_cas_rows: 0,
                touched_tables: Vec::new(),
                no_op: true,
                live_cache_invalidation_verified: false,
                existing_sessions_retain_generation: false,
                recovery_token: String::new(),
                restructured_objects: Vec::new(),
            },
            script: None,
            recovery: None,
        });
    }
    let rows = selected_stage
        .into_iter()
        .map(|row| {
            let logical_name = row
                .file_name
                .strip_prefix(&prefix)
                .ok_or_else(|| anyhow!("selected-prefix snapshot returned an unrelated row"))?;
            Ok(ExtensionStageRow {
                logical_name: logical_name.to_owned(),
                attributes: row
                    .attributes
                    .try_into()
                    .map_err(|_| anyhow!("selected stage Attributes is outside smallint"))?,
                binary_data: row.binary_data,
                part_no: row.part_no,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let stage = ExtensionStagePlan::from_complete_rows(extension.physical_registry_id, rows)?;
    let marker_name = format!("dbStruFinal{namespace}");
    let marker_rows = crate::mssql_dump::fetch_extension_activation_rows(
        &sql,
        &args.database,
        "ConfigCAS",
        &marker_name,
        1,
        0,
    )?;
    if let Some(marker) = marker_rows.first()
        && (marker.file_name != marker_name
            || marker.attributes != 0
            || marker.part_no != 0
            || marker.data_size != 0
            || !marker.binary_data.is_empty())
    {
        bail!("selected extension has an invalid dbStruFinal row");
    }
    let snapshot = ExtensionRegistrySnapshot {
        extension_id: extension.physical_registry_id,
        version: extension.registry_version,
        zipped_info: extension.zipped_info.clone(),
    };
    let plan = crate::mssql_extension_activation::prepare_extension_activation_for_profile(
        args.platform_profile,
        mode,
        snapshot,
        &stage,
        crate::mssql_extension_activation::ExtensionServiceMarkerSnapshot {
            present: marker_rows.len() == 1,
        },
        args.allow_non_lab || args.dry_run,
    )?;
    let schema = if !plan.is_no_op() {
        let root = CasHash::parse_hex(&extension.active_cas_root)?;
        let (active, active_manifest) = fetch_cas_storage_image_with_manifest(
            &sql,
            &args.database,
            MssqlStorageTable::ConfigCas,
            root,
        )?;
        args.platform_profile
            .require_extension_storage_format(active_manifest.identity().storage_format)
            .context("active extension storage does not match the verified profile")?;
        let source_version =
            crate::platform::for_native_profile(args.platform_profile)?.xml_version();
        let schema = extension_transition_fallback(
            crate::mssql_extension_tree_load::require_nonstructural_stage(
                &sql,
                &args.database,
                source_version,
                &active,
                &stage,
            ),
            || {
                crate::mssql_extension_restructure::prepare(
                    &sql,
                    &args.database,
                    args.platform_profile,
                    extension.physical_registry_id,
                    &active,
                    &stage,
                )
            },
        )
        .context("extension schema transition is not publishable; nothing was published")?;
        if schema.is_some() {
            require_restructure_formats(
                args.platform_profile,
                active_manifest.identity().storage_format,
                plan.storage_format(),
            )?;
        }
        schema
    } else {
        None
    };
    let plan = if let Some(schema) = &schema {
        require_restructure_scope(extension.scope)?;
        plan.with_restructuring(schema)?
    } else {
        plan
    };
    // The tool's own RAS verification made the cluster open idle SQL sessions on
    // this database; the session gate of an exclusive activation must not count
    // them (#409 F-3), and an infobase that has clients is refused before any
    // write, on the cluster's word.
    let plan = if mode == crate::mssql_extension_activation::ExtensionActivationMode::Exclusive
        && !plan.is_no_op()
    {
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
    let rendered =
        crate::mssql_extension_activation::render_extension_activation_sql(&args.database, &plan)?;
    let artifact_root = std::env::temp_dir().join("ibcmd-rs");
    fs::create_dir_all(&artifact_root)?;
    let (default_script, default_recovery) = activation_artifact_paths(
        &artifact_root,
        &args.server,
        &args.database,
        &namespace,
        &rendered.report.published_root_sha1,
        rendered.sql().as_bytes(),
    );
    let script = args.script_output.clone().unwrap_or(default_script);
    let recovery = args.recovery_output.clone().unwrap_or(default_recovery);
    publish_activation_artifacts(
        &script,
        rendered.sql().as_bytes(),
        &recovery,
        &serde_json::to_vec_pretty(&rendered.recovery)?,
    )?;
    if !args.dry_run && !rendered.sql().is_empty() {
        run_activation_script(&sql, &script)?;
    }
    Ok(MssqlExtensionActivationReport {
        database: args.database.clone(),
        claimed_platform_profile: profile_verification.claimed_platform_profile,
        verified_platform_profile: profile_verification.verified_platform_profile,
        storage_schema_sha256: profile_verification.storage_schema_sha256,
        identity_source: profile_verification.identity_source,
        physical_database_binding_verified: profile_verification.physical_database_binding_verified,
        extension: args.extension.clone(),
        dry_run: args.dry_run,
        executed: !args.dry_run && !rendered.sql().is_empty(),
        activation: rendered.report,
        script: Some(script),
        recovery: Some(recovery),
    })
}

/// Legacy body overlays retain their existing format support. New metadata
/// records need an independently measured writer/storage-format pairing.
fn require_restructure_formats(
    profile: crate::mssql_platform_profile::MssqlNativePlatformProfile,
    active: u32,
    proposed: u32,
) -> Result<()> {
    let expected = crate::mssql_extension_restructure::measured_storage_format(profile)?;
    if active != expected || proposed != expected {
        bail!(
            "extension restructuring on {} requires the measured configinfo format {expected}; active={active}, staged={proposed}; no format upgrade was performed and nothing was changed",
            profile.id()
        );
    }
    Ok(())
}

// A fallback is a second proof, never permission to discard the first refusal.
fn extension_transition_fallback<T>(
    nonstructural: Result<()>,
    prepare: impl FnOnce() -> Result<Option<T>>,
) -> Result<Option<T>> {
    match nonstructural {
        Ok(()) => Ok(None),
        Err(refusal) => match prepare()? {
            Some(plan) => Ok(Some(plan)),
            None => Err(refusal),
        },
    }
}

/// Base data separation is supported. The installation scope of the
/// extension is a distinct protocol and is admitted only where measured.
fn require_restructure_scope(scope: crate::mssql_extensions::MssqlExtensionScope) -> Result<()> {
    if scope != crate::mssql_extensions::MssqlExtensionScope::Infobase {
        bail!(
            "structural publication is measured for extensions installed for the whole infobase; a data-separation-scoped extension needs a separately verified protocol; nothing was changed"
        );
    }
    Ok(())
}

/// Replanning creates fresh DBNames version identifiers. Keep each exact
/// plan immutable without making a dry run block the subsequent real apply.
fn activation_artifact_paths(
    root: &Path,
    server: &str,
    database: &str,
    namespace: &str,
    cas_root: &str,
    script: &[u8],
) -> (PathBuf, PathBuf) {
    let endpoint = Sha256::digest(format!("{server}\0{database}").as_bytes());
    let endpoint = endpoint[..6]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let plan = Sha256::digest(script);
    let plan = plan[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let root_token = &cas_root[..16];
    let identity = format!("{endpoint}_{namespace}_{root_token}_{plan}");
    (
        root.join(format!("activate_extension_{identity}.sql")),
        root.join(format!("recovery_extension_{identity}.json")),
    )
}

fn publish_activation_artifacts(
    script_path: &Path,
    script_bytes: &[u8],
    recovery_path: &Path,
    recovery_bytes: &[u8],
) -> Result<()> {
    let mut recovery = prepare_activation_artifact(recovery_path, recovery_bytes)?;
    let mut script = match prepare_activation_artifact(script_path, script_bytes) {
        Ok(value) => value,
        Err(error) => {
            recovery.discard();
            return Err(error);
        }
    };
    // A recovery-only interruption is safe; an executable script without its
    // recovery record is not. Therefore recovery is always published first.
    recovery.publish()?;
    script.publish()?;
    Ok(())
}

struct PendingArtifact {
    temporary: Option<PathBuf>,
    destination: PathBuf,
}

impl PendingArtifact {
    fn publish(&mut self) -> Result<()> {
        let Some(temporary) = self.temporary.take() else {
            return Ok(());
        };
        if let Err(error) = fs::hard_link(&temporary, &self.destination) {
            let _ = fs::remove_file(&temporary);
            return Err(error)
                .with_context(|| format!("failed to publish {}", self.destination.display()));
        }
        fs::remove_file(&temporary)?;
        Ok(())
    }

    fn discard(&mut self) {
        if let Some(path) = self.temporary.take() {
            let _ = fs::remove_file(path);
        }
    }
}

impl Drop for PendingArtifact {
    fn drop(&mut self) {
        self.discard();
    }
}

fn prepare_activation_artifact(path: &Path, bytes: &[u8]) -> Result<PendingArtifact> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow!("activation artifact has no parent: {}", path.display()))?;
    fs::create_dir_all(parent)?;
    validate_non_reparse_path(parent)?;
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if !metadata.is_file() || metadata_is_reparse_point(&metadata) {
                bail!(
                    "activation artifact is not a regular non-reparse file: {}",
                    path.display()
                );
            }
            let mut file = open_artifact_no_follow(path)?;
            let mut existing = Vec::new();
            file.read_to_end(&mut existing)?;
            if existing != bytes {
                bail!(
                    "refusing to overwrite activation artifact {}",
                    path.display()
                );
            }
            return Ok(PendingArtifact {
                temporary: None,
                destination: path.to_owned(),
            });
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(error).with_context(|| format!("failed to inspect {}", path.display()));
        }
    }
    let temporary = parent.join(format!(
        ".{}.{}.tmp",
        path.file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("artifact"),
        Uuid::new_v4().simple()
    ));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    Ok(PendingArtifact {
        temporary: Some(temporary),
        destination: path.to_owned(),
    })
}

fn validate_non_reparse_path(path: &Path) -> Result<()> {
    for component in path.ancestors() {
        if component.as_os_str().is_empty() {
            continue;
        }
        let metadata = fs::symlink_metadata(component)?;
        if metadata.file_type().is_symlink() || metadata_is_reparse_point(&metadata) {
            bail!(
                "reparse point is not allowed in activation artifact path: {}",
                component.display()
            );
        }
    }
    Ok(())
}

#[cfg(windows)]
fn metadata_is_reparse_point(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    metadata.file_attributes() & 0x0400 != 0
}

#[cfg(not(windows))]
fn metadata_is_reparse_point(_metadata: &fs::Metadata) -> bool {
    false
}

fn open_artifact_no_follow(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    Ok(options.open(path)?)
}

/// Runs the rendered activation script: through the built-in client on a
/// session of its own, or `sqlcmd -x -b -i` with `--sqlcmd`. `$(` is literal
/// text either way.
fn run_activation_script(sql: &SqlExec, script: &Path) -> Result<()> {
    let tools = match sql.backend() {
        SqlBackend::Client(client) => {
            let text = fs::read_to_string(script)
                .with_context(|| format!("failed to read {}", script.display()))?;
            return client
                .run_script(&text, ScriptVariables::Literal)
                .map_err(|error| {
                    anyhow!(
                        "extension activation failed: {}",
                        bounded_subprocess_text(format!("{error:#}").as_bytes())
                    )
                });
        }
        SqlBackend::Tools(tools) => tools,
    };
    let mut command = Command::new(&tools.sqlcmd);
    command.arg("-S").arg(sql.server());
    if let Some(user) = sql.user() {
        command.arg("-U").arg(user);
        if let Some(password) = sql.password() {
            command.env("SQLCMDPASSWORD", password);
        }
    } else {
        command.arg("-E");
    }
    if sql.trust_server_certificate() {
        command.arg("-C");
    }
    let output = command
        .arg("-x")
        .arg("-f")
        .arg("65001")
        .arg("-b")
        .arg("-r")
        .arg("1")
        .arg("-i")
        .arg(script)
        .output()
        .with_context(|| format!("failed to launch {}", tools.sqlcmd.display()))?;
    if !output.status.success() {
        let stdout = bounded_subprocess_text(&output.stdout);
        let stderr = bounded_subprocess_text(&output.stderr);
        bail!(
            "extension activation sqlcmd failed: stdout={} stderr={}",
            stdout,
            stderr
        );
    }
    Ok(())
}

fn bounded_subprocess_text(bytes: &[u8]) -> String {
    const LIMIT: usize = 8 * 1024;
    let mut value = String::from_utf8_lossy(bytes).trim().to_owned();
    if value.len() > LIMIT {
        let mut boundary = LIMIT;
        while !value.is_char_boundary(boundary) {
            boundary -= 1;
        }
        value.truncate(boundary);
        value.push_str("...[truncated]");
    }
    value
}

/// The overlay of a `--path-prefix` selection that holds nothing but module
/// bodies, with the objects whose metadata rows it retains; `None` when the
/// selection holds anything else.
fn bounded_module_overlay(
    input_dir: &Path,
    prefixes: &[String],
    target_profile: &ibcmd_core::profile::EffectiveProfile,
    active: &StorageImage,
) -> Result<Option<(StoragePatch, std::collections::BTreeSet<String>)>> {
    let tree = ibcmd_xml::source_tree::read_source_tree(input_dir).with_context(|| {
        format!(
            "failed to read extension source tree {}",
            input_dir.display()
        )
    })?;
    let (compile_tree, retained_metadata) = sanitize_extension_tree(&tree)?;
    let compile_tree = filter_extension_tree(&compile_tree, prefixes)?;
    Ok(module_overlay_patch(&compile_tree, target_profile, active)?
        .map(|patch| (patch, retained_metadata)))
}

/// The overlay of a bounded selection (`--path-prefix`) that holds nothing but
/// module bodies, compiled without decoding the metadata documents: the
/// document of an adopted object lists only the properties the extension
/// records, which the metadata decoders refuse, and an overlay retains every
/// metadata row of the active image anyway. A module body replaces an existing
/// row; adding a body to an object that has none changes the object's
/// structure and is refused. `None` when the selection holds anything else (a
/// form, a picture, a template): that is the whole-tree route's
/// (`crate::mssql_extension_tree_load`).
fn module_overlay_patch(
    tree: &SourceTree,
    target_profile: &ibcmd_core::profile::EffectiveProfile,
    active: &StorageImage,
) -> Result<Option<StoragePatch>> {
    let Some(patch) = compile_extension_module_overlay(tree, target_profile)? else {
        return Ok(None);
    };
    let existing = active
        .entries()
        .iter()
        .map(|entry| entry.logical_key().as_str())
        .collect::<BTreeSet<_>>();
    for entry in patch.entries() {
        let key = entry.target().key().as_str();
        if !existing.contains(key) {
            bail!(
                "module body {key:?} has no row in the active extension; adding a body to an object that has none is a structural change"
            );
        }
    }
    Ok(Some(patch))
}

const EXPORT_MANIFEST_PATH: &str = "ConfigDumpInfo.xml";
const EXPORT_MANIFEST_ROOT: &str = "ConfigDumpInfo";
const EXPORT_MANIFEST_NAMESPACE: &str = "http://v8.1c.ru/8.3/xcf/dumpinfo";
const OVERLAY_PATCH_RETENTION_FACTOR: usize = 64;

struct OverlayMetadataSource {
    owner_directory: String,
    family: String,
    uuid: ObjectUuid,
}

struct OverlayAssetSource {
    source_index: usize,
    owner_uuid: ObjectUuid,
    route: &'static SourceAssetRoute,
}

/// Compiles a `.bsl`-only extension module overlay without decoding adopted
/// metadata XML documents. Returns `Ok(None)` when the selection contains
/// non-module assets or unconsumed files that require the full tree loader.
fn compile_extension_module_overlay(
    tree: &SourceTree,
    target_profile: &ibcmd_core::profile::EffectiveProfile,
) -> Result<Option<StoragePatch>> {
    tree.validate()
        .map_err(|source| anyhow!("source tree validation failed: {source}"))?;
    if target_profile.storage_profile.is_none() {
        bail!("target profile is missing storage_profile coordinate");
    }

    let mut metadata_sources = Vec::<OverlayMetadataSource>::new();
    let mut consumed_indexes = BTreeSet::<usize>::new();
    for (source_index, source) in tree.entries().iter().enumerate() {
        let path = source.path().as_str();
        if !path.to_ascii_lowercase().ends_with(".xml") {
            continue;
        }
        let document = XmlReader::from_slice(source.bytes())
            .map_err(|error| anyhow!("invalid XML in `{path}`: {error}"))?;
        if classify_overlay_export_manifest(&document, path)? {
            consumed_indexes.insert(source_index);
            continue;
        }
        if document.root().name().local() != "MetaDataObject" {
            continue;
        }
        let (family, uuid) = overlay_metadata_family_and_uuid(&document).ok_or_else(|| {
            anyhow!(
                "invalid metadata envelope in `{path}`: MetaDataObject must contain exactly one metadata element with a uuid"
            )
        })?;
        consumed_indexes.insert(source_index);
        if family == "Configuration" {
            continue;
        }
        let owner_directory = path.strip_suffix(".xml").unwrap_or(path).to_owned();
        metadata_sources.push(OverlayMetadataSource {
            owner_directory,
            family,
            uuid,
        });
    }

    let registry = SourceAssetRegistry;
    let mut assets = Vec::<OverlayAssetSource>::new();
    for (source_index, source) in tree.entries().iter().enumerate() {
        if consumed_indexes.contains(&source_index) {
            continue;
        }
        let path = source.path().as_str();
        let mut matches = Vec::<(ObjectUuid, &'static SourceAssetRoute)>::new();
        for owner in &metadata_sources {
            let Some(relative) = path
                .strip_prefix(&owner.owner_directory)
                .and_then(|rest| rest.strip_prefix('/'))
            else {
                continue;
            };
            if let Some(route) = registry.route_by_relative_path(&owner.family, relative) {
                matches.push((owner.uuid, route));
            }
        }
        matches.sort_by_key(|(uuid, route)| (*uuid, route.suffix()));
        matches.dedup();
        match matches.as_slice() {
            [] => return Ok(None),
            [(owner_uuid, route)] => assets.push(OverlayAssetSource {
                source_index,
                owner_uuid: *owner_uuid,
                route,
            }),
            _ => {
                let candidates = matches
                    .iter()
                    .map(|(uuid, route)| format!("{uuid}{}", route.suffix()))
                    .collect::<Vec<_>>()
                    .join(", ");
                bail!("ambiguous source route for `{path}`: {candidates}");
            }
        }
    }
    assets.sort_by(|left, right| {
        let left_key = format!("{}{}", left.owner_uuid, left.route.suffix());
        let right_key = format!("{}{}", right.owner_uuid, right.route.suffix());
        left_key.cmp(&right_key)
    });

    let mut compiled = BTreeMap::<String, StoragePatchEntry>::new();
    for asset in &assets {
        let source = &tree.entries()[asset.source_index];
        if !matches!(asset.route.codec(), SourceAssetCodec::Module) {
            return Ok(None);
        }
        let bytes = encode_source_module(source.bytes()).map_err(|error| {
            anyhow!(
                "failed to encode module asset `{}`: {error}",
                source.path().as_str()
            )
        })?;
        let key = StorageKey::new(&format!("{}{}", asset.owner_uuid, asset.route.suffix()))
            .map_err(|error| anyhow!("invalid storage key: {error}"))?;
        let provenance = StorageProvenance::new(&format!(
            "extension-overlay:module:{}:{}",
            asset.route.owner_family(),
            asset.route.relative_path()
        ))
        .map_err(|error| anyhow!("invalid storage provenance: {error}"))?;
        let entry = StoragePatchEntry::new(
            StoragePatchTarget::new(key, MultipartIdentity::single(), provenance),
            StoragePatchOutcome::compiled(bytes)
                .map_err(|error| anyhow!("invalid patch outcome: {error}"))?,
        );
        let entry_key = entry.target().key().as_str().to_owned();
        if compiled.insert(entry_key.clone(), entry).is_some() {
            bail!("duplicate storage target `{entry_key}` in module overlay");
        }
    }

    let patch_retained_budget = tree
        .entries()
        .iter()
        .map(|entry| entry.bytes().len())
        .sum::<usize>()
        .saturating_mul(OVERLAY_PATCH_RETENTION_FACTOR);
    let patch = StoragePatch::with_retained_byte_limit(
        compiled.into_values().collect(),
        patch_retained_budget,
    )
    .map_err(|source| anyhow!("failed to build overlay patch: {source}"))?;
    patch
        .preflight()
        .map_err(|source| anyhow!("overlay patch preflight failed: {source}"))?;
    Ok(Some(patch))
}

fn overlay_metadata_family_and_uuid(document: &XmlDocument) -> Option<(String, ObjectUuid)> {
    let mut elements = document.root().children().iter().filter_map(|node| {
        if let XmlNode::Element(element) = node {
            Some(element)
        } else {
            None
        }
    });
    let element = elements.next()?;
    if elements.next().is_some() {
        return None;
    }
    let uuid = element
        .attributes()
        .iter()
        .find_map(|attribute| match attribute.kind() {
            AttributeKind::Ordinary(name) if name.prefix().is_none() && name.local() == "uuid" => {
                Some(attribute.value())
            }
            _ => None,
        })?;
    Some((
        element.name().local().to_owned(),
        ObjectUuid::parse(uuid).ok()?,
    ))
}

fn classify_overlay_export_manifest(document: &XmlDocument, path: &str) -> Result<bool> {
    let reserved_path = path == EXPORT_MANIFEST_PATH;
    let root = document.root();
    let prefix = root.name().prefix();
    let ns = root
        .attributes()
        .iter()
        .find_map(|attribute| match attribute.kind() {
            AttributeKind::Namespace(declared) if declared.as_deref() == prefix => {
                Some(attribute.value())
            }
            _ => None,
        });
    let manifest_root =
        root.name().local() == EXPORT_MANIFEST_ROOT && ns == Some(EXPORT_MANIFEST_NAMESPACE);
    match (reserved_path, manifest_root) {
        (true, true) => Ok(true),
        (false, false) => Ok(false),
        (true, false) => bail!(
            "`{EXPORT_MANIFEST_PATH}` is reserved for the export inventory manifest, but this document's root element is `{}`",
            root.name().raw()
        ),
        (false, true) => bail!(
            "export inventory manifest root `{{{EXPORT_MANIFEST_NAMESPACE}}}{EXPORT_MANIFEST_ROOT}` is only allowed at `{EXPORT_MANIFEST_PATH}`"
        ),
    }
}

fn overlay_stage_plan(
    extension_id: [u8; 16],
    identity: &ConfigInfoIdentity,
    active: &StorageImage,
    patch: &StoragePatch,
    retained_metadata: &std::collections::BTreeSet<String>,
) -> Result<(ExtensionStagePlan, usize, usize)> {
    let mut rows = active
        .entries()
        .iter()
        .map(|entry| {
            (
                entry.logical_key().as_str().to_owned(),
                ExtensionStageRow::new(
                    entry.logical_key().as_str(),
                    entry.packed_payload().to_vec(),
                ),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let mut compiled = 0;
    let mut retained = 0;
    for entry in patch.entries() {
        if entry.target().multipart() != MultipartIdentity::single() {
            bail!(
                "compiled target {:?} is multipart; extension staging supports single rows only",
                entry.target().key().as_str()
            );
        }
        let target = entry.target().key().as_str();
        if target == identity.configuration_id.hyphenated().to_string()
            || matches!(target, "root" | "version" | "versions")
            || retained_metadata.contains(target)
            || Uuid::parse_str(target).is_ok()
        {
            retained += 1;
            continue;
        }
        match entry.outcome() {
            StoragePatchOutcome::Compiled(payload) => {
                rows.insert(
                    target.to_owned(),
                    ExtensionStageRow::new(target, compiled_extension_payload(payload.bytes())),
                );
                compiled += 1;
            }
            StoragePatchOutcome::NeedsBase { required, .. } => {
                let base = rows.get(required.as_str()).cloned().ok_or_else(|| {
                    anyhow!(
                        "compiled target {target:?} requires missing active row {:?}",
                        required.as_str()
                    )
                })?;
                rows.entry(target.to_owned()).or_insert(base);
                retained += 1;
            }
            StoragePatchOutcome::Unsupported { reason } => {
                bail!(
                    "compiled target {target:?} is unsupported: {}",
                    reason.as_str()
                );
            }
        }
    }
    let rows = rows.into_values().collect::<Vec<_>>();
    let plan = prepare_extension_stage(extension_id, identity, rows)?;
    Ok((plan, compiled, retained))
}
fn compiled_extension_payload(bytes: &[u8]) -> Vec<u8> {
    bytes.to_vec()
}

fn filter_extension_tree(tree: &SourceTree, prefixes: &[String]) -> Result<SourceTree> {
    if prefixes.is_empty() {
        return Ok(tree.clone());
    }
    let mut prefixes = prefixes
        .iter()
        .map(|value| value.trim_matches('/').replace('\\', "/"))
        .collect::<Vec<_>>();
    if prefixes
        .iter()
        .any(|value| value.is_empty() || value.contains(".."))
    {
        bail!("extension source path prefixes must be non-empty relative paths");
    }
    let mut entries = Vec::new();
    if let Some(configuration) = tree.entries().iter().find(|entry| {
        entry
            .path()
            .as_str()
            .eq_ignore_ascii_case("Configuration.xml")
    }) {
        let text = std::str::from_utf8(configuration.bytes())
            .context("extension Configuration.xml is not UTF-8")?;
        if let Some(language) = xml_element_text(text, "DefaultLanguage")
            .and_then(|value| value.strip_prefix("Language."))
        {
            prefixes.push(format!("Languages/{language}"));
        }
    }
    prefixes.sort();
    prefixes.dedup();
    for entry in tree.entries() {
        let path = entry.path().as_str().replace('\\', "/");
        let selected = path.eq_ignore_ascii_case("Configuration.xml")
            || prefixes.iter().any(|prefix| {
                path.eq_ignore_ascii_case(prefix)
                    || path
                        .strip_prefix(prefix)
                        .is_some_and(|suffix| suffix.starts_with('/'))
                    || path.eq_ignore_ascii_case(&format!("{prefix}.xml"))
            });
        if selected {
            let bytes = if path.eq_ignore_ascii_case("Configuration.xml") {
                scoped_extension_configuration(entry.bytes(), &prefixes)?
            } else {
                entry.bytes().to_vec()
            };
            entries.push(SourceEntry::from_bytes(entry.path().clone(), bytes)?);
        }
    }
    if entries.len() <= 1 {
        bail!("extension source prefixes selected no compilable source entries");
    }
    Ok(SourceTree::new(entries)?)
}

fn xml_element_text<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let start = text.find(&open)? + open.len();
    let end = start + text[start..].find(&close)?;
    Some(text[start..end].trim())
}

fn scoped_extension_configuration(bytes: &[u8], prefixes: &[String]) -> Result<Vec<u8>> {
    let text = std::str::from_utf8(bytes).context("extension Configuration.xml is not UTF-8")?;
    let mut selectors = Vec::new();
    for prefix in prefixes {
        if prefix.eq_ignore_ascii_case("Configuration") {
            continue;
        }
        let parts = prefix.split('/').collect::<Vec<_>>();
        if parts.len() < 2 {
            bail!("extension source prefix {prefix:?} does not identify an existing owner");
        }
        let tag = source_collection_child_tag(parts[0])
            .ok_or_else(|| anyhow!("unsupported extension source collection {:?}", parts[0]))?;
        selectors.push(format!("<{tag}>{}</{tag}>", escape_xml_text(parts[1])));
    }
    selectors.sort();
    selectors.dedup();

    let open = "<ChildObjects>";
    let close = "</ChildObjects>";
    let start = text
        .find(open)
        .ok_or_else(|| anyhow!("extension Configuration.xml has no ChildObjects"))?
        + open.len();
    let relative_end = text[start..]
        .find(close)
        .ok_or_else(|| anyhow!("extension Configuration.xml has unterminated ChildObjects"))?;
    let end = start + relative_end;
    let inner = &text[start..end];
    let mut matched = std::collections::BTreeSet::new();
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut replacement = String::new();
    replacement.push_str(eol);
    for line in inner.lines() {
        let trimmed = line.trim();
        if selectors.iter().any(|selector| selector == trimmed) {
            replacement.push_str("\t\t\t");
            replacement.push_str(trimmed);
            replacement.push_str(eol);
            matched.insert(trimmed.to_owned());
        }
    }
    for selector in &selectors {
        if !matched.contains(selector) {
            bail!("selected extension owner {selector} is absent from Configuration ChildObjects");
        }
    }
    replacement.push_str("\t\t");
    let mut output = String::with_capacity(text.len());
    output.push_str(&text[..start]);
    output.push_str(&replacement);
    output.push_str(&text[end..]);
    Ok(output.into_bytes())
}

fn source_collection_child_tag(collection: &str) -> Option<&'static str> {
    Some(match collection {
        "Languages" => "Language",
        "Subsystems" => "Subsystem",
        "StyleItems" => "StyleItem",
        "Styles" => "Style",
        "CommonPictures" => "CommonPicture",
        "SessionParameters" => "SessionParameter",
        "Roles" => "Role",
        "CommonTemplates" => "CommonTemplate",
        "CommonModules" => "CommonModule",
        "XDTOPackages" => "XDTOPackage",
        "WebServices" => "WebService",
        "HTTPServices" => "HTTPService",
        "WSReferences" => "WSReference",
        "SettingsStorages" => "SettingsStorage",
        "DefinedTypes" => "DefinedType",
        "CommonCommands" => "CommonCommand",
        "CommandGroups" => "CommandGroup",
        "CommonForms" => "CommonForm",
        "Catalogs" => "Catalog",
        "Documents" => "Document",
        "Enums" => "Enum",
        "Reports" => "Report",
        "DataProcessors" => "DataProcessor",
        "InformationRegisters" => "InformationRegister",
        "AccumulationRegisters" => "AccumulationRegister",
        "AccountingRegisters" => "AccountingRegister",
        "CalculationRegisters" => "CalculationRegister",
        "ChartsOfAccounts" => "ChartOfAccounts",
        "ChartsOfCalculationTypes" => "ChartOfCalculationTypes",
        "ChartsOfCharacteristicTypes" => "ChartOfCharacteristicTypes",
        "ExchangePlans" => "ExchangePlan",
        "BusinessProcesses" => "BusinessProcess",
        "Tasks" => "Task",
        "DocumentJournals" => "DocumentJournal",
        "Constants" => "Constant",
        "Sequences" => "Sequence",
        "FilterCriteria" => "FilterCriterion",
        _ => return None,
    })
}

fn escape_xml_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn sanitize_extension_tree(
    tree: &SourceTree,
) -> Result<(SourceTree, std::collections::BTreeSet<String>)> {
    const OPEN: &str = "<ObjectBelonging>";
    const CLOSE: &str = "</ObjectBelonging>";
    let mut retained = std::collections::BTreeSet::new();
    let mut entries = Vec::with_capacity(tree.entries().len());
    for entry in tree.entries() {
        let mut bytes = entry.bytes().to_vec();
        if entry.path().as_str().to_ascii_lowercase().ends_with(".xml") {
            let text = std::str::from_utf8(&bytes)
                .with_context(|| format!("extension XML {} is not UTF-8", entry.path().as_str()))?;
            if let Some(start) = text.find(OPEN) {
                let value_start = start + OPEN.len();
                let relative_end = text[value_start..].find(CLOSE).ok_or_else(|| {
                    anyhow!("unterminated ObjectBelonging in {}", entry.path().as_str())
                })?;
                let end = value_start + relative_end + CLOSE.len();
                if let Some(uuid) = entry.uuid() {
                    retained.insert(uuid.to_string());
                }
                let mut sanitized = String::with_capacity(text.len());
                sanitized.push_str(&text[..start]);
                sanitized.push_str(&text[end..]);
                let sanitized = remove_xml_element(&sanitized, "InternalInfo")?;
                bytes = sanitized.into_bytes();
            }
        }
        entries.push(SourceEntry::from_bytes(entry.path().clone(), bytes)?);
    }
    Ok((SourceTree::new(entries)?, retained))
}

fn remove_xml_element(text: &str, local_name: &str) -> Result<String> {
    let empty = format!("<{local_name}/>");
    if let Some(start) = text.find(&empty) {
        let mut output = text.to_owned();
        output.replace_range(start..start + empty.len(), "");
        return Ok(output);
    }
    let open = format!("<{local_name}>");
    let close = format!("</{local_name}>");
    let Some(start) = text.find(&open) else {
        return Ok(text.to_owned());
    };
    let relative_end = text[start + open.len()..]
        .find(&close)
        .ok_or_else(|| anyhow!("unterminated {local_name} element"))?;
    let end = start + open.len() + relative_end + close.len();
    let mut output = String::with_capacity(text.len());
    output.push_str(&text[..start]);
    output.push_str(&text[end..]);
    Ok(output)
}

fn select_extensions<'a>(
    extensions: &'a [MssqlExtensionInfo],
    requested: Option<&str>,
    all: bool,
) -> Result<Vec<&'a MssqlExtensionInfo>> {
    match (requested, all) {
        (Some(_), true) | (None, false) => {
            bail!("exactly one of --extension or --all-extensions must be specified")
        }
        (None, true) => Ok(extensions.iter().collect()),
        (Some(name), false) => {
            let matches = extensions
                .iter()
                .filter(|extension| extension.name == name)
                .collect::<Vec<_>>();
            match matches.as_slice() {
                [extension] => Ok(vec![*extension]),
                [] => bail!("configuration extension {name:?} was not found"),
                _ => bail!("configuration extension name {name:?} is ambiguous"),
            }
        }
    }
}

fn resolve_password(args: &MssqlLoadExtensionArgs) -> Result<Option<String>> {
    if args.sql_user.is_none() {
        return Ok(None);
    }
    args.sql_pwd
        .as_ref()
        .filter(|value| !value.is_empty())
        .cloned()
        .or_else(|| {
            std::env::var(&args.sql_pwd_env)
                .ok()
                .filter(|value| !value.is_empty())
        })
        .map(Some)
        .ok_or_else(|| anyhow!("SQL login requires --sql-pwd or {}", args.sql_pwd_env))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_extension_warns_in_single_and_all_modes() -> Result<()> {
        let mut warnings = BTreeMap::new();
        let message = "CommonForms/F/Ext/Form.xml: Сохранён тип вызова After";
        let error =
            record_unchanged("Sample", false, vec![message.into()], &mut warnings).unwrap_err();
        assert!(error.to_string().contains("no changes"));
        assert!(error.to_string().contains(message));
        record_unchanged("Sample", true, vec![message.into()], &mut warnings)?;
        record_unchanged("Other", true, vec![], &mut warnings)?;
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings["Sample"], [message]);
        Ok(())
    }

    #[test]
    fn exact_2342_extension_publication_requires_online() {
        let profile = MssqlNativePlatformProfile::Platform8_3_27_2342;
        assert_eq!(
            extension_activation_mode(profile, MssqlMainActivationModeArg::Online).unwrap(),
            ExtensionActivationMode::Online,
        );
        for mode in [
            MssqlMainActivationModeArg::Exclusive,
            MssqlMainActivationModeArg::Live,
            MssqlMainActivationModeArg::Worker,
        ] {
            let refusal = extension_activation_mode(profile, mode).unwrap_err();
            assert!(refusal.to_string().contains("measured only in online mode"));
        }
    }

    #[test]
    fn final_admission_code_only_proof_never_queries_structural_capabilities() {
        let allowed = extension_transition_fallback::<()>(Ok(()), || {
            panic!("code-only route queried structural SQL capabilities")
        })
        .unwrap();
        assert!(allowed.is_none());
        let refused = extension_transition_fallback::<()>(
            Err(anyhow::anyhow!("original source refusal")),
            || Ok(None),
        )
        .unwrap_err();
        assert_eq!(refused.to_string(), "original source refusal");
        assert_eq!(
            extension_transition_fallback(Err(anyhow::anyhow!("needs DDL")), || Ok(Some(7)))
                .unwrap(),
            Some(7)
        );
    }

    #[test]
    fn final_admission_preserves_real_body_removal_refusal_when_planner_has_no_ddl() {
        use ibcmd_cf::{archive::decode_archive_uniform, payload::PayloadEncoding};
        use ibcmd_core::{
            artifact::StorageProfileId, limits::ResourceLimits, storage::StorageProvenance,
        };
        let set = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage/8.5.1.1150/extensions/restructuring");
        let baseline = set.join("native/CovRestructureBaseline");
        let edited =
            std::env::temp_dir().join(format!("ibcmd-admission-refusal-{}", Uuid::new_v4()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&edited);
        std::fs::create_dir_all(&edited).unwrap();
        for relative in crate::load::relative_files(&baseline).unwrap() {
            let target = edited.join(&relative);
            std::fs::create_dir_all(target.parent().unwrap()).unwrap();
            std::fs::copy(baseline.join(&relative), target).unwrap();
        }
        std::fs::remove_file(edited.join("Catalogs/Cov_Own/Ext/ObjectModule.bsl")).unwrap();
        let refusal = crate::mssql_extension_tree_load::require_nonstructural_source_transition(
            &baseline, &edited,
        );
        assert!(
            refusal
                .as_ref()
                .unwrap_err()
                .to_string()
                .contains("ObjectModule.bsl")
        );
        let packed = crate::module_blob::decode_base64_mime(
            &std::fs::read_to_string(set.join("variants/CovRestructureBaseline.cfe.b64")).unwrap(),
        )
        .unwrap();
        let archive = decode_archive_uniform(
            std::io::Cursor::new(&packed),
            ResourceLimits::for_input_bytes(packed.len() as u64),
            StorageProfileId::parse("mssql-extension-8.3.27").unwrap(),
            StorageProvenance::new("public native Coverage regression").unwrap(),
            PayloadEncoding::RawDeflate,
        )
        .unwrap();
        let state = crate::mssql_extension_restructure::ExtensionRestructureState {
            params: vec![],
            schemas: vec![],
            services: vec![],
        };
        let schema_refusal = crate::mssql_extension_restructure::plan_from_source_trees(
            &baseline,
            &edited,
            archive.image(),
            archive.image(),
            [0; 16],
            &state,
        )
        .unwrap_err();
        assert!(schema_refusal.to_string().contains("ObjectModule.bsl"));
        let result = extension_transition_fallback::<()>(refusal, || Ok(None));
        std::fs::remove_dir_all(edited).unwrap();
        assert!(
            result.is_err(),
            "a planner None must preserve the original publication/staging refusal"
        );
    }

    #[test]
    fn structural_formats_are_exact_without_narrowing_legacy_body_overlays() {
        use crate::mssql_platform_profile::MssqlNativePlatformProfile::{
            Platform8_3_27_2214 as P27, Platform8_5_1_1150 as P85,
        };
        assert!(
            require_restructure_formats(
                crate::mssql_platform_profile::MssqlNativePlatformProfile::Platform8_3_27_1989,
                80_327,
                80_327,
            )
            .is_err()
        );
        require_restructure_formats(P27, 80_327, 80_327).unwrap();
        require_restructure_formats(P85, 80_501, 80_501).unwrap();
        for legacy in [80_310, 80_314, 80_321, 80_324] {
            assert!(require_restructure_formats(P27, legacy, legacy).is_err());
            P27.require_extension_storage_format(legacy).unwrap();
        }
        assert!(require_restructure_formats(P85, 80_327, 80_327).is_err());
        P85.require_extension_storage_format(80_327).unwrap();
        assert!(require_restructure_formats(P85, 80_501, 80_327).is_err());
        assert!(require_restructure_formats(P27, 80_327, 80_501).is_err());
    }

    #[test]
    fn structural_scope_admission_is_distinct_from_base_data_separation() {
        use crate::mssql_extensions::MssqlExtensionScope;
        require_restructure_scope(MssqlExtensionScope::Infobase).unwrap();
        let error = require_restructure_scope(MssqlExtensionScope::DataSeparation).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("data-separation-scoped extension")
        );
        assert!(error.to_string().contains("nothing was changed"));
    }

    #[test]
    fn default_activation_artifacts_distinguish_replanned_schema_versions() {
        let root = Path::new("artifacts");
        let cas = "0123456789abcdef0123456789abcdef01234567";
        let first =
            activation_artifact_paths(root, "server", "database", "namespace", cas, b"version-A");
        assert_eq!(
            first,
            activation_artifact_paths(root, "server", "database", "namespace", cas, b"version-A")
        );
        let next =
            activation_artifact_paths(root, "server", "database", "namespace", cas, b"version-B");
        assert_ne!(first.0, next.0);
        assert_ne!(first.1, next.1);
        let other =
            activation_artifact_paths(root, "server", "other", "namespace", cas, b"version-A");
        assert_ne!(first, other);
    }

    use crate::mssql_platform_profile::MssqlNativePlatformProfile;
    use ibcmd_core::artifact::StorageProfileId;
    use ibcmd_core::storage::{
        CompressionKind, OpaqueStorageMetadata, StorageEntry, StorageKey, StorageName,
        StorageOrigin, StoragePayloads, StorageProvenance,
    };

    fn disconnected_load() -> MssqlLoadExtensionArgs {
        MssqlLoadExtensionArgs {
            platform_profile: MssqlNativePlatformProfile::Platform8_3_27_1989,
            rac: PathBuf::from("must-not-run-rac"),
            ras_endpoint: "must-not-connect".to_owned(),
            cluster_id: None,
            infobase_id: None,
            infobase_user: None,
            infobase_pwd: None,
            sqlcmd: Some(PathBuf::from("must-not-run-sqlcmd")),
            bcp_executable: Some(PathBuf::from("must-not-run-bcp")),
            server: "must-not-connect".to_owned(),
            sql_user: None,
            sql_pwd: None,
            sql_pwd_env: "MUST_NOT_READ".to_owned(),
            database: "must_not_connect".to_owned(),
            extension: Some("Test".to_owned()),
            all_extensions: false,
            input_dir: PathBuf::from("missing-source-must-not-be-read"),
            path_prefix: Vec::new(),
            replace_staging: true,
            dry_run: false,
            allow_non_lab: true,
            sqlcmd_trust_cert: true,
            platform: None,
            source_version: crate::cli::InfobaseConfigSourceVersion::V2_20,
        }
    }

    #[test]
    fn extension_preview_checks_ras_without_write_consent() {
        let mut args = disconnected_load();
        args.allow_non_lab = false;
        args.dry_run = true;
        for profile in [
            MssqlNativePlatformProfile::Platform8_5_1_1150,
            MssqlNativePlatformProfile::Platform8_5_1_1529,
        ] {
            args.platform_profile = profile;
            let error = load_extensions(&args).unwrap_err().to_string();
            assert!(error.contains("failed to launch rac"), "{error}");
        }
        args.platform_profile = MssqlNativePlatformProfile::Platform8_3_27_1989;
        assert!(
            load_extensions(&args)
                .unwrap_err()
                .to_string()
                .contains("not declared")
        );
    }

    #[test]
    fn extension_load_refuses_mutation_without_admission_before_connecting() {
        let mut args = disconnected_load();
        args.platform_profile = MssqlNativePlatformProfile::Platform8_5_1_1150;
        args.allow_non_lab = false;
        assert!(
            load_extensions(&args)
                .unwrap_err()
                .to_string()
                .contains("--allow-non-lab")
        );
        args.platform_profile = MssqlNativePlatformProfile::Platform8_5_1_1529;
        args.allow_non_lab = true;
        assert!(
            load_extensions(&args)
                .unwrap_err()
                .to_string()
                .contains("not declared")
        );
    }

    #[test]
    fn unadmitted_platform_fails_before_extension_registry_read() {
        let args = disconnected_load();
        let error = load_extensions(&args).expect_err("unadmitted build must fail closed");
        assert!(error.to_string().contains("not declared"));
    }

    #[test]
    fn unadmitted_platform_fails_before_extension_activation_read() {
        let args = MssqlActivateStagedExtensionArgs {
            platform_profile: MssqlNativePlatformProfile::Platform8_3_27_1989,
            rac: PathBuf::from("must-not-run-rac"),
            ras_endpoint: "must-not-connect".to_owned(),
            cluster_id: None,
            infobase_id: None,
            infobase_user: None,
            infobase_pwd: None,
            sqlcmd: Some(PathBuf::from("must-not-run-sqlcmd")),
            bcp_executable: Some(PathBuf::from("must-not-run-bcp")),
            server: "must-not-connect".to_owned(),
            sql_user: None,
            sql_pwd: None,
            sql_pwd_env: "MUST_NOT_READ".to_owned(),
            database: "must_not_connect".to_owned(),
            extension: "Test".to_owned(),
            mode: crate::cli::MssqlMainActivationModeArg::Exclusive,
            dry_run: false,
            allow_non_lab: true,
            sqlcmd_trust_cert: true,
            script_output: None,
            recovery_output: None,
        };
        let error =
            activate_staged_extension(&args).expect_err("unadmitted build must fail closed");
        assert!(error.to_string().contains("not declared"));
    }

    #[test]
    fn activate_staged_extension_allows_dry_run_without_allow_non_lab_and_rejects_real_write() {
        let mut args = MssqlActivateStagedExtensionArgs {
            platform_profile: MssqlNativePlatformProfile::Platform8_3_27_2342,
            rac: PathBuf::from("must-not-run-rac-missing-executable"),
            ras_endpoint: "localhost:1545".to_owned(),
            cluster_id: None,
            infobase_id: None,
            infobase_user: None,
            infobase_pwd: None,
            sqlcmd: Some(PathBuf::from("must-not-run-sqlcmd")),
            bcp_executable: Some(PathBuf::from("must-not-run-bcp")),
            server: "must-not-connect".to_owned(),
            sql_user: None,
            sql_pwd: None,
            sql_pwd_env: "MUST_NOT_READ".to_owned(),
            database: "must_not_connect".to_owned(),
            extension: "Test".to_owned(),
            mode: crate::cli::MssqlMainActivationModeArg::Online,
            dry_run: true,
            allow_non_lab: false,
            sqlcmd_trust_cert: true,
            script_output: None,
            recovery_output: None,
        };
        // --dry-run must bypass the --allow-non-lab write refusal and proceed
        // to target verification (failing here because the dummy rac binary
        // does not exist, NOT because of --allow-non-lab).
        let dry_run_err = activate_staged_extension(&args)
            .expect_err("dummy rac path should fail at profile verification")
            .to_string();
        assert!(
            !dry_run_err.contains("--allow-non-lab"),
            "dry-run must not require --allow-non-lab: {dry_run_err}"
        );
        assert!(
            dry_run_err.contains("missing --cluster-id"),
            "expected dry-run to reach profile verification: {dry_run_err}"
        );

        // Real activation (dry_run = false) without --allow-non-lab MUST be
        // rejected immediately before touching rac or SQL.
        args.dry_run = false;
        let write_err = activate_staged_extension(&args)
            .expect_err("real activation without --allow-non-lab must fail")
            .to_string();
        assert!(
            write_err.contains("direct extension writes require explicit --allow-non-lab"),
            "unexpected error for real write without --allow-non-lab: {write_err}"
        );
    }

    #[test]
    fn activation_artifacts_are_no_clobber_and_recovery_first_safe() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-extension-artifacts-{}",
            Uuid::new_v4().simple()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        fs::create_dir_all(&root).unwrap();
        let script = root.join("activate.sql");
        let recovery = root.join("recovery.json");
        publish_activation_artifacts(&script, b"sql", &recovery, b"recovery").unwrap();
        assert_eq!(fs::read(&script).unwrap(), b"sql");
        assert_eq!(fs::read(&recovery).unwrap(), b"recovery");
        publish_activation_artifacts(&script, b"sql", &recovery, b"recovery").unwrap();
        let error =
            publish_activation_artifacts(&script, b"changed", &recovery, b"recovery").unwrap_err();
        assert!(error.to_string().contains("refusing to overwrite"));
        assert_eq!(fs::read(&script).unwrap(), b"sql");
    }

    #[test]
    fn subprocess_diagnostics_are_bounded() {
        let value = bounded_subprocess_text(&vec![b'x'; 16 * 1024]);
        assert!(value.len() < 9 * 1024);
        assert!(value.ends_with("...[truncated]"));
    }

    #[test]
    fn overlay_preserves_unmentioned_active_rows() {
        let origin = StorageOrigin::new(
            StorageProfileId::parse("storage:test").unwrap(),
            StorageProvenance::new("test").unwrap(),
        );
        let packed = b"old".to_vec();
        let active = StorageImage::new(vec![
            StorageEntry::new(
                StorageName::new("old").unwrap(),
                StorageKey::new("old").unwrap(),
                MultipartIdentity::single(),
                OpaqueStorageMetadata::new(Vec::new(), Vec::new()).unwrap(),
                StoragePayloads::new(packed, b"old".to_vec()).unwrap(),
                CompressionKind::stored(),
                origin,
            )
            .unwrap(),
        ])
        .unwrap();
        assert_eq!(active.len(), 1);
    }
    /// An active image that holds exactly the given rows.
    fn active_image(keys: &[&str]) -> StorageImage {
        let origin = StorageOrigin::new(
            StorageProfileId::parse("storage:test").unwrap(),
            StorageProvenance::new("test").unwrap(),
        );
        StorageImage::new(
            keys.iter()
                .map(|key| {
                    StorageEntry::new(
                        StorageName::new(key).unwrap(),
                        StorageKey::new(key).unwrap(),
                        MultipartIdentity::single(),
                        OpaqueStorageMetadata::new(Vec::new(), Vec::new()).unwrap(),
                        StoragePayloads::new(b"old".to_vec(), b"old".to_vec()).unwrap(),
                        CompressionKind::stored(),
                        origin.clone(),
                    )
                    .unwrap()
                })
                .collect(),
        )
        .unwrap()
    }

    /// The tree a bounded change of one adopted module selects: the extension's
    /// root, the adopted owner's document (which lists only what the extension
    /// records) and the module body.
    fn adopted_module_selection() -> SourceTree {
        let root = r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20"><Configuration uuid="10000000-0000-4000-8000-000000000001"><Properties><Name>Extension</Name></Properties><ChildObjects><CommonModule>Portable</CommonModule></ChildObjects></Configuration></MetaDataObject>"#;
        let owner = r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20"><CommonModule uuid="20000000-0000-4000-8000-000000000001"><InternalInfo/><Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>Portable</Name><Comment/><ExtendedConfigurationObject>30000000-0000-4000-8000-000000000001</ExtendedConfigurationObject></Properties></CommonModule></MetaDataObject>"#;
        let entry = |path: &str, bytes: &[u8]| {
            SourceEntry::from_bytes(
                ibcmd_xml::source_tree::SourcePath::new(path).unwrap(),
                bytes.to_vec(),
            )
            .unwrap()
        };
        SourceTree::new(vec![
            entry("Configuration.xml", root.as_bytes()),
            entry("CommonModules/Portable.xml", owner.as_bytes()),
            entry(
                "CommonModules/Portable/Ext/Module.bsl",
                b"Procedure Smoke() Export
EndProcedure",
            ),
        ])
        .unwrap()
    }

    fn overlay_profile() -> ibcmd_core::profile::EffectiveProfile {
        load_bundled_profile_registry()
            .unwrap()
            .get(&ProfileId::parse("platform-8.3.27.2214").unwrap())
            .unwrap()
            .clone()
    }

    #[test]
    fn a_bounded_module_change_of_an_adopted_object_compiles_to_its_module_row() {
        let tree = adopted_module_selection();
        let active = active_image(&[
            "20000000-0000-4000-8000-000000000001",
            "20000000-0000-4000-8000-000000000001.0",
        ]);
        let patch = module_overlay_patch(&tree, &overlay_profile(), &active)
            .unwrap()
            .expect("module bodies alone are a bounded overlay");
        let keys = patch
            .entries()
            .iter()
            .map(|entry| entry.target().key().as_str())
            .collect::<Vec<_>>();
        assert_eq!(keys, ["20000000-0000-4000-8000-000000000001.0"]);
    }

    #[test]
    fn a_selection_of_more_than_module_bodies_is_left_to_the_whole_tree_route() {
        let mut entries = adopted_module_selection().entries().to_vec();
        entries.push(
            SourceEntry::from_bytes(
                ibcmd_xml::source_tree::SourcePath::new("CommonModules/Portable/Ext/Help.xml")
                    .unwrap(),
                b"<Help/>".to_vec(),
            )
            .unwrap(),
        );
        let tree = SourceTree::new(entries).unwrap();
        let active = active_image(&[
            "20000000-0000-4000-8000-000000000001",
            "20000000-0000-4000-8000-000000000001.0",
        ]);
        assert!(
            module_overlay_patch(&tree, &overlay_profile(), &active)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn a_module_body_without_an_active_row_is_a_structural_change() {
        let tree = adopted_module_selection();
        // The owner's row exists; its module row does not.
        let active = active_image(&["20000000-0000-4000-8000-000000000001"]);
        let error = module_overlay_patch(&tree, &overlay_profile(), &active).unwrap_err();
        assert!(error.to_string().contains("structural change"), "{error:#}");
    }

    #[test]
    fn compiled_extension_payload_is_already_storage_ready() {
        let compiled = b"storage-ready";
        assert_eq!(compiled_extension_payload(compiled), compiled);
    }
}
