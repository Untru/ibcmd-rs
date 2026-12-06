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
use crate::{
    mssql_config_apply::versions::VersionsRow,
    snapshot::{ConfigurationSnapshot, StoredRow},
};

#[derive(Debug, PartialEq, Eq)]
pub(super) struct HelpAssetLifecycle {
    pub(super) removed: BTreeSet<String>,
}

pub(super) fn prove_asset_lifecycle(
    active_rows: &Rows<'_>,
    staged_rows: &Rows<'_>,
    active: &VersionsRow,
    effective: &VersionsRow,
) -> Result<Option<HelpAssetLifecycle>> {
    let embedded = [
        configuration_rows::ROOT,
        configuration_rows::VERSION,
        configuration_rows::VERSIONS,
    ];
    let versioned = |versions: &VersionsRow| {
        versions
            .entries
            .iter()
            .map(|(name, _)| name.to_ascii_lowercase())
            .filter(|name| !embedded.contains(&name.as_str()))
            .collect::<BTreeSet<_>>()
    };
    let previous = versioned(active);
    let next = versioned(effective);
    let removed = previous.difference(&next).cloned().collect::<BTreeSet<_>>();
    let added = next.difference(&previous).cloned().collect::<BTreeSet<_>>();
    if removed.is_empty() && added.is_empty() {
        return Ok(None);
    }
    // Other object lifecycles stay in their existing structural route. A
    // suffix is not authorization: it only selects candidates for the full
    // owner graph proof below.
    if removed.iter().chain(&added).any(|name| {
        name.rsplit_once('.')
            .is_none_or(|(owner, _)| Uuid::parse_str(owner).is_err())
    }) {
        return Ok(None);
    }
    let next_rows = active_rows.overlay(staged_rows, &removed);
    let graph = |rows: &Rows<'_>| -> Result<BTreeMap<String, Option<String>>> {
        let root = parse_root_plain(&inflate_complete_row(
            &rows
                .stored(configuration_rows::ROOT)
                .context("Help lifecycle root missing")?,
        )?)?;
        let facts = configuration_service_facts(&parse_row_strict(&inflate_complete_row(
            &rows
                .stored(&root.configuration_uuid)
                .context("Help lifecycle descriptor missing")?,
        )?)?)?;
        ensure!(
            facts.uuid.eq_ignore_ascii_case(&root.configuration_uuid),
            "Help lifecycle root identity differs"
        );
        resolve_help_assets(rows, &facts)
    };
    let old_graph = graph(active_rows)?;
    if old_graph != graph(&next_rows)? {
        return Ok(None);
    }
    let help_names = old_graph
        .values()
        .filter_map(Option::as_ref)
        .collect::<BTreeSet<_>>();
    if removed
        .iter()
        .chain(&added)
        .any(|name| !help_names.contains(name))
    {
        return Ok(None);
    }
    // A Help-only lifecycle never legitimizes an unrelated discrepancy in
    // the physical inventory. Embedded service rows are the one documented
    // distinction between native and own version maps.
    let physical = |rows: &Rows<'_>| {
        rows.names()
            .filter(|name| {
                !embedded.contains(&name.as_str())
                    && !name.eq_ignore_ascii_case(configuration_rows::DELETED)
            })
            .cloned()
            .collect::<BTreeSet<_>>()
    };
    ensure!(
        active_rows.stored(configuration_rows::DELETED).is_none()
            && physical(active_rows) == previous
            && physical(&next_rows) == next,
        "Help lifecycle physical inventory and version inventory disagree"
    );
    for name in &removed {
        ensure!(
            staged_rows.stored(name).is_none(),
            "removed Help asset is staged: {name}"
        );
        let body = active_rows
            .stored(name)
            .context("removed Help asset is missing")?;
        validate_help_plaintext(&inflate_complete_row(&body)?)?;
    }
    for name in &added {
        ensure!(
            active_rows.stored(name).is_none(),
            "added Help asset already exists: {name}"
        );
        let body = staged_rows
            .stored(name)
            .context("added Help asset missing in stage")?;
        validate_help_plaintext(&inflate_complete_row(&body)?)?;
    }
    validate_help_deleted(staged_rows, &removed)?;
    Ok(Some(HelpAssetLifecycle { removed }))
}

fn validate_help_deleted(rows: &Rows<'_>, removed: &BTreeSet<String>) -> Result<()> {
    let Some(stored) = rows.stored(configuration_rows::DELETED) else {
        ensure!(removed.is_empty(), "Help removal has no deleted row");
        return Ok(());
    };
    let plain = inflate_complete_row(&stored)?;
    let text = std::str::from_utf8(&plain)?
        .trim_start_matches('\u{feff}')
        .trim();
    // Bound the shared parser's declared count by the proven version delta
    // before parsing the remaining names and flags.
    let count = text
        .split(',')
        .next()
        .context("Help deleted list missing count")?
        .trim();
    ensure!(
        count == removed.len().to_string(),
        "Help deleted count differs from version delta"
    );
    let list = crate::restructure::plan::parse_deleted(&stored)?;
    let mut names = BTreeSet::new();
    for (name, flag) in list {
        ensure!(
            flag == 0 && names.insert(name),
            "Help deleted list has a non-row flag or duplicate name"
        );
    }
    ensure!(
        &names == removed,
        "Help deleted list differs from version delta"
    );
    Ok(())
}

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

fn root_facts(config: &Rows<'_>) -> Result<ConfigurationServiceFacts> {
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
    Ok(facts)
}

fn master_languages(
    config: &Rows<'_>,
    facts: &ConfigurationServiceFacts,
    profile: BootstrapProfile,
) -> Result<BTreeSet<String>> {
    help_search_language_codes(facts, profile, |id| {
        config
            .stored(id)
            .context("active language descriptor is missing")
    })
}

/// Names selected from the active declared language set (not filename guesses).
pub(crate) fn master_file_names(
    config: &[StoredRow],
    profile: BootstrapProfile,
) -> Result<BTreeSet<String>> {
    let config = Rows::new(config);
    let facts = root_facts(&config)?;
    Ok(master_languages(&config, &facts, profile)?
        .into_iter()
        .flat_map(|language| protocol::help_search_file_names(&language).collect::<Vec<_>>())
        .collect())
}

/// SQL only has to retrieve the real Help bodies by typed owner identity.
pub(crate) fn asset_names(config: &[StoredRow]) -> Result<BTreeSet<String>> {
    let config = Rows::new(config);
    Ok(resolve_help_assets(&config, &root_facts(&config)?)?
        .into_values()
        .flatten()
        .collect())
}

pub(crate) fn plan_master_invalidation(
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
    let facts = root_facts(&config)?;
    let languages = master_languages(&config, &facts, profile)?;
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
    fn existing_help_lifecycle_is_exactly_version_and_owner_bound() {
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
        let row = |name: &str, plain: &[u8]| {
            let bytes = deflate(plain).unwrap();
            StoredRow {
                name: name.into(),
                part: 0,
                creation: StoredTimestamp::File([0; 7]),
                modified: StoredTimestamp::File([0; 7]),
                attributes: 0,
                data_size: bytes.len() as u64,
                bytes,
            }
        };
        let mut rows = context
            .index
            .objects
            .values()
            .map(|entry| row(&entry.uuid, &compile(&entry.kind, &entry.path)))
            .collect::<Vec<_>>();
        rows.push(row(
            configuration_rows::ROOT,
            format!("{{2,{},}}", facts.uuid).as_bytes(),
        ));
        let original = rows.clone();
        let names = resolve_help_assets(&Rows::new(&rows), &facts).unwrap();
        let help = names[&facts.uuid].clone().unwrap();
        let version = |rows: &[StoredRow]| VersionsRow {
            generation: Uuid::new_v4(),
            count: rows.len() + 1,
            entries: rows
                .iter()
                .map(|row| (row.name.clone(), Uuid::new_v4()))
                .collect(),
        };
        let no_help = version(&rows);
        let body = row(&help, b"{5,1,\"en\",{#base64:PHAvPg==},0}");
        rows.push(body.clone());
        let with_help = version(&rows);
        let deleted = |text: String| vec![row(configuration_rows::DELETED, text.as_bytes())];
        let remove = deleted(format!("1,\"{help}\",0"));
        assert_eq!(
            prove_asset_lifecycle(&Rows::new(&rows), &Rows::new(&remove), &with_help, &no_help)
                .unwrap()
                .unwrap()
                .removed,
            BTreeSet::from([help.clone()])
        );
        assert!(
            prove_asset_lifecycle(
                &Rows::new(&original),
                &Rows::new(std::slice::from_ref(&body)),
                &no_help,
                &with_help
            )
            .unwrap()
            .unwrap()
            .removed
            .is_empty()
        );
        for invalid in [
            format!("1,\"{help}\",1"),
            format!("2,\"{help}\",0,\"{help}\",0"),
            format!("1,\"{help}\",0,"),
            "0".into(),
        ] {
            let result = prove_asset_lifecycle(
                &Rows::new(&rows),
                &Rows::new(&deleted(invalid)),
                &with_help,
                &no_help,
            );
            assert!(!matches!(result, Ok(Some(_))));
        }
        assert!(!matches!(
            prove_asset_lifecycle(&Rows::new(&original), &Rows::new(&[]), &no_help, &with_help),
            Ok(Some(_))
        ));
        assert!(!matches!(
            prove_asset_lifecycle(
                &Rows::new(&original),
                &Rows::new(&[row(&help, b"bad")]),
                &no_help,
                &with_help
            ),
            Ok(Some(_))
        ));
        let mut conflicting = remove.clone();
        conflicting.push(body);
        assert!(!matches!(
            prove_asset_lifecycle(
                &Rows::new(&rows),
                &Rows::new(&conflicting),
                &with_help,
                &no_help
            ),
            Ok(Some(_))
        ));
        let mut orphan = rows.clone();
        orphan.push(row("unrelated", b"opaque"));
        assert!(!matches!(
            prove_asset_lifecycle(
                &Rows::new(&orphan),
                &Rows::new(&remove),
                &with_help,
                &no_help
            ),
            Ok(Some(_))
        ));
        let other_help = names
            .values()
            .filter_map(Option::as_ref)
            .find(|name| *name != &help)
            .unwrap();
        let mut two_help = rows.clone();
        two_help.push(row(other_help, b"{5,1,\"en\",{#base64:PHAvPg==},0}"));
        let duplicate = deleted(format!("2,\"{help}\",0,\"{help}\",0"));
        let two_versions = version(&two_help);
        assert!(!matches!(
            prove_asset_lifecycle(
                &Rows::new(&two_help),
                &Rows::new(&duplicate),
                &two_versions,
                &no_help
            ),
            Ok(Some(_))
        ));
        let mut trailing = remove.clone();
        trailing[0].bytes.push(0);
        trailing[0].data_size += 1;
        assert!(!matches!(
            prove_asset_lifecycle(
                &Rows::new(&rows),
                &Rows::new(&trailing),
                &with_help,
                &no_help
            ),
            Ok(Some(_))
        ));
    }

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
