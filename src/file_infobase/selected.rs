//! Native selected-file import: a sparse delta over a held ordinary Config.
//! Partial file imports compare both exports in memory before writing ConfigSave.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, anyhow, ensure};
use ibcmd_config_apply::portable::ExistingStructuralBuild;
use ibcmd_config_apply::snapshot::StoredRow;
use ibcmd_config_apply::snapshot::file::FileSnapshot;
use ibcmd_filedb::Mutation;
use ibcmd_restructure::service_cache::{COMMON_TEMPLATE_KIND, ScalarTemplateKind};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapProfile, ExistingEdsTableSource, prepare_existing_eds_table_source,
    retained_scalar_template_kind, validate_retained_scalar_template_body,
};

use crate::cli::InfobaseConfigImportArgs;
use crate::compiler::families::assets::SourceAssetRegistry;
use crate::infobase::{ConnectionConfig, InfobaseConfigImportReport, absolute_path};
use crate::legacy_version::InfobaseConfigSourceVersion;
use crate::mssql::files_stage::{
    FilesRefused, FilesSelection, file_eds_table_root, select_native, select_native_file,
};
use crate::mssql_source_change::HeldSourceRoot;
use crate::stored_objects::{ConfigSource, StoredConfiguration, object_of_path};

use super::Stage;

mod partial;
#[cfg(test)]
mod partial_tests;
mod snapshot;

struct SelectedSource {
    held: Arc<HeldSourceRoot>,
    selection: FilesSelection,
    version: InfobaseConfigSourceVersion,
    partial: bool,
}

impl SelectedSource {
    fn open(config: &ConnectionConfig, args: &InfobaseConfigImportArgs) -> Result<Self> {
        let partial = args.native_files.context("missing native selection mode")?;
        ensure!(
            args.path_prefix.is_empty(),
            "selected import must not mix file and prefix selection"
        );
        let root = absolute_path(&args.source_dir)?;
        let held = HeldSourceRoot::open_compiler_operation(&root)?;
        let select = if config.file_infobase.is_some() {
            select_native_file
        } else {
            select_native
        };
        let selection = select(held.canonical_root(), &args.files, partial)?;
        // The public CLI has already returned success for an all-missing partial
        // selection. A later change to that selection must not turn it into a write.
        ensure!(
            !selection.files().is_empty(),
            "selected files changed before planning; repeat the import"
        );
        // Sparse staging uses one platform for stored owners and source assets.
        let required = if config.xml_version_given {
            let source = config.legacy_source_version()?;
            Some((source, config.import_writer_version(source)?))
        } else {
            None
        };
        let mut version = None;
        for owner in selection.owners() {
            let dialect =
                partial::owner_dialect(&held, owner, partial && config.file_infobase.is_some())?;
            let found = <InfobaseConfigSourceVersion as clap::ValueEnum>::from_str(&dialect, true)
                .map_err(|_| anyhow!("{owner}: unsupported XML dialect {dialect}"))?;
            if let Some((source, target)) = required {
                ensure!(
                    found == target,
                    "{owner} is XML {dialect}, but selected import requires target XML {} (check --platform)",
                    target.as_str()
                );
                ensure!(
                    found == source,
                    "{owner} is XML {dialect}, but the selected source dialect is XML {}",
                    source.as_str()
                );
            }
            ensure!(
                version.is_none_or(|previous| previous == found),
                "selected owner XML dialects differ"
            );
            version = Some(found);
        }
        let version = version.context("no selected metadata owner")?;
        held.require_unchanged()?;
        Ok(Self {
            held: Arc::new(held),
            selection,
            version,
            partial,
        })
    }
}

fn refuse(message: impl Into<String>) -> anyhow::Error {
    FilesRefused {
        message: message.into(),
        unsupported: true,
    }
    .into()
}

/// Only the independently represented common-template scalar body cohort
/// selects the direct SQL Server route. Match spelling aliases for dispatch
/// too, so the strict stored owner/source binding below can refuse them.
fn mssql_scalar_body(path: &str) -> bool {
    use crate::compiler::bodies::template::TemplateKind;
    let mut parts = path.split('/');
    let (Some(folder), Some(owner), Some(ext), Some(body), None) = (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
    ) else {
        return false;
    };
    folder.eq_ignore_ascii_case("CommonTemplates")
        && !owner.is_empty()
        && ext.eq_ignore_ascii_case("Ext")
        && [TemplateKind::TextDocument, TemplateKind::BinaryData]
            .iter()
            .any(|kind| body.eq_ignore_ascii_case(kind.source_file()))
}

fn mssql_scalar_selection(selection: &FilesSelection) -> bool {
    !selection.files().is_empty() && selection.files().iter().all(|p| mssql_scalar_body(p))
}

/// Require each logical Config row's complete, consistently sized physical
/// parts, including entries unrelated to the selected module. The generation
/// map must never be patched over a truncated or ambiguous preimage.
fn assemble_complete_parts(rows: &[StoredRow]) -> Result<BTreeMap<String, Arc<Vec<u8>>>> {
    let mut groups = BTreeMap::<String, BTreeMap<u32, &StoredRow>>::new();
    for row in rows {
        crate::cancel::check()?;
        ensure!(
            !row.name.is_empty() && !row.name.contains('\0'),
            "invalid Config row name"
        );
        ensure!(
            groups
                .entry(row.name.to_lowercase())
                .or_default()
                .insert(row.part, row)
                .is_none(),
            "duplicate Config row part"
        );
    }
    let mut output = BTreeMap::new();
    for (name, parts) in groups {
        let first = *parts
            .get(&0)
            .with_context(|| format!("Config {name}: missing first part"))?;
        let mut size = 0u64;
        for (expected, (&part, row)) in parts.iter().enumerate() {
            ensure!(
                u32::try_from(expected)? == part
                    && row.data_size == first.data_size
                    && row.name == first.name,
                "Config {name}: inconsistent physical parts"
            );
            size = size
                .checked_add(u64::try_from(row.bytes.len())?)
                .context("Config size overflow")?;
        }
        ensure!(
            size == first.data_size,
            "Config {name}: incomplete data ({size} / {})",
            first.data_size
        );
        let mut payload = Vec::new();
        payload.try_reserve_exact(usize::try_from(size)?)?;
        for row in parts.into_values() {
            crate::cancel::check()?;
            payload.extend_from_slice(&row.bytes);
        }
        output.insert(first.name.clone(), Arc::new(payload));
    }
    Ok(output)
}

fn stage_template_body(
    owner_delta: &mut BTreeMap<String, Vec<u8>>,
    owner: &str,
    key: String,
    blob: Vec<u8>,
    active_file_text: Option<&[u8]>,
) -> Result<()> {
    // File apply compares the stored bytes. A body-only selection carries
    // its unmodified owner solely to publish a changed body.
    if active_file_text == Some(blob.as_slice()) {
        owner_delta.remove(owner);
        return Ok(());
    }
    ensure!(
        owner_delta.insert(key, blob).is_none(),
        "duplicate selected scalar template body role"
    );
    Ok(())
}

fn add_selected_service_rows(
    delta: &mut BTreeMap<String, Vec<u8>>,
    published: &BTreeMap<String, Arc<Vec<u8>>>,
    names: &BTreeSet<String>,
    active_generation: &str,
    file_partial: bool,
) -> Result<()> {
    if delta.is_empty() {
        // Never rotate the generation on a no-op. The caller still verifies
        // the entire selection against the active configuration.
        ensure!(
            !uuid::Uuid::parse_str(active_generation)?.is_nil(),
            "selected import needs a valid ordinary active generation UUID"
        );
        return Ok(());
    }
    let mut changed = delta.keys().cloned().collect::<Vec<_>>();
    let patched = if file_partial {
        // A native file import stamps all three services even if the applied
        // generation omitted them. Never synthesize a missing object stamp.
        let services = ["root", "version", "versions"];
        changed.extend(services.map(str::to_owned));
        let patched = crate::module_blob::patch_versions_blob_bytes_allowing_additions(
            &published["versions"],
            &changed,
            false,
        )?;
        ensure!(
            patched.replacements.iter().all(|replacement| {
                !replacement.old_uuid.is_empty() || services.contains(&replacement.name.as_str())
            }),
            "selected import cannot add an unversioned metadata row"
        );
        patched
    } else {
        crate::module_blob::patch_versions_blob_bytes(&published["versions"], &changed, true)?
    };
    let header = patched
        .replacements
        .first()
        .context("patched versions has no generation header")?;
    ensure!(
        header.name == "<generation>" && !uuid::Uuid::parse_str(&header.old_uuid)?.is_nil(),
        "selected import needs a valid ordinary active generation UUID"
    );
    let versions = patched.blob;
    ibcmd_restructure::configuration_service::parse_native_database_versions_plain(
        &ibcmd_restructure::configuration_service::inflate_complete_row(&versions)?,
    )?;
    crate::mssql_dump::validate_effective_inventory(&versions, names)?;
    delta.insert("versions".into(), versions);
    delta.insert("root".into(), published["root"].as_ref().clone());
    delta.insert("version".into(), published["version"].as_ref().clone());
    Ok(())
}

fn plan_stage(
    config: &ConnectionConfig,
    args: &InfobaseConfigImportArgs,
    source: &SelectedSource,
    active: &[StoredRow],
) -> Result<Stage> {
    // A File target can also be bound in database settings or the environment.
    // These declarations survive independently of the selected XML dialect.
    let bound = config.file_platform.filter(|_| source.partial);
    let platform = match args.platform.or(bound) {
        Some(platform) => platform,
        None => match config.legacy_adapter.version_axes().platform_build() {
            Some(build) => crate::platform::parse(&build.to_string())?,
            None => crate::platform::for_xml_version(source.version)?,
        },
    };
    plan_published(
        platform,
        config.file_infobase.is_some(),
        source,
        assemble_complete_parts(active)?,
    )
}

fn plan_published(
    platform: crate::platform::PlatformSpec,
    file: bool,
    source: &SelectedSource,
    published: BTreeMap<String, Arc<Vec<u8>>>,
) -> Result<Stage> {
    let partial = file && source.partial;
    let names = published.keys().cloned().collect::<BTreeSet<_>>();
    for service in ["root", "version", "versions"] {
        ensure!(
            names.contains(service),
            "Config has no {service}; selected import cannot introduce a configuration"
        );
    }
    let root = ibcmd_restructure::configuration_service::parse_root_plain(
        &ibcmd_restructure::configuration_service::inflate_complete_row(&published["root"])?,
    )?;
    ensure!(
        !uuid::Uuid::parse_str(&root.configuration_uuid)?.is_nil()
            && names.contains(&root.configuration_uuid),
        "selected import could not bind Config.root to its stored descriptor"
    );
    // Native signed/provider-support changes are not part of the measured
    // ordinary route; never regenerate or reinterpret a supplier signature.
    ensure!(
        root.is_unsigned(),
        "selected import of a signed configuration generation is not modeled"
    );
    if partial {
        let configuration = crate::metadata_model::brace::parse_row(
            &ibcmd_restructure::configuration_service::inflate_complete_row(
                &published[&root.configuration_uuid],
            )?,
        )?;
        let flags = snapshot::constant_flags(source.selection.files(), &configuration, &published)?;
        let shape = ibcmd_metadata_model::metadata_model::root::export::stored_shape_and_v79(
            &configuration,
        )?;
        let storage = Some((shape, &configuration));
        return ibcmd_form_writer::with_container_settings(
            move || flags.clone(),
            false,
            || plan_members(platform, file, source, published, names, storage),
        );
    }
    plan_members(platform, file, source, published, names, None)
}

fn plan_members(
    platform: crate::platform::PlatformSpec,
    file: bool,
    source: &SelectedSource,
    published: BTreeMap<String, Arc<Vec<u8>>>,
    names: BTreeSet<String>,
    storage: Option<(partial::StoredShape, &crate::metadata_model::brace::Brace)>,
) -> Result<Stage> {
    let shape = storage.map(|(shape, _)| shape);
    let partial = shape.is_some();
    let version_bytes =
        ibcmd_restructure::configuration_service::inflate_complete_row(&published["version"])?;
    let active_versions =
        ibcmd_restructure::configuration_service::parse_native_database_versions_plain(
            &ibcmd_restructure::configuration_service::inflate_complete_row(
                &published["versions"],
            )?,
        )?;
    crate::mssql_dump::validate_ordinary_inventory(&published["versions"], &names)?;
    let mut stored = StoredConfiguration::from_rows_snapshot(
        ConfigSource::RowsDir(PathBuf::new()),
        platform,
        published.clone(),
    );
    let owner_names = source
        .selection
        .owners()
        .iter()
        .map(|path| {
            if partial {
                partial::owner_name(path)
            } else {
                object_of_path(path)
            }
            .with_context(|| format!("cannot resolve metadata owner {path}"))
        })
        .collect::<Result<Vec<_>>>()?;
    let owners = stored.resolve(&owner_names)?;
    let infer_templates = partial && platform.display() == partial::TEMPLATE_RELEASE;
    let active_version = if let Some((shape, configuration)) = storage
        && let Some(asset) = owners.iter().find(|owner| {
            matches!(owner.kind.as_str(), "Form" | "CommonForm")
                || (infer_templates
                    && matches!(owner.kind.as_str(), "Template" | COMMON_TEMPLATE_KIND))
        }) {
        let profile = partial::check_form_layout(&asset.kind, platform, shape, source.version)?;
        // Native V68 and V76 may omit all three stamps until the first
        // partial import. V79 lists all three, including nil placeholders.
        let stamps = ["root", "version", "versions"]
            .into_iter()
            .filter(|name| active_versions.entries.contains_key(*name))
            .count();
        ensure!(
            stamps == 3 || (stamps == 0 && !shape.1),
            "inconsistent partial {} service stamps for stored shape {shape:?}",
            asset.kind
        );
        let facts =
            crate::metadata_model::root::export::configuration_service_facts(configuration)?;
        crate::metadata_model::root::validate_service_version_plain(
            &version_bytes,
            facts.compatibility,
            profile.as_str(),
        )?
    } else {
        ibcmd_restructure::configuration_service::parse_version_plain(&version_bytes)?
    };
    let mut delta = BTreeMap::<String, Vec<u8>>::new();
    let selected = source
        .selection
        .files()
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>();
    let before = partial
        .then(|| partial::export_before(&published, source.version))
        .transpose()?;
    let mut originals = BTreeMap::new();
    let context = before
        .as_ref()
        .map(|files| snapshot::context(source, files, &selected, platform.form_layout()))
        .transpose()?;
    for (path, owner) in source.selection.owners().iter().zip(owners) {
        crate::cancel::check()?;
        ensure!(
            owner.path == *path,
            "selected path {path} does not identify the exact stored owner {}",
            owner.path
        );
        let retained = before
            .as_ref()
            .map(|files| {
                files
                    .get(path)
                    .with_context(|| format!("missing published descriptor {path}"))
            })
            .transpose()?;
        let xml = if partial
            && owner.kind == "Form"
            && !selected.contains(path)
            && source.held.baseline().file(path)?.is_none()
        {
            let retained = retained.context("missing stored form descriptor")?;
            ensure!(
                crate::mssql::source_xml_version_from_bytes(retained)?.as_deref()
                    == Some(source.version.as_str()),
                "stored form descriptor dialect differs from the selected layout"
            );
            Arc::clone(retained)
        } else {
            source.held.source_bytes(path)?
        };
        let (id, kind, name) = if owner.kind == "CommonModule" {
            let props = crate::module_blob::parse_common_module_properties(&xml)?;
            (props.uuid, owner.kind.clone(), props.name)
        } else {
            let props = crate::module_blob::parse_simple_metadata_xml_properties(&xml)?;
            (props.uuid, props.kind, props.name)
        };
        ensure!(
            id == owner.uuid && kind == owner.kind && name == owner.name,
            "selected descriptor {path} does not identify the existing stored owner"
        );
        let original = published
            .get(&id)
            .with_context(|| format!("Config has no stored descriptor {id}"))?;
        ibcmd_restructure::configuration_service::inflate_complete_row(original)?;
        let descriptor_selected = selected.contains(path);
        let mut owner_delta = BTreeMap::<String, Vec<u8>>::new();
        if descriptor_selected {
            let blob = match kind.as_str() {
                "CommonModule" => {
                    crate::metadata_model::descriptor_patch::compile_common_module_descriptor_blob(
                        original, &xml,
                    )?
                    .blob
                }
                "Catalog" | "Form" | "Template" | "Recalculation" if partial => {
                    if kind == "Catalog" {
                        let retained = retained.context("missing stored Catalog")?;
                        partial::check_catalog_scalars(retained, &xml)
                            .with_context(|| format!("cannot import Catalog {path}"))?;
                    }
                    // Preserve the physical shape. The sparse export guard below
                    // rejects edits the descriptor patcher could not represent.
                    crate::module_blob::patch_metadata_header_blob(original, &xml)
                        .with_context(|| format!("cannot patch {kind} {path}"))?
                        .blob
                }
                _ => {
                    return Err(refuse(format!(
                        "selected {kind} descriptor compilation is not yet supported on this backend; nothing written"
                    )));
                }
            };
            owner_delta.insert(id.clone(), blob);
            originals.insert(path.clone(), Arc::clone(&xml));
        } else {
            // A selected body re-saves its owner descriptor, without importing
            // any unselected changes to that descriptor in the source tree.
            owner_delta.insert(id.clone(), original.as_ref().clone());
        }
        // Older measured scalar stages have their own apply contract,
        // including the text-only build. Keep that contract for those targets.
        let common_body = partial
            && kind == COMMON_TEMPLATE_KIND
            && !partial::existing_scalar_route(platform, &xml)?;
        if let (Some(context), Some(shape), Some(retained)) = (&context, shape, retained) {
            let mut assets = partial::Assets {
                source,
                context,
                published: &published,
                selected: &selected,
                originals: &mut originals,
                delta: &mut owner_delta,
            };
            if matches!(kind.as_str(), "Form" | "CommonForm") {
                assets.form(
                    &owner,
                    &xml,
                    before.as_ref().context("missing published export")?,
                )?;
            } else if kind == "Template" || common_body {
                if common_body {
                    let suffix = crate::metadata_model::bodies_rows::body_row_suffix(&kind)
                        .context("missing retained CommonTemplate suffix")?;
                    let body = format!("{id}.{suffix}");
                    for member in [&id, &body] {
                        ensure!(
                            active_versions
                                .entries
                                .get(member)
                                .is_some_and(|stamp| uuid::Uuid::parse_str(stamp)
                                    .is_ok_and(|value| !value.is_nil())),
                            "partial CommonTemplate {path} has an unversioned member {member}"
                        );
                    }
                }
                assets.template(
                    &owner,
                    &xml,
                    before.as_ref().context("missing published export")?,
                    platform,
                    shape,
                )?;
            }
            if kind == "Configuration" {
                assets.configuration_modules(&owner, &xml, retained)?;
            } else {
                assets.help(&owner, &xml)?;
                assets.commands(&owner, &xml, retained)?;
                assets.predefined(&owner, &xml, retained)?;
                assets.external(&owner)?;
            }
            if shape.0 == crate::metadata_model::root::ConfigurationShape::V68
                && (matches!(kind.as_str(), "Form" | "CommonForm" | "Template") || common_body)
                && matches!(platform.display(), "8.5.1.1621" | "8.5.4.2145")
            {
                let blob = owner_delta.get_mut(&id).context("missing staged owner")?;
                let original = crate::module_blob::inflate_raw(blob)?;
                let mut row = crate::metadata_model::brace::parse_row_strict(&original)?;
                let folder = path.split_once('/').context("missing owner collection")?.0;
                ibcmd_metadata_model::metadata_model::common::restamp_owned_descriptor(
                    &kind,
                    folder,
                    &mut row,
                    source.version.as_str(),
                )
                .with_context(|| format!("cannot upgrade carried {kind} {path}"))?;
                let upgraded = crate::metadata_model::brace::serialize_row(&row);
                if upgraded != original {
                    *blob = crate::module_blob::deflate_raw(&upgraded)?;
                }
            }
        }
        if owner.kind == COMMON_TEMPLATE_KIND && !common_body {
            // A selected scalar body is not a selected descriptor edit.
            // Bind the type from the exact retained descriptor, rather than
            // accepting any file with a template-looking suffix.
            use crate::compiler::bodies::template::{TemplateKind, compile_scalar_source_template};
            use crate::mssql_platform_profile::MssqlNativePlatformProfile;
            let file_1150 = file
                && matches!(
                    platform.native_profile(),
                    Some(MssqlNativePlatformProfile::Platform8_5_1_1150)
                );
            let profile = match platform.native_profile() {
                _ if file_1150 => BootstrapProfile::Platform85,
                None if infer_templates => BootstrapProfile::Platform83,
                Some(MssqlNativePlatformProfile::Platform8_3_27_2214) => {
                    BootstrapProfile::Platform83
                }
                Some(MssqlNativePlatformProfile::Platform8_5_1_1529) => {
                    BootstrapProfile::Platform85
                }
                _ => {
                    return Err(refuse(
                        "selected scalar CommonTemplate requires an exact represented target platform",
                    ));
                }
            };
            let typed = retained_scalar_template_kind(
                profile,
                active_version.compatibility,
                &id,
                original,
            )?;
            ensure!(
                !file_1150 || matches!(typed, ScalarTemplateKind::Text),
                "selected File CommonTemplate on 8.5.1.1150 requires a retained TextDocument"
            );
            let kind = match typed {
                ScalarTemplateKind::Text => TemplateKind::TextDocument,
                ScalarTemplateKind::Binary => TemplateKind::BinaryData,
            };
            let declared = crate::module_blob::parse_template_type_from_xml(&xml)?
                .context("selected CommonTemplate has no TemplateType")?;
            ensure!(
                TemplateKind::parse(&declared)? == kind,
                "selected CommonTemplate type differs from the retained descriptor"
            );
            let relative = format!("{}/Ext/{}", owner.folder, kind.source_file());
            if selected.contains(&relative) {
                let suffix = ibcmd_metadata_model::metadata_model::bodies_rows::body_row_suffix(
                    COMMON_TEMPLATE_KIND,
                )
                .context("CommonTemplate has no typed body suffix")?;
                let key = format!("{id}.{suffix}");
                let previous = published
                    .get(&key)
                    .context("selected CommonTemplate has no retained stored body")?;
                for member in [&id, &key] {
                    ensure!(
                        active_versions
                            .entries
                            .get(member)
                            .is_some_and(|stamp| uuid::Uuid::parse_str(stamp)
                                .is_ok_and(|value| !value.is_nil())),
                        "selected CommonTemplate prior owner/body has no non-nil version"
                    );
                }
                validate_retained_scalar_template_body(typed, suffix, previous)?;
                let bytes = source.held.source_bytes(&relative)?;
                let blob = compile_scalar_source_template(kind, &bytes)?;
                validate_retained_scalar_template_body(typed, suffix, &blob)?;
                let active_file_text =
                    (file && typed == ScalarTemplateKind::Text).then_some(previous.as_slice());
                stage_template_body(&mut owner_delta, &id, key, blob, active_file_text)?;
                originals.insert(relative, bytes);
            }
        }
        for route in SourceAssetRegistry.module_routes(&owner.kind) {
            // Configuration modules are keyed by the contained group and
            // already include the root Ext directory in their route.
            if owner.kind == "Configuration" {
                continue;
            }
            let relative = format!("{}/{}", owner.folder, route.relative_path());
            if !selected.contains(&relative) {
                continue;
            }
            let key = format!("{id}{}", route.suffix());
            ensure!(
                published.contains_key(&key),
                "selected {relative} does not identify an existing stored body; adding bodies is not supported"
            );
            let bytes = source.held.source_bytes(&relative)?;
            let blob =
                crate::mssql::pack_selected_module_body(Path::new(&relative), &key, &xml, &bytes)?;
            ensure!(
                owner_delta.insert(key, blob).is_none(),
                "duplicate selected storage role"
            );
            originals.insert(relative, bytes);
        }
        if descriptor_selected && !source.partial {
            let prefix = format!("{id}.");
            if names
                .iter()
                .any(|key| key.starts_with(&prefix) && !owner_delta.contains_key(key))
            {
                return Err(refuse(format!(
                    "without --partial, the selected descriptor {path} would remove stored bodies; deletion is not supported"
                )));
            }
        }
        for (name, bytes) in owner_delta {
            ensure!(
                delta.insert(name, bytes).is_none(),
                "selected owners have overlapping storage identities"
            );
        }
    }
    if selected.iter().any(|path| !originals.contains_key(path)) {
        let unplaced = selected
            .iter()
            .filter(|path| !originals.contains_key(*path))
            .cloned()
            .collect::<Vec<_>>();
        return Err(refuse(format!(
            "selected files do not have supported storage roles: {}; nothing written",
            unplaced.join(", ")
        )));
    }
    add_selected_service_rows(
        &mut delta,
        &published,
        &names,
        &active_versions.generation,
        partial,
    )?;
    let verification = verify_selection(source, &published, &delta, before, originals)?;
    source.held.require_unchanged()?;
    crate::cancel::check()?;
    // A body-only import has no deletion row, with or without --partial.
    // The descriptor case above rejects any deletion of a stored role.
    let mut rows = super::stage_rows(&delta, &[])?;
    rows.retain(|row| row.file_name != "deleted");
    let expected_stage = super::stage_identity(&rows)?;
    Ok(Stage {
        rows,
        expected_stage,
        base_free: false,
        reason: if delta.is_empty() {
            "selected template text already agrees with active metadata".into()
        } else {
            "selected existing ordinary metadata roles".into()
        },
        target_rows: names.len(),
        verification: Some(verification),
    })
}

fn verify_selection(
    source: &SelectedSource,
    published: &BTreeMap<String, Arc<Vec<u8>>>,
    delta: &BTreeMap<String, Vec<u8>>,
    mut before: Option<BTreeMap<String, Arc<Vec<u8>>>>,
    originals: BTreeMap<String, Arc<Vec<u8>>>,
) -> Result<crate::mssql::StageVerification> {
    let partial = before.is_some();
    let rows = delta
        .iter()
        .map(|(name, bytes)| crate::mssql_dump::StagedRow {
            file_name: name,
            bytes,
        })
        .collect::<Vec<_>>();
    // A body can consume peers the user did not have to list. Verify
    // the entire input of each rebuilt row against its exported state.
    let checked = originals.keys().cloned().collect::<Vec<_>>();
    let mut warnings = Vec::new();
    let (tree, expected_files) = if let Some(files) = &mut before {
        partial::check_mixed_layouts(source.version, files, &originals)?;
        partial::project_predefined_renames(files, &originals)?;
        warnings = partial::missing_help_attachments(files, &originals, source.held.baseline());
        files.extend(originals.clone());
        (
            crate::mssql::TreeFiles::Partial(files, &originals),
            files.len(),
        )
    } else {
        (crate::mssql::TreeFiles::Held(&originals), originals.len())
    };
    let mut verification = crate::mssql::verify_staged_state(
        &crate::mssql::GuardRequest {
            original: None,
            kind: crate::mssql::StageKind::SparsePatch,
            source_root: source.held.canonical_root(),
            tree,
            added_forms: &[],
            removed: &[],
            path_prefix: if partial { &[] } else { &checked },
            source_version: Some(source.version),
        },
        crate::mssql_dump::StateBase::Memory(published),
        &rows,
    )?;
    verification.warnings.extend(warnings);
    ensure!(
        verification.checked_files == expected_files,
        "selected export did not verify every selected file"
    );
    Ok(verification)
}

fn plan_eds_table_stage(
    config: &ConnectionConfig,
    args: &InfobaseConfigImportArgs,
    source: &SelectedSource,
    snapshot: &FileSnapshot,
    path: &str,
    owner_name: &str,
) -> Result<(Stage, ExistingStructuralBuild)> {
    use crate::mssql_platform_profile::MssqlNativePlatformProfile as Native;
    use ibcmd_restructure::schema::external_data_source_layout as eds;
    use ibcmd_restructure::service_cache::configuration_rows as service;

    ensure!(
        source.selection.files().len() == 1 && source.selection.skipped().is_empty(),
        "File EDS Field import requires exactly one selected Table descriptor"
    );
    let platform = match args.platform {
        Some(platform) => Some(platform),
        None => config
            .legacy_adapter
            .version_axes()
            .platform_build()
            .map(|build| crate::platform::parse(&build.to_string()))
            .transpose()?,
    };
    let build = match platform.and_then(|platform| platform.native_profile()) {
        Some(Native::Platform8_3_27_2214) => ExistingStructuralBuild::Platform83_2214,
        Some(Native::Platform8_5_1_1529) => ExistingStructuralBuild::Platform85_1529,
        _ => {
            return Err(refuse(
                "File EDS Field import requires an exact target build (8.3.27.2214 or 8.5.1.1529)",
            ));
        }
    };
    let published = assemble_complete_parts(&snapshot.configuration.active)?;
    let names = published.keys().cloned().collect::<BTreeSet<_>>();
    let versions = published
        .get(service::VERSIONS)
        .context("missing held Config.versions")?;
    crate::mssql_dump::validate_ordinary_inventory(versions, &names)?;
    let packed = published
        .iter()
        .map(|(name, bytes)| (name.clone(), bytes.as_ref().clone()))
        .collect();
    let mut stored = StoredConfiguration::from_rows_snapshot(
        ConfigSource::RowsDir(PathBuf::new()),
        platform.context("missing exact retained EDS target platform")?,
        published.clone(),
    );
    let owners = stored.resolve(&[format!("{}.{owner_name}", eds::KIND)])?;
    let [owner] = owners.as_slice() else {
        return Err(refuse("selected EDS Table has no unique declared owner"));
    };
    let xml = source.held.source_bytes(path)?;
    let edit = prepare_existing_eds_table_source(&ExistingEdsTableSource {
        active: &packed,
        owner: uuid::Uuid::parse_str(&owner.uuid)?,
        profile: build.profile(),
        path,
        xml: &xml,
    })?;
    let mut verification = None;
    let rows = if let Some(edit) = edit {
        let table = edit.table.to_string();
        let versions = crate::module_blob::patch_versions_blob_bytes(
            versions,
            std::slice::from_ref(&table),
            true,
        )?;
        let delta = BTreeMap::from([
            (table, edit.packed),
            (service::VERSIONS.into(), versions.blob),
            (
                service::ROOT.into(),
                published
                    .get(service::ROOT)
                    .context("missing held Config.root")?
                    .as_ref()
                    .clone(),
            ),
            (
                service::VERSION.into(),
                published
                    .get(service::VERSION)
                    .context("missing held Config.version")?
                    .as_ref()
                    .clone(),
            ),
        ]);
        if source.partial {
            verification = Some(verify_selection(
                source,
                &published,
                &delta,
                Some(partial::export_before(&published, source.version)?),
                BTreeMap::from([(path.to_owned(), xml)]),
            )?);
        }
        let mut rows = super::stage_rows(&delta, &[])?;
        rows.retain(|row| row.file_name != service::DELETED);
        rows
    } else {
        Vec::new()
    };
    source.held.require_unchanged()?;
    crate::cancel::check()?;
    let reason = if rows.is_empty() {
        "selected EDS Table already agrees with active metadata"
    } else {
        "selected existing EDS Table Field"
    };
    Ok((
        Stage {
            expected_stage: super::stage_identity(&rows)?,
            rows,
            base_free: false,
            reason: reason.into(),
            target_rows: names.len(),
            verification,
        },
        build,
    ))
}

pub(super) fn import(
    config: &ConnectionConfig,
    args: &InfobaseConfigImportArgs,
) -> Result<InfobaseConfigImportReport> {
    let source = SelectedSource::open(config, args)?;
    let db = config
        .file_infobase
        .as_deref()
        .context("no file infobase")?;
    let mut session = ibcmd_filedb::open_for_write(db)?;
    session.validate_table_layouts(&["CONFIG", "CONFIGSAVE", "PARAMS", "FILES"])?;
    let eds = source
        .selection
        .files()
        .iter()
        .find_map(|path| file_eds_table_root(path).map(|owner| (path, owner)));
    let snapshot = if source.partial && eds.is_none() {
        ibcmd_config_apply::snapshot::file::read_for_partial_stage(&mut session)?
    } else {
        ibcmd_config_apply::snapshot::file::read_for_selected_stage(&mut session)?
    };
    let warning = super::stage_warning(snapshot.storage, config.file_platform)?;
    if !snapshot.configuration.staged.is_empty() {
        return Err(FilesRefused::existing_stage(i64::try_from(
            snapshot.configuration.staged.len(),
        )?)
        .into());
    }
    let stage = if let Some((path, owner)) = eds {
        let (stage, build) = plan_eds_table_stage(config, args, &source, &snapshot, path, owner)?;
        if !stage.rows.is_empty() {
            ibcmd_config_apply::file_apply::preflight_retained_eds_stage(
                &mut session,
                &snapshot,
                build,
                &stage.rows,
            )?;
        }
        stage
    } else {
        plan_stage(config, args, &source, &snapshot.configuration.active)?
    };
    session.require_config_write(&stage.rows)?;
    snapshot.require_current(&session)?;
    let (rows, backup) = if stage.rows.is_empty() {
        ((0, 0), None)
    } else {
        let written = session
            .mutate_at_snapshot_guarded(
                snapshot.source_identity(),
                &[Mutation::Config {
                    table: "CONFIGSAVE",
                    rows: &stage.rows,
                }],
                |_| {
                    source
                        .held
                        .require_unchanged()
                        .map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))?;
                    crate::cancel::check()
                        .map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))
                },
            )?
            .remove(0);
        (
            (written.rows_before, written.rows_after),
            Some(written.backup),
        )
    };
    let mut report = stage.report(
        config,
        source.held.canonical_root().to_path_buf(),
        Some(source.version),
        "file-infobase-configsave-files-stage",
        rows,
        backup,
    );
    if report.staged_rows_after > 0 {
        report.warning = warning;
    }
    report.operation = "infobase config import files";
    report.files = source.selection.files().to_vec();
    Ok(report)
}

/// Stage the same direct selected delta through PostgreSQL's ordinary
/// transaction owner. Only the storage timestamp is backend-specific.
pub(crate) fn import_postgres(
    config: &ConnectionConfig,
    args: &InfobaseConfigImportArgs,
) -> Result<InfobaseConfigImportReport> {
    let source = SelectedSource::open(config, args)?;
    let client =
        crate::sql::postgres::PgClient::new(config.postgres()?.context("no PostgreSQL database")?);
    let stage = ibcmd_config_apply::postgres_apply::stage_selected(
        &client,
        |snapshot, timestamp| {
            if !snapshot.staged.is_empty() {
                return Err(
                    FilesRefused::existing_stage(i64::try_from(snapshot.staged.len())?).into(),
                );
            }
            let stage = plan_stage(config, args, &source, &snapshot.active)?;
            let rows = stage
                .rows
                .iter()
                .map(|row| StoredRow {
                    name: row.file_name.clone(),
                    part: row.part_no,
                    creation: timestamp.clone(),
                    modified: timestamp.clone(),
                    attributes: row.attributes,
                    data_size: row.data_size,
                    bytes: row.binary.clone(),
                })
                .collect();
            Ok((rows, stage))
        },
        || {
            source.held.require_unchanged()?;
            crate::cancel::check()?;
            Ok(())
        },
    )?;
    let after = stage.rows.len();
    let mut report = stage.report(
        config,
        source.held.canonical_root().to_path_buf(),
        Some(source.version),
        "postgres-configsave-files-stage",
        (0, after),
        None,
    );
    report.operation = "infobase config import files";
    report.files = source.selection.files().to_vec();
    Ok(report)
}

/// Use the same selected planner for ordinary SQL Server scalar body-only
/// imports, not the older whole-owner/research path that omits a byte-equal
/// descriptor from its diff. Every other selection retains its prior route.
pub(crate) fn import_mssql_scalar(
    config: &ConnectionConfig,
    args: &InfobaseConfigImportArgs,
) -> Result<Option<InfobaseConfigImportReport>> {
    let Some(partial) = args.native_files else {
        return Ok(None);
    };
    let root = absolute_path(&args.source_dir)?;
    let selection = select_native(&root, &args.files, partial)?;
    if !mssql_scalar_selection(&selection) {
        return Ok(None);
    }
    ensure!(
        args.allow_non_lab && args.replace_config_save,
        "source tree staging requires explicit write confirmation"
    );
    let source = SelectedSource::open(config, args)?;
    ensure!(
        source.selection.files() == selection.files()
            && source.selection.owners() == selection.owners()
            && mssql_scalar_selection(&source.selection),
        "selected scalar template sources changed before planning"
    );
    let sql = crate::sql::SqlExec::from_options(crate::sql::SqlOptions {
        sqlcmd: args.sqlcmd.as_deref(),
        bcp: None,
        server: &config.db_server,
        user: config.db_user.as_deref(),
        password: config.db_pwd.as_deref(),
        password_env: &args.db_pwd_env,
        trust_server_certificate: args.trust_server_certificate,
    })?;
    let client = sql.client().context(
        "ordinary selected scalar staging requires the built-in dedicated SQL Server client",
    )?;
    let (stage, (), before) = crate::mssql::cf_load_stage::stage_with_client(
        client,
        &config.db_name,
        |snapshot| {
            snapshot.validate_selected_storage()?;
            if !snapshot.staged.is_empty() {
                return Err(
                    FilesRefused::existing_stage(i64::try_from(snapshot.staged.len())?).into(),
                );
            }
            Ok((plan_stage(config, args, &source, &snapshot.active)?, ()))
        },
        &mut || crate::cancel::check().map_err(Into::into),
        &mut || source.held.require_unchanged().map_err(Into::into),
    )?;
    let after = stage.rows.len();
    let mut report = stage.report(
        config,
        source.held.canonical_root().to_path_buf(),
        Some(source.version),
        "mssql-configsave-files-stage",
        (before, after),
        None,
    );
    report.operation = "infobase config import files";
    report.files = source.selection.files().to_vec();
    Ok(Some(report))
}

#[cfg(test)]
mod tests {
    use super::mssql_scalar_body;

    #[test]
    fn file_partial_adds_only_missing_service_stamps() -> anyhow::Result<()> {
        use super::*;
        use ibcmd_restructure::configuration_service::{
            inflate_complete_row, parse_native_database_versions_plain,
        };

        let generation = uuid::Uuid::new_v4().to_string();
        let owner = uuid::Uuid::new_v4().to_string();
        let stamp = uuid::Uuid::new_v4();
        let plain = format!("\u{feff}{{1,2,\"\",{generation},\"{owner}\",{stamp}}}");
        let published = BTreeMap::from([
            (
                "versions".into(),
                Arc::new(crate::module_blob::deflate_raw(plain.as_bytes())?),
            ),
            ("root".into(), Arc::new(vec![1])),
            ("version".into(), Arc::new(vec![2])),
            (owner.clone(), Arc::new(vec![3])),
        ]);
        let names = published.keys().cloned().collect();
        let mut delta = BTreeMap::from([(owner.clone(), vec![4])]);
        add_selected_service_rows(&mut delta, &published, &names, &generation, true)?;
        let after =
            parse_native_database_versions_plain(&inflate_complete_row(&delta["versions"])?)?;
        assert_eq!(
            after.entries.keys().cloned().collect::<BTreeSet<_>>(),
            names
        );
        assert_ne!(after.entries[&owner], stamp.to_string());
        let mut absent = BTreeMap::from([(format!("{owner}.0"), vec![5])]);
        assert!(
            add_selected_service_rows(&mut absent, &published, &names, &generation, true).is_err()
        );
        Ok(())
    }

    #[test]
    fn selected_file_text_reimport_does_not_restage_the_owner_or_body() {
        use crate::compiler::bodies::template::{TemplateKind, compile_scalar_source_template};
        use std::collections::BTreeMap;

        let encode =
            |text: &[u8]| compile_scalar_source_template(TemplateKind::TextDocument, text).unwrap();
        let a = encode(b"\xef\xbb\xbfA\r\n");
        let b = encode(b"\xef\xbb\xbfB\r\n");
        let plan = |id, previous: Option<&[u8]>, next: &[u8]| {
            let owner = uuid::Uuid::from_u128(id).to_string();
            let mut delta = BTreeMap::from([(owner.clone(), vec![1])]);
            super::stage_template_body(
                &mut delta,
                &owner,
                format!("{owner}.0"),
                next.to_vec(),
                previous,
            )
            .unwrap();
            delta
        };
        let key = format!("{}.0", uuid::Uuid::from_u128(1));
        let mut changed = plan(1, Some(&a), &b);
        assert_eq!(changed.len(), 2);
        assert_eq!(changed[&key], b);
        assert_eq!(plan(1, Some(&b), &a)[&key], a);
        assert_eq!(plan(1, None, &b).len(), 2);
        let mut unchanged = plan(2, Some(&b), &b);
        assert!(
            unchanged.is_empty(),
            "reimport staged an unchanged text template"
        );
        use ibcmd_metadata_model::metadata_model::root;
        use ibcmd_restructure::configuration_service::{
            inflate_complete_row, parse_native_database_versions_plain,
        };
        use ibcmd_restructure::names::deflate;
        use std::sync::Arc;

        let kept = uuid::Uuid::from_u128(2).to_string();
        let mut files = changed.keys().cloned().collect::<Vec<_>>();
        files.extend([kept.clone(), format!("{kept}.0")]);
        let initial = root::versions_row(&files, || uuid::Uuid::new_v4().to_string());
        let before = parse_native_database_versions_plain(&initial).unwrap();
        let names = before.entries.keys().cloned().collect();
        let published = BTreeMap::from([
            ("versions".into(), Arc::new(deflate(&initial).unwrap())),
            ("root".into(), Arc::new(vec![1])),
            ("version".into(), Arc::new(vec![2])),
        ]);
        let complete = |delta: &mut BTreeMap<String, Vec<u8>>| {
            super::add_selected_service_rows(delta, &published, &names, &before.generation, true)
                .unwrap();
        };
        complete(&mut unchanged);
        assert!(unchanged.is_empty());
        changed.extend(unchanged);
        complete(&mut changed);
        assert_eq!(changed.len(), 5);
        assert_eq!(changed[&key], b);
        let after = parse_native_database_versions_plain(
            &inflate_complete_row(&changed["versions"]).unwrap(),
        )
        .unwrap();
        assert_ne!(after.generation, before.generation);
        assert_ne!(after.entries[&key], before.entries[&key]);
        for name in [format!("{kept}.0"), kept] {
            assert_eq!(after.entries[&name], before.entries[&name]);
        }
    }

    #[test]
    fn sql_server_scalar_dispatch_is_only_the_common_template_body_role() {
        for file in [
            "CommonTemplates/T/Ext/Template.txt",
            "CommonTemplates/B/Ext/Template.bin",
            // Dispatch aliases into the same strict storage binding.
            "commontemplates/Template/EXT/TEMPLATE.BIN",
        ] {
            assert!(mssql_scalar_body(file), "{file}");
        }
        for file in [
            "CommonTemplates/T.xml",
            "CommonTemplates/T/Ext/Template.xml",
            "CommonTemplates/T/Ext/Template.mxl",
            "CommonTemplates/T/Ext/Help.xml",
            "CommonTemplates/T/Ext/Extra/Template.bin",
            "Catalogs/C/Templates/T/Ext/Template.bin",
            "CommonModules/M/Ext/Module.bsl",
            "CommonTemplates//Ext/Template.txt",
        ] {
            assert!(!mssql_scalar_body(file), "{file}");
        }
    }
}
