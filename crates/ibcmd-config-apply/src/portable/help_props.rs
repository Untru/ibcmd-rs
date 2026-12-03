//! Existing owner HelpProps page references derived from the effective source.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result};
use ibcmd_compiler_families::compiler::families::assets::{
    SourceAssetRegistry, SourceAssetRole, has_help_language_page,
};
use ibcmd_metadata_model::metadata_model::{
    brace::{NIL_UUID, parse_row_strict},
    root::export::configuration_service_facts,
};
use ibcmd_restructure::{
    configuration_service::{inflate_complete_row, parse_root_plain},
    names::deflate,
    service_cache::{CATALOG_KIND, DOCUMENT_KIND, SI_VERSIONS, configuration_rows, rows},
};
use ibcmd_restructure_engine::restructure::{
    bootstrap::{BootstrapProfile, configuration_language_codes},
    caches::help_props::HelpProps,
};
use uuid::Uuid;

use super::check::Rows;
use crate::{
    mssql_config_apply::{si, versions::VersionsRow},
    snapshot::{ConfigurationSnapshot, StoredTimestamp},
};

pub(super) fn publish(
    output: &mut ConfigurationSnapshot,
    effective: &VersionsRow,
    profile: BootstrapProfile,
    now: &StoredTimestamp,
) -> Result<()> {
    let config = Rows::new(&output.active);
    let root = parse_root_plain(&inflate_complete_row(
        &config
            .stored(configuration_rows::ROOT)
            .context("effective root missing")?,
    )?)?;
    let facts = configuration_service_facts(&parse_row_strict(&inflate_complete_row(
        &config
            .stored(&root.configuration_uuid)
            .context("effective root descriptor missing")?,
    )?)?)?;
    let owners = facts
        .children
        .iter()
        .filter(|(kind, _)| matches!(kind.as_str(), CATALOG_KIND | DOCUMENT_KIND))
        .collect::<Vec<_>>();
    if owners.is_empty() || facts.default_language_uuid == NIL_UUID {
        return Ok(());
    }
    let languages = configuration_language_codes(&facts, profile, |name| {
        config
            .stored(name)
            .context("effective language descriptor missing")
    })?;
    let language = languages
        .get(&facts.default_language_uuid)
        .context("effective default language missing")?;
    let versions = effective
        .entries
        .iter()
        .map(|(name, _)| name.to_ascii_lowercase())
        .collect::<BTreeSet<_>>();
    let mut desired = BTreeMap::new();
    for (kind, ids) in owners {
        let route = SourceAssetRegistry
            .route(kind, SourceAssetRole::Help)
            .context("Catalog/Document Help route missing")?;
        for id in ids {
            let name = format!("{id}{}", route.suffix());
            let present = if versions.contains(&name.to_ascii_lowercase()) {
                has_help_language_page(
                    &inflate_complete_row(
                        &config
                            .stored(&name)
                            .context("effective Help body missing")?,
                    )?,
                    language,
                )?
            } else {
                false
            };
            desired.insert(id.to_ascii_lowercase(), present);
        }
    }
    let params = Rows::new(&output.params);
    let mut help = HelpProps::parse(&inflate_complete_row(
        &params
            .stored(rows::HELP_PROPS)
            .context("HelpProps missing")?,
    )?)?;
    if !help.reconcile_catalog_document_help(&desired)? {
        return Ok(());
    }
    let versions = si::set_si_version(
        &params
            .stored(SI_VERSIONS)
            .context("service version map missing")?,
        rows::HELP_PROPS,
        Uuid::new_v4(),
    )?;
    super::structural::replace(
        &mut output.params,
        rows::HELP_PROPS,
        &deflate(&help.render())?,
        true,
        now,
    )?;
    super::structural::replace(&mut output.params, SI_VERSIONS, &versions, false, now)
}
