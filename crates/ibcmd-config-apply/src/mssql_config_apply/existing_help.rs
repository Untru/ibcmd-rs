//! Typed existing Help cache publication on an ordinary exclusive stage.
//! Fetch only descriptor and Help preimages plus the exact service streams;
//! the exclusive executor compares them under its existing table locks.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    service_cache::{HELP_SEARCH_FILE_PREFIXES, SI_VERSIONS, configuration_rows, rows},
};
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;
use uuid::Uuid;

use super::{
    model::{RowName, classify_name, hex_upper},
    si,
    sqlgen::{LogicalServiceRewrite, LogicalServiceTable, ParamsRewrite},
    versions::{VersionsRow, parse_versions_plain},
};
use crate::{
    portable::{help_props, help_search},
    snapshot::{
        ConfigurationSnapshot, StoredRow, logical_stored_row,
        mssql::{SelectedTable, guard_named_rows, read_named_rows},
    },
    sql::SqlClient,
};
use sha2::{Digest, Sha256};

#[derive(Default)]
pub(super) struct HelpPublication {
    pub(super) guard: String,
    pub(super) rewrites: Vec<LogicalServiceRewrite>,
}

fn descriptor_names(active: &VersionsRow, staged: &VersionsRow) -> Result<BTreeSet<String>> {
    let mut names = BTreeSet::from([
        configuration_rows::ROOT.to_owned(),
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

fn effective(active: &[StoredRow], staged: &[StoredRow]) -> Vec<StoredRow> {
    let replaced: BTreeSet<_> = staged.iter().map(|r| r.name.to_lowercase()).collect();
    active
        .iter()
        .filter(|r| !replaced.contains(&r.name.to_lowercase()))
        .chain(staged)
        .cloned()
        .collect()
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

/// Compose the renewed service version with registry/search-info edits of the
/// same stage, preserving the original physical CAS preimage.
fn renew_help_props_version(
    params: &[StoredRow],
    rewrites: &mut Vec<ParamsRewrite>,
) -> Result<LogicalServiceRewrite> {
    let previous = source_parts("Params", params, SI_VERSIONS)?;
    let packed =
        logical_stored_row("Params", &previous, SI_VERSIONS)?.context("missing siVersions")?;
    let base = if let Some(at) = rewrites
        .iter()
        .position(|r| r.file_name.eq_ignore_ascii_case(SI_VERSIONS))
    {
        let existing = rewrites.remove(at);
        ensure!(
            previous.len() == 1
                && existing.old_data_size == i64::try_from(previous[0].data_size)?
                && existing
                    .old_sha256_hex
                    .eq_ignore_ascii_case(&hex_upper(&Sha256::digest(&packed))),
            "siVersions Help preimage differs from composed plan"
        );
        existing.new_bytes
    } else {
        packed
    };
    LogicalServiceRewrite::new(
        LogicalServiceTable::Params,
        previous,
        si::set_si_version(&base, rows::HELP_PROPS, Uuid::new_v4())?,
        false,
    )
}

pub(super) fn plan(
    client: &dyn SqlClient,
    database: &str,
    active_versions: &VersionsRow,
    staged_versions: &VersionsRow,
    profile: BootstrapProfile,
    params_rewrites: &mut Vec<ParamsRewrite>,
) -> Result<HelpPublication> {
    let mut selected = descriptor_names(active_versions, staged_versions)?;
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
    let selected_files = help_search::master_file_names(&active, profile)?;
    let files = read_named_rows(client, database, SelectedTable::Files, &selected_files)?;
    let mut assets = help_props::asset_names(&effective(&active, &staged))?;
    let refresh_help_props = !assets.is_empty();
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
    let selected_params = BTreeSet::from([rows::HELP_PROPS.to_owned(), SI_VERSIONS.to_owned()]);
    let params = read_named_rows(client, database, SelectedTable::Params, &selected_params)?;
    let mut publication = HelpPublication::default();
    for (table, names, rows) in [
        (SelectedTable::Config, &selected, &active),
        (SelectedTable::ConfigSave, &selected, &staged),
        (SelectedTable::Files, &selected_files, &files),
        (SelectedTable::Params, &selected_params, &params),
    ] {
        publication
            .guard
            .push_str(&guard_named_rows(table, names, rows)?);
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
    let changed_help = help_props::reconcile(
        &effective(&snapshot.active, &snapshot.staged),
        staged_versions,
        profile,
        before_help.clone(),
    )?;
    // Native MSSQL publishes HelpProps afresh (new Creation/Modified and
    // service version) even when the content is identical, on all six
    // measured selected phases and the separate no-help Catalog control.
    if refresh_help_props {
        let help = changed_help
            .or(before_help)
            .context("effective HelpProps missing")?;
        let before = source_parts("Params", &snapshot.params, rows::HELP_PROPS)?;
        if let Some(prior) = params_rewrites
            .iter()
            .find(|r| r.file_name.eq_ignore_ascii_case(rows::HELP_PROPS))
        {
            let packed = logical_stored_row("Params", &before, rows::HELP_PROPS)?
                .context("previous HelpProps missing")?;
            ensure!(
                before.len() == 1
                    && prior.old_data_size == i64::try_from(before[0].data_size)?
                    && prior
                        .old_sha256_hex
                        .eq_ignore_ascii_case(&hex_upper(&Sha256::digest(&packed))),
                "HelpProps preimage differs from composed plan"
            );
        }
        params_rewrites.retain(|r| !r.file_name.eq_ignore_ascii_case(rows::HELP_PROPS));
        publication.rewrites.push(LogicalServiceRewrite::new(
            LogicalServiceTable::Params,
            before,
            help,
            true,
        )?);
        publication
            .rewrites
            .push(renew_help_props_version(&snapshot.params, params_rewrites)?);
    }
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
    Ok(publication)
}
