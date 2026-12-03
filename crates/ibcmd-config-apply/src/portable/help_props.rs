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
    snapshot::{ConfigurationSnapshot, StoredRow, StoredTimestamp},
};

pub(super) fn configuration_facts(
    config: &Rows<'_>,
) -> Result<ibcmd_metadata_model::metadata_model::root::export::ConfigurationServiceFacts> {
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
    anyhow::ensure!(
        facts.uuid.eq_ignore_ascii_case(&root.configuration_uuid),
        "HelpProps root identity differs from descriptor"
    );
    Ok(facts)
}

fn owner_assets(
    facts: &ibcmd_metadata_model::metadata_model::root::export::ConfigurationServiceFacts,
) -> Result<BTreeMap<String, String>> {
    let mut assets = BTreeMap::new();
    for (kind, ids) in facts
        .children
        .iter()
        .filter(|(kind, _)| matches!(kind.as_str(), CATALOG_KIND | DOCUMENT_KIND))
    {
        let route = SourceAssetRegistry
            .route(kind, SourceAssetRole::Help)
            .context("Catalog/Document Help route missing")?;
        for id in ids {
            anyhow::ensure!(
                assets
                    .insert(id.to_ascii_lowercase(), format!("{id}{}", route.suffix()))
                    .is_none(),
                "duplicate effective HelpProps owner"
            );
        }
    }
    Ok(assets)
}

/// Exact asset names needed before evaluating HelpProps. This lets SQL
/// evaluate the same typed source without transferring unrelated module or
/// form bodies.
pub(crate) fn asset_names(config: &[StoredRow]) -> Result<BTreeSet<String>> {
    let facts = configuration_facts(&Rows::new(config))?;
    if facts.default_language_uuid == NIL_UUID {
        return Ok(BTreeSet::new());
    }
    Ok(owner_assets(&facts)?.into_values().collect())
}

pub(crate) fn reconcile(
    config: &[StoredRow],
    effective: &VersionsRow,
    profile: BootstrapProfile,
    before: Option<Vec<u8>>,
) -> Result<Option<Vec<u8>>> {
    let config = Rows::new(config);
    let facts = configuration_facts(&config)?;
    let assets = owner_assets(&facts)?;
    if assets.is_empty() || facts.default_language_uuid == NIL_UUID {
        return Ok(None);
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
    for (id, name) in assets {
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
        desired.insert(id, present);
    }
    let mut help = HelpProps::parse(&inflate_complete_row(
        &before.context("HelpProps missing")?,
    )?)?;
    if !help.reconcile_catalog_document_help(&desired)? {
        return Ok(None);
    }
    Ok(Some(deflate(&help.render())?))
}

pub(super) fn publish(
    output: &mut ConfigurationSnapshot,
    effective: &VersionsRow,
    profile: BootstrapProfile,
    now: &StoredTimestamp,
) -> Result<()> {
    let params = Rows::new(&output.params);
    let Some(help) = reconcile(
        &output.active,
        effective,
        profile,
        params.stored(rows::HELP_PROPS),
    )?
    else {
        return Ok(());
    };
    let versions = si::set_si_version(
        &params
            .stored(SI_VERSIONS)
            .context("service version map missing")?,
        rows::HELP_PROPS,
        Uuid::new_v4(),
    )?;
    super::structural::replace(&mut output.params, rows::HELP_PROPS, &help, true, now)?;
    super::structural::replace(&mut output.params, SI_VERSIONS, &versions, false, now)
}
