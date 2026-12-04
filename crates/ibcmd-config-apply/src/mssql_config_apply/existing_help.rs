//! Typed existing Help cache publication on an ordinary exclusive stage.
//! Fetch only descriptor and Help preimages plus the exact service streams;
//! the exclusive executor compares them under its existing table locks.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::families::assets::validate_help_plaintext;
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    service_cache::{
        CACHE_CF8B5E0F, CACHE_ORDER, DB_NAMES, HELP_SEARCH_FILE_PREFIXES, MOBILE_VERSIONS,
        SI_VERSIONS, configuration_rows, rows,
    },
};
use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapProfile, ServiceRow};

use super::{
    dynamic_overlay,
    model::{RowMeta, RowName, classify_name, hex_upper},
    si,
    sqlgen::{LogicalServiceRewrite, LogicalServiceTable, ParamsRewrite},
    versions::{DynamicHistory, VersionsRow, parse_versions_plain},
};
use crate::apply_check::roles::{DYNAMIC_MARKER, DYNAMIC_UPDATE_INFIX};
use crate::{
    apply_check::{ObjectOp, Verdict},
    portable::{
        display,
        dynamic_help::{
            admit_pair, bound_history_markers, effective, help_props_alias, history_steps,
            project_history, require_changed_help_version,
        },
        eds_files, help_props, help_search,
    },
    snapshot::{
        ConfigurationSnapshot, StoredRow, logical_stored_row,
        mssql::{SelectedGuardScope, SelectedTable, guard_named_rows, read_named_rows},
    },
    sql::SqlClient,
};
use sha2::{Digest, Sha256};

#[derive(Default)]
pub(super) struct HelpPublication {
    pub(super) guard: String,
    pub(super) rewrites: Vec<LogicalServiceRewrite>,
    pub(super) master_reconciled: bool,
    pub(super) eds_service_reconciled: bool,
    pub(super) fold_aliases: Vec<String>,
    pub(super) bound_special_rows: Option<Vec<super::recovery::BoundSpecialRow>>,
    pub(super) mobile_before: Option<Vec<u8>>,
}

/// Only the exact-build capability uses this additional proof. The ordinary
/// stage inventory is bound again by the executor's existing fingerprint CAS;
/// the selected physical inputs below have their own complete per-part CAS.
pub(super) struct ScopedAdmission<'a> {
    pub(super) check: &'a Verdict,
    pub(super) staged: &'a [RowMeta],
    pub(super) active: &'a HashMap<(String, i32), RowMeta>,
}

pub(super) enum OrdinaryScope<'a> {
    Help(ScopedAdmission<'a>),
    Eds(super::existing_eds::ScopedAdmission<'a>),
    RegistryLeaf(&'a super::existing_registry_leaf::BoundRegistryEdit),
}

fn admit_inventory(
    scope: &ScopedAdmission<'_>,
    assets: &BTreeSet<String>,
    old_versions: &VersionsRow,
    new_versions: &VersionsRow,
) -> Result<BTreeSet<String>> {
    let check = scope.check;
    ensure!(
        !check.needs_restructuring
            && check.is_conclusive()
            && check.stats.unreadable == 0
            && check.stats.body_files_not_compared == 0
            && check.stats.format_upgrades == 0
            && check.stats.added_files == 0
            && check.stats.removed_files == 0,
        "existing Help requires a conclusive in-place comparison"
    );
    let staged_names: BTreeSet<_> = scope
        .staged
        .iter()
        .map(|r| r.name.to_ascii_lowercase())
        .collect();
    let owner_assets: BTreeMap<_, _> = assets
        .iter()
        .filter_map(|asset| {
            if let RowName::Body { owner, .. } = classify_name(asset) {
                Some((owner, asset.as_str()))
            } else {
                None
            }
        })
        .collect();
    ensure!(
        owner_assets.len() == assets.len(),
        "ambiguous typed owner Help assets"
    );
    let old: BTreeMap<_, _> = old_versions
        .entries
        .iter()
        .map(|(name, version)| (name.to_ascii_lowercase(), version))
        .collect();
    let new: BTreeMap<_, _> = new_versions
        .entries
        .iter()
        .map(|(name, version)| (name.to_ascii_lowercase(), version))
        .collect();
    ensure!(
        old.len() == old_versions.entries.len()
            && new.len() == new_versions.entries.len()
            && old.keys().eq(new.keys())
            && old.iter().all(
                |(name, version)| new.get(name) == Some(version) || staged_names.contains(name)
            ),
        "existing Help versions change outside the retained stage inventory"
    );
    let mut raw_descriptors = BTreeSet::new();
    let mut staged_assets = BTreeSet::new();
    let mut changed_assets = BTreeSet::new();
    for row in scope.staged {
        let name = row.name.to_ascii_lowercase();
        let prior = scope
            .active
            .get(&row.key())
            .context("existing Help stage has no physical preimage")?;
        ensure!(
            prior.attributes == row.attributes,
            "existing Help stage changes row attributes"
        );
        let changed = prior.sha256 != row.sha256 || prior.data_size != row.data_size;
        match classify_name(&name) {
            RowName::Service(_) => ensure!(
                !changed || name == configuration_rows::VERSIONS,
                "existing Help changes a configuration service row"
            ),
            RowName::Descriptor(id) => {
                let asset = owner_assets
                    .get(id)
                    .context("staged descriptor has no typed Catalog/Document Help route")?;
                ensure!(
                    staged_names.contains(*asset),
                    "staged Help owner has no paired body"
                );
                if changed {
                    raw_descriptors.insert(name);
                }
            }
            RowName::Body { owner, .. } if assets.contains(&name) => {
                ensure!(
                    staged_names.contains(owner)
                        && old.contains_key(&name)
                        && new.contains_key(&name),
                    "staged Help body has no retained paired owner"
                );
                if changed {
                    changed_assets.insert(name.clone());
                }
                staged_assets.insert(name);
            }
            _ => anyhow::bail!("unmeasured row in existing Help stage: {}", row.name),
        }
    }
    let checked: BTreeSet<_> = check
        .objects
        .iter()
        .filter(|object| object.changes != 0)
        .map(|object| {
            ensure!(
                object.op == ObjectOp::Changed && object.class.is_none(),
                "existing Help owner requires restructuring"
            );
            Ok(object.file_name.to_ascii_lowercase())
        })
        .collect::<Result<_>>()?;
    ensure!(
        checked == raw_descriptors && (!changed_assets.is_empty() || !raw_descriptors.is_empty()),
        "existing Help stage has no measured owner/body change or an unproved descriptor"
    );
    Ok(staged_assets)
}

fn admit_scope(
    scope: &ScopedAdmission<'_>,
    source: &ConfigurationSnapshot,
    assets: &BTreeSet<String>,
    old_versions: &VersionsRow,
    new_versions: &VersionsRow,
) -> Result<()> {
    let staged_assets = admit_inventory(scope, assets, old_versions, new_versions)?;
    for name in staged_assets {
        for (table, physical) in [("Config", &source.active), ("ConfigSave", &source.staged)] {
            let packed =
                logical_stored_row(table, physical, &name)?.context("paired Help body missing")?;
            validate_help_plaintext(&inflate_complete_row(&packed)?)?;
        }
    }
    ensure!(
        display::admit(source, scope.check)?.is_some(),
        "existing Help owner changed outside the measured display header"
    );
    Ok(())
}

fn descriptor_names(active: &VersionsRow, staged: &VersionsRow) -> Result<BTreeSet<String>> {
    let mut names = BTreeSet::from([
        configuration_rows::ROOT.to_owned(),
        configuration_rows::VERSION.to_owned(),
        configuration_rows::VERSIONS.to_owned(),
    ]);
    for versions in [active, staged] {
        let mut seen = BTreeSet::new();
        for (name, _) in &versions.entries {
            let key = name.to_ascii_lowercase();
            ensure!(
                seen.insert(key.clone()),
                "duplicate version name in existing Help publication"
            );
            if matches!(classify_name(&key), RowName::Descriptor(_)) {
                names.insert(key);
            }
        }
    }
    Ok(names)
}

fn master_has_documents(files: &[StoredRow]) -> Result<bool> {
    // Empty native document streams do not need the full owner graph. The
    // shared invalidation planner still validates completeness of all streams.
    let prefix = format!(
        "{}_",
        HELP_SEARCH_FILE_PREFIXES
            .first()
            .context("missing master documents prefix")?
            .to_ascii_lowercase()
    );
    for row in files
        .iter()
        .filter(|r| r.part == 0 && r.name.to_ascii_lowercase().starts_with(&prefix))
    {
        let payload =
            logical_stored_row("Files", files, &row.name)?.context("missing master documents")?;
        if !inflate_complete_row(&payload)?.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn source_parts(table: &str, source: &[StoredRow], name: &str) -> Result<Vec<StoredRow>> {
    let mut before: Vec<_> = source
        .iter()
        .filter(|r| r.name.eq_ignore_ascii_case(name))
        .cloned()
        .collect();
    before.sort_by_key(|r| r.part);
    ensure!(
        logical_stored_row(table, &before, name)?.is_some(),
        "{table}.{name}: planned service has no old row"
    );
    Ok(before)
}

/// Consume a previously planned cache write only after its exact preimage
/// agrees with the complete selected physical service. This makes the epoch
/// and earlier registry/help changes a single write, not competing rewrites.
fn compose_cache_row(
    params: &[StoredRow],
    rewrites: &mut Vec<ParamsRewrite>,
    name: &str,
) -> Result<(Vec<StoredRow>, Vec<u8>)> {
    let previous = source_parts("Params", params, name)?;
    let packed =
        logical_stored_row("Params", &previous, name)?.context("missing service preimage")?;
    let base = if let Some(at) = rewrites
        .iter()
        .position(|r| r.file_name.eq_ignore_ascii_case(name))
    {
        let existing = rewrites.remove(at);
        ensure!(
            previous.len() == 1
                && !rewrites
                    .iter()
                    .any(|r| r.file_name.eq_ignore_ascii_case(name))
                && existing.old_data_size == i64::try_from(previous[0].data_size)?
                && existing
                    .old_sha256_hex
                    .eq_ignore_ascii_case(&hex_upper(&Sha256::digest(&packed))),
            "{name} service preimage differs from composed plan"
        );
        existing.new_bytes
    } else {
        packed
    };
    Ok((previous, base))
}

fn compose_cache_epoch(
    params: &[StoredRow],
    rewrites: &mut Vec<ParamsRewrite>,
    changed_help: Option<Vec<u8>>,
) -> Result<Vec<LogicalServiceRewrite>> {
    compose_cache_epoch_with_projection(params, rewrites, changed_help, Vec::new())
}

pub(super) fn compose_cache_epoch_with_projection(
    params: &[StoredRow],
    rewrites: &mut Vec<ParamsRewrite>,
    mut changed_help: Option<Vec<u8>>,
    projection: Vec<ServiceRow>,
) -> Result<Vec<LogicalServiceRewrite>> {
    let mut typed = BTreeMap::new();
    for row in projection {
        ensure!(
            [rows::REGISTRY, rows::XDTO, rows::SYNONYMS, CACHE_CF8B5E0F]
                .contains(&row.name.as_str())
                && typed.insert(row.name.clone(), row.bytes).is_none(),
            "unclassified or duplicate typed cache update"
        );
        ensure!(
            !rewrites
                .iter()
                .any(|other| other.file_name.eq_ignore_ascii_case(&row.name)),
            "typed cache cannot mix an earlier edit of the same service row"
        );
    }
    let (before, planned_map) = compose_cache_row(params, rewrites, SI_VERSIONS)?;
    // Every known class is reissued; earlier version-only edits are
    // subsumed, but malformed composed maps are never silently discarded.
    si::validate_cache_versions(&planned_map)?;
    let original_map =
        logical_stored_row("Params", &before, SI_VERSIONS)?.context("siVersions source missing")?;
    let renewed = si::renew_cache_versions(&original_map)?;
    let mut services = vec![LogicalServiceRewrite::new(
        LogicalServiceTable::Params,
        before,
        renewed,
        false,
    )?];
    for &name in CACHE_ORDER {
        let (before, mut payload) = compose_cache_row(params, rewrites, name)?;
        if let Some(projected) = typed.remove(name) {
            payload = projected;
        }
        if name == rows::HELP_PROPS
            && let Some(help) = changed_help.take()
        {
            payload = help;
        }
        services.push(LogicalServiceRewrite::new(
            LogicalServiceTable::Params,
            before,
            payload,
            true,
        )?);
    }
    ensure!(
        typed.is_empty(),
        "typed cache was not consumed by the service epoch"
    );
    Ok(services)
}

fn epoch_names() -> BTreeSet<String> {
    CACHE_ORDER
        .iter()
        .copied()
        .chain([SI_VERSIONS])
        .map(str::to_owned)
        .collect()
}

/// Structural decisions already carry the typed changed cache payloads.
/// Bind the same complete existing SI epoch without re-running the ordinary
/// Help owner/body decision, which needs a distinct lifecycle proof.
pub(super) fn plan_structural_epoch(
    client: &dyn SqlClient,
    database: &str,
    params_rewrites: &mut Vec<ParamsRewrite>,
) -> Result<HelpPublication> {
    let names = epoch_names();
    let params = read_named_rows(client, database, SelectedTable::Params, &names)?;
    Ok(HelpPublication {
        guard: guard_named_rows(
            SelectedGuardScope::StructuralEpoch,
            SelectedTable::Params,
            &names,
            &params,
        )?,
        rewrites: compose_cache_epoch(&params, params_rewrites, None)?,
        ..HelpPublication::default()
    })
}

struct HelpInputs {
    snapshot: ConfigurationSnapshot,
    guard: String,
    typed_assets: BTreeSet<String>,
    history_rows: Vec<StoredRow>,
}

struct InputSelection<'a> {
    params: BTreeSet<String>,
    include_mobile: bool,
    include_eds: bool,
    include_role_rights: bool,
    include_templates: bool,
    history_names: &'a BTreeSet<String>,
}

fn read_inputs(
    client: &dyn SqlClient,
    database: &str,
    active_versions: &VersionsRow,
    staged_versions: &VersionsRow,
    profile: BootstrapProfile,
    selection: InputSelection<'_>,
) -> Result<HelpInputs> {
    let InputSelection {
        params: mut selected_params,
        include_mobile,
        include_eds,
        include_role_rights,
        include_templates,
        history_names,
    } = selection;
    let mut selected = descriptor_names(active_versions, staged_versions)?;
    if include_eds {
        selected.insert(configuration_rows::DELETED.into());
    }
    let mut active = read_named_rows(client, database, SelectedTable::Config, &selected)?;
    let mut staged = read_named_rows(client, database, SelectedTable::ConfigSave, &selected)?;
    for (table, values, expected) in [
        ("Config", &active, active_versions),
        ("ConfigSave", &staged, staged_versions),
    ] {
        let map = logical_stored_row(table, values, configuration_rows::VERSIONS)?
            .context("selected versions missing")?;
        ensure!(
            &parse_versions_plain(&inflate_complete_row(&map)?)? == expected,
            "{table} versions changed during Help planning"
        );
    }
    let mut selected_files = help_search::master_file_names(&active, profile)?;
    if include_eds {
        let eds_names = eds_files::owner_file_names(&active, &effective(&active, &staged))?;
        if !eds_names.is_empty() {
            selected_params.insert(DB_NAMES.to_owned());
        }
        selected_files.extend(eds_names);
    }
    if include_mobile {
        selected_files.insert(MOBILE_VERSIONS.to_owned());
    }
    let files = read_named_rows(client, database, SelectedTable::Files, &selected_files)?;
    let typed_assets = help_props::asset_names(&effective(&active, &staged))?
        .into_iter()
        .map(|name| name.to_ascii_lowercase())
        .collect::<BTreeSet<_>>();
    let mut assets = typed_assets.clone();
    if master_has_documents(&files)? {
        assets.extend(help_search::asset_names(&active)?);
    }
    let assets: BTreeSet<_> = assets
        .into_iter()
        .map(|n| n.to_ascii_lowercase())
        .filter(|n| !selected.contains(n))
        .collect();
    active.extend(read_named_rows(
        client,
        database,
        SelectedTable::Config,
        &assets,
    )?);
    staged.extend(read_named_rows(
        client,
        database,
        SelectedTable::ConfigSave,
        &assets,
    )?);
    selected.extend(assets);
    let mut active_names = selected.clone();
    if include_role_rights {
        // Ordinary exclusive apply may publish a changed Role body alongside
        // other nonstructural metadata. The Rights inventory is derived from
        // the actual root descriptors; the suffix alone is not a role proof.
        // Dynamic Help stages deliberately do not broaden their admission.
        let rights = crate::portable::role_body_names(&active, &staged)?;
        ensure!(
            rights.is_disjoint(&selected),
            "Role/Help asset name collision"
        );
        let staged_rights = read_named_rows(client, database, SelectedTable::ConfigSave, &rights)?;
        let active_rights = if include_eds
            && !rights.is_empty()
            && eds_files::table_field_removal_hint(&active, &effective(&active, &staged))?
        {
            // A retained Role may refer to an inline Field even when its own
            // body was not staged. Bind every declared body/absence to the
            // transaction guard, rather than selecting changed Rights alone.
            rights.clone()
        } else {
            crate::portable::active_role_body_names(
                &rights,
                &staged_rights,
                active_versions,
                staged_versions,
            )?
        };
        active.extend(read_named_rows(
            client,
            database,
            SelectedTable::Config,
            &active_rights,
        )?);
        staged.extend(staged_rights);
        crate::portable::validate_selected_role_bodies(
            &active,
            &staged,
            &rights,
            active_versions,
            staged_versions,
            profile,
        )?;
        active_names.extend(active_rights);
        selected.extend(rights);
    }
    if include_templates {
        attach_template_inputs(
            client,
            database,
            active_versions,
            staged_versions,
            profile,
            &mut active,
            &mut staged,
            &mut active_names,
            &mut selected,
            true,
            false,
        )?;
    }
    // Keep physical alias names/headers intact for CAS. Only the semantic
    // projection below renames them in memory.
    let history_rows = read_named_rows(client, database, SelectedTable::Config, history_names)?;
    let mut active_physical = Vec::new();
    if !history_rows.is_empty() {
        active_physical.extend(active.iter().cloned());
        active_physical.extend(history_rows.iter().cloned());
    }
    active_names.extend(history_names.iter().cloned());
    let params = read_named_rows(client, database, SelectedTable::Params, &selected_params)?;
    let mut guard = String::new();
    for (table, names, rows) in [
        (
            SelectedTable::Config,
            &active_names,
            if history_rows.is_empty() {
                &active
            } else {
                &active_physical
            },
        ),
        (SelectedTable::ConfigSave, &selected, &staged),
        (SelectedTable::Files, &selected_files, &files),
        (SelectedTable::Params, &selected_params, &params),
    ] {
        guard.push_str(&guard_named_rows(
            SelectedGuardScope::HelpInputs,
            table,
            names,
            rows,
        )?);
    }
    // This is the selected service input, not a complete configuration snapshot.
    let snapshot = ConfigurationSnapshot {
        active,
        staged,
        files,
        params,
        published_schema: vec![],
        schema_storage: vec![],
    };
    Ok(HelpInputs {
        snapshot,
        guard,
        typed_assets,
        history_rows,
    })
}

#[allow(clippy::too_many_arguments)]
fn attach_template_inputs(
    client: &dyn SqlClient,
    database: &str,
    active_versions: &VersionsRow,
    staged_versions: &VersionsRow,
    profile: BootstrapProfile,
    active: &mut Vec<StoredRow>,
    staged: &mut Vec<StoredRow>,
    active_names: &mut BTreeSet<String>,
    selected: &mut BTreeSet<String>,
    allow_changed: bool,
    has_dynamic_history: bool,
) -> Result<()> {
    let admission = crate::portable::templates::TemplateAdmission::new(
        profile,
        active_versions,
        staged_versions,
    )?;
    let names = admission.retained_body_names(active, staged)?;
    ensure!(
        names.is_disjoint(selected),
        "template/other selected asset route collision"
    );
    let staged_templates = read_named_rows(client, database, SelectedTable::ConfigSave, &names)?;
    let active_templates = admission.required_active_names(&names, &staged_templates);
    active.extend(read_named_rows(
        client,
        database,
        SelectedTable::Config,
        &active_templates,
    )?);
    staged.extend(staged_templates);
    admission.validate_selected(active, staged, &names, allow_changed, has_dynamic_history)?;
    active_names.extend(active_templates);
    selected.extend(names);
    Ok(())
}

/// Do not let an existing Template body escape the typed ordinary copy
/// proof through a mixed structural/owner/dynamic publication. Existing
/// measured new/removed owner logic remains separate.
pub(super) fn plan_nonordinary_template_guard(
    client: &dyn SqlClient,
    database: &str,
    active_versions: &VersionsRow,
    staged_versions: &VersionsRow,
    profile: BootstrapProfile,
    staged_metas: &[RowMeta],
    has_dynamic_history: bool,
) -> Result<String> {
    if !template_stage_possible(active_versions, staged_versions, staged_metas) {
        return Ok(String::new());
    }
    let mut selected = descriptor_names(active_versions, staged_versions)?;
    let mut active_names = selected.clone();
    let mut active = read_named_rows(client, database, SelectedTable::Config, &selected)?;
    let mut staged = read_named_rows(client, database, SelectedTable::ConfigSave, &selected)?;
    for (table, values, expected) in [
        ("Config", &active, active_versions),
        ("ConfigSave", &staged, staged_versions),
    ] {
        let map = logical_stored_row(table, values, configuration_rows::VERSIONS)?
            .context("selected template versions missing")?;
        ensure!(
            &parse_versions_plain(&inflate_complete_row(&map)?)? == expected,
            "{table} versions changed during template planning"
        );
    }
    attach_template_inputs(
        client,
        database,
        active_versions,
        staged_versions,
        profile,
        &mut active,
        &mut staged,
        &mut active_names,
        &mut selected,
        false,
        has_dynamic_history,
    )?;
    let mut guard = guard_named_rows(
        SelectedGuardScope::Template,
        SelectedTable::Config,
        &active_names,
        &active,
    )?;
    guard.push_str(&guard_named_rows(
        SelectedGuardScope::Template,
        SelectedTable::ConfigSave,
        &selected,
        &staged,
    )?);
    Ok(guard)
}

fn template_stage_possible(
    active_versions: &VersionsRow,
    staged_versions: &VersionsRow,
    staged_metas: &[RowMeta],
) -> bool {
    use crate::portable::templates::copy_body_suffix;
    use ibcmd_compiler_families::compiler::bodies::style::Layout as StyleLayout;
    use ibcmd_restructure::service_cache::{COMMON_TEMPLATE_KIND, TEMPLATE_KIND};
    let possible = |name: &str| matches!(classify_name(name),RowName::Body{suffix,..} if [copy_body_suffix(COMMON_TEMPLATE_KIND),copy_body_suffix(TEMPLATE_KIND),copy_body_suffix(StyleLayout::KIND)].contains(&Some(suffix)));
    let old_versions = active_versions
        .entries
        .iter()
        .map(|(name, id)| (name.to_ascii_lowercase(), *id))
        .collect::<BTreeMap<_, _>>();
    staged_metas.iter().any(|r| possible(&r.name))
        || staged_versions.entries.iter().any(|(name, id)| {
            possible(name) && old_versions.get(&name.to_ascii_lowercase()) != Some(id)
        })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn plan(
    client: &dyn SqlClient,
    database: &str,
    active_versions: &VersionsRow,
    staged_versions: &VersionsRow,
    profile: BootstrapProfile,
    params_rewrites: &mut Vec<ParamsRewrite>,
    scope: Option<OrdinaryScope<'_>>,
    staged_metas: &[RowMeta],
) -> Result<HelpPublication> {
    let HelpInputs {
        snapshot,
        guard,
        typed_assets,
        ..
    } = read_inputs(
        client,
        database,
        active_versions,
        staged_versions,
        profile,
        InputSelection {
            params: epoch_names(),
            include_mobile: false,
            include_eds: true,
            // The complete source-bound role projection also binds every
            // optional Rights body, including additions/removals. The
            // narrower selected retained-role reader cannot represent them.
            include_role_rights: !matches!(&scope, Some(OrdinaryScope::RegistryLeaf(proof)) if proof.role_lifecycle),
            // The complete root resource lifecycle projection already validates
            // selected body rows, including new and removed resource bodies.
            include_templates: !matches!(&scope, Some(OrdinaryScope::RegistryLeaf(proof)) if proof.resource_lifecycle)
                && template_stage_possible(active_versions, staged_versions, staged_metas),
            history_names: &BTreeSet::new(),
        },
    )?;
    let mut publication = HelpPublication {
        guard,
        ..HelpPublication::default()
    };
    let mut registry_projection = None;
    let mut root_cache_projection = Vec::new();
    let mut form_owners = None;
    match scope {
        Some(OrdinaryScope::Help(scope)) => admit_scope(
            &scope,
            &snapshot,
            &typed_assets,
            active_versions,
            staged_versions,
        )?,
        Some(OrdinaryScope::Eds(scope)) => {
            super::existing_eds::admit(&scope, &snapshot, active_versions, staged_versions)?
        }
        Some(OrdinaryScope::RegistryLeaf(scope)) => {
            publication.guard.push_str(&scope.guard);
            registry_projection = Some(scope.registry_for_epoch(&snapshot.params)?);
            root_cache_projection = scope.cache_rows_for_epoch(&snapshot.params)?;
            form_owners = Some(&scope.owned_form_owners);
        }
        None => {}
    }
    let mut logical_params = BTreeMap::new();
    for rewrite in params_rewrites.iter() {
        logical_params.insert(rewrite.file_name.to_ascii_lowercase(), &rewrite.new_bytes);
    }
    let before_help =
        if let Some(bytes) = logical_params.get(&rows::HELP_PROPS.to_ascii_lowercase()) {
            Some((*bytes).clone())
        } else {
            logical_stored_row("Params", &snapshot.params, rows::HELP_PROPS)?
        };
    let owned_help_projection = root_cache_projection
        .iter()
        .position(|row| row.name == rows::HELP_PROPS)
        .map(|index| root_cache_projection.remove(index));
    if owned_help_projection.is_some() {
        ensure!(
            !logical_params.contains_key(&rows::HELP_PROPS.to_ascii_lowercase()),
            "root leaf HelpProps cannot mix an independent property rewrite"
        );
    }
    let owned_help = owned_help_projection.map(|service| service.bytes);
    let changed_help = help_props::reconcile(
        &effective(&snapshot.active, &snapshot.staged),
        staged_versions,
        profile,
        owned_help.clone().or(before_help),
    )?
    .or(owned_help);
    let eds = eds_files::plan(
        &snapshot.active,
        &effective(&snapshot.active, &snapshot.staged),
        &snapshot.files,
        &snapshot.params,
        active_versions,
        staged_versions,
        profile,
        form_owners,
    )?;
    publication.eds_service_reconciled = !eds.files.is_empty();
    let mut typed_projection = eds.params;
    if let Some(registry) = registry_projection {
        ensure!(
            typed_projection.is_empty() && eds.files.is_empty(),
            "retained root leaf cannot mix a distinct EDS service projection"
        );
        typed_projection.push(registry);
        typed_projection.extend(root_cache_projection);
    }
    // Native ordinary publications recreate every known SI cache header,
    // including unchanged payloads; siVersions only renews Modified.
    publication
        .rewrites
        .extend(compose_cache_epoch_with_projection(
            &snapshot.params,
            params_rewrites,
            changed_help,
            typed_projection,
        )?);
    for service in
        help_search::plan_master_invalidation(&snapshot, active_versions, staged_versions, profile)?
    {
        publication.rewrites.push(LogicalServiceRewrite::new(
            LogicalServiceTable::Files,
            source_parts("Files", &snapshot.files, &service.name)?,
            service.bytes,
            false,
        )?);
    }
    for service in eds.files {
        publication.rewrites.push(LogicalServiceRewrite::new(
            LogicalServiceTable::Files,
            service.before,
            service.bytes,
            service.set_creation,
        )?);
    }
    publication.master_reconciled = true;
    Ok(publication)
}

/// Dynamic publication preserves the ordinary HelpProps and publishes an
/// effective service alias; master files, in contrast, receive new physical
/// headers in place. The same owner/codec/index semantics are shared with
/// exclusive publication, and all selected physical inputs are bound.
pub(super) struct DynamicHelpPublication {
    pub(super) guard: String,
    pub(super) service_rewrites: Vec<LogicalServiceRewrite>,
    pub(super) help_payload: Option<Vec<u8>>,
    pub(super) mobile_before: Vec<u8>,
    pub(super) bound_markers: Option<Vec<super::recovery::BoundSpecialRow>>,
}

/// All past generations are admitted as one exact semantic history, never as
/// independent aliases whose names merely resemble a supported Help route.
pub(super) struct HistoryAdmission<'a> {
    pub(super) history: &'a DynamicHistory,
    pub(super) config_inventory: &'a [RowMeta],
    pub(super) effective_versions: Option<&'a VersionsRow>,
    pub(super) staged_versions: &'a VersionsRow,
    pub(super) profile: BootstrapProfile,
    pub(super) body_name: &'a str,
}

struct HistoryInputs {
    snapshot: ConfigurationSnapshot,
    guard: String,
    history_rows: Vec<StoredRow>,
    folded_base: Vec<StoredRow>,
    projected: VersionsRow,
    help_payload: Vec<u8>,
}

fn read_projected_history(
    client: &dyn SqlClient,
    database: &str,
    scope: &HistoryAdmission<'_>,
    selected_params: BTreeSet<String>,
) -> Result<HistoryInputs> {
    let ordinary_rows = read_named_rows(
        client,
        database,
        SelectedTable::Config,
        &BTreeSet::from([configuration_rows::VERSIONS.to_owned()]),
    )?;
    let ordinary = parse_versions_plain(&inflate_complete_row(
        &logical_stored_row("Config", &ordinary_rows, configuration_rows::VERSIONS)?
            .context("ordinary versions missing")?,
    )?)?;
    let history_names = scope
        .config_inventory
        .iter()
        .map(|r| r.name.clone())
        .collect();
    let HelpInputs {
        mut snapshot,
        guard,
        typed_assets,
        history_rows,
    } = read_inputs(
        client,
        database,
        &ordinary,
        scope.staged_versions,
        scope.profile,
        InputSelection {
            params: selected_params,
            include_mobile: true,
            include_eds: false,
            include_role_rights: false,
            include_templates: false,
            history_names: &history_names,
        },
    )?;
    ensure!(
        typed_assets.contains(&scope.body_name.to_ascii_lowercase()),
        "continued Help body does not belong to the exact owner graph"
    );
    let mut ordinary_owners: BTreeSet<_> =
        history_steps(scope.history, &history_rows, &typed_assets)?
            .into_iter()
            .flat_map(|step| [step.owner, step.body])
            .collect();
    ordinary_owners.extend(snapshot.staged.iter().map(|r| r.name.to_ascii_lowercase()));
    let folded_base: Vec<_> = snapshot
        .active
        .iter()
        .filter(|r| ordinary_owners.contains(&r.name.to_ascii_lowercase()))
        .cloned()
        .collect();
    ensure!(
        folded_base.len() == ordinary_owners.len()
            && folded_base
                .iter()
                .all(|r| r.part == 0 && r.attributes == 0 && r.data_size == r.bytes.len() as u64),
        "unmeasured retained ordinary Help history preimage"
    );
    let (projected, before_props) = project_history(
        &mut snapshot,
        scope.history,
        &history_rows,
        &typed_assets,
        &ordinary,
        scope.profile,
    )?;
    ensure!(
        scope
            .effective_versions
            .is_none_or(|expected| &projected == expected),
        "effective Help history changed during planning"
    );
    ensure!(
        admit_pair(
            &snapshot,
            &projected,
            scope.staged_versions,
            &typed_assets,
            false
        )?
        .eq_ignore_ascii_case(scope.body_name),
        "continued Help body does not match the admitted typed pair"
    );
    let help_payload = help_props::reconcile(
        &effective(&snapshot.active, &snapshot.staged),
        scope.staged_versions,
        scope.profile,
        Some(before_props.clone()),
    )?
    .unwrap_or(before_props);
    Ok(HistoryInputs {
        snapshot,
        guard,
        history_rows,
        folded_base,
        projected,
        help_payload,
    })
}

fn history_master_rewrites(
    snapshot: &ConfigurationSnapshot,
    projected: &VersionsRow,
    staged: &VersionsRow,
    profile: BootstrapProfile,
    renew_creation: bool,
) -> Result<Vec<LogicalServiceRewrite>> {
    // Subsequent warm dynamic generations renew Modified in all the
    // master streams, including unchanged payloads, while preserving Creation.
    let mut master: BTreeMap<_, _> =
        help_search::plan_master_invalidation(snapshot, projected, staged, profile)?
            .into_iter()
            .map(|row| (row.name, row.bytes))
            .collect();
    let measured_master = help_search::master_file_names(&snapshot.active, profile)?;
    ensure!(
        !measured_master.is_empty(),
        "dynamic continuation lacks native master stream closure"
    );
    let mut service_rewrites = Vec::new();
    for name in measured_master {
        let before = source_parts("Files", &snapshot.files, &name)?;
        let next = match master.remove(&name) {
            Some(bytes) => bytes,
            None => {
                logical_stored_row("Files", &before, &name)?.context("master preimage missing")?
            }
        };
        service_rewrites.push(LogicalServiceRewrite::new(
            LogicalServiceTable::Files,
            before,
            next,
            renew_creation,
        )?);
    }
    ensure!(master.is_empty(), "unmeasured master stream rewrite");
    Ok(service_rewrites)
}

fn history_mobile_rewrite(
    snapshot: &ConfigurationSnapshot,
) -> Result<(LogicalServiceRewrite, Vec<u8>)> {
    let mobile_parts = source_parts("Files", &snapshot.files, MOBILE_VERSIONS)?;
    ensure!(
        mobile_parts.len() == 1,
        "continued dynamic Help requires the native single-part mobile ring"
    );
    let mobile_before = logical_stored_row("Files", &mobile_parts, MOBILE_VERSIONS)?
        .context("dynamic mobile ring missing")?;
    let mobile_next =
        super::versions::mobile_versions_prepend(&mobile_before, uuid::Uuid::new_v4())?;
    let rewrite =
        LogicalServiceRewrite::new(LogicalServiceTable::Files, mobile_parts, mobile_next, true)?;
    Ok((rewrite, mobile_before))
}

pub(super) fn plan_continuation(
    client: &dyn SqlClient,
    database: &str,
    scope: HistoryAdmission<'_>,
) -> Result<DynamicHelpPublication> {
    let mut selected_params =
        BTreeSet::from([rows::HELP_PROPS.to_owned(), DYNAMIC_MARKER.to_owned()]);
    for generation in &scope.history.generations {
        selected_params.insert(help_props_alias(*generation)?);
    }
    let HistoryInputs {
        snapshot,
        guard,
        history_rows,
        projected,
        help_payload,
        ..
    } = read_projected_history(client, database, &scope, selected_params)?;
    let mut service_rewrites = history_master_rewrites(
        &snapshot,
        &projected,
        scope.staged_versions,
        scope.profile,
        false,
    )?;
    let (mobile_rewrite, mobile_before) = history_mobile_rewrite(&snapshot)?;
    service_rewrites.push(mobile_rewrite);
    let markers = bound_history_markers(&snapshot, &history_rows)?;
    let bound_markers = Some(vec![
        super::recovery::BoundSpecialRow::new(SelectedTable::Config, markers.config.clone())?,
        super::recovery::BoundSpecialRow::new(SelectedTable::Params, markers.params.clone())?,
    ]);
    Ok(DynamicHelpPublication {
        guard,
        service_rewrites,
        help_payload: Some(help_payload),
        mobile_before,
        bound_markers,
    })
}

/// Cheap stage shape only, before any permission to fold. Owner kind and
/// every physical preimage are established by the shared history planner.
pub(super) fn paired_fold_body<'a>(
    staged: &'a [RowMeta],
    active: &HashMap<(String, i32), RowMeta>,
) -> Option<&'a str> {
    if staged.len() != 5 {
        return None;
    }
    let mut bodies = staged.iter().filter_map(|r| {
        let RowName::Body { owner, .. } = classify_name(&r.name) else {
            return None;
        };
        Some((owner, r.name.as_str()))
    });
    let (owner, body) = bodies.next()?;
    if bodies.next().is_some() {
        return None;
    }
    let expected = BTreeSet::from([
        owner.to_ascii_lowercase(),
        body.to_ascii_lowercase(),
        configuration_rows::ROOT.to_owned(),
        configuration_rows::VERSION.to_owned(),
        configuration_rows::VERSIONS.to_owned(),
    ]);
    let actual = staged
        .iter()
        .map(|r| r.name.to_ascii_lowercase())
        .collect::<BTreeSet<_>>();
    if actual != expected
        || !staged.iter().all(|r| {
            r.part == 0
                && r.attributes == 0
                && r.data_size == r.byte_len
                && active.get(&r.key()).is_some_and(|old| {
                    old.part == 0
                        && old.attributes == 0
                        && old.data_size == old.byte_len
                        && (!(r.name.eq_ignore_ascii_case(configuration_rows::ROOT)
                            || r.name.eq_ignore_ascii_case(configuration_rows::VERSION))
                            || (old.sha256 == r.sha256 && old.data_size == r.data_size))
                })
        })
    {
        return None;
    }
    Some(body)
}

pub(super) fn plan_fold(
    client: &dyn SqlClient,
    database: &str,
    scope: HistoryAdmission<'_>,
    params_rewrites: &mut Vec<ParamsRewrite>,
) -> Result<HelpPublication> {
    ensure!(
        params_rewrites.is_empty(),
        "typed Help fold cannot mix registry rewrites"
    );
    let db = super::model::quote_ident(database)?;
    // Before reading any alias bodies, re-bind the independently bounded
    // Config and complete Params inventory, including absence of unknown rows.
    let config = dynamic_overlay::inventory(client, &db)?;
    ensure!(
        config == scope.config_inventory,
        "Config history changed during typed fold planning"
    );
    let generations: Vec<_> = scope
        .history
        .generations
        .iter()
        .map(ToString::to_string)
        .collect();
    let params = dynamic_overlay::continued_help_inventory(client, &db, &generations)?;
    let mut selected = params
        .iter()
        .map(|r| r.name.clone())
        .collect::<BTreeSet<_>>();
    selected.insert(DYNAMIC_MARKER.to_owned());
    let HistoryInputs {
        snapshot,
        mut guard,
        history_rows,
        folded_base,
        projected,
        help_payload,
    } = read_projected_history(client, database, &scope, selected)?;
    guard.push_str(&dynamic_overlay::guard(
        "Config",
        dynamic_overlay::CONFIG_FILTER,
        &config,
    ));
    guard.push_str(&dynamic_overlay::guard(
        "Params",
        dynamic_overlay::PARAMS_FILTER,
        &params,
    ));
    // The native exclusive fold normalizes every ordinary cache and renews
    // both master stream headers, with the latest effective HelpProps.
    let mut rewrites = compose_cache_epoch(&snapshot.params, params_rewrites, Some(help_payload))?;
    rewrites.extend(history_master_rewrites(
        &snapshot,
        &projected,
        scope.staged_versions,
        scope.profile,
        true,
    )?);
    let (mobile, mobile_before) = history_mobile_rewrite(&snapshot)?;
    rewrites.push(mobile);
    let fold_aliases: Vec<_> = params
        .iter()
        .filter(|r| r.name.to_ascii_lowercase().contains(DYNAMIC_UPDATE_INFIX))
        .map(|r| r.name.clone())
        .collect();
    // Save every physical alias and marker that will disappear. Also save
    // ordinary rows overwritten by prior aliases but not named by this
    // ConfigSave stage: the legacy replacement table cannot recover them.
    let mut bound = Vec::new();
    for row in history_rows.into_iter().chain(folded_base) {
        bound.push(super::recovery::BoundSpecialRow::new(
            SelectedTable::Config,
            row,
        )?);
    }
    for row in snapshot.params.into_iter().filter(|r| {
        r.name.eq_ignore_ascii_case(DYNAMIC_MARKER)
            || r.name.to_ascii_lowercase().contains(DYNAMIC_UPDATE_INFIX)
    }) {
        bound.push(super::recovery::BoundSpecialRow::new(
            SelectedTable::Params,
            row,
        )?);
    }
    Ok(HelpPublication {
        guard,
        rewrites,
        master_reconciled: true,
        eds_service_reconciled: false,
        fold_aliases,
        bound_special_rows: Some(bound),
        mobile_before: Some(mobile_before),
    })
}

pub(super) fn plan_first_dynamic(
    client: &dyn SqlClient,
    database: &str,
    active_versions: &VersionsRow,
    staged_versions: &VersionsRow,
    profile: BootstrapProfile,
    body_name: &str,
) -> Result<DynamicHelpPublication> {
    require_changed_help_version(active_versions, staged_versions, body_name)?;
    let HelpInputs {
        snapshot,
        guard,
        typed_assets,
        ..
    } = read_inputs(
        client,
        database,
        active_versions,
        staged_versions,
        profile,
        InputSelection {
            params: BTreeSet::from([rows::HELP_PROPS.to_owned()]),
            include_mobile: true,
            include_eds: false,
            include_role_rights: false,
            include_templates: false,
            history_names: &BTreeSet::new(),
        },
    )?;
    ensure!(
        admit_pair(
            &snapshot,
            active_versions,
            staged_versions,
            &typed_assets,
            false
        )?
        .eq_ignore_ascii_case(body_name),
        "dynamic Help body does not belong to the exact root owner graph"
    );
    let before = logical_stored_row("Params", &snapshot.params, rows::HELP_PROPS)?
        .context("dynamic ordinary HelpProps missing")?;
    let help_payload = help_props::reconcile(
        &effective(&snapshot.active, &snapshot.staged),
        staged_versions,
        profile,
        Some(before),
    )?;
    let mut service_rewrites = Vec::new();
    let master = help_search::plan_master_invalidation(
        &snapshot,
        active_versions,
        staged_versions,
        profile,
    )?;
    let names = master
        .iter()
        .map(|s| s.name.clone())
        .collect::<BTreeSet<_>>();
    let measured_master = help_search::master_file_names(&snapshot.active, profile)?;
    ensure!(
        !names.is_empty() && names == measured_master,
        "first dynamic owner Help requires the complete measured master-stream invalidation"
    );
    for service in master {
        service_rewrites.push(LogicalServiceRewrite::new(
            LogicalServiceTable::Files,
            source_parts("Files", &snapshot.files, &service.name)?,
            service.bytes,
            true,
        )?);
    }
    // Bind the mobile ring's complete physical header too, not only its
    // legacy recovery payload, so stopped recovery can restore it exactly.
    let mobile_parts = source_parts("Files", &snapshot.files, MOBILE_VERSIONS)?;
    ensure!(
        mobile_parts.len() == 1,
        "first dynamic Help requires the native single-part mobile ring"
    );
    let mobile_before = logical_stored_row("Files", &mobile_parts, MOBILE_VERSIONS)?
        .context("dynamic mobile ring missing")?;
    let mobile_next =
        super::versions::mobile_versions_prepend(&mobile_before, uuid::Uuid::new_v4())?;
    service_rewrites.push(LogicalServiceRewrite::new(
        LogicalServiceTable::Files,
        mobile_parts,
        mobile_next,
        true,
    )?);
    Ok(DynamicHelpPublication {
        guard,
        service_rewrites,
        help_payload,
        mobile_before,
        bound_markers: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apply_check::ObjectChange;
    use crate::portable::dynamic_help::require_history_version_delta;
    use uuid::Uuid;

    #[test]
    fn history_admits_only_a_complete_typed_pair_in_every_declared_generation() {
        use crate::snapshot::StoredTimestamp;
        let owner = Uuid::from_u128(7).to_string();
        let body = format!("{owner}.1");
        let generation = Uuid::from_u128(8);
        let other_generation = Uuid::from_u128(9);
        let history = DynamicHistory {
            ordinary: Some(Uuid::from_u128(6)),
            generations: vec![generation, other_generation],
        };
        let assets = BTreeSet::from([body.clone()]);
        let timestamp = StoredTimestamp::SqlServer("4026-12-03T10:00:00".into());
        let row = |name| StoredRow {
            name,
            part: 0,
            creation: timestamp.clone(),
            modified: timestamp.clone(),
            attributes: 0,
            data_size: 1,
            bytes: vec![1],
        };
        let rows: Vec<_> = history
            .generations
            .iter()
            .flat_map(|g| {
                [
                    row(format!("{owner}_dynupdate_{g}")),
                    row(format!("{owner}_dynupdate_{g}.1")),
                    row(format!("versions_dynupdate_{g}")),
                ]
            })
            .collect();
        let plan = history_steps(&history, &rows, &assets).unwrap();
        assert_eq!(plan.len(), 2);
        assert_eq!(plan[1].generation, other_generation);
        assert_eq!(plan[1].body, body);
        assert!(history_steps(&history, &rows[..3], &assets).is_err());
        let mut wrong = rows.clone();
        wrong[1].name = format!("{owner}_dynupdate_{generation}.2");
        assert!(history_steps(&history, &wrong, &assets).is_err());
        wrong = rows.clone();
        wrong.push(row(format!(
            "{}_dynupdate_{generation}",
            Uuid::from_u128(20)
        )));
        assert!(history_steps(&history, &wrong, &assets).is_err());
        wrong = rows.clone();
        wrong[3].attributes = 1;
        assert!(history_steps(&history, &wrong, &assets).is_err());
    }

    #[test]
    fn history_requires_exact_retained_owner_delta_and_declared_generation() {
        let owner = Uuid::from_u128(100).to_string();
        let body = format!("{owner}.1");
        let unrelated = Uuid::from_u128(101).to_string();
        let generation = Uuid::from_u128(202);
        let previous = VersionsRow {
            generation: Uuid::from_u128(201),
            count: 4,
            entries: vec![
                (owner.clone(), Uuid::from_u128(300)),
                (body.clone(), Uuid::from_u128(301)),
                (unrelated.clone(), Uuid::from_u128(302)),
            ],
        };
        let mut next = previous.clone();
        next.generation = generation;
        next.entries[1].1 = Uuid::from_u128(304);
        assert!(require_history_version_delta(&previous, &next, &owner, &body, generation).is_ok());
        let mut mixed = next.clone();
        mixed.entries[2].1 = Uuid::from_u128(305);
        assert!(
            require_history_version_delta(&previous, &mixed, &owner, &body, generation).is_err(),
            "a retained Help alias must not change unrelated versions"
        );
        assert!(
            require_history_version_delta(&previous, &next, &owner, &body, previous.generation)
                .is_err()
        );
        mixed = next.clone();
        mixed.entries.pop();
        mixed.count -= 1;
        assert!(
            require_history_version_delta(&previous, &mixed, &owner, &body, generation).is_err()
        );
        mixed = next.clone();
        mixed
            .entries
            .push((owner.to_ascii_uppercase(), Uuid::from_u128(306)));
        mixed.count += 1;
        assert!(
            require_history_version_delta(&previous, &mixed, &owner, &body, generation).is_err()
        );
    }

    #[test]
    fn changed_help_requires_unique_nonnil_distinct_effective_versions_even_without_master_document()
     {
        let name = format!("{}.1", Uuid::from_u128(100));
        let make = |entries: Vec<(String, Uuid)>| VersionsRow {
            generation: Uuid::from_u128(1000),
            count: entries.len(),
            entries,
        };
        let old = make(vec![(name.clone(), Uuid::from_u128(200))]);
        let next = make(vec![(name.clone(), Uuid::from_u128(201))]);
        assert!(require_changed_help_version(&old, &next, &name).is_ok());
        assert!(
            require_changed_help_version(&old, &old, &name).is_err(),
            "changed physical Help must not reuse its version"
        );
        assert!(require_changed_help_version(&old, &make(vec![]), &name).is_err());
        assert!(require_changed_help_version(&make(vec![]), &next, &name).is_err());
        let nil = make(vec![(name.clone(), Uuid::nil())]);
        assert!(require_changed_help_version(&nil, &next, &name).is_err());
        assert!(require_changed_help_version(&old, &nil, &name).is_err());
        let duplicate = make(vec![
            (name.clone(), Uuid::from_u128(201)),
            (name.to_ascii_uppercase(), Uuid::from_u128(202)),
        ]);
        assert!(require_changed_help_version(&old, &duplicate, &name).is_err());
    }

    #[test]
    fn cache_epoch_composes_bound_registry_and_help_payloads_and_preserves_other_writes() {
        use crate::snapshot::StoredTimestamp;
        let ts = StoredTimestamp::SqlServer("4026-12-03T10:00:00".into());
        let row = |name: &str, bytes: Vec<u8>| StoredRow {
            name: name.into(),
            part: 0,
            creation: ts.clone(),
            modified: ts.clone(),
            attributes: 0,
            data_size: bytes.len() as u64,
            bytes,
        };
        let mut text = format!("\u{feff}{{0,{}", CACHE_ORDER.len());
        let mut params = Vec::new();
        for (i, name) in CACHE_ORDER.iter().enumerate() {
            text.push_str(&format!(",\"{name}\",{}", Uuid::from_u128(100 + i as u128)));
            params.push(row(name, vec![i as u8]));
        }
        text.push('}');
        params.push(row(SI_VERSIONS, text.clone().into_bytes()));
        let registry = params.iter().find(|r| r.name == rows::REGISTRY).unwrap();
        let update = ParamsRewrite {
            file_name: rows::REGISTRY.into(),
            old_data_size: registry.data_size as i64,
            old_sha256_hex: hex_upper(&Sha256::digest(&registry.bytes)),
            new_bytes: vec![42],
            set_creation: true,
        };
        let mut unrelated = update.clone();
        unrelated.file_name = "unrelated".into();
        let mut rewrites = vec![update.clone(), unrelated.clone()];
        let planned = compose_cache_epoch(&params, &mut rewrites, Some(vec![43])).unwrap();
        assert_eq!(rewrites.len(), 1);
        assert_eq!(rewrites[0].file_name, unrelated.file_name);
        assert_eq!(planned.len(), CACHE_ORDER.len() + 1);
        for p in &planned {
            let name = p.before[0].name.as_str();
            assert_eq!(
                p.before[0],
                *params.iter().find(|r| r.name == name).unwrap()
            );
            assert_eq!(p.set_creation, name != SI_VERSIONS);
            match name {
                rows::REGISTRY => assert_eq!(p.new_bytes, [42]),
                rows::HELP_PROPS => assert_eq!(p.new_bytes, [43]),
                SI_VERSIONS => {
                    assert!(si::validate_cache_versions(&p.new_bytes).is_ok());
                    assert_ne!(p.new_bytes, text.as_bytes());
                }
                _ => assert_eq!(p.new_bytes, p.before[0].bytes),
            }
        }
        let typed = || {
            vec![
                ServiceRow {
                    name: rows::REGISTRY.into(),
                    bytes: vec![54],
                },
                ServiceRow {
                    name: rows::XDTO.into(),
                    bytes: vec![55],
                },
                ServiceRow {
                    name: ibcmd_restructure::service_cache::CACHE_CF8B5E0F.into(),
                    bytes: vec![56],
                },
            ]
        };
        let projected =
            compose_cache_epoch_with_projection(&params, &mut Vec::new(), None, typed()).unwrap();
        for (name, bytes) in [
            (rows::REGISTRY, vec![54]),
            (rows::XDTO, vec![55]),
            (ibcmd_restructure::service_cache::CACHE_CF8B5E0F, vec![56]),
        ] {
            let rewrite = projected.iter().find(|r| r.before[0].name == name).unwrap();
            assert_eq!(rewrite.new_bytes, bytes);
            assert_eq!(
                rewrite.before[0],
                *params.iter().find(|r| r.name == name).unwrap()
            );
            assert!(rewrite.set_creation);
        }
        assert!(
            compose_cache_epoch_with_projection(&params, &mut vec![update.clone()], None, typed())
                .is_err()
        );
        let mut duplicate = typed();
        duplicate.push(ServiceRow {
            name: ibcmd_restructure::service_cache::CACHE_CF8B5E0F.into(),
            bytes: vec![99],
        });
        assert!(
            compose_cache_epoch_with_projection(&params, &mut Vec::new(), None, duplicate).is_err()
        );
        assert!(
            compose_cache_epoch_with_projection(
                &params,
                &mut Vec::new(),
                None,
                vec![ServiceRow {
                    name: "unknown.si".into(),
                    bytes: vec![99]
                }]
            )
            .is_err()
        );
        let mut bad = update;
        bad.old_sha256_hex = "bad".into();
        assert!(compose_cache_epoch(&params, &mut vec![bad], None).is_err());
    }

    fn row(name: &str) -> RowMeta {
        RowMeta {
            name: name.into(),
            part: 0,
            attributes: 0,
            data_size: 10,
            byte_len: 10,
            creation: String::new(),
            modified: String::new(),
            sha256: "old".into(),
        }
    }

    #[test]
    fn exact_help_admission_binds_retained_typed_owner_body_and_version_delta() {
        let owner = Uuid::from_u128(10).to_string();
        let asset = format!("{owner}.1");
        let unrelated = Uuid::from_u128(20).to_string();
        let assets = BTreeSet::from([asset.clone()]);
        let old = VersionsRow {
            generation: Uuid::from_u128(29),
            count: 3,
            entries: [&owner, &asset, &unrelated]
                .into_iter()
                .enumerate()
                .map(|(i, name)| (name.clone(), Uuid::from_u128(30 + i as u128)))
                .collect(),
        };
        let mut new = old.clone();
        new.entries[1].1 = Uuid::from_u128(40);
        let mut staged = vec![row(&owner), row(&asset)];
        let active: HashMap<_, _> = staged.iter().map(|r| (r.key(), r.clone())).collect();
        let check = Verdict::new("rows");
        staged[1].sha256 = "new".into();
        let admit = |check: &Verdict, staged: &[RowMeta], new: &VersionsRow| {
            admit_inventory(
                &ScopedAdmission {
                    check,
                    staged,
                    active: &active,
                },
                &assets,
                &old,
                new,
            )
        };
        assert_eq!(admit(&check, &staged, &new).unwrap(), assets);
        // A body without its paired owner, a foreign body, an unrelated
        // version delta, and a changed descriptor without a verdict all fail.
        assert!(admit(&check, &staged[1..], &new).is_err());
        let mut bad = staged.clone();
        bad[1].name = format!("{owner}.0");
        assert!(admit(&check, &bad, &new).is_err());
        let mut bad = new.clone();
        bad.entries[2].1 = Uuid::from_u128(41);
        assert!(admit(&check, &staged, &bad).is_err());
        let mut display = staged.clone();
        display[0].sha256 = "new".into();
        display[1].sha256 = "old".into();
        assert!(admit(&check, &display, &new).is_err());
        let mut display_check = check.clone();
        display_check.objects.push(ObjectChange {
            object: "typed owner".into(),
            id: owner.clone(),
            file_name: owner,
            kind: ibcmd_restructure::service_cache::CATALOG_KIND.into(),
            op: ObjectOp::Changed,
            class: None,
            changes: 1,
        });
        assert_eq!(admit(&display_check, &display, &new).unwrap(), assets);
        display_check.incomplete = true;
        assert!(admit(&display_check, &display, &new).is_err());
    }
}
