//! Owner-bound existing Template copy admission shared by the held File/PG
//! snapshot checker and the SQL selected-input transaction guard.

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::bodies_rows::body_row_suffix;
use ibcmd_restructure::service_cache::{COMMON_TEMPLATE_KIND, TEMPLATE_KIND};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapProfile, ExistingTemplateInventory,
};
use std::{
    cell::{Cell, OnceCell},
    collections::{BTreeMap, BTreeSet},
};
use uuid::Uuid;

use super::check::{Rows, version_entries};
use crate::{mssql_config_apply::versions::VersionsRow, snapshot::StoredRow};

pub(super) fn is_template_kind(kind: &str) -> bool {
    matches!(kind, COMMON_TEMPLATE_KIND | TEMPLATE_KIND)
}

struct Graphs {
    old: ExistingTemplateInventory,
    effective: ExistingTemplateInventory,
}

pub(crate) struct TemplateAdmission {
    profile: BootstrapProfile,
    old_versions: BTreeMap<String, Uuid>,
    new_versions: BTreeMap<String, Uuid>,
    graphs: OnceCell<Graphs>,
    changed: Cell<bool>,
}

impl TemplateAdmission {
    pub(crate) fn new(
        profile: BootstrapProfile,
        active: &VersionsRow,
        staged: &VersionsRow,
    ) -> Result<Self> {
        Ok(Self {
            profile,
            old_versions: version_entries(active)?,
            new_versions: version_entries(staged)?,
            graphs: OnceCell::new(),
            changed: Cell::new(false),
        })
    }

    fn graphs(&self, old: &Rows<'_>, effective: &Rows<'_>) -> Result<&Graphs> {
        if self.graphs.get().is_none() {
            let old = ExistingTemplateInventory::from_effective(
                &old.packed_descriptor_inventory()?,
                self.profile,
            )?;
            let effective = ExistingTemplateInventory::from_effective(
                &effective.packed_descriptor_inventory()?,
                self.profile,
            )?;
            self.graphs
                .set(Graphs { old, effective })
                .map_err(|_| anyhow::anyhow!("template graph initialized twice"))?;
        }
        self.graphs
            .get()
            .context("template owner graph not initialized")
    }

    fn effective<'a>(&self, old: &Rows<'a>, staged: &Rows<'a>) -> Rows<'a> {
        let removed = self
            .old_versions
            .keys()
            .filter(|name| !self.new_versions.contains_key(*name))
            .cloned()
            .collect();
        old.overlay(staged, &removed)
    }

    pub(super) fn validate(
        &self,
        old: &Rows<'_>,
        staged: &Rows<'_>,
        effective: &Rows<'_>,
        name: &str,
        kind: &str,
        suffix: &str,
    ) -> Result<()> {
        let previous = old
            .stored(name)
            .context("changed existing template has no active body")?;
        let next = staged
            .stored(name)
            .context("classified template body vanished")?;
        let old_version = self
            .old_versions
            .get(name)
            .context("active template body has no version")?;
        let new_version = self
            .new_versions
            .get(name)
            .context("staged template body has no version")?;
        let changed = !old.same_payload(staged, name);
        if changed {
            ensure!(
                !old_version.is_nil() && !new_version.is_nil() && old_version != new_version,
                "changed template body reuses an active or missing version"
            );
        }
        let graphs = self.graphs(old, effective)?;
        graphs
            .old
            .validate_transition(&graphs.effective, name, kind, suffix, &previous, &next)?;
        if changed {
            self.changed.set(true);
        }
        Ok(())
    }

    pub(super) fn changed(&self) -> bool {
        self.changed.get()
    }

    /// SQL observes the complete declared template body census, including
    /// absent staged rows. A field suffix is never enough to enter this set.
    pub(crate) fn retained_body_names(
        &self,
        active: &[StoredRow],
        staged: &[StoredRow],
    ) -> Result<BTreeSet<String>> {
        let old = Rows::new(active);
        let staged = Rows::new(staged);
        let effective = self.effective(&old, &staged);
        let graphs = self.graphs(&old, &effective)?;
        Ok(graphs.old.body_names().cloned().collect())
    }

    pub(crate) fn required_active_names(
        &self,
        names: &BTreeSet<String>,
        staged: &[StoredRow],
    ) -> BTreeSet<String> {
        let keys = Rows::new(staged);
        let keys = keys.names().collect::<BTreeSet<_>>();
        names
            .iter()
            .filter(|name| {
                keys.contains(name)
                    || (self.new_versions.contains_key(*name)
                        && self.old_versions.get(*name) != self.new_versions.get(*name))
            })
            .cloned()
            .collect()
    }

    /// The caller retains exact physical part guards for this selected
    /// inventory. Existing-body admission never substitutes for the separate
    /// new/removed owner lifecycle or dynamic overlay gate.
    pub(crate) fn validate_selected(
        &self,
        active: &[StoredRow],
        staged: &[StoredRow],
        names: &BTreeSet<String>,
        allow_changed: bool,
        has_dynamic_history: bool,
    ) -> Result<()> {
        crate::snapshot::require_complete_rows("Config", active)?;
        crate::snapshot::require_complete_rows("ConfigSave", staged)?;
        let old = Rows::new(active);
        let staged = Rows::new(staged);
        let effective = self.effective(&old, &staged);
        let graphs = self.graphs(&old, &effective)?;
        for name in names {
            let Some(kind) = graphs.old.kind(name) else {
                anyhow::bail!("selected body is not an active declared Template")
            };
            let Some(suffix) = body_row_suffix(kind) else {
                anyhow::bail!("selected template has no typed body route")
            };
            if !staged.contains(name) {
                ensure!(
                    !self.new_versions.contains_key(name)
                        || self.old_versions.get(name) == self.new_versions.get(name),
                    "changed template version has no staged body: {name}"
                );
                continue;
            }
            ensure!(
                !has_dynamic_history,
                "existing Template publication with active dynamic history is not measured on this route"
            );
            ensure!(
                allow_changed || old.same_payload(&staged, name),
                "changed existing Template body cannot mix with an unmeasured structural or lifecycle publication"
            );
            self.validate(&old, &staged, &effective, name, kind, suffix)?;
        }
        Ok(())
    }
}
