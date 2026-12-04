//! Source-bound ordinary owned-template membership and Report schema effects.
//! No table or runtime transition is implied by a separately stored asset.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::bodies::template_kind::TemplateKind;
use ibcmd_metadata_model::metadata_model::{
    bodies_rows::body_row_suffix,
    common::owned_template_service_facts,
    compile_descriptor,
    export::object_names,
    objects::{child_collection_kind, child_object_order},
};
use ibcmd_restructure::{
    brace::{Brace, NIL_UUID, parse_row_strict},
    configuration_service::{ConfigurationVersions, inflate_complete_row},
    descriptor::{
        Coll, TEMPLATES, layout, owner_collections, validate_complete_member_collections,
    },
    service_cache::{
        EXCHANGE_PLAN_KIND, REPORT_COMPOSITION_PROPERTY, REPORT_KIND, TEMPLATE_KIND,
        configuration_rows, rows,
    },
};

use super::{
    BootstrapProfile, ExistingResourceInventory, ServiceRow,
    closed_descriptors::Graph,
    existing_root_registry::{owner_absent, owner_census, same_row, versions},
};
use crate::{
    restructure::{
        caches::{
            facts::ObjectFacts,
            help_props::HelpProps,
            slots::{RecordMap, owner_record},
        },
        names::deflate,
    },
    si::{self, NewRecord, RootLeafAddition, RootMember},
};

pub struct ExistingOwnedTemplatesInput<'a> {
    pub before: &'a BTreeMap<String, Vec<u8>>,
    pub effective: &'a BTreeMap<String, Vec<u8>>,
    pub registry: &'a [u8],
    pub help_props: &'a [u8],
    pub profile: BootstrapProfile,
}

#[derive(Debug)]
pub struct ExistingOwnedTemplatesProjection {
    pub registry: ServiceRow,
    pub help_props: ServiceRow,
    /// Changed retained owner descriptors only (not body-only owners).
    pub owner_descriptors: BTreeSet<String>,
    pub added_rows: BTreeSet<String>,
    pub removed_rows: BTreeSet<String>,
    pub changed_templates: BTreeSet<String>,
    pub new_bodies: BTreeSet<String>,
    /// Present on both sides, with a changed complete body payload.
    pub changed_bodies: BTreeSet<String>,
    /// Complete non-distributed ExchangePlan owner census, or None if any
    /// plan can register configuration changes. A backend must separately
    /// bind DBNames and the physical absence of registration relations.
    pub registration_free_node_ids: Option<BTreeSet<String>>,
}

type Stored<'a> = BTreeMap<String, &'a Vec<u8>>;

fn descriptor(graph: &Graph, stored: &Stored<'_>, kind: &str, id: &str) -> Result<Brace> {
    let tree = parse_row_strict(&inflate_complete_row(
        stored
            .get(id)
            .context("owned-template descriptor missing")?,
    )?)?;
    let (path, xml) = graph.descriptor(id)?;
    let compiled = compile_descriptor(kind, path, xml, &graph.compiler)?;
    ensure!(
        tree == parse_row_strict(&compiled)?,
        "owned-template graph has unrepresented stored fields"
    );
    Ok(tree)
}

fn registration_free_nodes(graph: &Graph, stored: &Stored<'_>) -> Result<Option<BTreeSet<String>>> {
    let mut nodes = BTreeSet::new();
    let mut distributed = false;
    for (_, ids) in graph
        .facts
        .children
        .iter()
        .filter(|(kind, _)| kind == EXCHANGE_PLAN_KIND)
    {
        for id in ids {
            let tree = descriptor(graph, stored, EXCHANGE_PLAN_KIND, id)?;
            let facts = ObjectFacts::parse(EXCHANGE_PLAN_KIND, &tree)?;
            ensure!(
                facts.uuid == *id && nodes.insert(id.clone()),
                "exchange plan identity census differs"
            );
            distributed |= super::exchange_plans::is_distributed(&facts)?;
        }
    }
    Ok((!distributed).then_some(nodes))
}

pub fn owned_template_owner_supported(kind: &str) -> bool {
    layout(kind).is_some_and(|schema| {
        schema
            .collections
            .iter()
            .any(|(_, collection)| matches!(collection, Coll::Templates))
    })
}

fn direct_members(owner: &str, kind: &str, tree: &Brace) -> Result<Vec<RootMember>> {
    let raw = owner_collections(kind, tree)?;
    let names = object_names(kind, tree)?;
    ensure!(names.uuid == owner, "owner direct member identity differs");
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    for (class, collection) in child_object_order(kind)? {
        let (_, _, values) = raw
            .iter()
            .find(|(id, _, _)| *id == class)
            .context("owner collection absent from registry-order model")?;
        let ids = if matches!(collection, Coll::Forms | Coll::Templates) {
            values
                .iter()
                .map(|value| {
                    Ok(value
                        .as_atom()
                        .context("separate member is not an identity")?
                        .to_owned())
                })
                .collect::<Result<Vec<_>>>()?
        } else {
            // The same schema reader that builds the closed name graph
            // enumerates inline identities, including directly owned enum
            // values, accounting flags and task addressing attributes. Do
            // not treat nested section attributes as direct siblings.
            let tag = child_collection_kind(&collection)
                .context("unknown inline member collection in registry order")?;
            let prefix = format!("{}.{tag}.", names.full_name);
            names
                .children
                .iter()
                .filter(|(path, _)| {
                    path.strip_prefix(&prefix)
                        .is_some_and(|name| !name.is_empty() && !name.contains('.'))
                })
                .map(|(_, id)| id.clone())
                .collect::<Vec<_>>()
        };
        ensure!(
            ids.len() == values.len(),
            "owner direct membership census differs"
        );
        for uuid in ids {
            ensure!(
                seen.insert(uuid.clone()),
                "duplicate direct member identity"
            );
            result.push(RootMember {
                uuid,
                class: class.to_owned(),
            });
        }
    }
    Ok(result)
}

fn verify_owner_delta(kind: &str, before: &Brace, after: &Brace) -> Result<()> {
    for tree in [before, after] {
        validate_complete_member_collections(kind, tree)?;
    }
    let (old, old_tag) = owner_record(before)?;
    let (new, new_tag) = owner_record(after)?;
    ensure!(
        old_tag == new_tag && old.len() == new.len(),
        "owned Template transition changed descriptor layout"
    );
    let schema = RecordMap::new(kind, old_tag)?;
    let reference = if kind == REPORT_KIND {
        Some(
            *schema
                .names
                .get(ibcmd_restructure::service_cache::REPORT_MAIN_SCHEMA_PROPERTY)
                .context("Report composition slot missing")?,
        )
    } else {
        None
    };
    ensure!(
        old.iter()
            .zip(new)
            .enumerate()
            .all(|(at, (a, b))| reference == Some(at) || a == b),
        "owned Template transition changes an unrelated owner property"
    );
    let ordinary = |tree: &Brace| -> Result<Vec<(&'static str, Vec<Brace>)>> {
        Ok(owner_collections(kind, tree)?
            .into_iter()
            .filter(|(class, _, _)| *class != TEMPLATES)
            .map(|(class, _, rows)| (class, rows.to_vec()))
            .collect())
    };
    ensure!(
        ordinary(before)? == ordinary(after)?,
        "owned Template transition changes an unrelated member collection"
    );
    Ok(())
}

struct Leaf {
    header: RootLeafAddition,
    physical: BTreeSet<String>,
    is_schema: bool,
    has_body: bool,
}

fn verify_leaf(
    graph: &Graph,
    stored: &Stored<'_>,
    versions: &ConfigurationVersions,
    resources: &ExistingResourceInventory,
    owner: &str,
    id: &str,
) -> Result<Leaf> {
    let tree = descriptor(graph, stored, TEMPLATE_KIND, id)?;
    let facts = owned_template_service_facts(&tree)?;
    ensure!(facts.header.uuid == id, "owned Template identity differs");
    let kind = TemplateKind::parse(facts.template_type.context("owned template type missing")?)?;
    let suffix = body_row_suffix(TEMPLATE_KIND).context("owned Template body route missing")?;
    let body = format!("{id}.{suffix}");
    let physical = owner_census(stored, id);
    ensure!(
        physical.contains(id)
            && physical == owner_census(&versions.entries, id)
            && physical.iter().all(|name| name == id || name == &body),
        "owned Template physical/version census differs"
    );
    if let Some(bytes) = stored.get(&body) {
        resources.validate_optional_owned_template_body(&body, owner, suffix, bytes)?;
    }
    Ok(Leaf {
        header: RootLeafAddition {
            member: RootMember {
                uuid: id.to_owned(),
                class: TEMPLATES.to_owned(),
            },
            name: facts.header.name,
            synonyms: super::escaped_synonyms(facts.header.synonym),
            flags: (0, 0),
        },
        has_body: physical.contains(&body),
        physical,
        is_schema: kind == TemplateKind::DataCompositionSchema,
    })
}

fn validate_registry_leaf(registry: &[u8], owner: &str, leaf: &Leaf) -> Result<()> {
    let main = si::parse(registry)?;
    let index = main
        .index_of(&leaf.header.member.uuid)
        .context("owned Template is absent from active registry")?;
    let record = &main.records[index];
    ensure!(
        record.parent == owner
            && main.classes[record.kind] == TEMPLATES
            && main.subtree_end(index) == index + 1,
        "active Template registry record is not a declared owned leaf"
    );
    let expected = NewRecord {
        uuid: leaf.header.member.uuid.clone(),
        parent: owner.to_owned(),
        kind: record.kind,
        name: leaf.header.name.clone(),
        synonyms: leaf.header.synonyms.clone(),
        flags: leaf.header.flags,
    };
    ensure!(
        &registry[record.start..record.end] == expected.render(main.eol).as_bytes(),
        "active Template registry record differs from descriptor"
    );
    Ok(())
}

fn schema_reference(
    kind: &str,
    facts: &ObjectFacts,
    leaves: &BTreeMap<String, Leaf>,
) -> Result<Option<Brace>> {
    if kind != REPORT_KIND {
        return Ok(None);
    }
    let id = facts
        .slot(ibcmd_restructure::service_cache::REPORT_MAIN_SCHEMA_PROPERTY)?
        .as_atom()
        .context("invalid Report schema reference")?;
    ensure!(
        id == NIL_UUID
            || leaves
                .get(id)
                .is_some_and(|leaf| leaf.is_schema && leaf.has_body),
        "Report main schema must bind its declared complete composition body"
    );
    let entry = HelpProps::nonpersistent_entry(facts)?;
    let (_, reference) = entry
        .props
        .into_iter()
        .find(|(key, _)| key == REPORT_COMPOSITION_PROPERTY)
        .context("Report HelpProps schema slot missing")?;
    Ok(Some(reference))
}

fn reconcile_schema_reference(
    help: &mut HelpProps,
    owner: &str,
    before: Option<Brace>,
    after: Option<Brace>,
) -> Result<()> {
    let (Some(before), Some(after)) = (before, after) else {
        return Ok(());
    };
    let mut matching = help.entries.iter_mut().filter(|entry| entry.key == owner);
    let entry = matching.next().context("Report HelpProps owner missing")?;
    ensure!(
        matching.next().is_none(),
        "ambiguous Report HelpProps owner"
    );
    let mut slots = entry
        .props
        .iter_mut()
        .filter(|(key, _)| key == REPORT_COMPOSITION_PROPERTY);
    let (_, prior) = slots
        .next()
        .context("Report HelpProps schema slot missing")?;
    ensure!(
        slots.next().is_none() && *prior == before,
        "Report HelpProps schema reference does not bind active descriptor"
    );
    *prior = after;
    Ok(())
}

/// All unrelated logical rows must stay unchanged. Registry leaf edits and
/// Report reference effects derive only from the complete retained graph.
pub fn project_existing_owned_templates(
    input: &ExistingOwnedTemplatesInput<'_>,
) -> Result<ExistingOwnedTemplatesProjection> {
    let old_graph = Graph::bind(input.before, input.profile)?;
    let new_graph = Graph::bind(input.effective, input.profile)?;
    ensure!(
        old_graph.root == new_graph.root,
        "owned Template transition changes Configuration"
    );
    let old = super::normalized("active owned Template", input.before)?;
    let new = super::normalized("effective owned Template", input.effective)?;
    let old_versions = versions(&old)?;
    let new_versions = versions(&new)?;
    let old_resources = ExistingResourceInventory::from_effective(input.before, input.profile)?;
    let new_resources = ExistingResourceInventory::from_effective(input.effective, input.profile)?;
    let mut changed = BTreeSet::new();
    for name in old
        .keys()
        .chain(new.keys().filter(|name| !old.contains_key(*name)))
    {
        if [configuration_rows::VERSIONS, configuration_rows::DELETED].contains(&name.as_str()) {
            continue;
        }
        if !same_row(old.get(name), new.get(name))? {
            changed.insert(name.clone());
        }
    }
    let original_registry = inflate_complete_row(input.registry)?;
    let original_help = inflate_complete_row(input.help_props)?;
    let mut registry = original_registry.clone();
    let mut help = HelpProps::parse(&original_help)?;
    let prior_help = help.clone();
    let mut proof = ExistingOwnedTemplatesProjection {
        registry: ServiceRow {
            name: rows::REGISTRY.to_owned(),
            bytes: Vec::new(),
        },
        help_props: ServiceRow {
            name: rows::HELP_PROPS.to_owned(),
            bytes: Vec::new(),
        },
        owner_descriptors: BTreeSet::new(),
        added_rows: BTreeSet::new(),
        removed_rows: BTreeSet::new(),
        changed_templates: BTreeSet::new(),
        new_bodies: BTreeSet::new(),
        changed_bodies: BTreeSet::new(),
        registration_free_node_ids: registration_free_nodes(&old_graph, &old)?,
    };
    for (kind, ids) in old_graph
        .facts
        .children
        .iter()
        .filter(|(kind, _)| owned_template_owner_supported(kind))
    {
        for owner in ids {
            let old_tree = parse_row_strict(&inflate_complete_row(
                old.get(owner).context("retained Template owner missing")?,
            )?)?;
            let new_tree = parse_row_strict(&inflate_complete_row(
                new.get(owner)
                    .context("retained Template owner missing from stage")?,
            )?)?;
            let old_ids = super::resources::owned_template_ids(kind, &old_tree)?;
            let new_ids = super::resources::owned_template_ids(kind, &new_tree)?;
            let templates = old_ids
                .iter()
                .chain(&new_ids)
                .cloned()
                .collect::<BTreeSet<_>>();
            let selected = changed.iter().any(|name| {
                name == owner
                    || templates.contains(name.split_once('.').map_or(name.as_str(), |(id, _)| id))
            });
            if !selected {
                continue;
            }
            ensure!(
                descriptor(&old_graph, &old, kind, owner)? == old_tree
                    && descriptor(&new_graph, &new, kind, owner)? == new_tree,
                "owner descriptor roundtrip differs"
            );
            verify_owner_delta(kind, &old_tree, &new_tree)?;
            if changed.remove(owner) {
                proof.owner_descriptors.insert(owner.clone());
            }
            let prior = old_ids
                .iter()
                .map(|id| {
                    Ok((
                        id.clone(),
                        verify_leaf(&old_graph, &old, &old_versions, &old_resources, owner, id)?,
                    ))
                })
                .collect::<Result<BTreeMap<_, _>>>()?;
            let next = new_ids
                .iter()
                .map(|id| {
                    Ok((
                        id.clone(),
                        verify_leaf(&new_graph, &new, &new_versions, &new_resources, owner, id)?,
                    ))
                })
                .collect::<Result<BTreeMap<_, _>>>()?;
            ensure!(
                prior.len() == old_ids.len() && next.len() == new_ids.len(),
                "duplicate Template membership"
            );
            let mut additions = Vec::new();
            let mut headers = Vec::new();
            for id in templates {
                let before = prior.get(&id);
                let after = next.get(&id);
                if let Some(leaf) = before {
                    validate_registry_leaf(&registry, owner, leaf)?;
                } else {
                    owner_absent(&old, &old_versions, &id)?;
                }
                if after.is_none() {
                    owner_absent(&new, &new_versions, &id)?;
                }
                let empty = BTreeSet::new();
                let old_names = before.map_or(&empty, |leaf| &leaf.physical);
                let new_names = after.map_or(&empty, |leaf| &leaf.physical);
                proof
                    .added_rows
                    .extend(new_names.difference(old_names).cloned());
                proof
                    .removed_rows
                    .extend(old_names.difference(new_names).cloned());
                let suffix =
                    body_row_suffix(TEMPLATE_KIND).context("owned Template body route missing")?;
                let body = format!("{id}.{suffix}");
                if !old_names.contains(&body) && new_names.contains(&body) {
                    proof.new_bodies.insert(body);
                } else if old_names.contains(&body)
                    && new_names.contains(&body)
                    && changed.contains(&body)
                {
                    proof.changed_bodies.insert(body);
                }
                if changed.remove(&id) {
                    proof.changed_templates.insert(id.clone());
                }
                for row in old_names.union(new_names) {
                    changed.remove(row);
                }
                match (before, after) {
                    (None, Some(leaf)) => additions.push(leaf.header.clone()),
                    (Some(a), Some(b)) if a.header != b.header => {
                        headers.push((a.header.clone(), b.header.clone()))
                    }
                    _ => {}
                }
            }
            let old_members = direct_members(owner, kind, &old_tree)?;
            let new_members = direct_members(owner, kind, &new_tree)?;
            registry =
                si::edit_owned_leaf_headers(&registry, &old_graph.facts.uuid, owner, &headers)?;
            registry = si::transition_owned_leaves(
                &registry,
                &old_graph.facts.uuid,
                owner,
                &old_members,
                &new_members,
                &additions,
            )?;
            let old_ref = schema_reference(kind, &ObjectFacts::parse(kind, &old_tree)?, &prior)?;
            let new_ref = schema_reference(kind, &ObjectFacts::parse(kind, &new_tree)?, &next)?;
            reconcile_schema_reference(&mut help, owner, old_ref, new_ref)?;
        }
    }
    ensure!(
        changed.is_empty(),
        "unrelated row changes in owned Template projection: {changed:?}"
    );
    ensure!(
        !proof.owner_descriptors.is_empty()
            || !proof.added_rows.is_empty()
            || !proof.removed_rows.is_empty()
            || !proof.changed_templates.is_empty()
            || !proof.changed_bodies.is_empty(),
        "no owned Template lifecycle delta"
    );
    proof.registry.bytes = if registry == original_registry {
        input.registry.to_vec()
    } else {
        deflate(&registry)?
    };
    proof.help_props.bytes = if help == prior_help {
        input.help_props.to_vec()
    } else {
        deflate(&help.render())?
    };
    Ok(proof)
}
