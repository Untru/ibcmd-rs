//! Immutable root-leaf registry projection of a real staged generation.
//! It is not an apply executor and grants no permission to publish security,
//! runtime, schema or extension changes.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_apply_check::apply_check::{ObjectOp, Reason, ReasonClass, RuleId, Verdict};
use ibcmd_module_blob::DeletedEntryKind;
use ibcmd_restructure::names::EXCHANGE_NODE_KIND;
use ibcmd_restructure::service_cache::{
    COMMON_FORM_KIND, COMMON_MODULE_KIND, COMMON_PICTURE_KIND, COMMON_TEMPLATE_KIND,
    CONFIGURATION_KIND, EXCHANGE_PLAN_KIND, FUNCTIONAL_OPTION_KIND, configuration_rows as rows,
    rows::{HELP_PROPS, REGISTRY, SYNONYMS},
};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapProfile, ExistingRootRegistryInput, ExistingRootRegistryProjection,
    FunctionalOptionStoreInputs, RootLeafService, ServiceRow, is_registry_only_root_leaf_kind,
    optional_root_leaf_body_suffix, project_existing_root_registry_with_option_stores,
};

use super::check::Rows;
use crate::snapshot::{ActiveConfiguration, ConfigurationSnapshot};

#[derive(Debug)]
pub struct RootRegistryStageProjection {
    source_fingerprint: [u8; 32],
    pub registry: ExistingRootRegistryProjection,
    pub common_form_caches: Vec<ServiceRow>,
    pub functional_option_cache: Option<ServiceRow>,
    pub added_rows: BTreeSet<String>,
    pub removed_rows: BTreeSet<String>,
    pub palette_version_changed: bool,
    /// Keep the measured staging protocol kinds separate from physical rows.
    pub deleted_entries: Vec<(String, DeletedEntryKind)>,
}

impl RootRegistryStageProjection {
    /// A retained Rights edit (including verified optional body membership)
    /// changes effective permissions but neither Role identities nor stored
    /// user assignments. Other security transitions retain their separate
    /// admission and recovery contract.
    pub(crate) fn preserves_role_assignments(&self) -> bool {
        let registry = &self.registry;
        if self.palette_version_changed
            || !registry.added.is_empty()
            || !registry.removed.is_empty()
            || registry.default_roles.is_some()
            || registry.root_nonmembership_changed
            || registry.functional_option_order_changed
            || registry.modified.is_empty()
        {
            return false;
        }
        let mut added_bodies = BTreeSet::new();
        let mut removed_bodies = BTreeSet::new();
        for change in &registry.modified {
            if change.before.uuid != change.after.uuid
                || change.before.kind != change.after.kind
                || change.before_name != change.after_name
                || change.descriptor_changed
                || change.registry_header_changed
                || !change.body_changed
                || !matches!(change.before.service, RootLeafService::RoleSecurity { .. })
                || !matches!(change.after.service, RootLeafService::RoleSecurity { .. })
            {
                return false;
            }
            match (
                change.before.service.optional_body(),
                change.after.service.optional_body(),
            ) {
                (Some((old, false)), Some((new, true))) if old == new => {
                    if !added_bodies.insert(format!("{}.{new}", change.after.uuid)) {
                        return false;
                    }
                }
                (Some((old, true)), Some((new, false))) if old == new => {
                    if !removed_bodies.insert(format!("{}.{old}", change.before.uuid)) {
                        return false;
                    }
                }
                (Some((old, true)), Some((new, true))) if old == new => {}
                _ => return false,
            }
        }
        self.added_rows == added_bodies && self.removed_rows == removed_bodies
    }
}

/// Held backend verification of exact existing visibility/programmatic store definitions.
/// The complete source fingerprint prevents using a census of another
/// staged configuration or published allocation.
#[derive(Clone, Debug)]
pub(crate) struct FunctionalOptionStoreCensus {
    source: [u8; 32],
    definitions: Vec<ibcmd_restructure::schema::PhysicalTable>,
}

impl FunctionalOptionStoreCensus {
    pub(crate) fn read(
        source: &ConfigurationSnapshot,
        profile: BootstrapProfile,
        mut verify: impl FnMut(&ibcmd_restructure::schema::PhysicalTable) -> Result<()>,
    ) -> Result<Option<Self>> {
        if !functional_option_hints(source)?.1 {
            return Ok(None);
        }
        let definitions = project_root_registry_stage(source, profile)?
            .registry
            .functional_option_stores;
        if definitions.is_empty() {
            return Ok(None);
        }
        for definition in &definitions {
            verify(definition)?;
        }
        Ok(Some(Self {
            source: source.fingerprint()?,
            definitions,
        }))
    }

    pub(super) fn require(
        &self,
        source: &ConfigurationSnapshot,
        definitions: &[ibcmd_restructure::schema::PhysicalTable],
    ) -> Result<()> {
        ensure!(
            self.source == source.fingerprint()? && self.definitions == definitions,
            "FunctionalOption physical store census belongs to another publication snapshot"
        );
        Ok(())
    }
}

/// The physical relation namespace of an allocated exchange-plan Node.
/// Include every suffix of a numbered main relation so stale subtables
/// cannot disappear from the inventory by having an unexpected name.
fn numbered_node_name(name: &str) -> bool {
    name.to_ascii_lowercase()
        .strip_prefix(&EXCHANGE_NODE_KIND.to_ascii_lowercase())
        .is_some_and(|tail| tail.as_bytes().first().is_some_and(u8::is_ascii_digit))
}

pub(crate) fn is_node_relation(name: &str) -> bool {
    name.strip_prefix('_').is_some_and(numbered_node_name)
}

/// Complete held backend census of the physical Node relation namespace;
/// preserve the observed spelling for SQL Server transaction locks.
#[derive(Clone, Debug)]
pub(crate) struct NodeRelationCensus(BTreeMap<String, String>);

impl NodeRelationCensus {
    pub(crate) fn read<'a>(names: impl IntoIterator<Item = &'a str>) -> Result<Self> {
        let mut relations = BTreeMap::new();
        for name in names.into_iter().filter(|name| is_node_relation(name)) {
            ensure!(
                relations
                    .insert(name.to_ascii_lowercase(), name.to_owned())
                    .is_none(),
                "ambiguous case-insensitive physical Node relation: {name}"
            );
        }
        Ok(Self(relations))
    }

    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.0.values().map(String::as_str)
    }

    #[cfg(test)]
    pub(crate) fn from_fixture_schema(source: &ConfigurationSnapshot) -> Result<Self> {
        let relations = node_schema_relations(source)?;
        Self::read(relations.values().flatten().map(String::as_str))
    }
}

/// Read only the relation identities from the published logical schema.
/// Ordinary registry/cache transitions preserve the existing physical
/// field layout; they need not reconstruct unmodified field/index types.
fn node_schema_relations(
    source: &ConfigurationSnapshot,
) -> Result<BTreeMap<u64, BTreeSet<String>>> {
    use ibcmd_restructure::schema::DbSchema;
    ibcmd_restructure::brace::parse_row_strict(&source.published_schema)?;
    let schema = DbSchema::parse(&source.published_schema)?;
    let mut nodes = BTreeMap::new();
    for position in 0..schema.len() {
        if !numbered_node_name(schema.name_at(position)?) {
            continue;
        }
        let view = schema.view(position)?;
        let number = view.number()?;
        ensure!(
            number > 0
                && view.name() == format!("{EXCHANGE_NODE_KIND}{number}")
                && view.is_object_table()
                && view.owner_name().is_empty(),
            "DBSchema Node main relation name, number or type differs"
        );
        let mut relations = BTreeSet::from([format!("_{}", view.name())]);
        for sub in view.subtables()? {
            ensure!(
                sub.is_subtable()
                    && sub.owner_name() == view.name()
                    && relations.insert(format!("_{}_{}", view.name(), sub.name())),
                "DBSchema Node subtable is duplicated or has a different owner or type"
            );
        }
        ensure!(
            nodes.insert(number, relations).is_none(),
            "duplicate DBSchema Node number"
        );
    }
    Ok(nodes)
}

/// Bind the descriptor's complete non-distributed ExchangePlan census to
/// DBNames, the owner-specific NamesTables entries, the published schema,
/// and the exact held physical relation inventory. Configuration change
/// registration absence is a separate backend observation.
pub(crate) fn registrationless_node_scope(
    source: &ConfigurationSnapshot,
    expected: Option<&BTreeSet<String>>,
    physical: Option<&NodeRelationCensus>,
) -> Result<bool> {
    let Some(expected) = expected else {
        return Ok(false);
    };
    node_namespace(source, expected, physical, false)
}

/// The same ownership/layout proof is required when a distributed plan has
/// an allocated singleton configuration change register. This does not prove
/// the runtime register is empty or grant permission to publish it.
pub(super) fn node_namespace(
    source: &ConfigurationSnapshot,
    expected: &BTreeSet<String>,
    physical: Option<&NodeRelationCensus>,
    distributed: bool,
) -> Result<bool> {
    if source.params.iter().any(|row| {
        row.name.to_ascii_lowercase().starts_with(
            &ibcmd_restructure::service_cache::DB_NAMES_EXTENSION_PREFIX.to_ascii_lowercase(),
        )
    }) {
        return Ok(false);
    }
    let bytes = Rows::new(&source.params)
        .stored(ibcmd_restructure::service_cache::DB_NAMES)
        .context("registration-free DBNames absent")?;
    use ibcmd_restructure::{
        brace::parse_row_strict,
        configuration_service::inflate_complete_row,
        names::{CONFIG_CHANGE_REGISTER_KIND, DbNames},
        service_cache::rows::NAMES_TABLES,
    };
    use ibcmd_restructure_engine::restructure::caches::names_tables::NamesTables;
    let plain = inflate_complete_row(&bytes)?;
    parse_row_strict(&plain)?;
    let names = DbNames::parse(&plain)?;
    let mut allocated = BTreeMap::new();
    let mut numbers = BTreeSet::new();
    let mut register = None;
    for entry in names.entries {
        if entry.kind == CONFIG_CHANGE_REGISTER_KIND
            && (!distributed
                || entry.uuid != ibcmd_restructure::brace::NIL_UUID
                || entry.number == 0
                || entry.number > names.max
                || register.replace(entry.number).is_some())
        {
            return Ok(false);
        }
        if entry.kind == EXCHANGE_NODE_KIND
            && (entry.number == 0
                || entry.number > names.max
                || allocated.insert(entry.uuid, entry.number).is_some()
                || !numbers.insert(entry.number))
        {
            return Ok(false);
        }
    }
    if distributed != register.is_some() || register.is_some_and(|number| numbers.contains(&number))
    {
        return Ok(false);
    }
    if allocated.keys().ne(expected.iter()) {
        return Ok(false);
    }
    if physical.is_none() {
        // The original no-Node synthetic checks have no backend table
        // inventory. Never infer absence for an actual Node scope.
        return Ok(!distributed && allocated.is_empty());
    }

    let bytes = Rows::new(&source.params)
        .stored(NAMES_TABLES)
        .context("registration-free NamesTables absent")?;
    let plain = inflate_complete_row(&bytes)?;
    parse_row_strict(&plain)?;
    let names_tables = NamesTables::parse(&plain)?;
    let mut table_allocations = BTreeMap::new();
    let owner_prefix = format!("{EXCHANGE_PLAN_KIND}.");
    for entry in names_tables.entries {
        if !(entry.name.starts_with(&owner_prefix)
            || entry
                .table
                .as_ref()
                .is_some_and(|table| numbered_node_name(&table.sql))
            || allocated.contains_key(&entry.object))
        {
            continue;
        }
        let Some(table) = entry.table else {
            return Ok(false);
        };
        if !entry.name.starts_with(&owner_prefix)
            || table.sql != format!("{EXCHANGE_NODE_KIND}{}", table.number)
            || table_allocations
                .insert(entry.object, table.number)
                .is_some()
        {
            return Ok(false);
        }
    }
    if table_allocations != allocated {
        return Ok(false);
    }
    let schema = node_schema_relations(source)?;
    if schema.keys().ne(numbers.iter()) {
        return Ok(false);
    }
    let declared = NodeRelationCensus::read(schema.values().flatten().map(String::as_str))?;
    if let Some(number) = register {
        let mut published = ibcmd_restructure::schema::DbSchema::parse(&source.published_schema)?;
        if published.remove(CONFIG_CHANGE_REGISTER_KIND)?
            != ibcmd_restructure::schema::configuration_change_entry(number)?
        {
            return Ok(false);
        }
    }
    Ok(physical.is_some_and(|actual| actual.0.keys().eq(declared.0.keys())))
}

impl RootRegistryStageProjection {
    pub fn source_fingerprint(&self) -> [u8; 32] {
        self.source_fingerprint
    }

    /// An isolated replacement of an existing optional resource body proves the
    /// registry and cache preimages but must not change them. Do not impose
    /// the structural extension-scope requirement on this ordinary copy.
    fn require_retained_root_resource_body_only(
        &self,
        source: &ConfigurationSnapshot,
    ) -> Result<()> {
        let params = Rows::new(&source.params);
        let form_changed = self
            .registry
            .modified
            .iter()
            .any(|change| change.before.kind == COMMON_FORM_KIND);
        ensure!(
            self.added_rows.is_empty()
                && self.removed_rows.is_empty()
                && self.deleted_entries.is_empty()
                && !self.palette_version_changed
                && self.registry.added.is_empty()
                && self.registry.removed.is_empty()
                && !self.registry.root_nonmembership_changed
                && self.registry.default_roles.is_none()
                && !self.registry.modified.is_empty()
                && self.registry.modified.iter().all(|change| {
                    change.before == change.after
                        && ROOT_RESOURCE_KINDS.contains(&change.before.kind.as_str())
                        && change.body_changed
                        && !change.descriptor_changed
                        && !change.registry_header_changed
                        && change
                            .before
                            .service
                            .optional_body()
                            .is_some_and(|(_, present)| present)
                })
                && params.stored(REGISTRY).as_ref() == Some(&self.registry.registry.bytes)
                && self.functional_option_cache.is_none()
                && self.common_form_caches.len() == if form_changed { 2 } else { 0 }
                && self
                    .common_form_caches
                    .iter()
                    .all(|row| { params.stored(&row.name).as_ref() == Some(&row.bytes) }),
            "retained root resource body replacement changes registry membership or service bytes"
        );
        Ok(())
    }
}

/// Nonstructural retained leaf candidates still need the complete source
/// projection. A harmless checker result alone is not a service plan.
pub(crate) fn storage_neutral_property_reason(reason: &Reason) -> bool {
    use ibcmd_restructure::service_cache::{
        DOCUMENT_NUMERATOR_KIND, DOCUMENT_NUMERATOR_NUMBER_LENGTH_PROPERTY_PATH,
        SESSION_PARAMETER_KIND, SESSION_PARAMETER_TYPE_PROPERTY_PATH,
    };
    reason.rule == RuleId::PropertyNotCovered
        && reason.class == ReasonClass::Structure
        && match reason.kind.as_str() {
            SESSION_PARAMETER_KIND => reason
                .path_names()
                .starts_with(SESSION_PARAMETER_TYPE_PROPERTY_PATH),
            DOCUMENT_NUMERATOR_KIND => {
                reason.path_names() == DOCUMENT_NUMERATOR_NUMBER_LENGTH_PROPERTY_PATH
            }
            _ => false,
        }
}

pub(crate) fn retained_leaf_candidate(verdict: &Verdict) -> bool {
    if verdict.incomplete
        || verdict.needs_restructuring == verdict.reasons.is_empty()
        || !verdict.reasons.iter().all(storage_neutral_property_reason)
        || verdict.stats.unreadable != 0
        || verdict.stats.format_upgrades != 0
        || verdict.stats.added_files != 0
        || verdict.stats.removed_files != 0
        || verdict.stats.eds_service_changes != 0
    {
        return false;
    }
    let mut changed = verdict
        .objects
        .iter()
        .filter(|object| object.changes != 0)
        .peekable();
    changed.peek().is_some()
        && changed.all(|object| {
            object.op == ObjectOp::Changed
                && is_registry_only_root_leaf_kind(&object.kind)
                && (object.class.is_none()
                    || (object.class == Some(ReasonClass::Structure)
                        && verdict.reasons.iter().any(|reason| {
                            reason.kind == object.kind
                                && reason.file_name.eq_ignore_ascii_case(&object.file_name)
                        })))
        })
        && verdict.reasons.iter().all(|reason| {
            verdict.objects.iter().any(|object| {
                object.changes != 0
                    && object.op == ObjectOp::Changed
                    && object.kind == reason.kind
                    && object.file_name.eq_ignore_ascii_case(&reason.file_name)
            })
        })
}

/// The descriptor graph establishes lack of metadata dependencies. Bind
/// that conclusion to every held allocation and service-cache preimage as
/// well; a cached or allocated identity must never be treated as neutral.
fn verify_property_service_preimage(
    source: &ConfigurationSnapshot,
    ids: &BTreeSet<String>,
) -> Result<()> {
    use ibcmd_restructure::{
        brace::{Brace, parse_row_strict},
        names::DbNames,
        service_cache::{CACHE_ORDER, DB_NAMES, SI_SUFFIX},
    };
    let selected = ids
        .iter()
        .map(|id| uuid::Uuid::parse_str(id))
        .collect::<std::result::Result<BTreeSet<_>, _>>()?;
    let excludes = |tree: &Brace| {
        let mut remaining = vec![tree];
        while let Some(node) = remaining.pop() {
            match node {
                Brace::List(items) => remaining.extend(items),
                Brace::Atom(value)
                    if uuid::Uuid::parse_str(value).is_ok_and(|id| selected.contains(&id)) =>
                {
                    return false;
                }
                _ => {}
            }
        }
        true
    };
    let params = Rows::new(&source.params);
    let names = params
        .complete_content(DB_NAMES)?
        .context("storage-neutral property requires DBNames")?;
    parse_row_strict(&names)?;
    let allocations = DbNames::parse(&names)?;
    ensure!(
        ids.iter()
            .all(|id| allocations.entries_of(id).next().is_none()),
        "retained property identity has a DBNames allocation"
    );
    ensure!(
        excludes(&parse_row_strict(&source.published_schema)?),
        "retained property identity occurs in the published schema"
    );
    let expected = CACHE_ORDER.iter().copied().collect::<BTreeSet<_>>();
    let actual = params
        .names()
        .filter(|name| name.ends_with(SI_SUFFIX))
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    ensure!(
        actual == expected,
        "retained property requires the complete measured service-cache inventory"
    );
    for name in CACHE_ORDER.iter().copied().filter(|name| *name != REGISTRY) {
        let plain = params
            .complete_content(name)?
            .context("retained property service cache absent")?;
        ensure!(
            excludes(&parse_row_strict(&plain)?),
            "retained property identity has a separate service dependency in {name}"
        );
    }
    Ok(())
}

/// Bind the exact changed descriptor census to the full stored leaf graph.
/// This route admits neither membership, default roles, nor runtime state.
pub(crate) fn admit_retained_leaves(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    verdict: &mut Verdict,
) -> Result<Option<RootRegistryStageProjection>> {
    if !retained_leaf_candidate(verdict) {
        return Ok(None);
    }
    let proof = project_root_registry_stage(source, profile)?;
    ensure!(
        proof.added_rows.is_empty()
            && proof.removed_rows.is_empty()
            && proof.deleted_entries.is_empty()
            && proof.registry.added.is_empty()
            && proof.registry.removed.is_empty()
            && !proof.registry.root_nonmembership_changed
            && proof.registry.default_roles.is_none(),
        "retained registry-only edit changes root membership or service scope"
    );
    let checked = verdict
        .objects
        .iter()
        .filter(|object| object.changes != 0)
        .map(|object| (object.file_name.to_ascii_lowercase(), object.kind.as_str()))
        .collect::<BTreeSet<_>>();
    let projected = proof
        .registry
        .modified
        .iter()
        .map(|change| {
            ensure!(
                change.before == change.after
                    && change.before.service == RootLeafService::RegistryOnly
                    && change.descriptor_changed
                    && !change.body_changed,
                "retained registry-only edit changes owner or a distinct service"
            );
            Ok((change.before.uuid.clone(), change.before.kind.as_str()))
        })
        .collect::<Result<BTreeSet<_>>>()?;
    ensure!(
        checked == projected,
        "retained root leaf checker and projection inventories differ"
    );
    let old = Rows::new(&source.active);
    let staged = Rows::new(&source.staged);
    for name in [rows::ROOT, rows::VERSION] {
        ensure!(
            !staged.contains(name) || old.same_payload(&staged, name),
            "retained registry-only edit changes configuration service {name}"
        );
    }
    if !verdict.reasons.is_empty() {
        let selected = verdict
            .reasons
            .iter()
            .map(|reason| reason.file_name.to_ascii_lowercase())
            .collect::<BTreeSet<_>>();
        ensure!(
            selected.is_subset(&proof.registry.dependency_free_property_ids),
            "retained property has a metadata or changed type-reference dependency"
        );
        verify_property_service_preimage(source, &selected)?;
        // Resolve only the typed reasons whose complete descriptor, cache,
        // allocation and unchanged-membership evidence has now been bound.
        verdict.reasons.clear();
        verdict.needs_restructuring = false;
    }
    Ok(Some(proof))
}

/// Membership needs a different physical delta than a retained leaf edit.
/// A nonempty deletion marker is the only checker reason that this route
/// can resolve, and only after binding it to the complete removed census.
pub(crate) fn registry_membership_candidate(verdict: &Verdict) -> bool {
    if verdict.incomplete
        || verdict.stats.unreadable != 0
        || verdict.stats.format_upgrades != 0
        || verdict.stats.eds_service_changes != 0
        || !verdict
            .reasons
            .iter()
            .all(|reason| deletion_marker_reason(reason) || palette_version_reason(reason))
        || verdict.needs_restructuring == verdict.reasons.is_empty()
    {
        return false;
    }
    let mut root = 0;
    let mut membership = 0;
    let mut removals = 0;
    let mut palette_membership = false;
    for object in verdict.objects.iter().filter(|object| object.changes != 0) {
        if object.class.is_some() {
            return false;
        }
        if object.kind == CONFIGURATION_KIND && object.op == ObjectOp::Changed {
            root += 1;
        } else if is_registry_only_root_leaf_kind(&object.kind) {
            if object.op != ObjectOp::Changed {
                membership += 1;
                palette_membership |=
                    object.kind == ibcmd_metadata_model::metadata_model::root::PALETTE_COLOR_KIND;
            }
            if object.op == ObjectOp::Removed {
                removals += 1;
            }
        } else {
            return false;
        }
    }
    root == 1
        && membership != 0
        && verdict.reasons.iter().all(|reason| {
            (deletion_marker_reason(reason) && removals != 0)
                || (palette_version_reason(reason) && palette_membership)
        })
}

fn deletion_marker_reason(reason: &ibcmd_apply_check::apply_check::Reason) -> bool {
    reason.rule == RuleId::DeletedRowNotEmpty
        && reason.file_name.eq_ignore_ascii_case(rows::DELETED)
}

fn palette_version_reason(reason: &ibcmd_apply_check::apply_check::Reason) -> bool {
    reason.rule == RuleId::VersionRowChanged && reason.file_name.eq_ignore_ascii_case(rows::VERSION)
}

pub(crate) fn default_role_reason(reason: &ibcmd_apply_check::apply_check::Reason) -> bool {
    use ibcmd_metadata_model::metadata_model::root::DEFAULT_ROLES_PROPERTY_PATH;
    reason.rule == RuleId::PropertyNotCovered
        && reason.kind == CONFIGURATION_KIND
        && reason.path_names().starts_with(DEFAULT_ROLES_PROPERTY_PATH)
}

/// Retained Rights content can change with an identical Role descriptor.
/// Select the typed Role projection by registered owner, not by the suffix
/// `.0`, which also identifies unrelated module and form bodies.
pub(crate) fn retained_role_body_hint(source: &ConfigurationSnapshot) -> Result<bool> {
    let names = super::check::role_body_names(&source.active, &source.staged)?;
    let old = Rows::new(&source.active);
    let pending = Rows::new(&source.staged);
    for name in names {
        if old.contains(&name)
            && pending.contains(&name)
            && old.complete_content(&name)? != pending.complete_content(&name)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A small source-bound hint for selecting the full Role graph and the
/// locked user-security census. Descriptor identity changes, optional body
/// membership, retained Rights body changes and default references are
/// distinguished from unrelated edits.
pub(crate) fn role_lifecycle_hint(source: &ConfigurationSnapshot) -> Result<bool> {
    let state = source.validate()?;
    let ActiveConfiguration::Applied(active) = state.active else {
        return Ok(false);
    };
    let Some(staged) = state.staged else {
        return Ok(false);
    };
    let names = super::check::role_body_names(&source.active, &source.staged)?;
    if names.is_empty() {
        return Ok(false);
    }
    let before = super::check::version_entries(&active)?;
    let after = super::check::version_entries(&staged)?;
    let old = Rows::new(&source.active);
    let pending = Rows::new(&source.staged);
    for body in &names {
        let owner = body
            .split_once('.')
            .map(|(owner, _)| owner)
            .context("Role body name has no owner")?;
        if before.contains_key(owner) != after.contains_key(owner)
            || before.contains_key(body) != after.contains_key(body)
            || (pending.contains(body)
                && old.complete_content(body)? != pending.complete_content(body)?)
            || (pending.contains(owner)
                && old.complete_content(owner)? != pending.complete_content(owner)?)
        {
            return Ok(true);
        }
    }
    let root = ibcmd_restructure::configuration_service::parse_root_plain(
        &old.complete_content(rows::ROOT)?
            .context("Role hint root pointer missing")?,
    )?
    .configuration_uuid;
    if !pending.contains(&root) {
        return Ok(false);
    };
    use ibcmd_metadata_model::metadata_model::root::export::configuration_default_role_ids;
    use ibcmd_restructure::brace::parse_row_strict;
    let prior = parse_row_strict(
        &old.complete_content(&root)?
            .context("Role hint root descriptor missing")?,
    )?;
    let next = parse_row_strict(
        &pending
            .complete_content(&root)?
            .context("Role hint staged root descriptor missing")?,
    )?;
    Ok(configuration_default_role_ids(&prior)? != configuration_default_role_ids(&next)?)
}

/// Bind optional-body root lifecycle edits and accompanying registry-only
/// leaves to the exact checked objects and full physical delta. This does
/// not authorize a security write: callers separately bind backend facts.
pub(crate) struct OptionalLeafLifecycle {
    pub(crate) proof: RootRegistryStageProjection,
    pub(crate) role_lifecycle: bool,
    pub(crate) resource_lifecycle: bool,
    pub(crate) functional_option_lifecycle: bool,
}

/// Source-bound routing only: a FunctionalOption row can change even though
/// the generic checker regards its family as harmless. Keep the membership/
/// Location hint separate so a Content-only edit does not rebuild a second
/// full closed descriptor graph to acquire a physical store census.
pub(crate) fn retained_functional_option_content_hint(
    source: &ConfigurationSnapshot,
) -> Result<bool> {
    let (content, stores) = functional_option_hints(source)?;
    Ok(content || stores)
}

fn functional_option_hints(source: &ConfigurationSnapshot) -> Result<(bool, bool)> {
    if source.staged.is_empty() {
        return Ok((false, false));
    }
    let old = Rows::new(&source.active);
    let pending = Rows::new(&source.staged);
    let facts = super::help_props::configuration_facts(&old)?;
    let mut content = false;
    if pending.contains(&facts.uuid) || pending.contains(rows::ROOT) {
        let next =
            super::help_props::configuration_facts(&old.overlay(&pending, &BTreeSet::new()))?;
        let members = |facts: &ibcmd_metadata_model::metadata_model::root::export::ConfigurationServiceFacts| -> Vec<String> {
            facts.children.iter().filter(|(kind,_)| kind==FUNCTIONAL_OPTION_KIND).flat_map(|(_,ids)|ids.iter().cloned()).collect()
        };
        let previous = members(&facts);
        let next = members(&next);
        if previous != next {
            if previous.iter().collect::<BTreeSet<_>>() != next.iter().collect::<BTreeSet<_>>() {
                return Ok((true, true));
            }
            content = true;
        }
    }
    let mut stores = false;
    for identity in facts
        .children
        .iter()
        .filter(|(kind, _)| kind == FUNCTIONAL_OPTION_KIND)
        .flat_map(|(_, ids)| ids)
    {
        if pending.contains(identity) {
            let prior = old
                .complete_content(identity)?
                .context("active FunctionalOption descriptor absent")?;
            let next = pending
                .complete_content(identity)?
                .context("staged FunctionalOption descriptor absent")?;
            let (changed_content, changed_location) = ibcmd_restructure_engine::restructure::bootstrap::functional_option_transition_changes(
                &prior, &next,
            )?;
            content |= changed_content;
            stores |= changed_location;
        }
    }
    Ok((content, stores))
}

pub(crate) const ROOT_RESOURCE_KINDS: [&str; 5] = [
    ibcmd_compiler_families::compiler::bodies::style::Layout::KIND,
    COMMON_TEMPLATE_KIND,
    COMMON_PICTURE_KIND,
    COMMON_MODULE_KIND,
    COMMON_FORM_KIND,
];

fn root_resource_body_routes() -> Result<Vec<(&'static str, &'static str)>> {
    ROOT_RESOURCE_KINDS
        .into_iter()
        .map(|kind| {
            Ok((
                kind,
                optional_root_leaf_body_suffix(kind).context("root resource body route missing")?,
            ))
        })
        .collect()
}

fn resource_lifecycle_hint(source: &ConfigurationSnapshot) -> Result<bool> {
    let state = source.validate()?;
    let ActiveConfiguration::Applied(active) = state.active else {
        return Ok(false);
    };
    let Some(staged) = state.staged else {
        return Ok(false);
    };
    let routes = root_resource_body_routes()?;
    let names = super::check::root_body_names_many(&source.active, &source.staged, &routes)?;
    if names.is_empty() {
        return Ok(false);
    }
    let before = super::check::version_entries(&active)?;
    let after = super::check::version_entries(&staged)?;
    let old = Rows::new(&source.active);
    let pending = Rows::new(&source.staged);
    for body in &names {
        let owner = body
            .split_once('.')
            .context("root resource body name has no owner")?
            .0;
        if before.contains_key(owner) != after.contains_key(owner)
            || before.contains_key(body) != after.contains_key(body)
            || (pending.contains(owner)
                && old.complete_content(owner)? != pending.complete_content(owner)?)
        {
            return Ok(true);
        }
    }
    retained_root_resource_body_hint(source)
}

/// Select the isolated retained root resource body route even when the ordinary
/// display checker sees no descriptor change. This is only a hint, never an
/// admission in its own right. Mixed body edits keep their separate route.
pub(crate) fn retained_root_resource_body_hint(source: &ConfigurationSnapshot) -> Result<bool> {
    let routes = root_resource_body_routes()?;
    if !source.staged.iter().any(|row| {
        row.name
            .split_once('.')
            .is_some_and(|(_, tail)| routes.iter().any(|(_, suffix)| tail == *suffix))
    }) {
        return Ok(false);
    }
    let state = source.validate()?;
    let ActiveConfiguration::Applied(active) = state.active else {
        return Ok(false);
    };
    let Some(staged) = state.staged else {
        return Ok(false);
    };
    let resource_names =
        super::check::root_body_kinds_many(&source.active, &source.staged, &routes)?;
    if resource_names.is_empty() {
        return Ok(false);
    }
    let old = Rows::new(&source.active);
    let pending = Rows::new(&source.staged);
    let before = super::check::version_entries(&active)?;
    let after = super::check::version_entries(&staged)?;
    let mut replaced_resource = false;
    for (body, family) in &resource_names {
        if before.contains_key(body) && after.contains_key(body) && pending.contains(body) {
            let prior = old
                .complete_content(body)
                .with_context(|| format!("retained {family} body {body}: active frame"))?;
            let next = pending
                .complete_content(body)
                .with_context(|| format!("retained {family} body {body}: staged frame"))?;
            replaced_resource |= prior != next;
        }
    }
    let control = [rows::ROOT, rows::VERSION, rows::VERSIONS, rows::DELETED];
    Ok(replaced_resource
        && before.keys().eq(after.keys())
        && pending.names().all(|name| {
            control.contains(&name.as_str())
                || resource_names.contains_key(name)
                || old.same_payload(&pending, name)
        }))
}

/// A closed retained root resource descriptor cohort may look like an
/// ordinary display change to the checker. Its resource registry proof,
/// not the unrelated Help descriptor route, must bind the publication.
pub(crate) fn retained_root_resource_descriptor_hint(
    source: &ConfigurationSnapshot,
) -> Result<bool> {
    let state = source.validate()?;
    let ActiveConfiguration::Applied(active) = state.active else {
        return Ok(false);
    };
    let Some(staged) = state.staged else {
        return Ok(false);
    };
    let before = super::check::version_entries(&active)?;
    let after = super::check::version_entries(&staged)?;
    if !before.keys().eq(after.keys()) {
        return Ok(false);
    }
    let resource_names = super::check::root_body_names_many(
        &source.active,
        &source.staged,
        &root_resource_body_routes()?,
    )?;
    let owners = resource_names
        .iter()
        .map(|name| {
            name.split_once('.')
                .map(|(owner, _)| owner)
                .context("root resource body has no owner")
        })
        .collect::<Result<BTreeSet<_>>>()?;
    let old = Rows::new(&source.active);
    let pending = Rows::new(&source.staged);
    let control = [rows::ROOT, rows::VERSION, rows::VERSIONS, rows::DELETED];
    let mut replaced_owner = false;
    for owner in &owners {
        if before.contains_key(*owner)
            && pending.contains(owner)
            && old.complete_content(owner)? != pending.complete_content(owner)?
        {
            replaced_owner = true;
        }
    }
    Ok(replaced_owner
        && pending.names().all(|name| {
            control.contains(&name.as_str())
                || owners.contains(name.as_str())
                || resource_names.contains(name)
                || old.same_payload(&pending, name)
        }))
}

pub(crate) fn admit_optional_leaf_lifecycle(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    verdict: &mut Verdict,
) -> Result<Option<OptionalLeafLifecycle>> {
    if verdict.incomplete
        || verdict.stats.unreadable != 0
        || verdict.stats.format_upgrades != 0
        || verdict.stats.eds_service_changes != 0
        || verdict.needs_restructuring == verdict.reasons.is_empty()
        || !verdict.reasons.iter().all(|reason| {
            deletion_marker_reason(reason)
                || palette_version_reason(reason)
                || default_role_reason(reason)
        })
    {
        return Ok(None);
    }
    let role_hint = role_lifecycle_hint(source)?;
    let resource_hint = resource_lifecycle_hint(source)?;
    let functional_option_hint = retained_functional_option_content_hint(source)?;
    if !(role_hint || resource_hint || functional_option_hint) {
        return Ok(None);
    }
    let proof = project_root_registry_stage(source, profile)?;
    if retained_root_resource_body_hint(source)? {
        proof.require_retained_root_resource_body_only(source)?;
    }
    ensure!(
        !proof.registry.other_root_nonmembership_changed,
        "optional root leaf lifecycle also changes unrelated Configuration properties"
    );
    let old = Rows::new(&source.active);
    let pending = Rows::new(&source.staged);
    let root = ibcmd_restructure::configuration_service::parse_root_plain(
        &old.complete_content(rows::ROOT)?
            .context("optional root leaf lifecycle root missing")?,
    )?
    .configuration_uuid
    .to_ascii_lowercase();
    let mut expected_added = BTreeSet::new();
    let mut expected_removed = BTreeSet::new();
    let mut projected = BTreeMap::new();
    let mut role_change = proof.registry.default_roles.is_some();
    let mut resource_change = false;
    let mut functional_option_change = proof.registry.functional_option_order_changed;
    for (changes, op, rows) in [
        (&proof.registry.added, ObjectOp::Added, &mut expected_added),
        (
            &proof.registry.removed,
            ObjectOp::Removed,
            &mut expected_removed,
        ),
    ] {
        for change in changes {
            ensure!(
                rows.insert(change.uuid.clone()),
                "duplicate root lifecycle owner"
            );
            match &change.service {
                RootLeafService::RegistryOnly => {}
                RootLeafService::RoleSecurity { .. } => role_change = true,
                RootLeafService::FunctionalOptionContent => functional_option_change = true,
                RootLeafService::StyleResource { .. }
                | RootLeafService::CommonTemplateResource { .. }
                | RootLeafService::CommonPictureResource { .. }
                | RootLeafService::CommonModuleResource { .. }
                | RootLeafService::CommonFormResource { .. } => resource_change = true,
                _ => anyhow::bail!(
                    "optional root leaf lifecycle mixes a distinct runtime transition"
                ),
            }
            if let Some((suffix, true)) = change.service.optional_body() {
                ensure!(
                    rows.insert(format!("{}.{suffix}", change.uuid)),
                    "duplicate optional root leaf body"
                );
            }
            ensure!(
                projected
                    .insert(change.uuid.clone(), (change.kind.as_str(), op))
                    .is_none(),
                "duplicate projected descriptor"
            );
        }
    }
    let mut renamed = false;
    for change in &proof.registry.modified {
        match (&change.before.service, &change.after.service) {
            (RootLeafService::RegistryOnly, RootLeafService::RegistryOnly) => ensure!(
                change.before == change.after && change.descriptor_changed && !change.body_changed,
                "optional root leaf lifecycle mixes a distinct leaf transition"
            ),
            (
                RootLeafService::FunctionalOptionContent,
                RootLeafService::FunctionalOptionContent,
            ) => {
                ensure!(
                    change.before == change.after
                        && change.descriptor_changed
                        && !change.body_changed
                        && change.before_name == change.after_name,
                    "retained FunctionalOption changed a non-Content identity or body"
                );
                functional_option_change = true;
            }
            (RootLeafService::RoleSecurity { .. }, RootLeafService::RoleSecurity { .. })
            | (RootLeafService::StyleResource { .. }, RootLeafService::StyleResource { .. })
            | (
                RootLeafService::CommonTemplateResource { .. },
                RootLeafService::CommonTemplateResource { .. },
            )
            | (
                RootLeafService::CommonPictureResource { .. },
                RootLeafService::CommonPictureResource { .. },
            )
            | (
                RootLeafService::CommonModuleResource { .. },
                RootLeafService::CommonModuleResource { .. },
            )
            | (
                RootLeafService::CommonFormResource { .. },
                RootLeafService::CommonFormResource { .. },
            ) => {
                ensure!(
                    change.before.uuid == change.after.uuid
                        && change.before.kind == change.after.kind,
                    "retained optional root leaf identity changed"
                );
                role_change |=
                    matches!(change.before.service, RootLeafService::RoleSecurity { .. });
                resource_change |= matches!(
                    change.before.service,
                    RootLeafService::StyleResource { .. }
                        | RootLeafService::CommonTemplateResource { .. }
                        | RootLeafService::CommonPictureResource { .. }
                        | RootLeafService::CommonModuleResource { .. }
                        | RootLeafService::CommonFormResource { .. }
                );
                renamed |= change.before_name != change.after_name;
                let (suffix, before) = change
                    .before
                    .service
                    .optional_body()
                    .context("missing previous optional body state")?;
                let (next_suffix, after) = change
                    .after
                    .service
                    .optional_body()
                    .context("missing effective optional body state")?;
                ensure!(suffix == next_suffix, "optional body suffix changed");
                if before != after {
                    let body = format!("{}.{suffix}", change.before.uuid);
                    if after {
                        ensure!(
                            expected_added.insert(body),
                            "duplicate retained optional body addition"
                        )
                    } else {
                        ensure!(
                            expected_removed.insert(body),
                            "duplicate retained optional body removal"
                        )
                    }
                }
            }
            _ => anyhow::bail!(
                "optional root leaf lifecycle mixes a distinct security or runtime transition"
            ),
        }
        if change.descriptor_changed {
            ensure!(
                projected
                    .insert(
                        change.before.uuid.clone(),
                        (change.before.kind.as_str(), ObjectOp::Changed)
                    )
                    .is_none(),
                "duplicate retained descriptor"
            );
        }
    }
    ensure!(
        (role_change || resource_change || functional_option_change)
            && (!role_change || role_hint)
            && (!functional_option_change
                || (functional_option_hint
                    && proof.registry.has_functional_option_cache_transition()))
            && proof.added_rows == expected_added
            && proof.removed_rows == expected_removed,
        "optional root leaf lifecycle does not bind its complete physical delta or locked security scope"
    );
    let root_required = proof.registry.default_roles.is_some()
        || proof.registry.functional_option_order_changed
        || !proof.registry.added.is_empty()
        || !proof.registry.removed.is_empty();
    let mut root_checked = false;
    for object in verdict.objects.iter().filter(|object| object.changes != 0) {
        let id = object.file_name.to_ascii_lowercase();
        if id == root {
            ensure!(
                !root_checked
                    && (root_required || renamed)
                    && object.kind == CONFIGURATION_KIND
                    && object.op == ObjectOp::Changed
                    && (object.class.is_none() || proof.registry.default_roles.is_some()),
                "optional root leaf lifecycle checker names an unrelated Configuration change"
            );
            root_checked = true;
        } else {
            ensure!(
                object.class.is_none()
                    && projected.remove(&id) == Some((object.kind.as_str(), object.op)),
                "optional root leaf lifecycle checker names an unproved descriptor {}",
                object.file_name
            );
        }
    }
    ensure!(
        (!root_required || root_checked) && projected.is_empty(),
        "optional root leaf lifecycle checker misses its projected descriptors"
    );
    ensure!(
        verdict.reasons.iter().all(|reason| {
            (deletion_marker_reason(reason) && !proof.removed_rows.is_empty())
                || (default_role_reason(reason)
                    && proof.registry.default_roles.is_some()
                    && reason.file_name.eq_ignore_ascii_case(&root))
                || (palette_version_reason(reason) && proof.palette_version_changed)
        }),
        "optional root leaf lifecycle checker reasons differ from the proven transition"
    );
    ensure!(
        verdict.reasons.iter().any(palette_version_reason) == proof.palette_version_changed,
        "optional root leaf lifecycle has a mismatched palette feature reason"
    );
    for name in [rows::ROOT, rows::VERSION] {
        ensure!(
            !pending.contains(name)
                || old.same_payload(&pending, name)
                || (name == rows::VERSION && proof.palette_version_changed),
            "optional root leaf lifecycle changes configuration service {name}"
        );
    }
    verdict.reasons.clear();
    verdict.needs_restructuring = false;
    Ok(Some(OptionalLeafLifecycle {
        proof,
        role_lifecycle: role_change,
        resource_lifecycle: resource_change,
        functional_option_lifecycle: functional_option_change,
    }))
}

pub(crate) fn admit_registry_membership(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    verdict: &mut Verdict,
) -> Result<Option<RootRegistryStageProjection>> {
    if !registry_membership_candidate(verdict) {
        return Ok(None);
    }
    let proof = project_root_registry_stage(source, profile)?;
    ensure!(
        !proof.registry.root_nonmembership_changed && proof.registry.default_roles.is_none(),
        "registry-only membership also changes Configuration properties"
    );
    let owner_ids =
        |changes: &[ibcmd_restructure_engine::restructure::bootstrap::RootLeafChange]| {
            changes
                .iter()
                .map(|change| change.uuid.clone())
                .collect::<BTreeSet<_>>()
        };
    ensure!(
        proof.added_rows == owner_ids(&proof.registry.added)
            && proof.removed_rows == owner_ids(&proof.registry.removed),
        "registry-only membership contains a distinct physical lifecycle"
    );
    ensure!(
        proof
            .registry
            .added
            .iter()
            .chain(&proof.registry.removed)
            .all(|change| { change.service == RootLeafService::RegistryOnly }),
        "root membership has a distinct security or runtime obligation"
    );
    let old = Rows::new(&source.active);
    let root = ibcmd_restructure::configuration_service::parse_root_plain(
        &old.complete_content(rows::ROOT)?
            .context("root pointer missing")?,
    )?
    .configuration_uuid
    .to_ascii_lowercase();
    let mut projected = BTreeMap::from([(root, (CONFIGURATION_KIND, ObjectOp::Changed))]);
    for (changes, op) in [
        (&proof.registry.added, ObjectOp::Added),
        (&proof.registry.removed, ObjectOp::Removed),
    ] {
        for change in changes {
            ensure!(
                projected
                    .insert(change.uuid.clone(), (change.kind.as_str(), op))
                    .is_none(),
                "duplicate projected root member"
            );
        }
    }
    for change in &proof.registry.modified {
        ensure!(
            change.before == change.after
                && change.before.service == RootLeafService::RegistryOnly
                && change.descriptor_changed
                && !change.body_changed,
            "registry-only membership mixes a distinct retained leaf transition"
        );
        ensure!(
            projected
                .insert(
                    change.before.uuid.clone(),
                    (change.before.kind.as_str(), ObjectOp::Changed)
                )
                .is_none(),
            "duplicate projected retained member"
        );
    }
    for object in verdict.objects.iter().filter(|object| object.changes != 0) {
        ensure!(
            projected.remove(&object.file_name.to_ascii_lowercase())
                == Some((object.kind.as_str(), object.op)),
            "registry-only membership checker names an unproved object {}",
            object.file_name
        );
    }
    ensure!(
        projected.is_empty(),
        "registry-only membership checker misses projected objects"
    );
    ensure!(
        verdict.reasons.iter().any(palette_version_reason) == proof.palette_version_changed,
        "root membership version reason differs from its typed palette feature projection"
    );
    if !proof.removed_rows.is_empty() {
        verdict
            .reasons
            .retain(|reason| !deletion_marker_reason(reason));
        verdict.needs_restructuring = !verdict.reasons.is_empty();
    }
    if proof.palette_version_changed {
        verdict
            .reasons
            .retain(|reason| !palette_version_reason(reason));
        verdict.needs_restructuring = !verdict.reasons.is_empty();
    }
    Ok(Some(proof))
}

/// Bind the proposed cache edit to complete active/staged logical rows and
/// their exact versions/deletion census. Backend callers must still prove
/// physical publication and all typed side effects against this snapshot.
pub(super) struct OrdinaryStageInventory {
    pub(super) before: BTreeMap<String, Vec<u8>>,
    pub(super) after: BTreeMap<String, Vec<u8>>,
    pub(super) added_rows: BTreeSet<String>,
    pub(super) removed_rows: BTreeSet<String>,
    pub(super) deleted_entries: Vec<(String, DeletedEntryKind)>,
}

/// Every registry lifecycle uses the same exact ordinary generation,
/// physical/version census and deletion marker contract.
pub(super) fn ordinary_stage_inventory(
    source: &ConfigurationSnapshot,
) -> Result<OrdinaryStageInventory> {
    let state = source.validate()?;
    let ActiveConfiguration::Applied(active) = state.active else {
        anyhow::bail!("root registry stage requires an applied generation");
    };
    let staged = state.staged.context("root registry stage is absent")?;
    let old = Rows::new(&source.active);
    let pending = Rows::new(&source.staged);
    ensure!(
        !super::dynamic_help::has_dynamic_state(source),
        "root registry stage requires ordinary configuration history"
    );
    ensure!(
        !old.contains(rows::DELETED),
        "active configuration contains a deletion marker"
    );
    let embedded = [rows::ROOT, rows::VERSION, rows::VERSIONS];
    let entries = |versions: &crate::mssql_config_apply::versions::VersionsRow| {
        versions
            .entries
            .iter()
            .map(|(name, version)| (name.to_ascii_lowercase(), *version))
            .filter(|(name, _)| !embedded.contains(&name.as_str()))
            .collect::<BTreeMap<_, _>>()
    };
    let before = entries(&active);
    let after = entries(&staged);
    let removed_rows = before
        .keys()
        .filter(|name| !after.contains_key(*name))
        .cloned()
        .collect::<BTreeSet<_>>();
    let added_rows = after
        .keys()
        .filter(|name| !before.contains_key(*name))
        .cloned()
        .collect::<BTreeSet<_>>();
    ensure!(
        added_rows.iter().all(|name| !after[name].is_nil())
            && removed_rows.iter().all(|name| !before[name].is_nil()),
        "root lifecycle physical identities require non-nil active and staged versions"
    );
    let effective = old.overlay(&pending, &removed_rows);
    let physical = |inventory: &Rows<'_>| {
        inventory
            .names()
            .filter(|name| !embedded.contains(&name.as_str()) && name.as_str() != rows::DELETED)
            .cloned()
            .collect::<BTreeSet<_>>()
    };
    ensure!(
        physical(&old) == before.keys().cloned().collect()
            && physical(&effective) == after.keys().cloned().collect(),
        "root registry physical and version inventories disagree"
    );
    ensure!(
        removed_rows.iter().all(|name| !pending.contains(name))
            && after
                .iter()
                .all(|(name, version)| before.get(name) == Some(version) || pending.contains(name)),
        "root registry stage omits a changed version or stages a removed row"
    );
    ensure!(
        pending
            .names()
            .filter(|name| after.contains_key(*name))
            .all(|name| before.get(name) != after.get(name) || old.same_payload(&pending, name)),
        "root registry stage changes a physical payload without changing its version identity"
    );
    let mut deleted_entries = Vec::new();
    let mut deleted_names = BTreeSet::new();
    let mut deleted_pairs = BTreeSet::new();
    if let Some(plain) = pending.complete_content(rows::DELETED)? {
        for (name, flag) in ibcmd_module_blob::parse_deleted_plain(&plain)? {
            let kind =
                DeletedEntryKind::from_wire(flag).context("unknown root registry deletion kind")?;
            ensure!(
                deleted_pairs.insert((name.clone(), flag)),
                "duplicate root registry deletion entry"
            );
            deleted_names.insert(name.clone());
            deleted_entries.push((name, kind));
        }
    }
    ensure!(
        deleted_names == removed_rows,
        "root registry deletion names differ from version delta"
    );
    let packed = |inventory: &Rows<'_>| -> Result<BTreeMap<String, Vec<u8>>> {
        inventory
            .names()
            .map(|name| {
                Ok((
                    name.clone(),
                    inventory
                        .stored(name)
                        .context("root registry row vanished")?,
                ))
            })
            .collect()
    };
    let before = packed(&old)?;
    let after = packed(&effective)?;
    Ok(OrdinaryStageInventory {
        before,
        after,
        added_rows,
        removed_rows,
        deleted_entries,
    })
}

pub fn project_root_registry_stage(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
) -> Result<RootRegistryStageProjection> {
    let OrdinaryStageInventory {
        before,
        after,
        added_rows,
        removed_rows,
        deleted_entries,
    } = ordinary_stage_inventory(source)?;
    let old = Rows::new(&source.active);
    let pending = Rows::new(&source.staged);
    let params = Rows::new(&source.params);
    let effective = old.overlay(&pending, &removed_rows);
    let active_registry = params
        .stored(REGISTRY)
        .context("root registry service row absent")?;
    let (dbnames, names_tables) = if functional_option_hints(source)?.1 {
        (
            params.stored(ibcmd_restructure::service_cache::DB_NAMES),
            params.stored(ibcmd_restructure::service_cache::rows::NAMES_TABLES),
        )
    } else {
        (None, None)
    };
    let stores =
        dbnames
            .as_deref()
            .zip(names_tables.as_deref())
            .map(
                |(database_names, names_tables)| FunctionalOptionStoreInputs {
                    schema: &source.published_schema,
                    database_names,
                    names_tables,
                },
            );
    let registry = project_existing_root_registry_with_option_stores(
        &ExistingRootRegistryInput {
            before: &before,
            effective: &after,
            registry: &active_registry,
            profile,
        },
        stores.as_ref(),
    )?;
    let common_form_caches = if registry.has_common_form_cache_transition() {
        registry.plan_common_form_caches(
            &params
                .stored(HELP_PROPS)
                .context("active CommonForm HelpProps row missing")?,
            &params
                .stored(SYNONYMS)
                .context("active CommonForm presentation row missing")?,
        )?
    } else {
        Vec::new()
    };
    let functional_option_cache = if registry.has_functional_option_cache_transition() {
        registry.plan_functional_option_cache(
            &params
                .stored(ibcmd_restructure::service_cache::CACHE_CF8B5E0F)
                .context("active FunctionalOption inverse cache missing")?,
        )?
    } else {
        None
    };
    let palette_version_changed = {
        use ibcmd_metadata_model::metadata_model::root::project_palette_version;
        use ibcmd_restructure::{
            brace::parse_row_strict,
            configuration_service::{parse_root_plain, parse_version_plain},
        };
        let configuration = parse_root_plain(
            &old.complete_content(rows::ROOT)?
                .context("registry root pointer missing")?,
        )?
        .configuration_uuid;
        let before = parse_row_strict(
            &old.complete_content(&configuration)?
                .context("registry root descriptor missing")?,
        )?;
        let after = parse_row_strict(
            &effective
                .complete_content(&configuration)?
                .context("effective registry root descriptor missing")?,
        )?;
        let expected = project_palette_version(
            &before,
            &after,
            &old.complete_content(rows::VERSION)?
                .context("registry version missing")?,
        )?;
        if let Some(expected) = expected {
            let actual = parse_version_plain(
                &effective
                    .complete_content(rows::VERSION)?
                    .context("effective registry version missing")?,
            )?;
            ensure!(
                actual == expected,
                "staged version does not match the PaletteColor feature transition"
            );
            true
        } else {
            false
        }
    };
    let removed_owners = registry
        .removed
        .iter()
        .map(|change| change.uuid.as_str())
        .collect::<BTreeSet<_>>();
    let added_owners = registry
        .added
        .iter()
        .map(|change| change.uuid.as_str())
        .collect::<BTreeSet<_>>();
    let mut removed_bodies = BTreeSet::new();
    let mut added_bodies = BTreeSet::new();
    for change in &registry.modified {
        if let (Some((suffix, before)), Some((next_suffix, after))) = (
            change.before.service.optional_body(),
            change.after.service.optional_body(),
        ) && before != after
        {
            ensure!(
                suffix == next_suffix,
                "retained optional body changed its suffix"
            );
            let body = format!("{}.{suffix}", change.before.uuid);
            if after {
                added_bodies.insert(body);
            } else {
                removed_bodies.insert(body);
            }
        }
    }
    fn owner(name: &str) -> &str {
        name.split_once('.').map_or(name, |(owner, _)| owner)
    }
    ensure!(
        removed_rows
            .iter()
            .all(|name| removed_owners.contains(owner(name)) || removed_bodies.contains(name))
            && added_rows
                .iter()
                .all(|name| added_owners.contains(owner(name)) || added_bodies.contains(name))
            && removed_bodies.is_subset(&removed_rows)
            && added_bodies.is_subset(&added_rows),
        "root registry version delta includes another lifecycle"
    );
    ensure!(
        deleted_entries
            .iter()
            .all(|(name, kind)| *kind == DeletedEntryKind::PhysicalRow
                || removed_owners.contains(name.as_str())),
        "root registry metadata deletion is not a removed root leaf"
    );
    Ok(RootRegistryStageProjection {
        source_fingerprint: source.fingerprint()?,
        registry,
        common_form_caches,
        functional_option_cache,
        added_rows,
        removed_rows,
        palette_version_changed,
        deleted_entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_apply_check::apply_check::ObjectChange;

    fn change(kind: &str) -> ObjectChange {
        ObjectChange {
            object: format!("{kind}.TestLeaf"),
            id: "11111111-1111-4111-8111-111111111111".into(),
            file_name: "11111111-1111-4111-8111-111111111111".into(),
            kind: kind.into(),
            op: ObjectOp::Changed,
            class: None,
            changes: 1,
        }
    }

    #[test]
    fn retained_leaf_admission_does_not_accept_mixed_security_runtime_or_structural_changes() {
        let mut verdict = Verdict::new("rows");
        assert!(!retained_leaf_candidate(&verdict));
        verdict.objects.push(change("EventSubscription"));
        assert!(retained_leaf_candidate(&verdict));
        for kind in [
            "Role",
            "WebSocketClient",
            "ScheduledJob",
            "Catalog",
            "Configuration",
        ] {
            verdict.objects.push(change(kind));
            assert!(!retained_leaf_candidate(&verdict), "mixed {kind}");
            verdict.objects.pop();
        }
        verdict.objects.push(change("StyleItem"));
        assert!(retained_leaf_candidate(&verdict));
        verdict.objects[1].op = ObjectOp::Added;
        assert!(!retained_leaf_candidate(&verdict));
        verdict.objects[1].op = ObjectOp::Changed;
        verdict.incomplete = true;
        assert!(!retained_leaf_candidate(&verdict));
        verdict.incomplete = false;
        verdict.stats.format_upgrades = 1;
        assert!(!retained_leaf_candidate(&verdict));
        verdict.stats.format_upgrades = 0;
        verdict.stats.eds_service_changes = 1;
        assert!(!retained_leaf_candidate(&verdict));
    }

    #[test]
    fn membership_admission_cannot_resolve_an_unrelated_checker_reason_or_service() {
        use ibcmd_apply_check::apply_check::{Reason, ReasonClass};
        let mut verdict = Verdict::new("rows");
        let mut event = change("EventSubscription");
        event.op = ObjectOp::Added;
        verdict.objects.extend([change("Configuration"), event]);
        assert!(registry_membership_candidate(&verdict));
        for kind in ["Role", "WebSocketClient", "Catalog", "ScheduledJob"] {
            let mut other = change(kind);
            other.op = ObjectOp::Added;
            verdict.objects.push(other);
            assert!(!registry_membership_candidate(&verdict), "mixed {kind}");
            verdict.objects.pop();
        }
        verdict.objects[1].op = ObjectOp::Removed;
        assert!(registry_membership_candidate(&verdict));
        verdict.push_reason(Reason {
            class: ReasonClass::Unknown,
            rule: RuleId::DeletedRowNotEmpty,
            file_name: rows::DELETED.into(),
            ..Reason::default()
        });
        assert!(registry_membership_candidate(&verdict));
        verdict.objects[1].op = ObjectOp::Added;
        assert!(!registry_membership_candidate(&verdict));
        verdict.objects[1].op = ObjectOp::Removed;
        verdict.push_reason(Reason {
            class: ReasonClass::Unknown,
            rule: RuleId::RowUnknown,
            file_name: rows::DELETED.into(),
            ..Reason::default()
        });
        assert!(!registry_membership_candidate(&verdict));
        verdict.reasons.pop();
        verdict.push_reason(Reason {
            class: ReasonClass::Structure,
            rule: RuleId::VersionRowChanged,
            file_name: rows::VERSION.into(),
            ..Reason::default()
        });
        assert!(
            !registry_membership_candidate(&verdict),
            "EventSubscription cannot resolve a version change"
        );
        verdict.objects[1].kind =
            ibcmd_metadata_model::metadata_model::root::PALETTE_COLOR_KIND.into();
        assert!(
            registry_membership_candidate(&verdict),
            "a PaletteColor membership is only a candidate, not proof"
        );
        verdict.reasons.pop();
        verdict.incomplete = true;
        assert!(!registry_membership_candidate(&verdict));
        verdict.incomplete = false;
        verdict.objects[0].class = Some(ReasonClass::Structure);
        assert!(!registry_membership_candidate(&verdict));
    }
}
