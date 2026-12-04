//! Source-bound service transition of existing nested external metadata.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    export::{ObjectNames, object_names, owned_object_names},
    root::export::configuration_service_facts,
};
use ibcmd_restructure::{
    brace::parse_row_strict,
    configuration_service::{inflate_complete_row, parse_root_plain},
    schema::{external_data_source_child_layout as eds, external_data_source_layout as root},
    service_cache::{DB_NAMES, configuration_rows, rows},
};
use uuid::Uuid;

use super::super::{BootstrapProfile, ServiceRow, normalized, owned_descriptors, registry_only};
use super::{Descriptor, Graph, owner_states, table_xdto};
use crate::restructure::{
    caches::xdto_types::XdtoModel,
    names::{DbNames, deflate},
};
use crate::si::{self, Insertion, NewRecord, SiMain};

pub struct ExistingEdsCacheInput<'a> {
    /// Complete packed descriptor inventories of the active and effective states.
    pub before: &'a BTreeMap<String, Vec<u8>>,
    pub effective: &'a BTreeMap<String, Vec<u8>>,
    /// Original stored service rows, not prospective cache replacements.
    pub params: &'a BTreeMap<String, Vec<u8>>,
    pub files: &'a BTreeMap<String, Vec<u8>>,
    /// Affected external-source root identities selected by apply admission.
    /// This projects their caches only; it does not independently authorize
    /// unrelated descriptors, assets, physical changes or publication.
    pub owners: &'a BTreeSet<String>,
    pub profile: BootstrapProfile,
}

#[derive(Debug, PartialEq, Eq)]
pub struct EdsOwnerState {
    /// Complete, verified inflated owner payloads; the caller manages the
    /// corresponding Files row identity and publication epoch.
    pub before: Vec<u8>,
    pub after: Vec<u8>,
}

#[derive(Debug)]
pub struct ExistingEdsCachePlan {
    /// Only changed packed Registry/XDTO rows. No allocation or epoch here.
    pub params: Vec<ServiceRow>,
    pub owner_states: BTreeMap<String, EdsOwnerState>,
    /// Table UUID -> appended inline Field UUIDs in native descriptor order.
    pub added_fields: BTreeMap<String, Vec<String>>,
    /// Table UUID -> removed trailing inline Field UUIDs in old descriptor order.
    pub removed_fields: BTreeMap<String, Vec<String>>,
}

struct BoundGraphs {
    configuration: String,
    graphs: Vec<Graph>,
    identities: BTreeSet<String>,
    generated_or_descriptor_ids: BTreeSet<String>,
}

fn remember_names(names: &ObjectNames, bound: &mut BoundGraphs) {
    bound.identities.insert(names.uuid.to_ascii_lowercase());
    bound
        .generated_or_descriptor_ids
        .insert(names.uuid.to_ascii_lowercase());
    bound
        .identities
        .extend(names.children.iter().map(|(_, id)| id.to_ascii_lowercase()));
    for generated in &names.types {
        for id in [&generated.type_id, &generated.value_id] {
            bound.identities.insert(id.to_ascii_lowercase());
            bound
                .generated_or_descriptor_ids
                .insert(id.to_ascii_lowercase());
        }
    }
}

/// Build a closed compiler context from the real root census and only
/// the requested EDS descriptor subgraphs. Other top-level names remain
/// available for source reference export, but no other family is compiled
/// or admitted by this service-specific projection.
fn bind_graphs(
    packed: &BTreeMap<String, Vec<u8>>,
    owners: &BTreeSet<String>,
    profile: BootstrapProfile,
) -> Result<BoundGraphs> {
    let stored = normalized("EDS source", packed)?;
    let load = |id: &str| -> Result<_> {
        let bytes = stored
            .get(id)
            .with_context(|| format!("EDS source descriptor {id} missing"))?;
        parse_row_strict(&inflate_complete_row(bytes)?)
    };
    let configuration = parse_root_plain(&inflate_complete_row(
        stored
            .get(configuration_rows::ROOT)
            .context("EDS source has no root row")?,
    )?)?
    .configuration_uuid;
    let configuration_tree = load(&configuration)?;
    let facts = configuration_service_facts(&configuration_tree)?;
    ensure!(
        facts.uuid == configuration,
        "EDS source configuration identity mismatch"
    );
    let mut context = profile.context(facts.compatibility)?;
    let mut bound = BoundGraphs {
        configuration: configuration.clone(),
        graphs: Vec::new(),
        identities: stored.keys().cloned().collect(),
        generated_or_descriptor_ids: BTreeSet::from([
            configuration.clone(),
            facts.module_group_uuid.clone(),
        ]),
    };
    let config_names = object_names("Configuration", &configuration_tree)?;
    remember_names(&config_names, &mut bound);
    context.names.add(&config_names);
    let mut declared = BTreeSet::from([configuration.clone(), facts.module_group_uuid.clone()]);
    let mut selected = Vec::new();
    let mut external_roots = Vec::new();
    for (kind, objects) in &facts.children {
        for object in objects {
            ensure!(
                declared.insert(object.clone()),
                "duplicate root descriptor identity"
            );
            let tree = load(object)?;
            let names = object_names(kind, &tree)?;
            ensure!(
                names.uuid == *object,
                "EDS source top-level identity mismatch"
            );
            remember_names(&names, &mut bound);
            context.names.add(&names);
            if kind == root::KIND {
                external_roots.push(object.clone());
            }
            if owners.contains(object) {
                ensure!(
                    kind == root::KIND,
                    "EDS owner is not a root external source"
                );
                selected.push(object.clone());
            }
        }
    }
    ensure!(
        selected.iter().cloned().collect::<BTreeSet<_>>() == *owners,
        "EDS owner is missing from configuration census"
    );
    let selected_children = vec![(root::KIND.to_owned(), selected.clone())];
    let selected_scopes = selected
        .iter()
        .map(|id| {
            Ok(format!(
                "{}.",
                context.names.name(id).context("EDS root scope missing")?
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    // Census identities of all external-source descriptors, not only the
    // selected roots. A fresh field cannot alias an unselected EDS
    // generated type or hidden dimension member. Only the selected
    // descriptors are subsequently compiled and projected into services.
    let external_children = vec![(root::KIND.to_owned(), external_roots)];
    let all_owned =
        owned_descriptors::bind(&external_children, &stored, &mut context, &mut declared)?;
    let mut owned = Vec::new();
    let mut hidden = BTreeSet::new();
    for child in all_owned {
        let tree = load(&child.id)?;
        let full = context
            .names
            .name(&child.id)
            .context("EDS child scope missing")?;
        let (prefix, _) = full.rsplit_once('.').context("EDS child scope")?;
        let (parent, _) = prefix.rsplit_once('.').context("EDS child parent")?;
        let names = owned_object_names(child.kind, &tree, parent)?;
        remember_names(&names, &mut bound);
        if child.kind == eds::DIMENSION_TABLE_KIND {
            let text = inflate_complete_row(stored[&child.id])?;
            for id in ibcmd_metadata_model::metadata_model::external_data_source_children::dimension_table_builtin_field_ids(std::str::from_utf8(&text)?)? {
                ensure!(hidden.insert(id),"duplicate hidden EDS dimension identity");
            }
        }
        if selected_scopes.iter().any(|scope| full.starts_with(scope)) {
            ensure!(
                super::is_child(child.kind),
                "unmeasured separately stored EDS child {}",
                child.kind
            );
            owned.push(child);
        }
    }
    for id in hidden {
        ensure!(
            !bound.identities.contains(&id),
            "hidden EDS dimension identity aliases published metadata"
        );
        bound.generated_or_descriptor_ids.insert(id.clone());
        bound.identities.insert(id);
    }
    context.names.validate_unique_logical_names()?;
    let (mut verified, _, _) = registry_only::verify(
        &configuration_tree,
        &selected_children,
        &stored,
        &context,
        &[],
        &owned,
    )?;
    for owner in selected {
        let descriptor = verified
            .remove(&owner)
            .and_then(|d| d.external_source)
            .context("EDS root not verified")?;
        bound.graphs.push(Graph::bind(descriptor, &mut verified)?);
    }
    ensure!(verified.is_empty(), "unbound EDS descriptors");
    Ok(bound)
}

fn without_comments(d: &Descriptor) -> Descriptor {
    let mut result = d.clone();
    result.header.comment.clear();
    for member in &mut result.members {
        member.header.comment.clear();
    }
    result
}

#[derive(Default)]
struct FieldChanges {
    added: BTreeMap<String, Vec<String>>,
    removed: BTreeMap<String, Vec<String>>,
}

fn field_changes(
    old: &BoundGraphs,
    new: &BoundGraphs,
    main: &SiMain,
    names: &DbNames,
) -> Result<FieldChanges> {
    ensure!(
        old.configuration == new.configuration,
        "EDS root configuration changed"
    );
    ensure!(
        old.graphs.len() == new.graphs.len(),
        "EDS graph census changed"
    );
    let mut result = FieldChanges::default();
    let mut fresh = BTreeSet::new();
    for (before, after) in old.graphs.iter().zip(&new.graphs) {
        let a = before.nodes();
        let b = after.nodes();
        ensure!(a.len() == b.len(), "EDS descriptor census changed");
        for (a, b) in a.into_iter().zip(b) {
            let mut a = without_comments(&a.descriptor);
            let mut b = without_comments(&b.descriptor);
            if a.kind != eds::TABLE_KIND {
                ensure!(a == b, "unmeasured EDS non-table graph change");
                continue;
            }
            let a_members = std::mem::take(&mut a.members);
            let b_members = std::mem::take(&mut b.members);
            ensure!(
                a == b,
                "unmeasured EDS table shape or generated identity change"
            );
            ensure!(
                a_members
                    .iter()
                    .chain(&b_members)
                    .all(|m| m.kind == eds::FIELD_KIND),
                "unmeasured EDS table member class"
            );
            if a_members.len() > b_members.len() && a_members.starts_with(&b_members) {
                let mut removed = Vec::new();
                for field in &a_members[b_members.len()..] {
                    let id = &field.header.uuid;
                    ensure!(
                        crate::text::is_uuid_text(id)
                            && !Uuid::parse_str(id)?.is_nil()
                            && fresh.insert(id.clone())
                            && old.identities.contains(id)
                            && !old.generated_or_descriptor_ids.contains(id)
                            && !new.identities.contains(id)
                            && main.index_of(id).is_some()
                            && !names
                                .entries
                                .iter()
                                .any(|entry| entry.uuid.eq_ignore_ascii_case(id)),
                        "EDS removed field identity is not an isolated retained leaf"
                    );
                    removed.push(id.clone());
                }
                ensure!(
                    result.removed.insert(a.header.uuid, removed).is_none(),
                    "duplicate EDS table transition"
                );
                continue;
            }
            ensure!(
                b_members.starts_with(&a_members),
                "existing EDS table fields changed or moved outside a trailing membership transition"
            );
            let mut added = Vec::new();
            for field in &b_members[a_members.len()..] {
                let id = &field.header.uuid;
                ensure!(
                    crate::text::is_uuid_text(id) && !Uuid::parse_str(id)?.is_nil(),
                    "invalid EDS appended field identity"
                );
                ensure!(
                    fresh.insert(id.clone())
                        && !old.identities.contains(id)
                        && !new.generated_or_descriptor_ids.contains(id)
                        && main.index_of(id).is_none()
                        && !names
                            .entries
                            .iter()
                            .any(|entry| entry.uuid.eq_ignore_ascii_case(id)),
                    "EDS appended field identity already allocated"
                );
                added.push(id.clone());
            }
            if !added.is_empty() {
                ensure!(
                    result.added.insert(a.header.uuid, added).is_none(),
                    "duplicate EDS table transition"
                );
            }
        }
    }
    Ok(result)
}

/// Inline Field identities are persisted as textual UUIDs in native descriptor
/// rows. Even a descriptor outside the selected EDS graph must not retain the
/// removed identity. The caller separately validates declared asset references
/// (in particular the retained Rights bodies) against the effective graph.
fn require_no_retained_descriptor_references(
    effective: &BTreeMap<String, Vec<u8>>,
    removed: &BTreeMap<String, Vec<String>>,
) -> Result<()> {
    let ids = removed.values().flatten().collect::<Vec<_>>();
    if ids.is_empty() {
        return Ok(());
    }
    for (name, packed) in effective {
        if Uuid::parse_str(name).is_err() {
            continue;
        }
        let plain = inflate_complete_row(packed)?;
        for id in &ids {
            ensure!(
                !plain
                    .windows(id.len())
                    .any(|window| window.eq_ignore_ascii_case(id.as_bytes())),
                "retained descriptor {name} references removed EDS Field {id}"
            );
        }
    }
    Ok(())
}

fn records(graph: &Graph, configuration: &str, classes: &[String]) -> Result<Vec<NewRecord>> {
    let mut projected = classes.to_vec();
    let records = graph.records(
        configuration,
        &mut projected,
        &mut BTreeSet::new(),
        &mut BTreeMap::new(),
        None,
    )?;
    ensure!(
        projected == classes,
        "unmeasured EDS registry class allocation"
    );
    Ok(records)
}

fn duplicate_registry_ids(main: &SiMain) -> BTreeSet<&str> {
    let mut seen = BTreeSet::new();
    main.records
        .iter()
        .filter_map(|record| (!seen.insert(record.uuid.as_str())).then_some(record.uuid.as_str()))
        .collect()
}

fn require_registry_subtree(
    plain: &[u8],
    main: &SiMain,
    duplicates: &BTreeSet<&str>,
    expected: &[NewRecord],
) -> Result<()> {
    let root = expected.first().context("empty EDS registry projection")?;
    let start = main
        .index_of(&root.uuid)
        .context("EDS registry root missing")?;
    let existing = &main.records[start..main.subtree_end(start)];
    ensure!(
        existing.len() == expected.len(),
        "EDS registry owner subtree census differs"
    );
    for (actual, expected) in existing.iter().zip(expected) {
        ensure!(
            !duplicates.contains(expected.uuid.as_str()),
            "ambiguous EDS registry identity"
        );
        ensure!(
            &plain[actual.start..actual.end] == expected.render(main.eol).as_bytes(),
            "EDS registry owner record differs from source projection"
        );
    }
    Ok(())
}

fn unique_block(xml: &str, block: &str) -> Result<usize> {
    let mut matches = xml.match_indices(block);
    let start = matches
        .next()
        .context("EDS XDTO table group differs from source projection")?
        .0;
    ensure!(matches.next().is_none(), "ambiguous EDS XDTO table group");
    Ok(start)
}

/// Build the source-bound cache transition, using the actual allocated
/// virtual relation identities. Nothing may be published by this function.
pub fn project_existing_eds_fields(
    input: &ExistingEdsCacheInput<'_>,
) -> Result<ExistingEdsCachePlan> {
    ensure!(!input.owners.is_empty(), "empty EDS owner census");
    let owners = input
        .owners
        .iter()
        .map(|id| Uuid::parse_str(id).map(|id| id.to_string()))
        .collect::<Result<BTreeSet<_>, _>>()?;
    ensure!(
        owners.len() == input.owners.len() && !owners.contains(&Uuid::nil().to_string()),
        "invalid EDS owner census"
    );
    let params = normalized("EDS Params", input.params)?;
    let files = normalized("EDS Files", input.files)?;
    let param = |name: &str| -> Result<Vec<u8>> {
        inflate_complete_row(
            params
                .get(&name.to_ascii_lowercase())
                .with_context(|| format!("EDS Params {name} missing"))?,
        )
    };
    let names = DbNames::parse(&param(DB_NAMES)?)?;
    let mut allocated = BTreeSet::new();
    let mut table_ids = BTreeSet::new();
    for entry in &names.entries {
        if entry.kind == root::VIRTUAL_TABLE_KIND {
            ensure!(
                entry.number > 0
                    && entry.number <= names.max
                    && allocated.insert(entry.number)
                    && table_ids.insert(entry.uuid.to_ascii_lowercase()),
                "ambiguous EDS virtual relation allocation"
            );
        }
    }
    let registry = param(rows::REGISTRY)?;
    let main = si::parse(&registry)?;
    let duplicates = duplicate_registry_ids(&main);
    let xdto = param(rows::XDTO)?;
    let mut model = XdtoModel::parse(&xdto)?;
    ensure!(
        model.render() == xdto,
        "noncanonical EDS XDTO cache envelope"
    );
    let old = bind_graphs(input.before, &owners, input.profile)?;
    let new = bind_graphs(input.effective, &owners, input.profile)?;
    let FieldChanges {
        added: added_fields,
        removed: removed_fields,
    } = field_changes(&old, &new, &main, &names)?;
    require_no_retained_descriptor_references(input.effective, &removed_fields)?;
    let mut insertions = Vec::new();
    let mut removals = Vec::new();
    let mut expected_after = Vec::new();
    for (before, after) in old.graphs.iter().zip(&new.graphs) {
        let old_records = records(before, &old.configuration, &main.classes)?;
        require_registry_subtree(&registry, &main, &duplicates, &old_records)?;
        let new_records = records(after, &new.configuration, &main.classes)?;
        for (a, b) in before.nodes().into_iter().zip(after.nodes()) {
            if a.descriptor.kind != eds::TABLE_KIND {
                continue;
            }
            let table = &a.descriptor.header.uuid;
            let old_group = table_xdto(&a.descriptor, before)?;
            let at = unique_block(&model.xml, &old_group)?;
            let new_group = table_xdto(&b.descriptor, after)?;
            if let Some(fields) = added_fields.get(table) {
                let index = main.index_of(table).context("EDS registry table missing")?;
                let records = fields
                    .iter()
                    .map(|field| {
                        new_records
                            .iter()
                            .find(|r| r.uuid == *field)
                            .cloned()
                            .context("EDS field has no registry projection")
                    })
                    .collect::<Result<Vec<_>>>()?;
                insertions.push(Insertion {
                    at: main.subtree_end(index),
                    records,
                });
            }
            if let Some(fields) = removed_fields.get(table) {
                for field in fields {
                    let index = main
                        .index_of(field)
                        .context("EDS removed Registry field missing")?;
                    ensure!(
                        main.records[index].parent == *table
                            && main.subtree_end(index) == index + 1,
                        "EDS removed Registry field is not a leaf of the bound Table"
                    );
                    removals.push(index);
                }
            }
            if added_fields.contains_key(table) || removed_fields.contains_key(table) {
                ensure!(
                    old_group != new_group,
                    "EDS field membership did not change XDTO"
                );
                model
                    .xml
                    .replace_range(at..at + old_group.len(), &new_group);
            } else {
                ensure!(old_group == new_group, "unclassified EDS XDTO change");
            }
        }
        expected_after.push(new_records);
    }
    let mut updates = Vec::new();
    if !insertions.is_empty() || !removals.is_empty() {
        let rewritten = si::edit_records(&registry, &main, &insertions, &removals)?;
        let parsed = si::parse(&rewritten)?;
        let duplicates = duplicate_registry_ids(&parsed);
        for records in &expected_after {
            require_registry_subtree(&rewritten, &parsed, &duplicates, records)?;
        }
        ensure!(
            removed_fields
                .values()
                .flatten()
                .all(|id| parsed.index_of(id).is_none()),
            "removed EDS Field survives in Registry"
        );
        updates.push(ServiceRow {
            name: rows::REGISTRY.to_owned(),
            bytes: deflate(&rewritten)?,
        });
        updates.push(ServiceRow {
            name: rows::XDTO.to_owned(),
            bytes: deflate(&model.render())?,
        });
    }
    let old_states = owner_states(&old.graphs, &names)?;
    let mut new_states = owner_states(&new.graphs, &names)?;
    ensure!(
        old_states.keys().cloned().collect::<BTreeSet<_>>() == owners
            && new_states.keys().cloned().collect::<BTreeSet<_>>() == owners,
        "EDS owner state census differs from selected graph"
    );
    let mut states = BTreeMap::new();
    for (owner, before) in old_states {
        let name =
            format!("{}{owner}_{}", root::FILE_OWNER_PREFIX, Uuid::nil()).to_ascii_lowercase();
        let actual =
            inflate_complete_row(files.get(&name).context("EDS owner Files row missing")?)?;
        ensure!(
            actual == before,
            "EDS owner Files preimage differs from source projection"
        );
        let after = new_states
            .remove(&owner)
            .context("EDS projected owner missing")?;
        // Only a typed table-field membership change is entitled to change its EDB
        // body; descriptor-only and hidden-identity changes remain exact.
        let graph = old
            .graphs
            .iter()
            .find(|g| g.root.descriptor.header.uuid == owner)
            .context("EDS owner graph missing")?;
        let structural = graph.nodes().iter().any(|n| {
            added_fields.contains_key(&n.descriptor.header.uuid)
                || removed_fields.contains_key(&n.descriptor.header.uuid)
        });
        ensure!(
            (before != after) == structural,
            "unclassified EDS owner payload change"
        );
        states.insert(owner, EdsOwnerState { before, after });
    }
    Ok(ExistingEdsCachePlan {
        params: updates,
        owner_states: states,
        added_fields,
        removed_fields,
    })
}
