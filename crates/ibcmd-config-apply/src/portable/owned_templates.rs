//! Exact ordinary staging admission for retained-owner Template effects.
use anyhow::{Context, Result, ensure};
use ibcmd_apply_check::apply_check::{ObjectOp, RuleId, Verdict};
use ibcmd_module_blob::DeletedEntryKind;
use ibcmd_restructure::service_cache::{
    DATA_PROCESSOR_KIND, REPORT_KIND, TEMPLATE_KIND, configuration_rows, rows,
};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapProfile, ExistingOwnedTemplatesInput, ExistingOwnedTemplatesProjection,
    ExistingResourceInventory, project_existing_owned_templates,
};
use std::collections::{BTreeMap, BTreeSet};

use super::{check::Rows, root_registry::ordinary_stage_inventory};
use crate::snapshot::ConfigurationSnapshot;

pub(crate) struct OwnedTemplateStage {
    pub(crate) proof: ExistingOwnedTemplatesProjection,
    source: [u8; 32],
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
            || !matches!(
                object.kind.as_str(),
                REPORT_KIND | DATA_PROCESSOR_KIND | TEMPLATE_KIND
            )
    }) {
        return Ok(None);
    }
    let has_template = changed.iter().any(|object| object.kind == TEMPLATE_KIND);
    let schema_reference = verdict.notes.iter().any(|note| matches!(&note.evidence, ibcmd_apply_check::apply_check::NoteEvidence::Descriptor { kind, path, .. } if kind == REPORT_KIND && path.iter().any(|segment| segment.name == ibcmd_restructure::service_cache::REPORT_MAIN_SCHEMA_PROPERTY)));
    let membership_delta = verdict.stats.added_files != 0 || verdict.stats.removed_files != 0;
    if !has_template && !schema_reference && !membership_delta {
        return Ok(None);
    }
    let inventory = ordinary_stage_inventory(source)?;
    let has_body_delta = if has_template || schema_reference || !membership_delta {
        false
    } else {
        let old = ExistingResourceInventory::from_effective(&inventory.before, profile)?;
        let new = ExistingResourceInventory::from_effective(&inventory.after, profile)?;
        inventory
            .added_rows
            .iter()
            .any(|name| new.kind(name) == Some(TEMPLATE_KIND))
            || inventory
                .removed_rows
                .iter()
                .any(|name| old.kind(name) == Some(TEMPLATE_KIND))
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
            matches!(object.kind.as_str(), REPORT_KIND | DATA_PROCESSOR_KIND)
                && seen_owners.insert(id.clone())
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
