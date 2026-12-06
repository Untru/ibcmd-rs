//! Ordinary stage admission for a measured retained managed Form cohort.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_apply_check::apply_check::{NoteEvidence, ObjectOp, RuleId, Verdict};
use ibcmd_metadata_model::metadata_model::root::export::configuration_service_facts;
use ibcmd_module_blob::DeletedEntryKind;
use ibcmd_restructure::{
    brace::parse_row_strict,
    configuration_service::{inflate_complete_row, parse_root_plain},
    service_cache::{FORM_KIND, configuration_rows, rows},
};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapProfile, ExistingOwnedFormsInput, ExistingOwnedFormsProjection,
    owned_form_body_suffix, owned_form_members, owned_form_owner_supported,
    owned_form_reference_property, owned_form_root_footer_refresh, project_existing_owned_forms,
};

use super::{check::Rows, root_registry::ordinary_stage_inventory};
use crate::snapshot::ConfigurationSnapshot;

pub(crate) struct OwnedFormStage {
    pub(crate) proof: ExistingOwnedFormsProjection,
    source: [u8; 32],
}
impl OwnedFormStage {
    pub(crate) fn source_fingerprint(&self) -> [u8; 32] {
        self.source
    }
}

// A hint selects the typed route, never establishes admission. Names come
// from the raw declaring parent rather than the suffix alone.
fn managed_family_body_names(packed: &BTreeMap<String, Vec<u8>>) -> Result<BTreeSet<String>> {
    let root = parse_root_plain(&inflate_complete_row(
        packed
            .get(configuration_rows::ROOT)
            .context("owned Form root missing")?,
    )?)?;
    let facts = configuration_service_facts(&parse_row_strict(&inflate_complete_row(
        packed
            .get(&root.configuration_uuid)
            .context("owned Form Configuration missing")?,
    )?)?)?;
    let suffix = owned_form_body_suffix()?;
    let mut result = BTreeSet::new();
    for (kind, ids) in facts
        .children
        .iter()
        .filter(|(kind, _)| owned_form_owner_supported(kind))
    {
        for id in ids {
            let tree = parse_row_strict(&inflate_complete_row(
                packed.get(id).context("owned Form parent missing")?,
            )?)?;
            for form in owned_form_members(kind, &tree)?.identities {
                ensure!(
                    result.insert(format!("{form}.{suffix}")),
                    "duplicate owned Form body hint"
                );
            }
        }
    }
    use ibcmd_metadata_model::metadata_model::external_data_source_children as eds;
    if let Some((_, roots)) = facts
        .children
        .iter()
        .find(|(kind, _)| kind == eds::ROOT_KIND)
    {
        let read = |id: &str| {
            inflate_complete_row(packed.get(id).context("owned EDS Form parent missing")?)
        };
        for child in eds::bound_children(roots, read)? {
            if !owned_form_owner_supported(child.kind) {
                continue;
            }
            let tree = parse_row_strict(&read(&child.id)?)?;
            for form in owned_form_members(child.kind, &tree)?.identities {
                ensure!(
                    result.insert(format!("{form}.{suffix}")),
                    "duplicate owned EDS Form body hint"
                );
            }
        }
    }
    Ok(result)
}

pub(crate) fn admit_owned_forms(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    verdict: &mut Verdict,
) -> Result<Option<OwnedFormStage>> {
    if verdict.incomplete
        || verdict.stats.unreadable != 0
        || verdict.stats.format_upgrades > 1
        || verdict.stats.eds_service_changes != 0
        || verdict.needs_restructuring == verdict.reasons.is_empty()
        || !verdict.reasons.iter().all(|reason| {
            reason.rule == RuleId::DeletedRowNotEmpty
                && reason
                    .file_name
                    .eq_ignore_ascii_case(configuration_rows::DELETED)
        })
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
            || !(owned_form_owner_supported(&object.kind) || object.kind == FORM_KIND)
    }) {
        return Ok(None);
    }
    let has_form = changed.iter().any(|object| object.kind == FORM_KIND);
    let has_reference=verdict.notes.iter().any(|note|matches!(&note.evidence,NoteEvidence::Descriptor{kind,path,..} if owned_form_owner_supported(kind) && path.iter().any(|segment|owned_form_reference_property(kind,&segment.name))));
    let membership = verdict.stats.added_files != 0 || verdict.stats.removed_files != 0;
    let body_hint =
        ibcmd_apply_check::apply_check::roles::body_role(FORM_KIND, owned_form_body_suffix()?)
            .is_some_and(|role| verdict.stats.body_rows_by_role.contains_key(role.name));
    if !has_form && !has_reference && !membership && !body_hint {
        return Ok(None);
    }
    if !has_form && !has_reference && !membership {
        // The checker counts compared bodies, including byte-identical rows
        // from a full ConfigSave. Establish that this stage actually changes
        // a declared retained Form body before asking the registry planner to
        // bind every version. Otherwise unrelated Help/module publication
        // must keep its own validation and diagnostic contract.
        let old = Rows::new(&source.active);
        let pending = Rows::new(&source.staged);
        let names = managed_family_body_names(&old.packed_descriptor_inventory()?)?;
        let mut changed_body = false;
        for name in names.iter().filter(|name| pending.contains(name)) {
            if !old.same_payload(&pending, name)
                && old.complete_content(name)? != pending.complete_content(name)?
            {
                changed_body = true;
                break;
            }
        }
        if !changed_body {
            return Ok(None);
        }
    }
    let inventory = ordinary_stage_inventory(source)?;
    if !has_form && !has_reference {
        let root = parse_root_plain(&inflate_complete_row(
            inventory
                .before
                .get(configuration_rows::ROOT)
                .context("owned Form root missing")?,
        )?)?
        .configuration_uuid;
        let names = managed_family_body_names(&inventory.before)?
            .union(&managed_family_body_names(&inventory.after)?)
            .cloned()
            .collect::<BTreeSet<_>>();
        let mut selected = inventory
            .added_rows
            .iter()
            .chain(&inventory.removed_rows)
            .any(|name| names.contains(name));
        for (name, next) in &inventory.after {
            if [configuration_rows::VERSIONS, configuration_rows::DELETED].contains(&name.as_str())
            {
                continue;
            }
            let Some(old) = inventory.before.get(name) else {
                continue;
            };
            if old == next {
                continue;
            }
            if names.contains(name) {
                selected |= inflate_complete_row(old)? != inflate_complete_row(next)?;
            } else if name == &root && owned_form_root_footer_refresh(old, next)? {
                // Native XML stages restamp the unsigned root descriptor.
                continue;
            } else if !membership
                && inflate_complete_row(old)
                    .ok()
                    .zip(inflate_complete_row(next).ok())
                    .is_none_or(|(a, b)| a != b)
            {
                // Mixed legacy body-copy operations keep their previous
                // route. This projection owns an isolated form cohort only.
                return Ok(None);
            }
        }
        if !selected {
            return Ok(None);
        }
    }
    let params = Rows::new(&source.params);
    let registry = params
        .stored(rows::REGISTRY)
        .context("owned Form registry missing")?;
    let help = params
        .stored(rows::HELP_PROPS)
        .context("owned Form HelpProps missing")?;
    let synonyms = params
        .stored(rows::SYNONYMS)
        .context("owned Form Synonyms missing")?;
    let proof = project_existing_owned_forms(&ExistingOwnedFormsInput {
        before: &inventory.before,
        effective: &inventory.after,
        registry: &registry,
        help_props: &help,
        synonyms: &synonyms,
        profile,
    })?;
    ensure!(
        verdict.stats.format_upgrades == usize::from(proof.root_footer_refresh.is_some()),
        "owned Form check and exact root-footer refresh differ"
    );
    ensure!(
        proof.added_rows == inventory.added_rows && proof.removed_rows == inventory.removed_rows,
        "owned Form lifecycle physical/version deltas differ"
    );
    ensure!(
        inventory
            .deleted_entries
            .iter()
            .all(|(name, kind)| *kind == DeletedEntryKind::PhysicalRow
                || (proof.changed_forms.contains(name) && proof.removed_rows.contains(name))),
        "owned Form lifecycle has an unrelated metadata deletion"
    );
    ensure!(
        verdict.reasons.is_empty() || !proof.removed_rows.is_empty(),
        "owned Form checker deletion has no proven removal"
    );
    let mut descriptors = proof
        .owner_descriptors
        .iter()
        .map(|id| (id.clone(), ObjectOp::Changed))
        .collect::<BTreeMap<_, _>>();
    for id in &proof.changed_forms {
        let op = if proof.added_rows.contains(id) {
            ObjectOp::Added
        } else if proof.removed_rows.contains(id) {
            ObjectOp::Removed
        } else {
            ObjectOp::Changed
        };
        ensure!(
            descriptors.insert(id.clone(), op).is_none(),
            "owned Form aliases owner descriptor"
        );
    }
    for object in changed {
        let id = object.file_name.to_ascii_lowercase();
        let kind = if proof.changed_forms.contains(&id) {
            object.kind == FORM_KIND
        } else {
            owned_form_owner_supported(&object.kind)
        };
        ensure!(
            kind && descriptors.remove(&id) == Some(object.op),
            "checker names unrelated owned Form descriptor {}",
            object.file_name
        );
    }
    ensure!(
        descriptors.is_empty(),
        "checker misses proven owned Form descriptors"
    );
    verdict.reasons.clear();
    verdict.needs_restructuring = false;
    Ok(Some(OwnedFormStage {
        proof,
        source: source.fingerprint()?,
    }))
}
