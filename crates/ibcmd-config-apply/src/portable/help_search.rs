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
use crate::{mssql_config_apply::versions::VersionsRow, snapshot::ConfigurationSnapshot};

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
    active: Option<Uuid>,
    effective: Option<Uuid>,
    name: &str,
) -> Result<Option<Uuid>> {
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
    source: &ConfigurationSnapshot,
    active: &VersionsRow,
    effective: &VersionsRow,
    profile: BootstrapProfile,
) -> Result<Vec<ServiceRow>> {
    // Per-shard Files are not the master index. Read master names only for
    // languages declared by the active configuration.
    if !source.files.iter().any(|row| {
        protocol::HELP_SEARCH_FILE_PREFIXES.iter().any(|prefix| {
            row.name
                .to_ascii_lowercase()
                .starts_with(&format!("{}_", prefix.to_ascii_lowercase()))
        })
    }) {
        return Ok(Vec::new());
    }
    let config = Rows::new(&source.active);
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
    let files = Rows::new(&source.files);
    let pending = Rows::new(&source.staged);
    let active_by_name = active
        .entries
        .iter()
        .map(|(name, version)| (name.to_ascii_lowercase(), *version))
        .collect::<BTreeMap<_, _>>();
    let effective_by_name = effective
        .entries
        .iter()
        .map(|(name, version)| (name.to_ascii_lowercase(), *version))
        .collect::<BTreeMap<_, _>>();
    let mut assets = None;
    let mut stable_versions = BTreeMap::new();
    let mut result = Vec::new();
    for language in languages {
        let names = protocol::help_search_file_names(&language).collect::<Vec<_>>();
        let [docs, posts, vocabulary] = names.as_slice() else {
            unreachable!("three native master streams")
        };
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
            assets = Some(resolve_help_assets(&config, &facts)?);
        }
        let replacement = help_search::retain_documents(&index, |doc| {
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
                    &config,
                    &pending,
                    active_by_name.get(name).copied(),
                    effective_by_name.get(name).copied(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::{StoredRow, StoredTimestamp};
    use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor};
    use std::path::PathBuf;

    #[test]
    fn help_routes_follow_declared_nested_owner_graph() {
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../../tests/fixtures/native-evidence/8.3.27.2214/dcs-form-list-settings-server-state/seed",
        );
        let context = DescriptorContext::new(&source, "2.20").unwrap();
        let compile = |kind: &str, path: &std::path::Path| {
            compile_descriptor(kind, path, &std::fs::read(path).unwrap(), &context).unwrap()
        };
        let facts = configuration_service_facts(
            &parse_row_strict(&compile("Configuration", &source.join("Configuration.xml")))
                .unwrap(),
        )
        .unwrap();
        let rows = context
            .index
            .objects
            .values()
            .map(|entry| {
                let bytes = deflate(&compile(&entry.kind, &entry.path)).unwrap();
                let size = bytes.len() as u64;
                StoredRow {
                    name: entry.uuid.clone(),
                    part: 0,
                    creation: StoredTimestamp::File([0; 7]),
                    modified: StoredTimestamp::File([0; 7]),
                    attributes: 0,
                    data_size: size,
                    bytes,
                }
            })
            .collect::<Vec<_>>();
        let bindings = resolve_help_assets(&Rows::new(&rows), &facts).unwrap();
        assert_eq!(
            bindings[&facts.uuid],
            Some(format!("{}.3", facts.module_group_uuid)),
        );
        let forms = context
            .index
            .objects
            .values()
            .filter(|entry| entry.kind == "Form")
            .collect::<Vec<_>>();
        assert!(!forms.is_empty());
        for form in forms {
            assert_eq!(bindings[&form.uuid], Some(format!("{}.1", form.uuid)));
        }
    }
}
