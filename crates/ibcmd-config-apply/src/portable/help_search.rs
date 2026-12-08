//! Existing HelpSearch master index invalidation from the effective versions.
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::families::assets::{
    SourceAssetRegistry, SourceAssetRole, validate_help_plaintext,
};
use ibcmd_metadata_model::metadata_model::{
    brace::parse_row_strict,
    export::{names::owned_objects_strict, object_names, owned_object_names},
    root::export::{ConfigurationServiceFacts, configuration_service_facts},
};
use ibcmd_restructure::{
    configuration_service::{inflate_complete_row, parse_root_plain},
    help_search::{self, HelpSearchIndex},
    names::deflate,
    service_cache::{self as protocol, configuration_rows},
};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapProfile, ServiceRow, help_search_language_codes,
};
use uuid::Uuid;

use super::check::Rows;
use crate::snapshot::StoredRow;

/// Associate every declared metadata identity with its schema-owned Help
/// storage name, if the family has a registered Help route. A Configuration
/// document names the root UUID; its body belongs to the contained module
/// group. Walk separately stored children using the same ownership decoder
/// as the reference planner, without inventing suffixes from version UUIDs.
pub(super) fn resolve_help_assets(
    config: &Rows<'_>,
    facts: &ConfigurationServiceFacts,
) -> Result<BTreeMap<String, Option<String>>> {
    let root = Uuid::parse_str(&facts.uuid)?;
    let module_group = Uuid::parse_str(&facts.module_group_uuid)?;
    ensure!(
        !root.is_nil() && !module_group.is_nil() && root != module_group,
        "invalid HelpSearch Configuration ownership"
    );
    let route = SourceAssetRegistry
        .route("Configuration", SourceAssetRole::Help)
        .context("no registered Configuration Help route")?;
    let mut assets = BTreeMap::from([(
        root.to_string(),
        Some(format!("{module_group}{}", route.suffix())),
    )]);
    let mut visited = BTreeSet::from([root, module_group]);
    let mut pending = Vec::new();
    for (kind, objects) in &facts.children {
        pending.try_reserve(objects.len())?;
        pending.extend(
            objects
                .iter()
                .map(|id| (id.clone(), kind.as_str(), None::<String>)),
        );
    }
    while let Some((owner, kind, parent)) = pending.pop() {
        crate::cancel::check()?;
        let identity = Uuid::parse_str(&owner)?;
        ensure!(
            !identity.is_nil() && visited.insert(identity),
            "HelpSearch descriptor graph has duplicate ownership or a nil identity: {owner}"
        );
        let owner = identity.to_string();
        let blob = config
            .stored(&owner)
            .with_context(|| format!("HelpSearch descriptor {owner} is absent"))?;
        let tree = parse_row_strict(&inflate_complete_row(&blob)?)?;
        let names = if let Some(parent) = parent.as_deref() {
            owned_object_names(kind, &tree, parent)?
        } else {
            object_names(kind, &tree)?
        };
        ensure!(
            Uuid::parse_str(&names.uuid)? == identity,
            "HelpSearch descriptor identity differs from the owner graph: {owner}"
        );
        let children = owned_objects_strict(&tree)?;
        pending.try_reserve(children.len())?;
        pending.extend(
            children
                .into_iter()
                .map(|(kind, id)| (id, kind, Some(names.full_name.clone()))),
        );
        let help_name = SourceAssetRegistry
            .route(kind, SourceAssetRole::Help)
            .map(|route| format!("{owner}{}", route.suffix()));
        assets.insert(owner, help_name);
    }
    Ok(assets)
}

fn stable_help_version(
    config: &Rows<'_>,
    pending: &Rows<'_>,
    active: Option<&str>,
    effective: Option<&str>,
    name: &str,
) -> Result<Option<Uuid>> {
    let parse = |version: Option<&str>| version.map(Uuid::parse_str).transpose();
    let active = parse(active)?;
    let effective = parse(effective)?;
    let old_body = config.stored(name);
    let staged_body = pending.stored(name);
    ensure!(
        active.is_some() == old_body.is_some(),
        "active Help asset and its version inventory disagree: {name}"
    );
    ensure!(
        staged_body.is_none() || effective.is_some(),
        "staged Help asset has no effective version: {name}"
    );
    ensure!(
        effective.is_none() || staged_body.is_some() || old_body.is_some(),
        "effective Help version has no physical body: {name}"
    );
    if active != effective || active.is_none_or(|id| id.is_nil()) {
        return Ok(None);
    }
    let body = old_body.context("stable Help asset unexpectedly absent")?;
    let plain = inflate_complete_row(&body)?;
    validate_help_plaintext(&plain)?;
    if let Some(staged) = staged_body
        && staged != body
    {
        ensure!(
            inflate_complete_row(&staged)? == plain,
            "Help body changed without a fresh effective version: {name}"
        );
    }
    Ok(active)
}

pub(super) fn plan_master_invalidation(
    physical_files: &[StoredRow],
    config: &Rows<'_>,
    pending: &Rows<'_>,
    active_versions: &BTreeMap<String, String>,
    effective_versions: &BTreeMap<String, String>,
    profile: BootstrapProfile,
) -> Result<Vec<ServiceRow>> {
    // Per-shard Files are not the master index. Read master names only for
    // languages declared by the active configuration.
    if !physical_files.iter().any(|row| {
        protocol::HELP_SEARCH_FILE_PREFIXES.iter().any(|prefix| {
            row.name
                .to_ascii_lowercase()
                .starts_with(&format!("{}_", prefix.to_ascii_lowercase()))
        })
    }) {
        return Ok(Vec::new());
    }
    let root = parse_root_plain(&inflate_complete_row(
        &config
            .stored(configuration_rows::ROOT)
            .context("active configuration root is missing")?,
    )?)?;
    let descriptor = config
        .stored(&root.configuration_uuid)
        .context("active configuration descriptor is missing")?;
    let facts =
        configuration_service_facts(&parse_row_strict(&inflate_complete_row(&descriptor)?)?)?;
    ensure!(
        facts.uuid.eq_ignore_ascii_case(&root.configuration_uuid),
        "HelpSearch Configuration root identity differs from its descriptor"
    );
    let languages = help_search_language_codes(&facts, profile, |id| {
        config
            .stored(id)
            .context("active language descriptor is missing")
    })?;
    let files = Rows::new(physical_files)?;
    let mut assets = None;
    let mut stable_versions = BTreeMap::new();
    let mut result = Vec::new();
    for language in languages {
        crate::cancel::check()?;
        let names = protocol::help_search_file_names(&language);
        let [docs, posts, vocabulary] = &names;
        let [documents, postings, vocabulary_bytes] = [
            files.stored(docs),
            files.stored(posts),
            files.stored(vocabulary),
        ];
        if documents.is_none() && postings.is_none() && vocabulary_bytes.is_none() {
            continue;
        }
        let index = HelpSearchIndex {
            documents: inflate_complete_row(
                &documents.context("HelpSearch document stream missing")?,
            )?,
            postings: inflate_complete_row(
                &postings.context("HelpSearch posting stream missing")?,
            )?,
            vocabulary: inflate_complete_row(
                &vocabulary_bytes.context("HelpSearch vocabulary stream missing")?,
            )?,
        };
        if !index.documents.is_empty() && assets.is_none() {
            assets = Some(resolve_help_assets(config, &facts)?);
        }
        let replacement = help_search::retain_documents(&index, |doc| {
            crate::cancel::check()?;
            let owner = protocol::help_search_document_owner(&doc.url)
                .context("unclassified HelpSearch document URL")?
                .to_ascii_lowercase();
            let Some(name) = assets
                .as_ref()
                .context("missing HelpSearch owner graph")?
                .get(&owner)
            else {
                // A removed descriptor can leave an obsolete master entry.
                return Ok(false);
            };
            let name = name
                .as_ref()
                .with_context(|| format!("owner {owner} has no registered Help asset route"))?;
            // One body may supply documents for multiple languages. Validate
            // its complete physical binding once, independently of its UUID.
            let stable = match stable_versions.entry(name.clone()) {
                Entry::Occupied(entry) => *entry.get(),
                Entry::Vacant(entry) => *entry.insert(stable_help_version(
                    config,
                    pending,
                    active_versions.get(name).map(String::as_str),
                    effective_versions.get(name).map(String::as_str),
                    name,
                )?),
            };
            Ok(stable == Some(Uuid::from_bytes_le(doc.version_le)))
        })?;
        if let Some(index) = replacement {
            for (name, payload) in
                names
                    .into_iter()
                    .zip([index.documents, index.postings, index.vocabulary])
            {
                result.push(ServiceRow {
                    name,
                    bytes: deflate(&payload)?,
                });
            }
        }
    }
    Ok(result)
}
