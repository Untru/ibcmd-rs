//! Exact ordinary staging admission for retained-owner Template effects.
use anyhow::{Context, Result, ensure};
use ibcmd_apply_check::apply_check::{ObjectOp, RuleId, Verdict};
use ibcmd_module_blob::DeletedEntryKind;
use ibcmd_restructure::service_cache::{REPORT_KIND, TEMPLATE_KIND, configuration_rows, rows};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapProfile, ExistingOwnedTemplatesInput, ExistingOwnedTemplatesProjection,
    ExistingResourceInventory, owned_template_owner_supported, project_existing_owned_templates,
};
use std::collections::{BTreeMap, BTreeSet};

use super::{check::Rows, root_registry::ordinary_stage_inventory};
use crate::snapshot::ConfigurationSnapshot;

pub(crate) struct OwnedTemplateStage {
    pub(crate) proof: ExistingOwnedTemplatesProjection,
    source: [u8; 32],
}

/// Node tables exist even for ordinary non-distributed plans. Match their
/// complete DBNames census to the same descriptor proof; the executor must
/// additionally establish physical absence of both configuration-change
/// registration relations under its publication lock.
pub(crate) fn registrationless_owned_template_scope(
    source: &ConfigurationSnapshot,
    proof: &ExistingOwnedTemplatesProjection,
) -> Result<bool> {
    let Some(expected) = &proof.registration_free_node_ids else {
        return Ok(false);
    };
    if source.params.iter().any(|row| {
        row.name.to_ascii_lowercase().starts_with(
            &ibcmd_restructure::service_cache::DB_NAMES_EXTENSION_PREFIX.to_ascii_lowercase(),
        )
    }) {
        return Ok(false);
    }
    let bytes = Rows::new(&source.params)
        .stored(ibcmd_restructure::service_cache::DB_NAMES)
        .context("owned Template DBNames absent")?;
    use ibcmd_restructure::names::{CONFIG_CHANGE_REGISTER_KIND, DbNames, EXCHANGE_NODE_KIND};
    let names =
        DbNames::parse(&ibcmd_restructure::configuration_service::inflate_complete_row(&bytes)?)?;
    let mut ids = BTreeSet::new();
    let mut numbers = BTreeSet::new();
    for entry in names.entries {
        if entry.kind == CONFIG_CHANGE_REGISTER_KIND {
            return Ok(false);
        }
        if entry.kind == EXCHANGE_NODE_KIND
            && (entry.number == 0 || !ids.insert(entry.uuid) || !numbers.insert(entry.number))
        {
            return Ok(false);
        }
    }
    Ok(&ids == expected)
}

impl OwnedTemplateStage {
    pub(crate) fn source_fingerprint(&self) -> [u8; 32] {
        self.source
    }
}

fn deletion(reason: &ibcmd_apply_check::apply_check::Reason) -> bool {
    reason.rule == RuleId::DeletedRowNotEmpty
        && reason
            .file_name
            .eq_ignore_ascii_case(configuration_rows::DELETED)
}

pub(crate) fn admit_owned_templates(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    verdict: &mut Verdict,
    require_retained_body_proof: bool,
) -> Result<Option<OwnedTemplateStage>> {
    if verdict.incomplete
        || verdict.stats.unreadable != 0
        || verdict.stats.format_upgrades != 0
        || verdict.stats.eds_service_changes != 0
        || verdict.needs_restructuring == verdict.reasons.is_empty()
        || !verdict.reasons.iter().all(deletion)
    {
        return Ok(None);
    }
    let changed = verdict
        .objects
        .iter()
        .filter(|object| object.changes != 0)
        .collect::<Vec<_>>();
    if changed.iter().any(|object| {
        object.class.is_some()
            || !(owned_template_owner_supported(&object.kind) || object.kind == TEMPLATE_KIND)
    }) {
        return Ok(None);
    }
    let has_template = changed.iter().any(|object| object.kind == TEMPLATE_KIND);
    let schema_reference = verdict.notes.iter().any(|note| matches!(&note.evidence, ibcmd_apply_check::apply_check::NoteEvidence::Descriptor { kind, path, .. } if kind == REPORT_KIND && path.iter().any(|segment| segment.name == ibcmd_restructure::service_cache::REPORT_MAIN_SCHEMA_PROPERTY)));
    let membership_delta = verdict.stats.added_files != 0 || verdict.stats.removed_files != 0;
    let body_hint =
        ibcmd_metadata_model::metadata_model::bodies_rows::body_row_suffix(TEMPLATE_KIND)
            .and_then(|suffix| {
                ibcmd_apply_check::apply_check::roles::body_role(TEMPLATE_KIND, suffix)
            })
            .is_some_and(|role| verdict.stats.body_rows_by_role.contains_key(role.name));
    let retained_body_only = body_hint && changed.is_empty() && !membership_delta;
    if retained_body_only && !require_retained_body_proof {
        // Existing typed copy has no registry or node side effect. Do not
        // impose a structural/empty-extension scope where it is not needed.
        return Ok(None);
    }
    if !has_template && !schema_reference && !membership_delta && !retained_body_only {
        return Ok(None);
    }
    let inventory = ordinary_stage_inventory(source)?;
    let has_body_delta = if has_template || schema_reference {
        false
    } else {
        let old = ExistingResourceInventory::from_effective(&inventory.before, profile)?;
        let new = ExistingResourceInventory::from_effective(&inventory.after, profile)?;
        let mut delta = inventory
            .added_rows
            .iter()
            .any(|name| new.kind(name) == Some(TEMPLATE_KIND))
            || inventory
                .removed_rows
                .iter()
                .any(|name| old.kind(name) == Some(TEMPLATE_KIND));
        if retained_body_only {
            use ibcmd_restructure::configuration_service::inflate_complete_row;
            for (name, next) in &inventory.after {
                if [configuration_rows::VERSIONS, configuration_rows::DELETED]
                    .contains(&name.as_str())
                {
                    continue;
                }
                let Some(previous) = inventory.before.get(name) else {
                    return Ok(None);
                };
                if previous == next {
                    continue;
                }
                if old.kind(name) == Some(TEMPLATE_KIND) && new.kind(name) == Some(TEMPLATE_KIND) {
                    delta |= inflate_complete_row(previous)? != inflate_complete_row(next)?;
                } else {
                    // Existing mixed body-copy routes retain their previous
                    // admission. This proof only owns retained Templates.
                    let same = inflate_complete_row(previous)
                        .ok()
                        .zip(inflate_complete_row(next).ok())
                        .is_some_and(|(a, b)| a == b);
                    if !same {
                        return Ok(None);
                    }
                }
            }
        }
        delta
    };
    if !has_template && !has_body_delta && !schema_reference {
        return Ok(None);
    }
    let params = Rows::new(&source.params);
    let registry = params
        .stored(rows::REGISTRY)
        .context("owned Template registry row missing")?;
    let help_props = params
        .stored(rows::HELP_PROPS)
        .context("owned Template HelpProps row missing")?;
    let proof = project_existing_owned_templates(&ExistingOwnedTemplatesInput {
        before: &inventory.before,
        effective: &inventory.after,
        registry: &registry,
        help_props: &help_props,
        profile,
    })?;
    ensure!(
        proof.added_rows == inventory.added_rows && proof.removed_rows == inventory.removed_rows,
        "owned Template lifecycle version/physical deltas differ"
    );
    ensure!(
        inventory
            .deleted_entries
            .iter()
            .all(|(name, kind)| *kind == DeletedEntryKind::PhysicalRow
                || (proof.changed_templates.contains(name) && proof.removed_rows.contains(name))),
        "owned Template lifecycle has an unrelated metadata deletion"
    );
    ensure!(
        verdict.reasons.is_empty() || !proof.removed_rows.is_empty(),
        "owned Template checker deletion has no proven removal"
    );
    let mut descriptors = proof
        .owner_descriptors
        .iter()
        .map(|id| (id.clone(), ObjectOp::Changed))
        .collect::<BTreeMap<_, _>>();
    for id in &proof.changed_templates {
        let op = if proof.added_rows.contains(id) {
            ObjectOp::Added
        } else if proof.removed_rows.contains(id) {
            ObjectOp::Removed
        } else {
            ObjectOp::Changed
        };
        ensure!(
            descriptors.insert(id.clone(), op).is_none(),
            "owned Template is aliased to an owner descriptor"
        );
    }
    let mut seen_owners = BTreeSet::new();
    for object in changed {
        let id = object.file_name.to_ascii_lowercase();
        let expected_kind = if proof.changed_templates.contains(&id) {
            object.kind == TEMPLATE_KIND
        } else {
            owned_template_owner_supported(&object.kind) && seen_owners.insert(id.clone())
        };
        ensure!(
            expected_kind && descriptors.remove(&id) == Some(object.op),
            "checker names an unrelated owned Template descriptor {}",
            object.file_name
        );
    }
    ensure!(
        descriptors.is_empty(),
        "checker misses proved owned Template descriptors"
    );
    verdict.reasons.clear();
    verdict.needs_restructuring = false;
    Ok(Some(OwnedTemplateStage {
        proof,
        source: source.fingerprint()?,
    }))
}
