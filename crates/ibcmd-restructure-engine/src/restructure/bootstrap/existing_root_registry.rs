//! Registry projection from complete, source-bound stored generations.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::bodies::rights::initial::{self as rights, Layout as Role};
use ibcmd_compiler_families::compiler::bodies::style::{self, Layout as Style, StyleItemKind};
use ibcmd_compiler_families::compiler::families::assets::{
    SourceAssetRegistry, SourceAssetRole, decode_picture,
};
use ibcmd_metadata_model::metadata_model::{
    bodies_rows::body_row_suffix,
    common::{CommonFormServiceFacts, Header, validate_registry_identity},
    compile_descriptor,
    export::{ExportContext, object_names},
    root::export::{
        configuration_default_role_ids, configuration_nonmembership_except_default_roles_unchanged,
        configuration_nonmembership_unchanged,
    },
    websocket_client::WebSocketClient,
    xml::MetadataXml,
};
use ibcmd_restructure::{
    brace::{Brace, parse_row_strict},
    configuration_service::{ConfigurationVersions, inflate_complete_row, parse_versions_plain},
    service_cache::{
        COMMON_FORM_KIND, COMMON_MODULE_KIND, COMMON_PICTURE_KIND, COMMON_TEMPLATE_KIND,
        WebSocketClientLayout, configuration_rows,
    },
};

use super::{
    BootstrapProfile, ServiceRow,
    closed_descriptors::Graph,
    forms::retained::{CommonFormCacheGraph, CommonFormCacheTransition},
};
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
    /// A Style has an optional, versioned typed body. Its dependency
    /// graph is checked independently of the registry header.
    StyleResource {
        has_body: bool,
    },
    CommonTemplateResource {
        has_body: bool,
    },
    CommonPictureResource {
        has_body: bool,
    },
    CommonModuleResource {
        has_body: bool,
    },
    /// Unlike a plain resource, membership and retained descriptor changes
    /// have a distinct form-type/presentation service obligation.
    CommonFormResource {
        has_body: bool,
        facts: Box<CommonFormServiceFacts>,
    },
    RoleSecurity {
        has_body: bool,
    },
    /// A retained FunctionalOption owns a distinct inverse cache, even
    /// when its exact descriptor comparison is storage-structure neutral.
    FunctionalOptionContent,
    WebSocketRuntime {
        predefined: bool,
    },
    /// A ScheduledJob edit has a separate physical instance and definition
    /// census and transition obligation; it is never registry-only.
    ScheduledJobRuntime {
        defaults: Box<super::scheduled_jobs::Job>,
    },
}

impl RootLeafService {
    pub fn optional_family(&self) -> Option<&'static str> {
        match self {
            Self::StyleResource { .. } => Some(Style::KIND),
            Self::CommonTemplateResource { .. } => Some(COMMON_TEMPLATE_KIND),
            Self::CommonPictureResource { .. } => Some(COMMON_PICTURE_KIND),
            Self::CommonModuleResource { .. } => Some(COMMON_MODULE_KIND),
            Self::CommonFormResource { .. } => Some(COMMON_FORM_KIND),
            Self::RoleSecurity { .. } => Some(Role::KIND),
            _ => None,
        }
    }

    pub fn optional_body(&self) -> Option<(&'static str, bool)> {
        if let Self::ScheduledJobRuntime { defaults } = self {
            return Some((
                ibcmd_restructure::scheduled_jobs::JobLayout::SCHEDULE_BODY_SUFFIX,
                defaults.has_schedule(),
            ));
        }
        let has_body = match self {
            Self::StyleResource { has_body }
            | Self::CommonTemplateResource { has_body }
            | Self::CommonPictureResource { has_body }
            | Self::CommonModuleResource { has_body }
            | Self::CommonFormResource { has_body, .. }
            | Self::RoleSecurity { has_body } => *has_body,
            _ => return None,
        };
        optional_root_leaf_body_suffix(self.optional_family()?).map(|suffix| (suffix, has_body))
    }
}

/// The exact typed optional-body route shared by the held backend planners.
/// A family having a source asset alone does not imply these lifecycle
/// semantics; the complete root projection must also prove the transition.
pub fn optional_root_leaf_body_suffix(kind: &str) -> Option<&'static str> {
    match kind {
        Role::KIND => Some(Role::BODY_SUFFIX),
        Style::KIND => Some(Style::SUFFIX),
        COMMON_TEMPLATE_KIND => body_row_suffix(kind),
        COMMON_PICTURE_KIND => SourceAssetRegistry
            .route(kind, SourceAssetRole::Picture)?
            .suffix()
            .strip_prefix('.'),
        COMMON_MODULE_KIND => SourceAssetRegistry
            .route(kind, SourceAssetRole::Module)?
            .suffix()
            .strip_prefix('.'),
        COMMON_FORM_KIND => common_form_body_suffix(),
        super::scheduled_jobs::KIND => {
            Some(ibcmd_restructure::scheduled_jobs::JobLayout::SCHEDULE_BODY_SUFFIX)
        }
        _ => None,
    }
}

fn common_form_body_suffix() -> Option<&'static str> {
    SourceAssetRegistry
        .route(COMMON_FORM_KIND, SourceAssetRole::FormModule)?
        .suffix()
        .strip_prefix('.')
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootLeafChange {
    pub uuid: String,
    pub kind: String,
    pub service: RootLeafService,
}

/// A retained identity, including separate body and registry-header facts.
/// These describe the source delta; they do not admit runtime/security writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootLeafModification {
    pub before: RootLeafChange,
    pub after: RootLeafChange,
    pub before_name: String,
    pub after_name: String,
    pub descriptor_changed: bool,
    pub body_changed: bool,
    pub registry_header_changed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootDefaultRoleChange {
    pub before: Vec<String>,
    pub after: Vec<String>,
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
    pub modified: Vec<RootLeafModification>,
    /// Retained SessionParameter/DocumentNumerator descriptors whose exact
    /// raw graph has no external metadata dependency and whose ordered
    /// stored UUID reference census is unchanged. Backend allocation and
    /// cache absence remain separate preimages to be proved before apply.
    pub dependency_free_property_ids: BTreeSet<String>,
    pub default_roles: Option<RootDefaultRoleChange>,
    /// A separate typed Configuration transition is needed (for example
    /// default Role references). It is not implicit in this cache edit.
    pub root_nonmembership_changed: bool,
    pub other_root_nonmembership_changed: bool,
    /// Non-distributed retained ExchangePlan owners; None requires the
    /// separate configuration registration transition. Bind this census
    /// to physical DBNames and backend table facts before publication.
    pub registration_free_node_ids: Option<BTreeSet<String>>,
    /// Every active ScheduledJob definition, including removed owners,
    /// bound to the active root cohort. Empty for a first member addition.
    pub scheduled_jobs: Vec<super::scheduled_jobs::Job>,
    /// Exact published logical visibility/programmatic store definitions. Backend-held
    /// physical verification is mandatory before a plan may publish.
    pub functional_option_stores: Vec<ibcmd_restructure::schema::PhysicalTable>,
    /// Exact same-family root permutation, with no changed membership.
    pub functional_option_order_changed: bool,
    common_form_caches: Option<CommonFormCacheTransition>,
    functional_option_cache: Option<FunctionalOptionCacheTransition>,
}

#[derive(Debug)]
struct FunctionalOptionCacheTransition {
    before: Vec<u8>,
    after: Vec<u8>,
}

fn uuid_atoms(tree: &Brace) -> Vec<uuid::Uuid> {
    let mut result = Vec::new();
    let mut pending = vec![tree];
    while let Some(node) = pending.pop() {
        match node {
            Brace::List(items) => pending.extend(items.iter().rev()),
            // A stored metadata reference is a UUID atom. A quoted string
            // that happens to display a UUID is not an identity edge.
            Brace::Atom(value) => {
                if let Ok(id) = uuid::Uuid::parse_str(value) {
                    result.push(id);
                }
            }
            Brace::Str(_) => {}
        }
    }
    result
}

fn dependency_free_property_ids(
    previous: &Graph,
    effective: &Graph,
    old: &BTreeMap<String, &Vec<u8>>,
    new: &BTreeMap<String, &Vec<u8>>,
    modifications: &[RootLeafModification],
) -> Result<BTreeSet<String>> {
    let candidates = modifications
        .iter()
        .filter(|entry| {
            matches!(
                entry.before.kind.as_str(),
                ibcmd_restructure::service_cache::SESSION_PARAMETER_KIND
                    | ibcmd_restructure::service_cache::DOCUMENT_NUMERATOR_KIND
            ) && entry.descriptor_changed
                && !entry.body_changed
                && entry.before == entry.after
        })
        .map(|entry| uuid::Uuid::parse_str(&entry.before.uuid))
        .collect::<std::result::Result<BTreeSet<_>, _>>()?;
    if candidates.is_empty() {
        return Ok(BTreeSet::new());
    }
    let mut admitted = candidates.clone();
    let mut references = BTreeMap::new();
    for (graph, rows, prior) in [(previous, old, true), (effective, new, false)] {
        // Root membership declares each selected leaf once. A second raw
        // identity occurrence is an independent Configuration dependency.
        let root = uuid_atoms(&graph.root);
        admitted.retain(|id| root.iter().filter(|found| *found == id).count() == 1);
        for owner in graph.descriptor_ids().filter(|id| *id != graph.facts.uuid) {
            let owner_id = uuid::Uuid::parse_str(owner)?;
            let raw = rows
                .get(owner)
                .context("dependency census descriptor absent")?;
            let tree = parse_row_strict(&inflate_complete_row(raw)?)?;
            let identities = uuid_atoms(&tree);
            for referenced in &identities {
                if referenced != &owner_id && candidates.contains(referenced) {
                    admitted.remove(referenced);
                }
            }
            if candidates.contains(&owner_id) {
                // Retain exact ordered referenced type identities, not just
                // their set: changes to the type dependency graph need their
                // own service transition even when the leaf owns no table.
                if prior {
                    references.insert(owner_id, identities);
                } else if references.get(&owner_id) != Some(&identities) {
                    admitted.remove(&owner_id);
                }
            }
        }
    }
    Ok(admitted.into_iter().map(|id| id.to_string()).collect())
}

impl ExistingRootRegistryProjection {
    pub fn has_common_form_cache_transition(&self) -> bool {
        self.common_form_caches.is_some()
    }
    /// Bind the exact active cache preimages to any CommonForm transition.
    /// No SQL or File storage mutations are performed by this projection.
    pub fn plan_common_form_caches(
        &self,
        help_props: &[u8],
        synonyms: &[u8],
    ) -> Result<Vec<ServiceRow>> {
        self.common_form_caches
            .as_ref()
            .map_or_else(|| Ok(Vec::new()), |plan| plan.plan(help_props, synonyms))
    }

    pub fn has_functional_option_cache_transition(&self) -> bool {
        self.functional_option_cache.is_some()
    }

    /// Prove the complete pre-existing inverse map before selecting its
    /// replacement. Retain the original stored stream when unchanged.
    pub fn plan_functional_option_cache(&self, active: &[u8]) -> Result<Option<ServiceRow>> {
        let Some(transition) = &self.functional_option_cache else {
            return Ok(None);
        };
        ensure!(
            inflate_complete_row(active)? == transition.before,
            "active FunctionalOption inverse cache differs from its complete registry/descriptor graph"
        );
        if transition.before == transition.after {
            return Ok(None);
        }
        Ok(Some(ServiceRow {
            name: ibcmd_restructure::service_cache::CACHE_CF8B5E0F.to_owned(),
            bytes: deflate(&transition.after)?,
        }))
    }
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

pub(super) fn versions(stored: &BTreeMap<String, &Vec<u8>>) -> Result<ConfigurationVersions> {
    let plain = inflate_complete_row(
        stored
            .get(configuration_rows::VERSIONS)
            .context("root registry input lacks version census")?,
    )?;
    // Keep the actual native version protocol, also requiring complete text.
    parse_row_strict(&plain)?;
    parse_versions_plain(&plain)
}

pub(super) fn owner_census<V>(map: &BTreeMap<String, V>, owner: &str) -> BTreeSet<String> {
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

pub(super) fn owner_absent(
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

fn verify_roles(
    graph: &Graph,
    stored: &BTreeMap<String, &Vec<u8>>,
    versions: &ConfigurationVersions,
) -> Result<BTreeMap<String, bool>> {
    let owners = graph
        .facts
        .children
        .iter()
        .filter(|(kind, _)| kind == Role::KIND)
        .flat_map(|(_, ids)| ids.iter())
        .collect::<Vec<_>>();
    if owners.is_empty() {
        return Ok(BTreeMap::new());
    }
    let targets = super::roles::inventory(&graph.compiler, &graph.files)?;
    let mut result = BTreeMap::new();
    for owner in owners {
        let physical = owner_census(stored, owner);
        let body = format!("{owner}.{}", Role::BODY_SUFFIX);
        ensure!(
            physical == owner_census(&versions.entries, owner) && physical.contains(owner),
            "Role physical body and version census disagree"
        );
        ensure!(
            physical.iter().all(|name| name == owner || name == &body),
            "Role owns unmeasured auxiliary rows"
        );
        let has_body = physical.contains(&body);
        if has_body {
            rights::validate_plaintext(&inflate_complete_row(stored[&body])?, &targets)
                .with_context(|| {
                    format!("Role {owner} Rights body does not bind this generation's graph")
                })?;
        }
        ensure!(
            result.insert(owner.clone(), has_body).is_none(),
            "duplicate Role owner"
        );
    }
    Ok(result)
}

/// A retained Style body can depend on a leaf even when no byte of the
/// body itself is staged. Rebind those references to each closed graph
/// whenever the StyleItem cohort changes.
fn verify_style_bodies(
    graph: &Graph,
    stored: &BTreeMap<String, &Vec<u8>>,
    versions: &ConfigurationVersions,
) -> Result<()> {
    let mut items = BTreeMap::new();
    for owner in graph
        .facts
        .children
        .iter()
        .filter(|(kind, _)| kind == Style::ITEM_KIND)
        .flat_map(|(_, ids)| ids)
    {
        let (_, xml) = graph.descriptor(owner)?;
        let document = MetadataXml::parse(xml)?;
        let kind = match document
            .object()?
            .child("Properties")
            .and_then(|node| node.child_text("Type"))
        {
            Some(Style::XML_COLOR) => StyleItemKind::Color,
            Some(Style::XML_FONT) => StyleItemKind::Font,
            Some(Style::XML_BORDER) => StyleItemKind::Border,
            _ => anyhow::bail!("unrepresented StyleItem type in existing registry projection"),
        };
        ensure!(
            items.insert(owner.clone(), kind).is_none(),
            "duplicate StyleItem identity in registry graph"
        );
    }
    for owner in graph
        .facts
        .children
        .iter()
        .filter(|(kind, _)| kind == Style::KIND)
        .flat_map(|(_, ids)| ids)
    {
        let body = format!("{owner}.{}", Style::SUFFIX);
        let physical = owner_census(stored, owner);
        ensure!(
            physical == owner_census(&versions.entries, owner) && physical.contains(owner),
            "Style physical body and version census disagree"
        );
        ensure!(
            physical.iter().all(|name| name == owner || name == &body),
            "Style owns unmeasured auxiliary rows"
        );
        if physical.contains(&body) {
            style::validate_plaintext(
                &inflate_complete_row(stored[&body])?,
                graph.compiler.is_xml_2_21(),
                &|id| items.get(id).copied(),
            )
            .with_context(|| {
                format!("Style {owner} body does not bind this generation's StyleItem inventory")
            })?;
        }
    }
    Ok(())
}

pub(super) fn same_row(left: Option<&&Vec<u8>>, right: Option<&&Vec<u8>>) -> Result<bool> {
    match (left, right) {
        (None, None) => Ok(true),
        (Some(a), Some(b)) => Ok(a == b || inflate_complete_row(a)? == inflate_complete_row(b)?),
        _ => Ok(false),
    }
}

fn supported_root_leaf_kind(kind: &str) -> bool {
    super::registry_only::admitted(kind)
        || optional_root_leaf_body_suffix(kind).is_some()
        || kind == COMMON_FORM_KIND
        || kind == super::scheduled_jobs::KIND
        || kind == super::functional_options::KIND
}

fn verify_leaf(
    graph: &Graph,
    stored: &BTreeMap<String, &Vec<u8>>,
    versions: &ConfigurationVersions,
    member: &RootMember,
    role_bodies: &BTreeMap<String, bool>,
) -> Result<(RootLeafAddition, RootLeafChange)> {
    let kind = kind_of_class(&member.class).context("unknown root leaf family")?;
    ensure!(
        supported_root_leaf_kind(kind),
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
        RootLeafService::RoleSecurity {
            has_body: *role_bodies
                .get(&member.uuid)
                .context("missing verified Role body census")?,
        }
    } else if kind == Style::KIND {
        let body = format!("{}.{}", member.uuid, Style::SUFFIX);
        ensure!(
            physical
                .iter()
                .all(|name| name == &member.uuid || name == &body),
            "Style leaf owns an unmeasured auxiliary body"
        );
        RootLeafService::StyleResource {
            has_body: physical.contains(&body),
        }
    } else if kind == COMMON_TEMPLATE_KIND {
        let suffix =
            body_row_suffix(kind).context("CommonTemplate family has no declared body route")?;
        let body = format!("{}.{suffix}", member.uuid);
        ensure!(
            physical
                .iter()
                .all(|name| name == &member.uuid || name == &body),
            "CommonTemplate leaf owns an unmeasured auxiliary body"
        );
        RootLeafService::CommonTemplateResource {
            has_body: physical.contains(&body),
        }
    } else if kind == COMMON_PICTURE_KIND {
        let suffix = optional_root_leaf_body_suffix(kind)
            .context("CommonPicture family has no declared picture route")?;
        let body = format!("{}.{suffix}", member.uuid);
        ensure!(
            physical
                .iter()
                .all(|name| name == &member.uuid || name == &body),
            "CommonPicture leaf owns an unmeasured auxiliary body"
        );
        if let Some(bytes) = stored.get(&body) {
            // Bind complete compression framing before the typed picture
            // reader validates the image container.
            inflate_complete_row(bytes)?;
            decode_picture(bytes)
                .context("CommonPicture body does not match its native picture envelope")?;
        }
        RootLeafService::CommonPictureResource {
            has_body: physical.contains(&body),
        }
    } else if kind == COMMON_MODULE_KIND {
        let suffix = optional_root_leaf_body_suffix(kind)
            .context("CommonModule family has no declared module route")?;
        let body = format!("{}.{suffix}", member.uuid);
        ensure!(
            physical
                .iter()
                .all(|name| name == &member.uuid || name == &body),
            "CommonModule leaf owns an unmeasured auxiliary body"
        );
        if let Some(bytes) = stored.get(&body) {
            super::validate_module_payload(bytes)
                .context("CommonModule body does not match its native module envelope")?;
        }
        RootLeafService::CommonModuleResource {
            has_body: physical.contains(&body),
        }
    } else if kind == COMMON_FORM_KIND {
        let suffix =
            common_form_body_suffix().context("CommonForm family has no declared form route")?;
        let body = format!("{}.{suffix}", member.uuid);
        let facts = super::forms::decode(xml)?;
        ensure!(
            physical
                .iter()
                .all(|name| name == &member.uuid || name == &body),
            "CommonForm leaf owns an unmeasured auxiliary body"
        );
        if let Some(bytes) = stored.get(&body) {
            // The same first-publication reader validates the complete
            // managed-form payload against the closed descriptor graph.
            ensure!(
                facts.is_managed,
                "ordinary CommonForm body validation is not implemented"
            );
            super::forms::validate_body(bytes, &ExportContext::from_descriptors(&graph.compiler))
                .context("CommonForm body does not match its declared bundle")?;
        }
        RootLeafService::CommonFormResource {
            has_body: physical.contains(&body),
            facts: Box::new(facts),
        }
    } else if kind == super::scheduled_jobs::KIND {
        let body = format!(
            "{}{}",
            member.uuid,
            ibcmd_restructure::scheduled_jobs::JobLayout::SCHEDULE_STORAGE_SUFFIX
        );
        ensure!(
            physical
                .iter()
                .all(|name| name == &member.uuid || name == &body),
            "ScheduledJob leaf owns an unmeasured auxiliary body"
        );
        RootLeafService::ScheduledJobRuntime {
            defaults: Box::new(super::scheduled_jobs::decode(
                &tree,
                xml,
                &header,
                &graph.compiler,
                stored.get(&body).map(|bytes| bytes.as_slice()),
            )?),
        }
    } else {
        ensure!(
            physical.len() == 1,
            "root leaf owns an unmeasured auxiliary body"
        );
        if kind == WebSocketClientLayout::KIND {
            RootLeafService::WebSocketRuntime {
                predefined: WebSocketClient::from_brace(&tree)?.predefined,
            }
        } else if kind == super::functional_options::KIND {
            super::functional_options::decode(xml, &header, &graph.compiler)?;
            RootLeafService::FunctionalOptionContent
        } else {
            RootLeafService::RegistryOnly
        }
    };
    let flags = match &service {
        RootLeafService::CommonFormResource { facts, .. } => super::forms::registry_flags(facts),
        _ => (0, 0),
    };
    Ok((
        RootLeafAddition {
            member: member.clone(),
            name: header.name,
            synonyms: super::escaped_synonyms(header.synonym),
            flags,
        },
        RootLeafChange {
            uuid: member.uuid.clone(),
            kind: kind.to_owned(),
            service,
        },
    ))
}

/// Bind all declared options and all referenced target identities through
/// the complete closed descriptor graph and actual registry preorder. A
/// removed target cannot vanish silently behind an unchanged option row.
fn functional_option_cache_from_graph(
    graph: &Graph,
    stored: &BTreeMap<String, &Vec<u8>>,
    versions: &ConfigurationVersions,
    members: &[RootMember],
    roles: &BTreeMap<String, bool>,
    registry: &[u8],
) -> Result<Vec<u8>> {
    let registry = si::parse(registry)?;
    let classes = registry
        .records
        .iter()
        .enumerate()
        .map(|(position, record)| {
            Ok((
                uuid::Uuid::parse_str(&record.uuid)?,
                (
                    registry
                        .classes
                        .get(record.kind)
                        .context("FunctionalOption registry class missing")?
                        .as_str(),
                    position,
                ),
            ))
        })
        .collect::<Result<BTreeMap<_, _>>>()?;
    ensure!(
        classes.len() == registry.records.len(),
        "duplicate FunctionalOption registry identity"
    );
    let mut options = Vec::new();
    for member in members
        .iter()
        .filter(|member| kind_of_class(&member.class) == Some(super::functional_options::KIND))
    {
        let (_, change) = verify_leaf(graph, stored, versions, member, roles)?;
        ensure!(
            change.service == RootLeafService::FunctionalOptionContent,
            "FunctionalOption route mismatch"
        );
        let (_, xml) = graph.descriptor(&member.uuid)?;
        let document = MetadataXml::parse(xml)?;
        let object = document.object()?;
        let header = Header::from_properties(
            object
                .attr("uuid")
                .context("FunctionalOption UUID missing")?,
            object
                .child("Properties")
                .context("FunctionalOption properties absent")?,
        );
        options.push(super::functional_options::decode(
            xml,
            &header,
            &graph.compiler,
        )?);
    }
    super::functional_options::content_cache(&options, &classes)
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
    project_existing_root_registry_with_option_stores(input, None)
}

pub fn project_existing_root_registry_with_option_stores(
    input: &ExistingRootRegistryInput<'_>,
    store_inputs: Option<&super::FunctionalOptionStoreInputs<'_>>,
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
    let mut selected = added.union(&removed).copied().collect::<BTreeSet<_>>();
    let option_class = before
        .iter()
        .find(|member| kind_of_class(&member.class) == Some(super::functional_options::KIND))
        .map(|member| member.class.as_str());
    let functional_option_order_changed = added.is_empty()
        && removed.is_empty()
        && before != after
        && before.iter().zip(&after).all(|(old, new)| {
            old == new
                || (Some(old.class.as_str()) == option_class
                    && Some(new.class.as_str()) == option_class)
        });
    let reordered = if functional_option_order_changed {
        before
            .iter()
            .zip(&after)
            .filter_map(|(old, new)| (old != new).then_some(old.uuid.as_str()))
            .collect::<BTreeSet<_>>()
    } else {
        BTreeSet::new()
    };
    selected.extend(reordered.iter().copied());
    let old_stored = super::normalized("active root registry", input.before)?;
    let new_stored = super::normalized("effective root registry", input.effective)?;
    let old_versions = versions(&old_stored)?;
    let new_versions = versions(&new_stored)?;
    let before_members = before
        .iter()
        .map(|member| (member.uuid.as_str(), member))
        .collect::<BTreeMap<_, _>>();
    let after_members = after
        .iter()
        .map(|member| (member.uuid.as_str(), member))
        .collect::<BTreeMap<_, _>>();
    let mut modified = BTreeSet::new();
    // Root leaves with independently verified descriptor/body changes may
    // retain their identity. All other changed rows still require another
    // typed transition; neither a suffix nor a version change authorizes it.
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
            || added.contains(owner)
            || removed.contains(owner)
        {
            continue;
        }
        if same_row(old_stored.get(name), new_stored.get(name))? {
            continue;
        }
        let Some(member) = before_members.get(owner) else {
            anyhow::bail!("unrelated stored row {name} changed in membership projection");
        };
        ensure!(
            after_members.get(owner) == Some(member)
                && kind_of_class(&member.class).is_some_and(supported_root_leaf_kind),
            "unrelated stored row {name} changed in membership projection"
        );
        modified.insert(member.uuid.as_str());
    }
    selected.extend(modified.iter().copied());
    hidden_identity_alias(&previous, &selected)?;
    hidden_identity_alias(&effective, &selected)?;
    // A retained Rights body cannot silently keep a reference to a removed
    // or renamed target. Validate all declared Role bodies in each graph,
    // even if the Role itself is not one of the edited root leaves.
    let old_roles = verify_roles(&previous, &old_stored, &old_versions)?;
    let new_roles = verify_roles(&effective, &new_stored, &new_versions)?;
    if selected.iter().any(|owner| {
        before_members
            .get(*owner)
            .or_else(|| after_members.get(*owner))
            .is_some_and(|member| {
                matches!(
                    kind_of_class(&member.class),
                    Some(Style::ITEM_KIND | Style::KIND)
                )
            })
    }) {
        verify_style_bodies(&previous, &old_stored, &old_versions)?;
        verify_style_bodies(&effective, &new_stored, &new_versions)?;
    }
    // A Template body has a codec selected by its declared type, not
    // by its filename. Validate all selected root template bodies in both
    // complete generations, including those that will be removed.
    if selected.iter().any(|owner| {
        before_members
            .get(*owner)
            .or_else(|| after_members.get(*owner))
            .is_some_and(|member| kind_of_class(&member.class) == Some(COMMON_TEMPLATE_KIND))
    }) {
        let suffix = body_row_suffix(COMMON_TEMPLATE_KIND)
            .context("CommonTemplate family has no body route")?;
        for (packed, members, stored) in [
            (input.before, &before_members, &old_stored),
            (input.effective, &after_members, &new_stored),
        ] {
            let resources =
                super::ExistingResourceInventory::from_effective(packed, input.profile)?;
            for owner in &selected {
                if members.get(*owner).is_some_and(|member| {
                    kind_of_class(&member.class) == Some(COMMON_TEMPLATE_KIND)
                }) {
                    let body = format!("{owner}.{suffix}");
                    ensure!(
                        resources.kind(&body) == Some(COMMON_TEMPLATE_KIND),
                        "CommonTemplate resource does not bind the declared owner"
                    );
                    if let Some(bytes) = stored.get(&body) {
                        resources.validate_optional_root_body(
                            &body,
                            COMMON_TEMPLATE_KIND,
                            suffix,
                            bytes,
                        )?;
                    }
                }
            }
        }
    }
    let registry = inflate_complete_row(input.registry)?;
    let main = si::parse(&registry)?;
    for member in before
        .iter()
        .filter(|member| reordered.contains(member.uuid.as_str()))
    {
        let (leaf, _) = verify_leaf(&previous, &old_stored, &old_versions, member, &old_roles)?;
        verify_leaf(&effective, &new_stored, &new_versions, member, &new_roles)?;
        let index = main
            .index_of(&member.uuid)
            .context("reordered leaf missing from active registry")?;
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
            "active reordered registry record differs from its verified descriptor"
        );
    }
    let mut removals = Vec::new();
    let mut option_locations = BTreeMap::new();
    let mut removed_options = BTreeSet::new();
    for member in before
        .iter()
        .filter(|member| removed.contains(member.uuid.as_str()))
    {
        owner_absent(&new_stored, &new_versions, &member.uuid)?;
        let (leaf, change) =
            verify_leaf(&previous, &old_stored, &old_versions, member, &old_roles)?;
        if change.kind == super::functional_options::KIND {
            super::functional_options::include_location(
                &mut option_locations,
                &parse_row_strict(&inflate_complete_row(old_stored[&member.uuid])?)?,
            )?;
            removed_options.insert(uuid::Uuid::parse_str(&member.uuid)?);
        }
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
        let (leaf, change) =
            verify_leaf(&effective, &new_stored, &new_versions, member, &new_roles)?;
        if change.kind == super::functional_options::KIND {
            super::functional_options::include_location(
                &mut option_locations,
                &parse_row_strict(&inflate_complete_row(new_stored[&member.uuid])?)?,
            )?;
        }
        additions.push(leaf);
        changes.push(change);
    }
    let mut modifications = Vec::new();
    let mut headers = Vec::new();
    let mut verified_flag_changes = BTreeSet::new();
    for member in after
        .iter()
        .filter(|member| modified.contains(member.uuid.as_str()))
    {
        let (old_leaf, old_change) =
            verify_leaf(&previous, &old_stored, &old_versions, member, &old_roles)?;
        let (new_leaf, new_change) =
            verify_leaf(&effective, &new_stored, &new_versions, member, &new_roles)?;
        let descriptor_changed =
            !same_row(old_stored.get(&member.uuid), new_stored.get(&member.uuid))?;
        let body_changed = if let Some((suffix, _)) = old_change.service.optional_body() {
            let body = format!("{}.{suffix}", member.uuid);
            !same_row(old_stored.get(&body), new_stored.get(&body))?
        } else {
            false
        };
        if old_change.kind == super::functional_options::KIND {
            let stored_tree = |inventory: &BTreeMap<String, &Vec<u8>>| -> Result<_> {
                parse_row_strict(&inflate_complete_row(inventory[&member.uuid])?)
            };
            ensure!(
                descriptor_changed && !body_changed,
                "FunctionalOption must change its retained descriptor only"
            );
            let prior = stored_tree(&old_stored)?;
            let next = stored_tree(&new_stored)?;
            if super::functional_options::require_retained_fields_only(&prior, &next)? {
                super::functional_options::include_location(&mut option_locations, &prior)?;
                super::functional_options::include_location(&mut option_locations, &next)?;
            }
        }
        if old_change.kind == super::scheduled_jobs::KIND {
            let stored_tree = |inventory: &BTreeMap<String, &Vec<u8>>| -> Result<_> {
                parse_row_strict(&inflate_complete_row(inventory[&member.uuid])?)
            };
            super::scheduled_jobs::require_retained_fields_only(
                &stored_tree(&old_stored)?,
                &stored_tree(&new_stored)?,
            )?;
        }
        ensure!(
            descriptor_changed || body_changed,
            "retained root leaf change has no verified descriptor or body delta"
        );
        if old_leaf.flags != new_leaf.flags {
            let common_form = matches!(
                old_change.service,
                RootLeafService::CommonFormResource { .. }
            ) && matches!(
                new_change.service,
                RootLeafService::CommonFormResource { .. }
            );
            ensure!(
                common_form,
                "root leaf flags changed without verified CommonForm facts"
            );
            verified_flag_changes.insert(member.uuid.clone());
        }
        modifications.push(RootLeafModification {
            before: old_change,
            after: new_change,
            before_name: old_leaf.name.clone(),
            after_name: new_leaf.name.clone(),
            descriptor_changed,
            body_changed,
            registry_header_changed: old_leaf != new_leaf,
        });
        headers.push((old_leaf, new_leaf));
    }
    let edited = if headers.is_empty() {
        registry.clone()
    } else {
        si::edit_root_leaf_headers_with_flags(
            &registry,
            &previous.facts.uuid,
            &headers,
            &verified_flag_changes,
        )?
    };
    let result = if functional_option_order_changed {
        si::reorder_root_leaf_family(
            &edited,
            &previous.facts.uuid,
            &before,
            &after,
            option_class.context("reordered FunctionalOption class absent")?,
        )?
    } else {
        si::transition_root_leaves(&edited, &previous.facts.uuid, &before, &after, &additions)?
    };
    let changed_forms = changes
        .iter()
        .chain(&removals)
        .chain(modifications.iter().map(|change| &change.after))
        .filter(|change| change.kind == COMMON_FORM_KIND)
        .map(|change| change.uuid.clone())
        .collect::<BTreeSet<_>>();
    let common_form_caches = if changed_forms.is_empty() {
        None
    } else {
        Some(CommonFormCacheTransition {
            before: CommonFormCacheGraph::bind(&previous, &registry)?,
            after: CommonFormCacheGraph::bind(&effective, &result)?,
            changed: changed_forms,
        })
    };
    let functional_option_changed = functional_option_order_changed
        || modifications
            .iter()
            .any(|change| change.before.kind == super::functional_options::KIND)
        || !option_locations.is_empty();
    if !removed_options.is_empty() {
        for id in effective.descriptor_ids() {
            let tree = parse_row_strict(&inflate_complete_row(new_stored.get(id).context(
                "effective descriptor missing during FunctionalOption reference census",
            )?)?)?;
            ensure!(
                uuid_atoms(&tree)
                    .iter()
                    .all(|uuid| !removed_options.contains(uuid)),
                "effective descriptor still refers to a removed FunctionalOption"
            );
        }
    }
    let functional_option_stores = if option_locations.is_empty() {
        Vec::new()
    } else {
        super::functional_option_stores::plan(
            &previous,
            &effective,
            &old_stored,
            &new_stored,
            &option_locations,
            store_inputs.context(
                "FunctionalOption membership/Location requires a complete logical store proof",
            )?,
        )?
    };
    let has_functional_options = before
        .iter()
        .any(|member| kind_of_class(&member.class) == Some(super::functional_options::KIND));
    let functional_option_cache = if functional_option_changed
        || (has_functional_options && (!added.is_empty() || !removed.is_empty()))
    {
        Some(FunctionalOptionCacheTransition {
            before: functional_option_cache_from_graph(
                &previous,
                &old_stored,
                &old_versions,
                &before,
                &old_roles,
                &registry,
            )?,
            after: functional_option_cache_from_graph(
                &effective,
                &new_stored,
                &new_versions,
                &after,
                &new_roles,
                &result,
            )?,
        })
    } else {
        None
    };
    let bytes = if result == registry {
        input.registry.to_vec()
    } else {
        deflate(&result)?
    };
    let mut scheduled_jobs = Vec::new();
    let job_edits = || {
        changes
            .iter()
            .chain(&removals)
            .chain(modifications.iter().map(|change| &change.before))
    };
    if job_edits().any(|change| change.kind == super::scheduled_jobs::KIND) {
        ensure!(
            job_edits().all(|change| change.kind == super::scheduled_jobs::KIND)
                && configuration_nonmembership_unchanged(&previous.root, &effective.root)?,
            "ScheduledJob edit mixes another configuration lifecycle"
        );
        let cohort = before
            .iter()
            .filter(|member| kind_of_class(&member.class) == Some(super::scheduled_jobs::KIND))
            .collect::<Vec<_>>();
        let identities = cohort
            .iter()
            .map(|member| member.uuid.as_str())
            .collect::<BTreeSet<_>>();
        hidden_identity_alias(&previous, &identities)?;
        hidden_identity_alias(&effective, &identities)?;
        for member in cohort {
            let (leaf, change) =
                verify_leaf(&previous, &old_stored, &old_versions, member, &old_roles)?;
            let index = main
                .index_of(&member.uuid)
                .context("retained ScheduledJob missing from active registry")?;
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
                "retained ScheduledJob registry record differs from its verified descriptor"
            );
            let RootLeafService::ScheduledJobRuntime { defaults } = change.service else {
                anyhow::bail!("missing retained ScheduledJob defaults");
            };
            scheduled_jobs.push(*defaults);
        }
    }
    let dependency_free_property_ids = dependency_free_property_ids(
        &previous,
        &effective,
        &old_stored,
        &new_stored,
        &modifications,
    )?;
    Ok(ExistingRootRegistryProjection {
        registry: ServiceRow {
            name: REGISTRY_ROW.to_owned(),
            bytes,
        },
        added: changes,
        removed: removals,
        modified: modifications,
        scheduled_jobs,
        functional_option_stores,
        functional_option_order_changed,
        dependency_free_property_ids,
        registration_free_node_ids: super::exchange_plans::registration_free_nodes(
            &previous,
            &old_stored,
        )?,
        common_form_caches,
        functional_option_cache,
        default_roles: {
            let before = configuration_default_role_ids(&previous.root)?;
            let after = configuration_default_role_ids(&effective.root)?;
            (before != after).then_some(RootDefaultRoleChange { before, after })
        },
        root_nonmembership_changed: !configuration_nonmembership_unchanged(
            &previous.root,
            &effective.root,
        )?,
        other_root_nonmembership_changed:
            !configuration_nonmembership_except_default_roles_unchanged(
                &previous.root,
                &effective.root,
            )?,
    })
}
