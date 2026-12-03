//! Immutable root-leaf registry projection of a real staged generation.
//! It is not an apply executor and grants no permission to publish security,
//! runtime, schema or extension changes.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_apply_check::apply_check::{ObjectOp, RuleId, Verdict};
use ibcmd_compiler_families::compiler::bodies::rights::initial::Layout as Role;
use ibcmd_module_blob::DeletedEntryKind;
use ibcmd_restructure::service_cache::{
    CONFIGURATION_KIND, configuration_rows as rows, rows::REGISTRY,
};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapProfile, ExistingRootRegistryInput, ExistingRootRegistryProjection, RootLeafService,
    is_registry_only_root_leaf_kind, project_existing_root_registry,
};

use super::check::Rows;
use crate::snapshot::{ActiveConfiguration, ConfigurationSnapshot};

#[derive(Debug)]
pub struct RootRegistryStageProjection {
    source_fingerprint: [u8; 32],
    pub registry: ExistingRootRegistryProjection,
    pub added_rows: BTreeSet<String>,
    pub removed_rows: BTreeSet<String>,
    pub palette_version_changed: bool,
    /// Keep the measured staging protocol kinds separate from physical rows.
    pub deleted_entries: Vec<(String, DeletedEntryKind)>,
}

impl RootRegistryStageProjection {
    pub fn source_fingerprint(&self) -> [u8; 32] {
        self.source_fingerprint
    }
}

/// Nonstructural retained leaf candidates still need the complete source
/// projection. A harmless checker result alone is not a service plan.
pub(crate) fn retained_leaf_candidate(verdict: &Verdict) -> bool {
    if verdict.needs_restructuring
        || !verdict.is_conclusive()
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
                && object.class.is_none()
                && is_registry_only_root_leaf_kind(&object.kind)
        })
}

/// Bind the exact changed descriptor census to the full stored leaf graph.
/// This route admits neither membership, default roles, nor runtime state.
pub(crate) fn admit_retained_leaves(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    verdict: &Verdict,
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
        if let (
            RootLeafService::RoleSecurity { has_body: before },
            RootLeafService::RoleSecurity { has_body: after },
        ) = (&change.before.service, &change.after.service)
            && before != after
        {
            let body = format!("{}.{}", change.before.uuid, Role::BODY_SUFFIX);
            if *after {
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
