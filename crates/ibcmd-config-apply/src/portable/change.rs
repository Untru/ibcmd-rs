//! Existing-publication transitions, with source-bound backend context.

use std::collections::BTreeSet;

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::service_cache::configuration_rows;
use ibcmd_restructure_engine::restructure::{bootstrap::BootstrapProfile, plan::NameAllocation};
use uuid::Uuid;

use super::{
    CONFIG_ROW_PART_BYTES, PublicationPlan,
    check::{Rows, check_change_with_lifecycle},
    same_backend,
};
use crate::snapshot::{ActiveConfiguration, ConfigurationSnapshot, StoredRow, StoredTimestamp};

/// Only backend readers in this crate construct the facts. A configuration
/// fingerprint is not evidence that application/registration tables were read.
#[derive(Clone, Debug)]
pub struct ChangeContext {
    source: [u8; 32],
    publication_binding: String,
    profile: BootstrapProfile,
    name_allocation: NameAllocation,
    registration_work: bool,
    mobile_generation: Uuid,
    structural_facts: Option<super::StructuralFacts>,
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
            mobile_generation: Uuid::new_v4(),
            structural_facts: None,
        })
    }
    pub(crate) fn with_name_allocation(mut self, name_allocation: NameAllocation) -> Self {
        self.name_allocation = name_allocation;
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
    ensure!(
        !context.registration_work,
        "existing application nodes require their shared change-registration transition"
    );
    let (verdict, lifecycle) = check_change_with_lifecycle(source, context.profile)?;
    let display = super::display::admit(source, &verdict)?;
    let needs_structural = display.is_none();
    let structural = if needs_structural {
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
            lifecycle.is_some() || inventory(&active) == inventory(&staged),
            "an existing object/asset lifecycle needs its registration and service transition"
        );
        ensure!(
            !verdict.needs_restructuring && verdict.is_conclusive(),
            "the shared apply check requires a typed restructuring transition: {:?}",
            verdict.reasons
        );
        ensure!(
            display.is_some(),
            "metadata property changes need a complete shared transition"
        );
        ensure!(
            !context.registration_work,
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
    });
    output.active.append(&mut output.staged);
    output
        .active
        .retain(|row| !row.name.eq_ignore_ascii_case(configuration_rows::DELETED));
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
    if let Some(changes) = &display {
        super::display::publish(&mut output, changes, now)?;
    }
    super::help_props::publish(&mut output, &staged, context.profile, now)?;
    let help =
        super::help_search::plan_master_invalidation(source, &active, &staged, context.profile)?;
    super::merge_services(&mut output.files, &help, now)?;
    output.validate()?;
    output.fingerprint()?;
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
    })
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
