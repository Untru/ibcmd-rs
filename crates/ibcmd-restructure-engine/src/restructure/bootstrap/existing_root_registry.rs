//! Registry projection from complete, source-bound stored generations.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::bodies::rights::initial::{self as rights, Layout as Role};
use ibcmd_metadata_model::metadata_model::{
    common::{Header, validate_registry_identity},
    compile_descriptor,
    export::object_names,
    root::export::configuration_nonmembership_unchanged,
    websocket_client::WebSocketClient,
    xml::MetadataXml,
};
use ibcmd_restructure::{
    brace::parse_row_strict,
    configuration_service::{ConfigurationVersions, inflate_complete_row, parse_versions_plain},
    service_cache::{WebSocketClientLayout, configuration_rows},
};

use super::{BootstrapProfile, ServiceRow, closed_descriptors::Graph};
use crate::{
    restructure::{
        caches::{
            registry::REGISTRY_ROW,
            root::{collections, kind_of_class},
        },
        names::deflate,
    },
    si::{self, NewRecord, RootLeafAddition, RootMember},
};

/// A registry edit is not evidence that associated state may be changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RootLeafService {
    /// The measured descriptor envelope has no additional body or
    /// first-publication runtime record. This is not publication admission.
    RegistryOnly,
    RoleSecurity {
        has_body: bool,
    },
    WebSocketRuntime {
        predefined: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootLeafChange {
    pub uuid: String,
    pub kind: String,
    pub service: RootLeafService,
}

pub struct ExistingRootRegistryInput<'a> {
    /// Complete packed logical row inventories, not just changed descriptors.
    pub before: &'a BTreeMap<String, Vec<u8>>,
    pub effective: &'a BTreeMap<String, Vec<u8>>,
    /// Exact packed active registry, never the expected postimage.
    pub registry: &'a [u8],
    pub profile: BootstrapProfile,
}

#[derive(Debug)]
pub struct ExistingRootRegistryProjection {
    pub registry: ServiceRow,
    pub added: Vec<RootLeafChange>,
    pub removed: Vec<RootLeafChange>,
    /// A separate typed Configuration transition is needed (for example
    /// default Role references). It is not implicit in this cache edit.
    pub root_nonmembership_changed: bool,
}

fn memberships(graph: &Graph) -> Result<Vec<RootMember>> {
    let mut classes = BTreeMap::new();
    for collection in collections(&graph.root) {
        let kind = kind_of_class(&collection.class).context("unknown root registry class")?;
        ensure!(
            classes.insert(kind, collection.class).is_none(),
            "ambiguous root registry class binding"
        );
    }
    let mut result = Vec::new();
    for (kind, ids) in &graph.facts.children {
        let class = classes
            .get(kind.as_str())
            .context("root member has no registry class")?;
        result.extend(ids.iter().map(|uuid| RootMember {
            uuid: uuid.clone(),
            class: class.clone(),
        }));
    }
    Ok(result)
}

fn versions(stored: &BTreeMap<String, &Vec<u8>>) -> Result<ConfigurationVersions> {
    let plain = inflate_complete_row(
        stored
            .get(configuration_rows::VERSIONS)
            .context("root registry input lacks version census")?,
    )?;
    // Keep the actual native version protocol, also requiring complete text.
    parse_row_strict(&plain)?;
    parse_versions_plain(&plain)
}

fn owner_census<V>(map: &BTreeMap<String, V>, owner: &str) -> BTreeSet<String> {
    let prefix = format!("{owner}.");
    let mut result = map
        .range(prefix.clone()..)
        .take_while(|(name, _)| name.starts_with(&prefix))
        .map(|(name, _)| name.clone())
        .collect::<BTreeSet<_>>();
    if map.contains_key(owner) {
        result.insert(owner.to_owned());
    }
    result
}

fn owner_absent(
    stored: &BTreeMap<String, &Vec<u8>>,
    versions: &ConfigurationVersions,
    owner: &str,
) -> Result<()> {
    ensure!(
        owner_census(stored, owner).is_empty() && owner_census(&versions.entries, owner).is_empty(),
        "absent root member retains a descriptor, body or version identity"
    );
    Ok(())
}

fn verify_leaf(
    graph: &Graph,
    stored: &BTreeMap<String, &Vec<u8>>,
    versions: &ConfigurationVersions,
    member: &RootMember,
    role_targets: Option<&rights::Inventory>,
) -> Result<(RootLeafAddition, RootLeafChange)> {
    let kind = kind_of_class(&member.class).context("unknown root leaf family")?;
    ensure!(
        super::registry_only::admitted(kind) || kind == Role::KIND,
        "root member {kind} has no measured leaf registry projection"
    );
    let (path, xml) = graph.descriptor(&member.uuid)?;
    let element = MetadataXml::parse(xml)?;
    let object = element.object()?;
    let header = super::restore_projected_header(Header::from_properties(
        object
            .attr("uuid")
            .context("leaf descriptor UUID missing")?,
        object
            .child("Properties")
            .context("leaf descriptor properties missing")?,
    ));
    ensure!(
        header.uuid == member.uuid && object.name == kind,
        "root leaf descriptor identity differs from membership"
    );
    validate_registry_identity(&header.name, &header.synonym)?;
    let tree = parse_row_strict(&inflate_complete_row(
        stored
            .get(&member.uuid)
            .context("root leaf descriptor row missing")?,
    )?)?;
    let identities = object_names(kind, &tree)?;
    ensure!(
        identities.uuid == member.uuid
            && identities.children.is_empty()
            && identities.types.is_empty()
            && identities.type_definition.is_none()
            && object
                .child("ChildObjects")
                .is_none_or(|child| child.children.is_empty()),
        "root leaf descriptor owns unrepresented children or generated identities"
    );
    // Exact stored AST roundtrip against the complete closed graph; do not
    // infer an accepted envelope from the fields emitted by an exporter.
    let compiled = compile_descriptor(kind, path, xml, &graph.compiler)?;
    ensure!(
        parse_row_strict(&compiled)? == tree,
        "root leaf has unrepresented stored descriptor fields or layout"
    );
    let physical = owner_census(stored, &member.uuid);
    ensure!(
        physical == owner_census(&versions.entries, &member.uuid)
            && physical.contains(&member.uuid),
        "root leaf physical body and version census disagree"
    );
    let service = if kind == Role::KIND {
        let body = format!("{}.{}", member.uuid, Role::BODY_SUFFIX);
        ensure!(
            physical
                .iter()
                .all(|name| name == &member.uuid || name == &body),
            "Role owns unmeasured auxiliary rows"
        );
        let has_body = physical.contains(&body);
        if has_body {
            rights::validate_plaintext(
                &inflate_complete_row(stored[&body])?,
                role_targets.context("missing complete Role target graph")?,
            )?;
        }
        RootLeafService::RoleSecurity { has_body }
    } else {
        ensure!(
            physical.len() == 1,
            "root leaf owns an unmeasured auxiliary body"
        );
        if kind == WebSocketClientLayout::KIND {
            RootLeafService::WebSocketRuntime {
                predefined: WebSocketClient::from_brace(&tree)?.predefined,
            }
        } else {
            RootLeafService::RegistryOnly
        }
    };
    Ok((
        RootLeafAddition {
            member: member.clone(),
            name: header.name,
            synonyms: super::escaped_synonyms(header.synonym),
            flags: (0, 0),
        },
        RootLeafChange {
            uuid: member.uuid.clone(),
            kind: kind.to_owned(),
            service,
        },
    ))
}

fn hidden_identity_alias(graph: &Graph, selected: &BTreeSet<&str>) -> Result<()> {
    let index = &graph.compiler.index;
    ensure!(
        graph
            .secondary_ids
            .iter()
            .all(|id| !selected.contains(id.as_str()))
            && index
                .children
                .values()
                .all(|id| !selected.contains(id.as_str()))
            && index
                .generated_types
                .values()
                .all(|id| !selected.contains(id.type_id.as_str())
                    && !selected.contains(id.value_id.as_str())),
        "root leaf aliases a contained, inline or generated identity"
    );
    Ok(())
}

pub fn project_existing_root_registry(
    input: &ExistingRootRegistryInput<'_>,
) -> Result<ExistingRootRegistryProjection> {
    let previous = Graph::bind(input.before, input.profile)?;
    let effective = Graph::bind(input.effective, input.profile)?;
    ensure!(
        previous.facts.uuid == effective.facts.uuid
            && previous.facts.module_group_uuid == effective.facts.module_group_uuid
            && previous.facts.compatibility == effective.facts.compatibility,
        "root registry projection changed configuration identity or layout"
    );
    let before = memberships(&previous)?;
    let after = memberships(&effective)?;
    let old_ids = before
        .iter()
        .map(|member| member.uuid.as_str())
        .collect::<BTreeSet<_>>();
    let next_ids = after
        .iter()
        .map(|member| member.uuid.as_str())
        .collect::<BTreeSet<_>>();
    let added = next_ids
        .difference(&old_ids)
        .copied()
        .collect::<BTreeSet<_>>();
    let removed = old_ids
        .difference(&next_ids)
        .copied()
        .collect::<BTreeSet<_>>();
    let selected = added.union(&removed).copied().collect::<BTreeSet<_>>();
    hidden_identity_alias(&previous, &selected)?;
    hidden_identity_alias(&effective, &selected)?;
    let old_stored = super::normalized("active root registry", input.before)?;
    let new_stored = super::normalized("effective root registry", input.effective)?;
    let old_versions = versions(&old_stored)?;
    let new_versions = versions(&new_stored)?;
    let old_targets = before
        .iter()
        .any(|member| {
            removed.contains(member.uuid.as_str())
                && kind_of_class(&member.class) == Some(Role::KIND)
        })
        .then(|| super::roles::inventory(&previous.compiler, &previous.files))
        .transpose()?;
    let new_targets = after
        .iter()
        .any(|member| {
            added.contains(member.uuid.as_str()) && kind_of_class(&member.class) == Some(Role::KIND)
        })
        .then(|| super::roles::inventory(&effective.compiler, &effective.files))
        .transpose()?;
    // This is a dedicated membership projection. Other changed descriptor
    // or asset bodies must be represented by their own transition.
    let ordinary_service = [
        configuration_rows::ROOT,
        configuration_rows::VERSION,
        configuration_rows::VERSIONS,
        configuration_rows::DELETED,
    ];
    for name in old_stored.keys().chain(
        new_stored
            .keys()
            .filter(|name| !old_stored.contains_key(*name)),
    ) {
        let owner = name
            .split_once('.')
            .map_or(name.as_str(), |(owner, _)| owner);
        if name == &previous.facts.uuid
            || ordinary_service.contains(&name.as_str())
            || selected.contains(owner)
        {
            continue;
        }
        let left = old_stored
            .get(name)
            .context("unrelated stored row disappeared from membership projection")?;
        let right = new_stored
            .get(name)
            .context("unrelated stored row appeared in membership projection")?;
        ensure!(
            left == right || inflate_complete_row(left)? == inflate_complete_row(right)?,
            "unrelated stored row {name} changed in membership projection"
        );
    }
    let registry = inflate_complete_row(input.registry)?;
    let main = si::parse(&registry)?;
    let mut removals = Vec::new();
    for member in before
        .iter()
        .filter(|member| removed.contains(member.uuid.as_str()))
    {
        owner_absent(&new_stored, &new_versions, &member.uuid)?;
        let (leaf, change) = verify_leaf(
            &previous,
            &old_stored,
            &old_versions,
            member,
            old_targets.as_ref(),
        )?;
        let index = main
            .index_of(&member.uuid)
            .context("removed leaf missing from active registry")?;
        let record = &main.records[index];
        let expected = NewRecord {
            uuid: member.uuid.clone(),
            parent: previous.facts.uuid.clone(),
            kind: record.kind,
            name: leaf.name,
            synonyms: leaf.synonyms,
            flags: leaf.flags,
        };
        ensure!(
            &registry[record.start..record.end] == expected.render(main.eol).as_bytes(),
            "active root leaf registry record differs from its verified descriptor"
        );
        removals.push(change);
    }
    let mut additions = Vec::new();
    let mut changes = Vec::new();
    for member in after
        .iter()
        .filter(|member| added.contains(member.uuid.as_str()))
    {
        owner_absent(&old_stored, &old_versions, &member.uuid)?;
        let (leaf, change) = verify_leaf(
            &effective,
            &new_stored,
            &new_versions,
            member,
            new_targets.as_ref(),
        )?;
        additions.push(leaf);
        changes.push(change);
    }
    let result =
        si::transition_root_leaves(&registry, &previous.facts.uuid, &before, &after, &additions)?;
    let bytes = if result == registry {
        input.registry.to_vec()
    } else {
        deflate(&result)?
    };
    Ok(ExistingRootRegistryProjection {
        registry: ServiceRow {
            name: REGISTRY_ROW.to_owned(),
            bytes,
        },
        added: changes,
        removed: removals,
        root_nonmembership_changed: !configuration_nonmembership_unchanged(
            &previous.root,
            &effective.root,
        )?,
    })
}
