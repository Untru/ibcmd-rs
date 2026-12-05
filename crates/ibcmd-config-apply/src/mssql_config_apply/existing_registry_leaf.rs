//! Existing registry-only root leaf publication on SQL Server. A route hint
//! never grants admission: the complete portable graph and the exact SQL
//! preimage are bound before the ordinary service executor can use it.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::bodies::rights::initial::Layout as RoleLayout;
use ibcmd_restructure::{
    configuration_service::{inflate_complete_row, parse_root_plain},
    service_cache::{
        COMMON_FORM_KIND, DATA_PROCESSOR_KIND, ENUM_KIND, REPORT_KIND, TEMPLATE_KIND,
        configuration_rows,
        rows::{HELP_PROPS, REGISTRY},
    },
};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapProfile, RootLeafService, ServiceRow, is_registry_only_root_leaf_kind,
    optional_root_leaf_body_suffix, owned_template_owner_supported,
};
use sha2::{Digest, Sha256};

use super::model::{RowMeta, RowName, classify_name, hex_lower, quote_ident, quote_string};
use crate::{
    portable::{
        NodeRelationCensus, ROLE_SECURITY_RELATIONS, ROOT_RESOURCE_KINDS, RoleSecurityCensus,
        admit_optional_leaf_lifecycle, admit_registry_membership, admit_retained_leaves,
        check_change, is_node_relation, retained_functional_option_content_hint,
        retained_role_body_hint, retained_root_resource_body_hint,
        retained_root_resource_descriptor_hint,
    },
    snapshot::{
        ConfigurationSnapshot, StoredRow, StoredTimestamp, logical_stored_row,
        mssql::{self, SelectedTable},
    },
    sql::SqlClient,
};

pub(super) struct BoundRegistryEdit {
    pub(super) descriptors: BTreeSet<String>,
    pub(super) owned_form_owners: BTreeSet<String>,
    pub(super) added_rows: BTreeSet<String>,
    pub(super) removed_rows: Vec<String>,
    pub(super) removed_parts: usize,
    pub(super) palette_version_changed: bool,
    pub(super) role_lifecycle: bool,
    pub(super) preserves_role_assignments: bool,
    pub(super) role_security_post_guard: String,
    pub(super) resource_lifecycle: bool,
    pub(super) role_default_root: Option<String>,
    pub(super) optional_leaf_bodies: BTreeSet<String>,
    pub(super) new_leaf_kinds: HashMap<String, &'static str>,
    pub(super) registry: ServiceRow,
    pub(super) old_registry: Vec<u8>,
    cache_preimages: Vec<(Vec<u8>, ServiceRow)>,
    pub(super) header_changes: usize,
    pub(super) guard: String,
    pub(super) scheduled_jobs: Option<super::scheduled_jobs::BoundRuntime>,
    pub(super) enum_order: Option<super::enum_order::BoundRuntime>,
    functional_option_stores: Vec<ibcmd_restructure::schema::PhysicalTable>,
    property_gate_reasons: Option<super::check_gate::RegistryReasonProof>,
    pub(super) distributed_registration_bound: bool,
    pub(super) retained_registration: Option<super::empty_registration::BoundTransition>,
}

impl BoundRegistryEdit {
    pub(super) fn gate_reasons(&self) -> Option<&super::check_gate::RegistryReasonProof> {
        self.scheduled_jobs
            .as_ref()
            .and_then(super::scheduled_jobs::BoundRuntime::gate_reasons)
            .or(self.property_gate_reasons.as_ref())
    }
    /// The ordinary cache reader runs after the full proof. Bind its exact
    /// selected preimage as well, before composing anything with the epoch.
    pub(super) fn registry_for_epoch(&self, params: &[StoredRow]) -> Result<ServiceRow> {
        ensure!(
            logical_stored_row("Params", params, REGISTRY)?.as_ref() == Some(&self.old_registry),
            "retained root leaf registry changed after the complete snapshot"
        );
        Ok(self.registry.clone())
    }

    pub(super) fn cache_rows_for_epoch(&self, params: &[StoredRow]) -> Result<Vec<ServiceRow>> {
        let mut rows = Vec::new();
        for (before, after) in &self.cache_preimages {
            ensure!(
                logical_stored_row("Params", params, &after.name)?.as_ref() == Some(before),
                "root leaf cache preimage changed after the complete snapshot: {}",
                after.name
            );
            if before != &after.bytes {
                rows.push(after.clone());
            }
        }
        Ok(rows)
    }

    #[cfg(test)]
    fn owned_help_for_epoch(&self, params: &[StoredRow]) -> Result<Option<ServiceRow>> {
        Ok(self
            .cache_rows_for_epoch(params)?
            .into_iter()
            .find(|row| row.name == HELP_PROPS))
    }
}

/// Recognize at least one changed root leaf using only the root descriptor
/// and the caller's row digests. Mixed changes are rejected by the real
/// planner, not guessed from this optimization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RegistryCandidate {
    None,
    Optional,
    RequiredScheduledJob,
}

impl RegistryCandidate {
    pub(super) fn selected(self) -> bool {
        self != Self::None
    }
    pub(super) fn requires_scheduled_job(self) -> bool {
        self == Self::RequiredScheduledJob
    }
}

#[cfg(test)]
pub(super) fn candidate(
    client: &dyn SqlClient,
    database: &str,
    staged: &[RowMeta],
    active: &HashMap<(String, i32), RowMeta>,
) -> Result<bool> {
    Ok(candidate_scope(client, database, staged, active, true)?.selected())
}

pub(super) fn candidate_scope(
    client: &dyn SqlClient,
    database: &str,
    staged: &[RowMeta],
    active: &HashMap<(String, i32), RowMeta>,
    ordinary: bool,
) -> Result<RegistryCandidate> {
    use ibcmd_restructure::{scheduled_jobs::JobLayout, service_cache::SCHEDULED_JOB_KIND};
    let changed = staged
        .iter()
        .filter(|row| {
            matches!(classify_name(&row.name), RowName::Descriptor(_))
                && active
                    .get(&row.key())
                    .is_none_or(|old| old.sha256 != row.sha256)
        })
        .map(|row| row.name.to_ascii_lowercase())
        .collect::<BTreeSet<_>>();
    let has_deleted = staged
        .iter()
        .any(|row| row.name.eq_ignore_ascii_case(configuration_rows::DELETED));
    let has_new_body = staged.iter().any(|row| {
        matches!(classify_name(&row.name), RowName::Body { .. }) && !active.contains_key(&row.key())
    });
    let template_suffix =
        ibcmd_metadata_model::metadata_model::bodies_rows::body_row_suffix(TEMPLATE_KIND)
            .context("owned Template body route missing")?;
    let form_suffix = optional_root_leaf_body_suffix(COMMON_FORM_KIND)
        .context("CommonForm body route missing")?;
    let changed_owners = |body_suffix: &str| {
        staged
            .iter()
            .filter_map(|row| {
                let RowName::Body { owner, suffix } = classify_name(&row.name) else {
                    return None;
                };
                (suffix == body_suffix
                    && active
                        .get(&row.key())
                        .is_some_and(|old| old.sha256 != row.sha256))
                .then(|| owner.to_ascii_lowercase())
            })
            .collect::<BTreeSet<_>>()
    };
    let changed_body_owners = changed_owners(template_suffix);
    let changed_form_owners = changed_owners(form_suffix);
    let changed_role_owners = changed_owners(RoleLayout::BODY_SUFFIX);
    let changed_resources = ROOT_RESOURCE_KINDS
        .into_iter()
        .map(|kind| {
            let suffix =
                optional_root_leaf_body_suffix(kind).context("root resource body route missing")?;
            Ok((kind, changed_owners(suffix)))
        })
        .collect::<Result<Vec<_>>>()?;
    let changed_schedule_owners = staged
        .iter()
        .filter_map(|row| {
            let RowName::Body { owner, suffix } = classify_name(&row.name) else {
                return None;
            };
            (suffix == JobLayout::SCHEDULE_BODY_SUFFIX
                && active.get(&row.key()).is_none_or(|old| {
                    old.sha256 != row.sha256
                        || old.attributes != row.attributes
                        || old.data_size != row.data_size
                        || old.byte_len != row.byte_len
                }))
            .then(|| owner.to_ascii_lowercase())
        })
        .collect::<BTreeSet<_>>();
    if !ordinary && changed_schedule_owners.is_empty() && !has_deleted {
        return Ok(RegistryCandidate::None);
    }
    if changed.is_empty()
        && !has_deleted
        && !has_new_body
        && changed_body_owners.is_empty()
        && changed_form_owners.is_empty()
        && changed_role_owners.is_empty()
        && changed_resources
            .iter()
            .all(|(_, owners)| owners.is_empty())
        && changed_schedule_owners.is_empty()
    {
        return Ok(RegistryCandidate::None);
    }
    let packed = |name: &str| -> Result<Vec<u8>> {
        let rows = mssql::read_named_rows(
            client,
            database,
            SelectedTable::Config,
            &BTreeSet::from([name.to_owned()]),
        )?;
        logical_stored_row("Config", &rows, name)?.context("root leaf hint missing a root row")
    };
    let root = parse_root_plain(&inflate_complete_row(&packed(configuration_rows::ROOT)?)?)?;
    let tree = ibcmd_restructure::brace::parse_row_strict(&inflate_complete_row(&packed(
        &root.configuration_uuid,
    )?)?)?;
    let kinds = crate::metadata_model::export::names::root_kinds(&tree);
    if changed_schedule_owners
        .iter()
        .any(|owner| kinds.get(owner) == Some(&SCHEDULED_JOB_KIND))
    {
        return Ok(RegistryCandidate::RequiredScheduledJob);
    }
    if has_deleted && kinds.values().any(|kind| *kind == SCHEDULED_JOB_KIND) {
        let deleted = mssql::read_named_rows(
            client,
            database,
            SelectedTable::ConfigSave,
            &BTreeSet::from([configuration_rows::DELETED.to_owned()]),
        )?;
        let bytes = logical_stored_row("ConfigSave", &deleted, configuration_rows::DELETED)?
            .context("ScheduledJob routing deletion marker missing")?;
        let entries = ibcmd_module_blob::parse_deleted_plain(&inflate_complete_row(&bytes)?)?;
        if entries.iter().any(|(name, _)| {
            let (owner, suffix) = name
                .split_once('.')
                .map_or((name.as_str(), None), |(owner, suffix)| {
                    (owner, Some(suffix))
                });
            kinds.get(&owner.to_ascii_lowercase()) == Some(&SCHEDULED_JOB_KIND)
                && suffix.is_none_or(|suffix| suffix == JobLayout::SCHEDULE_BODY_SUFFIX)
        }) {
            return Ok(RegistryCandidate::RequiredScheduledJob);
        }
    }
    if !ordinary {
        return Ok(RegistryCandidate::None);
    }
    if changed.iter().any(|id| kinds.get(id) == Some(&ENUM_KIND)) {
        // The full retained permutation proof, not the changed-kind hint,
        // owns admission and the exact generated ordinal-row preimage.
        return Ok(RegistryCandidate::Optional);
    }
    if changed_role_owners
        .iter()
        .any(|id| kinds.get(id) == Some(&RoleLayout::KIND))
    {
        // A retained Rights body is a Role transition even if neither its
        // descriptor nor Configuration changed. The complete root-leaf
        // proof and locked security census still grant (or refuse) admission.
        return Ok(RegistryCandidate::Optional);
    }
    if changed_form_owners
        .iter()
        .any(|id| kinds.get(id) == Some(&COMMON_FORM_KIND))
    {
        // Retained CommonForm copy still needs its exact source/cache proof,
        // even if there is no metadata descriptor or application Node edit.
        return Ok(RegistryCandidate::Optional);
    }
    if changed.is_empty()
        && changed_resources
            .iter()
            .any(|(kind, owners)| owners.iter().any(|id| kinds.get(id) == Some(kind)))
    {
        // Root resource replacements need a typed body and unchanged registry
        // proof even when the descriptor and membership remain unchanged.
        return Ok(RegistryCandidate::Optional);
    }
    // A separately stored Form is bound through its actual retained parent.
    // Select only a hinted cohort here; the complete proof below binds the
    // descriptor, references, registry and cache services under the SQL lock.
    let mut form_parents = kinds
        .iter()
        .filter(|(_, kind)| {
            ibcmd_restructure_engine::restructure::bootstrap::owned_form_owner_supported(kind)
        })
        .map(|(id, _)| id.clone())
        .collect::<BTreeSet<_>>();
    use ibcmd_metadata_model::metadata_model::external_data_source_children as eds;
    let eds_roots = kinds
        .iter()
        .filter(|(_, kind)| **kind == eds::ROOT_KIND)
        .map(|(id, _)| id.clone())
        .collect::<Vec<_>>();
    if !form_parents.is_empty() || !eds_roots.is_empty() {
        // A root module's changed .0 cannot be an owned Form. Avoid fetching
        // the entire physical-parent descriptor census for those common
        // edits. Only unknown child identities or an actually edited parent
        // can select this route.
        let unknown = |id: &str| id != root.configuration_uuid && !kinds.contains_key(id);
        let mut selected = changed
            .iter()
            .chain(&changed_form_owners)
            .filter(|id| unknown(id))
            .cloned()
            .collect::<BTreeSet<_>>();
        selected.extend(
            staged
                .iter()
                .filter(|row| !active.contains_key(&row.key()))
                .filter_map(|row| match classify_name(&row.name) {
                    RowName::Body { owner, suffix } if suffix == form_suffix => {
                        let id = owner.to_ascii_lowercase();
                        unknown(&id).then_some(id)
                    }
                    _ => None,
                }),
        );
        if has_deleted {
            let marker = mssql::read_named_rows(
                client,
                database,
                SelectedTable::ConfigSave,
                &BTreeSet::from([configuration_rows::DELETED.to_owned()]),
            )?;
            if let Some(bytes) =
                logical_stored_row("ConfigSave", &marker, configuration_rows::DELETED)?
            {
                for (name, _) in
                    ibcmd_module_blob::parse_deleted_plain(&inflate_complete_row(&bytes)?)?
                {
                    let id = name
                        .split_once('.')
                        .map_or(name.as_str(), |(owner, _)| owner)
                        .to_ascii_lowercase();
                    if unknown(&id) {
                        selected.insert(id);
                    }
                }
            }
        }
        // An EDS parent is itself a separate descriptor under the root.
        // Discover only the declared nested graph, and only for a possible
        // child change (not every root-module copy).
        let mut nested = HashMap::new();
        if !selected.is_empty() && !eds_roots.is_empty() {
            for child in eds::bound_children(&eds_roots, |id| inflate_complete_row(&packed(id)?))? {
                if ibcmd_restructure_engine::restructure::bootstrap::owned_form_owner_supported(
                    child.kind,
                ) {
                    ensure!(
                        !kinds.contains_key(&child.id),
                        "EDS Form owner aliases a root object"
                    );
                    form_parents.insert(child.id.clone());
                    nested.insert(child.id, child.kind);
                }
            }
        }
        let parent_changes = changed
            .intersection(&form_parents)
            .cloned()
            .collect::<BTreeSet<_>>();
        let form_parents = if selected.is_empty() {
            parent_changes.clone()
        } else {
            form_parents
        };
        let before = if form_parents.is_empty() {
            Vec::new()
        } else {
            mssql::read_named_rows(client, database, SelectedTable::Config, &form_parents)?
        };
        let after = if parent_changes.is_empty() {
            Vec::new()
        } else {
            mssql::read_named_rows(client, database, SelectedTable::ConfigSave, &parent_changes)?
        };
        let mut selected_forms = BTreeSet::new();
        for parent in form_parents {
            let kind = kinds
                .get(&parent)
                .or_else(|| nested.get(&parent))
                .context("owned Form parent family missing")?;
            let members = |table, physical: &[StoredRow]| -> Result<Vec<String>> {
                let bytes = logical_stored_row(table, physical, &parent)?
                    .context("owned Form routing parent missing")?;
                let tree =
                    ibcmd_restructure::brace::parse_row_strict(&inflate_complete_row(&bytes)?)?;
                Ok(
                    ibcmd_restructure_engine::restructure::bootstrap::owned_form_members(
                        kind, &tree,
                    )?
                    .identities,
                )
            };
            let prior = members("Config", &before)?;
            if parent_changes.contains(&parent) {
                let next = members("ConfigSave", &after)?;
                if !prior.is_empty() || !next.is_empty() {
                    return Ok(RegistryCandidate::Optional);
                }
            }
            selected_forms.extend(prior);
        }
        if !selected_forms.is_disjoint(&selected) {
            return Ok(RegistryCandidate::Optional);
        }
    }
    if changed.is_empty()
        && !has_new_body
        && !kinds
            .values()
            .any(|kind| *kind == ibcmd_restructure::service_cache::EXCHANGE_PLAN_KIND)
    {
        let empty_deletion = if has_deleted {
            let rows = mssql::read_named_rows(
                client,
                database,
                SelectedTable::ConfigSave,
                &BTreeSet::from([configuration_rows::DELETED.to_owned()]),
            )?;
            let marker = logical_stored_row("ConfigSave", &rows, configuration_rows::DELETED)?
                .context("root leaf routing deletion marker missing")?;
            ibcmd_module_blob::parse_deleted_plain(&inflate_complete_row(&marker)?)?.is_empty()
        } else {
            true
        };
        if empty_deletion {
            // A body-only copy with no declared application nodes has its
            // existing typed route. Do not read the complete descriptor graph.
            return Ok(RegistryCandidate::None);
        }
    }
    let recognized = |kind: &str| {
        is_registry_only_root_leaf_kind(kind)
            || optional_root_leaf_body_suffix(kind).is_some()
            || kind == ibcmd_restructure::service_cache::SCHEDULED_JOB_KIND
            || kind == ibcmd_restructure::service_cache::FUNCTIONAL_OPTION_KIND
    };
    if changed
        .iter()
        .any(|id| kinds.get(id).is_some_and(|kind| recognized(kind)))
    {
        return Ok(RegistryCandidate::Optional);
    }
    // A retained physical or nonpersistent owner can have a separate Template.
    // This is just a routing hint; the full proof must still bind the owner
    // and every affected descriptor/body/service row under the SQL lock.
    let owners = kinds
        .iter()
        .filter(|(_, kind)| owned_template_owner_supported(kind))
        .map(|(id, _)| id.clone())
        .collect::<BTreeSet<_>>();
    if changed.iter().any(|id| {
        kinds
            .get(id)
            .is_some_and(|kind| matches!(*kind, REPORT_KIND | DATA_PROCESSOR_KIND))
    }) {
        return Ok(RegistryCandidate::Optional);
    }
    let physical_changed = changed
        .intersection(&owners)
        .cloned()
        .collect::<BTreeSet<_>>();
    if !physical_changed.is_empty() {
        let before =
            mssql::read_named_rows(client, database, SelectedTable::Config, &physical_changed)?;
        let after = mssql::read_named_rows(
            client,
            database,
            SelectedTable::ConfigSave,
            &physical_changed,
        )?;
        let members = |table, rows: &[StoredRow], owner: &str| -> Result<Vec<String>> {
            let bytes = logical_stored_row(table, rows, owner)?
                .context("owned Template routing descriptor missing")?;
            let tree = ibcmd_restructure::brace::parse_row_strict(&inflate_complete_row(&bytes)?)?;
            Ok(
                crate::metadata_model::export::names::owned_objects_strict(&tree)?
                    .into_iter()
                    .filter(|(kind, _)| *kind == TEMPLATE_KIND)
                    .map(|(_, id)| id)
                    .collect(),
            )
        };
        for owner in physical_changed {
            if members("Config", &before, &owner)? != members("ConfigSave", &after, &owner)? {
                return Ok(RegistryCandidate::Optional);
            }
        }
    }
    if has_new_body
        && staged.iter().any(|row| {
            let RowName::Body { owner, suffix } = classify_name(&row.name) else {
                return false;
            };
            let optional_suffix = kinds
                .get(&owner.to_ascii_lowercase())
                .copied()
                .and_then(optional_root_leaf_body_suffix);
            optional_suffix == Some(suffix) && !active.contains_key(&row.key())
        })
    {
        return Ok(RegistryCandidate::Optional);
    }
    if has_deleted
        && kinds
            .values()
            .any(|kind| optional_root_leaf_body_suffix(kind).is_some())
    {
        let deleted = mssql::read_named_rows(
            client,
            database,
            SelectedTable::ConfigSave,
            &BTreeSet::from([configuration_rows::DELETED.to_owned()]),
        )?;
        if let Some(bytes) =
            logical_stored_row("ConfigSave", &deleted, configuration_rows::DELETED)?
            && let Ok(entries) =
                ibcmd_module_blob::parse_deleted_plain(&inflate_complete_row(&bytes)?)
            && entries.iter().any(|(name, _)| {
                let owner = name
                    .split_once('.')
                    .map_or(name.as_str(), |(owner, _)| owner);
                kinds
                    .get(&owner.to_ascii_lowercase())
                    .copied()
                    .and_then(optional_root_leaf_body_suffix)
                    .is_some()
            })
        {
            return Ok(RegistryCandidate::Optional);
        }
    }
    if !changed.contains(&root.configuration_uuid.to_ascii_lowercase()) {
        if !owners.is_empty() {
            let mut selected = changed.clone();
            selected.extend(changed_body_owners);
            selected.extend(
                staged
                    .iter()
                    .filter(|row| !active.contains_key(&row.key()))
                    .filter_map(|row| match classify_name(&row.name) {
                        RowName::Body { owner, .. } => Some(owner.to_ascii_lowercase()),
                        _ => None,
                    }),
            );
            if has_deleted {
                let deleted = mssql::read_named_rows(
                    client,
                    database,
                    SelectedTable::ConfigSave,
                    &BTreeSet::from([configuration_rows::DELETED.to_owned()]),
                )?;
                if let Some(bytes) =
                    logical_stored_row("ConfigSave", &deleted, configuration_rows::DELETED)?
                {
                    for (name, _) in
                        ibcmd_module_blob::parse_deleted_plain(&inflate_complete_row(&bytes)?)?
                    {
                        selected.insert(
                            name.split_once('.')
                                .map_or(name.as_str(), |(owner, _)| owner)
                                .to_ascii_lowercase(),
                        );
                    }
                }
            }
            selected.retain(|id| !kinds.contains_key(id));
            if !selected.is_empty() {
                let descriptors =
                    mssql::read_named_rows(client, database, SelectedTable::Config, &owners)?;
                for id in owners {
                    let packed = logical_stored_row("Config", &descriptors, &id)?
                        .context("owned Template hint has missing parent")?;
                    let tree = ibcmd_restructure::brace::parse_row_strict(&inflate_complete_row(
                        &packed,
                    )?)?;
                    if crate::metadata_model::export::names::owned_objects_strict(&tree)?
                        .iter()
                        .any(|(kind, id)| *kind == TEMPLATE_KIND && selected.contains(id))
                    {
                        return Ok(RegistryCandidate::Optional);
                    }
                }
            }
        }
        return Ok(RegistryCandidate::None);
    }
    let stage = mssql::read_named_rows(
        client,
        database,
        SelectedTable::ConfigSave,
        &BTreeSet::from([root.configuration_uuid.clone()]),
    )?;
    let Some(next) = logical_stored_row("ConfigSave", &stage, &root.configuration_uuid)? else {
        return Ok(RegistryCandidate::None);
    };
    let next_tree = ibcmd_restructure::brace::parse_row_strict(&inflate_complete_row(&next)?)?;
    use ibcmd_metadata_model::metadata_model::root::export::{
        configuration_default_role_ids, configuration_service_facts,
    };
    if configuration_default_role_ids(&tree)? != configuration_default_role_ids(&next_tree)? {
        return Ok(RegistryCandidate::Optional);
    }
    let option_order = |tree: &_| -> Result<Vec<String>> {
        Ok(configuration_service_facts(tree)?
            .children
            .into_iter()
            .filter(|(kind, _)| kind == ibcmd_restructure::service_cache::FUNCTIONAL_OPTION_KIND)
            .flat_map(|(_, ids)| ids)
            .collect())
    };
    if option_order(&tree)? != option_order(&next_tree)? {
        return Ok(RegistryCandidate::Optional);
    }
    let next = crate::metadata_model::export::names::root_kinds(&next_tree);
    let membership = kinds
        .iter()
        .any(|(id, kind)| !next.contains_key(id) && recognized(kind))
        || next
            .iter()
            .any(|(id, kind)| !kinds.contains_key(id) && recognized(kind));
    Ok(if membership {
        RegistryCandidate::Optional
    } else {
        RegistryCandidate::None
    })
}

const EXTENSION_STATE_TABLES: &[&str] = &[
    "ConfigCAS",
    "ConfigCASSave",
    "_ExtensionsInfo",
    "_ExtensionsInfoNGS",
    "_ExtensionsRestruct",
    "_ExtensionsRestructNGS",
];

fn append_registration_absence_guard(guard: &mut String) {
    guard.push_str("IF OBJECT_ID(N'dbo._ConfigChngR',N'U') IS NOT NULL OR OBJECT_ID(N'dbo._ConfigChngR_ExtProps',N'U') IS NOT NULL THROW 57316, 'retained root leaf registration preimage drifted', 1;\n");
}

fn node_relation_predicate() -> String {
    format!(
        "LOWER(s.name COLLATE Latin1_General_100_BIN2)=N'dbo' AND LOWER(t.name COLLATE Latin1_General_100_BIN2) LIKE N'[_]{}[0-9]%'",
        ibcmd_restructure::names::EXCHANGE_NODE_KIND.to_ascii_lowercase()
    )
}

fn read_node_relations(client: &dyn SqlClient, database: &str) -> Result<NodeRelationCensus> {
    let db = quote_ident(database)?;
    let mut names = Vec::new();
    client.read_rows(&format!(
        "SELECT t.name,s.name FROM {db}.sys.tables t JOIN {db}.sys.schemas s ON s.schema_id=t.schema_id WHERE {}",
        node_relation_predicate()), &[], &mut |row| {
        let name = row.text(0)?;
        ensure!(is_node_relation(name) && row.text(1)?.eq_ignore_ascii_case("dbo"),
            "unclassified SQL Server physical Node relation: {name}");
        names.push(name.to_owned());
        Ok(())
    })?;
    NodeRelationCensus::read(names.iter().map(String::as_str))
}

fn append_node_relation_guard(guard: &mut String, census: &NodeRelationCensus) -> Result<()> {
    let predicate = node_relation_predicate();
    let tables = "sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id";
    let names = census.names().collect::<Vec<_>>();
    let mut exact = format!(
        "IF (SELECT COUNT_BIG(*) FROM {tables} WHERE {predicate}) <> {} THROW 57316, 'retained root leaf Node relation census drifted', 1;\n",
        names.len()
    );
    for name in &names {
        writeln!(exact, "IF NOT EXISTS (SELECT 1 FROM {tables} WHERE {predicate} AND t.name COLLATE Latin1_General_100_BIN2=N'{}') THROW 57316, 'retained root leaf Node relation missing', 1;", quote_string(name)).unwrap();
    }
    guard.push_str(&exact);
    guard.push_str("DECLARE @ibcmd817_node_scope_touch int;\n");
    for name in names {
        writeln!(
            guard,
            "SELECT TOP(1) @ibcmd817_node_scope_touch=NULL FROM dbo.{} WITH(TABLOCKX,HOLDLOCK);",
            quote_ident(name)?
        )
        .unwrap();
    }
    guard.push_str(&exact);
    Ok(())
}

fn append_empty_scope_guard(guard: &mut String) {
    append_registration_absence_guard(guard);
    append_empty_extension_scope_guard(guard);
}

fn append_empty_extension_scope_guard(guard: &mut String) {
    guard.push_str("DECLARE @ibcmd817_leaf_scope_touch int;\n");
    for table in EXTENSION_STATE_TABLES {
        writeln!(guard, "IF OBJECT_ID(N'dbo.{table}',N'U') IS NULL THROW 57316, 'retained root leaf extension-state table missing', 1; SELECT TOP(1) @ibcmd817_leaf_scope_touch=NULL FROM dbo.{table} WITH(TABLOCKX,HOLDLOCK); IF EXISTS(SELECT 1 FROM dbo.{table}) THROW 57316, 'retained root leaf extension preimage drifted', 1;").unwrap();
    }
}

fn append_retained_scope_guard(
    guard: &mut String,
    needs_extension_guard: bool,
    distributed_empty: Option<&super::empty_registration::BoundScope>,
) {
    if let Some(bound) = distributed_empty {
        guard.push_str(&bound.guard);
        if needs_extension_guard {
            append_empty_extension_scope_guard(guard);
        }
    } else if needs_extension_guard {
        append_empty_scope_guard(guard);
    } else {
        append_registration_absence_guard(guard);
    }
}

pub(super) fn role_definition_mismatch(scope: &str, name: &str, columns: &[&str]) -> String {
    let object = format!("OBJECT_ID(N'{scope}dbo.{name}',N'U')");
    let column_table = format!("{scope}sys.columns");
    let mut check = format!(
        "{object} IS NULL OR (SELECT COUNT(*) FROM {column_table} WHERE object_id={object})<>{}",
        columns.len()
    );
    for (index, column) in columns.iter().enumerate() {
        write!(check," OR NOT EXISTS(SELECT 1 FROM {column_table} WHERE object_id={object} AND column_id={} AND LOWER(name)=N'{column}')",index+1).unwrap();
    }
    check
}

fn append_role_security_guard(guard: &mut String) {
    guard.push_str("DECLARE @ibcmd817_role_scope_touch int;\n");
    for (name, columns) in ROLE_SECURITY_RELATIONS {
        let mismatch = role_definition_mismatch("", name, columns);
        writeln!(guard,"IF {mismatch} THROW 57316, 'Role security relation definition drifted', 1; SELECT TOP(1) @ibcmd817_role_scope_touch=NULL FROM dbo.{name} WITH(TABLOCKX,HOLDLOCK); IF {mismatch} OR EXISTS(SELECT 1 FROM dbo.{name}) THROW 57316, 'Role security preimage changed', 1;").unwrap();
    }
}

fn functional_option_store_assertions(
    definitions: &[ibcmd_restructure::schema::PhysicalTable],
    locked: bool,
) -> Result<String> {
    let mut sql = String::new();
    if definitions.is_empty() {
        return Ok(sql);
    }
    if locked {
        sql.push_str("DECLARE @ibcmd817_fo_scope_touch int;\n");
    }
    for table in definitions {
        super::first::identifier(&table.name)?;
        for column in &table.columns {
            super::first::identifier(&column.name)?;
        }
        for index in &table.indexes {
            super::first::identifier(&index.name)?;
            for column in &index.columns {
                super::first::identifier(column)?;
            }
        }
        if let Some(key) = &table.inline_pk {
            super::first::identifier(key)?;
        }
        let object = format!("OBJECT_ID(N'dbo.{}',N'U')", quote_string(&table.name));
        writeln!(
            sql,
            "IF {object} IS NULL OR (SELECT COUNT_BIG(*) FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE LOWER(s.name COLLATE Latin1_General_100_BIN2)=N'dbo' AND LOWER(t.name COLLATE Latin1_General_100_BIN2)=N'{}')<>1 THROW 57316,'FunctionalOption store relation missing or ambiguous',1;",
            quote_string(&table.name.to_ascii_lowercase())
        )?;
        if locked {
            writeln!(
                sql,
                "SELECT TOP(1) @ibcmd817_fo_scope_touch=NULL FROM dbo.{} WITH(TABLOCKX,HOLDLOCK);",
                quote_ident(&table.name)?
            )?;
        }
        let mismatch = super::empty_registration::definition_predicate("", &table.name, table);
        writeln!(
            sql,
            "IF {mismatch} OR EXISTS (SELECT 1 FROM sys.columns WHERE object_id={object} AND is_computed=1) OR EXISTS (SELECT 1 FROM sys.indexes WHERE object_id={object} AND (has_filter=1 OR is_disabled=1 OR is_hypothetical=1)) OR EXISTS (SELECT 1 FROM sys.index_columns WHERE object_id={object} AND is_included_column=1) THROW 57316,'FunctionalOption physical store definition differs',1;"
        )?;
        ibcmd_restructure::extension::assert_structure(&mut sql, table, "");
    }
    Ok(sql)
}

pub(super) fn plan(
    client: &dyn SqlClient,
    database: &str,
    profile: BootstrapProfile,
    staged: &[RowMeta],
    active: &HashMap<(String, i32), RowMeta>,
) -> Result<Option<BoundRegistryEdit>> {
    let db = quote_ident(database)?;
    let source = mssql::read(client, database)?;
    let retained_resource_body = retained_root_resource_body_hint(&source)?;
    let mut query = String::from("SELECT CASE WHEN 1=0");
    if !retained_resource_body {
        for table in EXTENSION_STATE_TABLES {
            write!(query, " OR EXISTS (SELECT 1 FROM {db}.dbo.{table})").unwrap();
        }
    }
    query.push_str(" THEN 0 ELSE 1 END");
    if super::scalar_i64(client, &query)? != 1 {
        ensure!(
            !retained_resource_body,
            "retained root resource body does not have a registration-free preimage"
        );
        return Ok(None);
    }
    let node_relations = read_node_relations(client, database)?;
    let registration_present = super::empty_registration::read_presence(client, database)?;
    if let Some(proof) = crate::portable::replan_existing_enum_order(&source, profile)? {
        ensure!(
            !registration_present,
            "Enum order requires no distributed registration relations"
        );
        bind_metadata_inventory(&source, staged, active)?;
        let descriptors = proof
            .tables
            .iter()
            .map(|change| change.owner.clone())
            .collect::<BTreeSet<_>>();
        let check = check_change(&source, profile)?;
        let reasons = super::check_gate::RegistryReasonProof::verified(
            &source,
            source.fingerprint()?,
            check.reasons,
            |reason| {
                (reason.rule == crate::apply_check::RuleId::EnumValuesReordered
                    || (reason.rule == crate::apply_check::RuleId::EnumValueAddedOrDropped
                        && matches!(
                            reason.op,
                            Some(
                                crate::apply_check::ChangeOp::Added
                                    | crate::apply_check::ChangeOp::Removed
                            )
                        )))
                    && reason.class == crate::apply_check::ReasonClass::Data
                    && reason.kind == ENUM_KIND
                    && descriptors.contains(&reason.file_name.to_ascii_lowercase())
            },
        )?;
        let old_registry = logical_stored_row("Params", &source.params, REGISTRY)?
            .context("Enum Registry preimage missing")?;
        let registry = proof
            .params
            .iter()
            .find(|row| row.name == REGISTRY)
            .context("Enum Registry projection missing")?
            .clone();
        let cache_preimages = proof
            .params
            .iter()
            .filter(|row| row.name != REGISTRY)
            .map(|row| {
                Ok((
                    logical_stored_row("Params", &source.params, &row.name)?
                        .context("Enum cache preimage missing")?,
                    row.clone(),
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        let mut scope = String::new();
        append_empty_scope_guard(&mut scope);
        append_node_relation_guard(&mut scope, &node_relations)?;
        let mut guard = mssql::guard_sql(&source)?;
        guard.push_str(&scope);
        let runtime =
            super::enum_order::BoundRuntime::plan(client, database, source, proof, &scope)?;
        return Ok(Some(BoundRegistryEdit {
            descriptors,
            owned_form_owners: BTreeSet::new(),
            added_rows: BTreeSet::new(),
            removed_rows: Vec::new(),
            removed_parts: 0,
            palette_version_changed: false,
            role_lifecycle: false,
            preserves_role_assignments: false,
            role_security_post_guard: String::new(),
            resource_lifecycle: false,
            role_default_root: None,
            optional_leaf_bodies: BTreeSet::new(),
            new_leaf_kinds: HashMap::new(),
            registry,
            old_registry,
            cache_preimages,
            header_changes: 0,
            guard,
            scheduled_jobs: None,
            enum_order: Some(runtime),
            functional_option_stores: Vec::new(),
            property_gate_reasons: Some(reasons),
            distributed_registration_bound: false,
            retained_registration: None,
        }));
    }
    let distributed_empty = if registration_present {
        let Some(scope) = super::empty_registration::read(client, database, &source, profile)?
        else {
            return Ok(None);
        };
        Some(scope)
    } else {
        None
    };
    let scheduled_jobs = super::scheduled_jobs::plan(client, database, &source, profile)?;
    let mut bound = bind_with_registration(
        &source,
        profile,
        staged,
        active,
        Some(&node_relations),
        scheduled_jobs,
        distributed_empty.as_ref(),
    )?;
    if let Some(proof) = bound.as_mut().filter(|proof| proof.role_lifecycle) {
        let scope = format!("{db}.");
        let census = RoleSecurityCensus::read(|name, columns| {
            let mismatch = role_definition_mismatch(&scope, name, columns);
            ensure!(
                super::scalar_i64(
                    client,
                    &format!("SELECT CASE WHEN {mismatch} THEN 0 ELSE 1 END")
                )? == 1,
                "SQL Server Role security relation {name} has an unrecognized definition"
            );
            u64::try_from(super::scalar_i64(
                client,
                &format!("SELECT COUNT_BIG(*) FROM {scope}dbo.{name}"),
            )?)
            .map_err(Into::into)
        })?;
        if proof.preserves_role_assignments {
            let preservation = super::role_security::bind(client, database)?;
            proof.guard.push_str(&preservation.before);
            proof.role_security_post_guard = preservation.after;
        } else {
            census.require_empty()?;
            append_role_security_guard(&mut proof.guard);
        }
    }
    if let Some(proof) = bound
        .as_ref()
        .filter(|proof| !proof.functional_option_stores.is_empty())
    {
        let assertion = functional_option_store_assertions(&proof.functional_option_stores, false)?;
        let read = format!("USE {db};{assertion}SELECT CAST(1 AS bigint);");
        ensure!(
            super::scalar_i64(client, &read)? == 1,
            "SQL Server FunctionalOption store definition is not proven"
        );
    }
    Ok(bound)
}

fn same_clock(clock: &StoredTimestamp, meta: &str) -> bool {
    // RowMeta uses SQL style 121 and Snapshot style 126. Both retain the
    // complete date/time value; normalize the separator and trailing zero
    // fractional digits only.
    fn canonical(s: &str) -> String {
        let s = s.replace('T', " ");
        match s.split_once('.') {
            Some((whole, part)) if part.bytes().all(|b| b.is_ascii_digit()) => {
                let part = part.trim_end_matches('0');
                if part.is_empty() {
                    whole.to_owned()
                } else {
                    format!("{whole}.{part}")
                }
            }
            _ => s,
        }
    }
    matches!(clock,StoredTimestamp::SqlServer(value) if canonical(value)==canonical(meta))
}

fn bind_row(row: &StoredRow, meta: &RowMeta) -> Result<()> {
    ensure!(
        row.name == meta.name
            && i32::try_from(row.part)? == meta.part
            && i64::try_from(row.data_size)? == meta.data_size
            && i64::try_from(row.bytes.len())? == meta.byte_len
            && i16::from_le_bytes(u16::try_from(row.attributes)?.to_le_bytes()) == meta.attributes
            && hex_lower(&Sha256::digest(&row.bytes)).eq_ignore_ascii_case(&meta.sha256)
            && same_clock(&row.creation, &meta.creation)
            && same_clock(&row.modified, &meta.modified),
        "retained root leaf physical census changed for {}",
        row.name
    );
    Ok(())
}

fn bind_metadata_inventory(
    source: &ConfigurationSnapshot,
    staged: &[RowMeta],
    active: &HashMap<(String, i32), RowMeta>,
) -> Result<()> {
    let metas = staged
        .iter()
        .map(|r| (r.key(), r))
        .collect::<HashMap<_, _>>();
    ensure!(
        metas.len() == staged.len() && metas.len() == source.staged.len(),
        "retained root leaf staged census differs"
    );
    for row in &source.staged {
        bind_row(
            row,
            metas
                .get(&(row.name.to_lowercase(), i32::try_from(row.part)?))
                .context("retained root leaf staged part not in census")?,
        )?;
    }
    // The active map is the exact set of parts for staged logical names,
    // not every retained Config row.
    let names = staged
        .iter()
        .map(|r| r.name.to_lowercase())
        .collect::<BTreeSet<_>>();
    let replaced = source
        .active
        .iter()
        .filter(|r| names.contains(&r.name.to_lowercase()))
        .collect::<Vec<_>>();
    ensure!(
        replaced.len() == active.len(),
        "retained root leaf replaced census differs"
    );
    for row in replaced {
        bind_row(
            row,
            active
                .get(&(row.name.to_lowercase(), i32::try_from(row.part)?))
                .context("retained root leaf active part not in census")?,
        )?;
    }
    Ok(())
}

#[cfg(test)]
fn bind_with_node_relations(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    staged: &[RowMeta],
    active: &HashMap<(String, i32), RowMeta>,
    node_relations: Option<&NodeRelationCensus>,
) -> Result<Option<BoundRegistryEdit>> {
    bind_with_runtime(source, profile, staged, active, node_relations, None)
}

#[cfg(test)]
fn bind_with_runtime(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    staged: &[RowMeta],
    active: &HashMap<(String, i32), RowMeta>,
    node_relations: Option<&NodeRelationCensus>,
    scheduled_jobs: Option<super::scheduled_jobs::BoundRuntime>,
) -> Result<Option<BoundRegistryEdit>> {
    bind_with_registration(
        source,
        profile,
        staged,
        active,
        node_relations,
        scheduled_jobs,
        None,
    )
}

fn bind_with_registration(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    staged: &[RowMeta],
    active: &HashMap<(String, i32), RowMeta>,
    node_relations: Option<&NodeRelationCensus>,
    scheduled_jobs: Option<super::scheduled_jobs::BoundRuntime>,
    distributed_empty: Option<&super::empty_registration::BoundScope>,
) -> Result<Option<BoundRegistryEdit>> {
    let mut check = check_change(source, profile)?;
    let ordinary_display = crate::portable::display::admit(source, &check)?.is_some();
    let retained_resource_body = retained_root_resource_body_hint(source)?;
    let retained_resource_descriptor = retained_root_resource_descriptor_hint(source)?;
    let retained_rights_body = retained_role_body_hint(source)?;
    let retained_fo_content = retained_functional_option_content_hint(source)?;
    let job_proof = crate::portable::scheduled_jobs::prove(source, profile, &check)?;
    ensure!(
        job_proof.is_some() == scheduled_jobs.is_some(),
        "SQL Server ScheduledJob publication lacks its complete runtime proof"
    );
    if let Some(scope) = &scheduled_jobs {
        scope.require_source(source)?;
    }
    let optional_leaf = if job_proof.is_none()
        && (retained_resource_body
            || retained_resource_descriptor
            || retained_rights_body
            || retained_fo_content
            || check.stats.added_files != 0
            || check.stats.removed_files != 0
            || !ordinary_display)
    {
        admit_optional_leaf_lifecycle(source, profile, &mut check)?
    } else {
        None
    };
    ensure!(
        !retained_resource_body || optional_leaf.is_some(),
        "retained root resource body has no complete registry/cache proof"
    );
    ensure!(
        !retained_rights_body
            || optional_leaf
                .as_ref()
                .is_some_and(|leaf| leaf.role_lifecycle),
        "retained Role Rights body has no complete registry/security proof"
    );
    ensure!(
        !retained_fo_content
            || optional_leaf
                .as_ref()
                .is_some_and(|leaf| leaf.functional_option_lifecycle),
        "retained FunctionalOption Content has no complete inverse-cache proof"
    );
    let role_lifecycle = optional_leaf
        .as_ref()
        .is_some_and(|leaf| leaf.role_lifecycle);
    let preserves_role_assignments = optional_leaf
        .as_ref()
        .is_some_and(|leaf| leaf.role_lifecycle && leaf.proof.preserves_role_assignments());
    let resource_lifecycle = optional_leaf
        .as_ref()
        .is_some_and(|leaf| leaf.resource_lifecycle);
    let functional_option_lifecycle = optional_leaf
        .as_ref()
        .is_some_and(|leaf| leaf.functional_option_lifecycle);
    let mut property_gate_reasons = None;
    let proof = if let Some(proof) = job_proof {
        Some(proof)
    } else if let Some(leaf) = optional_leaf {
        Some(leaf.proof)
    } else {
        let unresolved = check.reasons.clone();
        match admit_retained_leaves(source, profile, &mut check)? {
            Some(proof) => {
                if !unresolved.is_empty() {
                    ensure!(
                        check.reasons.is_empty() && !check.needs_restructuring,
                        "retained property reasons have not been completely bound"
                    );
                    property_gate_reasons = Some(super::check_gate::RegistryReasonProof::verified(
                        source,
                        proof.source_fingerprint(),
                        unresolved,
                        crate::portable::storage_neutral_property_reason,
                    )?);
                }
                Some(proof)
            }
            None => admit_registry_membership(source, profile, &mut check)?,
        }
    };
    let owned = if proof.is_none() {
        use ibcmd_restructure::{
            names::{DbNames, EXCHANGE_NODE_KIND},
            service_cache::DB_NAMES,
        };
        let require_body_proof = !ordinary_display || {
            let dbnames = logical_stored_row("Params", &source.params, DB_NAMES)?
                .context("root leaf routing DBNames missing")?;
            DbNames::parse_row(&dbnames)?
                .numbers_of(EXCHANGE_NODE_KIND)
                .next()
                .is_some()
        };
        crate::portable::owned_templates::admit_owned_templates(
            source,
            profile,
            &mut check,
            require_body_proof,
        )?
    } else {
        None
    };
    let owned_form = if proof.is_none() && owned.is_none() {
        crate::portable::owned_forms::admit_owned_forms(source, profile, &mut check)?
    } else {
        None
    };
    let retained_owned_form_body = owned_form
        .as_ref()
        .is_some_and(|stage| stage.proof.retained_body_only());
    let registered_display = if proof.is_none() && owned.is_none() && owned_form.is_none() {
        crate::portable::display::admit_registered_descriptor(source, &check)?
    } else {
        None
    };
    if proof.is_none() && owned.is_none() && owned_form.is_none() && registered_display.is_none() {
        return Ok(None);
    }
    for state in source
        .schema_storage
        .iter()
        .filter(|state| state.id != 0 && !retained_resource_body && !retained_owned_form_body)
    {
        ensure!(
            state.id == 1
                && ibcmd_restructure::schema::DbSchema::parse(&state.current_schema)?.is_empty(),
            "retained root leaf requires settled empty extension schema"
        );
    }
    let dbnames = logical_stored_row(
        "Params",
        &source.params,
        ibcmd_restructure::service_cache::DB_NAMES,
    )?
    .context("retained root leaf DBNames absent")?;
    let registration_free = if let Some(bound) = distributed_empty {
        bound.require_source(source)?;
        ensure!(
            scheduled_jobs.is_none(),
            "retained ScheduledJob requires genuine configuration registration absence"
        );
        true
    } else if let Some(stage) = &owned_form {
        crate::portable::registrationless_node_scope(
            source,
            stage.proof.registration_free_node_ids.as_ref(),
            node_relations,
        )?
    } else if let Some(stage) = &owned {
        // plan() and the transactional guard independently establish
        // absence of both physical configuration-registration relations.
        crate::portable::registrationless_node_scope(
            source,
            stage.proof.registration_free_node_ids.as_ref(),
            node_relations,
        )?
    } else if registered_display.is_some() {
        crate::portable::registrations::registrationless_descriptor_scope(
            source,
            profile,
            node_relations,
        )?
    } else {
        let expected = proof
            .as_ref()
            .context("root leaf projection disappeared")?
            .registry
            .registration_free_node_ids
            .as_ref();
        if expected.is_some_and(BTreeSet::is_empty) && retained_resource_body {
            ibcmd_restructure::names::DbNames::parse_row(&dbnames)?
                .numbers_of(ibcmd_restructure::names::EXCHANGE_NODE_KIND)
                .next()
                .is_none()
        } else {
            crate::portable::registrationless_node_scope(source, expected, node_relations)?
        }
    };
    ensure!(
        registration_free,
        "retained root leaf requires no pending registration service work"
    );
    bind_metadata_inventory(source, staged, active)?;
    if let Some(display) = &registered_display {
        display.require_source(source)?;
    } else {
        ensure!(
            proof
                .as_ref()
                .map(|proof| proof.source_fingerprint())
                .or_else(|| owned.as_ref().map(|plan| plan.source_fingerprint()))
                .or_else(|| owned_form.as_ref().map(|plan| plan.source_fingerprint()))
                == Some(source.fingerprint()?),
            "retained root leaf snapshot changed"
        );
    }
    let old_registry = logical_stored_row("Params", &source.params, REGISTRY)?
        .context("retained root leaf registry absent")?;
    if let Some(display) = registered_display {
        let (bytes, header_changes) =
            crate::portable::display::registry_projection(&old_registry, &display.changes)?;
        let mut guard = mssql::guard_sql(source)?;
        append_retained_scope_guard(&mut guard, true, distributed_empty);
        if distributed_empty.is_none()
            && let Some(census) = node_relations
        {
            append_node_relation_guard(&mut guard, census)?;
        }
        let retained_registration = distributed_empty
            .map(|bound| bound.transition(source, &[], &bytes))
            .transpose()?
            .flatten();
        return Ok(Some(BoundRegistryEdit {
            descriptors: display.descriptors,
            owned_form_owners: BTreeSet::new(),
            added_rows: BTreeSet::new(),
            removed_rows: Vec::new(),
            removed_parts: 0,
            palette_version_changed: false,
            role_lifecycle: false,
            preserves_role_assignments: false,
            role_security_post_guard: String::new(),
            resource_lifecycle: false,
            role_default_root: None,
            optional_leaf_bodies: BTreeSet::new(),
            new_leaf_kinds: HashMap::new(),
            registry: ServiceRow {
                name: REGISTRY.into(),
                bytes,
            },
            old_registry,
            cache_preimages: Vec::new(),
            header_changes,
            guard,
            scheduled_jobs: None,
            enum_order: None,
            functional_option_stores: Vec::new(),
            property_gate_reasons: None,
            distributed_registration_bound: distributed_empty.is_some(),
            retained_registration,
        }));
    }
    if let Some(owned_form) = owned_form {
        let proof = owned_form.proof;
        let physical_removed = source
            .active
            .iter()
            .filter(|row| proof.removed_rows.contains(&row.name.to_ascii_lowercase()))
            .map(|row| row.name.clone())
            .collect::<Vec<_>>();
        let removed_parts = physical_removed.len();
        let removed_rows = physical_removed
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        ensure!(
            removed_rows.len() == proof.removed_rows.len(),
            "SQL owned Form removed physical census differs"
        );
        let descriptors = proof
            .owner_descriptors
            .union(&proof.changed_forms)
            .cloned()
            .chain(proof.root_footer_refresh.iter().cloned())
            .collect();
        let new_leaf_kinds = proof
            .changed_forms
            .iter()
            .filter(|id| proof.added_rows.contains(*id))
            .map(|id| (id.clone(), ibcmd_restructure::service_cache::FORM_KIND))
            .collect();
        let cache_preimages = proof
            .caches
            .into_iter()
            .map(|row| {
                let before = logical_stored_row("Params", &source.params, &row.name)?
                    .context("owned Form cache preimage absent")?;
                Ok((before, row))
            })
            .collect::<Result<Vec<_>>>()?;
        let mut guard = mssql::guard_sql(source)?;
        append_retained_scope_guard(&mut guard, !retained_owned_form_body, distributed_empty);
        let retained_registration = distributed_empty
            .map(|bound| bound.transition(source, &removed_rows, &proof.registry.bytes))
            .transpose()?
            .flatten();
        if distributed_empty.is_none()
            && let Some(census) = node_relations
        {
            append_node_relation_guard(&mut guard, census)?;
        }
        return Ok(Some(BoundRegistryEdit {
            descriptors,
            owned_form_owners: proof.owner_descriptors,
            added_rows: proof.added_rows,
            removed_rows,
            removed_parts,
            palette_version_changed: false,
            role_lifecycle: false,
            preserves_role_assignments: false,
            role_security_post_guard: String::new(),
            resource_lifecycle: !retained_owned_form_body,
            role_default_root: None,
            optional_leaf_bodies: proof
                .new_bodies
                .union(&proof.changed_bodies)
                .cloned()
                .collect(),
            new_leaf_kinds,
            registry: proof.registry,
            old_registry,
            cache_preimages,
            header_changes: proof.changed_forms.len(),
            guard,
            // This early route is reached only after the ScheduledJob
            // proof was absent; it owns no runtime publication plan.
            scheduled_jobs: None,
            enum_order: None,
            functional_option_stores: Vec::new(),
            property_gate_reasons: None,
            distributed_registration_bound: distributed_empty.is_some(),
            retained_registration,
        }));
    }
    if let Some(owned) = owned {
        let proof = owned.proof;
        let physical_removed = source
            .active
            .iter()
            .filter(|row| proof.removed_rows.contains(&row.name.to_ascii_lowercase()))
            .map(|row| row.name.clone())
            .collect::<Vec<_>>();
        let removed_parts = physical_removed.len();
        let removed_rows = physical_removed
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        ensure!(
            removed_rows.len() == proof.removed_rows.len(),
            "SQL owned Template removed physical census differs"
        );
        let descriptors = proof
            .owner_descriptors
            .union(&proof.changed_templates)
            .cloned()
            .collect();
        let new_leaf_kinds = proof
            .changed_templates
            .iter()
            .filter(|id| proof.added_rows.contains(*id))
            .map(|id| (id.clone(), TEMPLATE_KIND))
            .collect();
        let before_help = logical_stored_row("Params", &source.params, HELP_PROPS)?
            .context("owned Template HelpProps absent")?;
        let mut guard = mssql::guard_sql(source)?;
        append_retained_scope_guard(&mut guard, true, distributed_empty);
        let retained_registration = distributed_empty
            .map(|bound| bound.transition(source, &removed_rows, &proof.registry.bytes))
            .transpose()?
            .flatten();
        if distributed_empty.is_none()
            && let Some(census) = node_relations
        {
            append_node_relation_guard(&mut guard, census)?;
        }
        return Ok(Some(BoundRegistryEdit {
            descriptors,
            owned_form_owners: BTreeSet::new(),
            added_rows: proof.added_rows,
            removed_rows,
            removed_parts,
            palette_version_changed: false,
            role_lifecycle: false,
            preserves_role_assignments: false,
            role_security_post_guard: String::new(),
            resource_lifecycle: true,
            role_default_root: None,
            optional_leaf_bodies: proof.new_bodies,
            new_leaf_kinds,
            registry: proof.registry,
            old_registry,
            cache_preimages: vec![(before_help, proof.help_props)],
            header_changes: proof.changed_templates.len(),
            guard,
            scheduled_jobs: None,
            enum_order: None,
            functional_option_stores: Vec::new(),
            property_gate_reasons: None,
            distributed_registration_bound: distributed_empty.is_some(),
            retained_registration,
        }));
    }
    let proof = proof.context("root registry projection disappeared")?;
    let mut descriptors = proof
        .registry
        .modified
        .iter()
        .map(|change| change.before.uuid.clone())
        .collect::<BTreeSet<_>>();
    let mut role_default_root = None;
    if !proof.added_rows.is_empty()
        || !proof.removed_rows.is_empty()
        || role_lifecycle
        || resource_lifecycle
        || proof.registry.functional_option_order_changed
    {
        let root = logical_stored_row("Config", &source.active, configuration_rows::ROOT)?
            .context("registry membership root missing")?;
        let root = parse_root_plain(&inflate_complete_row(&root)?)?
            .configuration_uuid
            .to_ascii_lowercase();
        if proof.registry.default_roles.is_some() {
            role_default_root = Some(root.clone());
        }
        descriptors.insert(root);
    }
    let physical_removed = source
        .active
        .iter()
        .filter(|row| proof.removed_rows.contains(&row.name.to_ascii_lowercase()))
        .map(|row| row.name.clone())
        .collect::<Vec<_>>();
    let removed_parts = physical_removed.len();
    let removed_rows = physical_removed
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    ensure!(
        removed_rows.len() == proof.removed_rows.len(),
        "SQL removed root row census differs from logical identities"
    );
    let mut optional_leaf_bodies = BTreeSet::new();
    let mut new_leaf_kinds = HashMap::new();
    for change in &proof.registry.added {
        if let RootLeafService::ScheduledJobRuntime { defaults } = &change.service {
            new_leaf_kinds.insert(
                change.uuid.clone(),
                ibcmd_restructure::service_cache::SCHEDULED_JOB_KIND,
            );
            if defaults.has_schedule() {
                optional_leaf_bodies.insert(format!(
                    "{}{}",
                    change.uuid,
                    ibcmd_restructure::scheduled_jobs::JobLayout::SCHEDULE_STORAGE_SUFFIX
                ));
            }
        }
    }
    for change in &proof.registry.modified {
        if change.body_changed
            && let RootLeafService::ScheduledJobRuntime { defaults } = &change.after.service
            && defaults.has_schedule()
        {
            optional_leaf_bodies.insert(format!(
                "{}{}",
                change.after.uuid,
                ibcmd_restructure::scheduled_jobs::JobLayout::SCHEDULE_STORAGE_SUFFIX
            ));
        }
    }
    if functional_option_lifecycle {
        for change in &proof.registry.added {
            if change.kind == ibcmd_restructure::service_cache::FUNCTIONAL_OPTION_KIND {
                new_leaf_kinds.insert(
                    change.uuid.clone(),
                    ibcmd_restructure::service_cache::FUNCTIONAL_OPTION_KIND,
                );
            }
        }
    }
    if role_lifecycle || resource_lifecycle {
        for change in &proof.registry.added {
            if let Some((suffix, has_body)) = change.service.optional_body() {
                let kind = change
                    .service
                    .optional_family()
                    .context("optional leaf body has no measured family")?;
                new_leaf_kinds.insert(change.uuid.clone(), kind);
                if has_body {
                    optional_leaf_bodies.insert(format!("{}.{suffix}", change.uuid));
                }
            }
        }
        for change in &proof.registry.modified {
            if change.body_changed
                && let Some((suffix, true)) = change.after.service.optional_body()
            {
                optional_leaf_bodies.insert(format!("{}.{suffix}", change.after.uuid));
            }
        }
    }
    let header_changes = proof
        .registry
        .modified
        .iter()
        .filter(|change| change.registry_header_changed)
        .count();
    let cache_preimages = proof
        .common_form_caches
        .into_iter()
        .chain(proof.functional_option_cache)
        .map(|row| {
            let before = logical_stored_row("Params", &source.params, &row.name)?
                .context("root leaf cache preimage absent")?;
            Ok((before, row))
        })
        .collect::<Result<Vec<_>>>()?;
    let mut guard = mssql::guard_sql(source)?;
    let functional_option_stores = proof.registry.functional_option_stores.clone();
    guard.push_str(&functional_option_store_assertions(
        &functional_option_stores,
        true,
    )?);
    append_retained_scope_guard(&mut guard, !retained_resource_body, distributed_empty);
    let retained_registration = distributed_empty
        .map(|bound| bound.transition(source, &removed_rows, &proof.registry.registry.bytes))
        .transpose()?
        .flatten();
    if distributed_empty.is_none()
        && !(retained_resource_body
            && proof
                .registry
                .registration_free_node_ids
                .as_ref()
                .is_some_and(BTreeSet::is_empty))
        && let Some(census) = node_relations
    {
        append_node_relation_guard(&mut guard, census)?;
    }
    Ok(Some(BoundRegistryEdit {
        descriptors,
        owned_form_owners: BTreeSet::new(),
        added_rows: proof.added_rows,
        removed_rows,
        removed_parts,
        palette_version_changed: proof.palette_version_changed,
        role_lifecycle,
        preserves_role_assignments,
        role_security_post_guard: String::new(),
        resource_lifecycle,
        role_default_root,
        optional_leaf_bodies,
        new_leaf_kinds,
        registry: proof.registry.registry,
        old_registry,
        cache_preimages,
        header_changes,
        guard,
        scheduled_jobs,
        enum_order: None,
        functional_option_stores,
        property_gate_reasons,
        distributed_registration_bound: distributed_empty.is_some(),
        retained_registration,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::role_fixture;
    use crate::style_fixture;
    use crate::{
        portable::plan_first,
        snapshot::{StoredRow, StoredTimestamp, file},
        test_scratch::TestScratch,
    };
    use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor};
    use ibcmd_restructure::{
        names::deflate,
        service_cache::{SI_VERSIONS, rows::REGISTRY},
    };
    use ibcmd_restructure_engine::restructure::bootstrap::BootstrapOptions;
    use sha2::{Digest, Sha256};
    use std::{collections::BTreeMap, fs, io::Read, path::PathBuf, sync::Arc};

    // Synthetic physical-catalog observation, independently derived from
    // the fixture's unchanged schema, not its challenged DBNames/NamesTables.
    fn bind(
        source: &ConfigurationSnapshot,
        profile: BootstrapProfile,
        staged: &[RowMeta],
        active: &HashMap<(String, i32), RowMeta>,
    ) -> Result<Option<BoundRegistryEdit>> {
        let physical = NodeRelationCensus::from_fixture_schema(source)?;
        bind_with_node_relations(source, profile, staged, active, Some(&physical))
    }

    fn first_packed(
        profile: BootstrapProfile,
        packed: BTreeMap<String, Vec<u8>>,
    ) -> ConfigurationSnapshot {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/file-infobase/tiny.1CD.gz");
        let path =
            std::env::temp_dir().join(format!("ibcmd-sql-registry-leaf-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&path).unwrap();
        let scratch = TestScratch::adopt(path);
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(fs::File::open(fixture).unwrap())
            .read_to_end(&mut bytes)
            .unwrap();
        fs::write(scratch.join("1Cv8.1CD"), bytes).unwrap();
        let mut session = ibcmd_filedb::open_for_write(&scratch).unwrap();
        let mut initial = file::read(&mut session).unwrap().configuration;
        drop(session);
        let stamp = initial.active[0].modified.clone();
        let row = |name: String, bytes: Vec<u8>| StoredRow {
            name,
            part: 0,
            creation: stamp.clone(),
            modified: stamp.clone(),
            attributes: 0,
            data_size: bytes.len() as u64,
            bytes,
        };
        initial.active.clear();
        initial.staged = packed
            .into_iter()
            .map(|(name, bytes)| row(name, bytes))
            .collect();
        initial
            .params
            .retain(|r| !r.name.ends_with(".si") && !r.name.eq_ignore_ascii_case(SI_VERSIONS));
        initial
            .files
            .retain(|r| !r.name.eq_ignore_ascii_case("MobileVersions.dat"));
        plan_first(
            &initial,
            &BootstrapOptions {
                profile,
                ..Default::default()
            },
            &stamp,
        )
        .unwrap()
        .output()
        .clone()
    }

    fn style_edit_stage(
        profile: BootstrapProfile,
        header_change: bool,
    ) -> (ConfigurationSnapshot, String) {
        let style = style_fixture::style_stage(profile);
        assert_ne!(style.packed[&style.body], style.changed);
        let mut source = first_packed(profile, style.packed);
        let row = |name: String, bytes: Vec<u8>| StoredRow {
            name,
            part: 0,
            creation: source.active[0].creation.clone(),
            modified: source.active[0].modified.clone(),
            attributes: 0,
            data_size: bytes.len() as u64,
            bytes,
        };
        let (runtime, dialect) = match profile {
            BootstrapProfile::Platform83 => ("8.3.27.2214", "2.20"),
            BootstrapProfile::Platform85 => ("8.5.1.1529", "2.21"),
        };
        let public = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../../tests/fixtures/1c-fixtures/coverage/{runtime}/combined/native"
        ));
        let anchor = PathBuf::from("retained-sql-style-item");
        let relative = "StyleItems/CovStyleColorTomato.xml";
        let xml = fs::read_to_string(public.join(relative)).unwrap();
        assert_eq!(xml.matches("web:Tomato").count(), 1);
        let mut edited = xml.replace("web:Tomato", "web:Linen");
        if header_change {
            assert_eq!(edited.matches("<Synonym/>").count(), 1);
            edited=edited.replace("<Synonym/>","<Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>Verified retained leaf</v8:content></v8:item></Synonym>");
        }
        let edited = edited.into_bytes();
        let path = anchor.join(relative);
        let context = DescriptorContext::with_files(
            &anchor,
            dialect,
            &[(path.clone(), Arc::new(edited.clone()))],
        )
        .unwrap();
        let changed =
            deflate(&compile_descriptor("StyleItem", &path, &edited, &context).unwrap()).unwrap();
        let versions = source.active.iter().find(|r| r.name == "versions").unwrap();
        let next = ibcmd_module_blob::patch_versions_blob_bytes(
            &versions.bytes,
            std::slice::from_ref(&style.item),
            false,
        )
        .unwrap()
        .blob;
        source.staged = vec![
            row(style.item.clone(), changed),
            row("versions".into(), next),
            row("deleted".into(), deflate(b"0").unwrap()),
        ];
        let clock = StoredTimestamp::SqlServer("4026-12-04T01:02:03".into());
        for row in source
            .active
            .iter_mut()
            .chain(&mut source.staged)
            .chain(&mut source.params)
            .chain(&mut source.files)
        {
            row.creation = clock.clone();
            row.modified = clock.clone();
        }
        (source, style.item)
    }

    fn membership_stage(
        profile: BootstrapProfile,
        add: bool,
        dependent_style: bool,
        palette: bool,
    ) -> (ConfigurationSnapshot, String, String) {
        use ibcmd_metadata_model::metadata_model::root;
        let (runtime, dialect, empty) = match profile {
            BootstrapProfile::Platform83 => ("8.3.27.2214", "2.20", "empty-xml-8.3.27"),
            BootstrapProfile::Platform85 => ("8.5.1.1529", "2.21", "empty-xml-8.5.1"),
        };
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        let scaffold = fixtures.join("file-infobase").join(empty);
        let public = fixtures.join(format!("1c-fixtures/coverage/{runtime}/combined/native"));
        let (kind, name, item_path) = if palette {
            assert_eq!(profile, BootstrapProfile::Platform85);
            assert!(!dependent_style);
            (
                "PaletteColor",
                "CovTemplate",
                "PaletteColors/CovTemplate.xml",
            )
        } else {
            (
                "StyleItem",
                "CovStyleColorTomato",
                "StyleItems/CovStyleColorTomato.xml",
            )
        };
        let anchor = PathBuf::from("registry-membership-sql");
        let pack = |present: bool| {
            let mut xml = fs::read_to_string(scaffold.join("Configuration.xml")).unwrap();
            if dependent_style {
                xml = xml.replace(
                    "</ChildObjects>",
                    "<Style>CovTemplate</Style><Style>CovErpParityStyle</Style></ChildObjects>",
                );
            }
            if present {
                xml = xml.replace(
                    "</ChildObjects>",
                    &format!("<{kind}>{name}</{kind}></ChildObjects>"),
                );
            }
            let mut files = vec![
                (
                    anchor.join("Configuration.xml"),
                    Arc::new(xml.as_bytes().to_vec()),
                ),
                (
                    anchor.join("Languages/Русский.xml"),
                    Arc::new(fs::read(scaffold.join("Languages/Русский.xml")).unwrap()),
                ),
            ];
            if dependent_style {
                for path in ["Styles/CovTemplate.xml", "Styles/CovErpParityStyle.xml"] {
                    files.push((
                        anchor.join(path),
                        Arc::new(fs::read(public.join(path)).unwrap()),
                    ));
                }
            }
            if present {
                files.push((
                    anchor.join(item_path),
                    Arc::new(fs::read(public.join(item_path)).unwrap()),
                ));
            }
            let context = DescriptorContext::with_files(&anchor, dialect, &files).unwrap();
            let facts = root::configuration_facts(xml.as_bytes()).unwrap();
            let mut packed = BTreeMap::from([
                ("root".into(), deflate(&root::root_row(&facts)).unwrap()),
                (
                    "version".into(),
                    deflate(&root::version_row(&facts).unwrap()).unwrap(),
                ),
            ]);
            for entry in context.index.objects.values() {
                let bytes = &files
                    .iter()
                    .find(|(path, _)| path == &entry.path)
                    .unwrap()
                    .1;
                packed.insert(
                    entry.uuid.clone(),
                    deflate(
                        &compile_descriptor(&entry.kind, &entry.path, bytes, &context).unwrap(),
                    )
                    .unwrap(),
                );
            }
            (
                packed,
                facts.uuid,
                context
                    .index
                    .uuid_of(&format!("{kind}.{name}"))
                    .map(str::to_owned),
            )
        };
        let (mut old, config, old_item) = pack(!add);
        let (next, next_config, new_item) = pack(add);
        assert_eq!(config, next_config);
        let item = old_item.or(new_item).unwrap();
        if dependent_style {
            assert!(!add);
            let style = style_fixture::style_stage(profile);
            assert_eq!(style.item, item);
            old.insert(style.body.clone(), style.packed[&style.body].clone());
        }
        let names = old.keys().cloned().collect::<Vec<_>>();
        old.insert(
            "versions".into(),
            deflate(&root::versions_row(&names, || {
                uuid::Uuid::new_v4().to_string()
            }))
            .unwrap(),
        );
        let mut source = first_packed(profile, old);
        let previous = logical_stored_row("Config", &source.active, "versions")
            .unwrap()
            .unwrap();
        let mut versions = ibcmd_restructure::configuration_service::parse_versions_plain(
            &inflate_complete_row(&previous).unwrap(),
        )
        .unwrap();
        versions
            .entries
            .insert(config.clone(), uuid::Uuid::new_v4().to_string());
        if palette {
            versions
                .entries
                .insert("version".into(), uuid::Uuid::new_v4().to_string());
        }
        if add {
            assert!(
                versions
                    .entries
                    .insert(item.clone(), uuid::Uuid::new_v4().to_string())
                    .is_none()
            );
        } else {
            assert!(versions.entries.remove(&item).is_some());
        }
        let names = versions.entries.keys().cloned().collect::<Vec<_>>();
        let mut ids = std::iter::once(uuid::Uuid::new_v4().to_string())
            .chain(versions.entries.values().cloned());
        let versions = deflate(&root::versions_row(&names, || ids.next().unwrap())).unwrap();
        assert!(ids.next().is_none());
        let deleted = if add {
            deflate(b"0").unwrap()
        } else {
            ibcmd_module_blob::deleted_row(std::slice::from_ref(&item)).unwrap()
        };
        let mut staged = BTreeMap::from([
            (config.clone(), next[&config].clone()),
            ("versions".into(), versions),
            ("deleted".into(), deleted),
        ]);
        if palette {
            let before = ibcmd_restructure::brace::parse_row_strict(
                &inflate_complete_row(
                    &logical_stored_row("Config", &source.active, &config)
                        .unwrap()
                        .unwrap(),
                )
                .unwrap(),
            )
            .unwrap();
            let after = ibcmd_restructure::brace::parse_row_strict(
                &inflate_complete_row(&next[&config]).unwrap(),
            )
            .unwrap();
            let base_version = logical_stored_row("Config", &source.active, "version")
                .unwrap()
                .unwrap();
            let projection = root::project_palette_version(
                &before,
                &after,
                &inflate_complete_row(&base_version).unwrap(),
            )
            .unwrap()
            .unwrap();
            staged.insert(
                "version".into(),
                deflate(&root::render_version_row(&projection)).unwrap(),
            );
        }
        if add {
            staged.insert(item.clone(), next[&item].clone());
        }
        let clock = StoredTimestamp::SqlServer("4026-12-04T01:02:03".into());
        source.staged = staged
            .into_iter()
            .map(|(name, bytes)| StoredRow {
                name,
                part: 0,
                creation: clock.clone(),
                modified: clock.clone(),
                attributes: 0,
                data_size: bytes.len() as u64,
                bytes,
            })
            .collect();
        for row in source
            .active
            .iter_mut()
            .chain(&mut source.params)
            .chain(&mut source.files)
        {
            row.creation = clock.clone();
            row.modified = clock.clone();
        }
        (source, config, item)
    }

    fn meta(row: &StoredRow) -> RowMeta {
        RowMeta {
            name: row.name.clone(),
            part: row.part.try_into().unwrap(),
            data_size: row.data_size.try_into().unwrap(),
            byte_len: row.bytes.len().try_into().unwrap(),
            attributes: row.attributes.try_into().unwrap(),
            creation: "4026-12-04 01:02:03.000".into(),
            modified: "4026-12-04 01:02:03.000".into(),
            sha256: super::super::model::hex_lower(&Sha256::digest(&row.bytes)),
        }
    }

    fn role_transition(
        profile: BootstrapProfile,
        before: role_fixture::RoleStage,
        after: role_fixture::RoleStage,
    ) -> (ConfigurationSnapshot, BTreeSet<String>, BTreeSet<String>) {
        assert_eq!(before.row, after.row);
        assert_eq!(before.catalog, after.catalog);
        assert_eq!(before.changed, after.changed);
        transition_packed(profile, before.packed, after.packed)
    }

    #[test]
    fn isolated_role_description_preserves_rights_without_security_lifecycle() {
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let before = role_fixture::role_stage(profile);
            let after = role_fixture::role_stage_with_comment(profile);
            let role = before.row.strip_suffix(".0").unwrap().to_owned();
            assert_eq!(before.packed[&before.row], after.packed[&after.row]);
            let (source, added, removed) = role_transition(profile, before, after);
            assert!(added.is_empty() && removed.is_empty());
            let verdict = check_change(&source, profile).unwrap();
            assert!(
                crate::portable::display::admit_registered_descriptor(&source, &verdict)
                    .unwrap()
                    .is_some()
            );
            let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
            let names = staged
                .iter()
                .map(|r| r.name.as_str())
                .collect::<BTreeSet<_>>();
            let active = source
                .active
                .iter()
                .filter(|r| names.contains(r.name.as_str()))
                .map(|r| {
                    let item = meta(r);
                    (item.key(), item)
                })
                .collect();
            assert!(candidate(&SelectedSnapshot(&source), "synthetic", &staged, &active).unwrap());
            let relations = NodeRelationCensus::from_fixture_schema(&source).unwrap();
            let proof = bind_with_registration(
                &source,
                profile,
                &staged,
                &active,
                Some(&relations),
                None,
                None,
            )
            .unwrap()
            .expect("isolated retained-role descriptor publication proof");
            assert_eq!(proof.descriptors, BTreeSet::from([role]));
            assert!(!proof.role_lifecycle && !proof.distributed_registration_bound);
            assert!(proof.added_rows.is_empty() && proof.removed_rows.is_empty());
            assert!(proof.optional_leaf_bodies.is_empty());
            assert_eq!(proof.old_registry, proof.registry.bytes);
            assert_eq!(proof.header_changes, 0);
            assert!(proof.guard.contains("registration preimage drifted"));
            assert!(proof.guard.contains("Node relation census drifted"));
            let foreign_node = NodeRelationCensus::read(["_Node53"]).unwrap();
            assert!(
                bind_with_registration(
                    &source,
                    profile,
                    &staged,
                    &active,
                    Some(&foreign_node),
                    None,
                    None
                )
                .is_err()
            );
        }
    }

    #[test]
    fn retained_role_rights_body_selects_locked_optional_leaf_proof() {
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let before = role_fixture::role_stage(profile);
            let mut after = before.packed.clone();
            let body = before.row.clone();
            after.insert(body.clone(), before.changed.clone());
            let (mut source, added, removed) = transition_packed(profile, before.packed, after);
            assert!(added.is_empty() && removed.is_empty());
            let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
            let names = staged
                .iter()
                .map(|r| r.name.as_str())
                .collect::<BTreeSet<_>>();
            let active = source
                .active
                .iter()
                .filter(|row| names.contains(row.name.as_str()))
                .map(|row| {
                    let meta = meta(row);
                    (meta.key(), meta)
                })
                .collect();
            assert!(candidate(&SelectedSnapshot(&source), "synthetic", &staged, &active).unwrap());
            assert!(crate::portable::role_lifecycle_hint(&source).unwrap());
            let proof = bind(&source, profile, &staged, &active)
                .unwrap()
                .expect("retained Role Rights publication proof");
            assert!(proof.role_lifecycle && !proof.resource_lifecycle);
            assert!(proof.preserves_role_assignments);
            assert!(proof.optional_leaf_bodies.contains(&body));
            assert!(proof.added_rows.is_empty() && proof.removed_rows.is_empty());
            assert!(proof.role_default_root.is_none());
            assert_eq!(proof.old_registry, proof.registry.bytes);
            let mut drifted = staged.clone();
            drifted[0].sha256.clear();
            assert!(bind(&source, profile, &drifted, &active).is_err());
            use crate::portable::{ChangeContext, StructuralFacts, plan_change};
            use crate::restructure::extensions::ExtensionInputs;
            let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
            for row in source
                .active
                .iter_mut()
                .chain(&mut source.staged)
                .chain(&mut source.params)
                .chain(&mut source.files)
            {
                row.creation = stamp.clone();
                row.modified = stamp.clone();
            }
            let binding = "retained Role body synthetic locked facts".to_owned();
            let context =
                ChangeContext::verified(&source, binding.clone(), profile, false).unwrap();
            let facts = StructuralFacts::verified(
                &source,
                binding,
                BTreeSet::new(),
                ExtensionInputs {
                    adoptions_read: true,
                    ..Default::default()
                },
            )
            .unwrap();
            let missing = context
                .clone()
                .with_structural_facts(&source, facts.clone())
                .unwrap();
            assert!(plan_change(&source, &missing, &stamp).is_err());
            let occupied = RoleSecurityCensus::read(|_, _| Ok(1)).unwrap();
            let occupied = context
                .clone()
                .with_structural_facts(&source, facts.clone().with_role_security(occupied))
                .unwrap();
            let assigned = plan_change(&source, &occupied, &stamp).unwrap();
            assert!(assigned.output().staged.is_empty() && assigned.created_tables().is_empty());
            assert_eq!(assigned.output().published_schema, source.published_schema);
            assert_eq!(assigned.output().schema_storage, source.schema_storage);
            let empty = RoleSecurityCensus::read(|_, _| Ok(0)).unwrap();
            let context = context
                .with_structural_facts(&source, facts.with_role_security(empty))
                .unwrap();
            let plan = plan_change(&source, &context, &stamp).unwrap();
            assert!(plan.output().staged.is_empty() && plan.created_tables().is_empty());
            assert_eq!(plan.output().published_schema, source.published_schema);
            assert_eq!(plan.output().schema_storage, source.schema_storage);
        }
    }

    fn transition_packed(
        profile: BootstrapProfile,
        before: BTreeMap<String, Vec<u8>>,
        next: BTreeMap<String, Vec<u8>>,
    ) -> (ConfigurationSnapshot, BTreeSet<String>, BTreeSet<String>) {
        let old = before.clone();
        let mut source = first_packed(profile, before);
        let added = next
            .keys()
            .filter(|name| !old.contains_key(*name))
            .cloned()
            .collect::<BTreeSet<_>>();
        let removed = old
            .keys()
            .filter(|name| !next.contains_key(*name))
            .cloned()
            .collect::<BTreeSet<_>>();
        let mut changes = next
            .into_iter()
            .filter(|(name, bytes)| name != "versions" && old.get(name) != Some(bytes))
            .collect::<BTreeMap<_, _>>();
        let old_versions = logical_stored_row("Config", &source.active, "versions")
            .unwrap()
            .unwrap();
        let mut versions = ibcmd_restructure::configuration_service::parse_versions_plain(
            &inflate_complete_row(&old_versions).unwrap(),
        )
        .unwrap();
        for name in &removed {
            assert!(versions.entries.remove(name).is_some());
        }
        for name in changes.keys() {
            versions
                .entries
                .insert(name.clone(), uuid::Uuid::new_v4().to_string());
        }
        let names = versions.entries.keys().cloned().collect::<Vec<_>>();
        let mut ids = std::iter::once(uuid::Uuid::new_v4().to_string())
            .chain(versions.entries.values().cloned());
        changes.insert(
            "versions".into(),
            deflate(&ibcmd_metadata_model::metadata_model::root::versions_row(
                &names,
                || ids.next().unwrap(),
            ))
            .unwrap(),
        );
        let deleted = removed.iter().cloned().collect::<Vec<_>>();
        changes.insert(
            "deleted".into(),
            ibcmd_module_blob::deleted_row(&deleted).unwrap(),
        );
        let clock = StoredTimestamp::SqlServer("4026-12-04T01:02:03".into());
        source.staged = changes
            .into_iter()
            .map(|(name, bytes)| StoredRow {
                name,
                part: 0,
                creation: clock.clone(),
                modified: clock.clone(),
                attributes: 0,
                data_size: bytes.len() as u64,
                bytes,
            })
            .collect();
        for row in source
            .active
            .iter_mut()
            .chain(&mut source.params)
            .chain(&mut source.files)
        {
            row.creation = clock.clone();
            row.modified = clock.clone();
        }
        (source, added, removed)
    }

    /// A compact closed graph compiled from the public synthetic job and
    /// its declared CommonModule, never a saved application descriptor.
    fn scheduled_job_stage(
        profile: BootstrapProfile,
        predefined: bool,
        edited: bool,
        enabled: bool,
    ) -> BTreeMap<String, Vec<u8>> {
        scheduled_job_stage_variant(profile, predefined, edited, enabled, JobEdit::None)
    }

    #[derive(Clone, Copy, Debug)]
    enum JobEdit {
        Absent,
        WithSecond,
        Schedule,
        ScheduleChanged,
        None,
        Rename,
        Handler,
        Synonym,
    }

    fn scheduled_job_stage_variant(
        profile: BootstrapProfile,
        predefined: bool,
        edited: bool,
        enabled: bool,
        variant: JobEdit,
    ) -> BTreeMap<String, Vec<u8>> {
        use ibcmd_metadata_model::metadata_model::root;
        let (runtime, dialect, empty) = match profile {
            BootstrapProfile::Platform83 => ("8.3.27.2214", "2.20", "empty-xml-8.3.27"),
            BootstrapProfile::Platform85 => ("8.5.1.1529", "2.21", "empty-xml-8.5.1"),
        };
        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        let scaffold = repo.join("file-infobase").join(empty);
        let public = repo.join(format!("1c-fixtures/coverage/{runtime}/combined/native"));
        let anchor = PathBuf::from("existing-scheduled-job");
        let mut configuration = fs::read_to_string(scaffold.join("Configuration.xml")).unwrap().replace("</ChildObjects>","<CommonModule>CovHandlers</CommonModule><ScheduledJob>CovPredefined_true</ScheduledJob></ChildObjects>");
        let descriptor = "ScheduledJobs/CovPredefined_true.xml";
        let mut xml = fs::read_to_string(public.join(descriptor)).unwrap();
        if !predefined {
            xml = xml.replace(
                "<Predefined>true</Predefined>",
                "<Predefined>false</Predefined>",
            );
        }
        if !enabled {
            xml = xml.replace("<Use>true</Use>", "<Use>false</Use>");
        }
        if edited {
            xml = xml
                .replace("<Description/>", "<Description>New defaults</Description>")
                .replace("<Key/>", "<Key>new-key</Key>");
        }
        let mut target = descriptor.to_owned();
        match variant {
            JobEdit::Absent => configuration = configuration.replace("<ScheduledJob>CovPredefined_true</ScheduledJob>", ""),
            JobEdit::WithSecond => configuration=configuration.replace("</ChildObjects>","<ScheduledJob>CovTemplate</ScheduledJob></ChildObjects>"),
            JobEdit::None|JobEdit::Schedule|JobEdit::ScheduleChanged => {}
            JobEdit::Rename => {
                configuration = configuration.replace("<ScheduledJob>CovPredefined_true</ScheduledJob>", "<ScheduledJob>RenamedJob</ScheduledJob>");
                xml = xml.replace("<Name>CovPredefined_true</Name>", "<Name>RenamedJob</Name>");
                target = "ScheduledJobs/RenamedJob.xml".into();
            }
            JobEdit::Handler => xml = xml.replace("CommonModule.CovHandlers.CovJob", "CommonModule.CovHandlers.ChangedHandler"),
            JobEdit::Synonym => xml = xml.replace("<Synonym/>", "<Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>New synonym</v8:content></v8:item></Synonym>"),
        }
        let mut files = vec![
            (
                anchor.join("Configuration.xml"),
                Arc::new(configuration.as_bytes().to_vec()),
            ),
            (
                anchor.join("Languages/Русский.xml"),
                Arc::new(fs::read(scaffold.join("Languages/Русский.xml")).unwrap()),
            ),
            (
                anchor.join("CommonModules/CovHandlers.xml"),
                Arc::new(fs::read(public.join("CommonModules/CovHandlers.xml")).unwrap()),
            ),
        ];
        if !matches!(variant, JobEdit::Absent) {
            files.push((anchor.join(target), Arc::new(xml.into_bytes())));
        }
        if matches!(variant, JobEdit::WithSecond) {
            let second = "ScheduledJobs/CovTemplate.xml";
            files.push((
                anchor.join(second),
                Arc::new(fs::read(public.join(second)).unwrap()),
            ));
        }
        let context = DescriptorContext::with_files(&anchor, dialect, &files).unwrap();
        let facts = root::configuration_facts(configuration.as_bytes()).unwrap();
        let mut packed = BTreeMap::from([
            ("root".into(), deflate(&root::root_row(&facts)).unwrap()),
            (
                "version".into(),
                deflate(&root::version_row(&facts).unwrap()).unwrap(),
            ),
        ]);
        for entry in context.index.objects.values() {
            let xml = &files
                .iter()
                .find(|(path, _)| path == &entry.path)
                .unwrap()
                .1;
            packed.insert(
                entry.uuid.clone(),
                deflate(&compile_descriptor(&entry.kind, &entry.path, xml, &context).unwrap())
                    .unwrap(),
            );
            if entry.kind == "ScheduledJob"
                && matches!(variant, JobEdit::Schedule | JobEdit::ScheduleChanged)
            {
                packed.insert(
                    format!("{}.0", entry.uuid),
                    deflate(
                        job_schedule_plain(matches!(variant, JobEdit::ScheduleChanged)).as_bytes(),
                    )
                    .unwrap(),
                );
            }
        }
        let names = packed.keys().cloned().collect::<Vec<_>>();
        packed.insert(
            "versions".into(),
            deflate(&root::versions_row(&names, || {
                uuid::Uuid::new_v4().to_string()
            }))
            .unwrap(),
        );
        packed
    }

    fn job_schedule_plain(changed: bool) -> String {
        let full = "\u{feff}{00010101000000,00010101000000,00010101080000,00010101170000,00010101000000,0,60,0,2,6,7,0,-1,2,1,12,1,0,0}";
        if changed {
            full.replace(",60,0,", ",90,0,")
        } else {
            full.into()
        }
    }

    #[test]
    fn scheduled_jobs_schedule_body_preserves_typed_runtime_and_seeds_effective_schedule() {
        use crate::portable::{
            ChangeContext, StructuralFacts, plan_change, scheduled_jobs as jobs,
        };
        use crate::restructure::extensions::ExtensionInputs;
        use ibcmd_module_blob::v8_container::parse_v8_container;
        use ibcmd_restructure::{
            brace::parse_row_strict, initial::InitialValue as V, scheduled_jobs::JobLayout,
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            for (before, after, predefined_before) in [
                (JobEdit::None, JobEdit::Schedule, true),
                (JobEdit::Schedule, JobEdit::ScheduleChanged, true),
                (JobEdit::ScheduleChanged, JobEdit::None, true),
                (JobEdit::Schedule, JobEdit::ScheduleChanged, false),
            ] {
                let (source, added, removed) = transition_packed(
                    profile,
                    scheduled_job_stage_variant(profile, predefined_before, false, true, before),
                    scheduled_job_stage_variant(profile, true, false, true, after),
                );
                let verdict = check_change(&source, profile).unwrap();
                let proof = jobs::prove(&source, profile, &verdict)
                    .unwrap()
                    .unwrap_or_else(|| panic!("body proof absent {verdict:#?}"));
                assert_eq!(proof.added_rows, added);
                assert_eq!(proof.removed_rows, removed);
                assert!(proof.registry.modified[0].body_changed);
                let tables = jobs::tables(&source, &proof).unwrap();
                let [table] = tables.as_slice() else {
                    panic!("one job table")
                };
                // Read a separately generated, nondefault activation record
                // to ensure a runtime override is not normalized/reseeded.
                let (custom_source, _, _) = transition_packed(
                    profile,
                    scheduled_job_stage_variant(
                        profile,
                        true,
                        false,
                        true,
                        JobEdit::ScheduleChanged,
                    ),
                    scheduled_job_stage_variant(
                        profile,
                        true,
                        true,
                        true,
                        JobEdit::ScheduleChanged,
                    ),
                );
                let custom_proof = jobs::prove(
                    &custom_source,
                    profile,
                    &check_change(&custom_source, profile).unwrap(),
                )
                .unwrap()
                .unwrap();
                let mut custom = custom_proof.registry.scheduled_jobs[0]
                    .records(&table.definition, uuid::Uuid::new_v4())
                    .unwrap()
                    .unwrap()
                    .rows()[0]
                    .clone();
                for value in &mut custom {
                    match value {
                        V::GeneratedBinary16(bytes) => *value = V::Binary16(*bytes),
                        V::EmptyString => *value = V::Text(String::new()),
                        _ => {}
                    }
                }
                custom[table.column(JobLayout::PREDEFINED).unwrap()] =
                    V::Boolean(predefined_before);
                custom[table.column("Description").unwrap()] =
                    V::Text("independent runtime schedule".into());
                let inventory = BTreeMap::from([(
                    table.definition.name.to_ascii_lowercase(),
                    table.definition.name.clone(),
                )]);
                let census = jobs::Census::read(
                    &source,
                    tables.clone(),
                    inventory.values().map(String::as_str),
                    |_| Ok(vec![custom.clone()]),
                )
                .unwrap();
                let generation = source.validate().unwrap().staged.unwrap().generation;
                let transitions = census.plan(&source, &proof, generation).unwrap();
                assert!(transitions[0].after.contains(&custom));
                assert_eq!(transitions[0].changed(), !predefined_before);
                if !predefined_before {
                    let V::Blob(bytes) = &transitions[0].seed.as_ref().unwrap().rows()[0]
                        [table.column(JobLayout::ACTIVATION_CONDITION).unwrap()]
                    else {
                        panic!("schedule seed")
                    };
                    let elements = parse_v8_container(bytes).unwrap();
                    let activation = parse_row_strict(&elements[0].data).unwrap();
                    assert_eq!(
                        activation.as_list().unwrap().last().unwrap(),
                        &parse_row_strict(job_schedule_plain(true).as_bytes()).unwrap()
                    );
                }
                crate::postgres_apply::prove_recovery_roundtrip(&source, profile, &transitions)
                    .unwrap();
                let scope = super::super::scheduled_jobs::bind(
                    &source,
                    proof.source_fingerprint(),
                    transitions,
                    &inventory,
                    Some(2000),
                    verdict.reasons.clone(),
                )
                .unwrap();
                assert_eq!(
                    scope.publish.contains("INSERT INTO dbo."),
                    !predefined_before
                );
                let nodes = NodeRelationCensus::from_fixture_schema(&source).unwrap();
                let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
                let active = source
                    .active
                    .iter()
                    .filter(|row| staged.iter().any(|other| other.name == row.name))
                    .map(|row| {
                        let metadata = meta(row);
                        (metadata.key(), metadata)
                    })
                    .collect();
                assert!(
                    candidate(&SelectedSnapshot(&source), "synthetic", &staged, &active).unwrap(),
                    "retained Schedule body must select complete MSSQL runtime proof: {before:?} -> {after:?}"
                );
                assert!(
                    candidate_scope(
                        &SelectedSnapshot(&source),
                        "synthetic",
                        &staged,
                        &active,
                        false
                    )
                    .unwrap()
                    .requires_scheduled_job(),
                    "nonordinary dispatch must still recognize and refuse required Schedule body scope"
                );
                assert!(
                    bind_with_node_relations(&source, profile, &staged, &active, Some(&nodes))
                        .is_err()
                );
                let bound = bind_with_runtime(
                    &source,
                    profile,
                    &staged,
                    &active,
                    Some(&nodes),
                    Some(scope),
                )
                .unwrap()
                .unwrap();
                assert_eq!(
                    bound.removed_rows.iter().cloned().collect::<BTreeSet<_>>(),
                    removed
                );
                assert_eq!(
                    bound.optional_leaf_bodies.len(),
                    usize::from(!matches!(after, JobEdit::None))
                );
                assert_job_render_removal_scope(&bound);
                let facts = StructuralFacts::verified(
                    &source,
                    "job-body".into(),
                    BTreeSet::new(),
                    ExtensionInputs {
                        adoptions_read: true,
                        ..Default::default()
                    },
                )
                .unwrap();
                let context = ChangeContext::verified(&source, "job-body".into(), profile, false)
                    .unwrap()
                    .with_configuration_registration_absent(true)
                    .with_node_relations(nodes)
                    .with_structural_facts(&source, facts)
                    .unwrap();
                let clock = source.active[0].modified.clone();
                assert!(plan_change(&source, &context, &clock).is_err());
                let plan = plan_change(&source, &context.with_scheduled_jobs(Some(census)), &clock)
                    .unwrap();
                assert!(plan.output().staged.is_empty());
                assert_eq!(plan.output().published_schema, source.published_schema);
            }
        }
    }

    fn assert_job_render_removal_scope(bound: &super::BoundRegistryEdit) {
        use super::super::sqlgen::{ScriptInputs, render_apply_script};
        let mut input = ScriptInputs {
            database: "lab".into(),
            help_services_guard_sql: bound.guard.clone(),
            scheduled_jobs: bound.scheduled_jobs.clone(),
            removed_rows: bound.removed_rows.clone(),
            ..Default::default()
        };
        let script = render_apply_script(&input).unwrap();
        assert!(script.contains("ScheduledJob table census drifted"));
        input
            .removed_rows
            .push("aa000000-0000-4000-8000-000000000817".into());
        assert!(render_apply_script(&input).is_err());
        input.removed_rows.pop();
        if let Some(row) = input.removed_rows.pop() {
            assert!(render_apply_script(&input).is_err());
            input.removed_rows.push(row.clone());
            input.removed_rows.push(row);
            assert!(render_apply_script(&input).is_err());
        }
    }

    #[test]
    fn scheduled_jobs_membership_binds_named_configuration_reason() {
        use crate::{apply_check::RuleId, portable::scheduled_jobs as jobs};
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            for (before, after) in [
                (JobEdit::None, JobEdit::WithSecond),
                (JobEdit::WithSecond, JobEdit::None),
            ] {
                let (source, _, _) = transition_packed(
                    profile,
                    scheduled_job_stage_variant(profile, true, false, true, before),
                    scheduled_job_stage_variant(profile, true, false, true, after),
                );
                let verdict = check_change(&source, profile).unwrap();
                assert!(jobs::candidate(&verdict), "{verdict:#?}");
                let proof = jobs::prove(&source, profile, &verdict).unwrap().unwrap();
                assert_eq!(jobs::tables(&source, &proof).unwrap().len(), 2);
                let reason = verdict
                    .reasons
                    .iter()
                    .find(|reason| {
                        reason.kind == "Configuration"
                            && reason.rule == RuleId::ObjectWithStorageAddedOrDropped
                    })
                    .unwrap();
                assert_eq!(
                    reason.path.last().unwrap().label.as_deref(),
                    Some("CovTemplate")
                );
                let mut wrong = verdict.clone();
                wrong
                    .reasons
                    .iter_mut()
                    .find(|reason| {
                        reason.kind == "Configuration"
                            && reason.rule == RuleId::ObjectWithStorageAddedOrDropped
                    })
                    .unwrap()
                    .path
                    .last_mut()
                    .unwrap()
                    .label = Some("Unproved".into());
                assert!(jobs::prove(&source, profile, &wrong).is_err());
            }
        }
    }

    #[test]
    fn scheduled_jobs_membership_requires_complete_schema_and_runtime_cohort() {
        use crate::portable::{
            ChangeContext, StructuralFacts, plan_change, scheduled_jobs as jobs,
        };
        use crate::restructure::extensions::ExtensionInputs;
        use ibcmd_restructure::{
            initial::InitialValue as V,
            names::DbNames,
            scheduled_jobs::JobLayout,
            schema::DbSchema,
            service_cache::{DB_NAMES, DB_NAMES_VERSION},
        };
        let ledger = |source: &ConfigurationSnapshot| {
            DbNames::parse_row(
                &logical_stored_row("Params", &source.params, DB_NAMES)
                    .unwrap()
                    .unwrap(),
            )
            .unwrap()
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let mut retired = None;
            for (before, after, predefined) in [
                (JobEdit::Absent, JobEdit::None, true),
                (JobEdit::None, JobEdit::Absent, true),
                (JobEdit::Absent, JobEdit::None, true),
                (JobEdit::Absent, JobEdit::None, false),
                (JobEdit::None, JobEdit::Absent, false),
                (JobEdit::Absent, JobEdit::None, true),
            ] {
                let (mut source, added, removed) = transition_packed(
                    profile,
                    scheduled_job_stage_variant(profile, predefined, false, true, before),
                    scheduled_job_stage_variant(profile, predefined, false, true, after),
                );
                let creating = matches!(before, JobEdit::Absent);
                // Only one of the additions deliberately reintroduces the
                // exact retired UUID and ledger; fresh additions allocate.
                let mut reuse = false;
                if creating
                    && predefined
                    && let Some((rows, _)) = retired.take()
                {
                    source.params.retain(|r| {
                        !r.name.eq_ignore_ascii_case(DB_NAMES)
                            && !r.name.eq_ignore_ascii_case(DB_NAMES_VERSION)
                    });
                    source.params.extend(rows);
                    reuse = true;
                }
                let verdict = check_change(&source, profile).unwrap();
                assert!(jobs::candidate(&verdict), "membership checker {verdict:#?}");
                let proof = jobs::prove(&source, profile, &verdict).unwrap().unwrap();
                assert_eq!(proof.added_rows, added);
                assert_eq!(proof.removed_rows, removed);
                let original_names = ledger(&source);
                let tables = jobs::tables(&source, &proof).unwrap();
                let [table] = tables.as_slice() else {
                    panic!("one definition transition")
                };
                assert_eq!(table.created(), creating);
                assert_eq!(table.dropped(), !creating);
                let mut physical = BTreeMap::new();
                let mut old_rows = Vec::new();
                if !creating {
                    physical.insert(
                        table.definition.name.to_ascii_lowercase(),
                        table.definition.name.clone(),
                    );
                    let generated;
                    let defaults = if predefined {
                        &proof.registry.scheduled_jobs[0]
                    } else {
                        let (other, _, _) = transition_packed(
                            profile,
                            scheduled_job_stage(profile, true, false, true),
                            scheduled_job_stage(profile, true, true, true),
                        );
                        generated =
                            jobs::prove(&other, profile, &check_change(&other, profile).unwrap())
                                .unwrap()
                                .unwrap();
                        &generated.registry.scheduled_jobs[0]
                    };
                    let mut row = defaults
                        .records(&table.definition, uuid::Uuid::new_v4())
                        .unwrap()
                        .unwrap()
                        .rows()[0]
                        .clone();
                    for value in &mut row {
                        match value {
                            V::GeneratedBinary16(bytes) => *value = V::Binary16(*bytes),
                            V::EmptyString => *value = V::Text(String::new()),
                            _ => {}
                        }
                    }
                    if predefined {
                        old_rows.push(row.clone());
                    }
                    row[table.column(JobLayout::PREDEFINED).unwrap()] = V::Boolean(false);
                    row[table.column(JobLayout::ID).unwrap()] = V::Binary16([0x44; 16]);
                    row[table.column("Description").unwrap()] =
                        V::Text("ordinary owned runtime".into());
                    old_rows.push(row);
                }
                let census = jobs::Census::read(
                    &source,
                    tables.clone(),
                    physical.values().map(String::as_str),
                    |_| {
                        assert!(
                            !creating,
                            "new definition must not read nonexistent relation"
                        );
                        Ok(old_rows.clone())
                    },
                )
                .unwrap();
                assert!(
                    jobs::Census::read(
                        &source,
                        tables.clone(),
                        physical
                            .values()
                            .map(String::as_str)
                            .chain(std::iter::once("_ScheduledJobs9999")),
                        |_| Ok(old_rows.clone())
                    )
                    .is_err()
                );
                if creating {
                    assert!(
                        jobs::Census::read(
                            &source,
                            tables.clone(),
                            std::iter::once(table.definition.name.as_str()),
                            |_| Ok(Vec::new())
                        )
                        .is_err()
                    );
                }
                if !creating {
                    assert!(
                        jobs::Census::read(&source, tables.clone(), std::iter::empty(), |_| Ok(
                            old_rows.clone()
                        ))
                        .is_err()
                    );
                }
                let generation = source.validate().unwrap().staged.unwrap().generation;
                let transitions = census.plan(&source, &proof, generation).unwrap();
                assert_eq!(
                    transitions[0].after.len(),
                    usize::from(creating && predefined)
                );
                assert_eq!(transitions[0].before.len(), old_rows.len());
                assert!(transitions[0].changed());
                crate::postgres_apply::prove_recovery_roundtrip(&source, profile, &transitions)
                    .unwrap();
                let scope = super::super::scheduled_jobs::bind(
                    &source,
                    proof.source_fingerprint(),
                    transitions,
                    &physical,
                    Some(2000),
                    verdict.reasons.clone(),
                )
                .unwrap();
                assert_eq!(
                    scope
                        .publish
                        .to_ascii_lowercase()
                        .contains("create table dbo."),
                    creating
                );
                assert_eq!(scope.publish.contains("DROP TABLE dbo."), !creating);
                assert!(scope.publish.contains("UPDATE dbo.DBSchema"));
                assert!(scope.gate_reasons().is_some());
                let nodes = NodeRelationCensus::from_fixture_schema(&source).unwrap();
                let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
                let active = source
                    .active
                    .iter()
                    .filter(|row| staged.iter().any(|other| other.name == row.name))
                    .map(|row| {
                        let metadata = meta(row);
                        (metadata.key(), metadata)
                    })
                    .collect();
                let bound = bind_with_runtime(
                    &source,
                    profile,
                    &staged,
                    &active,
                    Some(&nodes),
                    Some(scope),
                )
                .unwrap()
                .unwrap();
                assert_eq!(bound.added_rows, added);
                assert_eq!(
                    bound.removed_rows.iter().cloned().collect::<BTreeSet<_>>(),
                    removed
                );
                assert_job_render_removal_scope(&bound);
                let facts = StructuralFacts::verified(
                    &source,
                    "job-membership".into(),
                    BTreeSet::new(),
                    ExtensionInputs {
                        adoptions_read: true,
                        ..Default::default()
                    },
                )
                .unwrap();
                let context =
                    ChangeContext::verified(&source, "job-membership".into(), profile, false)
                        .unwrap()
                        .with_configuration_registration_absent(true)
                        .with_node_relations(nodes)
                        .with_structural_facts(&source, facts)
                        .unwrap();
                let clock = source.active[0].modified.clone();
                assert!(plan_change(&source, &context, &clock).is_err());
                let plan = plan_change(&source, &context.with_scheduled_jobs(Some(census)), &clock)
                    .unwrap();
                assert!(plan.output().staged.is_empty());
                let next_names = ledger(plan.output());
                let uuid = added.iter().chain(&removed).next().unwrap();
                let number = next_names.number_of(uuid, JobLayout::TABLE_KIND).unwrap();
                let logical = format!("{}{number}", JobLayout::TABLE_KIND);
                assert_eq!(
                    DbSchema::parse(&plan.output().published_schema)
                        .unwrap()
                        .position(&logical)
                        .is_some(),
                    creating
                );
                if creating && !reuse {
                    assert_eq!(number, original_names.max + 1);
                } else {
                    assert_eq!(next_names, original_names);
                }
                if !creating {
                    retired = Some((
                        plan.output()
                            .params
                            .iter()
                            .filter(|row| {
                                row.name.eq_ignore_ascii_case(DB_NAMES)
                                    || row.name.eq_ignore_ascii_case(DB_NAMES_VERSION)
                            })
                            .cloned()
                            .collect::<Vec<_>>(),
                        number,
                    ));
                }
            }
        }
    }

    #[test]
    fn scheduled_jobs_bind_runtime_census_and_atomic_sql_on_both_profiles() {
        use crate::portable::{
            ChangeContext, StructuralFacts, plan_change, scheduled_jobs as jobs,
        };
        use crate::restructure::extensions::ExtensionInputs;
        use ibcmd_restructure::{initial::InitialValue as V, scheduled_jobs::JobLayout};
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            for (before, after, before_enabled, after_enabled, edited, variant) in [
                (true, true, true, true, true, JobEdit::None),
                (true, false, true, true, true, JobEdit::None),
                (false, true, true, true, true, JobEdit::None),
                (false, false, true, true, true, JobEdit::None),
                (false, true, true, false, true, JobEdit::None),
                (true, true, true, false, false, JobEdit::None),
                (true, true, false, true, false, JobEdit::None),
                (false, false, true, false, false, JobEdit::None),
                (true, true, true, true, false, JobEdit::Handler),
                (true, true, true, true, false, JobEdit::Rename),
                (true, true, true, true, false, JobEdit::Synonym),
            ] {
                let (source, added, removed) = transition_packed(
                    profile,
                    scheduled_job_stage(profile, before, false, before_enabled),
                    scheduled_job_stage_variant(profile, after, edited, after_enabled, variant),
                );
                assert!(added.is_empty() && removed.is_empty());
                let verdict = check_change(&source, profile).unwrap();
                assert!(
                    jobs::candidate(&verdict),
                    "ScheduledJob checker {verdict:?}"
                );
                let proof = jobs::prove(&source, profile, &verdict).unwrap().unwrap();
                assert!(
                    super::super::check_gate::RegistryReasonProof::verified(
                        &source,
                        [0; 32],
                        verdict.reasons.clone(),
                        jobs::runtime_reason
                    )
                    .is_err()
                );
                let tables = jobs::tables(&source, &proof).unwrap();
                let [table] = tables.as_slice() else {
                    panic!("one job table")
                };
                let defaults = if before {
                    &proof.registry.scheduled_jobs[0]
                } else {
                    let before = &proof.registry.modified[0].after.service;
                    let ibcmd_restructure_engine::restructure::bootstrap::RootLeafService::ScheduledJobRuntime{defaults} = before else { panic!("typed job") };
                    defaults.as_ref()
                };
                // For ordinary->ordinary derive a clean-room ordinary row
                // from the exact typed true-predefined writer of the same UUID.
                let generated_defaults;
                let defaults = if defaults.predefined() {
                    defaults
                } else {
                    let (other, _, _) = transition_packed(
                        profile,
                        scheduled_job_stage(profile, true, false, true),
                        scheduled_job_stage(profile, true, true, true),
                    );
                    generated_defaults =
                        jobs::prove(&other, profile, &check_change(&other, profile).unwrap())
                            .unwrap()
                            .unwrap();
                    &generated_defaults.registry.scheduled_jobs[0]
                };
                let seed = defaults
                    .records(&table.definition, uuid::Uuid::new_v4())
                    .unwrap()
                    .unwrap();
                let mut custom = seed.rows()[0].clone();
                for value in &mut custom {
                    match value {
                        V::GeneratedBinary16(bytes) => *value = V::Binary16(*bytes),
                        V::EmptyString => *value = V::Text(String::new()),
                        _ => {}
                    }
                }
                let description = table.column("Description").unwrap();
                custom[description] = V::Text("user override  ".into());
                custom[table.column("Use").unwrap()] = V::Boolean(!before_enabled);
                let mut ordinary = custom.clone();
                ordinary[table.column(JobLayout::PREDEFINED).unwrap()] = V::Boolean(false);
                ordinary[table.column(JobLayout::ID).unwrap()] = V::Binary16([0x55; 16]);
                ordinary[table.column("Use").unwrap()] = V::Boolean(true);
                let mut rows = vec![ordinary.clone()];
                if before {
                    rows.push(custom.clone());
                }
                let physical = BTreeMap::from([(
                    table.definition.name.to_ascii_lowercase(),
                    table.definition.name.clone(),
                )]);
                let populate = |rows: Vec<Vec<V>>| {
                    jobs::Census::read(
                        &source,
                        tables.clone(),
                        physical.values().map(String::as_str),
                        |_| Ok(rows.clone()),
                    )
                };
                let census = populate(rows.clone()).unwrap();
                assert!(
                    jobs::Census::read(&source, tables.clone(), std::iter::empty(), |_| Ok(
                        rows.clone()
                    ))
                    .is_err()
                );
                assert!(
                    jobs::Census::read(
                        &source,
                        tables.clone(),
                        physical
                            .values()
                            .map(String::as_str)
                            .chain(std::iter::once("_ScheduledJobs999")),
                        |_| Ok(rows.clone())
                    )
                    .is_err()
                );
                let mut wrong = rows.clone();
                wrong[0][table.column(JobLayout::METADATA_ID).unwrap()] = V::Binary16([0x66; 16]);
                assert!(populate(wrong).is_err());
                let mut wrong = rows.clone();
                wrong[0][table.column(JobLayout::ACTIVATION_CONDITION).unwrap()] =
                    V::Blob(vec![1, 2, 3]);
                assert!(populate(wrong).is_err());
                let mut wrong = rows.clone();
                wrong[0][table.column(JobLayout::PREDEFINED).unwrap()] = V::Boolean(true);
                assert!(populate(wrong).is_err());
                let generation = source.validate().unwrap().staged.unwrap().generation;
                let transitions = census.plan(&source, &proof, generation).unwrap();
                let [transition] = transitions.as_slice() else {
                    panic!("one runtime transition")
                };
                assert_eq!(transition.changed(), before != after);
                assert!(transition.after.contains(&ordinary));
                assert_eq!(transition.after.len(), 1 + usize::from(after));
                if !before && after {
                    let use_column = table.column("Use").unwrap();
                    let seed = transition.seed.as_ref().unwrap();
                    assert_eq!(seed.rows()[0][use_column], V::Boolean(after_enabled));
                    assert_eq!(ordinary[use_column], V::Boolean(true));
                }
                if !before && !after && before_enabled != after_enabled {
                    let empty = populate(Vec::new())
                        .unwrap()
                        .plan(&source, &proof, generation)
                        .unwrap();
                    assert!(
                        empty[0].before.is_empty()
                            && empty[0].after.is_empty()
                            && !empty[0].changed()
                    );
                }
                if before && after {
                    assert!(transition.after.contains(&custom));
                }
                let mut drift = rows.clone();
                drift[0][description] = V::Text("stale".into());
                assert!(transition.require_preimage(drift).is_err());
                crate::postgres_apply::prove_recovery_roundtrip(&source, profile, &transitions)
                    .unwrap();
                let scope = super::super::scheduled_jobs::bind(
                    &source,
                    proof.source_fingerprint(),
                    transitions,
                    &physical,
                    Some(2000),
                    verdict.reasons.clone(),
                )
                .unwrap();
                assert!(
                    scope.guard.contains("TABLOCKX,HOLDLOCK")
                        && scope.guard.contains("ScheduledJob table census drifted")
                        && scope.guard.contains("DATALENGTH(_Description)")
                );
                assert_eq!(scope.publish.contains("DELETE FROM dbo."), before && !after);
                assert_eq!(scope.publish.contains("INSERT INTO dbo."), !before && after);
                let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
                let active = source
                    .active
                    .iter()
                    .filter(|row| staged.iter().any(|other| other.name == row.name))
                    .map(|row| {
                        let metadata = meta(row);
                        (metadata.key(), metadata)
                    })
                    .collect();
                assert!(
                    bind_with_node_relations(&source, profile, &staged, &active, None).is_err()
                );
                let node_relations = NodeRelationCensus::from_fixture_schema(&source).unwrap();
                let bound = bind_with_runtime(
                    &source,
                    profile,
                    &staged,
                    &active,
                    Some(&node_relations),
                    Some(scope),
                )
                .unwrap()
                .unwrap();
                let script = super::super::sqlgen::render_apply_script(
                    &super::super::sqlgen::ScriptInputs {
                        database: "lab".into(),
                        help_services_guard_sql: bound.guard.clone(),
                        scheduled_jobs: bound.scheduled_jobs.clone(),
                        ..Default::default()
                    },
                )
                .unwrap();
                assert!(
                    script.find("ScheduledJob table census drifted").unwrap()
                        < script.find("DELETE FROM dbo.Config WHERE").unwrap()
                );
                assert!(
                    script.rfind("ScheduledJob table census drifted").unwrap()
                        < script.find("COMMIT TRANSACTION;").unwrap()
                );
                let facts = StructuralFacts::verified(
                    &source,
                    "job-test".into(),
                    BTreeSet::new(),
                    ExtensionInputs {
                        adoptions_read: true,
                        ..Default::default()
                    },
                )
                .unwrap();
                let context = ChangeContext::verified(&source, "job-test".into(), profile, false)
                    .unwrap()
                    .with_configuration_registration_absent(true)
                    .with_node_relations(node_relations)
                    .with_structural_facts(&source, facts)
                    .unwrap();
                let clock = source.active[0].modified.clone();
                assert!(plan_change(&source, &context, &clock).is_err());
                let portable =
                    plan_change(&source, &context.with_scheduled_jobs(Some(census)), &clock)
                        .unwrap();
                assert_eq!(
                    portable.scheduled_job_transitions()[0].changed(),
                    before != after
                );
                assert!(
                    portable.output().staged.is_empty() && portable.created_tables().is_empty()
                );
            }
        }
    }

    #[test]
    fn role_lifecycle_binds_sql_and_shared_plan_without_security_data_writes() {
        use crate::{
            portable::{ChangeContext, StructuralFacts, plan_change},
            restructure::extensions::ExtensionInputs,
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let stage = |i: usize| match i {
                0 => role_fixture::role_free_stage(profile),
                1 => role_fixture::role_without_body_stage(profile),
                2 => role_fixture::role_stage(profile),
                3 => role_fixture::role_stage_for_membership(profile, true, true, true),
                4 => role_fixture::role_stage_for_membership(profile, true, false, true),
                _ => unreachable!(),
            };
            for (from, to) in [
                (0, 2),
                (2, 0),
                (1, 2),
                (2, 1),
                (2, 3),
                (3, 2),
                (3, 0),
                (0, 3),
                (3, 4),
                (4, 3),
                (1, 3),
                (3, 1),
                (2, 4),
                (4, 2),
            ] {
                let body = stage(to).row;
                let (mut source, added, removed) = role_transition(profile, stage(from), stage(to));
                let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
                let names = staged
                    .iter()
                    .map(|row| row.name.as_str())
                    .collect::<BTreeSet<_>>();
                let active = source
                    .active
                    .iter()
                    .filter(|row| names.contains(row.name.as_str()))
                    .map(|row| {
                        let meta = meta(row);
                        (meta.key(), meta)
                    })
                    .collect();
                let proof = bind(&source, profile, &staged, &active)
                    .unwrap_or_else(|err| panic!("{profile:?} {from}->{to}: {err:#}"))
                    .expect("role projection");
                assert!(proof.role_lifecycle);
                let preserves_assignments = matches!((from, to), (1, 2) | (2, 1) | (3, 4) | (4, 3));
                assert_eq!(proof.preserves_role_assignments, preserves_assignments);
                if preserves_assignments {
                    let mut projection =
                        crate::portable::project_root_registry_stage(&source, profile).unwrap();
                    assert!(projection.preserves_role_assignments());
                    let expected_added = std::mem::take(&mut projection.added_rows);
                    let expected_removed = std::mem::take(&mut projection.removed_rows);
                    assert!(!projection.preserves_role_assignments());
                    projection.added_rows = expected_added;
                    projection.removed_rows = expected_removed;
                    projection.added_rows.insert("unbound-row".into());
                    assert!(!projection.preserves_role_assignments());
                }
                assert_eq!(proof.added_rows, added);
                assert_eq!(
                    proof.removed_rows.iter().cloned().collect::<BTreeSet<_>>(),
                    removed
                );
                assert_eq!(proof.removed_parts, removed.len());
                assert_eq!(proof.role_default_root.is_some(), (from >= 3) != (to >= 3));
                assert_eq!(
                    proof.optional_leaf_bodies.contains(&body),
                    added.contains(&body)
                );
                let mut drifted = staged.clone();
                drifted[0].sha256.clear();
                assert!(bind(&source, profile, &drifted, &active).is_err());
                let mut guard = proof.guard.clone();
                append_role_security_guard(&mut guard);
                for (relation, columns) in ROLE_SECURITY_RELATIONS {
                    assert!(
                        guard.contains(&format!("FROM dbo.{relation} WITH(TABLOCKX,HOLDLOCK)"))
                    );
                    assert!(guard.contains(&format!("OR EXISTS(SELECT 1 FROM dbo.{relation})")));
                    for column in columns {
                        assert!(guard.contains(&format!("LOWER(name)=N'{column}'")));
                    }
                }
                let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
                for row in source
                    .active
                    .iter_mut()
                    .chain(&mut source.staged)
                    .chain(&mut source.params)
                    .chain(&mut source.files)
                {
                    row.creation = stamp.clone();
                    row.modified = stamp.clone();
                }
                let binding = "synthetic locked Role security facts".to_owned();
                let context =
                    ChangeContext::verified(&source, binding.clone(), profile, false).unwrap();
                let facts = StructuralFacts::verified(
                    &source,
                    binding,
                    BTreeSet::new(),
                    ExtensionInputs {
                        adoptions_read: true,
                        ..Default::default()
                    },
                )
                .unwrap();
                let missing = context
                    .clone()
                    .with_structural_facts(&source, facts.clone())
                    .unwrap();
                assert!(plan_change(&source, &missing, &stamp).is_err());
                let occupied = RoleSecurityCensus::read(|_, _| Ok(1)).unwrap();
                let occupied = context
                    .clone()
                    .with_structural_facts(&source, facts.clone().with_role_security(occupied))
                    .unwrap();
                let assigned = plan_change(&source, &occupied, &stamp);
                let empty = RoleSecurityCensus::read(|_, _| Ok(0)).unwrap();
                let context = context
                    .with_structural_facts(&source, facts.with_role_security(empty))
                    .unwrap();
                let plan = plan_change(&source, &context, &stamp).unwrap();
                if preserves_assignments {
                    let assigned = assigned.expect("identity-stable optional Rights lifecycle");
                    assert!(assigned.created_tables().is_empty());
                    // Each independently planned publication generates a
                    // fresh native service epoch. Prove all versions are
                    // fresh, then canonicalize only these GUID tokens; every
                    // other stored row, metadata field and schema stays exact.
                    use ibcmd_restructure::{
                        brace::parse_row_strict,
                        service_cache::{CACHE_ORDER, SI_VERSIONS},
                    };
                    let epoch_ids = |snapshot: &ConfigurationSnapshot| {
                        let bytes = logical_stored_row("Params", &snapshot.params, SI_VERSIONS)
                            .unwrap()
                            .unwrap();
                        crate::mssql_config_apply::si::validate_cache_versions(&bytes).unwrap();
                        let root = parse_row_strict(&bytes).unwrap();
                        root.as_list().unwrap()[2..]
                            .chunks_exact(2)
                            .map(|pair| uuid::Uuid::parse_str(pair[1].as_atom().unwrap()).unwrap())
                            .collect::<BTreeSet<_>>()
                    };
                    let old = epoch_ids(&source);
                    let canonical = |snapshot: &ConfigurationSnapshot| {
                        let fresh = epoch_ids(snapshot);
                        assert_eq!(fresh.len(), CACHE_ORDER.len());
                        assert!(
                            fresh.is_disjoint(&old),
                            "publication reused an old cache version"
                        );
                        let mut output = snapshot.clone();
                        let mut parts = output
                            .params
                            .iter_mut()
                            .filter(|row| row.name.eq_ignore_ascii_case(SI_VERSIONS));
                        let row = parts.next().unwrap();
                        assert!(parts.next().is_none() && row.part == 0);
                        for (index, name) in CACHE_ORDER.iter().enumerate() {
                            row.bytes = crate::mssql_config_apply::si::set_si_version(
                                &row.bytes,
                                name,
                                uuid::Uuid::from_u128(index as u128 + 1),
                            )
                            .unwrap();
                        }
                        assert_eq!(row.data_size, row.bytes.len() as u64);
                        output
                    };
                    assert!(
                        canonical(assigned.output()) == canonical(plan.output()),
                        "occupied and empty security census differ outside the fresh epoch GUIDs"
                    );
                } else {
                    let error = match assigned {
                        Ok(_) => panic!("unclassified occupied Role lifecycle admitted"),
                        Err(error) => error,
                    };
                    assert!(
                        format!("{error:#}")
                            .contains("requires the separate assigned-user security transition")
                    );
                }
                assert!(plan.output().staged.is_empty() && plan.created_tables().is_empty());
                assert_eq!(plan.output().published_schema, source.published_schema);
                assert_eq!(plan.output().schema_storage, source.schema_storage);
                assert_eq!(
                    logical_stored_row("Params", &plan.output().params, REGISTRY)
                        .unwrap()
                        .unwrap(),
                    proof.registry.bytes
                );
                for name in &added {
                    assert!(plan.output().active.iter().any(|row| &row.name == name));
                }
                for name in &removed {
                    assert!(!plan.output().active.iter().any(|row| &row.name == name));
                }
            }
        }
    }

    #[test]
    fn style_lifecycle_binds_sql_and_shared_postgres_publication() {
        use crate::{
            portable::{ChangeContext, StructuralFacts, plan_change},
            restructure::extensions::ExtensionInputs,
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let stage = |state| {
                let (empty_style, populated_style, body) = match state {
                    0 => (false, false, false),
                    1 => (true, false, false),
                    2 => (true, true, false),
                    3 => (true, true, true),
                    _ => unreachable!(),
                };
                style_fixture::style_stage_for_membership(
                    profile,
                    empty_style,
                    populated_style,
                    body,
                )
            };
            for (from, to) in [
                (0, 1),
                (1, 0),
                (1, 3),
                (3, 1),
                (2, 3),
                (3, 2),
                (1, 2),
                (2, 1),
            ] {
                let before = stage(from);
                let after = stage(to);
                let body = after.body.clone();
                let (mut source, added, removed) =
                    transition_packed(profile, before.packed, after.packed);
                let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
                let names = staged
                    .iter()
                    .map(|row| row.name.as_str())
                    .collect::<BTreeSet<_>>();
                let active = source
                    .active
                    .iter()
                    .filter(|row| names.contains(row.name.as_str()))
                    .map(|row| {
                        let meta = meta(row);
                        (meta.key(), meta)
                    })
                    .collect();
                let proof = bind(&source, profile, &staged, &active)
                    .unwrap_or_else(|err| panic!("{profile:?} Style {from}->{to}: {err:#}"))
                    .expect("Style projection");
                assert!(proof.resource_lifecycle && !proof.role_lifecycle);
                assert_eq!(proof.added_rows, added);
                assert_eq!(
                    proof.removed_rows.iter().cloned().collect::<BTreeSet<_>>(),
                    removed
                );
                assert_eq!(proof.removed_parts, removed.len());
                assert_eq!(
                    proof.optional_leaf_bodies.contains(&body),
                    added.contains(&body)
                );
                assert!(proof.role_default_root.is_none());
                let mut drifted = staged.clone();
                drifted[0].sha256.clear();
                assert!(bind(&source, profile, &drifted, &active).is_err());
                let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
                for row in source
                    .active
                    .iter_mut()
                    .chain(&mut source.staged)
                    .chain(&mut source.params)
                    .chain(&mut source.files)
                {
                    row.creation = stamp.clone();
                    row.modified = stamp.clone();
                }
                let binding = "synthetic locked Style registry facts".to_owned();
                let context =
                    ChangeContext::verified(&source, binding.clone(), profile, false).unwrap();
                assert!(plan_change(&source, &context, &stamp).is_err());
                let facts = StructuralFacts::verified(
                    &source,
                    binding,
                    BTreeSet::new(),
                    ExtensionInputs {
                        adoptions_read: true,
                        ..Default::default()
                    },
                )
                .unwrap();
                let context = context.with_structural_facts(&source, facts).unwrap();
                let plan = plan_change(&source, &context, &stamp).unwrap();
                assert!(plan.output().staged.is_empty() && plan.created_tables().is_empty());
                assert_eq!(plan.output().published_schema, source.published_schema);
                assert_eq!(plan.output().schema_storage, source.schema_storage);
                assert_eq!(
                    logical_stored_row("Params", &plan.output().params, REGISTRY)
                        .unwrap()
                        .unwrap(),
                    proof.registry.bytes
                );
                for name in &added {
                    assert!(plan.output().active.iter().any(|row| &row.name == name));
                }
                for name in &removed {
                    assert!(!plan.output().active.iter().any(|row| &row.name == name));
                }
            }
        }
    }

    #[test]
    fn a_new_style_body_needs_a_closed_typed_item_graph() {
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let before = style_fixture::style_stage_for_membership(profile, true, true, false);
            let mut after = style_fixture::style_stage(profile);
            let body = &after.body;
            let plain =
                String::from_utf8(inflate_complete_row(&after.packed[body]).unwrap()).unwrap();
            assert_eq!(plain.matches(&after.item).count(), 1);
            let missing = uuid::Uuid::new_v4().to_string();
            after.packed.insert(
                body.clone(),
                deflate(plain.replace(&after.item, &missing).as_bytes()).unwrap(),
            );
            let (source, _, _) = transition_packed(profile, before.packed, after.packed);
            let check = check_change(&source, profile).unwrap();
            assert!(
                check.needs_restructuring
                    && check.stats.unreadable == 1
                    && check.reasons.iter().any(|reason| {
                        reason.rule == ibcmd_apply_check::apply_check::RuleId::BodyRowUnreadable
                            && reason
                                .change
                                .contains("style reference lacks a matching declared StyleItem")
                    }),
                "unknown StyleItem must fail the complete body check: {check:?}"
            );
            let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
            let names = staged
                .iter()
                .map(|row| row.name.as_str())
                .collect::<BTreeSet<_>>();
            let active = source
                .active
                .iter()
                .filter(|row| names.contains(row.name.as_str()))
                .map(|row| {
                    let meta = meta(row);
                    (meta.key(), meta)
                })
                .collect();
            assert!(matches!(
                bind(&source, profile, &staged, &active),
                Ok(None) | Err(_)
            ));
        }
    }

    #[test]
    fn common_template_lifecycle_binds_sql_and_shared_postgres_publication() {
        use crate::{
            portable::{ChangeContext, StructuralFacts, plan_change},
            restructure::extensions::ExtensionInputs,
            template_fixture,
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let stage = |state| {
                let (member, body) = match state {
                    0 => (false, false),
                    1 => (true, false),
                    2 => (true, true),
                    _ => unreachable!(),
                };
                template_fixture::template_stage_membership(
                    profile,
                    "TextDocument",
                    None,
                    member,
                    body,
                    false,
                )
            };
            for (from, to) in [(0, 1), (1, 0), (0, 2), (2, 0), (1, 2), (2, 1)] {
                let before = stage(from);
                let after = stage(to);
                let body = after.common.clone();
                let catalog = after.catalog.clone();
                let (mut source, added, removed) =
                    transition_packed(profile, before.packed, after.packed);
                let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
                let names = staged
                    .iter()
                    .map(|r| r.name.as_str())
                    .collect::<BTreeSet<_>>();
                let active = source
                    .active
                    .iter()
                    .filter(|r| names.contains(r.name.as_str()))
                    .map(|r| {
                        let m = meta(r);
                        (m.key(), m)
                    })
                    .collect();
                let proof = bind(&source, profile, &staged, &active)
                    .unwrap_or_else(|err| {
                        panic!("{profile:?} CommonTemplate {from}->{to}: {err:#}")
                    })
                    .expect("CommonTemplate projection");
                assert!(proof.resource_lifecycle && !proof.role_lifecycle);
                assert_eq!(proof.added_rows, added);
                assert_eq!(
                    proof.removed_rows.iter().cloned().collect::<BTreeSet<_>>(),
                    removed
                );
                assert_eq!(
                    proof.optional_leaf_bodies.contains(&body),
                    added.contains(&body)
                );
                assert!(proof.role_default_root.is_none());
                assert!(
                    !proof.added_rows.contains(&catalog) && !proof.removed_rows.contains(&catalog)
                );
                let old = logical_stored_row("Params", &source.params, REGISTRY)
                    .unwrap()
                    .unwrap();
                assert_eq!(proof.registry.bytes == old, from != 0 && to != 0);
                let mut drifted = staged.clone();
                drifted[0].sha256.clear();
                assert!(bind(&source, profile, &drifted, &active).is_err());
                let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
                for row in source
                    .active
                    .iter_mut()
                    .chain(&mut source.staged)
                    .chain(&mut source.params)
                    .chain(&mut source.files)
                {
                    row.creation = stamp.clone();
                    row.modified = stamp.clone();
                }
                let binding = "synthetic locked Template registry facts".to_owned();
                let context =
                    ChangeContext::verified(&source, binding.clone(), profile, false).unwrap();
                let facts = StructuralFacts::verified(
                    &source,
                    binding,
                    BTreeSet::new(),
                    ExtensionInputs {
                        adoptions_read: true,
                        ..Default::default()
                    },
                )
                .unwrap();
                let context = context.with_structural_facts(&source, facts).unwrap();
                let plan = plan_change(&source, &context, &stamp).unwrap();
                assert!(plan.output().staged.is_empty() && plan.created_tables().is_empty());
                assert_eq!(plan.output().published_schema, source.published_schema);
                assert_eq!(plan.output().schema_storage, source.schema_storage);
                assert_eq!(
                    logical_stored_row("Params", &plan.output().params, REGISTRY)
                        .unwrap()
                        .unwrap(),
                    proof.registry.bytes
                );
                assert_eq!(
                    logical_stored_row("Config", &plan.output().active, &catalog).unwrap(),
                    logical_stored_row("Config", &source.active, &catalog).unwrap()
                );
                for name in &added {
                    assert!(plan.output().active.iter().any(|row| &row.name == name));
                }
                for name in &removed {
                    assert!(!plan.output().active.iter().any(|row| &row.name == name));
                }
            }
        }
    }

    #[test]
    fn a_new_common_template_body_must_have_complete_codec_framing() {
        use crate::template_fixture;
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let before = template_fixture::template_stage_membership(
                profile,
                "TextDocument",
                None,
                true,
                false,
                false,
            );
            let mut after = template_fixture::template_stage_membership(
                profile,
                "TextDocument",
                None,
                true,
                true,
                false,
            );
            after.packed.get_mut(&after.common).unwrap().pop();
            let (source, _, _) = transition_packed(profile, before.packed, after.packed);
            let check = check_change(&source, profile).unwrap();
            assert!(check.needs_restructuring && check.stats.unreadable == 1);
            assert!(
                check.reasons.iter().any(|reason| reason.rule
                    == ibcmd_apply_check::apply_check::RuleId::BodyRowUnreadable)
            );
        }
    }

    #[derive(Clone, Copy, Debug)]
    enum FixtureLeaf {
        Picture,
        Module,
        Form,
    }

    fn resource_stage(
        profile: BootstrapProfile,
        leaf: FixtureLeaf,
        member: bool,
        body: bool,
        changed_property: bool,
    ) -> (BTreeMap<String, Vec<u8>>, String, String) {
        resource_stage_with_exchange(profile, leaf, member, body, changed_property, None)
    }

    fn resource_stage_with_exchange(
        profile: BootstrapProfile,
        leaf: FixtureLeaf,
        member: bool,
        body: bool,
        changed_property: bool,
        exchange: Option<bool>,
    ) -> (BTreeMap<String, Vec<u8>>, String, String) {
        resource_stage_with_option(
            profile,
            leaf,
            member,
            body,
            changed_property,
            exchange,
            None,
        )
    }

    fn resource_stage_with_option(
        profile: BootstrapProfile,
        leaf: FixtureLeaf,
        member: bool,
        body: bool,
        changed_property: bool,
        exchange: Option<bool>,
        option_content: Option<(&str, bool)>,
    ) -> (BTreeMap<String, Vec<u8>>, String, String) {
        resource_stage_with_display(
            profile,
            leaf,
            member,
            body,
            changed_property,
            exchange,
            (option_content, false),
        )
    }

    fn resource_stage_with_display(
        profile: BootstrapProfile,
        leaf: FixtureLeaf,
        member: bool,
        body: bool,
        changed_property: bool,
        exchange: Option<bool>,
        (option_content, changed_display): (Option<(&str, bool)>, bool),
    ) -> (BTreeMap<String, Vec<u8>>, String, String) {
        use ibcmd_metadata_model::metadata_model::root;
        assert!(!body || member);
        let (runtime, dialect, empty) = match profile {
            BootstrapProfile::Platform83 => ("8.3.27.2214", "2.20", "empty-xml-8.3.27"),
            BootstrapProfile::Platform85 => ("8.5.1.1529", "2.21", "empty-xml-8.5.1"),
        };
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        let scaffold = fixtures.join("file-infobase").join(empty);
        let public = fixtures.join(format!("1c-fixtures/coverage/{runtime}/combined/native"));
        let anchor = PathBuf::from("existing-root-resource-activation");
        let (kind, name, descriptor) = match leaf {
            FixtureLeaf::Picture => (
                "CommonPicture",
                "CovTemplate",
                "CommonPictures/CovTemplate.xml",
            ),
            FixtureLeaf::Module => (
                "CommonModule",
                "CovHandlers",
                "CommonModules/CovHandlers.xml",
            ),
            FixtureLeaf::Form => (
                "CommonForm",
                "CovFormType_Managed",
                "CommonForms/CovFormType_Managed.xml",
            ),
        };
        let mut xml = fs::read(public.join(descriptor)).unwrap();
        if matches!(leaf, FixtureLeaf::Form) {
            let value = if changed_property {
                "Edited caption"
            } else {
                "Initial caption"
            };
            let prior = String::from_utf8(xml).unwrap();
            let next = prior.replace("<ExtendedPresentation/>", &format!("<ExtendedPresentation><v8:item><v8:lang>ru</v8:lang><v8:content>{value}</v8:content></v8:item></ExtendedPresentation>"));
            assert_ne!(prior, next);
            xml = next.into_bytes();
        }
        if changed_property {
            let prior = String::from_utf8(xml).unwrap();
            let next = match leaf {
                FixtureLeaf::Module => prior.replace(
                    "<ClientManagedApplication>false</ClientManagedApplication>",
                    "<ClientManagedApplication>true</ClientManagedApplication>",
                ),
                FixtureLeaf::Form => prior
                    .replace(
                        "<UseStandardCommands>true</UseStandardCommands>",
                        "<UseStandardCommands>false</UseStandardCommands>",
                    )
                    .replace(
                        "<IncludeHelpInContents>false</IncludeHelpInContents>",
                        "<IncludeHelpInContents>true</IncludeHelpInContents>",
                    ),
                FixtureLeaf::Picture => panic!("no Picture property edit in this fixture"),
            };
            assert_ne!(prior, next);
            xml = next.into_bytes();
        }
        let owner = ibcmd_metadata_blob::parse_simple_metadata_xml_properties(&xml)
            .unwrap()
            .uuid;
        let suffix = optional_root_leaf_body_suffix(kind).unwrap();
        let body_name = format!("{owner}.{suffix}");
        let membership = if member {
            format!("<{kind}>{name}</{kind}>")
        } else {
            String::new()
        };
        let exchange_member = if exchange.is_some() {
            "<ExchangePlan>CovTemplate</ExchangePlan><ExchangePlan>CovCodeLength_36</ExchangePlan>"
        } else {
            ""
        };
        let option_members = if option_content.is_some() {
            "<Constant>CovFlag</Constant><FunctionalOption>CovTemplate_FO</FunctionalOption><FunctionalOption>CovPrivilegedGetMode_false_FO</FunctionalOption>"
        } else {
            ""
        };
        let root_xml = fs::read_to_string(scaffold.join("Configuration.xml"))
            .unwrap()
            .replace(
                "</ChildObjects>",
                &format!(
                    "<Catalog>CovTemplate</Catalog>{exchange_member}{membership}{option_members}</ChildObjects>"
                ),
            );
        let catalog_xml = fs::read_to_string(public.join("Catalogs/CovTemplate.xml")).unwrap();
        let catalog_xml = if changed_display {
            assert_eq!(catalog_xml.matches("<Comment/>").count(), 1);
            assert_eq!(catalog_xml.matches("<Synonym/>").count(), 1);
            catalog_xml.replace("<Comment/>", "<Comment>Display control</Comment>")
                .replace("<Synonym/>", "<Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>Display control</v8:content></v8:item></Synonym>")
        } else {
            catalog_xml
        };
        let mut files = vec![
            (
                anchor.join("Configuration.xml"),
                Arc::new(root_xml.as_bytes().to_vec()),
            ),
            (
                anchor.join("Languages/Русский.xml"),
                Arc::new(fs::read(scaffold.join("Languages/Русский.xml")).unwrap()),
            ),
            (
                anchor.join("Catalogs/CovTemplate.xml"),
                Arc::new(catalog_xml.into_bytes()),
            ),
        ];
        if member {
            files.push((anchor.join(descriptor), Arc::new(xml)));
        }
        if let Some((content, change_comment)) = option_content {
            assert!(matches!(leaf, FixtureLeaf::Form));
            let constant = "Constants/CovFlag.xml";
            files.push((
                anchor.join(constant),
                Arc::new(fs::read(public.join(constant)).unwrap()),
            ));
            let path = "FunctionalOptions/CovTemplate_FO.xml";
            let xml = fs::read_to_string(public.join(path)).unwrap();
            assert_eq!(xml.matches("<Content/>").count(), 1);
            let mut xml = xml.replace("<Content/>", &format!("<Content>{content}</Content>"));
            if change_comment {
                assert_eq!(xml.matches("<Comment/>").count(), 1);
                xml = xml.replace("<Comment/>", "<Comment>Unproved retained comment</Comment>");
            }
            files.push((anchor.join(path), Arc::new(xml.into_bytes())));
            // A second option owns the same visible targets. Recomputing
            // only the selected option would discard its current entries.
            let path = "FunctionalOptions/CovPrivilegedGetMode_false_FO.xml";
            let xml = fs::read_to_string(public.join(path)).unwrap();
            let content = if member {
                "<xr:Object>Catalog.CovTemplate</xr:Object><xr:Object>CommonForm.CovFormType_Managed</xr:Object>"
            } else {
                "<xr:Object>Catalog.CovTemplate</xr:Object>"
            };
            assert_eq!(xml.matches("<Content/>").count(), 1);
            let xml = xml.replace("<Content/>", &format!("<Content>{content}</Content>"));
            files.push((anchor.join(path), Arc::new(xml.into_bytes())));
        }
        if let Some(distributed) = exchange {
            let path = "ExchangePlans/CovTemplate.xml";
            let mut xml = fs::read_to_string(public.join(path)).unwrap();
            let section = r#"<TabularSection uuid="817b0000-0000-4000-8000-000000000001"><InternalInfo><xr:GeneratedType name="ExchangePlanTabularSection.CovTemplate.Rows" category="TabularSection"><xr:TypeId>817b0000-0000-4000-8000-000000000002</xr:TypeId><xr:ValueId>817b0000-0000-4000-8000-000000000003</xr:ValueId></xr:GeneratedType><xr:GeneratedType name="ExchangePlanTabularSectionRow.CovTemplate.Rows" category="TabularSectionRow"><xr:TypeId>817b0000-0000-4000-8000-000000000004</xr:TypeId><xr:ValueId>817b0000-0000-4000-8000-000000000005</xr:ValueId></xr:GeneratedType></InternalInfo><Properties><Name>Rows</Name><Synonym/><Comment/><ToolTip/><FillChecking>DontCheck</FillChecking><StandardAttributes/><LineNumberLength>5</LineNumberLength></Properties><ChildObjects/></TabularSection>"#;
            let with_section = xml.replace(
                "<ChildObjects/>",
                &format!("<ChildObjects>{section}</ChildObjects>"),
            );
            assert_ne!(xml, with_section);
            xml = with_section;
            if distributed {
                let changed = xml.replace(
                    "<DistributedInfoBase>false</DistributedInfoBase>",
                    "<DistributedInfoBase>true</DistributedInfoBase>",
                );
                assert_ne!(xml, changed);
                xml = changed;
            }
            files.push((anchor.join(path), Arc::new(xml.into_bytes())));
            let second = "ExchangePlans/CovCodeLength_36.xml";
            files.push((
                anchor.join(second),
                Arc::new(fs::read(public.join(second)).unwrap()),
            ));
        }
        let compiler = DescriptorContext::with_files(&anchor, dialect, &files).unwrap();
        let catalog = compiler
            .index
            .uuid_of("Catalog.CovTemplate")
            .unwrap()
            .to_owned();
        let facts = root::configuration_facts(root_xml.as_bytes()).unwrap();
        let mut packed = BTreeMap::from([
            ("root".into(), deflate(&root::root_row(&facts)).unwrap()),
            (
                "version".into(),
                deflate(&root::version_row(&facts).unwrap()).unwrap(),
            ),
        ]);
        for entry in compiler.index.objects.values() {
            let xml = &files
                .iter()
                .find(|(path, _)| path == &entry.path)
                .unwrap()
                .1;
            packed.insert(
                entry.uuid.clone(),
                deflate(&compile_descriptor(&entry.kind, &entry.path, xml, &compiler).unwrap())
                    .unwrap(),
            );
        }
        if body {
            let bytes = match leaf {
                FixtureLeaf::Picture => {
                    let png=fs::read(fixtures.join("1c-fixtures/coverage/8.3.27.2214/corpus-graphical-schema-image/input/bodies/pixel.png")).unwrap();
                    ibcmd_metadata_blob::pack_ext_picture_blob_from_bytes(&png)
                        .unwrap()
                        .blob
                }
                FixtureLeaf::Module => {
                    let bsl =
                        fs::read(public.join("CommonModules/CovHandlers/Ext/Module.bsl")).unwrap();
                    ibcmd_module_blob::pack_module_blob_bytes_base_free(&bsl, None)
                        .unwrap()
                        .blob
                }
                FixtureLeaf::Form => {
                    let xml =
                        fs::read(public.join("CommonForms/CovManagedFormTemplate/Ext/Form.xml"))
                            .unwrap();
                    ibcmd_metadata_blob::pack_form_body_blob_from_form_xml_base_free(
                        &xml, None, None,
                    )
                    .unwrap()
                    .blob
                }
            };
            packed.insert(body_name.clone(), bytes);
        }
        let names = packed.keys().cloned().collect::<Vec<_>>();
        packed.insert(
            "versions".into(),
            deflate(&root::versions_row(&names, || {
                uuid::Uuid::new_v4().to_string()
            }))
            .unwrap(),
        );
        (packed, body_name, catalog)
    }

    #[test]
    fn common_picture_lifecycle_binds_sql_and_shared_postgres_publication() {
        resource_lifecycle_binds_sql_and_shared_postgres_publication(FixtureLeaf::Picture);
    }

    #[test]
    fn common_module_lifecycle_binds_sql_and_shared_postgres_publication() {
        resource_lifecycle_binds_sql_and_shared_postgres_publication(FixtureLeaf::Module);
    }

    #[test]
    fn common_form_lifecycle_binds_sql_and_shared_postgres_publication() {
        resource_lifecycle_binds_sql_and_shared_postgres_publication(FixtureLeaf::Form);
    }

    /// A closed, compact physical-store graph. Its Boolean resource is a
    /// generated public fixture with the unrelated command removed.
    fn functional_option_store_stage(
        profile: BootstrapProfile,
        location: Option<&str>,
    ) -> BTreeMap<String, Vec<u8>> {
        functional_option_store_stage_variant(profile, location, true, false, false)
    }

    fn functional_option_store_stage_variant(
        profile: BootstrapProfile,
        location: Option<&str>,
        resource_boolean: bool,
        reference_option: bool,
        secondary: bool,
    ) -> BTreeMap<String, Vec<u8>> {
        functional_option_store_stage_options(
            profile,
            location,
            resource_boolean,
            reference_option,
            secondary,
            false,
            None,
        )
    }

    fn functional_option_store_stage_options(
        profile: BootstrapProfile,
        location: Option<&str>,
        resource_boolean: bool,
        reference_option: bool,
        secondary: bool,
        reverse: bool,
        privileged: Option<bool>,
    ) -> BTreeMap<String, Vec<u8>> {
        functional_option_store_stage_domain(
            profile,
            location,
            FoStoreOptions {
                resource_boolean,
                reference_option,
                secondary,
                reverse,
                privileged,
                ..FoStoreOptions::default()
            },
        )
    }

    #[derive(Clone, Copy)]
    struct FoStoreOptions {
        resource_boolean: bool,
        reference_option: bool,
        secondary: bool,
        reverse: bool,
        privileged: Option<bool>,
        catalog_boolean: Option<bool>,
        constant_pattern: Option<&'static str>,
        enum_reference: bool,
        visibility: bool,
    }
    impl Default for FoStoreOptions {
        fn default() -> Self {
            Self {
                resource_boolean: true,
                reference_option: false,
                secondary: false,
                reverse: false,
                privileged: None,
                catalog_boolean: None,
                constant_pattern: None,
                enum_reference: false,
                visibility: true,
            }
        }
    }

    fn functional_option_store_stage_domain(
        profile: BootstrapProfile,
        location: Option<&str>,
        options: FoStoreOptions,
    ) -> BTreeMap<String, Vec<u8>> {
        let FoStoreOptions {
            resource_boolean,
            reference_option,
            secondary,
            reverse,
            privileged,
            catalog_boolean,
            constant_pattern,
            enum_reference,
            visibility,
        } = options;
        use ibcmd_metadata_model::metadata_model::root;
        let (runtime, dialect, empty) = match profile {
            BootstrapProfile::Platform83 => ("8.3.27.2214", "2.20", "empty-xml-8.3.27"),
            BootstrapProfile::Platform85 => ("8.5.1.1529", "2.21", "empty-xml-8.5.1"),
        };
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        let scaffold = fixtures.join("file-infobase").join(empty);
        let public = fixtures.join(format!("1c-fixtures/coverage/{runtime}/combined/native"));
        let anchor = PathBuf::from("existing-fo-store");
        let first = if location.is_some() {
            "<FunctionalOption>CovTemplate_FO</FunctionalOption>"
        } else {
            ""
        };
        let second = if secondary {
            "<FunctionalOption>CovPrivilegedGetMode_false_FO</FunctionalOption>"
        } else {
            ""
        };
        let option_members = if reverse {
            format!("{second}{first}")
        } else {
            format!("{first}{second}")
        };
        let root_xml = fs::read_to_string(scaffold.join("Configuration.xml")).unwrap().replace(
            "</ChildObjects>",
            &format!("<Catalog>CovTemplate</Catalog><Constant>CovFlag</Constant><InformationRegister>CovNetworkOptions</InformationRegister>{option_members}{}{}</ChildObjects>", if reference_option { "<FunctionalOptionsParameter>CovTemplate</FunctionalOptionsParameter>" } else { "" },if enum_reference {"<Enum>CovTemplate</Enum>"}else{""}),
        );
        let mut files = vec![(
            anchor.join("Configuration.xml"),
            Arc::new(root_xml.clone().into_bytes()),
        )];
        for (path, source) in [
            ("Languages/Русский.xml", &scaffold),
            ("Catalogs/CovTemplate.xml", &public),
            ("Constants/CovFlag.xml", &public),
        ] {
            let mut xml = fs::read_to_string(source.join(path)).unwrap();
            if path == "Catalogs/CovTemplate.xml"
                && let Some(boolean) = catalog_boolean
            {
                let fragment =
                    fs::read_to_string(public.join("Catalogs/CovOwnedProducts.xml")).unwrap();
                let start = fragment.find("<Attribute uuid=").unwrap();
                let end =
                    start + fragment[start..].find("</Attribute>").unwrap() + "</Attribute>".len();
                let mut attribute = fragment[start..end].replace("UnitOfMeasure", "StoreFlag");
                let pattern = if boolean {
                    "<v8:Type>xs:boolean</v8:Type>"
                } else {
                    "<v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>10</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers>"
                };
                let type_start = attribute.find("<Type>").unwrap();
                let type_end =
                    type_start + attribute[type_start..].find("</Type>").unwrap() + "</Type>".len();
                attribute.replace_range(type_start..type_end, &format!("<Type>{pattern}</Type>"));
                xml = xml.replace(
                    "<ChildObjects/>",
                    &format!("<ChildObjects>{attribute}</ChildObjects>"),
                );
            }
            if path == "Constants/CovFlag.xml"
                && let Some(pattern) = constant_pattern
            {
                let start = xml.find("<Type>").unwrap();
                let end = start + xml[start..].find("</Type>").unwrap() + "</Type>".len();
                xml.replace_range(start..end, &format!("<Type>{pattern}</Type>"));
            }
            files.push((anchor.join(path), Arc::new(xml.into_bytes())));
        }
        if enum_reference {
            let path = "Enums/CovTemplate.xml";
            files.push((
                anchor.join(path),
                Arc::new(fs::read(public.join(path)).unwrap()),
            ));
        }
        let register = "InformationRegisters/CovNetworkOptions.xml";
        let mut xml = fs::read_to_string(public.join(register)).unwrap();
        let command = xml.find("<Command uuid=").unwrap();
        let end = command + xml[command..].find("</Command>").unwrap() + "</Command>".len();
        xml.replace_range(command..end, "");
        if !resource_boolean {
            assert_eq!(xml.matches("<v8:Type>xs:boolean</v8:Type>").count(), 1);
            xml=xml.replace("<v8:Type>xs:boolean</v8:Type>","<v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>10</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers>");
        }
        files.push((anchor.join(register), Arc::new(xml.into_bytes())));
        let option_path = "FunctionalOptions/CovTemplate_FO.xml";
        let option_xml = fs::read_to_string(public.join(option_path)).unwrap();
        if reference_option {
            let option_id =
                ibcmd_metadata_blob::parse_simple_metadata_xml_properties(option_xml.as_bytes())
                    .unwrap()
                    .uuid;
            let path = "FunctionalOptionsParameters/CovTemplate.xml";
            let xml = fs::read_to_string(public.join(path)).unwrap();
            assert_eq!(xml.matches("Document.CovRecorder").count(), 1);
            // Retain the same stored typed reference even after its option
            // is absent from the effective source name index.
            let xml = xml.replace("Document.CovRecorder", &option_id);
            files.push((anchor.join(path), Arc::new(xml.into_bytes())));
        }
        if let Some(location) = location {
            let path = option_path;
            let source = option_xml;
            assert_eq!(
                source
                    .matches("<Location>Constant.CovFlag</Location>")
                    .count(),
                1
            );
            let mut xml = source.replace(
                "<Location>Constant.CovFlag</Location>",
                &format!("<Location>{location}</Location>"),
            );
            if visibility {
                xml = xml.replace(
                    "<Content/>",
                    "<Content><xr:Object>Catalog.CovTemplate</xr:Object></Content>",
                );
            }
            if let Some(privileged) = privileged {
                assert_eq!(
                    xml.matches("<PrivilegedGetMode>true</PrivilegedGetMode>")
                        .count(),
                    1
                );
                xml = xml.replace(
                    "<PrivilegedGetMode>true</PrivilegedGetMode>",
                    &format!("<PrivilegedGetMode>{privileged}</PrivilegedGetMode>"),
                );
            }
            files.push((anchor.join(path), Arc::new(xml.into_bytes())));
        }
        if secondary {
            let path = "FunctionalOptions/CovPrivilegedGetMode_false_FO.xml";
            let xml = fs::read_to_string(public.join(path)).unwrap();
            assert_eq!(xml.matches("<Content/>").count(), 1);
            files.push((
                anchor.join(path),
                Arc::new(
                    xml.replace(
                        "<Content/>",
                        "<Content><xr:Object>Catalog.CovTemplate</xr:Object></Content>",
                    )
                    .into_bytes(),
                ),
            ));
        }
        let compiler = DescriptorContext::with_files(&anchor, dialect, &files).unwrap();
        let facts = root::configuration_facts(root_xml.as_bytes()).unwrap();
        let mut packed = BTreeMap::from([
            ("root".into(), deflate(&root::root_row(&facts)).unwrap()),
            (
                "version".into(),
                deflate(&root::version_row(&facts).unwrap()).unwrap(),
            ),
        ]);
        for entry in compiler.index.objects.values() {
            let xml = &files
                .iter()
                .find(|(path, _)| path == &entry.path)
                .unwrap()
                .1;
            packed.insert(
                entry.uuid.clone(),
                deflate(&compile_descriptor(&entry.kind, &entry.path, xml, &compiler).unwrap())
                    .unwrap(),
            );
        }
        let names = packed.keys().cloned().collect::<Vec<_>>();
        packed.insert(
            "versions".into(),
            deflate(&root::versions_row(&names, || {
                uuid::Uuid::new_v4().to_string()
            }))
            .unwrap(),
        );
        packed
    }

    #[test]
    fn functional_option_retained_catalog_and_programmatic_stores_bind_held_schema() {
        use ibcmd_restructure::service_cache::CACHE_CF8B5E0F;
        const STRING: &str = "<v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>10</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers>";
        let catalog = "Catalog.CovTemplate.Attribute.StoreFlag";
        let constant = "Constant.CovFlag";
        let resource = "InformationRegister.CovNetworkOptions.Resource.Enabled";
        let read_cache = |source: &ConfigurationSnapshot| {
            inflate_complete_row(
                &logical_stored_row("Params", &source.params, CACHE_CF8B5E0F)
                    .unwrap()
                    .unwrap(),
            )
            .unwrap()
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            for (location, options) in [
                (
                    catalog,
                    FoStoreOptions {
                        catalog_boolean: Some(true),
                        ..Default::default()
                    },
                ),
                (
                    catalog,
                    FoStoreOptions {
                        catalog_boolean: Some(false),
                        visibility: false,
                        ..Default::default()
                    },
                ),
                (
                    constant,
                    FoStoreOptions {
                        constant_pattern: Some(STRING),
                        visibility: false,
                        ..Default::default()
                    },
                ),
                (
                    resource,
                    FoStoreOptions {
                        resource_boolean: false,
                        visibility: false,
                        ..Default::default()
                    },
                ),
                (
                    constant,
                    FoStoreOptions {
                        constant_pattern: Some("<v8:Type>cfg:EnumRef.CovTemplate</v8:Type>"),
                        enum_reference: true,
                        visibility: false,
                        ..Default::default()
                    },
                ),
            ] {
                for (old, next) in [(None, Some(location)), (Some(location), None)] {
                    let before = functional_option_store_stage_domain(profile, old, options);
                    let after = functional_option_store_stage_domain(profile, next, options);
                    let expected = first_packed(profile, after.clone());
                    let (source, added, removed) = transition_packed(profile, before, after);
                    let proof = crate::portable::project_root_registry_stage(&source, profile)
                        .unwrap_or_else(|err| {
                            panic!("{profile:?} {location} {old:?}->{next:?}: {err:#}")
                        });
                    assert_eq!(proof.added_rows, added);
                    assert_eq!(proof.removed_rows, removed);
                    assert!(!proof.registry.functional_option_stores.is_empty());
                    assert_eq!(
                        proof.functional_option_cache.as_ref().map_or_else(
                            || read_cache(&source),
                            |row| inflate_complete_row(&row.bytes).unwrap()
                        ),
                        read_cache(&expected)
                    );
                    assert_eq!(source.published_schema, expected.published_schema);
                    let rows = source.staged.iter().map(meta).collect::<Vec<_>>();
                    let names = rows
                        .iter()
                        .map(|r| r.name.as_str())
                        .collect::<BTreeSet<_>>();
                    let active = source
                        .active
                        .iter()
                        .filter(|r| names.contains(r.name.as_str()))
                        .map(|r| {
                            let m = meta(r);
                            (m.key(), m)
                        })
                        .collect();
                    let bound = bind(&source, profile, &rows, &active)
                        .unwrap_or_else(|err| panic!("held MSSQL {location}: {err:#}"))
                        .unwrap();
                    for table in &proof.registry.functional_option_stores {
                        assert!(bound.guard.contains(&format!(
                            "FROM dbo.[{}] WITH(TABLOCKX,HOLDLOCK)",
                            table.name
                        )));
                    }
                }
                if !options.visibility {
                    let (source, _, _) = transition_packed(
                        profile,
                        functional_option_store_stage_domain(profile, Some(location), options),
                        functional_option_store_stage_domain(
                            profile,
                            Some(location),
                            FoStoreOptions {
                                visibility: true,
                                ..options
                            },
                        ),
                    );
                    let error =
                        crate::portable::project_root_registry_stage(&source, profile).unwrap_err();
                    assert!(
                        format!("{error:#}").contains("not a Boolean store"),
                        "{error:#}"
                    );
                }
            }
            // Empty -> used Content needs a held store even with no Location change.
            let empty = FoStoreOptions {
                catalog_boolean: Some(true),
                visibility: false,
                ..Default::default()
            };
            let (source, added, removed) = transition_packed(
                profile,
                functional_option_store_stage_domain(profile, Some(catalog), empty),
                functional_option_store_stage_domain(
                    profile,
                    Some(catalog),
                    FoStoreOptions {
                        visibility: true,
                        ..empty
                    },
                ),
            );
            assert!(added.is_empty() && removed.is_empty());
            let proof = crate::portable::project_root_registry_stage(&source, profile).unwrap();
            assert_eq!(proof.registry.functional_option_stores.len(), 1);
            let census =
                crate::portable::FunctionalOptionStoreCensus::read(&source, profile, |_| Ok(()))
                    .unwrap()
                    .unwrap();
            assert!(format!("{census:?}").contains("definitions"));
        }
    }

    #[test]
    fn functional_option_membership_and_location_bind_existing_boolean_store_definitions() {
        let constant = Some("Constant.CovFlag");
        let register = Some("InformationRegister.CovNetworkOptions.Resource.Enabled");
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            for (prior, next) in [
                (None, constant),
                (None, register),
                (constant, register),
                (register, constant),
                (constant, None),
                (register, None),
            ] {
                let old = functional_option_store_stage(profile, prior);
                let new = functional_option_store_stage(profile, next);
                let expected = first_packed(profile, new.clone());
                let (mut source, added, removed) = transition_packed(profile, old, new);
                let proof = crate::portable::project_root_registry_stage(&source, profile)
                    .unwrap_or_else(|err| panic!("{profile:?} {prior:?}->{next:?}: {err:#}"));
                assert_eq!(proof.added_rows, added);
                assert_eq!(proof.removed_rows, removed);
                use ibcmd_restructure::service_cache::CACHE_CF8B5E0F;
                let cache = |source: &ConfigurationSnapshot| {
                    logical_stored_row("Params", &source.params, CACHE_CF8B5E0F)
                        .unwrap()
                        .unwrap()
                };
                let projected = proof
                    .functional_option_cache
                    .map_or_else(|| cache(&source), |row| row.bytes);
                assert_eq!(
                    inflate_complete_row(&projected).unwrap(),
                    inflate_complete_row(&cache(&expected)).unwrap()
                );
                assert_eq!(source.published_schema, expected.published_schema);
                assert_eq!(
                    proof.registry.functional_option_stores.len(),
                    if prior.is_some() && next.is_some() {
                        2
                    } else {
                        1
                    }
                );
                let rows = source.staged.iter().map(meta).collect::<Vec<_>>();
                let names = rows
                    .iter()
                    .map(|row| row.name.as_str())
                    .collect::<BTreeSet<_>>();
                let active = source
                    .active
                    .iter()
                    .filter(|row| names.contains(row.name.as_str()))
                    .map(|row| {
                        let meta = meta(row);
                        (meta.key(), meta)
                    })
                    .collect();
                assert!(
                    candidate(&SelectedSnapshot(&source), "synthetic", &rows, &active).unwrap(),
                    "FunctionalOption store scope did not select MSSQL route"
                );
                let sql = bind(&source, profile, &rows, &active)
                    .unwrap()
                    .context("FunctionalOption store has no SQL proof")
                    .unwrap();
                for table in &proof.registry.functional_option_stores {
                    assert!(sql.guard.contains(&format!(
                        "FROM dbo.[{}] WITH(TABLOCKX,HOLDLOCK)",
                        table.name
                    )));
                }
                let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
                for row in source
                    .active
                    .iter_mut()
                    .chain(&mut source.staged)
                    .chain(&mut source.params)
                    .chain(&mut source.files)
                {
                    row.creation = stamp.clone();
                    row.modified = stamp.clone();
                }
                let binding = "synthetic retained FO store definitions".to_owned();
                let facts = crate::portable::StructuralFacts::verified(
                    &source,
                    binding.clone(),
                    BTreeSet::new(),
                    crate::restructure::extensions::ExtensionInputs {
                        adoptions_read: true,
                        ..Default::default()
                    },
                )
                .unwrap();
                let context =
                    crate::portable::ChangeContext::verified(&source, binding, profile, false)
                        .unwrap()
                        .with_structural_facts(&source, facts)
                        .unwrap();
                assert!(crate::portable::plan_change(&source, &context, &stamp).is_err());
                assert!(
                    crate::portable::FunctionalOptionStoreCensus::read(
                        &source,
                        profile,
                        |_| anyhow::bail!("missing or drifted physical store")
                    )
                    .is_err()
                );
                let mut observed = Vec::new();
                let census = crate::portable::FunctionalOptionStoreCensus::read(
                    &source,
                    profile,
                    |definition| {
                        observed.push(definition.clone());
                        Ok(())
                    },
                )
                .unwrap();
                assert_eq!(observed, proof.registry.functional_option_stores);
                let context = context.with_functional_option_stores(census);
                let plan = crate::portable::plan_change(&source, &context, &stamp)
                    .unwrap_or_else(|err| panic!("{profile:?} {prior:?}->{next:?}: {err:#}"));
                assert!(plan.created_tables().is_empty() && plan.output().staged.is_empty());
                assert_eq!(plan.output().published_schema, source.published_schema);
                assert_eq!(plan.output().schema_storage, source.schema_storage);
                assert_eq!(
                    inflate_complete_row(&cache(plan.output())).unwrap(),
                    inflate_complete_row(&cache(&expected)).unwrap()
                );
            }
        }
    }

    #[test]
    fn functional_option_store_lifecycle_refuses_nonboolean_alias_or_stale_option_reference() {
        let constant = Some("Constant.CovFlag");
        let register = Some("InformationRegister.CovNetworkOptions.Resource.Enabled");
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            // A valid declared but non-Boolean resource is not a Boolean
            // option store; its existing field may not be coerced or reset.
            let (source, _, _) = transition_packed(
                profile,
                functional_option_store_stage_variant(profile, None, false, false, false),
                functional_option_store_stage_variant(profile, register, false, false, false),
            );
            let error = crate::portable::project_root_registry_stage(&source, profile).unwrap_err();
            assert!(
                format!("{error:#}").contains("not a Boolean store"),
                "{error:#}"
            );

            let (source, _, _) = transition_packed(
                profile,
                functional_option_store_stage(profile, None),
                functional_option_store_stage(profile, Some("Catalog.CovTemplate")),
            );
            let error = crate::portable::project_root_registry_stage(&source, profile).unwrap_err();
            assert!(
                format!("{error:#}").contains(
                    "not a Constant, direct Catalog attribute or InformationRegister resource"
                ),
                "{error:#}"
            );

            // A physical alias must not resolve by first-match DBNames
            // lookup, even when both entries describe the same number.
            let (mut source, _, _) = transition_packed(
                profile,
                functional_option_store_stage(profile, None),
                functional_option_store_stage(profile, constant),
            );
            let row = source
                .params
                .iter_mut()
                .find(|row| {
                    row.name
                        .eq_ignore_ascii_case(ibcmd_restructure::service_cache::DB_NAMES)
                })
                .unwrap();
            let mut names = ibcmd_restructure::names::DbNames::parse_row(&row.bytes).unwrap();
            let entry = names
                .entries
                .iter()
                .find(|entry| entry.kind == ibcmd_restructure::service_cache::CONSTANT_TABLE_KIND)
                .unwrap()
                .clone();
            names.entries.push(entry);
            row.bytes = names.to_row().unwrap();
            row.data_size = row.bytes.len() as u64;
            let error = crate::portable::project_root_registry_stage(&source, profile).unwrap_err();
            assert!(
                format!("{error:#}").contains("allocation is missing or ambiguous"),
                "{error:#}"
            );

            // An unresolved effective typed UUID cannot survive removal
            // just because its reference was absent from the inverse map.
            let (source, _, _) = transition_packed(
                profile,
                functional_option_store_stage_variant(profile, constant, true, true, false),
                functional_option_store_stage_variant(profile, None, true, true, false),
            );
            let error = crate::portable::project_root_registry_stage(&source, profile).unwrap_err();
            assert!(
                format!("{error:#}").contains("still refers to a removed FunctionalOption"),
                "{error:#}"
            );
        }
    }

    #[test]
    fn functional_option_membership_keeps_other_options_in_complete_inverse_map() {
        use ibcmd_restructure::service_cache::CACHE_CF8B5E0F;
        let location = Some("Constant.CovFlag");
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            for (prior, next) in [(None, location), (location, None)] {
                let before =
                    functional_option_store_stage_variant(profile, prior, true, false, true);
                let after = functional_option_store_stage_variant(profile, next, true, false, true);
                let expected = first_packed(profile, after.clone());
                let (source, _, _) = transition_packed(profile, before, after);
                let proof = crate::portable::project_root_registry_stage(&source, profile).unwrap();
                assert_eq!(proof.registry.functional_option_stores.len(), 1);
                let projected = proof
                    .functional_option_cache
                    .expect("membership must change complete inverse map");
                let actual_expected =
                    logical_stored_row("Params", &expected.params, CACHE_CF8B5E0F)
                        .unwrap()
                        .unwrap();
                assert_eq!(
                    inflate_complete_row(&projected.bytes).unwrap(),
                    inflate_complete_row(&actual_expected).unwrap()
                );
            }
        }
    }

    #[test]
    fn functional_option_retained_privilege_and_order_bind_exact_registry_and_inverse() {
        use ibcmd_restructure::service_cache::CACHE_CF8B5E0F;
        let location = Some("Constant.CovFlag");
        let cache = |source: &ConfigurationSnapshot, name: &str| {
            logical_stored_row("Params", &source.params, name)
                .unwrap()
                .unwrap()
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            for (reverse, privileged) in [(false, Some(false)), (true, None), (true, Some(false))] {
                let before = functional_option_store_stage_options(
                    profile, location, true, false, true, false, None,
                );
                let after = functional_option_store_stage_options(
                    profile, location, true, false, true, reverse, privileged,
                );
                let expected = first_packed(profile, after.clone());
                let (mut source, added, removed) = transition_packed(profile, before, after);
                assert!(added.is_empty() && removed.is_empty());
                let proof = crate::portable::project_root_registry_stage(&source, profile)
                    .unwrap_or_else(|err| {
                        panic!("{profile:?} reverse={reverse} privileged={privileged:?}: {err:#}")
                    });
                assert!(proof.registry.functional_option_stores.is_empty());
                let old = cache(&source, REGISTRY);
                let next = cache(&expected, REGISTRY);
                assert_eq!(
                    inflate_complete_row(&proof.registry.registry.bytes).unwrap(),
                    inflate_complete_row(&next).unwrap()
                );
                assert_eq!(
                    inflate_complete_row(&old).unwrap() != inflate_complete_row(&next).unwrap(),
                    reverse
                );
                let prior = cache(&source, CACHE_CF8B5E0F);
                let next_cache = cache(&expected, CACHE_CF8B5E0F);
                assert_eq!(proof.functional_option_cache.is_some(), reverse);
                let projected = proof.functional_option_cache.map_or(prior, |row| row.bytes);
                assert_eq!(
                    inflate_complete_row(&projected).unwrap(),
                    inflate_complete_row(&next_cache).unwrap()
                );
                let rows = source.staged.iter().map(meta).collect::<Vec<_>>();
                let names = rows
                    .iter()
                    .map(|r| r.name.as_str())
                    .collect::<BTreeSet<_>>();
                let active = source
                    .active
                    .iter()
                    .filter(|r| names.contains(r.name.as_str()))
                    .map(|r| {
                        let m = meta(r);
                        (m.key(), m)
                    })
                    .collect();
                assert!(
                    candidate(&SelectedSnapshot(&source), "synthetic", &rows, &active).unwrap(),
                    "missing exact MSSQL option scope"
                );
                let bound = bind(&source, profile, &rows, &active)
                    .unwrap_or_else(|err| panic!("MSSQL exact option scope: {err:#}"))
                    .unwrap();
                assert_eq!(
                    inflate_complete_row(&bound.registry.bytes).unwrap(),
                    inflate_complete_row(&next).unwrap()
                );
                let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
                for row in source
                    .active
                    .iter_mut()
                    .chain(&mut source.staged)
                    .chain(&mut source.params)
                    .chain(&mut source.files)
                {
                    row.creation = stamp.clone();
                    row.modified = stamp.clone();
                }
                let binding = "synthetic existing option property/order".to_owned();
                let facts = crate::portable::StructuralFacts::verified(
                    &source,
                    binding.clone(),
                    BTreeSet::new(),
                    crate::restructure::extensions::ExtensionInputs {
                        adoptions_read: true,
                        ..Default::default()
                    },
                )
                .unwrap();
                let context =
                    crate::portable::ChangeContext::verified(&source, binding, profile, false)
                        .unwrap()
                        .with_structural_facts(&source, facts)
                        .unwrap();
                let plan = crate::portable::plan_change(&source, &context, &stamp)
                    .unwrap_or_else(|err| panic!("portable exact option scope: {err:#}"));
                assert!(plan.created_tables().is_empty() && plan.output().staged.is_empty());
                assert_eq!(plan.output().published_schema, source.published_schema);
                assert_eq!(
                    inflate_complete_row(&cache(plan.output(), REGISTRY)).unwrap(),
                    inflate_complete_row(&next).unwrap()
                );
                assert_eq!(
                    inflate_complete_row(&cache(plan.output(), CACHE_CF8B5E0F)).unwrap(),
                    inflate_complete_row(&next_cache).unwrap()
                );
            }
        }
    }

    #[test]
    fn retained_functional_option_content_binds_exact_inverse_cache_and_form_removal() {
        use crate::{
            portable::{ChangeContext, StructuralFacts, plan_change},
            restructure::extensions::ExtensionInputs,
        };
        use ibcmd_restructure::service_cache::CACHE_CF8B5E0F;
        let base = "<xr:Object>Configuration</xr:Object><xr:Object>Catalog.CovTemplate</xr:Object>";
        let with_form = format!("{base}<xr:Object>CommonForm.CovFormType_Managed</xr:Object>");
        let cache = |source: &ConfigurationSnapshot| {
            logical_stored_row("Params", &source.params, CACHE_CF8B5E0F)
                .unwrap()
                .unwrap()
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let stage = |member, content, change_comment| {
                resource_stage_with_option(
                    profile,
                    FixtureLeaf::Form,
                    member,
                    member,
                    false,
                    None,
                    Some((content, change_comment)),
                )
                .0
            };
            let catalog_only = "<xr:Object>Catalog.CovTemplate</xr:Object>";
            for (from, to, before_content, after_content, visible_change) in [
                (true, true, base, with_form.as_str(), true),
                (true, true, with_form.as_str(), base, true),
                (true, false, with_form.as_str(), base, true),
                (false, true, base, with_form.as_str(), true),
                (true, true, catalog_only, base, false),
                (true, true, base, catalog_only, false),
            ] {
                let before = stage(from, before_content, false);
                let after = stage(to, after_content, false);
                let expected = first_packed(profile, after.clone());
                let (mut source, added, removed) = transition_packed(profile, before, after);
                let pending = source.staged.iter().map(meta).collect::<Vec<_>>();
                let names = pending
                    .iter()
                    .map(|row| row.name.as_str())
                    .collect::<BTreeSet<_>>();
                let active = source
                    .active
                    .iter()
                    .filter(|row| names.contains(row.name.as_str()))
                    .map(|row| {
                        let meta = meta(row);
                        (meta.key(), meta)
                    })
                    .collect();
                assert!(
                    candidate(&SelectedSnapshot(&source), "synthetic", &pending, &active).unwrap(),
                    "{profile:?} {from}->{to}: retained FO scope was not selected, checker reasons {:?}",
                    check_change(&source, profile).unwrap().reasons
                );
                let proof = bind(&source, profile, &pending, &active)
                    .unwrap_or_else(|error| panic!("{profile:?} {from}->{to}: {error:#}"))
                    .expect("retained FO Content proof");
                assert_eq!(proof.added_rows, added);
                assert_eq!(
                    proof.removed_rows.iter().cloned().collect::<BTreeSet<_>>(),
                    removed
                );
                let prior = cache(&source);
                let next = cache(&expected);
                assert_eq!(
                    inflate_complete_row(&prior).unwrap() != inflate_complete_row(&next).unwrap(),
                    visible_change
                );
                let projected = proof
                    .cache_rows_for_epoch(&source.params)
                    .unwrap()
                    .into_iter()
                    .find(|row| row.name == CACHE_CF8B5E0F);
                assert_eq!(projected.is_some(), visible_change);
                let projected = projected.map_or_else(|| prior.clone(), |row| row.bytes);
                assert_eq!(
                    inflate_complete_row(&projected).unwrap(),
                    inflate_complete_row(&next).unwrap()
                );
                let mut bad = source.clone();
                let row = bad
                    .params
                    .iter_mut()
                    .find(|row| row.name == CACHE_CF8B5E0F)
                    .unwrap();
                row.bytes = deflate(b"{0,\r\n{0}\r\n}").unwrap();
                row.data_size = row.bytes.len() as u64;
                assert!(bind(&bad, profile, &pending, &active).is_err());
                if visible_change {
                    assert!(proof.cache_rows_for_epoch(&bad.params).is_err());
                }
                let mut stale = pending.clone();
                stale[0].sha256.clear();
                assert!(bind(&source, profile, &stale, &active).is_err());

                let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
                for row in source
                    .active
                    .iter_mut()
                    .chain(&mut source.staged)
                    .chain(&mut source.params)
                    .chain(&mut source.files)
                {
                    row.creation = stamp.clone();
                    row.modified = stamp.clone();
                }
                let binding = "synthetic locked retained functional option Content".to_owned();
                let context =
                    ChangeContext::verified(&source, binding.clone(), profile, false).unwrap();
                let facts = StructuralFacts::verified(
                    &source,
                    binding,
                    BTreeSet::new(),
                    ExtensionInputs {
                        adoptions_read: true,
                        ..Default::default()
                    },
                )
                .unwrap();
                let context = context.with_structural_facts(&source, facts).unwrap();
                let plan = plan_change(&source, &context, &stamp).unwrap();
                assert!(plan.output().staged.is_empty() && plan.created_tables().is_empty());
                assert_eq!(plan.output().published_schema, source.published_schema);
                assert_eq!(plan.output().schema_storage, source.schema_storage);
                assert_eq!(cache(plan.output()), projected);
            }

            let runtime = match profile {
                BootstrapProfile::Platform83 => "8.3.27.2214",
                BootstrapProfile::Platform85 => "8.5.1.1529",
            };
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../tests/fixtures/1c-fixtures/coverage/{runtime}/combined/native/FunctionalOptions/CovTemplate_FO.xml"));
            let fo =
                ibcmd_metadata_blob::parse_simple_metadata_xml_properties(&fs::read(path).unwrap())
                    .unwrap()
                    .uuid;
            let mut stale_target = stage(false, base, false);
            let prior = stage(true, with_form.as_str(), false);
            stale_target.insert(fo.clone(), prior[&fo].clone());
            let duplicate = format!("{base}<xr:Object>Catalog.CovTemplate</xr:Object>");
            for (before, after) in [
                (prior, stale_target),
                (stage(true, base, false), stage(true, &duplicate, false)),
                (
                    stage(true, base, false),
                    stage(true, with_form.as_str(), true),
                ),
            ] {
                let (source, _, _) = transition_packed(profile, before, after);
                let pending = source.staged.iter().map(meta).collect::<Vec<_>>();
                let names = pending
                    .iter()
                    .map(|row| row.name.as_str())
                    .collect::<BTreeSet<_>>();
                let active = source
                    .active
                    .iter()
                    .filter(|row| names.contains(row.name.as_str()))
                    .map(|row| {
                        let meta = meta(row);
                        (meta.key(), meta)
                    })
                    .collect();
                assert!(
                    bind(&source, profile, &pending, &active).is_err(),
                    "unbound/duplicate/unproved FO property edit admitted"
                );
            }
        }
    }

    fn with_changed_dbnames(
        source: &ConfigurationSnapshot,
        edit: impl FnOnce(&mut ibcmd_restructure::names::DbNames),
    ) -> ConfigurationSnapshot {
        let mut source = source.clone();
        let row = source
            .params
            .iter_mut()
            .find(|row| {
                row.name
                    .eq_ignore_ascii_case(ibcmd_restructure::service_cache::DB_NAMES)
            })
            .unwrap();
        let mut names = ibcmd_restructure::names::DbNames::parse_row(&row.bytes).unwrap();
        edit(&mut names);
        row.bytes = names.to_row().unwrap();
        row.data_size = row.bytes.len() as u64;
        source
    }

    #[test]
    fn root_leaf_lifecycle_with_non_distributed_nodes_requires_physical_absence() {
        use crate::{
            portable::{ChangeContext, StructuralFacts, plan_change},
            restructure::extensions::ExtensionInputs,
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            for leaf in [FixtureLeaf::Form, FixtureLeaf::Module] {
                for distributed in [false, true] {
                    let (before, _, _) = resource_stage_with_exchange(
                        profile,
                        leaf,
                        false,
                        false,
                        false,
                        Some(distributed),
                    );
                    let (after, body, _) = resource_stage_with_exchange(
                        profile,
                        leaf,
                        true,
                        true,
                        false,
                        Some(distributed),
                    );
                    for (a, b) in [
                        (before.clone(), after.clone()),
                        (after.clone(), before.clone()),
                    ] {
                        let expected = b.get(&body).cloned();
                        let (mut source, added, removed) = transition_packed(profile, a, b);
                        let relations = NodeRelationCensus::from_fixture_schema(&source).unwrap();
                        assert_eq!(
                            relations.names().count(),
                            3,
                            "two main Node relations and one declared subtable"
                        );
                        let missing = NodeRelationCensus::read(relations.names().skip(1)).unwrap();
                        let missing_subtable = NodeRelationCensus::read(
                            relations
                                .names()
                                .filter(|name| !name.trim_start_matches('_').contains('_')),
                        )
                        .unwrap();
                        assert_eq!(missing_subtable.names().count(), 2);
                        let extra = NodeRelationCensus::read(
                            relations.names().chain(std::iter::once("_Node999999")),
                        )
                        .unwrap();
                        let lower_names = relations
                            .names()
                            .map(str::to_ascii_lowercase)
                            .collect::<Vec<_>>();
                        let lower =
                            NodeRelationCensus::read(lower_names.iter().map(String::as_str))
                                .unwrap();
                        assert!(NodeRelationCensus::read(["_Node53", "_NODE53"]).is_err());
                        let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
                        let names = staged
                            .iter()
                            .map(|row| row.name.as_str())
                            .collect::<BTreeSet<_>>();
                        let active = source
                            .active
                            .iter()
                            .filter(|row| names.contains(row.name.as_str()))
                            .map(|row| {
                                let row = meta(row);
                                (row.key(), row)
                            })
                            .collect();
                        let bound = bind(&source, profile, &staged, &active);
                        if distributed {
                            assert!(
                                bound.is_err(),
                                "distributed root lifecycle needs registration work"
                            );
                        } else {
                            let bound = bound
                                .unwrap_or_else(|err| panic!("{profile:?}/{leaf:?}: {err:#}"))
                                .expect("non-distributed Node proof");
                            assert_eq!(bound.added_rows, added);
                            assert_eq!(
                                bound.removed_rows.iter().cloned().collect::<BTreeSet<_>>(),
                                removed
                            );
                            assert!(
                                bound
                                    .guard
                                    .contains("retained root leaf registration preimage drifted")
                            );
                            assert_eq!(
                                bound
                                    .guard
                                    .matches("retained root leaf Node relation census drifted")
                                    .count(),
                                2
                            );
                            assert_eq!(
                                bound
                                    .guard
                                    .matches("@ibcmd817_node_scope_touch=NULL")
                                    .count(),
                                3
                            );
                            for name in relations.names() {
                                assert!(bound.guard.contains(&format!(
                                    "FROM dbo.{} WITH(TABLOCKX,HOLDLOCK)",
                                    quote_ident(name).unwrap()
                                )));
                            }
                            for physical in
                                [None, Some(&missing), Some(&missing_subtable), Some(&extra)]
                            {
                                assert!(
                                    bind_with_node_relations(
                                        &source, profile, &staged, &active, physical
                                    )
                                    .is_err()
                                );
                            }
                            assert!(
                                bind_with_node_relations(
                                    &source,
                                    profile,
                                    &staged,
                                    &active,
                                    Some(&lower)
                                )
                                .unwrap()
                                .is_some()
                            );
                            use ibcmd_restructure::names::EXCHANGE_NODE_KIND;
                            let stale_nodes = with_changed_dbnames(&source, |names| {
                                names
                                    .entries
                                    .iter_mut()
                                    .find(|entry| entry.kind == EXCHANGE_NODE_KIND)
                                    .unwrap()
                                    .uuid = uuid::Uuid::new_v4().to_string();
                            });
                            assert!(bind(&stale_nodes, profile, &staged, &active).is_err());
                            // Failing-first: the preceding binder admitted this
                            // positive but unallocated number with the true UUID.
                            let stale_number = with_changed_dbnames(&source, |names| {
                                names.max += 1;
                                names
                                    .entries
                                    .iter_mut()
                                    .find(|entry| entry.kind == EXCHANGE_NODE_KIND)
                                    .unwrap()
                                    .number = names.max;
                            });
                            assert!(
                                bind(&stale_number, profile, &staged, &active).is_err(),
                                "stale positive Node number"
                            );
                            let swapped = with_changed_dbnames(&source, |names| {
                                let mut nodes = names
                                    .entries
                                    .iter_mut()
                                    .filter(|entry| entry.kind == EXCHANGE_NODE_KIND);
                                let a = nodes.next().unwrap();
                                let b = nodes.next().unwrap();
                                assert!(nodes.next().is_none());
                                std::mem::swap(&mut a.number, &mut b.number);
                            });
                            assert!(
                                bind(&swapped, profile, &staged, &active).is_err(),
                                "swapped Node owner allocations"
                            );
                            let mut swapped_cache = source.clone();
                            let row = swapped_cache
                                .params
                                .iter_mut()
                                .find(|row| {
                                    row.name.eq_ignore_ascii_case(
                                        ibcmd_restructure::service_cache::rows::NAMES_TABLES,
                                    )
                                })
                                .unwrap();
                            let mut table_names = ibcmd_restructure_engine::restructure::caches::names_tables::NamesTables::parse(&inflate_complete_row(&row.bytes).unwrap()).unwrap();
                            let mut nodes = table_names.entries.iter_mut().filter_map(|entry| {
                                entry
                                    .table
                                    .as_mut()
                                    .filter(|table| table.sql.starts_with(EXCHANGE_NODE_KIND))
                            });
                            let a = nodes.next().unwrap();
                            let b = nodes.next().unwrap();
                            assert!(nodes.next().is_none());
                            std::mem::swap(&mut a.number, &mut b.number);
                            std::mem::swap(&mut a.sql, &mut b.sql);
                            row.bytes = deflate(&table_names.render()).unwrap();
                            row.data_size = row.bytes.len() as u64;
                            assert!(
                                bind(&swapped_cache, profile, &staged, &active).is_err(),
                                "swapped NamesTables allocations"
                            );
                            use ibcmd_restructure::schema::DbSchema;
                            for corrupt_type in [false, true] {
                                let mut inconsistent = source.clone();
                                let schema = DbSchema::parse(&source.published_schema).unwrap();
                                let at = (0..schema.len())
                                    .find(|&i| {
                                        schema.name_at(i).unwrap().starts_with(EXCHANGE_NODE_KIND)
                                    })
                                    .unwrap();
                                let mut tables = schema.tables().to_vec();
                                let fields = tables[at].as_list_mut().unwrap();
                                if corrupt_type {
                                    fields[1] = ibcmd_restructure::brace::Brace::str("I");
                                } else {
                                    fields[2] = ibcmd_restructure::brace::Brace::atom(999999);
                                }
                                inconsistent.published_schema =
                                    DbSchema::from_tables(tables).to_text();
                                inconsistent
                                    .schema_storage
                                    .iter_mut()
                                    .find(|row| row.id == 0)
                                    .unwrap()
                                    .current_schema = inconsistent.published_schema.clone();
                                assert!(
                                    bind_with_node_relations(
                                        &inconsistent,
                                        profile,
                                        &staged,
                                        &active,
                                        Some(&relations)
                                    )
                                    .is_err()
                                );
                            }
                        }
                        let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
                        for row in source
                            .active
                            .iter_mut()
                            .chain(&mut source.staged)
                            .chain(&mut source.params)
                            .chain(&mut source.files)
                        {
                            row.creation = stamp.clone();
                            row.modified = stamp.clone();
                        }
                        let binding = "root lifecycle with existing Nodes".to_owned();
                        let make_context =
                            |input: &ConfigurationSnapshot,
                             absent: Option<bool>,
                             physical: Option<&NodeRelationCensus>| {
                                let mut context =
                                    ChangeContext::verified(input, binding.clone(), profile, true)
                                        .unwrap();
                                if let Some(value) = absent {
                                    context = context.with_configuration_registration_absent(value);
                                }
                                if let Some(value) = physical {
                                    context = context.with_node_relations(value.clone());
                                }
                                let facts = StructuralFacts::verified(
                                    input,
                                    binding.clone(),
                                    BTreeSet::new(),
                                    ExtensionInputs {
                                        adoptions_read: true,
                                        ..Default::default()
                                    },
                                )
                                .unwrap();
                                context.with_structural_facts(input, facts).unwrap()
                            };
                        for absent in [None, Some(false)] {
                            assert!(
                                plan_change(
                                    &source,
                                    &make_context(&source, absent, Some(&relations)),
                                    &stamp
                                )
                                .is_err()
                            );
                        }
                        for physical in
                            [None, Some(&missing), Some(&missing_subtable), Some(&extra)]
                        {
                            assert!(
                                plan_change(
                                    &source,
                                    &make_context(&source, Some(true), physical),
                                    &stamp
                                )
                                .is_err()
                            );
                        }
                        if !distributed {
                            let stale_number = with_changed_dbnames(&source, |names| {
                                names.max += 1;
                                names
                                    .entries
                                    .iter_mut()
                                    .find(|entry| {
                                        entry.kind == ibcmd_restructure::names::EXCHANGE_NODE_KIND
                                    })
                                    .unwrap()
                                    .number = names.max;
                            });
                            assert!(
                                plan_change(
                                    &stale_number,
                                    &make_context(&stale_number, Some(true), Some(&relations)),
                                    &stamp
                                )
                                .is_err()
                            );
                        }
                        let plan = plan_change(
                            &source,
                            &make_context(&source, Some(true), Some(&relations)),
                            &stamp,
                        );
                        if distributed {
                            assert!(plan.is_err());
                        } else {
                            let plan = plan.unwrap();
                            assert!(
                                plan.created_tables().is_empty() && plan.output().staged.is_empty()
                            );
                            assert_eq!(plan.output().schema_storage, source.schema_storage);
                            assert_eq!(
                                logical_stored_row("Config", &plan.output().active, &body).unwrap(),
                                expected
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn distributed_leaf_publication_requires_exact_own_node_and_empty_registration_pair() {
        use crate::{
            portable::{
                ChangeContext, StructuralFacts, plan_change,
                registrations::{EmptyScope, Layout, NodeRow},
            },
            restructure::extensions::ExtensionInputs,
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (before, _, _) = resource_stage_with_exchange(
                profile,
                FixtureLeaf::Form,
                false,
                false,
                false,
                Some(true),
            );
            let (after, _, _) = resource_stage_with_exchange(
                profile,
                FixtureLeaf::Form,
                true,
                true,
                false,
                Some(true),
            );
            for (a, b) in [
                (before.clone(), after.clone()),
                (after.clone(), before.clone()),
            ] {
                let (mut source, _, _) = transition_packed(profile, a, b);
                let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
                for row in source
                    .active
                    .iter_mut()
                    .chain(&mut source.staged)
                    .chain(&mut source.params)
                    .chain(&mut source.files)
                {
                    row.creation = stamp.clone();
                    row.modified = stamp.clone();
                }
                let relations = NodeRelationCensus::from_fixture_schema(&source).unwrap();
                let inventory = relations
                    .names()
                    .map(str::to_owned)
                    .chain([
                        "_ConfigChngR".to_owned(),
                        "_ConfigChngR_ExtProps".to_owned(),
                    ])
                    .collect::<Vec<_>>();
                let scope = Layout::bind(&source, profile, &inventory).unwrap().unwrap();
                let read = |table: &ibcmd_restructure::schema::PhysicalTable| {
                    let owner = scope
                        .nodes
                        .iter()
                        .find(|node| node.definition.name == table.name)
                        .unwrap();
                    Ok(vec![NodeRow {
                        id: [1; 16],
                        predefined: owner.own_marker,
                        marked: false,
                    }])
                };
                let proof = EmptyScope::read(&scope, &read, |_| Ok(0)).unwrap().unwrap();
                assert_eq!(
                    proof.own_nodes.len(),
                    scope.nodes.iter().filter(|node| node.distributed).count()
                );
                assert!(
                    EmptyScope::read(&scope, &read, |_| Ok(1))
                        .unwrap()
                        .is_none()
                );
                assert!(
                    EmptyScope::read(
                        &scope,
                        |table| {
                            let mut rows = read(table)?;
                            rows.push(NodeRow {
                                id: [2; 16],
                                predefined: [0; 16],
                                marked: false,
                            });
                            Ok(rows)
                        },
                        |_| Ok(0)
                    )
                    .unwrap()
                    .is_none()
                );
                assert!(
                    EmptyScope::read(
                        &scope,
                        |table| {
                            let mut rows = read(table)?;
                            rows[0].predefined = [0; 16];
                            Ok(rows)
                        },
                        |_| Ok(0)
                    )
                    .is_err()
                );
                assert!(Layout::bind(&source, profile, &inventory[..inventory.len() - 1]).is_err());
                let binding = "retained distributed current node scope".to_owned();
                let context = ChangeContext::verified(&source, binding.clone(), profile, true)
                    .unwrap()
                    .with_configuration_registration_absent(false)
                    .with_node_relations(relations.clone())
                    .with_structural_facts(
                        &source,
                        StructuralFacts::verified(
                            &source,
                            binding,
                            BTreeSet::new(),
                            ExtensionInputs {
                                adoptions_read: true,
                                ..Default::default()
                            },
                        )
                        .unwrap(),
                    )
                    .unwrap();
                assert!(plan_change(&source, &context, &stamp).is_err());
                let context = context.with_distributed_registration(Some(
                    crate::portable::registrations::ObservedScope::Empty(proof.clone()),
                ));
                let result = plan_change(&source, &context, &stamp).unwrap();
                assert_eq!(result.output().published_schema, source.published_schema);
                assert!(result.created_tables().is_empty() && result.output().staged.is_empty());
                let mut stale = source.clone();
                stale.active[0].attributes ^= 1;
                assert!(proof.require_source(&stale).is_err());
            }
        }
    }

    #[test]
    fn distributed_descriptor_display_composes_without_body_or_schema_changes() {
        use crate::portable::{
            ChangeContext, StructuralFacts, plan_change,
            registrations::{Layout, NodeRow, ObservedScope, RegisterRows, Registration},
        };
        use crate::restructure::extensions::ExtensionInputs;
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (before, _, catalog) = resource_stage_with_display(
                profile,
                FixtureLeaf::Form,
                false,
                false,
                false,
                Some(true),
                (None, false),
            );
            let (after, _, _) = resource_stage_with_display(
                profile,
                FixtureLeaf::Form,
                false,
                false,
                false,
                Some(true),
                (None, true),
            );
            let object = uuid::Uuid::parse_str(&catalog).unwrap().to_bytes_le();
            assert_ne!(before, after);
            for (old, new) in [
                (before.clone(), after.clone()),
                (after.clone(), before.clone()),
            ] {
                let (source, added, removed) = transition_packed(profile, old, new);
                assert!(added.is_empty() && removed.is_empty());
                let verdict = check_change(&source, profile).unwrap();
                assert!(
                    crate::portable::display::admit(&source, &verdict)
                        .unwrap()
                        .is_some()
                );
                let exact_display =
                    crate::portable::display::admit_registered_descriptor(&source, &verdict)
                        .unwrap()
                        .unwrap();
                let registry = logical_stored_row("Params", &source.params, REGISTRY)
                    .unwrap()
                    .unwrap();
                let (stale_registry, count) = crate::portable::display::registry_projection(
                    &registry,
                    &[super::super::synonyms::SynonymChange {
                        uuid: catalog.clone(),
                        synonyms: vec![("ru".into(), "Stale registry".into())],
                    }],
                )
                .unwrap();
                assert_eq!(count, 1);
                let mut absent_plain = inflate_complete_row(&registry).unwrap();
                let main = ibcmd_restructure_engine::si::parse(&absent_plain).unwrap();
                let record = &main.records[main.index_of(&catalog).unwrap()];
                let start = record.start;
                let foreign = uuid::Uuid::new_v4().to_string();
                absent_plain[start..start + foreign.len()].copy_from_slice(foreign.as_bytes());
                let absent_registry = ibcmd_restructure::names::deflate(&absent_plain).unwrap();
                for changed in [stale_registry, absent_registry] {
                    let mut bad = source.clone();
                    let row = bad
                        .params
                        .iter_mut()
                        .find(|row| row.name == REGISTRY)
                        .unwrap();
                    assert_eq!(row.part, 0);
                    row.data_size = changed.len() as u64;
                    row.bytes = changed;
                    assert!(
                        !crate::portable::display::admit_registered_descriptor(&bad, &verdict)
                            .is_ok_and(|proof| proof.is_some()),
                        "stale or missing mandatory Registry record was admitted"
                    );
                }
                let mut unbound = source.clone();
                let mut version = source
                    .active
                    .iter()
                    .find(|row| row.name == configuration_rows::VERSION)
                    .unwrap()
                    .clone();
                assert!(!source.staged.iter().any(|row| row.name == version.name));
                version.attributes ^= 1;
                unbound.staged.push(version);
                assert!(exact_display.require_source(&unbound).is_err());
                assert!(
                    crate::portable::display::admit_registered_descriptor(&unbound, &verdict)
                        .unwrap()
                        .is_none()
                );
                let relations = NodeRelationCensus::from_fixture_schema(&source).unwrap();
                let inventory = relations
                    .names()
                    .map(str::to_owned)
                    .chain([
                        "_ConfigChngR".to_owned(),
                        "_ConfigChngR_ExtProps".to_owned(),
                    ])
                    .collect::<Vec<_>>();
                let layout = Layout::bind(&source, profile, &inventory).unwrap().unwrap();
                let stamp = StoredTimestamp::SqlServer("4026-12-04T04:05:06".into());
                let context = ChangeContext::verified(
                    &source,
                    "display-register fixture".into(),
                    profile,
                    true,
                )
                .unwrap()
                .with_configuration_registration_absent(false)
                .with_node_relations(relations.clone())
                .with_structural_facts(
                    &source,
                    StructuralFacts::verified(
                        &source,
                        "display-register fixture".into(),
                        BTreeSet::new(),
                        ExtensionInputs {
                            adoptions_read: true,
                            ..Default::default()
                        },
                    )
                    .unwrap(),
                )
                .unwrap();
                assert!(plan_change(&source, &context, &stamp).is_err());
                for live in [false, true] {
                    let nodes = layout
                        .nodes
                        .iter()
                        .map(|node| {
                            let mut rows = vec![NodeRow {
                                id: [1; 16],
                                predefined: node.own_marker,
                                marked: false,
                            }];
                            if node.distributed && live {
                                rows.push(NodeRow {
                                    id: [2; 16],
                                    predefined: [0; 16],
                                    marked: false,
                                });
                            }
                            (node.definition.name.clone(), rows)
                        })
                        .collect();
                    let kind = layout
                        .nodes
                        .iter()
                        .find(|node| node.distributed)
                        .unwrap()
                        .number
                        .to_be_bytes();
                    let prior = if live {
                        RegisterRows {
                            registrations: vec![
                                Registration {
                                    id: [10; 16],
                                    node_type: kind,
                                    node: [2; 16],
                                    object,
                                    message: Some(7),
                                },
                                Registration {
                                    id: [11; 16],
                                    node_type: kind,
                                    node: [2; 16],
                                    object: [33; 16],
                                    message: Some(9),
                                },
                            ],
                            files: Vec::new(),
                        }
                    } else {
                        RegisterRows::default()
                    };
                    let scope = ObservedScope::read(&layout, nodes, prior.clone()).unwrap();
                    let sql_scope =
                        super::super::empty_registration::BoundScope::fixture(scope.clone())
                            .unwrap();
                    let result = plan_change(
                        &source,
                        &context.clone().with_distributed_registration(Some(scope)),
                        &stamp,
                    )
                    .unwrap();
                    assert_eq!(result.output().published_schema, source.published_schema);
                    assert_eq!(result.output().schema_storage, source.schema_storage);
                    assert!(
                        result.created_tables().is_empty() && result.output().staged.is_empty()
                    );
                    let mut expected = prior.clone();
                    if live {
                        expected.registrations[0].message = None;
                        assert_eq!(result.registration_transition().unwrap().after, expected);
                    } else {
                        assert!(result.registration_transition().is_none());
                    }
                    let pending = source.staged.iter().map(meta).collect::<Vec<_>>();
                    let names = pending
                        .iter()
                        .map(|row| row.name.as_str())
                        .collect::<BTreeSet<_>>();
                    let active = source
                        .active
                        .iter()
                        .filter(|r| names.contains(r.name.as_str()))
                        .map(|r| {
                            let item = meta(r);
                            (item.key(), item)
                        })
                        .collect();
                    let sql_proof = bind_with_registration(
                        &source,
                        profile,
                        &pending,
                        &active,
                        Some(&relations),
                        None,
                        Some(&sql_scope),
                    )
                    .unwrap()
                    .expect("complete SQL display proof");
                    assert!(sql_proof.distributed_registration_bound && !sql_proof.role_lifecycle);
                    assert_eq!(sql_proof.header_changes, 1);
                    assert_eq!(
                        sql_proof.registry.bytes,
                        logical_stored_row("Params", &result.output().params, REGISTRY)
                            .unwrap()
                            .unwrap()
                    );
                    assert_eq!(sql_proof.retained_registration.is_some(), live);
                }
            }
        }
    }

    #[test]
    fn distributed_leaf_publication_binds_remote_registration_to_exact_stage() {
        use crate::{
            portable::{
                ChangeContext, StructuralFacts, plan_change,
                registrations::{
                    FileEntry, Layout, NodeRow, ObservedScope, RegisterRows, Registration,
                },
            },
            restructure::extensions::ExtensionInputs,
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (absent, _, _) = resource_stage_with_exchange(
                profile,
                FixtureLeaf::Form,
                false,
                false,
                false,
                Some(true),
            );
            let (present, body, _) = resource_stage_with_exchange(
                profile,
                FixtureLeaf::Form,
                true,
                true,
                false,
                Some(true),
            );
            let id = uuid::Uuid::parse_str(body.split_once('.').unwrap().0)
                .unwrap()
                .to_bytes_le();
            let mut prior = RegisterRows::default();
            for (from, to, adding) in [
                (absent.clone(), present.clone(), true),
                (present.clone(), absent.clone(), false),
            ] {
                let (mut source, _, _) = transition_packed(profile, from, to);
                let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
                for row in source
                    .active
                    .iter_mut()
                    .chain(&mut source.staged)
                    .chain(&mut source.params)
                    .chain(&mut source.files)
                {
                    row.creation = stamp.clone();
                    row.modified = stamp.clone();
                }
                let relations = NodeRelationCensus::from_fixture_schema(&source).unwrap();
                let inventory = relations
                    .names()
                    .map(str::to_owned)
                    .chain([
                        "_ConfigChngR".to_owned(),
                        "_ConfigChngR_ExtProps".to_owned(),
                    ])
                    .collect::<Vec<_>>();
                let layout = Layout::bind(&source, profile, &inventory).unwrap().unwrap();
                let nodes = layout
                    .nodes
                    .iter()
                    .map(|node| {
                        let mut rows = vec![NodeRow {
                            id: [1; 16],
                            predefined: node.own_marker,
                            marked: false,
                        }];
                        if node.distributed {
                            rows.extend([
                                NodeRow {
                                    id: [2; 16],
                                    predefined: [0; 16],
                                    marked: false,
                                },
                                NodeRow {
                                    id: [3; 16],
                                    predefined: [0; 16],
                                    marked: false,
                                },
                            ]);
                        }
                        (node.definition.name.clone(), rows)
                    })
                    .collect();
                let kind = layout
                    .nodes
                    .iter()
                    .find(|node| node.distributed)
                    .unwrap()
                    .number
                    .to_be_bytes();
                if adding {
                    // A historical unrelated registration at a remote node is
                    // not part of the authored configuration transition.
                    prior.registrations.push(Registration {
                        id: [10; 16],
                        node_type: kind,
                        node: [2; 16],
                        object: [44; 16],
                        message: Some(71),
                    });
                    prior.files.push(FileEntry {
                        registration: [10; 16],
                        key: [0; 4],
                        file: "unrelated".into(),
                    });
                } else {
                    let missing = prior
                        .registrations
                        .iter()
                        .find(|row| row.object == id && row.node == [3; 16])
                        .unwrap()
                        .id;
                    prior.registrations.retain(|row| row.id != missing);
                    prior.files.retain(|row| row.registration != missing);
                    prior
                        .registrations
                        .iter_mut()
                        .filter(|row| row.object == id)
                        .for_each(|row| row.message = Some(7));
                }
                let observed = ObservedScope::read(&layout, nodes, prior.clone()).unwrap();
                assert!(matches!(observed, ObservedScope::Live(_)));
                let sql_scope =
                    super::super::empty_registration::BoundScope::fixture(observed.clone())
                        .unwrap();
                let binding = "retained remote node scope".to_owned();
                let context = ChangeContext::verified(&source, binding.clone(), profile, true)
                    .unwrap()
                    .with_configuration_registration_absent(false)
                    .with_node_relations(relations)
                    .with_structural_facts(
                        &source,
                        StructuralFacts::verified(
                            &source,
                            binding,
                            BTreeSet::new(),
                            ExtensionInputs {
                                adoptions_read: true,
                                ..Default::default()
                            },
                        )
                        .unwrap(),
                    )
                    .unwrap()
                    .with_distributed_registration(Some(observed));
                let result = plan_change(&source, &context, &stamp).unwrap();
                let change = result.registration_transition().unwrap();
                assert!(change.changed());
                let applied_names = result
                    .output()
                    .active
                    .iter()
                    .map(|row| row.name.to_ascii_lowercase())
                    .collect::<BTreeSet<_>>();
                let removed = source
                    .active
                    .iter()
                    .filter(|row| {
                        row.part == 0 && !applied_names.contains(&row.name.to_ascii_lowercase())
                    })
                    .map(|row| row.name.clone())
                    .collect::<Vec<_>>();
                let registry = logical_stored_row("Params", &result.output().params, REGISTRY)
                    .unwrap()
                    .unwrap();
                assert_eq!(
                    change
                        .preimage
                        .plan_registry_edit(&source, &removed, &registry)
                        .unwrap()
                        .after,
                    change.after
                );
                let sql_transition = sql_scope
                    .transition(&source, &removed, &registry)
                    .unwrap()
                    .unwrap();
                let mut inputs = super::super::sqlgen::ScriptInputs {
                    database: "compact-registration".into(),
                    help_services_guard_sql: sql_scope.guard.clone(),
                    removed_rows: removed.clone(),
                    retained_registration: Some(sql_transition.clone()),
                    ..Default::default()
                };
                sql_transition.require_script(&inputs).unwrap();
                let sql = super::super::sqlgen::render_parity_writes(&inputs);
                assert!(
                    sql.contains("registration_after")
                        && sql.contains("EXCEPT")
                        && !sql.contains("#reg_add")
                );
                inputs.removed_rows.push("unrelated".into());
                assert!(sql_transition.require_script(&inputs).is_err());
                let recovery =
                    crate::portable::registrations::RecoveryRows::from_transition(change);
                let encoded = serde_json::to_vec(&recovery).unwrap();
                let decoded: crate::portable::registrations::RecoveryRows =
                    serde_json::from_slice(&encoded).unwrap();
                let rebound = decoded.bind(&source, profile, &inventory).unwrap();
                assert_eq!(rebound.after, change.after);
                assert_eq!(
                    rebound
                        .preimage
                        .plan(&source, result.output(), result.generation())
                        .unwrap()
                        .after,
                    change.after
                );
                let mut invalid: serde_json::Value = serde_json::from_slice(&encoded).unwrap();
                invalid["nodes"][0]["own_marker"] = serde_json::json!(vec![0u8; 16]);
                let tampered: crate::portable::registrations::RecoveryRows =
                    serde_json::from_value(invalid).unwrap();
                assert!(tampered.bind(&source, profile, &inventory).is_err());
                let rows = change
                    .after
                    .registrations
                    .iter()
                    .filter(|row| row.object == id)
                    .collect::<Vec<_>>();
                assert_eq!(
                    rows.iter().map(|row| row.node).collect::<BTreeSet<_>>(),
                    BTreeSet::from([[2; 16], [3; 16]])
                );
                for row in rows {
                    assert_eq!(row.message, None);
                    assert!(
                        change
                            .after
                            .files
                            .iter()
                            .any(|entry| entry.registration == row.id && entry.file == body)
                    );
                }
                assert!(
                    change
                        .after
                        .registrations
                        .iter()
                        .any(|row| row.id == [10; 16] && row.message == Some(71))
                );
                assert!(
                    change
                        .after
                        .files
                        .iter()
                        .any(|entry| entry.registration == [10; 16] && entry.file == "unrelated")
                );
                assert_eq!(result.output().published_schema, source.published_schema);
                prior = change.after.clone();
            }
        }
    }

    #[test]
    fn distributed_leaf_actual_file_publication_preserves_current_node_and_registers() {
        exercise_distributed_leaf_file(false);
    }

    #[test]
    fn distributed_leaf_actual_file_publication_registers_remote_nodes() {
        exercise_distributed_leaf_file(true);
    }

    fn exercise_distributed_leaf_file(remote: bool) {
        use crate::portable::registrations as reg;
        use ibcmd_filedb::{
            Cell, ConfigRow, FileDb, Mutation, TableDefinition, Timestamp, open_for_write,
        };
        let template = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/file-infobase/empty.1CD.gz");
        let stamp = Timestamp::new(2026, 12, 4, 1, 2, 3).unwrap();
        let file_row = |name: String, bytes: Vec<u8>| ConfigRow {
            file_name: name,
            part_no: 0,
            creation: stamp,
            modified: stamp,
            attributes: 0,
            data_size: bytes.len() as u64,
            binary: bytes,
        };
        let physical = |path: &std::path::Path| {
            let mut db = FileDb::open(path).unwrap();
            let definitions = db
                .tables()
                .map(|table| TableDefinition {
                    name: table.name.clone(),
                    fields: table.fields.clone(),
                    indexes: table.indexes.clone(),
                })
                .collect::<Vec<_>>();
            let rows = definitions
                .iter()
                .filter(|table| {
                    !["CONFIG", "CONFIGSAVE", "FILES", "PARAMS"].contains(&table.name.as_str())
                })
                .map(|table| (table.name.clone(), db.rows(&table.name).unwrap()))
                .collect::<BTreeMap<_, _>>();
            (definitions, rows)
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (before, _, _) = resource_stage_with_exchange(
                profile,
                FixtureLeaf::Form,
                false,
                false,
                false,
                Some(true),
            );
            let (after, form_body, _) = resource_stage_with_exchange(
                profile,
                FixtureLeaf::Form,
                true,
                true,
                false,
                Some(true),
            );
            let mut bytes = Vec::new();
            flate2::read::GzDecoder::new(fs::File::open(&template).unwrap())
                .read_to_end(&mut bytes)
                .unwrap();
            let path = std::env::temp_dir().join(format!(
                "ibcmd-distributed-registration-{}",
                uuid::Uuid::new_v4()
            ));
            fs::create_dir(&path).unwrap();
            let _scratch = TestScratch::adopt(path.clone());
            fs::write(path.join("1Cv8.1CD"), bytes).unwrap();
            let stage = before
                .iter()
                .map(|(name, bytes)| file_row(name.clone(), bytes.clone()))
                .collect::<Vec<_>>();
            open_for_write(&path)
                .unwrap()
                .replace("CONFIGSAVE", &stage)
                .unwrap();
            crate::file_apply::apply(&path, Some(profile)).unwrap();
            let mut expected = physical(&path);
            let register = expected
                .1
                .iter()
                .filter(|(name, _)| crate::portable::registrations::is_registration_relation(name))
                .collect::<Vec<_>>();
            assert_eq!(register.len(), 2);
            assert!(register.iter().all(|(_, rows)| rows.is_empty()));
            let get = |definition: &TableDefinition, name: &str| {
                definition
                    .fields
                    .iter()
                    .position(|field| field.name.eq_ignore_ascii_case(name))
                    .unwrap()
            };
            if remote {
                let cfg = {
                    let mut session = open_for_write(&path).unwrap();
                    file::read(&mut session).unwrap().configuration
                };
                let inventory = expected
                    .0
                    .iter()
                    .map(|table| table.name.clone())
                    .collect::<Vec<_>>();
                let layout = reg::Layout::bind(&cfg, profile, &inventory)
                    .unwrap()
                    .unwrap();
                let allocated = layout.nodes.iter().find(|node| node.distributed).unwrap();
                let nodes = expected
                    .0
                    .iter()
                    .filter(|table| table.name.eq_ignore_ascii_case(&allocated.definition.name))
                    .collect::<Vec<_>>();
                let [node] = nodes.as_slice() else {
                    panic!("single generated distributed Node relation expected")
                };
                let mut rows = expected.1[&node.name].clone();
                assert_eq!(rows.len(), 1);
                for (number, reference) in [(1, [71u8; 16]), (2, [72u8; 16])] {
                    let mut row = rows[0].clone();
                    row[get(node, reg::NODE_ID)] = Cell::Binary(reference.to_vec());
                    row[get(node, reg::NODE_PREDEFINED)] = Cell::Binary(vec![0; 16]);
                    row[get(node, "_Code")] = Cell::String(format!("{number}"));
                    row[get(node, "_Description")] = Cell::String(format!("Remote{number}"));
                    rows.push(row);
                }
                open_for_write(&path)
                    .unwrap()
                    .mutate(&[Mutation::Rows {
                        table: &node.name,
                        rows: &rows,
                    }])
                    .unwrap();
                expected = physical(&path);
            }
            let (transition, _, _) = transition_packed(profile, before.clone(), after.clone());
            let cfg = {
                let mut session = open_for_write(&path).unwrap();
                file::read(&mut session).unwrap().configuration
            };
            assert_eq!(
                logical_stored_row("Config", &cfg.active, "versions").unwrap(),
                logical_stored_row("Config", &transition.active, "versions").unwrap()
            );
            let stage = transition
                .staged
                .into_iter()
                .map(|row| {
                    assert_eq!(row.part, 0);
                    file_row(row.name, row.bytes)
                })
                .collect::<Vec<_>>();
            open_for_write(&path)
                .unwrap()
                .replace("CONFIGSAVE", &stage)
                .unwrap();
            crate::file_apply::apply(&path, Some(profile))
                .unwrap_or_else(|error| panic!("{profile:?}: {error:#}"));
            if remote {
                let expected_node = expected
                    .1
                    .iter()
                    .filter(|(name, _)| name.to_ascii_lowercase().starts_with("_node"))
                    .collect::<Vec<_>>();
                let current = physical(&path);
                assert_eq!(current.0, expected.0);
                for (name, rows) in expected_node {
                    assert_eq!(&current.1[name], rows);
                }
                for (name, rows) in &expected.1 {
                    if !reg::is_registration_relation(name) {
                        assert_eq!(&current.1[name], rows);
                    }
                }
                let register = current
                    .0
                    .iter()
                    .find(|table| table.name.eq_ignore_ascii_case(reg::REGISTER))
                    .unwrap();
                let files = current
                    .0
                    .iter()
                    .find(|table| table.name.eq_ignore_ascii_case(reg::FILES))
                    .unwrap();
                let object = uuid::Uuid::parse_str(form_body.split_once('.').unwrap().0)
                    .unwrap()
                    .to_bytes_le();
                let registrations = &current.1[&register.name];
                assert_eq!(registrations.len(), 2);
                assert_eq!(current.1[&files.name].len(), 2);
                for row in registrations {
                    assert_eq!(
                        row[get(register, reg::REGISTER_OBJECT)],
                        Cell::Binary(object.to_vec())
                    );
                    assert_eq!(row[get(register, reg::REGISTER_MESSAGE)], Cell::Null);
                    let node_ref = &row[get(register, reg::REGISTER_NODE)];
                    assert!(
                        [Cell::Binary(vec![71; 16]), Cell::Binary(vec![72; 16])].contains(node_ref)
                    );
                    assert!(current.1[&files.name].iter().any(|entry| entry
                        [get(files, reg::FILE_REGISTER_ID)]
                        == row[get(register, reg::NODE_ID)]
                        && entry[get(files, reg::FILE_NAME)] == Cell::String(form_body.clone())));
                }
                let mut modified = registrations.clone();
                modified[0][get(register, reg::REGISTER_MESSAGE)] = Cell::Number("7".into());
                open_for_write(&path)
                    .unwrap()
                    .mutate(&[Mutation::Rows {
                        table: &register.name,
                        rows: &modified,
                    }])
                    .unwrap();
                // Reuse the actual applied generation; each call to the
                // synthetic transition builder assigns new version IDs.
                let mut reverse_source = after;
                let applied = {
                    let mut session = open_for_write(&path).unwrap();
                    file::read(&mut session).unwrap().configuration
                };
                reverse_source.insert(
                    "versions".into(),
                    logical_stored_row("Config", &applied.active, "versions")
                        .unwrap()
                        .unwrap(),
                );
                let (inverse, _, _) = transition_packed(profile, reverse_source, before);
                let stage = inverse
                    .staged
                    .into_iter()
                    .map(|row| {
                        assert_eq!(row.part, 0);
                        file_row(row.name, row.bytes)
                    })
                    .collect::<Vec<_>>();
                open_for_write(&path)
                    .unwrap()
                    .replace("CONFIGSAVE", &stage)
                    .unwrap();
                crate::file_apply::apply(&path, Some(profile))
                    .unwrap_or_else(|error| panic!("{profile:?} inverse: {error:#}"));
                let reverted = physical(&path);
                assert_eq!(reverted.0, current.0);
                assert_eq!(reverted.1[&register.name], current.1[&register.name]);
                assert_eq!(reverted.1[&files.name], current.1[&files.name]);
                for (name, rows) in &expected.1 {
                    if !reg::is_registration_relation(name) {
                        assert_eq!(&reverted.1[name], rows);
                    }
                }
            } else {
                assert_eq!(physical(&path), expected);
            }
            let settled = fs::read(path.join("1Cv8.1CD")).unwrap();
            crate::file_apply::apply(&path, Some(profile)).unwrap();
            assert_eq!(fs::read(path.join("1Cv8.1CD")).unwrap(), settled);
        }
    }

    #[test]
    fn retained_root_resource_descriptor_selects_its_own_publication_scope() {
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (before, body, _) = resource_stage(profile, FixtureLeaf::Module, true, true, false);
            let owner = body.split_once('.').unwrap().0.to_owned();
            let runtime = match profile {
                BootstrapProfile::Platform83 => "8.3.27.2214",
                BootstrapProfile::Platform85 => "8.5.1.1529",
            };
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../tests/fixtures/1c-fixtures/coverage/{runtime}/combined/native/CommonModules/CovHandlers.xml"));
            let xml = fs::read_to_string(path).unwrap();
            let edited = xml.replace(
                "<Comment/>",
                "<Comment>Retained resource descriptor edit</Comment>",
            );
            assert_ne!(xml, edited);
            let replacement = ibcmd_metadata_blob::pack_common_module_metadata_blob_from_xml(
                &before[&owner],
                edited.as_bytes(),
            )
            .unwrap()
            .blob;
            let mut after = before.clone();
            assert_ne!(before[&owner], replacement);
            after.insert(owner.clone(), replacement);
            let (source, added, removed) = transition_packed(profile, before, after);
            assert!(added.is_empty() && removed.is_empty());
            let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
            let names = staged
                .iter()
                .map(|row| row.name.as_str())
                .collect::<BTreeSet<_>>();
            let active = source
                .active
                .iter()
                .filter(|row| names.contains(row.name.as_str()))
                .map(|row| {
                    let row = meta(row);
                    (row.key(), row)
                })
                .collect();
            assert!(candidate(&SelectedSnapshot(&source), "synthetic", &staged, &active).unwrap());
            let bound = bind(&source, profile, &staged, &active)
                .unwrap()
                .expect("retained resource descriptor scope");
            assert!(bound.resource_lifecycle && bound.descriptors.contains(&owner));
            assert!(
                bound.added_rows.is_empty()
                    && bound.removed_rows.is_empty()
                    && bound.optional_leaf_bodies.is_empty()
            );
            assert_eq!(
                bound.registry_for_epoch(&source.params).unwrap().bytes,
                bound.old_registry
            );
        }
    }

    #[test]
    fn retained_root_module_body_binds_registry_without_structural_scope() {
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (before, body, _) = resource_stage(profile, FixtureLeaf::Module, true, true, false);
            let mut after = before.clone();
            let replacement = ibcmd_module_blob::pack_module_blob_bytes_base_free(
                b"// retained resource body edit\r\n",
                None,
            )
            .unwrap()
            .blob;
            assert_ne!(before[&body], replacement);
            after.insert(body.clone(), replacement);
            for (a, b) in [
                (before.clone(), after.clone()),
                (after.clone(), before.clone()),
            ] {
                let (source, added, removed) = transition_packed(profile, a, b);
                assert!(added.is_empty() && removed.is_empty());
                let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
                let names = staged
                    .iter()
                    .map(|row| row.name.as_str())
                    .collect::<BTreeSet<_>>();
                let active = source
                    .active
                    .iter()
                    .filter(|row| names.contains(row.name.as_str()))
                    .map(|row| {
                        let row = meta(row);
                        (row.key(), row)
                    })
                    .collect();
                assert!(
                    candidate(&SelectedSnapshot(&source), "synthetic", &staged, &active).unwrap()
                );
                let bound = bind(&source, profile, &staged, &active)
                    .unwrap()
                    .expect("retained module resource proof");
                assert!(bound.resource_lifecycle);
                assert_eq!(bound.optional_leaf_bodies, BTreeSet::from([body.clone()]));
                assert!(bound.removed_rows.is_empty() && bound.added_rows.is_empty());
                assert_eq!(
                    bound.registry_for_epoch(&source.params).unwrap().bytes,
                    bound.old_registry
                );
                assert!(
                    bound
                        .cache_rows_for_epoch(&source.params)
                        .unwrap()
                        .is_empty()
                );
                assert!(
                    !bound
                        .guard
                        .contains("retained root leaf extension preimage drifted")
                );
            }
        }
    }

    #[test]
    fn retained_style_body_composes_with_the_typed_copy_validator() {
        use crate::portable::{ChangeContext, plan_change};
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let style = style_fixture::style_stage(profile);
            let before = style.packed;
            let mut after = before.clone();
            after.insert(style.body.clone(), style.changed);
            let (mut source, added, removed) = transition_packed(profile, before, after.clone());
            assert!(added.is_empty() && removed.is_empty());
            let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
            for row in source
                .active
                .iter_mut()
                .chain(&mut source.staged)
                .chain(&mut source.params)
                .chain(&mut source.files)
            {
                row.creation = stamp.clone();
                row.modified = stamp.clone();
            }
            let context =
                ChangeContext::verified(&source, "held retained Style copy".into(), profile, false)
                    .unwrap();
            let plan = plan_change(&source, &context, &stamp).unwrap();
            assert!(plan.output().staged.is_empty() && plan.created_tables().is_empty());
            assert_eq!(plan.output().schema_storage, source.schema_storage);
            assert_eq!(
                logical_stored_row("Params", &plan.output().params, REGISTRY).unwrap(),
                logical_stored_row("Params", &source.params, REGISTRY).unwrap()
            );
            assert_eq!(
                logical_stored_row("Config", &plan.output().active, &style.body)
                    .unwrap()
                    .as_ref(),
                Some(&after[&style.body])
            );
        }
    }

    #[test]
    fn retained_common_form_body_checks_cache_preimage_without_extension_restriction() {
        use crate::{
            portable::{ChangeContext, StructuralFacts, plan_change},
            restructure::extensions::ExtensionInputs,
        };
        use ibcmd_restructure::service_cache::rows::SYNONYMS;
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (before, body, _) = resource_stage(profile, FixtureLeaf::Form, true, true, false);
            let mut after = before.clone();
            let runtime = match profile {
                BootstrapProfile::Platform83 => "8.3.27.2214",
                BootstrapProfile::Platform85 => "8.5.1.1529",
            };
            let xml = fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
                "../../tests/fixtures/1c-fixtures/coverage/{runtime}/combined/native/CommonForms/CovManagedFormTemplate/Ext/Form.xml"
            )))
            .unwrap();
            let replacement = ibcmd_metadata_blob::pack_form_body_blob_from_form_xml_base_free(
                &xml,
                Some(b"// changed form module\r\n"),
                None,
            )
            .unwrap()
            .blob;
            assert_ne!(before[&body], replacement);
            after.insert(body.clone(), replacement);
            for (a, b) in [
                (before.clone(), after.clone()),
                (after.clone(), before.clone()),
            ] {
                let expected = b[&body].clone();
                let (mut source, added, removed) = transition_packed(profile, a, b);
                assert!(added.is_empty() && removed.is_empty());
                let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
                let names = staged
                    .iter()
                    .map(|row| row.name.as_str())
                    .collect::<BTreeSet<_>>();
                let active = source
                    .active
                    .iter()
                    .filter(|row| names.contains(row.name.as_str()))
                    .map(|row| {
                        let row = meta(row);
                        (row.key(), row)
                    })
                    .collect();
                assert!(
                    candidate(&SelectedSnapshot(&source), "synthetic", &staged, &active).unwrap(),
                    "{profile:?}: form body replacement must bind the original cache"
                );
                let bound = bind(&source, profile, &staged, &active)
                    .unwrap()
                    .expect("form body proof");
                assert!(
                    bound
                        .cache_rows_for_epoch(&source.params)
                        .unwrap()
                        .is_empty()
                );
                assert_eq!(
                    bound.registry_for_epoch(&source.params).unwrap().bytes,
                    bound.old_registry
                );
                assert!(
                    !bound
                        .guard
                        .contains("retained root leaf extension preimage drifted")
                );
                let at = source
                    .params
                    .iter()
                    .position(|row| row.name == HELP_PROPS)
                    .unwrap();
                let mut invalid = source.clone();
                invalid.params[at].bytes = deflate(b"invalid HelpProps").unwrap();
                invalid.params[at].data_size = invalid.params[at].bytes.len() as u64;
                assert!(bind(&invalid, profile, &staged, &active).is_err());

                let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
                for row in source
                    .active
                    .iter_mut()
                    .chain(&mut source.staged)
                    .chain(&mut source.params)
                    .chain(&mut source.files)
                {
                    row.creation = stamp.clone();
                    row.modified = stamp.clone();
                }
                let context = |source: &ConfigurationSnapshot| {
                    let binding = "settled-extension body replacement".to_owned();
                    let facts = StructuralFacts::verified(
                        source,
                        binding.clone(),
                        BTreeSet::new(),
                        ExtensionInputs {
                            registered: 1,
                            adoptions_read: true,
                            ..Default::default()
                        },
                    )
                    .unwrap();
                    ChangeContext::verified(source, binding, profile, false)
                        .unwrap()
                        .with_structural_facts(source, facts)
                        .unwrap()
                };
                let plan = plan_change(&source, &context(&source), &stamp).unwrap();
                assert!(plan.created_tables().is_empty() && plan.output().staged.is_empty());
                assert_eq!(plan.output().schema_storage, source.schema_storage);
                assert_eq!(
                    logical_stored_row("Config", &plan.output().active, &body).unwrap(),
                    Some(expected)
                );
                for key in [REGISTRY, HELP_PROPS, SYNONYMS] {
                    assert_eq!(
                        logical_stored_row("Params", &plan.output().params, key).unwrap(),
                        logical_stored_row("Params", &source.params, key).unwrap()
                    );
                }
                source.params[at].bytes = deflate(b"invalid HelpProps").unwrap();
                source.params[at].data_size = source.params[at].bytes.len() as u64;
                assert!(plan_change(&source, &context(&source), &stamp).is_err());
            }
        }
    }

    fn report_schema_stage(
        profile: BootstrapProfile,
        member: bool,
    ) -> (BTreeMap<String, Vec<u8>>, String, String) {
        use ibcmd_compiler::compiler::bodies::template::{
            TemplateKind, TemplateSource, compile_evidenced_template,
        };
        use ibcmd_metadata_model::metadata_model::root;
        let (runtime, dialect, empty) = match profile {
            BootstrapProfile::Platform83 => ("8.3.27.2214", "2.20", "empty-xml-8.3.27"),
            BootstrapProfile::Platform85 => ("8.5.1.1529", "2.21", "empty-xml-8.5.1"),
        };
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        let scaffold = fixtures.join("file-infobase").join(empty);
        let public = fixtures.join(format!("1c-fixtures/coverage/{runtime}"));
        let anchor = PathBuf::from("existing-report-schema");
        let root_xml = fs::read_to_string(scaffold.join("Configuration.xml"))
            .unwrap()
            .replace(
                "</ChildObjects>",
                "<Catalog>CovTemplate</Catalog><Report>CovTemplate</Report></ChildObjects>",
            );
        let mut report_xml =
            fs::read_to_string(public.join("combined/native/Reports/CovTemplate.xml")).unwrap();
        let template_xml = fs::read_to_string(
            public.join("combined/native/CommonTemplates/CovEnglishComposition.xml"),
        )
        .unwrap()
        .replace("<CommonTemplate ", "<Template ")
        .replace("</CommonTemplate>", "</Template>")
        .replace(
            "<Name>CovEnglishComposition</Name>",
            "<Name>MainSchema</Name>",
        );
        let report =
            ibcmd_metadata_blob::parse_simple_metadata_xml_properties(report_xml.as_bytes())
                .unwrap()
                .uuid;
        let template =
            ibcmd_metadata_blob::parse_simple_metadata_xml_properties(template_xml.as_bytes())
                .unwrap()
                .uuid;
        let body = format!("{template}.0");
        if member {
            report_xml=report_xml.replace("<ChildObjects/>", "<ChildObjects><Template>MainSchema</Template></ChildObjects>").replace("<MainDataCompositionSchema/>", "<MainDataCompositionSchema>Report.CovTemplate.Template.MainSchema</MainDataCompositionSchema>");
        }
        let mut files = vec![
            (
                anchor.join("Configuration.xml"),
                Arc::new(root_xml.as_bytes().to_vec()),
            ),
            (
                anchor.join("Languages/Русский.xml"),
                Arc::new(fs::read(scaffold.join("Languages/Русский.xml")).unwrap()),
            ),
            (
                anchor.join("Catalogs/CovTemplate.xml"),
                Arc::new(
                    fs::read(public.join("combined/native/Catalogs/CovTemplate.xml")).unwrap(),
                ),
            ),
            (
                anchor.join("Reports/CovTemplate.xml"),
                Arc::new(report_xml.into_bytes()),
            ),
        ];
        if member {
            files.push((
                anchor.join("Reports/CovTemplate/Templates/MainSchema.xml"),
                Arc::new(template_xml.into_bytes()),
            ));
        }
        let compiler = DescriptorContext::with_files(&anchor, dialect, &files).unwrap();
        let facts = root::configuration_facts(root_xml.as_bytes()).unwrap();
        let mut packed = BTreeMap::from([
            ("root".into(), deflate(&root::root_row(&facts)).unwrap()),
            (
                "version".into(),
                deflate(&root::version_row(&facts).unwrap()).unwrap(),
            ),
        ]);
        for entry in compiler.index.objects.values() {
            let xml = &files
                .iter()
                .find(|(path, _)| path == &entry.path)
                .unwrap()
                .1;
            packed.insert(
                entry.uuid.clone(),
                deflate(&compile_descriptor(&entry.kind, &entry.path, xml, &compiler).unwrap())
                    .unwrap(),
            );
        }
        if member {
            let schema = fs::read(
                public
                    .join("combined/native/CommonTemplates/CovEnglishComposition/Ext/Template.xml"),
            )
            .unwrap();
            packed.insert(
                body.clone(),
                compile_evidenced_template(
                    TemplateKind::DataCompositionSchema,
                    TemplateSource::Bytes(&schema),
                )
                .unwrap(),
            );
        }
        let names = packed.keys().cloned().collect::<Vec<_>>();
        packed.insert(
            "versions".into(),
            deflate(&root::versions_row(&names, || {
                uuid::Uuid::new_v4().to_string()
            }))
            .unwrap(),
        );
        (packed, template, report)
    }

    #[test]
    fn report_schema_membership_binds_sql_and_portable_service_effects() {
        use crate::{
            portable::{ChangeContext, StructuralFacts, plan_change},
            restructure::extensions::ExtensionInputs,
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            for add in [true, false] {
                let (a, _, _) = report_schema_stage(profile, !add);
                let (b, template, report) = report_schema_stage(profile, add);
                let expectation = first_packed(profile, b.clone());
                let (mut source, added, removed) = transition_packed(profile, a, b);
                let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
                let names = staged
                    .iter()
                    .map(|row| row.name.as_str())
                    .collect::<BTreeSet<_>>();
                let active = source
                    .active
                    .iter()
                    .filter(|row| names.contains(row.name.as_str()))
                    .map(|row| {
                        let meta = meta(row);
                        (meta.key(), meta)
                    })
                    .collect();
                let proof = bind(&source, profile, &staged, &active)
                    .unwrap_or_else(|err| panic!("{profile:?}/{add}: {err:#}"))
                    .expect("owned report schema plan");
                assert!(
                    proof.resource_lifecycle
                        && !proof.role_lifecycle
                        && proof.descriptors.contains(&report)
                );
                assert_eq!(proof.added_rows, added);
                assert_eq!(
                    proof.removed_rows.iter().cloned().collect::<BTreeSet<_>>(),
                    removed
                );
                assert_eq!(
                    proof.new_leaf_kinds.get(&template).copied(),
                    add.then_some("Template")
                );
                let expected = |name| {
                    inflate_complete_row(
                        &logical_stored_row("Params", &expectation.params, name)
                            .unwrap()
                            .unwrap(),
                    )
                    .unwrap()
                };
                assert_eq!(
                    inflate_complete_row(&proof.registry.bytes).unwrap(),
                    expected(REGISTRY)
                );
                let help = proof.owned_help_for_epoch(&source.params).unwrap().unwrap();
                assert_eq!(
                    inflate_complete_row(&help.bytes).unwrap(),
                    expected(HELP_PROPS)
                );
                let mut stale = source.params.clone();
                stale
                    .iter_mut()
                    .find(|r| r.name.eq_ignore_ascii_case(HELP_PROPS))
                    .unwrap()
                    .bytes[0] ^= 1;
                assert!(proof.owned_help_for_epoch(&stale).is_err());
                let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
                for row in source
                    .active
                    .iter_mut()
                    .chain(&mut source.staged)
                    .chain(&mut source.params)
                    .chain(&mut source.files)
                {
                    row.creation = stamp.clone();
                    row.modified = stamp.clone();
                }
                let binding = "synthetic retained Report schema facts".to_owned();
                let context = ChangeContext::verified(&source, binding.clone(), profile, false)
                    .unwrap()
                    .with_configuration_registration_absent(true);
                let facts = StructuralFacts::verified(
                    &source,
                    binding,
                    BTreeSet::new(),
                    ExtensionInputs {
                        adoptions_read: true,
                        ..Default::default()
                    },
                )
                .unwrap();
                let context = context.with_structural_facts(&source, facts).unwrap();
                let applied = plan_change(&source, &context, &stamp).unwrap();
                assert!(applied.output().staged.is_empty() && applied.created_tables().is_empty());
                assert_eq!(applied.output().schema_storage, source.schema_storage);
                for name in [REGISTRY, HELP_PROPS] {
                    assert_eq!(
                        inflate_complete_row(
                            &logical_stored_row("Params", &applied.output().params, name)
                                .unwrap()
                                .unwrap()
                        )
                        .unwrap(),
                        expected(name)
                    );
                }
            }
        }
    }

    type PhysicalTemplateStage = (BTreeMap<String, Vec<u8>>, Vec<(String, String)>);

    struct SelectedSnapshot<'a>(&'a ConfigurationSnapshot);

    impl SqlClient for SelectedSnapshot<'_> {
        fn dbms(&self) -> crate::sql::Dbms {
            crate::sql::Dbms::SqlServer
        }
        fn max_connections(&self) -> usize {
            1
        }
        fn run_script(&self, _: &str, _: crate::sql::ScriptVariables) -> Result<()> {
            unreachable!("routing only reads")
        }
        fn execute(&self, _: &str, _: &[crate::sql::SqlParam<'_>]) -> Result<u64> {
            unreachable!("routing only reads")
        }
        fn read_rows(
            &self,
            query: &str,
            _: &[crate::sql::SqlParam<'_>],
            each: &mut dyn FnMut(crate::sql::SqlRow) -> Result<()>,
        ) -> Result<()> {
            use crate::sql::{SqlRow, SqlValue};
            let rows = if query.contains(".dbo.ConfigSave WHERE ") {
                &self.0.staged
            } else if query.contains(".dbo.Config WHERE ") {
                &self.0.active
            } else {
                panic!("unexpected routing query: {query}")
            };
            for row in rows
                .iter()
                .filter(|row| query.contains(&format!("N'{}'", row.name)))
            {
                let stamp = |value: &StoredTimestamp| match value {
                    StoredTimestamp::SqlServer(s) => SqlValue::Text(s.clone()),
                    _ => unreachable!("SQL Server fixture clock"),
                };
                each(SqlRow {
                    result_set: 0,
                    values: vec![
                        SqlValue::Text(row.name.clone()),
                        SqlValue::Int(i64::from(row.part)),
                        stamp(&row.creation),
                        stamp(&row.modified),
                        SqlValue::Int(i64::from(row.attributes)),
                        SqlValue::Int(row.data_size.try_into().unwrap()),
                        SqlValue::Binary(row.bytes.clone()),
                        SqlValue::Int(row.bytes.len().try_into().unwrap()),
                    ],
                })?;
            }
            Ok(())
        }
        fn query_json(&self, _: &str) -> Result<Option<String>> {
            unreachable!("named row reads only")
        }
        fn write_rows(
            &self,
            _: &str,
            _: &[&str],
            _: &[Vec<crate::sql::SqlParam<'_>>],
        ) -> Result<u64> {
            unreachable!("routing only reads")
        }
    }

    fn physical_template_stage(profile: BootstrapProfile, state: usize) -> PhysicalTemplateStage {
        physical_template_stage_for(profile, state, false)
    }

    fn physical_template_stage_for(
        profile: BootstrapProfile,
        state: usize,
        wide: bool,
    ) -> PhysicalTemplateStage {
        physical_template_stage_with_distribution(profile, state, wide, false)
    }

    fn physical_template_stage_with_distribution(
        profile: BootstrapProfile,
        state: usize,
        wide: bool,
        distributed: bool,
    ) -> PhysicalTemplateStage {
        use ibcmd_compiler::compiler::bodies::template::{
            TemplateKind, TemplateSource, compile_evidenced_template,
        };
        use ibcmd_metadata_model::metadata_model::root;
        let (runtime, dialect, empty) = match profile {
            BootstrapProfile::Platform83 => ("8.3.27.2214", "2.20", "empty-xml-8.3.27"),
            BootstrapProfile::Platform85 => ("8.5.1.1529", "2.21", "empty-xml-8.5.1"),
        };
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        let scaffold = fixtures.join("file-infobase").join(empty);
        let public = fixtures.join(format!("1c-fixtures/coverage/{runtime}/combined/native"));
        let anchor = PathBuf::from("physical-owned-template-membership");
        let mut owners = vec![
            (
                "Catalogs",
                "Catalog",
                "CovTemplate",
                "OwnedText",
                TemplateKind::TextDocument,
                b"\xef\xbb\xbfOwned text\r\n".as_slice(),
            ),
            (
                "Documents",
                "Document",
                "CovTemplate",
                "OwnedBinary",
                TemplateKind::BinaryData,
                b"\x00\xff\x01".as_slice(),
            ),
        ];
        if wide {
            for (folder, family, owner) in [
                ("Enums", "Enum", "CovTemplate"),
                ("ExchangePlans", "ExchangePlan", "CovTemplate"),
                (
                    "ChartsOfCharacteristicTypes",
                    "ChartOfCharacteristicTypes",
                    "CovTemplate",
                ),
                ("ChartsOfAccounts", "ChartOfAccounts", "CovTemplate"),
                (
                    "ChartsOfCalculationTypes",
                    "ChartOfCalculationTypes",
                    "CovCalculationTypes",
                ),
                ("BusinessProcesses", "BusinessProcess", "CovTemplate"),
                ("Tasks", "Task", "CovTask"),
            ] {
                owners.push((
                    folder,
                    family,
                    owner,
                    "OwnedWide",
                    TemplateKind::TextDocument,
                    b"\xef\xbb\xbfWide owner\r\n".as_slice(),
                ));
            }
        }
        let declarations = owners
            .iter()
            .map(|(_, kind, name, ..)| format!("<{kind}>{name}</{kind}>"))
            .collect::<String>();
        let config = fs::read_to_string(scaffold.join("Configuration.xml"))
            .unwrap()
            .replace("</ChildObjects>", &(declarations + "</ChildObjects>"));
        let mut files = vec![
            (
                anchor.join("Configuration.xml"),
                Arc::new(config.as_bytes().to_vec()),
            ),
            (
                anchor.join("Languages/Русский.xml"),
                Arc::new(fs::read(scaffold.join("Languages/Русский.xml")).unwrap()),
            ),
        ];
        let facts = root::configuration_facts(config.as_bytes()).unwrap();
        let mut packed = BTreeMap::from([
            ("root".into(), deflate(&root::root_row(&facts)).unwrap()),
            (
                "version".into(),
                deflate(&root::version_row(&facts).unwrap()).unwrap(),
            ),
        ]);
        let mut members = Vec::new();
        for (i, (folder, _, owner_name, name, kind, bytes)) in owners.into_iter().enumerate() {
            let owner_path = format!("{folder}/{owner_name}.xml");
            let mut owner_xml = fs::read_to_string(public.join(&owner_path)).unwrap();
            if distributed && folder == "ExchangePlans" {
                let changed = owner_xml.replace(
                    "<DistributedInfoBase>false</DistributedInfoBase>",
                    "<DistributedInfoBase>true</DistributedInfoBase>",
                );
                assert_ne!(changed, owner_xml);
                owner_xml = changed;
            }
            let donor = format!("CovTemplateType_{}", kind.as_str());
            let mut xml = fs::read_to_string(public.join(format!("CommonTemplates/{donor}.xml")))
                .unwrap()
                .replace("<CommonTemplate ", "<Template ")
                .replace("</CommonTemplate>", "</Template>")
                .replace(
                    &format!("<Name>{donor}</Name>"),
                    &format!("<Name>{name}</Name>"),
                );
            let donor_id =
                ibcmd_metadata_blob::parse_simple_metadata_xml_properties(xml.as_bytes())
                    .unwrap()
                    .uuid;
            let id = uuid::Uuid::from_u128(0x8178_0000_0000_4000_8000_0000_0000_0000 + i as u128)
                .to_string();
            xml = xml.replace(&donor_id, &id);
            let owner =
                ibcmd_metadata_blob::parse_simple_metadata_xml_properties(owner_xml.as_bytes())
                    .unwrap()
                    .uuid;
            if state != 0 {
                let member = format!("<Template>{name}</Template>");
                if let Some(at) = owner_xml.rfind("</ChildObjects>") {
                    owner_xml.insert_str(at, &member);
                } else {
                    let at = owner_xml
                        .rfind("<ChildObjects/>")
                        .expect("complete owner collection");
                    owner_xml.replace_range(
                        at..at + "<ChildObjects/>".len(),
                        &format!("<ChildObjects>{member}</ChildObjects>"),
                    );
                }
                files.push((
                    anchor.join(format!("{folder}/{owner_name}/Templates/{name}.xml")),
                    Arc::new(xml.into_bytes()),
                ));
            }
            if state >= 2 {
                let body = if state == 3 {
                    match kind {
                        TemplateKind::BinaryData => b"\xab\x00\xcd".as_slice(),
                        _ => b"\xef\xbb\xbfReplacement template\r\n".as_slice(),
                    }
                } else {
                    bytes
                };
                packed.insert(
                    format!("{id}.0"),
                    compile_evidenced_template(kind, TemplateSource::Bytes(body)).unwrap(),
                );
            }
            files.push((anchor.join(owner_path), Arc::new(owner_xml.into_bytes())));
            members.push((owner, id));
        }
        let compiler = DescriptorContext::with_files(&anchor, dialect, &files).unwrap();
        for entry in compiler.index.objects.values() {
            let xml = &files
                .iter()
                .find(|(path, _)| path == &entry.path)
                .unwrap()
                .1;
            packed.insert(
                entry.uuid.clone(),
                deflate(&compile_descriptor(&entry.kind, &entry.path, xml, &compiler).unwrap())
                    .unwrap(),
            );
        }
        let names = packed.keys().cloned().collect::<Vec<_>>();
        packed.insert(
            "versions".into(),
            deflate(&root::versions_row(&names, || {
                uuid::Uuid::new_v4().to_string()
            }))
            .unwrap(),
        );
        (packed, members)
    }

    #[test]
    fn physical_owned_template_membership_binds_sql_and_portable_service_effects() {
        exercise_physical_owned_template_membership(false);
    }

    fn owned_form_stage(profile: BootstrapProfile, state: usize) -> BTreeMap<String, Vec<u8>> {
        owned_form_stage_for(profile, state, false)
    }

    fn owned_form_stage_for(
        profile: BootstrapProfile,
        state: usize,
        nonpersistent: bool,
    ) -> BTreeMap<String, Vec<u8>> {
        owned_form_stage_for_cohort(profile, state, nonpersistent, false)
    }

    fn owned_form_stage_for_cohort(
        profile: BootstrapProfile,
        state: usize,
        nonpersistent: bool,
        process_task: bool,
    ) -> BTreeMap<String, Vec<u8>> {
        owned_form_stage_for_selected_process_owner(
            profile,
            state,
            nonpersistent,
            process_task,
            "Task",
        )
    }

    fn owned_form_stage_for_selected_process_owner(
        profile: BootstrapProfile,
        state: usize,
        nonpersistent: bool,
        process_task: bool,
        selected_process_owner: &str,
    ) -> BTreeMap<String, Vec<u8>> {
        owned_form_stage_for_selected_process_owner_roles(
            profile,
            state,
            nonpersistent,
            process_task,
            selected_process_owner,
            false,
        )
    }

    fn owned_form_stage_for_selected_process_owner_roles(
        profile: BootstrapProfile,
        state: usize,
        nonpersistent: bool,
        process_task: bool,
        selected_process_owner: &str,
        process_roles: bool,
    ) -> BTreeMap<String, Vec<u8>> {
        use ibcmd_metadata_model::metadata_model::root;
        let (runtime, dialect, empty) = match profile {
            BootstrapProfile::Platform83 => ("8.3.27.2214", "2.20", "empty-xml-8.3.27"),
            BootstrapProfile::Platform85 => ("8.5.1.1529", "2.21", "empty-xml-8.5.1"),
        };
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        let scaffold = fixtures.join("file-infobase").join(empty);
        let public = fixtures.join(format!("1c-fixtures/coverage/{runtime}/combined/native"));
        let anchor = PathBuf::from("owned-form-lifecycle");
        let declarations = if process_task {
            "<BusinessProcess>CovTemplate</BusinessProcess><Task>CovTask</Task></ChildObjects>"
        } else if nonpersistent {
            "<Report>CovTemplate</Report><DataProcessor>CovTemplate</DataProcessor><DefinedType>CovTemplate</DefinedType></ChildObjects>"
        } else {
            "<Catalog>CovTemplate</Catalog><Document>CovTemplate</Document></ChildObjects>"
        };
        let config = fs::read_to_string(scaffold.join("Configuration.xml"))
            .unwrap()
            .replace("</ChildObjects>", declarations);
        let mut files = vec![
            (
                anchor.join("Configuration.xml"),
                Arc::new(config.as_bytes().to_vec()),
            ),
            (
                anchor.join("Languages/Русский.xml"),
                Arc::new(fs::read(scaffold.join("Languages/Русский.xml")).unwrap()),
            ),
        ];
        if nonpersistent {
            files.push((
                anchor.join("DefinedTypes/CovTemplate.xml"),
                Arc::new(fs::read(public.join("DefinedTypes/CovTemplate.xml")).unwrap()),
            ));
        }
        let facts = root::configuration_facts(config.as_bytes()).unwrap();
        let mut packed = BTreeMap::from([
            ("root".into(), deflate(&root::root_row(&facts)).unwrap()),
            (
                "version".into(),
                deflate(&root::version_row(&facts).unwrap()).unwrap(),
            ),
        ]);
        let donor = fs::read_to_string(
            public.join("Catalogs/CovObservedOwner/Forms/CovOwnedScalarButtonCheck_true.xml"),
        )
        .unwrap();
        let owners = if process_task {
            [
                ("BusinessProcesses", "BusinessProcess", "CovTemplate"),
                ("Tasks", "Task", "CovTask"),
            ]
        } else if nonpersistent {
            [
                ("Reports", "Report", "CovTemplate"),
                ("DataProcessors", "DataProcessor", "CovTemplate"),
            ]
        } else {
            [
                ("Catalogs", "Catalog", "CovTemplate"),
                ("Documents", "Document", "CovTemplate"),
            ]
        };
        for (i, (folder, family, owner_name)) in owners.into_iter().enumerate() {
            let path = format!("{folder}/{owner_name}.xml");
            let mut owner = fs::read_to_string(public.join(&path)).unwrap();
            if state != 0 && (!process_task || family == selected_process_owner) {
                let id =
                    uuid::Uuid::from_u128(0x817a_f100_0000_4000_8000_0000_0000_0000 + i as u128)
                        .to_string();
                let name = "OwnedForm";
                let default = if nonpersistent && state == 2 && family == "Report" {
                    "DefaultSettingsForm"
                } else if nonpersistent && state == 2 {
                    "AuxiliaryForm"
                } else if nonpersistent {
                    "DefaultForm"
                } else if process_task && process_roles && state == 5 {
                    "AuxiliaryChoiceForm"
                } else if process_task && process_roles && state == 6 {
                    "DefaultListForm"
                } else if process_task && process_roles && state == 7 {
                    "AuxiliaryListForm"
                } else if process_task && process_roles && state == 8 {
                    "AuxiliaryObjectForm"
                } else if state == 2 {
                    "DefaultChoiceForm"
                } else {
                    "DefaultObjectForm"
                };
                owner = owner.replace(
                    "<ChildObjects/>",
                    &format!("<ChildObjects><Form>{name}</Form></ChildObjects>"),
                );
                if !process_task || process_roles {
                    owner = owner.replace(
                        &format!("<{default}/>"),
                        &format!("<{default}>{family}.{owner_name}.Form.{name}</{default}>"),
                    );
                }
                let mut xml = donor
                    .replace("0bea80ba-0214-5714-8e41-451e8bbd69ea", &id)
                    .replace("CovOwnedScalarButtonCheck_true", name);
                if nonpersistent {
                    let presentation = if state == 2 {
                        "<ExtendedPresentation><v8:item><v8:lang>ru</v8:lang><v8:content>Form presentation</v8:content></v8:item></ExtendedPresentation>"
                    } else {
                        "<ExtendedPresentation/>"
                    };
                    xml = xml.replace("</Properties>", &format!("{presentation}</Properties>"));
                    if profile == BootstrapProfile::Platform85 && family == "Report" && state == 2 {
                        owner = owner.replace(
                            "<AuxiliaryVariantForm/>",
                            &format!("<AuxiliaryVariantForm>{family}.CovTemplate.Form.{name}</AuxiliaryVariantForm>"),
                        );
                    }
                }
                if state == 2 {
                    xml = xml
                        .replace(
                            "<IncludeHelpInContents>false",
                            "<IncludeHelpInContents>true",
                        )
                        .replace(
                            "<v8:content>DeepForm</v8:content>",
                            "<v8:content>Edited</v8:content>",
                        );
                }
                files.push((
                    anchor.join(format!("{folder}/{owner_name}/Forms/{name}.xml")),
                    Arc::new(xml.into_bytes()),
                ));
                if state != 4 {
                    let body = format!(
                        r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="{dialect}"/>"#
                    );
                    let module = (state == 3).then_some(
                        b"\xef\xbb\xbfProcedure OwnedFormChange()\r\nEndProcedure\r\n".as_slice(),
                    );
                    let body = ibcmd_metadata_blob::pack_form_body_blob_from_form_xml_base_free(
                        body.as_bytes(),
                        module,
                        None,
                    )
                    .unwrap()
                    .blob;
                    packed.insert(format!("{id}.0"), body);
                }
            }
            if nonpersistent {
                // The generated alias member is retained byte-for-byte in
                // every stage; its type-use HelpProps field must be derived,
                // not treated as an opaque tail on the owner property.
                let member_id =
                    uuid::Uuid::from_u128(0x817a_f200_0000_4000_8000_0000_0000_0000 + i as u128);
                let attribute = format!(
                    r#"<Attribute uuid="{member_id}"><Properties><Name>OwnText</Name><Synonym/><Comment/><Type><v8:Type>cfg:DefinedType.CovTemplate</v8:Type></Type><PasswordMode>false</PasswordMode><Format/><EditFormat/><ToolTip/><MarkNegatives>false</MarkNegatives><Mask/><MultiLine>false</MultiLine><ExtendedEdit>false</ExtendedEdit><MinValue xsi:nil="true"/><MaxValue xsi:nil="true"/><FillChecking>DontCheck</FillChecking><ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems><ChoiceParameterLinks/><ChoiceParameters/><QuickChoice>Auto</QuickChoice><CreateOnInput>Auto</CreateOnInput><ChoiceForm/><LinkByType/><ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput></Properties></Attribute>"#
                );
                owner = owner
                    .replace("<ChildObjects/>", "<ChildObjects></ChildObjects>")
                    .replace("</ChildObjects>", &format!("{attribute}</ChildObjects>"));
            }
            files.push((anchor.join(path), Arc::new(owner.into_bytes())));
        }
        let compiler = DescriptorContext::with_files(&anchor, dialect, &files).unwrap();
        for entry in compiler.index.objects.values() {
            let xml = &files
                .iter()
                .find(|(path, _)| path == &entry.path)
                .unwrap()
                .1;
            let mut plain = compile_descriptor(&entry.kind, &entry.path, xml, &compiler).unwrap();
            if process_task && entry.kind == "Task" {
                use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};
                use ibcmd_restructure::schema::business_task_layout::TASK_RESERVED_UUID_SLOTS;
                let mut tree = parse_row_strict(&plain).unwrap();
                let [_, owner, ..] = tree.as_list_mut().unwrap().as_mut_slice() else {
                    panic!("Task envelope")
                };
                for (i, slot) in TASK_RESERVED_UUID_SLOTS.into_iter().enumerate() {
                    owner.as_list_mut().unwrap()[slot] = Brace::atom(
                        uuid::Uuid::from_u128(
                            0x817a_f300_0000_4000_8000_0000_0000_0000 + i as u128,
                        )
                        .to_string(),
                    );
                }
                plain = serialize_row(&tree);
            }
            packed.insert(entry.uuid.clone(), deflate(&plain).unwrap());
        }
        let names = packed.keys().cloned().collect::<Vec<_>>();
        packed.insert(
            "versions".into(),
            deflate(&root::versions_row(&names, || {
                uuid::Uuid::new_v4().to_string()
            }))
            .unwrap(),
        );
        packed
    }

    #[test]
    fn owned_managed_form_binds_sql_and_portable_service_effects() {
        exercise_owned_managed_form(|profile, state| {
            owned_form_stage_for_cohort(profile, state, false, false)
        });
    }

    #[test]
    fn owned_nonpersistent_managed_form_binds_sql_and_portable_service_effects() {
        exercise_owned_managed_form(|profile, state| {
            owned_form_stage_for_cohort(profile, state, true, false)
        });
    }

    #[test]
    fn owned_process_task_managed_form_binds_sql_and_portable_service_effects() {
        exercise_owned_managed_form(|profile, state| {
            owned_form_stage_for_cohort(profile, state, false, true)
        });
    }

    #[test]
    fn owned_businessprocess_managed_form_binds_initial_and_existing_sql_plans() {
        exercise_owned_managed_form(|profile, state| {
            owned_form_stage_for_selected_process_owner(
                profile,
                state,
                false,
                true,
                "BusinessProcess",
            )
        });
    }

    #[test]
    fn owned_process_task_managed_forms_bind_standard_reference_roles() {
        for kind in ["Task", "BusinessProcess"] {
            exercise_owned_managed_form_transitions(
                |profile, state| {
                    owned_form_stage_for_selected_process_owner_roles(
                        profile, state, false, true, kind, true,
                    )
                },
                &[
                    (0, 1),
                    (1, 0),
                    (1, 2),
                    (2, 1),
                    (1, 3),
                    (3, 1),
                    (1, 4),
                    (1, 5),
                    (5, 6),
                    (6, 7),
                    (7, 8),
                    (8, 1),
                ],
            );
        }
    }

    #[test]
    fn owned_retained_form_role_composes_with_exact_help_asset() {
        use ibcmd_restructure::{
            brace::Brace,
            configuration_service::parse_versions_plain,
            service_cache::{HELP_PAGE_UUID, HELP_REFERENCE_PROPERTY, rows::SYNONYMS},
        };
        use ibcmd_restructure_engine::restructure::{
            bootstrap::{ExistingOwnedFormsInput, project_existing_owned_forms},
            caches::help_props::HelpProps,
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let id = uuid::Uuid::from_u128(0x817af600_0000_4000_8000_000000000000).to_string();
            let help_name = format!("{id}.1");
            let page = ibcmd_metadata_blob::pack_help_blob_from_parts(
                &[(
                    "ru".into(),
                    b"<html><body>Retained generated help</body></html>".to_vec(),
                )],
                &[],
            )
            .unwrap()
            .blob;
            let owners = [("SettingsStorages", "SettingsStorage", "CovTemplate")];
            let build = |role: &str| {
                reference_form_stage_with_measured_role(profile, 1, false, &owners, &[], &[role])
            };
            let mut before = build("DefaultLoadForm");
            let mut after = build("DefaultSaveForm");
            let prior = first_packed(profile, before.clone());
            let expected = first_packed(profile, after.clone());
            let generation =
                uuid::Uuid::from_u128(0x817af600_0000_4000_8000_000000000099).to_string();
            let attach = |stage: &mut BTreeMap<String, Vec<u8>>, body: Vec<u8>, stamp: &str| {
                let mut versions =
                    parse_versions_plain(&inflate_complete_row(&stage["versions"]).unwrap())
                        .unwrap();
                versions.entries.insert(help_name.clone(), stamp.into());
                let names = versions.entries.keys().cloned().collect::<Vec<_>>();
                let mut ids =
                    std::iter::once(versions.generation).chain(versions.entries.into_values());
                stage.insert(
                    "versions".into(),
                    deflate(&crate::metadata_model::root::versions_row(&names, || {
                        ids.next().unwrap()
                    }))
                    .unwrap(),
                );
                stage.insert(help_name.clone(), body);
            };
            attach(&mut before, page.clone(), &generation);
            attach(&mut after, page.clone(), &generation);
            let service = |base: &ConfigurationSnapshot, name| {
                logical_stored_row("Params", &base.params, name)
                    .unwrap()
                    .unwrap()
            };
            let pointer = (
                HELP_REFERENCE_PROPERTY.to_owned(),
                Brace::list(vec![
                    Brace::str("S"),
                    Brace::str(format!(
                        "v8config://v8cfgHelp/mdobject/id{id}/{HELP_PAGE_UUID}"
                    )),
                ]),
            );
            let with_help = |base: &ConfigurationSnapshot| {
                let mut help =
                    HelpProps::parse(&inflate_complete_row(&service(base, HELP_PROPS)).unwrap())
                        .unwrap();
                help.entries
                    .iter_mut()
                    .find(|entry| entry.key == id)
                    .unwrap()
                    .props
                    .insert(0, pointer.clone());
                deflate(&help.render()).unwrap()
            };
            let registry = service(&prior, REGISTRY);
            let synonyms = service(&prior, SYNONYMS);
            let help = with_help(&prior);
            let project = |old: &BTreeMap<String, Vec<u8>>,
                           next: &BTreeMap<String, Vec<u8>>,
                           cache: &[u8]| {
                project_existing_owned_forms(&ExistingOwnedFormsInput {
                    before: old,
                    effective: next,
                    registry: &registry,
                    help_props: cache,
                    synonyms: &synonyms,
                    profile,
                })
            };
            let result = project(&before, &after, &help).unwrap();
            assert!(result.added_rows.is_empty() && result.removed_rows.is_empty());
            assert_eq!(
                inflate_complete_row(
                    &result
                        .caches
                        .iter()
                        .find(|row| row.name == HELP_PROPS)
                        .unwrap()
                        .bytes
                )
                .unwrap(),
                inflate_complete_row(&with_help(&expected)).unwrap()
            );
            assert!(project(&before, &after, &service(&prior, HELP_PROPS)).is_err());
            let mut stale = HelpProps::parse(&inflate_complete_row(&help).unwrap()).unwrap();
            stale
                .entries
                .iter_mut()
                .find(|entry| entry.key == id)
                .unwrap()
                .props[0]
                .1 = Brace::list(vec![Brace::str("S"), Brace::str("wrong-help-pointer")]);
            assert!(project(&before, &after, &deflate(&stale.render()).unwrap()).is_err());
            let mut unassigned =
                reference_form_stage_with_measured_role(profile, 1, false, &owners, &[], &[]);
            attach(&mut unassigned, page.clone(), &generation);
            let removed_role = project(&before, &unassigned, &help).unwrap();
            let only = removed_role
                .caches
                .iter()
                .find(|row| row.name == HELP_PROPS)
                .unwrap();
            let actual = HelpProps::parse(&inflate_complete_row(&only.bytes).unwrap()).unwrap();
            assert_eq!(
                actual
                    .entries
                    .iter()
                    .find(|entry| entry.key == id)
                    .unwrap()
                    .props,
                vec![pointer.clone()]
            );
            let restored = project(&unassigned, &before, &only.bytes).unwrap();
            assert_eq!(
                inflate_complete_row(
                    &restored
                        .caches
                        .iter()
                        .find(|row| row.name == HELP_PROPS)
                        .unwrap()
                        .bytes
                )
                .unwrap(),
                inflate_complete_row(&help).unwrap()
            );
            let mut dirty = after.clone();
            let other = ibcmd_metadata_blob::pack_help_blob_from_parts(
                &[("ru".into(), b"<html>Changed</html>".to_vec())],
                &[],
            )
            .unwrap()
            .blob;
            attach(&mut dirty, other, &generation);
            assert!(project(&before, &dirty, &help).is_err());
            let mut fresh = after.clone();
            attach(&mut fresh, page.clone(), &uuid::Uuid::new_v4().to_string());
            assert!(project(&before, &fresh, &help).is_err());
            assert!(project(&before, &build("DefaultSaveForm"), &help).is_err());
            let mut missing = before.clone();
            let mut next = after.clone();
            let english = ibcmd_metadata_blob::pack_help_blob_from_parts(
                &[("en".into(), b"<html>Other language</html>".to_vec())],
                &[],
            )
            .unwrap()
            .blob;
            attach(&mut missing, english.clone(), &generation);
            attach(&mut next, english, &generation);
            assert!(project(&missing, &next, &help).is_err());
            attach(&mut missing, vec![0xff], &generation);
            attach(&mut next, vec![0xff], &generation);
            assert!(project(&missing, &next, &help).is_err());
            assert!(
                project(
                    &build("DefaultLoadForm"),
                    &after,
                    &service(&prior, HELP_PROPS)
                )
                .is_err()
            );
        }
    }

    fn wide_reference_form_stage(
        profile: BootstrapProfile,
        state: usize,
        with_refs: bool,
    ) -> BTreeMap<String, Vec<u8>> {
        reference_form_stage(
            profile,
            state,
            with_refs,
            &[
                ("Enums", "Enum", "CovTemplate"),
                ("ExchangePlans", "ExchangePlan", "CovTemplate"),
                (
                    "ChartsOfCharacteristicTypes",
                    "ChartOfCharacteristicTypes",
                    "CovTemplate",
                ),
                ("ChartsOfAccounts", "ChartOfAccounts", "CovTemplate"),
                (
                    "ChartsOfCalculationTypes",
                    "ChartOfCalculationTypes",
                    "CovCalculationTypes",
                ),
            ],
        )
    }

    fn reference_form_stage(
        profile: BootstrapProfile,
        state: usize,
        with_refs: bool,
        owners: &[(&str, &str, &str)],
    ) -> BTreeMap<String, Vec<u8>> {
        reference_form_stage_with_companions(profile, state, with_refs, owners, &[])
    }

    fn reference_form_stage_with_companions(
        profile: BootstrapProfile,
        state: usize,
        with_refs: bool,
        owners: &[(&str, &str, &str)],
        companions: &[(&str, &str, &str)],
    ) -> BTreeMap<String, Vec<u8>> {
        reference_form_stage_with_measured_role(profile, state, with_refs, owners, companions, &[])
    }

    fn reference_form_stage_with_measured_role(
        profile: BootstrapProfile,
        state: usize,
        with_refs: bool,
        owners: &[(&str, &str, &str)],
        companions: &[(&str, &str, &str)],
        measured_roles: &[&str],
    ) -> BTreeMap<String, Vec<u8>> {
        use ibcmd_metadata_model::metadata_model::root;
        let (runtime, dialect, empty) = match profile {
            BootstrapProfile::Platform83 => ("8.3.27.2214", "2.20", "empty-xml-8.3.27"),
            BootstrapProfile::Platform85 => ("8.5.1.1529", "2.21", "empty-xml-8.5.1"),
        };
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        let scaffold = fixtures.join("file-infobase").join(empty);
        let public = fixtures.join(format!("1c-fixtures/coverage/{runtime}/combined/native"));
        let anchor = PathBuf::from("wide-reference-owned-forms");
        let declarations = owners
            .iter()
            .chain(companions)
            .map(|(_, kind, owner)| format!("<{kind}>{owner}</{kind}>"))
            .collect::<String>();
        let configuration = fs::read_to_string(scaffold.join("Configuration.xml"))
            .unwrap()
            .replace("</ChildObjects>", &(declarations + "</ChildObjects>"));
        let facts = root::configuration_facts(configuration.as_bytes()).unwrap();
        let mut packed = BTreeMap::from([
            ("root".into(), deflate(&root::root_row(&facts)).unwrap()),
            (
                "version".into(),
                deflate(&root::version_row(&facts).unwrap()).unwrap(),
            ),
        ]);
        let mut files = vec![
            (
                anchor.join("Configuration.xml"),
                Arc::new(configuration.into_bytes()),
            ),
            (
                anchor.join("Languages/Русский.xml"),
                Arc::new(fs::read(scaffold.join("Languages/Русский.xml")).unwrap()),
            ),
        ];
        for &(folder, _, owner) in companions {
            let path = format!("{folder}/{owner}.xml");
            files.push((
                anchor.join(&path),
                Arc::new(fs::read(public.join(path)).unwrap()),
            ));
        }
        let donor = fs::read_to_string(
            public.join("Catalogs/CovObservedOwner/Forms/CovOwnedScalarButtonCheck_true.xml"),
        )
        .unwrap();
        for (i, &(folder, kind, owner)) in owners.iter().enumerate() {
            let owner_path = format!("{folder}/{owner}.xml");
            let mut xml = fs::read_to_string(public.join(&owner_path)).unwrap();
            if state != 0 {
                let name = "OwnedWideForm";
                let id = uuid::Uuid::from_u128(0x817af600_0000_4000_8000_000000000000 + i as u128)
                    .to_string();
                let member = format!("<Form>{name}</Form>");
                if let Some(at) = xml.rfind("</ChildObjects>") {
                    xml.insert_str(at, &member);
                } else {
                    assert!(xml.contains("<ChildObjects/>"));
                    xml = xml.replace(
                        "<ChildObjects/>",
                        &format!("<ChildObjects>{member}</ChildObjects>"),
                    );
                }
                if with_refs || !measured_roles.is_empty() {
                    let references = if !measured_roles.is_empty() {
                        measured_roles.to_vec()
                    } else if kind == "InformationRegister" {
                        if state == 2 {
                            vec!["AuxiliaryRecordForm"]
                        } else {
                            vec!["DefaultRecordForm"]
                        }
                    } else if matches!(
                        kind,
                        "AccumulationRegister" | "AccountingRegister" | "CalculationRegister"
                    ) {
                        if state == 2 {
                            vec!["AuxiliaryListForm"]
                        } else {
                            vec!["DefaultListForm"]
                        }
                    } else if state == 2 {
                        vec!["AuxiliaryChoiceForm"]
                    } else if kind == "Enum" {
                        vec!["DefaultListForm"]
                    } else {
                        vec!["DefaultObjectForm"]
                    };
                    for reference in references {
                        let old = format!("<{reference}/>");
                        assert!(xml.contains(&old));
                        xml = xml.replace(
                            &old,
                            &format!("<{reference}>{kind}.{owner}.Form.{name}</{reference}>"),
                        );
                    }
                }
                let mut descriptor = donor
                    .replace("0bea80ba-0214-5714-8e41-451e8bbd69ea", &id)
                    .replace("CovOwnedScalarButtonCheck_true", name);
                if state == 2 {
                    descriptor = descriptor
                        .replace(
                            "<IncludeHelpInContents>false",
                            "<IncludeHelpInContents>true",
                        )
                        .replace(
                            "<v8:content>DeepForm</v8:content>",
                            "<v8:content>Edited wide form</v8:content>",
                        );
                }
                files.push((
                    anchor.join(format!("{folder}/{owner}/Forms/{name}.xml")),
                    Arc::new(descriptor.into_bytes()),
                ));
                if state != 4 {
                    let form = format!(
                        r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="{dialect}"/>"#
                    );
                    let module = (state == 3).then_some(
                        b"\xef\xbb\xbfProcedure WideFormChange()\r\nEndProcedure\r\n".as_slice(),
                    );
                    let body = ibcmd_metadata_blob::pack_form_body_blob_from_form_xml_base_free(
                        form.as_bytes(),
                        module,
                        None,
                    )
                    .unwrap()
                    .blob;
                    packed.insert(format!("{id}.0"), body);
                }
            }
            files.push((anchor.join(owner_path), Arc::new(xml.into_bytes())));
        }
        let compiler = DescriptorContext::with_files(&anchor, dialect, &files).unwrap();
        for entry in compiler.index.objects.values() {
            let xml = &files
                .iter()
                .find(|(path, _)| path == &entry.path)
                .unwrap()
                .1;
            packed.insert(
                entry.uuid.clone(),
                deflate(&compile_descriptor(&entry.kind, &entry.path, xml, &compiler).unwrap())
                    .unwrap(),
            );
        }
        let names = packed.keys().cloned().collect::<Vec<_>>();
        packed.insert(
            "versions".into(),
            deflate(&root::versions_row(&names, || {
                uuid::Uuid::new_v4().to_string()
            }))
            .unwrap(),
        );
        packed
    }

    #[test]
    fn owned_wide_reference_managed_forms_bind_initial_and_existing_sql_plans() {
        exercise_owned_managed_form(|profile, state| {
            wide_reference_form_stage(profile, state, false)
        });
    }

    #[test]
    fn owned_wide_reference_managed_forms_bind_default_and_auxiliary_roles() {
        exercise_owned_managed_form(|profile, state| {
            wide_reference_form_stage(profile, state, true)
        });
    }

    #[test]
    fn owned_settings_storage_managed_forms_bind_initial_and_existing_sql_plans() {
        exercise_owned_managed_form(|profile, state| {
            reference_form_stage(
                profile,
                state,
                false,
                &[("SettingsStorages", "SettingsStorage", "CovTemplate")],
            )
        });
    }

    #[test]
    fn owned_filter_criterion_managed_forms_bind_initial_and_existing_sql_plans() {
        exercise_owned_managed_form(|profile, state| {
            reference_form_stage_with_companions(
                profile,
                state,
                false,
                &[("FilterCriteria", "FilterCriterion", "CovTemplate")],
                &[("Documents", "Document", "CovRecorder")],
            )
        });
    }

    #[test]
    fn owned_information_register_managed_forms_bind_initial_and_existing_sql_plans() {
        exercise_owned_managed_form(|profile, state| {
            reference_form_stage(
                profile,
                state,
                false,
                &[("InformationRegisters", "InformationRegister", "CovTemplate")],
            )
        });
    }

    const ACCUMULATION_FORM_OWNERS: &[(&str, &str, &str)] = &[
        (
            "AccumulationRegisters",
            "AccumulationRegister",
            "CovTemplate_Acc",
        ),
        (
            "AccumulationRegisters",
            "AccumulationRegister",
            "CovRegisterType_Turnovers_Acc",
        ),
    ];
    const ACCUMULATION_FORM_COMPANIONS: &[(&str, &str, &str)] = &[
        ("Documents", "Document", "CovAccumulationRecorder"),
        (
            "AccumulationRegisters",
            "AccumulationRegister",
            "CovUseStandardCommands_false_Acc",
        ),
        (
            "AccumulationRegisters",
            "AccumulationRegister",
            "CovIncludeHelpInContents_true_Acc",
        ),
        (
            "AccumulationRegisters",
            "AccumulationRegister",
            "CovEnableTotalsSplitting_true_Acc",
        ),
    ];

    #[test]
    fn owned_accumulation_register_managed_forms_bind_initial_and_existing_sql_plans() {
        exercise_owned_managed_form(|profile, state| {
            reference_form_stage_with_companions(
                profile,
                state,
                false,
                ACCUMULATION_FORM_OWNERS,
                ACCUMULATION_FORM_COMPANIONS,
            )
        });
    }

    const ACCOUNTING_FORM_OWNERS: &[(&str, &str, &str)] = &[
        (
            "AccountingRegisters",
            "AccountingRegister",
            "CovTemplate_Bk",
        ),
        (
            "AccountingRegisters",
            "AccountingRegister",
            "CovCorrespondence_true_Bk",
        ),
    ];
    const ACCOUNTING_FORM_COMPANIONS: &[(&str, &str, &str)] = &[
        ("ChartsOfAccounts", "ChartOfAccounts", "CovAccounts"),
        ("Documents", "Document", "CovAccountingRecorder"),
        (
            "AccountingRegisters",
            "AccountingRegister",
            "CovDataLockControlMode_Automatic_Bk",
        ),
        (
            "AccountingRegisters",
            "AccountingRegister",
            "CovEnableTotalsSplitting_true_Bk",
        ),
        (
            "AccountingRegisters",
            "AccountingRegister",
            "CovIncludeHelpInContents_true_Bk",
        ),
        (
            "AccountingRegisters",
            "AccountingRegister",
            "CovUseStandardCommands_false_Bk",
        ),
    ];

    #[test]
    fn owned_accounting_register_managed_forms_bind_initial_and_existing_sql_plans() {
        exercise_owned_managed_form(|profile, state| {
            reference_form_stage_with_companions(
                profile,
                state,
                false,
                ACCOUNTING_FORM_OWNERS,
                ACCOUNTING_FORM_COMPANIONS,
            )
        });
    }

    #[test]
    fn owned_accounting_register_managed_forms_refuse_roles_and_unrelated_member_groups() {
        exercise_register_form_refusals(
            ACCOUNTING_FORM_OWNERS,
            ACCOUNTING_FORM_COMPANIONS,
            "Resource",
        );
    }

    const CALCULATION_FORM_OWNERS: &[(&str, &str, &str)] = &[
        (
            "CalculationRegisters",
            "CalculationRegister",
            "CovTemplate_Calc",
        ),
        (
            "CalculationRegisters",
            "CalculationRegister",
            "CovBasePeriod_true_Calc",
        ),
    ];
    const CALCULATION_FORM_COMPANIONS: &[(&str, &str, &str)] = &[
        (
            "ChartsOfCalculationTypes",
            "ChartOfCalculationTypes",
            "CovCalculationTypes",
        ),
        ("Documents", "Document", "CovCalculationRecorder"),
        (
            "CalculationRegisters",
            "CalculationRegister",
            "CovIncludeHelpInContents_true_Calc",
        ),
        (
            "CalculationRegisters",
            "CalculationRegister",
            "CovUseStandardCommands_false_Calc",
        ),
    ];

    #[test]
    fn owned_calculation_register_managed_forms_bind_initial_and_existing_sql_plans() {
        exercise_owned_managed_form(|profile, state| {
            reference_form_stage_with_companions(
                profile,
                state,
                false,
                CALCULATION_FORM_OWNERS,
                CALCULATION_FORM_COMPANIONS,
            )
        });
    }

    #[test]
    fn owned_calculation_register_managed_forms_refuse_roles_and_wrong_groups() {
        // This generated register scope has no inline fields or separate recalculation.
        exercise_register_form_refusals(CALCULATION_FORM_OWNERS, CALCULATION_FORM_COMPANIONS, "");
    }

    #[test]
    fn owned_specialty_register_and_settings_bind_measured_default_roles() {
        type Owner = (&'static str, &'static str, &'static str);
        type Cohort<'a> = (&'a [Owner], &'a [Owner], &'static str, Option<&'static str>);
        let cohorts: &[Cohort<'_>] = &[
            (
                &[("FilterCriteria", "FilterCriterion", "CovTemplate")],
                &[("Documents", "Document", "CovRecorder")],
                "DefaultForm",
                None,
            ),
            (
                &[("SettingsStorages", "SettingsStorage", "CovTemplate")],
                &[],
                "DefaultLoadForm",
                Some("DefaultSaveForm"),
            ),
            (
                &[("InformationRegisters", "InformationRegister", "CovTemplate")],
                &[],
                "DefaultRecordForm",
                Some("DefaultListForm"),
            ),
            (
                ACCUMULATION_FORM_OWNERS,
                ACCUMULATION_FORM_COMPANIONS,
                "DefaultListForm",
                None,
            ),
            (
                ACCOUNTING_FORM_OWNERS,
                ACCOUNTING_FORM_COMPANIONS,
                "DefaultListForm",
                None,
            ),
            (
                CALCULATION_FORM_OWNERS,
                CALCULATION_FORM_COMPANIONS,
                "DefaultListForm",
                None,
            ),
        ];
        for &(owners, companions, primary, secondary) in cohorts {
            eprintln!("specialized Form cohort {}", owners[0].1);
            let mut transitions = vec![
                (0, 1),
                (1, 0),
                (1, 2),
                (2, 1),
                (1, 3),
                (3, 1),
                (1, 4),
                (1, 5),
                (5, 1),
            ];
            if secondary.is_some() {
                transitions.extend([(5, 6), (6, 5)]);
            }
            if owners[0].1 == "InformationRegister" {
                transitions.extend([(1, 7), (7, 1), (5, 8), (8, 5), (7, 8), (8, 7)]);
            }
            exercise_owned_managed_form_transitions(
                |profile, state| {
                    let roles = match state {
                        5 => secondary.into_iter().collect::<Vec<_>>(),
                        6 => Vec::new(),
                        7 => vec!["DefaultRecordForm", "AuxiliaryRecordForm"],
                        8 => vec!["DefaultListForm", "AuxiliaryListForm"],
                        _ => vec![primary],
                    };
                    reference_form_stage_with_measured_role(
                        profile, state, false, owners, companions, &roles,
                    )
                },
                &transitions,
            );
        }
    }

    #[test]
    fn owned_information_register_managed_forms_refuse_roles_and_unrelated_member_groups() {
        exercise_register_form_refusals(
            &[("InformationRegisters", "InformationRegister", "CovTemplate")],
            &[],
            "Dimension",
        );
    }

    #[test]
    fn owned_accumulation_register_managed_forms_refuse_roles_and_unrelated_member_groups() {
        exercise_register_form_refusals(
            ACCUMULATION_FORM_OWNERS,
            ACCUMULATION_FORM_COMPANIONS,
            "Resource",
        );
    }

    fn exercise_register_form_refusals(
        owners: &[(&str, &str, &str)],
        companions: &[(&str, &str, &str)],
        unrelated: &str,
    ) {
        use ibcmd_metadata_model::metadata_model::registers::owned_forms as register_forms;
        use ibcmd_restructure::{
            brace::{Brace, parse_row_strict, serialize_row},
            service_cache::rows::SYNONYMS,
        };
        use ibcmd_restructure_engine::restructure::bootstrap::{
            ExistingOwnedFormsInput, project_existing_owned_forms,
        };
        let kind = owners[0].1;
        assert!(owners.iter().all(|(_, family, _)| *family == kind));
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let before =
                reference_form_stage_with_companions(profile, 1, false, owners, companions);
            let after = reference_form_stage_with_companions(profile, 2, false, owners, companions);
            let source = first_packed(profile, before.clone());
            let get = |name| {
                logical_stored_row("Params", &source.params, name)
                    .unwrap()
                    .unwrap()
            };
            let registry = get(REGISTRY);
            let help = get(HELP_PROPS);
            let synonyms = get(SYNONYMS);
            let root = parse_root_plain(&inflate_complete_row(&after["root"]).unwrap())
                .unwrap()
                .configuration_uuid;
            let facts = crate::metadata_model::root::export::configuration_service_facts(
                &parse_row_strict(&inflate_complete_row(&after[&root]).unwrap()).unwrap(),
            )
            .unwrap();
            let candidates = &facts
                .children
                .iter()
                .find(|(family, _)| family == kind)
                .unwrap()
                .1;
            let targets = candidates
                .iter()
                .filter(|owner| {
                    let tree =
                        parse_row_strict(&inflate_complete_row(&after[*owner]).unwrap()).unwrap();
                    let names =
                        ibcmd_metadata_model::metadata_model::export::object_names(kind, &tree)
                            .unwrap();
                    owners
                        .iter()
                        .any(|(_, _, name)| names.full_name == format!("{kind}.{name}"))
                })
                .collect::<Vec<_>>();
            assert_eq!(targets.len(), owners.len());
            let with_role =
                reference_form_stage_with_companions(profile, 2, true, owners, companions);
            for owner in targets {
                let tree = parse_row_strict(&inflate_complete_row(&after[owner]).unwrap()).unwrap();
                let declared = register_forms::members(kind, &tree).unwrap();
                let project = |changed: &BTreeMap<String, Vec<u8>>| {
                    project_existing_owned_forms(&ExistingOwnedFormsInput {
                        before: &before,
                        effective: changed,
                        registry: &registry,
                        help_props: &help,
                        synonyms: &synonyms,
                        profile,
                    })
                };
                assert!(project(&after).is_ok());
                let mut changed = after.clone();
                changed.insert(owner.clone(), with_role[owner].clone());
                assert!(project(&changed).is_err());
                if kind == "InformationRegister" {
                    use ibcmd_metadata_model::metadata_model::specialized_owned_form_references as role_values;
                    use ibcmd_restructure::schema::owned_form_references as field;
                    let id = declared.forms.identities[0].clone();
                    let other =
                        uuid::Uuid::from_u128(0x817af600_0000_4000_8000_000000000099).to_string();
                    let mut assigned = tree.clone();
                    let [_, record, ..] = assigned.as_list_mut().unwrap().as_mut_slice() else {
                        panic!("owner")
                    };
                    let record = record.as_list_mut().unwrap();
                    record[field::INFORMATION_DEFAULT_RECORD.slot] = Brace::atom(id.clone());
                    record[field::INFORMATION_AUXILIARY_RECORD.slot] = Brace::atom(other.clone());
                    assert!(
                        role_values::roles(kind, &assigned, &[id.clone(), other]).is_err(),
                        "different declared Form alias must refuse"
                    );
                    let [_, record, ..] = assigned.as_list_mut().unwrap().as_mut_slice() else {
                        panic!("owner")
                    };
                    let record = record.as_list_mut().unwrap();
                    record[field::INFORMATION_AUXILIARY_RECORD.slot] = Brace::atom(id.clone());
                    record[field::INFORMATION_DEFAULT_LIST.slot] = Brace::atom(id.clone());
                    assert!(
                        role_values::roles(kind, &assigned, &[id]).is_err(),
                        "different role collision must refuse"
                    );
                }
                let mut swapped = tree.clone();
                let [_, _, _, groups @ ..] = swapped.as_list_mut().unwrap().as_mut_slice() else {
                    panic!("groups")
                };
                groups.swap(0, 1);
                assert!(register_forms::members(kind, &swapped).is_err());
                let mut changed = after.clone();
                changed.insert(owner.clone(), deflate(&serialize_row(&swapped)).unwrap());
                assert!(project(&changed).is_err());
                if unrelated.is_empty() {
                    continue;
                }
                let member = declared
                    .direct
                    .iter()
                    .find(|group| group.kind == unrelated)
                    .unwrap();
                assert_eq!(member.count, 1);
                let mut missing = tree.clone();
                let [_, _, _, groups @ ..] = missing.as_list_mut().unwrap().as_mut_slice() else {
                    panic!("groups")
                };
                let group = groups
                    .iter_mut()
                    .find(|group| {
                        group
                            .as_list()
                            .and_then(|items| items.first())
                            .and_then(Brace::as_atom)
                            == Some(member.class)
                    })
                    .unwrap();
                *group = Brace::List(vec![Brace::atom(member.class), Brace::num(0)]);
                let mut changed = after.clone();
                changed.insert(owner.clone(), deflate(&serialize_row(&missing)).unwrap());
                assert!(project(&changed).is_err());
            }
        }
    }

    #[test]
    fn owned_filter_criterion_managed_forms_refuse_roles_and_unrelated_owner_groups() {
        use ibcmd_metadata_model::metadata_model::simple::{
            filter_criterion_form_references_empty, filter_criterion_owned_members,
        };
        use ibcmd_restructure::{
            brace::{Brace, parse_row_strict, serialize_row},
            service_cache::rows::SYNONYMS,
        };
        use ibcmd_restructure_engine::restructure::bootstrap::{
            ExistingOwnedFormsInput, project_existing_owned_forms,
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let build = |state| {
                reference_form_stage_with_companions(
                    profile,
                    state,
                    false,
                    &[("FilterCriteria", "FilterCriterion", "CovTemplate")],
                    &[("Documents", "Document", "CovRecorder")],
                )
            };
            let before = build(1);
            let after = build(2);
            let source = first_packed(profile, before.clone());
            let get = |name| {
                logical_stored_row("Params", &source.params, name)
                    .unwrap()
                    .unwrap()
            };
            let registry = get(REGISTRY);
            let help = get(HELP_PROPS);
            let synonyms = get(SYNONYMS);
            let root = parse_root_plain(&inflate_complete_row(&after["root"]).unwrap())
                .unwrap()
                .configuration_uuid;
            let facts = crate::metadata_model::root::export::configuration_service_facts(
                &parse_row_strict(&inflate_complete_row(&after[&root]).unwrap()).unwrap(),
            )
            .unwrap();
            let owner = &facts
                .children
                .iter()
                .find(|(kind, _)| kind == "FilterCriterion")
                .unwrap()
                .1[0];
            let tree = parse_row_strict(&inflate_complete_row(&after[owner]).unwrap()).unwrap();
            let form = filter_criterion_owned_members(&tree)
                .unwrap()
                .forms
                .identities[0]
                .clone();
            let project = |changed: &BTreeMap<String, Vec<u8>>| {
                project_existing_owned_forms(&ExistingOwnedFormsInput {
                    before: &before,
                    effective: changed,
                    registry: &registry,
                    help_props: &help,
                    synonyms: &synonyms,
                    profile,
                })
            };
            assert!(project(&after).is_ok());
            let mut nonnil = tree.clone();
            let [_, record, ..] = nonnil.as_list_mut().unwrap().as_mut_slice() else {
                panic!("owner")
            };
            let [_, _, _, _, _, _, _, _, default, ..] =
                record.as_list_mut().unwrap().as_mut_slice()
            else {
                panic!("reference")
            };
            *default = Brace::atom(form.clone());
            assert!(!filter_criterion_form_references_empty(&nonnil).unwrap());
            let mut changed = after.clone();
            changed.insert(owner.clone(), deflate(&serialize_row(&nonnil)).unwrap());
            assert!(project(&changed).is_ok());
            let [_, record, ..] = nonnil.as_list_mut().unwrap().as_mut_slice() else {
                panic!("owner")
            };
            record.as_list_mut().unwrap()
                [ibcmd_restructure::schema::owned_form_references::FILTER_AUXILIARY.slot] =
                Brace::atom(form);
            let mut changed = after.clone();
            changed.insert(owner.clone(), deflate(&serialize_row(&nonnil)).unwrap());
            assert!(project(&changed).is_err());
            let mut bad_groups = tree.clone();
            let [_, _, _, forms, commands] = bad_groups.as_list_mut().unwrap().as_mut_slice()
            else {
                panic!("groups")
            };
            std::mem::swap(forms, commands);
            assert!(filter_criterion_owned_members(&bad_groups).is_err());
            let mut changed = after.clone();
            changed.insert(owner.clone(), deflate(&serialize_row(&bad_groups)).unwrap());
            assert!(project(&changed).is_err());
            let mut flags = tree.clone();
            let [_, record, ..] = flags.as_list_mut().unwrap().as_mut_slice() else {
                panic!("owner")
            };
            let [_, _, _, _, _, _, _, standard, ..] = record.as_list_mut().unwrap().as_mut_slice()
            else {
                panic!("flags")
            };
            *standard = Brace::num(if standard.as_atom() == Some("1") {
                0
            } else {
                1
            });
            let mut changed = after.clone();
            changed.insert(owner.clone(), deflate(&serialize_row(&flags)).unwrap());
            assert!(project(&changed).is_err());
        }
    }

    #[test]
    fn owned_settings_storage_managed_forms_refuse_unmeasured_roles_and_wrong_groups() {
        use ibcmd_metadata_model::metadata_model::simple::{
            settings_storage_form_references_empty, settings_storage_owned_members,
        };
        use ibcmd_restructure::{
            brace::{Brace, parse_row_strict, serialize_row},
            service_cache::rows::SYNONYMS,
        };
        use ibcmd_restructure_engine::restructure::bootstrap::{
            ExistingOwnedFormsInput, project_existing_owned_forms,
        };
        let owners = [("SettingsStorages", "SettingsStorage", "CovTemplate")];
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let before = reference_form_stage(profile, 1, false, &owners);
            let after = reference_form_stage(profile, 2, false, &owners);
            let source = first_packed(profile, before.clone());
            let get = |name| {
                logical_stored_row("Params", &source.params, name)
                    .unwrap()
                    .unwrap()
            };
            let registry = get(REGISTRY);
            let help = get(HELP_PROPS);
            let synonyms = get(SYNONYMS);
            let root = parse_root_plain(&inflate_complete_row(&after["root"]).unwrap())
                .unwrap()
                .configuration_uuid;
            let facts = crate::metadata_model::root::export::configuration_service_facts(
                &parse_row_strict(&inflate_complete_row(&after[&root]).unwrap()).unwrap(),
            )
            .unwrap();
            let owner = &facts
                .children
                .iter()
                .find(|(kind, _)| kind == "SettingsStorage")
                .unwrap()
                .1[0];
            let tree = parse_row_strict(&inflate_complete_row(&after[owner]).unwrap()).unwrap();
            let form = settings_storage_owned_members(&tree)
                .unwrap()
                .forms
                .identities[0]
                .clone();
            let project = |changed: &BTreeMap<String, Vec<u8>>| {
                project_existing_owned_forms(&ExistingOwnedFormsInput {
                    before: &before,
                    effective: changed,
                    registry: &registry,
                    help_props: &help,
                    synonyms: &synonyms,
                    profile,
                })
            };
            assert!(project(&after).is_ok());
            let mut nonnil = tree.clone();
            let [_, record, ..] = nonnil.as_list_mut().unwrap().as_mut_slice() else {
                panic!("owner")
            };
            let [_, _, _, _, load, ..] = record.as_list_mut().unwrap().as_mut_slice() else {
                panic!("load form")
            };
            *load = Brace::atom(form.clone());
            assert!(!settings_storage_form_references_empty(&nonnil).unwrap());
            let mut changed = after.clone();
            changed.insert(owner.clone(), deflate(&serialize_row(&nonnil)).unwrap());
            assert!(project(&changed).is_ok());
            let mutate = |field: usize, value: Brace| {
                let mut changed = nonnil.clone();
                let [_, record, ..] = changed.as_list_mut().unwrap().as_mut_slice() else {
                    panic!("owner")
                };
                record.as_list_mut().unwrap()[field] = value;
                let mut source = after.clone();
                source.insert(owner.clone(), deflate(&serialize_row(&changed)).unwrap());
                source
            };
            use ibcmd_restructure::schema::owned_form_references as roles;
            assert!(
                project(&mutate(
                    roles::SETTINGS_DEFAULT_SAVE.slot,
                    Brace::atom(form.clone())
                ))
                .is_err()
            );
            assert!(
                project(&mutate(
                    roles::SETTINGS_DEFAULT_LOAD.slot,
                    Brace::atom(owner.clone())
                ))
                .is_err()
            );
            let changed = mutate(roles::SETTINGS_AUXILIARY_LOAD.slot, Brace::atom(form));
            assert!(project(&changed).is_err());
            let mut bad_group = tree.clone();
            let [_, _, _, templates, forms] = bad_group.as_list_mut().unwrap().as_mut_slice()
            else {
                panic!("groups")
            };
            std::mem::swap(templates, forms);
            assert!(settings_storage_owned_members(&bad_group).is_err());
            let mut changed = after.clone();
            changed.insert(owner.clone(), deflate(&serialize_row(&bad_group)).unwrap());
            assert!(project(&changed).is_err());
        }
    }

    #[test]
    fn owned_wide_reference_managed_forms_refuse_cross_owner_references() {
        use ibcmd_restructure::{
            brace::{Brace, parse_row_strict, serialize_row},
            service_cache::rows::SYNONYMS,
        };
        use ibcmd_restructure_engine::restructure::{
            bootstrap::{ExistingOwnedFormsInput, project_existing_owned_forms},
            caches::slots::{RecordMap, owner_record},
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let before = wide_reference_form_stage(profile, 1, true);
            let after = wide_reference_form_stage(profile, 2, true);
            let source = first_packed(profile, before.clone());
            let service = |name| {
                logical_stored_row("Params", &source.params, name)
                    .unwrap()
                    .unwrap()
            };
            let registry = service(REGISTRY);
            let help_props = service(HELP_PROPS);
            let synonyms = service(SYNONYMS);
            let configuration = parse_root_plain(&inflate_complete_row(&after["root"]).unwrap())
                .unwrap()
                .configuration_uuid;
            let facts = crate::metadata_model::root::export::configuration_service_facts(
                &parse_row_strict(&inflate_complete_row(&after[&configuration]).unwrap()).unwrap(),
            )
            .unwrap();
            for (i, kind) in [
                "Enum",
                "ExchangePlan",
                "ChartOfCharacteristicTypes",
                "ChartOfAccounts",
                "ChartOfCalculationTypes",
            ]
            .into_iter()
            .enumerate()
            {
                let owner = &facts
                    .children
                    .iter()
                    .find(|(name, _)| name == kind)
                    .unwrap()
                    .1[0];
                let foreign = uuid::Uuid::from_u128(
                    0x817af600_0000_4000_8000_000000000000 + ((i + 1) % 5) as u128,
                )
                .to_string();
                let mut changed = after.clone();
                let mut tree =
                    parse_row_strict(&inflate_complete_row(&changed[owner]).unwrap()).unwrap();
                let (_, tag) = owner_record(&tree).unwrap();
                let slot = RecordMap::new(kind, tag).unwrap().names["AuxiliaryChoiceForm"];
                tree.as_list_mut().unwrap()[1].as_list_mut().unwrap()[slot] = Brace::atom(foreign);
                changed.insert(owner.clone(), deflate(&serialize_row(&tree)).unwrap());
                let result = project_existing_owned_forms(&ExistingOwnedFormsInput {
                    before: &before,
                    effective: &changed,
                    registry: &registry,
                    help_props: &help_props,
                    synonyms: &synonyms,
                    profile,
                });
                assert!(
                    result.is_err(),
                    "{profile:?}/{kind} cross-owner Form reference admitted"
                );
            }
        }
    }

    #[test]
    fn owned_businessprocess_managed_form_refuses_foreign_roles_and_task_identity_alias() {
        use ibcmd_restructure::{
            brace::{Brace, parse_row_strict, serialize_row},
            schema::business_task_layout::TASK_RESERVED_UUID_SLOTS,
            service_cache::rows::SYNONYMS,
        };
        use ibcmd_restructure_engine::restructure::{
            bootstrap::{ExistingOwnedFormsInput, project_existing_owned_forms},
            caches::slots::{RecordMap, owner_record},
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let before = owned_form_stage_for_selected_process_owner(
                profile,
                0,
                false,
                true,
                "BusinessProcess",
            );
            let after = owned_form_stage_for_selected_process_owner(
                profile,
                1,
                false,
                true,
                "BusinessProcess",
            );
            let source = first_packed(profile, before.clone());
            let service = |name| {
                logical_stored_row("Params", &source.params, name)
                    .unwrap()
                    .unwrap()
            };
            let (registry, help, synonyms) =
                (service(REGISTRY), service(HELP_PROPS), service(SYNONYMS));
            let project = |old: &BTreeMap<String, Vec<u8>>, next: &BTreeMap<String, Vec<u8>>| {
                project_existing_owned_forms(&ExistingOwnedFormsInput {
                    before: old,
                    effective: next,
                    registry: &registry,
                    help_props: &help,
                    synonyms: &synonyms,
                    profile,
                })
            };
            assert!(project(&before, &after).is_ok());
            let config = parse_root_plain(&inflate_complete_row(&after["root"]).unwrap())
                .unwrap()
                .configuration_uuid;
            let root = crate::metadata_model::root::export::configuration_service_facts(
                &parse_row_strict(&inflate_complete_row(&after[&config]).unwrap()).unwrap(),
            )
            .unwrap();
            let process = &root
                .children
                .iter()
                .find(|(kind, _)| kind == "BusinessProcess")
                .unwrap()
                .1[0];
            let task = &root
                .children
                .iter()
                .find(|(kind, _)| kind == "Task")
                .unwrap()
                .1[0];
            let form = uuid::Uuid::from_u128(0x817a_f100_0000_4000_8000_0000_0000_0000).to_string();
            let mutate =
                |source: &BTreeMap<String, Vec<u8>>, id: &str, slot: usize, value: Brace| {
                    let mut result = source.clone();
                    let mut tree =
                        parse_row_strict(&inflate_complete_row(&source[id]).unwrap()).unwrap();
                    let [_, owner, ..] = tree.as_list_mut().unwrap().as_mut_slice() else {
                        panic!("owner envelope")
                    };
                    owner.as_list_mut().unwrap()[slot] = value;
                    result.insert(id.into(), deflate(&serialize_row(&tree)).unwrap());
                    result
                };
            let tree = parse_row_strict(&inflate_complete_row(&after[process]).unwrap()).unwrap();
            let (_, tag) = owner_record(&tree).unwrap();
            let slot = RecordMap::new("BusinessProcess", tag).unwrap().names["DefaultObjectForm"];
            assert!(
                project(
                    &before,
                    &mutate(&after, process, slot, Brace::atom(task.clone()))
                )
                .is_err()
            );
            let slot = TASK_RESERVED_UUID_SLOTS[0];
            let alias = Brace::atom(form.clone());
            assert!(
                project(
                    &mutate(&before, task, slot, alias.clone()),
                    &mutate(&after, task, slot, alias)
                )
                .is_err()
            );
            let mut versioned = after.clone();
            let mut tree = parse_row_strict(&inflate_complete_row(&after[&form]).unwrap()).unwrap();
            let [_, payload, ..] = tree.as_list_mut().unwrap().as_mut_slice() else {
                panic!("Form envelope")
            };
            *payload = Brace::List(vec![Brace::num(0), payload.clone()]);
            versioned.insert(form, deflate(&serialize_row(&tree)).unwrap());
            assert!(project(&before, &versioned).is_err());
        }
    }

    fn journal_form_stage(profile: BootstrapProfile, state: usize) -> BTreeMap<String, Vec<u8>> {
        use ibcmd_metadata_model::metadata_model::root;
        let (runtime, dialect, empty) = match profile {
            BootstrapProfile::Platform83 => ("8.3.27.2214", "2.20", "empty-xml-8.3.27"),
            BootstrapProfile::Platform85 => ("8.5.1.1529", "2.21", "empty-xml-8.5.1"),
        };
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        let scaffold = fixtures.join("file-infobase").join(empty);
        let public = fixtures.join(format!("1c-fixtures/coverage/{runtime}/combined/native"));
        let anchor = PathBuf::from("journal-owned-form");
        let document=fs::read_to_string(public.join("Documents/CovRecorder.xml")).unwrap().replace("<ChildObjects/>",r#"<ChildObjects><Attribute uuid="817af400-0000-4000-8000-000000000003"><Properties><Name>OwnText</Name><Synonym/><Comment/><Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>12</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers></Type><PasswordMode>false</PasswordMode><Format/><EditFormat/><ToolTip/><MarkNegatives>false</MarkNegatives><Mask/><MultiLine>false</MultiLine><ExtendedEdit>false</ExtendedEdit><MinValue xsi:nil="true"/><MaxValue xsi:nil="true"/><FillFromFillingValue>false</FillFromFillingValue><FillValue xsi:type="xs:string"/><FillChecking>DontCheck</FillChecking><ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems><ChoiceParameterLinks/><ChoiceParameters/><QuickChoice>Auto</QuickChoice><CreateOnInput>Auto</CreateOnInput><ChoiceForm/><LinkByType/><ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput><Indexing>DontIndex</Indexing><FullTextSearch>Use</FullTextSearch><DataHistory>Use</DataHistory></Properties></Attribute></ChildObjects>"#);
        let configuration=fs::read_to_string(scaffold.join("Configuration.xml")).unwrap().replace("</ChildObjects>","<Document>CovRecorder</Document><DocumentJournal>CovTemplate</DocumentJournal></ChildObjects>");
        let facts = root::configuration_facts(configuration.as_bytes()).unwrap();
        let mut packed = BTreeMap::from([
            ("root".into(), deflate(&root::root_row(&facts)).unwrap()),
            (
                "version".into(),
                deflate(&root::version_row(&facts).unwrap()).unwrap(),
            ),
        ]);
        let mut files = vec![
            (
                anchor.join("Configuration.xml"),
                Arc::new(configuration.into_bytes()),
            ),
            (
                anchor.join("Languages/Русский.xml"),
                Arc::new(fs::read(scaffold.join("Languages/Русский.xml")).unwrap()),
            ),
            (
                anchor.join("Documents/CovRecorder.xml"),
                Arc::new(document.into_bytes()),
            ),
        ];
        let mut journal =
            fs::read_to_string(public.join("DocumentJournals/CovTemplate.xml")).unwrap();
        // A retained inline Column references the registered document's
        // retained attribute. Its complete registry member precedes Forms.
        let column = "<Column uuid=\"817af400-0000-4000-8000-000000000002\"><Properties><Name>OwnColumn</Name><Synonym/><Comment/><Indexing>DontIndex</Indexing><References><xr:Item xsi:type=\"xr:MDObjectRef\">Document.CovRecorder.Attribute.OwnText</xr:Item></References></Properties></Column>";
        let form = if state == 0 {
            String::new()
        } else {
            "<Form>OwnedJournalForm</Form>".into()
        };
        journal = journal.replace(
            "<ChildObjects/>",
            &format!("<ChildObjects>{column}{form}</ChildObjects>"),
        );
        if state == 5 {
            journal = journal.replace(
                "<DefaultForm/>",
                "<DefaultForm>DocumentJournal.CovTemplate.Form.OwnedJournalForm</DefaultForm>",
            );
        }
        if state == 7 {
            journal = journal.replace(
                "<AuxiliaryForm/>",
                "<AuxiliaryForm>DocumentJournal.CovTemplate.Form.OwnedJournalForm</AuxiliaryForm>",
            );
        }
        if state == 6 {
            journal = journal.replace(
                "<UseStandardCommands>true</UseStandardCommands>",
                "<UseStandardCommands>false</UseStandardCommands>",
            );
        }
        files.push((
            anchor.join("DocumentJournals/CovTemplate.xml"),
            Arc::new(journal.into_bytes()),
        ));
        if state != 0 {
            let id = "817af400-0000-4000-8000-000000000001";
            let mut descriptor = fs::read_to_string(
                public.join("Catalogs/CovObservedOwner/Forms/CovOwnedScalarButtonCheck_true.xml"),
            )
            .unwrap()
            .replace("0bea80ba-0214-5714-8e41-451e8bbd69ea", id)
            .replace("CovOwnedScalarButtonCheck_true", "OwnedJournalForm");
            if state == 2 {
                descriptor = descriptor
                    .replace(
                        "<IncludeHelpInContents>false",
                        "<IncludeHelpInContents>true",
                    )
                    .replace(
                        "<v8:content>DeepForm</v8:content>",
                        "<v8:content>Edited journal form</v8:content>",
                    );
            }
            files.push((
                anchor.join("DocumentJournals/CovTemplate/Forms/OwnedJournalForm.xml"),
                Arc::new(descriptor.into_bytes()),
            ));
            if state != 4 {
                let form = format!(
                    r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="{dialect}"/>"#
                );
                let module = (state == 3).then_some(
                    b"\xef\xbb\xbfProcedure JournalFormChange()\r\nEndProcedure\r\n".as_slice(),
                );
                let body = ibcmd_metadata_blob::pack_form_body_blob_from_form_xml_base_free(
                    form.as_bytes(),
                    module,
                    None,
                )
                .unwrap()
                .blob;
                packed.insert(format!("{id}.0"), body);
            }
        }
        let compiler = DescriptorContext::with_files(&anchor, dialect, &files).unwrap();
        for entry in compiler.index.objects.values() {
            let xml = &files
                .iter()
                .find(|(path, _)| path == &entry.path)
                .unwrap()
                .1;
            packed.insert(
                entry.uuid.clone(),
                deflate(&compile_descriptor(&entry.kind, &entry.path, xml, &compiler).unwrap())
                    .unwrap(),
            );
        }
        let names = packed.keys().cloned().collect::<Vec<_>>();
        packed.insert(
            "versions".into(),
            deflate(&root::versions_row(&names, || {
                uuid::Uuid::new_v4().to_string()
            }))
            .unwrap(),
        );
        packed
    }

    #[test]
    fn owned_journal_managed_form_binds_sql_and_portable_service_effects() {
        exercise_owned_managed_form(journal_form_stage);
    }

    #[test]
    fn owned_specialty_journal_binds_measured_default_list_role() {
        exercise_owned_managed_form_transitions(
            journal_form_stage,
            &[(0, 5), (5, 1), (1, 5), (5, 0)],
        );
    }

    #[test]
    fn owned_journal_managed_form_refuses_unmeasured_reference_or_owner_property() {
        use ibcmd_restructure::service_cache::rows::SYNONYMS;
        use ibcmd_restructure_engine::restructure::bootstrap::{
            ExistingOwnedFormsInput, project_existing_owned_forms,
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let before = journal_form_stage(profile, 1);
            let source = first_packed(profile, before.clone());
            let service = |name| {
                logical_stored_row("Params", &source.params, name)
                    .unwrap()
                    .unwrap()
            };
            let (registry, help, synonyms) =
                (service(REGISTRY), service(HELP_PROPS), service(SYNONYMS));
            for state in [7, 6] {
                let after = journal_form_stage(profile, state);
                assert!(
                    project_existing_owned_forms(&ExistingOwnedFormsInput {
                        before: &before,
                        effective: &after,
                        registry: &registry,
                        help_props: &help,
                        synonyms: &synonyms,
                        profile
                    })
                    .is_err()
                );
            }
            // Even an unchanged nonnil owner ref cannot be silently assigned
            // a role during a later managed body edit.
            let pre = journal_form_stage(profile, 7);
            let mut after = pre.clone();
            let donor = journal_form_stage(profile, 3);
            let body = "817af400-0000-4000-8000-000000000001.0";
            after.insert(body.into(), donor[body].clone());
            assert!(
                project_existing_owned_forms(&ExistingOwnedFormsInput {
                    before: &pre,
                    effective: &after,
                    registry: &registry,
                    help_props: &help,
                    synonyms: &synonyms,
                    profile
                })
                .is_err()
            );
        }
    }

    #[test]
    fn owned_unreferenced_task_managed_form_refuses_lost_or_aliased_reserved_uuids() {
        use ibcmd_restructure::{
            brace::{Brace, parse_row_strict, serialize_row},
            schema::business_task_layout::TASK_RESERVED_UUID_SLOTS,
            service_cache::rows::SYNONYMS,
        };
        use ibcmd_restructure_engine::restructure::{
            bootstrap::{ExistingOwnedFormsInput, project_existing_owned_forms},
            caches::slots::{RecordMap, owner_record},
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let before = owned_form_stage_for_cohort(profile, 0, false, true);
            let after = owned_form_stage_for_cohort(profile, 1, false, true);
            let source = first_packed(profile, before.clone());
            let service = |name| {
                logical_stored_row("Params", &source.params, name)
                    .unwrap()
                    .unwrap()
            };
            let (registry, help, synonyms) =
                (service(REGISTRY), service(HELP_PROPS), service(SYNONYMS));
            let project = |old: &BTreeMap<String, Vec<u8>>, next: &BTreeMap<String, Vec<u8>>| {
                project_existing_owned_forms(&ExistingOwnedFormsInput {
                    before: old,
                    effective: next,
                    registry: &registry,
                    help_props: &help,
                    synonyms: &synonyms,
                    profile,
                })
            };
            assert!(project(&before, &after).is_ok());
            let config = parse_root_plain(&inflate_complete_row(&before["root"]).unwrap())
                .unwrap()
                .configuration_uuid;
            let root = crate::metadata_model::root::export::configuration_service_facts(
                &parse_row_strict(&inflate_complete_row(&before[&config]).unwrap()).unwrap(),
            )
            .unwrap();
            let owner = &root
                .children
                .iter()
                .find(|(kind, _)| kind == "Task")
                .unwrap()
                .1[0];
            let form = uuid::Uuid::from_u128(0x817a_f100_0000_4000_8000_0000_0000_0001).to_string();
            let mutate = |source: &BTreeMap<String, Vec<u8>>, slot: usize, value: Brace| {
                let mut result = source.clone();
                let mut tree =
                    parse_row_strict(&inflate_complete_row(&source[owner]).unwrap()).unwrap();
                let [_, record, ..] = tree.as_list_mut().unwrap().as_mut_slice() else {
                    panic!("Task envelope")
                };
                record.as_list_mut().unwrap()[slot] = value;
                result.insert(owner.clone(), deflate(&serialize_row(&tree)).unwrap());
                result
            };
            let slot = TASK_RESERVED_UUID_SLOTS[0];
            assert!(project(&before, &mutate(&after, slot, Brace::nil_uuid())).is_err());
            let alias = Brace::atom(form.clone());
            assert!(
                project(
                    &mutate(&before, slot, alias.clone()),
                    &mutate(&after, slot, alias)
                )
                .is_err()
            );
            let tree = parse_row_strict(&inflate_complete_row(&after[owner]).unwrap()).unwrap();
            let (_, tag) = owner_record(&tree).unwrap();
            let form_slot = RecordMap::new("Task", tag).unwrap().names["DefaultObjectForm"];
            assert!(project(&before, &mutate(&after, form_slot, Brace::atom(form))).is_ok());
            let foreign = &root
                .children
                .iter()
                .find(|(kind, _)| kind == "BusinessProcess")
                .unwrap()
                .1[0];
            assert!(
                project(
                    &before,
                    &mutate(&after, form_slot, Brace::atom(foreign.clone()))
                )
                .is_err()
            );
        }
    }

    fn exercise_owned_managed_form(
        stage: impl Fn(BootstrapProfile, usize) -> BTreeMap<String, Vec<u8>>,
    ) {
        exercise_owned_managed_form_transitions(
            stage,
            &[(0, 1), (1, 0), (1, 2), (2, 1), (1, 3), (3, 1), (1, 4)],
        );
    }

    fn exercise_owned_managed_form_transitions(
        stage: impl Fn(BootstrapProfile, usize) -> BTreeMap<String, Vec<u8>>,
        transitions: &[(usize, usize)],
    ) {
        use crate::{
            portable::{ChangeContext, StructuralFacts, plan_change},
            restructure::extensions::ExtensionInputs,
        };
        use ibcmd_restructure::service_cache::{DB_NAMES, rows::SYNONYMS};
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            for &(from, to) in transitions {
                let a = stage(profile, from);
                let b = stage(profile, to);
                let expectation = first_packed(
                    profile,
                    if to == 4 {
                        stage(profile, 1)
                    } else {
                        b.clone()
                    },
                );
                let (mut source, added, removed) = transition_packed(profile, a, b);
                let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
                let names = staged
                    .iter()
                    .map(|row| row.name.as_str())
                    .collect::<BTreeSet<_>>();
                let active = source
                    .active
                    .iter()
                    .filter(|row| names.contains(row.name.as_str()))
                    .map(|row| {
                        let m = meta(row);
                        (m.key(), m)
                    })
                    .collect::<HashMap<_, _>>();
                assert!(
                    candidate(&SelectedSnapshot(&source), "synthetic", &staged, &active).unwrap(),
                    "{profile:?}/{from}->{to} SQL route hint"
                );
                let proof = bind(&source, profile, &staged, &active)
                    .unwrap_or_else(|err| panic!("{profile:?}/{from}->{to} SQL bind {err:#}"))
                    .unwrap_or_else(|| panic!("{profile:?}/{from}->{to} no owned Form SQL proof"));
                assert!(proof.scheduled_jobs.is_none());
                assert_eq!(proof.added_rows, added);
                assert_eq!(
                    proof.removed_rows.iter().cloned().collect::<BTreeSet<_>>(),
                    removed
                );
                let edits = proof.cache_rows_for_epoch(&source.params).unwrap();
                for name in [REGISTRY, HELP_PROPS, SYNONYMS] {
                    let output = if name == REGISTRY {
                        proof.registry_for_epoch(&source.params).unwrap().bytes
                    } else {
                        edits
                            .iter()
                            .find(|row| row.name == name)
                            .map(|r| r.bytes.clone())
                            .unwrap_or_else(|| {
                                logical_stored_row("Params", &source.params, name)
                                    .unwrap()
                                    .unwrap()
                            })
                    };
                    assert_eq!(
                        inflate_complete_row(&output).unwrap(),
                        inflate_complete_row(
                            &logical_stored_row("Params", &expectation.params, name)
                                .unwrap()
                                .unwrap()
                        )
                        .unwrap(),
                        "{profile:?}/{from}->{to}/{name}"
                    );
                }
                for name in [HELP_PROPS, SYNONYMS] {
                    let mut drift = source.params.clone();
                    drift
                        .iter_mut()
                        .find(|row| row.name.eq_ignore_ascii_case(name))
                        .unwrap()
                        .bytes[0] ^= 1;
                    assert!(proof.cache_rows_for_epoch(&drift).is_err());
                }
                let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
                for row in source
                    .active
                    .iter_mut()
                    .chain(&mut source.staged)
                    .chain(&mut source.params)
                    .chain(&mut source.files)
                {
                    row.creation = stamp.clone();
                    row.modified = stamp.clone();
                }
                let binding = "synthetic owned managed Form facts".to_owned();
                let context =
                    ChangeContext::verified(&source, binding.clone(), profile, false).unwrap();
                let facts = StructuralFacts::verified(
                    &source,
                    binding,
                    BTreeSet::new(),
                    ExtensionInputs {
                        adoptions_read: true,
                        ..Default::default()
                    },
                )
                .unwrap();
                let context = context
                    .with_structural_facts(&source, facts)
                    .unwrap()
                    .with_configuration_registration_absent(true)
                    .with_node_relations(NodeRelationCensus::from_fixture_schema(&source).unwrap());
                let applied = plan_change(&source, &context, &stamp)
                    .unwrap_or_else(|err| panic!("{profile:?}/{from}->{to} portable {err:#}"));
                assert!(applied.output().staged.is_empty() && applied.created_tables().is_empty());
                assert_eq!(applied.output().schema_storage, source.schema_storage);
                assert_eq!(applied.output().published_schema, source.published_schema);
                assert_eq!(
                    logical_stored_row("Params", &applied.output().params, DB_NAMES).unwrap(),
                    logical_stored_row("Params", &source.params, DB_NAMES).unwrap()
                );
                for name in [REGISTRY, HELP_PROPS, SYNONYMS] {
                    assert_eq!(
                        inflate_complete_row(
                            &logical_stored_row("Params", &applied.output().params, name)
                                .unwrap()
                                .unwrap()
                        )
                        .unwrap(),
                        inflate_complete_row(
                            &logical_stored_row("Params", &expectation.params, name)
                                .unwrap()
                                .unwrap()
                        )
                        .unwrap()
                    );
                }
            }
        }
    }

    #[test]
    fn owned_managed_form_refuses_unrelated_or_stale_exact_preimages() {
        use ibcmd_restructure::{
            brace::{Brace, parse_row_strict, serialize_row},
            service_cache::rows::SYNONYMS,
        };
        use ibcmd_restructure_engine::restructure::{
            bootstrap::{ExistingOwnedFormsInput, project_existing_owned_forms},
            caches::{
                help_props::HelpProps,
                slots::{RecordMap, owner_record},
                synonyms::Synonyms,
            },
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let before = owned_form_stage(profile, 1);
            let after = owned_form_stage(profile, 2);
            let source = first_packed(profile, before.clone());
            let service = |name| {
                logical_stored_row("Params", &source.params, name)
                    .unwrap()
                    .unwrap()
            };
            let registry = service(REGISTRY);
            let help = service(HELP_PROPS);
            let synonyms = service(SYNONYMS);
            let project = |next: &BTreeMap<String, Vec<u8>>,
                           registry: &[u8],
                           help: &[u8],
                           synonyms: &[u8]| {
                project_existing_owned_forms(&ExistingOwnedFormsInput {
                    before: &before,
                    effective: next,
                    registry,
                    help_props: help,
                    synonyms,
                    profile,
                })
            };
            assert!(project(&after, &registry, &help, &synonyms).is_ok());
            let id = uuid::Uuid::from_u128(0x817a_f100_0000_4000_8000_0000_0000_0000).to_string();
            let other =
                uuid::Uuid::from_u128(0x817a_f100_0000_4000_8000_0000_0000_0001).to_string();
            let mut corrupt = after.clone();
            corrupt.insert(format!("{id}.0"), vec![0xff]);
            assert!(project(&corrupt, &registry, &help, &synonyms).is_err());
            let stale = String::from_utf8(inflate_complete_row(&registry).unwrap())
                .unwrap()
                .replacen("OwnedForm", "StaleName", 1);
            assert!(
                project(
                    &after,
                    &deflate(stale.as_bytes()).unwrap(),
                    &help,
                    &synonyms
                )
                .is_err()
            );
            let mut properties = HelpProps::parse(&inflate_complete_row(&help).unwrap()).unwrap();
            properties.entries.retain(|entry| entry.key != id);
            assert!(
                project(
                    &after,
                    &registry,
                    &deflate(&properties.render()).unwrap(),
                    &synonyms
                )
                .is_err()
            );
            let mut presentations =
                Synonyms::parse(&inflate_complete_row(&synonyms).unwrap()).unwrap();
            presentations.sections[0].entries.push((
                id.clone(),
                Synonyms::value(&[("ru".into(), "Unexpected".into())]),
            ));
            assert!(
                project(
                    &after,
                    &registry,
                    &help,
                    &deflate(&presentations.render()).unwrap()
                )
                .is_err()
            );
            let config = parse_root_plain(&inflate_complete_row(&after["root"]).unwrap())
                .unwrap()
                .configuration_uuid;
            let root = crate::metadata_model::root::export::configuration_service_facts(
                &parse_row_strict(&inflate_complete_row(&after[&config]).unwrap()).unwrap(),
            )
            .unwrap();
            let owner = &root
                .children
                .iter()
                .find(|(kind, _)| kind == "Catalog")
                .unwrap()
                .1[0];
            for (property, value) in [
                ("CodeLength", Brace::num(7)),
                ("DefaultChoiceForm", Brace::atom(other.clone())),
            ] {
                let mut changed = after.clone();
                let mut tree =
                    parse_row_strict(&inflate_complete_row(&changed[owner]).unwrap()).unwrap();
                let (_, tag) = owner_record(&tree).unwrap();
                let slot = RecordMap::new("Catalog", tag).unwrap().names[property];
                tree.as_list_mut().unwrap()[1].as_list_mut().unwrap()[slot] = value;
                changed.insert(owner.clone(), deflate(&serialize_row(&tree)).unwrap());
                assert!(
                    project(&changed, &registry, &help, &synonyms).is_err(),
                    "{profile:?}/{property}"
                );
            }
        }
    }

    #[test]
    fn owned_nonpersistent_managed_form_refuses_stale_owner_refs_and_presentation() {
        use ibcmd_restructure::{
            brace::{Brace, parse_row_strict, serialize_row},
            service_cache::{
                NONPERSISTENT_FORM_PROPERTIES, REPORT_AUXILIARY_VARIANT_PROPERTY,
                TYPE_DEPENDENCIES_PROPERTY, rows::SYNONYMS,
            },
        };
        use ibcmd_restructure_engine::restructure::{
            bootstrap::{ExistingOwnedFormsInput, project_existing_owned_forms},
            caches::{
                help_props::HelpProps,
                slots::{RecordMap, owner_record},
                synonyms::Synonyms,
            },
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let before = owned_form_stage_for(profile, 1, true);
            let after = owned_form_stage_for(profile, 2, true);
            let source = first_packed(profile, before.clone());
            let service = |name| {
                logical_stored_row("Params", &source.params, name)
                    .unwrap()
                    .unwrap()
            };
            let (registry, help, synonyms) =
                (service(REGISTRY), service(HELP_PROPS), service(SYNONYMS));
            let project = |next: &BTreeMap<String, Vec<u8>>, help: &[u8], synonyms: &[u8]| {
                project_existing_owned_forms(&ExistingOwnedFormsInput {
                    before: &before,
                    effective: next,
                    registry: &registry,
                    help_props: help,
                    synonyms,
                    profile,
                })
            };
            assert!(project(&after, &help, &synonyms).is_ok());
            let config = parse_root_plain(&inflate_complete_row(&after["root"]).unwrap())
                .unwrap()
                .configuration_uuid;
            let root = crate::metadata_model::root::export::configuration_service_facts(
                &parse_row_strict(&inflate_complete_row(&after[&config]).unwrap()).unwrap(),
            )
            .unwrap();
            let owner = &root
                .children
                .iter()
                .find(|(kind, _)| kind == "Report")
                .unwrap()
                .1[0];
            let mut stale = HelpProps::parse(&inflate_complete_row(&help).unwrap()).unwrap();
            let entry = stale
                .entries
                .iter_mut()
                .find(|entry| &entry.key == owner)
                .unwrap();
            let (_, reference) = entry
                .props
                .iter_mut()
                .find(|(key, _)| key == NONPERSISTENT_FORM_PROPERTIES[0].0)
                .unwrap();
            *reference = Brace::List(vec![]);
            assert!(project(&after, &deflate(&stale.render()).unwrap(), &synonyms).is_err());
            let mut stale = HelpProps::parse(&inflate_complete_row(&help).unwrap()).unwrap();
            let entry = stale
                .entries
                .iter_mut()
                .find(|entry| &entry.key == owner)
                .unwrap();
            let (_, dependency) = entry
                .props
                .iter_mut()
                .find(|(key, _)| key == TYPE_DEPENDENCIES_PROPERTY)
                .unwrap();
            *dependency = Brace::List(vec![]);
            assert!(project(&after, &deflate(&stale.render()).unwrap(), &synonyms).is_err());
            let id = uuid::Uuid::from_u128(0x817a_f100_0000_4000_8000_0000_0000_0000).to_string();
            let other =
                uuid::Uuid::from_u128(0x817a_f100_0000_4000_8000_0000_0000_0001).to_string();
            let mut stale = Synonyms::parse(&inflate_complete_row(&synonyms).unwrap()).unwrap();
            stale.sections[0]
                .entries
                .push((id, Synonyms::value(&[("ru".into(), "Unexpected".into())])));
            assert!(project(&after, &help, &deflate(&stale.render()).unwrap()).is_err());
            let mut changed = after.clone();
            let mut tree =
                parse_row_strict(&inflate_complete_row(&changed[owner]).unwrap()).unwrap();
            let (_, tag) = owner_record(&tree).unwrap();
            let property = if profile == BootstrapProfile::Platform85 {
                REPORT_AUXILIARY_VARIANT_PROPERTY
            } else {
                "DefaultSettingsForm"
            };
            let slot = RecordMap::new("Report", tag).unwrap().names[property];
            tree.as_list_mut().unwrap()[1].as_list_mut().unwrap()[slot] = Brace::atom(other);
            changed.insert(owner.clone(), deflate(&serialize_row(&tree)).unwrap());
            assert!(project(&changed, &help, &synonyms).is_err());
        }
    }

    #[test]
    fn wide_owned_template_membership_binds_sql_and_portable_service_effects() {
        exercise_physical_owned_template_membership(true);
    }

    #[test]
    fn distributed_plan_owned_template_requires_registration_transition() {
        use crate::{
            portable::{ChangeContext, StructuralFacts, plan_change},
            restructure::extensions::ExtensionInputs,
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (before, _) = physical_template_stage_with_distribution(profile, 0, true, true);
            let (after, _) = physical_template_stage_with_distribution(profile, 2, true, true);
            let (mut source, _, _) = transition_packed(profile, before, after);
            let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
            let names = staged
                .iter()
                .map(|row| row.name.as_str())
                .collect::<BTreeSet<_>>();
            let active = source
                .active
                .iter()
                .filter(|row| names.contains(row.name.as_str()))
                .map(|row| {
                    let meta = meta(row);
                    (meta.key(), meta)
                })
                .collect();
            assert!(
                bind(&source, profile, &staged, &active)
                    .err()
                    .expect("distributed metadata must be refused")
                    .to_string()
                    .contains("registration service work")
            );
            let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
            for row in source
                .active
                .iter_mut()
                .chain(&mut source.staged)
                .chain(&mut source.params)
                .chain(&mut source.files)
            {
                row.creation = stamp.clone();
                row.modified = stamp.clone();
            }
            let binding = "distributed plan with inconsistent absent table observation".to_owned();
            let context = ChangeContext::verified(&source, binding.clone(), profile, true)
                .unwrap()
                .with_configuration_registration_absent(true)
                .with_node_relations(NodeRelationCensus::from_fixture_schema(&source).unwrap());
            let facts = StructuralFacts::verified(
                &source,
                binding,
                BTreeSet::new(),
                ExtensionInputs {
                    adoptions_read: true,
                    ..Default::default()
                },
            )
            .unwrap();
            let context = context.with_structural_facts(&source, facts).unwrap();
            let refusal = plan_change(&source, &context, &stamp).unwrap_err();
            assert!(
                refusal
                    .to_string()
                    .contains("change-registration transition")
            );
        }
    }

    fn exercise_physical_owned_template_membership(wide: bool) {
        use crate::{
            portable::{ChangeContext, StructuralFacts, plan_change},
            restructure::extensions::ExtensionInputs,
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            for (from, to) in [
                (0, 1),
                (1, 0),
                (0, 2),
                (2, 0),
                (1, 2),
                (2, 1),
                (2, 3),
                (3, 2),
            ] {
                let (a, _) = physical_template_stage_for(profile, from, wide);
                let (b, members) = physical_template_stage_for(profile, to, wide);
                let expectation = first_packed(profile, b.clone());
                let (mut source, added, removed) = transition_packed(profile, a, b);
                assert_eq!(expectation.published_schema, source.published_schema);
                assert_eq!(expectation.schema_storage, source.schema_storage);
                let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
                let names = staged
                    .iter()
                    .map(|row| row.name.as_str())
                    .collect::<BTreeSet<_>>();
                let active = source
                    .active
                    .iter()
                    .filter(|row| names.contains(row.name.as_str()))
                    .map(|row| {
                        let meta = meta(row);
                        (meta.key(), meta)
                    })
                    .collect();
                let ordinary_body_only = !wide && from >= 2 && to >= 2;
                assert_eq!(
                    candidate(&SelectedSnapshot(&source), "synthetic", &staged, &active)
                        .unwrap_or_else(|err| panic!(
                            "SQL routing {profile:?}/{from}->{to}: {err:#}"
                        )),
                    !ordinary_body_only
                );
                let bound = bind(&source, profile, &staged, &active)
                    .unwrap_or_else(|err| panic!("{profile:?}/{from}->{to}: {err:#}"));
                if ordinary_body_only {
                    assert!(bound.is_none());
                    // Both directions and nonempty settled extension facts
                    // are covered by the ordinary-route regression below.
                    continue;
                }
                let proof = bound.expect("physical owned Template plan");
                assert!(proof.resource_lifecycle && !proof.role_lifecycle);
                assert_eq!(proof.added_rows, added);
                assert_eq!(
                    proof.removed_rows.iter().cloned().collect::<BTreeSet<_>>(),
                    removed
                );
                for (owner, id) in members {
                    assert_eq!(proof.descriptors.contains(&owner), (from == 0) != (to == 0));
                    assert_eq!(
                        proof.new_leaf_kinds.get(&id).copied(),
                        (from == 0).then_some("Template")
                    );
                    let body = format!("{id}.0");
                    assert_eq!(
                        proof.optional_leaf_bodies.contains(&body),
                        added.contains(&body)
                    );
                }
                let expected = |name| {
                    inflate_complete_row(
                        &logical_stored_row("Params", &expectation.params, name)
                            .unwrap()
                            .unwrap(),
                    )
                    .unwrap()
                };
                assert_eq!(
                    inflate_complete_row(&proof.registry.bytes).unwrap(),
                    expected(REGISTRY)
                );
                // Ordinary physical-owned Templates do not publish a Report
                // schema reference, so HelpProps must not be rewritten.
                assert!(
                    proof
                        .owned_help_for_epoch(&source.params)
                        .unwrap()
                        .is_none()
                );
                let mut stale = source.params.clone();
                stale
                    .iter_mut()
                    .find(|row| row.name.eq_ignore_ascii_case(HELP_PROPS))
                    .unwrap()
                    .bytes[0] ^= 1;
                assert!(proof.owned_help_for_epoch(&stale).is_err());
                assert_eq!(
                    inflate_complete_row(
                        &logical_stored_row("Params", &source.params, HELP_PROPS)
                            .unwrap()
                            .unwrap()
                    )
                    .unwrap(),
                    expected(HELP_PROPS)
                );
                let mut drifted = staged.clone();
                drifted[0].sha256.clear();
                assert!(bind(&source, profile, &drifted, &active).is_err());
                if wide && from == 0 && to == 1 {
                    let mut stale_nodes = source.clone();
                    let row = stale_nodes
                        .params
                        .iter_mut()
                        .find(|row| {
                            row.name
                                .eq_ignore_ascii_case(ibcmd_restructure::service_cache::DB_NAMES)
                        })
                        .unwrap();
                    let mut names =
                        ibcmd_restructure::names::DbNames::parse_row(&row.bytes).unwrap();
                    names
                        .entries
                        .iter_mut()
                        .find(|entry| entry.kind == ibcmd_restructure::names::EXCHANGE_NODE_KIND)
                        .unwrap()
                        .uuid = uuid::Uuid::new_v4().to_string();
                    row.bytes = deflate(&names.to_text()).unwrap();
                    row.data_size = row.bytes.len() as u64;
                    assert!(bind(&stale_nodes, profile, &staged, &active).is_err());
                }
                let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
                for row in source
                    .active
                    .iter_mut()
                    .chain(&mut source.staged)
                    .chain(&mut source.params)
                    .chain(&mut source.files)
                {
                    row.creation = stamp.clone();
                    row.modified = stamp.clone();
                }
                let binding = "synthetic retained physical owned Template facts".to_owned();
                let context =
                    ChangeContext::verified(&source, binding.clone(), profile, wide).unwrap();
                let facts = StructuralFacts::verified(
                    &source,
                    binding,
                    BTreeSet::new(),
                    ExtensionInputs {
                        adoptions_read: true,
                        ..Default::default()
                    },
                )
                .unwrap();
                let context = context.with_structural_facts(&source, facts).unwrap();
                {
                    assert!(plan_change(&source, &context, &stamp).is_err());
                    assert!(
                        plan_change(
                            &source,
                            &context
                                .clone()
                                .with_configuration_registration_absent(false),
                            &stamp
                        )
                        .is_err()
                    );
                }
                let context = context.with_configuration_registration_absent(true);
                if wide {
                    assert!(plan_change(&source, &context, &stamp).is_err());
                }
                let context = context
                    .with_node_relations(NodeRelationCensus::from_fixture_schema(&source).unwrap());
                let applied = plan_change(&source, &context, &stamp).unwrap();
                assert!(applied.output().staged.is_empty() && applied.created_tables().is_empty());
                assert_eq!(applied.output().schema_storage, source.schema_storage);
                assert_eq!(applied.output().published_schema, source.published_schema);
                for name in [REGISTRY, HELP_PROPS] {
                    assert_eq!(
                        inflate_complete_row(
                            &logical_stored_row("Params", &applied.output().params, name)
                                .unwrap()
                                .unwrap()
                        )
                        .unwrap(),
                        expected(name)
                    );
                }
                for name in &added {
                    assert!(applied.output().active.iter().any(|row| &row.name == name));
                }
                for name in &removed {
                    assert!(!applied.output().active.iter().any(|row| &row.name == name));
                }
            }
        }
    }

    #[test]
    fn retained_owned_template_body_without_nodes_preserves_the_ordinary_route() {
        use crate::{
            portable::{ChangeContext, StructuralFacts, plan_change},
            restructure::extensions::ExtensionInputs,
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            for (from, to) in [(2, 3), (3, 2)] {
                let (before, _) = physical_template_stage_for(profile, from, false);
                let (after, _) = physical_template_stage_for(profile, to, false);
                let expected = after.clone();
                let (mut source, added, removed) = transition_packed(profile, before, after);
                assert!(added.is_empty() && removed.is_empty());
                let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
                let names = staged
                    .iter()
                    .map(|row| row.name.as_str())
                    .collect::<BTreeSet<_>>();
                let active = source
                    .active
                    .iter()
                    .filter(|row| names.contains(row.name.as_str()))
                    .map(|row| {
                        let m = meta(row);
                        (m.key(), m)
                    })
                    .collect();
                // No membership or service delta needs the new structural route.
                assert!(bind(&source, profile, &staged, &active).unwrap().is_none());
                let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
                for row in source
                    .active
                    .iter_mut()
                    .chain(&mut source.staged)
                    .chain(&mut source.params)
                    .chain(&mut source.files)
                {
                    row.creation = stamp.clone();
                    row.modified = stamp.clone();
                }
                let binding = "ordinary body-only edit with a settled extension".to_owned();
                let context =
                    ChangeContext::verified(&source, binding.clone(), profile, false).unwrap();
                let facts = StructuralFacts::verified(
                    &source,
                    binding,
                    BTreeSet::new(),
                    ExtensionInputs {
                        registered: 1,
                        adoptions_read: true,
                        ..Default::default()
                    },
                )
                .unwrap();
                let context = context.with_structural_facts(&source, facts).unwrap();
                let plan = plan_change(&source, &context, &stamp).unwrap();
                assert!(plan.created_tables().is_empty() && plan.output().staged.is_empty());
                assert_eq!(plan.output().schema_storage, source.schema_storage);
                for name in [REGISTRY, HELP_PROPS] {
                    assert_eq!(
                        logical_stored_row("Params", &source.params, name).unwrap(),
                        logical_stored_row("Params", &plan.output().params, name).unwrap()
                    );
                }
                for (name, bytes) in expected.iter().filter(|(name, _)| name.ends_with(".0")) {
                    assert_eq!(
                        logical_stored_row("Config", &plan.output().active, name)
                            .unwrap()
                            .as_ref(),
                        Some(bytes)
                    );
                }
            }
        }
    }

    #[test]
    fn physical_owned_template_membership_refuses_incomplete_body() {
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (before, _) = physical_template_stage(profile, 0);
            let (mut after, members) = physical_template_stage(profile, 2);
            let body = format!("{}.0", members[0].1);
            after.get_mut(&body).unwrap().pop();
            let (source, _, _) = transition_packed(profile, before, after);
            let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
            let names = staged
                .iter()
                .map(|row| row.name.as_str())
                .collect::<BTreeSet<_>>();
            let active = source
                .active
                .iter()
                .filter(|row| names.contains(row.name.as_str()))
                .map(|row| {
                    let meta = meta(row);
                    (meta.key(), meta)
                })
                .collect();
            assert!(matches!(
                bind(&source, profile, &staged, &active),
                Ok(None) | Err(_)
            ));
        }
    }

    #[test]
    fn a_new_common_module_body_must_have_complete_framing() {
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (before, _, _) = resource_stage(profile, FixtureLeaf::Module, true, false, false);
            let (mut after, body, _) =
                resource_stage(profile, FixtureLeaf::Module, true, true, false);
            after.get_mut(&body).unwrap().pop();
            let (source, _, _) = transition_packed(profile, before, after);
            let check = check_change(&source, profile).unwrap();
            assert!(check.needs_restructuring && check.stats.unreadable == 1);
            assert!(
                check.reasons.iter().any(|reason| reason.rule
                    == ibcmd_apply_check::apply_check::RuleId::BodyRowUnreadable)
            );
            let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
            let names = staged
                .iter()
                .map(|row| row.name.as_str())
                .collect::<BTreeSet<_>>();
            let active = source
                .active
                .iter()
                .filter(|row| names.contains(row.name.as_str()))
                .map(|row| {
                    let meta = meta(row);
                    (meta.key(), meta)
                })
                .collect();
            assert!(matches!(
                bind(&source, profile, &staged, &active),
                Ok(None) | Err(_)
            ));
        }
    }

    fn resource_lifecycle_binds_sql_and_shared_postgres_publication(leaf: FixtureLeaf) {
        use crate::{
            portable::{ChangeContext, StructuralFacts, plan_change},
            restructure::extensions::ExtensionInputs,
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let mut transitions = vec![(0, 1), (1, 0), (0, 2), (2, 0), (1, 2), (2, 1)];
            if matches!(leaf, FixtureLeaf::Module | FixtureLeaf::Form) {
                transitions.extend([(2, 3), (3, 2)]);
            }
            for (from, to) in transitions {
                let (before, _, _) = resource_stage(profile, leaf, from > 0, from >= 2, from == 3);
                let (after, body, catalog) =
                    resource_stage(profile, leaf, to > 0, to >= 2, to == 3);
                let expected =
                    matches!(leaf, FixtureLeaf::Form).then(|| first_packed(profile, after.clone()));
                let (mut source, added, removed) = transition_packed(profile, before, after);
                let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
                let names = staged
                    .iter()
                    .map(|r| r.name.as_str())
                    .collect::<BTreeSet<_>>();
                let active = source
                    .active
                    .iter()
                    .filter(|r| names.contains(r.name.as_str()))
                    .map(|r| {
                        let m = meta(r);
                        (m.key(), m)
                    })
                    .collect();
                let proof = bind(&source, profile, &staged, &active)
                    .unwrap_or_else(|err| panic!("{profile:?} {leaf:?} {from}->{to}: {err:#}"))
                    .expect("root resource projection");
                assert!(proof.resource_lifecycle && !proof.role_lifecycle);
                assert_eq!(proof.added_rows, added);
                assert_eq!(
                    proof.removed_rows.iter().cloned().collect::<BTreeSet<_>>(),
                    removed
                );
                assert_eq!(
                    proof.optional_leaf_bodies.contains(&body),
                    added.contains(&body)
                );
                assert_eq!(
                    proof.registry.bytes
                        == logical_stored_row("Params", &source.params, REGISTRY)
                            .unwrap()
                            .unwrap(),
                    from != 0
                        && to != 0
                        && !(matches!(leaf, FixtureLeaf::Form) && (from == 3 || to == 3))
                );
                let mut drifted = staged.clone();
                drifted[0].sha256.clear();
                assert!(bind(&source, profile, &drifted, &active).is_err());
                let epoch = if expected.is_some() {
                    let mut cache_rows = proof.cache_rows_for_epoch(&source.params).unwrap();
                    let help = cache_rows
                        .iter()
                        .position(|row| row.name == HELP_PROPS)
                        .map(|at| cache_rows.remove(at).bytes);
                    cache_rows.push(proof.registry_for_epoch(&source.params).unwrap());
                    let mut earlier = Vec::new();
                    let epoch = super::super::existing_help::compose_cache_epoch_with_projection(
                        &source.params,
                        &mut earlier,
                        help,
                        cache_rows,
                    )
                    .unwrap();
                    assert!(earlier.is_empty());
                    Some(epoch)
                } else {
                    None
                };
                let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
                for row in source
                    .active
                    .iter_mut()
                    .chain(&mut source.staged)
                    .chain(&mut source.params)
                    .chain(&mut source.files)
                {
                    row.creation = stamp.clone();
                    row.modified = stamp.clone();
                }
                let binding = format!("synthetic locked {leaf:?} registry facts");
                let context =
                    ChangeContext::verified(&source, binding.clone(), profile, false).unwrap();
                let facts = StructuralFacts::verified(
                    &source,
                    binding,
                    BTreeSet::new(),
                    ExtensionInputs {
                        adoptions_read: true,
                        ..Default::default()
                    },
                )
                .unwrap();
                let context = context.with_structural_facts(&source, facts).unwrap();
                let plan = plan_change(&source, &context, &stamp).unwrap();
                assert!(plan.output().staged.is_empty() && plan.created_tables().is_empty());
                assert_eq!(plan.output().published_schema, source.published_schema);
                assert_eq!(plan.output().schema_storage, source.schema_storage);
                assert_eq!(
                    logical_stored_row("Params", &plan.output().params, REGISTRY)
                        .unwrap()
                        .unwrap(),
                    proof.registry.bytes
                );
                if let (Some(expected), Some(epoch)) = (&expected, &epoch) {
                    for name in [HELP_PROPS, ibcmd_restructure::service_cache::rows::SYNONYMS] {
                        let prior = logical_stored_row("Params", &source.params, name)
                            .unwrap()
                            .unwrap();
                        let expected = logical_stored_row("Params", &expected.params, name)
                            .unwrap()
                            .unwrap();
                        let actual = logical_stored_row("Params", &plan.output().params, name)
                            .unwrap()
                            .unwrap();
                        assert_eq!(
                            inflate_complete_row(&actual).unwrap(),
                            inflate_complete_row(&expected).unwrap(),
                            "{profile:?} {from}->{to} {name}"
                        );
                        let projected = proof
                            .cache_rows_for_epoch(&source.params)
                            .unwrap()
                            .into_iter()
                            .find(|row| row.name == name)
                            .map_or(prior, |row| row.bytes);
                        assert_eq!(actual, projected);
                        let rewrite = epoch
                            .iter()
                            .find(|row| row.before[0].name.eq_ignore_ascii_case(name))
                            .unwrap();
                        assert_eq!(rewrite.new_bytes, actual);
                        let mut drifted = source.params.clone();
                        drifted
                            .iter_mut()
                            .find(|r| r.name.eq_ignore_ascii_case(name))
                            .unwrap()
                            .bytes[0] ^= 1;
                        assert!(proof.cache_rows_for_epoch(&drifted).is_err());
                    }
                }
                assert_eq!(
                    logical_stored_row("Config", &plan.output().active, &catalog).unwrap(),
                    logical_stored_row("Config", &source.active, &catalog).unwrap()
                );
                for name in &added {
                    assert!(plan.output().active.iter().any(|r| &r.name == name));
                }
                for name in &removed {
                    assert!(!plan.output().active.iter().any(|r| &r.name == name));
                }
            }
        }
    }

    #[test]
    fn existing_registry_membership_binds_sql_rows_and_shared_postgres_publication() {
        use crate::{
            portable::{ChangeContext, StructuralFacts, plan_change},
            restructure::extensions::ExtensionInputs,
        };
        for (profile, palette) in [
            (BootstrapProfile::Platform83, false),
            (BootstrapProfile::Platform85, false),
            (BootstrapProfile::Platform85, true),
        ] {
            for add in [true, false] {
                let (mut source, config, item) = membership_stage(profile, add, false, palette);
                let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
                let names = staged
                    .iter()
                    .map(|row| row.name.as_str())
                    .collect::<BTreeSet<_>>();
                let active = source
                    .active
                    .iter()
                    .filter(|row| names.contains(row.name.as_str()))
                    .map(|row| {
                        let meta = meta(row);
                        (meta.key(), meta)
                    })
                    .collect();
                let proof = bind(&source, profile, &staged, &active).unwrap().unwrap();
                assert_eq!(proof.palette_version_changed, palette);
                assert_eq!(proof.descriptors, BTreeSet::from([config]));
                if add {
                    assert_eq!(proof.added_rows, BTreeSet::from([item.clone()]));
                    assert!(proof.removed_rows.is_empty());
                } else {
                    assert_eq!(proof.removed_rows, vec![item.clone()]);
                    assert!(proof.added_rows.is_empty());
                }
                assert_ne!(proof.registry.bytes, proof.old_registry);
                assert!(proof.guard.contains("Config snapshot preimage changed"));
                let mut drifted = staged.clone();
                drifted[0].sha256.clear();
                assert!(bind(&source, profile, &drifted, &active).is_err());
                if !add {
                    let mut missing = source.clone();
                    missing.staged.retain(|row| row.name != "deleted");
                    assert!(bind(&missing, profile, &staged, &active).is_err());
                }
                if palette {
                    let mut missing = source.clone();
                    missing.staged.retain(|row| row.name != "version");
                    assert!(
                        crate::portable::project_root_registry_stage(&missing, profile).is_err()
                    );
                }
                let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
                for row in source
                    .active
                    .iter_mut()
                    .chain(&mut source.staged)
                    .chain(&mut source.params)
                    .chain(&mut source.files)
                {
                    row.creation = stamp.clone();
                    row.modified = stamp.clone();
                }
                let binding = "synthetic locked membership facts".to_owned();
                let context =
                    ChangeContext::verified(&source, binding.clone(), profile, false).unwrap();
                assert!(plan_change(&source, &context, &stamp).is_err());
                let facts = StructuralFacts::verified(
                    &source,
                    binding,
                    BTreeSet::new(),
                    ExtensionInputs {
                        adoptions_read: true,
                        ..Default::default()
                    },
                )
                .unwrap();
                let context = context.with_structural_facts(&source, facts).unwrap();
                let plan = plan_change(&source, &context, &stamp).unwrap();
                assert!(plan.output().staged.is_empty() && plan.created_tables().is_empty());
                assert_eq!(plan.output().published_schema, source.published_schema);
                assert_eq!(plan.output().schema_storage, source.schema_storage);
                assert_eq!(
                    logical_stored_row("Params", &plan.output().params, REGISTRY)
                        .unwrap()
                        .unwrap(),
                    proof.registry.bytes
                );
                assert_eq!(plan.output().active.iter().any(|row| row.name == item), add);
                assert!(!plan.output().active.iter().any(|row| row.name == "deleted"));
                if palette {
                    assert_eq!(
                        logical_stored_row("Config", &plan.output().active, "version").unwrap(),
                        logical_stored_row("ConfigSave", &source.staged, "version").unwrap()
                    );
                }
            }
        }
    }

    #[test]
    fn removing_a_style_item_cannot_leave_a_retained_style_body_reference() {
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (source, _, _) = membership_stage(profile, false, true, false);
            let check = check_change(&source, profile).unwrap();
            assert!(crate::portable::registry_membership_candidate(&check));
            assert!(
                crate::portable::project_root_registry_stage(&source, profile).is_err(),
                "a retained Style body still references the removed StyleItem"
            );
        }
    }

    const SESSION_PROBE: &str = "817b0000-0000-4000-8000-000000000081";
    const NUMERATOR_PROBE: &str = "817b0000-0000-4000-8000-000000000082";

    fn parameter_numerator_fixture(
        profile: BootstrapProfile,
        parameter_length: u32,
        number_length: u32,
    ) -> BTreeMap<String, Vec<u8>> {
        use ibcmd_metadata_model::metadata_model::root;
        let (dialect, empty) = match profile {
            BootstrapProfile::Platform83 => ("2.20", "empty-xml-8.3.27"),
            BootstrapProfile::Platform85 => ("2.21", "empty-xml-8.5.1"),
        };
        let scaffold = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/file-infobase")
            .join(empty);
        let anchor = PathBuf::from("retained-parameter-numerator");
        let config = fs::read_to_string(scaffold.join("Configuration.xml"))
            .unwrap()
            .replace("</ChildObjects>", "<SessionParameter>ProbeSession</SessionParameter><DocumentNumerator>ProbeNumber</DocumentNumerator></ChildObjects>");
        let wrap = |kind: &str, id: &str, name: &str, properties: &str| {
            format!(r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xs="http://www.w3.org/2001/XMLSchema" version="{dialect}"><{kind} uuid="{id}"><Properties><Name>{name}</Name><Synonym/><Comment/>{properties}</Properties></{kind}></MetaDataObject>"#).into_bytes()
        };
        let files = vec![
            (
                anchor.join("Configuration.xml"),
                Arc::new(config.as_bytes().to_vec()),
            ),
            (
                anchor.join("Languages/Русский.xml"),
                Arc::new(fs::read(scaffold.join("Languages/Русский.xml")).unwrap()),
            ),
            (
                anchor.join("SessionParameters/ProbeSession.xml"),
                Arc::new(wrap(
                    "SessionParameter",
                    SESSION_PROBE,
                    "ProbeSession",
                    &format!(
                        "<Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>{parameter_length}</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers></Type>"
                    ),
                )),
            ),
            (
                anchor.join("DocumentNumerators/ProbeNumber.xml"),
                Arc::new(wrap(
                    "DocumentNumerator",
                    NUMERATOR_PROBE,
                    "ProbeNumber",
                    &format!(
                        "<NumberType>String</NumberType><NumberLength>{number_length}</NumberLength><NumberAllowedLength>Variable</NumberAllowedLength><NumberPeriodicity>Nonperiodical</NumberPeriodicity><CheckUnique>true</CheckUnique>"
                    ),
                )),
            ),
        ];
        let context = DescriptorContext::with_files(&anchor, dialect, &files).unwrap();
        let facts = root::configuration_facts(config.as_bytes()).unwrap();
        let mut packed = BTreeMap::from([
            ("root".into(), deflate(&root::root_row(&facts)).unwrap()),
            (
                "version".into(),
                deflate(&root::version_row(&facts).unwrap()).unwrap(),
            ),
        ]);
        for entry in context.index.objects.values() {
            let xml = &files
                .iter()
                .find(|(path, _)| path == &entry.path)
                .unwrap()
                .1;
            packed.insert(
                entry.uuid.clone(),
                deflate(&compile_descriptor(&entry.kind, &entry.path, xml, &context).unwrap())
                    .unwrap(),
            );
        }
        let names = packed.keys().cloned().collect::<Vec<_>>();
        packed.insert(
            "versions".into(),
            deflate(&root::versions_row(&names, || {
                uuid::Uuid::new_v4().to_string()
            }))
            .unwrap(),
        );
        packed
    }

    #[test]
    fn retained_session_parameter_and_numerator_bind_exact_leaf_and_service_preimages() {
        use crate::{
            portable::{ChangeContext, StructuralFacts, plan_change},
            restructure::extensions::ExtensionInputs,
        };
        use ibcmd_restructure::service_cache::{CACHE_ORDER, DB_NAMES};
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            for (from, to, owners) in [
                (
                    (10, 11),
                    (11, 11),
                    BTreeSet::from([SESSION_PROBE.to_owned()]),
                ),
                (
                    (11, 11),
                    (11, 12),
                    BTreeSet::from([NUMERATOR_PROBE.to_owned()]),
                ),
                (
                    (11, 12),
                    (10, 11),
                    BTreeSet::from([SESSION_PROBE.to_owned(), NUMERATOR_PROBE.to_owned()]),
                ),
            ] {
                let before = parameter_numerator_fixture(profile, from.0, from.1);
                let after = parameter_numerator_fixture(profile, to.0, to.1);
                let expected = first_packed(profile, after.clone());
                let (mut source, added, removed) = transition_packed(profile, before, after);
                assert!(added.is_empty() && removed.is_empty());
                let check = check_change(&source, profile).unwrap();
                assert!(check.needs_restructuring && !check.reasons.is_empty());
                let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
                let names = staged
                    .iter()
                    .map(|r| r.name.as_str())
                    .collect::<BTreeSet<_>>();
                let active = source
                    .active
                    .iter()
                    .filter(|r| names.contains(r.name.as_str()))
                    .map(|r| {
                        let m = meta(r);
                        (m.key(), m)
                    })
                    .collect();
                let proof = bind(&source, profile, &staged, &active)
                    .unwrap_or_else(|error| panic!("{profile:?} {from:?}->{to:?}: {error:#}"))
                    .expect("retained typed storage-neutral property must be admitted");
                assert_eq!(proof.descriptors, owners);
                proof
                    .gate_reasons()
                    .expect("retained exact property reason proof")
                    .require_source(&source)
                    .unwrap();
                assert_eq!(proof.registry.bytes, proof.old_registry);
                // No real relation is introduced by either root leaf.
                let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
                for row in source
                    .active
                    .iter_mut()
                    .chain(&mut source.staged)
                    .chain(&mut source.params)
                    .chain(&mut source.files)
                {
                    row.creation = stamp.clone();
                    row.modified = stamp.clone();
                }
                let binding = "held property-leaf preimage".to_owned();
                let context = ChangeContext::verified(&source, binding.clone(), profile, false)
                    .unwrap()
                    .with_configuration_registration_absent(true)
                    .with_node_relations(NodeRelationCensus::from_fixture_schema(&source).unwrap())
                    .with_structural_facts(
                        &source,
                        StructuralFacts::verified(
                            &source,
                            binding,
                            BTreeSet::new(),
                            ExtensionInputs {
                                adoptions_read: true,
                                ..Default::default()
                            },
                        )
                        .unwrap(),
                    )
                    .unwrap();
                let plan = plan_change(&source, &context, &stamp).unwrap();
                assert!(plan.created_tables().is_empty() && plan.output().staged.is_empty());
                assert_eq!(plan.output().published_schema, source.published_schema);
                assert_eq!(plan.output().schema_storage, source.schema_storage);
                for name in CACHE_ORDER.iter().copied().chain([DB_NAMES]) {
                    assert_eq!(
                        logical_stored_row("Params", &plan.output().params, name).unwrap(),
                        logical_stored_row("Params", &source.params, name).unwrap(),
                        "{name}"
                    );
                    assert_eq!(
                        inflate_complete_row(
                            &logical_stored_row("Params", &plan.output().params, name)
                                .unwrap()
                                .unwrap()
                        )
                        .unwrap(),
                        inflate_complete_row(
                            &logical_stored_row("Params", &expected.params, name)
                                .unwrap()
                                .unwrap()
                        )
                        .unwrap(),
                        "first-publication payload differs for {name}"
                    );
                }
            }
        }
    }

    #[test]
    fn retained_property_leaf_refuses_separate_service_and_allocation_dependencies() {
        use ibcmd_restructure::{
            brace::{Brace, parse_row_strict, serialize_row},
            names::{ATTRIBUTE_FIELD_KIND, DbNames, NameEntry},
            service_cache::{CACHE_ORDER, DB_NAMES, rows::HELP_PROPS},
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (source, _, _) = transition_packed(
                profile,
                parameter_numerator_fixture(profile, 10, 11),
                parameter_numerator_fixture(profile, 11, 12),
            );
            let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
            let names = staged
                .iter()
                .map(|r| r.name.as_str())
                .collect::<BTreeSet<_>>();
            let active = source
                .active
                .iter()
                .filter(|r| names.contains(r.name.as_str()))
                .map(|r| {
                    let m = meta(r);
                    (m.key(), m)
                })
                .collect();
            let replace = |s: &mut ConfigurationSnapshot, name: &str, bytes: Vec<u8>| {
                let pos = s
                    .params
                    .iter()
                    .position(|r| r.name.eq_ignore_ascii_case(name))
                    .unwrap();
                let mut row = s.params[pos].clone();
                assert_eq!(row.part, 0);
                row.bytes = bytes;
                row.data_size = row.bytes.len() as u64;
                s.params.retain(|r| !r.name.eq_ignore_ascii_case(name));
                s.params.push(row);
            };
            let refused = |s: &ConfigurationSnapshot, message: &str| {
                let error = bind(s, profile, &staged, &active)
                    .err()
                    .expect("must fail closed");
                assert!(
                    format!("{error:#}").contains(message),
                    "{profile:?}: {error:#}"
                );
            };
            let mut allocated = source.clone();
            let mut allocation = DbNames::parse_row(
                &logical_stored_row("Params", &source.params, DB_NAMES)
                    .unwrap()
                    .unwrap(),
            )
            .unwrap();
            allocation.max += 1;
            allocation.entries.push(NameEntry {
                uuid: SESSION_PROBE.into(),
                kind: ATTRIBUTE_FIELD_KIND.into(),
                number: allocation.max,
            });
            replace(&mut allocated, DB_NAMES, allocation.to_row().unwrap());
            refused(&allocated, "DBNames allocation");

            let mut missing = source.clone();
            missing
                .params
                .retain(|r| !r.name.eq_ignore_ascii_case(CACHE_ORDER[0]));
            refused(&missing, "service-cache inventory");

            let mut foreign = source.clone();
            let mut unrelated = source
                .params
                .iter()
                .find(|r| r.name.eq_ignore_ascii_case(HELP_PROPS))
                .unwrap()
                .clone();
            unrelated.name = "retained-property-unknown.si".into();
            foreign.params.push(unrelated);
            refused(&foreign, "service-cache inventory");

            let mut linked = source.clone();
            let cache = logical_stored_row("Params", &source.params, HELP_PROPS)
                .unwrap()
                .unwrap();
            let mut tree = parse_row_strict(&inflate_complete_row(&cache).unwrap()).unwrap();
            let Brace::List(children) = &mut tree else {
                panic!("expected service list")
            };
            children.push(Brace::atom(NUMERATOR_PROBE));
            replace(
                &mut linked,
                HELP_PROPS,
                deflate(&serialize_row(&tree)).unwrap(),
            );
            refused(&linked, "separate service dependency");
        }
    }

    #[test]
    fn retained_sql_descriptor_edit_binds_actual_registry_and_both_physical_censuses() {
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (source, owner) = style_edit_stage(profile, false);
            let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
            let names = staged
                .iter()
                .map(|r| r.name.as_str())
                .collect::<BTreeSet<_>>();
            let active = source
                .active
                .iter()
                .filter(|r| names.contains(r.name.as_str()))
                .map(|r| {
                    let m = meta(r);
                    (m.key(), m)
                })
                .collect();
            let proof = bind(&source, profile, &staged, &active)
                .unwrap()
                .expect("retained root leaf SQL scope must be admitted");
            assert_eq!(proof.descriptors, BTreeSet::from([owner]));
            assert_eq!(proof.registry.name, REGISTRY);
            assert_eq!(
                proof.registry.bytes,
                crate::snapshot::logical_stored_row("Params", &source.params, REGISTRY)
                    .unwrap()
                    .unwrap()
            );
            assert!(
                proof.guard.contains("ConfigSave snapshot preimage changed")
                    && proof.guard.contains("DBSchema snapshot changed")
                    && proof.guard.contains("_ExtensionsInfoNGS")
            );
            for table in EXTENSION_STATE_TABLES {
                assert!(
                    proof
                        .guard
                        .contains(&format!("FROM dbo.{table} WITH(TABLOCKX,HOLDLOCK)"))
                );
            }
            let mut drifted = staged.clone();
            drifted[0].sha256.clear();
            assert!(bind(&source, profile, &drifted, &active).is_err());
            let mut changed = active.clone();
            changed.values_mut().next().unwrap().modified = "4026-12-04 01:02:04.000".into();
            assert!(bind(&source, profile, &staged, &changed).is_err());
            let mut orphan = source.clone();
            let mut other = orphan.schema_storage[0].clone();
            other.id = 2;
            orphan.schema_storage.push(other);
            assert!(bind(&orphan, profile, &staged, &active).is_err());
        }
    }

    #[test]
    fn retained_sql_header_and_property_edit_composes_the_exact_registry_into_the_epoch() {
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (source, owner) = style_edit_stage(profile, true);
            let staged = source.staged.iter().map(meta).collect::<Vec<_>>();
            let names = staged
                .iter()
                .map(|r| r.name.as_str())
                .collect::<BTreeSet<_>>();
            let active = source
                .active
                .iter()
                .filter(|r| names.contains(r.name.as_str()))
                .map(|r| {
                    let m = meta(r);
                    (m.key(), m)
                })
                .collect();
            let proof = bind(&source, profile, &staged, &active).unwrap().unwrap();
            assert_eq!(proof.descriptors, BTreeSet::from([owner]));
            assert_eq!(proof.header_changes, 1);
            let registry = proof.registry_for_epoch(&source.params).unwrap();
            assert_ne!(registry.bytes, proof.old_registry);
            let mut earlier = Vec::new();
            let composed = super::super::existing_help::compose_cache_epoch_with_projection(
                &source.params,
                &mut earlier,
                None,
                vec![registry.clone()],
            )
            .unwrap();
            assert!(earlier.is_empty());
            let update = composed
                .iter()
                .find(|r| r.before[0].name.eq_ignore_ascii_case(REGISTRY))
                .unwrap();
            assert_eq!(update.new_bytes, registry.bytes);
            assert_eq!(
                update
                    .before
                    .iter()
                    .flat_map(|r| r.bytes.iter().copied())
                    .collect::<Vec<_>>(),
                proof.old_registry
            );
            assert!(update.set_creation);
            let versions = composed
                .iter()
                .find(|r| r.before[0].name.eq_ignore_ascii_case(SI_VERSIONS))
                .unwrap();
            assert_ne!(versions.new_bytes, versions.before[0].bytes);
            assert!(!versions.set_creation);
            let mut drifted = source.params.clone();
            drifted
                .iter_mut()
                .find(|r| r.name.eq_ignore_ascii_case(REGISTRY))
                .unwrap()
                .bytes[0] ^= 1;
            assert!(proof.registry_for_epoch(&drifted).is_err());
        }
    }

    #[test]
    fn retained_leaf_shared_postgres_plan_preserves_schema_and_requires_bound_extension_facts() {
        use crate::{
            portable::{ChangeContext, StructuralFacts, plan_change},
            restructure::extensions::ExtensionInputs,
        };
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (mut source, _) = style_edit_stage(profile, true);
            let stamp = StoredTimestamp::PostgreSql("4026-12-04 01:02:03".into());
            for row in source
                .active
                .iter_mut()
                .chain(&mut source.staged)
                .chain(&mut source.params)
                .chain(&mut source.files)
            {
                row.creation = stamp.clone();
                row.modified = stamp.clone();
            }
            let binding = "synthetic PostgreSQL locked preimage".to_owned();
            let now = StoredTimestamp::PostgreSql("4026-12-04 01:03:00".into());
            let context =
                ChangeContext::verified(&source, binding.clone(), profile, false).unwrap();
            assert!(plan_change(&source, &context, &now).is_err());
            let fact = |extensions| {
                StructuralFacts::verified(&source, binding.clone(), BTreeSet::new(), extensions)
                    .unwrap()
            };
            let empty = ExtensionInputs {
                adoptions_read: true,
                ..Default::default()
            };
            let context = context
                .with_structural_facts(&source, fact(empty.clone()))
                .unwrap();
            let plan = plan_change(&source, &context, &now).unwrap();
            let projection =
                crate::portable::project_root_registry_stage(&source, profile).unwrap();
            assert!(plan.output().staged.is_empty());
            assert!(plan.created_tables().is_empty());
            assert_eq!(plan.output().published_schema, source.published_schema);
            assert_eq!(plan.output().schema_storage, source.schema_storage);
            assert_eq!(
                crate::snapshot::logical_stored_row("Params", &plan.output().params, REGISTRY)
                    .unwrap()
                    .unwrap(),
                projection.registry.registry.bytes
            );
            let busy = ExtensionInputs {
                schema_busy: Some("orphan extension transition".into()),
                ..empty
            };
            let context = ChangeContext::verified(&source, binding.clone(), profile, false)
                .unwrap()
                .with_structural_facts(&source, fact(busy))
                .unwrap();
            assert!(plan_change(&source, &context, &now).is_err());
        }
    }
}
