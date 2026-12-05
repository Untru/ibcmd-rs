//! Existing-publication transitions, with source-bound backend context.

use std::collections::BTreeSet;

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::service_cache::{CACHE_ORDER, SI_VERSIONS, configuration_rows};
use ibcmd_restructure_engine::{
    restructure::{bootstrap::BootstrapProfile, plan::NameAllocation},
    si,
};
use uuid::Uuid;

use super::{
    CONFIG_ROW_PART_BYTES, PublicationPlan,
    check::{Rows, check_change_with_lifecycle},
    same_backend,
};
use crate::snapshot::{
    ActiveConfiguration, ConfigurationSnapshot, StoredRow, StoredTimestamp, logical_stored_row,
};

/// Only backend readers in this crate construct the facts. A configuration
/// fingerprint is not evidence that application/registration tables were read.
#[derive(Clone, Debug)]
pub struct ChangeContext {
    source: [u8; 32],
    publication_binding: String,
    profile: BootstrapProfile,
    name_allocation: NameAllocation,
    registration_work: bool,
    configuration_registration_absent: Option<bool>,
    distributed_empty_registration: Option<super::registrations::EmptyScope>,
    distributed_live_registration: Option<super::registrations::LiveScope>,
    node_relations: Option<super::NodeRelationCensus>,
    mobile_generation: Uuid,
    structural_facts: Option<super::StructuralFacts>,
    scheduled_jobs: Option<super::scheduled_jobs::Census>,
    functional_option_stores: Option<super::FunctionalOptionStoreCensus>,
}

impl ChangeContext {
    pub(crate) fn verified(
        source: &ConfigurationSnapshot,
        publication_binding: String,
        profile: BootstrapProfile,
        registration_work: bool,
    ) -> Result<Self> {
        Ok(Self {
            source: source.fingerprint()?,
            publication_binding,
            profile,
            name_allocation: NameAllocation::default(),
            registration_work,
            configuration_registration_absent: None,
            distributed_empty_registration: None,
            distributed_live_registration: None,
            node_relations: None,
            mobile_generation: Uuid::new_v4(),
            structural_facts: None,
            scheduled_jobs: None,
            functional_option_stores: None,
        })
    }
    pub(crate) fn with_name_allocation(mut self, name_allocation: NameAllocation) -> Self {
        self.name_allocation = name_allocation;
        self
    }
    /// A complete backend table inventory, established under the same
    /// publication lock, distinguishes ordinary Node tables from the
    /// configuration change registration relations.
    pub(crate) fn with_configuration_registration_absent(mut self, absent: bool) -> Self {
        self.configuration_registration_absent = Some(absent);
        self
    }

    pub(crate) fn with_node_relations(mut self, relations: super::NodeRelationCensus) -> Self {
        self.node_relations = Some(relations);
        self
    }
    pub(crate) fn with_distributed_registration(
        mut self,
        scope: Option<super::registrations::ObservedScope>,
    ) -> Self {
        match scope {
            Some(super::registrations::ObservedScope::Empty(empty)) => {
                self.distributed_empty_registration = Some(empty)
            }
            Some(super::registrations::ObservedScope::Live(live)) => {
                self.distributed_live_registration = Some(live)
            }
            None => {}
        }
        self
    }
    pub(crate) fn with_scheduled_jobs(
        mut self,
        census: Option<super::scheduled_jobs::Census>,
    ) -> Self {
        self.scheduled_jobs = census;
        self
    }
    pub(crate) fn with_functional_option_stores(
        mut self,
        census: Option<super::FunctionalOptionStoreCensus>,
    ) -> Self {
        self.functional_option_stores = census;
        self
    }
    pub(crate) fn with_structural_facts(
        mut self,
        source: &ConfigurationSnapshot,
        facts: super::StructuralFacts,
    ) -> Result<Self> {
        facts.require_source(source, &self.publication_binding)?;
        ensure!(
            source.fingerprint()? == self.source,
            "structural context source changed"
        );
        self.structural_facts = Some(facts);
        Ok(self)
    }
}

/// An admitted body transition. Metadata/service restructuring is added through
/// its typed transition path; it is never replaced with initial bootstrap.
pub fn plan_change(
    source: &ConfigurationSnapshot,
    context: &ChangeContext,
    now: &StoredTimestamp,
) -> Result<PublicationPlan> {
    if super::dynamic_help::has_dynamic_state(source) {
        return plan_stopped_help(source, context, now, super::dynamic_help::HelpMode::Fold);
    }
    ensure!(
        source.fingerprint()? == context.source,
        "existing publication context belongs to a different snapshot"
    );
    let state = source.validate()?;
    let ActiveConfiguration::Applied(active) = state.active else {
        anyhow::bail!("existing publication requires an applied configuration");
    };
    let staged = state.staged.context("existing publication has no stage")?;
    let old = Rows::new(&source.active);
    let pending = Rows::new(&source.staged);
    let params = Rows::new(&source.params);
    ensure!(
        old.stored("DynamicallyUpdated").is_none() && params.stored("DynamicallyUpdated").is_none(),
        "existing dynamic-generation transition requires its shared folding plan"
    );
    let (mut verdict, lifecycle, changed_templates) =
        check_change_with_lifecycle(source, context.profile)?;
    let enum_order = super::enum_order::prove(source, context.profile, &verdict)?;
    let mut display = super::display::admit(source, &verdict)?;
    let job_proof = super::scheduled_jobs::prove(source, context.profile, &verdict)?;
    let retained_jobs = job_proof.is_some();
    if retained_jobs {
        display = None;
    }
    ensure!(
        !retained_jobs || (lifecycle.is_none() && !changed_templates),
        "ScheduledJob transition mixes an independent lifecycle"
    );
    let retained_resource_body = super::root_registry::retained_root_resource_body_hint(source)?;
    let retained_rights_body = super::root_registry::retained_role_body_hint(source)?;
    let retained_fo_content =
        super::root_registry::retained_functional_option_content_hint(source)?;
    let optional_leaf = if enum_order.is_none() && !retained_jobs
        && lifecycle.is_none()
        // The copy checker also classifies retained Style and CommonTemplate
        // bodies. An isolated root cohort has already bound their exact names;
        // both the copy validator and the full root projection are required.
        && (!changed_templates || retained_resource_body)
        && (retained_resource_body
            || retained_rights_body
            || retained_fo_content
            || display.is_none()
            || verdict.stats.added_files != 0
            || verdict.stats.removed_files != 0)
    {
        super::root_registry::admit_optional_leaf_lifecycle(source, context.profile, &mut verdict)?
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
    if let Some(leaf) = &optional_leaf
        && !leaf.proof.registry.functional_option_stores.is_empty()
    {
        context
            .functional_option_stores
            .as_ref()
            .context("FunctionalOption membership/Location lacks a held physical store census")?
            .require(source, &leaf.proof.registry.functional_option_stores)?;
    }
    if optional_leaf.is_some() {
        display = None;
    }
    let registry_leaf = if let Some(proof) = job_proof {
        Some(proof)
    } else if let Some(leaf) = optional_leaf {
        Some(leaf.proof)
    } else if enum_order.is_none() && display.is_none() && lifecycle.is_none() && !changed_templates
    {
        match super::root_registry::admit_retained_leaves(source, context.profile, &mut verdict)? {
            Some(proof) => Some(proof),
            None => super::root_registry::admit_registry_membership(
                source,
                context.profile,
                &mut verdict,
            )?,
        }
    } else {
        None
    };
    let owned_templates = if enum_order.is_none() && lifecycle.is_none() && registry_leaf.is_none()
    {
        super::owned_templates::admit_owned_templates(
            source,
            context.profile,
            &mut verdict,
            context.registration_work || display.is_none(),
        )?
    } else {
        None
    };
    if owned_templates.is_some() {
        display = None;
    }
    let owned_forms = if enum_order.is_none()
        && lifecycle.is_none()
        && registry_leaf.is_none()
        && owned_templates.is_none()
    {
        super::owned_forms::admit_owned_forms(source, context.profile, &mut verdict)?
    } else {
        None
    };
    if owned_forms.is_some() {
        display = None;
    }
    let registered_display = if display.is_some()
        && lifecycle.is_none()
        && !changed_templates
        && (context.distributed_live_registration.is_some()
            || context.distributed_empty_registration.is_some())
    {
        super::display::admit_registered_descriptor(source, &verdict)?
    } else {
        None
    };
    if let Some(proof) = &registered_display {
        proof.require_source(source)?;
    }
    let needs_structural = display.is_none()
        && enum_order.is_none()
        && registry_leaf.is_none()
        && owned_templates.is_none()
        && owned_forms.is_none();
    let typed_registration = if let Some(scope) = &context.distributed_live_registration
        && (registry_leaf.is_some()
            || owned_forms.is_some()
            || owned_templates.is_some()
            || registered_display.is_some())
    {
        scope.require_source(source)?;
        ensure!(
            context.configuration_registration_absent == Some(false),
            "distributed registration proof contradicts physical absence"
        );
        Some(scope)
    } else {
        None
    };
    let registration_free = if typed_registration.is_some() {
        true
    } else if let Some(scope) = &context.distributed_empty_registration
        && (registry_leaf.is_some()
            || owned_forms.is_some()
            || owned_templates.is_some()
            || registered_display.is_some())
    {
        scope.require_source(source)?;
        ensure!(
            context.configuration_registration_absent == Some(false),
            "distributed registration proof contradicts physical absence"
        );
        true
    } else if let Some(form) = &owned_forms {
        let expected = form.proof.registration_free_node_ids.as_ref();
        if form.proof.retained_body_only() && expected.is_some_and(BTreeSet::is_empty) {
            !context.registration_work
                && super::registrationless_node_scope(
                    source,
                    expected,
                    context.node_relations.as_ref(),
                )?
        } else {
            context.configuration_registration_absent == Some(true)
                && super::registrationless_node_scope(
                    source,
                    expected,
                    context.node_relations.as_ref(),
                )?
        }
    } else if let Some(template) = &owned_templates {
        context.configuration_registration_absent == Some(true)
            && super::registrationless_node_scope(
                source,
                template.proof.registration_free_node_ids.as_ref(),
                context.node_relations.as_ref(),
            )?
    } else if let Some(leaf) = &registry_leaf {
        let expected = leaf.registry.registration_free_node_ids.as_ref();
        if expected.is_some_and(BTreeSet::is_empty) {
            !context.registration_work
                && (retained_resource_body
                    || (context.configuration_registration_absent != Some(false)
                        && super::registrationless_node_scope(
                            source,
                            expected,
                            context.node_relations.as_ref(),
                        )?))
        } else {
            context.configuration_registration_absent == Some(true)
                && super::registrationless_node_scope(
                    source,
                    expected,
                    context.node_relations.as_ref(),
                )?
        }
    } else {
        !context.registration_work
            || (needs_structural
                && lifecycle.is_none()
                && context.configuration_registration_absent == Some(true)
                && super::registrations::registrationless_structural_scope(
                    source,
                    context.profile,
                    context.node_relations.as_ref(),
                )?)
    };
    ensure!(
        registration_free,
        "existing application nodes require their shared change-registration transition"
    );
    if (registry_leaf.is_some() && !retained_resource_body)
        || owned_templates.is_some()
        || registered_display.is_some()
        || owned_forms
            .as_ref()
            .is_some_and(|plan| !plan.proof.retained_body_only())
    {
        let facts = context
            .structural_facts
            .as_ref()
            .context("root leaf needs genuine locked backend facts")?;
        if role_lifecycle {
            facts.require_role_lifecycle_scope(
                source,
                &context.publication_binding,
                preserves_role_assignments,
            )?;
        } else {
            facts.require_retained_root_leaf_scope(source, &context.publication_binding)?;
        }
    }
    let scheduled_jobs = if retained_jobs {
        ensure!(
            context.configuration_registration_absent == Some(true),
            "ScheduledJob publication requires genuine absence of configuration-registration relations"
        );
        let proof = registry_leaf
            .as_ref()
            .context("ScheduledJob descriptor proof absent")?;
        let transitions = context
            .scheduled_jobs
            .as_ref()
            .context("ScheduledJob transition requires a complete locked runtime census")?
            .plan(source, proof, staged.generation)?;
        verdict.reasons.clear();
        verdict.needs_restructuring = false;
        transitions
    } else {
        Vec::new()
    };
    if enum_order.is_some() {
        ensure!(
            lifecycle.is_none()
                && !changed_templates
                && display.is_none()
                && !retained_jobs
                && registry_leaf.is_none()
                && owned_templates.is_none()
                && owned_forms.is_none()
                && context.configuration_registration_absent == Some(true),
            "Enum value order requires an isolated ordinary publication without configuration registrations"
        );
        context
            .structural_facts
            .as_ref()
            .context("Enum value order requires genuine locked backend facts")?
            .require_enum_order_scope(source, &context.publication_binding)?;
        verdict.reasons.clear();
        verdict.needs_restructuring = false;
    }
    ensure!(
        !changed_templates || (!needs_structural && lifecycle.is_none()),
        "changed existing Template or Style body cannot mix with an unmeasured structural or lifecycle publication"
    );
    let eds_required = verdict.stats.eds_service_changes != 0;
    if eds_required {
        ensure!(
            !needs_structural && lifecycle.is_none(),
            "existing EDS service projection cannot mix structural or lifecycle work"
        );
        context
            .structural_facts
            .as_ref()
            .context("existing EDS service projection needs genuine locked backend facts")?
            .require_ordinary_eds_scope(source, &context.publication_binding)?;
    }
    let mut structural = if needs_structural {
        ensure!(
            lifecycle.is_none(),
            "mixed structural and Help lifecycle needs its shared transition"
        );
        let facts = context
            .structural_facts
            .as_ref()
            .context("existing stage requires genuine locked structural facts")?;
        Some(super::structural::decide(
            source,
            &context.publication_binding,
            facts,
            &verdict,
            context.name_allocation,
        )?)
    } else {
        None
    };
    if structural.is_none() {
        if lifecycle.is_none()
            && registry_leaf
                .as_ref()
                .is_none_or(|proof| proof.removed_rows.is_empty())
            && owned_templates
                .as_ref()
                .is_none_or(|plan| plan.proof.removed_rows.is_empty())
            && owned_forms
                .as_ref()
                .is_none_or(|plan| plan.proof.removed_rows.is_empty())
            && let Some(deleted) = pending.content(configuration_rows::DELETED)
        {
            ensure!(
                std::str::from_utf8(&deleted)?
                    .trim_start_matches('\u{feff}')
                    .trim()
                    == "0",
                "existing deletion requires its shared removal/service transition"
            );
        }
        let embedded = [
            configuration_rows::ROOT,
            configuration_rows::VERSION,
            configuration_rows::VERSIONS,
        ];
        let inventory = |versions: &crate::mssql_config_apply::versions::VersionsRow| {
            versions
                .entries
                .iter()
                .map(|(name, _)| name.to_lowercase())
                .filter(|name| !embedded.contains(&name.as_str()))
                .collect::<BTreeSet<_>>()
        };
        ensure!(
            lifecycle.is_some()
                || registry_leaf.is_some()
                || owned_templates.is_some()
                || owned_forms.is_some()
                || inventory(&active) == inventory(&staged),
            "an existing object/asset lifecycle needs its registration and service transition"
        );
        ensure!(
            !verdict.needs_restructuring && verdict.is_conclusive(),
            "the shared apply check requires a typed restructuring transition: {:?}",
            verdict.reasons
        );
        ensure!(
            display.is_some()
                || enum_order.is_some()
                || registry_leaf.is_some()
                || owned_templates.is_some()
                || owned_forms.is_some(),
            "metadata property changes need a complete shared transition"
        );
        ensure!(
            registration_free,
            "existing application nodes require their shared change-registration transition"
        );
    }
    for row in source
        .active
        .iter()
        .chain(&source.staged)
        .chain(&source.params)
        .chain(&source.files)
    {
        ensure!(
            same_backend(&row.creation, now) && same_backend(&row.modified, now),
            "publication clock belongs to a different storage backend"
        );
    }
    let mut output = source.clone();
    let replaced = output
        .staged
        .iter()
        .map(|row| row.name.to_lowercase())
        .collect::<BTreeSet<_>>();
    output.active.retain(|row| {
        !replaced.contains(&row.name.to_lowercase())
            && lifecycle
                .as_ref()
                .is_none_or(|proof| !proof.removed.contains(&row.name.to_ascii_lowercase()))
            && registry_leaf
                .as_ref()
                .is_none_or(|proof| !proof.removed_rows.contains(&row.name.to_ascii_lowercase()))
            && owned_templates.as_ref().is_none_or(|plan| {
                !plan
                    .proof
                    .removed_rows
                    .contains(&row.name.to_ascii_lowercase())
            })
            && owned_forms.as_ref().is_none_or(|plan| {
                !plan
                    .proof
                    .removed_rows
                    .contains(&row.name.to_ascii_lowercase())
            })
    });
    output.active.append(&mut output.staged);
    output
        .active
        .retain(|row| !row.name.eq_ignore_ascii_case(configuration_rows::DELETED));
    let eds = super::eds_files::plan(
        &source.active,
        &output.active,
        &source.files,
        &source.params,
        &active,
        &staged,
        context.profile,
        owned_forms
            .as_ref()
            .map(|plan| &plan.proof.owner_descriptors),
    )?;
    let eds_planned = !eds.files.is_empty();
    ensure!(
        eds_required == eds_planned,
        "existing EDS raw service plan differs from the shared check"
    );
    super::eds_files::publish(&mut output.files, eds.files, now)?;
    for service in eds.params {
        super::structural::replace(&mut output.params, &service.name, &service.bytes, true, now)?;
    }
    if let Some(proof) = &enum_order {
        for service in &proof.params {
            super::structural::replace(
                &mut output.params,
                &service.name,
                &service.bytes,
                true,
                now,
            )?;
        }
    }
    let mut warnings = Vec::new();
    let files = Rows::new(&source.files);
    if let Some(mobile) = files.stored("MobileVersions.dat") {
        let next = crate::mssql_config_apply::versions::mobile_versions_prepend(
            &mobile,
            context.mobile_generation,
        )?;
        replace_mobile(&mut output.files, &next, now)?;
    } else {
        warnings
            .push("Files.MobileVersions.dat is absent; mobile clients get no new version".into());
    }
    if let Some(structure) = &structural {
        super::structural::publish(&mut output, structure, now)?;
    }
    if let Some(changes) = super::scheduled_jobs::definition_changes(source, &scheduled_jobs)? {
        super::scheduled_jobs::publish_definitions(&mut output, &changes, now)?;
    }
    if let Some(changes) = &display {
        super::display::publish(&mut output, changes, now)?;
    }
    if let Some(proof) = &registry_leaf {
        // The projection is tied to the exact locked source. The ordinary
        // cache epoch below regenerates the known service version map.
        ensure!(
            proof.source_fingerprint() == context.source,
            "root leaf proof is stale"
        );
        for service in std::iter::once(&proof.registry.registry)
            .chain(&proof.common_form_caches)
            .chain(proof.functional_option_cache.iter())
        {
            if params.stored(&service.name).as_ref() != Some(&service.bytes) {
                super::structural::replace(
                    &mut output.params,
                    &service.name,
                    &service.bytes,
                    true,
                    now,
                )?;
            }
        }
    }
    if let Some(plan) = &owned_templates {
        ensure!(
            plan.source_fingerprint() == context.source,
            "owned Template proof is stale"
        );
        for service in [&plan.proof.registry, &plan.proof.help_props] {
            if params.stored(&service.name).as_ref() != Some(&service.bytes) {
                super::structural::replace(
                    &mut output.params,
                    &service.name,
                    &service.bytes,
                    true,
                    now,
                )?;
            }
        }
    }
    if let Some(plan) = &owned_forms {
        ensure!(
            plan.source_fingerprint() == context.source,
            "owned Form proof is stale"
        );
        for service in std::iter::once(&plan.proof.registry).chain(&plan.proof.caches) {
            if params.stored(&service.name).as_ref() != Some(&service.bytes) {
                super::structural::replace(
                    &mut output.params,
                    &service.name,
                    &service.bytes,
                    true,
                    now,
                )?;
            }
        }
    }
    super::help_props::publish(&mut output, &staged, context.profile, now)?;
    publish_cache_epoch(&source.params, &mut output.params, now)?;
    if let Some(plan) = &mut structural {
        // The returned structure plan and the complete portable output must
        // describe the same cache generation, for the backend recovery and
        // structural postcondition checks.
        super::structural::bind_epoch_caches(plan, &output.params)?;
    }
    let help =
        super::help_search::plan_master_invalidation(source, &active, &staged, context.profile)?;
    super::merge_services(&mut output.files, &help, now)?;
    output.validate()?;
    output.fingerprint()?;
    let registration = typed_registration
        .map(|scope| scope.plan(source, &output, staged.generation))
        .transpose()?;
    Ok(PublicationPlan {
        source: context.source,
        output,
        created_tables: Vec::new(),
        initial_rows: Vec::new(),
        existing_initial_rows: Vec::new(),
        preserved_platform_state: vec!["application and extension records"],
        generation: staged.generation,
        context: Some(context.publication_binding.clone()),
        warnings,
        structural,
        scheduled_jobs,
        registration,
        enum_order: enum_order.map(|proof| proof.tables).unwrap_or_default(),
    })
}

/// Dynamic storage publication for the independently measured retained owner
/// Help cohort. The backend still holds its exclusive publication lock.
pub fn plan_dynamic_help(
    source: &ConfigurationSnapshot,
    context: &ChangeContext,
    now: &StoredTimestamp,
) -> Result<PublicationPlan> {
    plan_stopped_help(source, context, now, super::dynamic_help::HelpMode::Force)
}

fn plan_stopped_help(
    source: &ConfigurationSnapshot,
    context: &ChangeContext,
    now: &StoredTimestamp,
    mode: super::dynamic_help::HelpMode,
) -> Result<PublicationPlan> {
    ensure!(
        source.fingerprint()? == context.source,
        "dynamic owner Help context belongs to a different snapshot"
    );
    ensure!(
        !context.registration_work,
        "dynamic owner Help requires no application change registrations"
    );
    context
        .structural_facts
        .as_ref()
        .context("dynamic owner Help needs genuine locked backend facts")?
        .require_dynamic_help_scope(source, &context.publication_binding)?;
    let (output, generation) = super::dynamic_help::plan_transition(
        source,
        context.profile,
        now,
        context.mobile_generation,
        mode,
    )?;
    Ok(PublicationPlan {
        source:context.source,output,created_tables:Vec::new(),initial_rows:Vec::new(),
        existing_initial_rows:Vec::new(),preserved_platform_state:vec!["application and extension records"],
        generation,context:Some(context.publication_binding.clone()),
        warnings:vec!["typed owner Help generation publication uses the backend's exclusive storage lock; connected platform-session behavior is not claimed".into()],
        structural:None,scheduled_jobs:Vec::new(),registration:None,enum_order:Vec::new(),
    })
}

/// The complete ordinary service epoch is distinct from the payload edits
/// above. Use the exact preimage's version map, preserving its wire spelling;
/// every earlier per-cache version becomes obsolete in the new epoch.
fn publish_cache_epoch(
    source: &[StoredRow],
    output: &mut Vec<StoredRow>,
    now: &StoredTimestamp,
) -> Result<()> {
    let original = logical_stored_row("Params", source, SI_VERSIONS)?
        .context("service epoch preimage missing")?;
    let composed = logical_stored_row("Params", output, SI_VERSIONS)?
        .context("composed service epoch missing")?;
    si::validate_cache_versions(&composed)?;
    let new_map = si::renew_cache_versions(&original)?;
    for &name in CACHE_ORDER {
        // plan_change has already validated the complete source groups and
        // validates the full output before publication. Avoid reassembling
        // each large unchanged service solely to check its presence.
        let present = |rows: &[StoredRow]| {
            rows.iter()
                .any(|r| r.part == 0 && r.name.eq_ignore_ascii_case(name))
        };
        ensure!(
            present(source) && present(output),
            "service epoch is missing known cache {name}"
        );
    }
    for row in output.iter_mut().filter(|r| {
        CACHE_ORDER
            .iter()
            .any(|name| r.name.eq_ignore_ascii_case(name))
    }) {
        row.creation = now.clone();
        row.modified = now.clone();
    }
    super::structural::replace(output, SI_VERSIONS, &new_map, false, now)
}

fn replace_mobile(rows: &mut Vec<StoredRow>, bytes: &[u8], now: &StoredTimestamp) -> Result<()> {
    let original = rows
        .iter()
        .filter(|row| row.name.eq_ignore_ascii_case("MobileVersions.dat"))
        .cloned()
        .collect::<Vec<_>>();
    let first = original
        .iter()
        .find(|row| row.part == 0)
        .context("MobileVersions.dat has no first part")?;
    rows.retain(|row| !row.name.eq_ignore_ascii_case("MobileVersions.dat"));
    for (part, chunk) in bytes.chunks(CONFIG_ROW_PART_BYTES).enumerate() {
        let part = u32::try_from(part)?;
        let header = original
            .iter()
            .find(|row| row.part == part)
            .unwrap_or(first);
        rows.push(StoredRow {
            name: first.name.clone(),
            part,
            creation: now.clone(),
            modified: now.clone(),
            attributes: header.attributes,
            data_size: u64::try_from(bytes.len())?,
            bytes: chunk.to_vec(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_epoch_preserves_cache_payload_and_unrelated_physical_rows() {
        let old = StoredTimestamp::File([1; 7]);
        let now = StoredTimestamp::File([2; 7]);
        let row = |name: &str, bytes: Vec<u8>| StoredRow {
            name: name.into(),
            part: 0,
            creation: old.clone(),
            modified: old.clone(),
            attributes: 0,
            data_size: bytes.len() as u64,
            bytes,
        };
        let mut map = format!("\u{feff}{{0,{}", CACHE_ORDER.len());
        let mut source = Vec::new();
        for (at, name) in CACHE_ORDER.iter().enumerate() {
            map.push_str(&format!(
                ",\"{name}\",{}",
                Uuid::from_u128(100 + at as u128)
            ));
            source.push(row(name, vec![at as u8]));
        }
        map.push('}');
        source.push(row(SI_VERSIONS, map.into_bytes()));
        source.push(row("opaque-platform.ui", vec![0xaa]));
        let mut output = source.clone();
        // Simulate a prior service payload edit. It stays in the new epoch.
        output[0].bytes[0] = 0xfd;
        publish_cache_epoch(&source, &mut output, &now).unwrap();
        assert_eq!(output[0].bytes, [0xfd]);
        for &name in CACHE_ORDER {
            let before = source.iter().find(|r| r.name == name).unwrap();
            let after = output.iter().find(|r| r.name == name).unwrap();
            assert_eq!(after.creation, now);
            assert_eq!(after.modified, now);
            if name != CACHE_ORDER[0] {
                assert_eq!(before.bytes, after.bytes);
            }
        }
        let after_versions = output.iter().find(|r| r.name == SI_VERSIONS).unwrap();
        assert_eq!(after_versions.creation, old);
        assert_eq!(after_versions.modified, now);
        assert!(si::validate_cache_versions(&after_versions.bytes).is_ok());
        assert_ne!(
            after_versions.bytes,
            source.iter().find(|r| r.name == SI_VERSIONS).unwrap().bytes
        );
        assert!(output.contains(source.last().unwrap()));
        output.retain(|row| row.name != CACHE_ORDER[1]);
        assert!(publish_cache_epoch(&source, &mut output, &now).is_err());
    }
}
