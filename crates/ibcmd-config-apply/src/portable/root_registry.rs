//! Immutable root-leaf registry projection of a real staged generation.
//! It is not an apply executor and grants no permission to publish security,
//! runtime, schema or extension changes.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::bodies::rights::initial::Layout as Role;
use ibcmd_module_blob::DeletedEntryKind;
use ibcmd_restructure::service_cache::{configuration_rows as rows, rows::REGISTRY};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapProfile, ExistingRootRegistryInput, ExistingRootRegistryProjection, RootLeafService,
    project_existing_root_registry,
};

use super::check::Rows;
use crate::snapshot::{ActiveConfiguration, ConfigurationSnapshot};

#[derive(Debug)]
pub struct RootRegistryStageProjection {
    source_fingerprint: [u8; 32],
    pub registry: ExistingRootRegistryProjection,
    pub added_rows: BTreeSet<String>,
    pub removed_rows: BTreeSet<String>,
    /// Keep the measured staging protocol kinds separate from physical rows.
    pub deleted_entries: Vec<(String, DeletedEntryKind)>,
}

impl RootRegistryStageProjection {
    pub fn source_fingerprint(&self) -> [u8; 32] {
        self.source_fingerprint
    }
}

/// Bind the proposed cache edit to complete active/staged logical rows and
/// their exact versions/deletion census. Backend callers must still prove
/// physical publication and all typed side effects against this snapshot.
pub fn project_root_registry_stage(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
) -> Result<RootRegistryStageProjection> {
    let state = source.validate()?;
    let ActiveConfiguration::Applied(active) = state.active else {
        anyhow::bail!("root registry stage requires an applied generation");
    };
    let staged = state.staged.context("root registry stage is absent")?;
    let old = Rows::new(&source.active);
    let pending = Rows::new(&source.staged);
    let params = Rows::new(&source.params);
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
    let active_registry = params
        .stored(REGISTRY)
        .context("root registry service row absent")?;
    let registry = project_existing_root_registry(&ExistingRootRegistryInput {
        before: &before,
        effective: &after,
        registry: &active_registry,
        profile,
    })?;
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
        if let (
            RootLeafService::RoleSecurity { has_body: before },
            RootLeafService::RoleSecurity { has_body: after },
        ) = (&change.before.service, &change.after.service)
        {
            if before != after {
                let body = format!("{}.{}", change.before.uuid, Role::BODY_SUFFIX);
                if *after {
                    added_bodies.insert(body);
                } else {
                    removed_bodies.insert(body);
                }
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
        added_rows,
        removed_rows,
        deleted_entries,
    })
}
