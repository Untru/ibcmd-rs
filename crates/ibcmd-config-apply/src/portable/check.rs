//! The existing default apply-check rules over complete in-memory row preimages.

use std::{
    cell::OnceCell,
    collections::{BTreeMap, BTreeSet},
};

use anyhow::{Context, Result, ensure};
use ibcmd_apply_check::apply_check::{Inputs, RowProvider, Verdict};
use ibcmd_restructure_engine::restructure::{
    bootstrap::{BootstrapProfile, ExistingRoleRightsInventory},
    plan::row_bytes,
};

use crate::snapshot::{ActiveConfiguration, ConfigurationSnapshot, StoredRow};

pub(super) struct Rows<'a> {
    rows: BTreeMap<String, Vec<&'a StoredRow>>,
}

impl<'a> Rows<'a> {
    pub(super) fn new(rows: &'a [StoredRow]) -> Self {
        let mut groups: BTreeMap<String, Vec<&StoredRow>> = BTreeMap::new();
        for row in rows {
            groups.entry(row.name.to_lowercase()).or_default().push(row);
        }
        for parts in groups.values_mut() {
            parts.sort_by_key(|row| row.part);
        }
        Self { rows: groups }
    }

    pub(super) fn stored(&self, name: &str) -> Option<Vec<u8>> {
        self.rows.get(&name.to_lowercase()).map(|parts| {
            parts
                .iter()
                .flat_map(|row| row.bytes.iter().copied())
                .collect()
        })
    }

    pub(super) fn overlay(
        &self,
        pending: &Self,
        removed: &std::collections::BTreeSet<String>,
    ) -> Self {
        let mut rows = self.rows.clone();
        rows.extend(pending.rows.clone());
        rows.retain(|name, _| !removed.contains(name));
        Self { rows }
    }

    pub(super) fn names(&self) -> impl Iterator<Item = &String> {
        self.rows.keys()
    }

    pub(super) fn content(&self, name: &str) -> Option<Vec<u8>> {
        self.stored(name).map(|row| row_bytes(&row))
    }

    fn same_payload(&self, other: &Self, name: &str) -> bool {
        let key = name.to_lowercase();
        let (Some(old), Some(new)) = (self.rows.get(&key), other.rows.get(&key)) else {
            return false;
        };
        old.len() == new.len()
            && old.iter().zip(new).all(|(old, new)| {
                old.part == new.part
                    && old.attributes == new.attributes
                    && old.data_size == new.data_size
                    && old.bytes == new.bytes
            })
    }

    pub(super) fn complete_content(&self, name: &str) -> Result<Option<Vec<u8>>> {
        self.stored(name)
            .map(|bytes| {
                ibcmd_restructure::configuration_service::inflate_complete_row(&bytes)
                    .with_context(|| format!("metadata row {name} has invalid compression"))
            })
            .transpose()
    }

    fn descriptors(&self) -> Result<BTreeMap<String, Vec<u8>>> {
        self.rows
            .keys()
            .filter(|name| uuid::Uuid::parse_str(name).is_ok())
            .map(|name| {
                Ok((
                    name.clone(),
                    self.complete_content(name)?
                        .context("indexed descriptor vanished")?,
                ))
            })
            .collect()
    }

    fn packed_descriptor_inventory(&self) -> Result<BTreeMap<String, Vec<u8>>> {
        self.rows
            .keys()
            .filter(|name| {
                name.as_str() == ibcmd_restructure::service_cache::configuration_rows::ROOT
                    || uuid::Uuid::parse_str(name).is_ok()
            })
            .map(|name| {
                Ok((
                    name.clone(),
                    self.stored(name)
                        .context("indexed Role descriptor vanished")?,
                ))
            })
            .collect()
    }

    fn selected(&self, names: &[String]) -> BTreeMap<String, Vec<u8>> {
        names
            .iter()
            .filter_map(|name| self.content(name).map(|bytes| (name.clone(), bytes)))
            .collect()
    }
}

struct Provider<'a> {
    old: Rows<'a>,
    staged: Rows<'a>,
    effective: Rows<'a>,
    profile: BootstrapProfile,
    old_roles: OnceCell<ExistingRoleRightsInventory>,
    effective_roles: OnceCell<ExistingRoleRightsInventory>,
}

impl Provider<'_> {
    fn role_inventory<'a>(
        &self,
        rows: &Rows<'_>,
        slot: &'a OnceCell<ExistingRoleRightsInventory>,
    ) -> Result<&'a ExistingRoleRightsInventory> {
        if slot.get().is_none() {
            let inventory = ExistingRoleRightsInventory::from_effective(
                &rows.packed_descriptor_inventory()?,
                self.profile,
            )?;
            slot.set(inventory)
                .map_err(|_| anyhow::anyhow!("Role inventory initialized twice"))?;
        }
        slot.get().context("Role inventory not initialized")
    }

    fn validate_role_rights(&self, name: &str, packed: &[u8]) -> Result<()> {
        let ibcmd_apply_check::apply_check::roles::RowName::Body { owner, .. } =
            ibcmd_apply_check::apply_check::roles::parse_row_name(name)
        else {
            anyhow::bail!("Rights body has no metadata owner");
        };
        if let Some(before) = self.old.stored(name) {
            self.role_inventory(&self.old, &self.old_roles)?
                .validate_stored(owner, &before)
                .context("active Role Rights preimage")?;
        }
        self.role_inventory(&self.effective, &self.effective_roles)?
            .validate_stored(owner, packed)
            .context("effective Role Rights body")
    }
}

impl RowProvider for Provider<'_> {
    fn old_rows(&self, names: &[String]) -> Result<BTreeMap<String, Vec<u8>>> {
        Ok(self.old.selected(names))
    }
    fn staged_rows(&self, names: &[String]) -> Result<BTreeMap<String, Vec<u8>>> {
        Ok(self.staged.selected(names))
    }

    fn validate_copy_body(&self, name: &str, owner_kind: &str, suffix: &str) -> Result<()> {
        use ibcmd_compiler_families::compiler::bodies::{
            command_interface::parse_command_interface_plaintext,
            interface_assets::{
                parse_client_application_interface_plaintext, parse_home_page_work_area_plaintext,
            },
        };
        use ibcmd_compiler_families::compiler::families::assets::{
            SourceAssetCodec, SourceAssetRegistry, SourceAssetRole, decode_source_asset_payload,
        };
        // The metadata checker already resolved a known copy-only role. A
        // byte-identical active preimage introduces no new payload to admit.
        if self.old.same_payload(&self.staged, name) {
            return Ok(());
        }
        let route = SourceAssetRegistry
            .route_by_suffix(owner_kind, suffix)
            .context("copy body has no typed source-asset route")?;
        let blob = self
            .staged
            .stored(name)
            .context("classified body vanished")?;
        if route.codec() == SourceAssetCodec::Module {
            ibcmd_restructure_engine::restructure::bootstrap::validate_module_payload(&blob)?;
            return Ok(());
        }
        if route.codec() == SourceAssetCodec::Rights {
            return self.validate_role_rights(name, &blob);
        }
        // Every non-module route must consume its complete compressed frame
        // before the role-specific reader can admit publication.
        let plain = ibcmd_restructure::configuration_service::inflate_complete_row(&blob)?;
        match route.codec() {
            SourceAssetCodec::ManagedForm => {
                let text = std::str::from_utf8(&plain).context("form bundle is not UTF-8")?;
                ibcmd_form_body::FormBodyContainer::parse_complete(text, &BTreeMap::new())?;
            }
            SourceAssetCodec::CommandInterface => {
                parse_command_interface_plaintext(&plain)?;
            }
            SourceAssetCodec::Help => {
                ibcmd_compiler_families::compiler::families::assets::validate_help_plaintext(
                    &plain,
                )?;
            }
            SourceAssetCodec::RawBinary | SourceAssetCodec::Picture => {
                decode_source_asset_payload(&blob, route.codec())?;
            }
            _ => match route.role() {
                SourceAssetRole::CommandInterface
                | SourceAssetRole::MainSectionCommandInterface => {
                    parse_command_interface_plaintext(&plain)?;
                }
                SourceAssetRole::HomePageWorkArea => {
                    parse_home_page_work_area_plaintext(&plain)?;
                }
                SourceAssetRole::ClientApplicationInterface => {
                    parse_client_application_interface_plaintext(&plain)?;
                }
                _ => anyhow::bail!(
                    "copy body {:?} requires its typed payload admission",
                    route.role()
                ),
            },
        }
        Ok(())
    }
}

/// This is admission only. A safe structural verdict does not supply cache,
/// registration, schema or data mutations; publication planning must add those.
pub fn check_change(source: &ConfigurationSnapshot, profile: BootstrapProfile) -> Result<Verdict> {
    check_change_with_lifecycle(source, profile).map(|(verdict, _)| verdict)
}

pub(super) fn check_change_with_lifecycle(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
) -> Result<(Verdict, Option<super::help_search::HelpAssetLifecycle>)> {
    let state = source.validate()?;
    let ActiveConfiguration::Applied(active) = state.active else {
        anyhow::bail!("existing apply requires an applied source configuration");
    };
    let staged = state
        .staged
        .context("existing apply has no staged generation")?;
    let old = Rows::new(&source.active);
    let pending = Rows::new(&source.staged);
    let published = staged
        .entries
        .iter()
        .map(|(name, _)| name.to_ascii_lowercase())
        .collect::<BTreeSet<_>>();
    let removed = active
        .entries
        .iter()
        .map(|(name, _)| name.to_ascii_lowercase())
        .filter(|name| !published.contains(name))
        .collect::<BTreeSet<_>>();
    let effective = old.overlay(&pending, &removed);
    let provider = Provider {
        old,
        staged: pending,
        effective,
        profile,
        old_roles: OnceCell::new(),
        effective_roles: OnceCell::new(),
    };
    let lifecycle = super::help_search::prove_asset_lifecycle(
        &provider.old,
        &provider.staged,
        &active,
        &staged,
    )?;
    let mut staged_names = provider
        .staged
        .rows
        .keys()
        .cloned()
        .collect::<std::collections::BTreeSet<_>>();
    let deleted = provider.staged.content("deleted");
    if deleted.as_ref().is_some_and(|bytes| {
        std::str::from_utf8(bytes)
            .is_ok_and(|text| text.trim_start_matches('\u{feff}').trim() == "0")
    }) {
        staged_names.remove("deleted");
    }
    let versions = |row: crate::mssql_config_apply::versions::VersionsRow| {
        row.entries
            .into_iter()
            .map(|(name, id)| (name.to_lowercase(), id.to_string()))
            .collect::<BTreeMap<_, _>>()
    };
    let old_versions = versions(active);
    let new_versions = versions(staged);
    let inputs = Inputs {
        xml_version: Some(
            match profile {
                BootstrapProfile::Platform83 => "2.20",
                BootstrapProfile::Platform85 => "2.21",
            }
            .into(),
        ),
        old_descriptors: provider.old.descriptors()?,
        old_root: provider.old.complete_content("root")?,
        old_version: provider.old.complete_content("version")?,
        old_inventory: old_versions.keys().cloned().collect(),
        new_inventory: new_versions.keys().cloned().collect(),
        old_versions,
        new_versions,
        staged_descriptors: provider.staged.descriptors()?,
        staged_root: provider.staged.complete_content("root")?,
        staged_version: provider.staged.complete_content("version")?,
        staged_deleted: deleted,
        staged_has_versions: true,
        staged_names,
    };
    ensure!(
        inputs.old_root.is_some(),
        "active configuration has no root"
    );
    let mut verdict = ibcmd_apply_check::apply_check::check(&inputs, &provider);
    if lifecycle
        .as_ref()
        .is_some_and(|proof| !proof.removed.is_empty())
    {
        // A physical deletion is safe only after the complete version, row
        // and retained Help ownership proof. No other checker rule is removed.
        verdict.reasons.retain(|reason| {
            reason.rule != ibcmd_apply_check::apply_check::RuleId::DeletedRowNotEmpty
                || !reason.file_name.eq_ignore_ascii_case(
                    ibcmd_restructure::service_cache::configuration_rows::DELETED,
                )
        });
        verdict.needs_restructuring = !verdict.reasons.is_empty();
    }
    Ok((verdict, lifecycle))
}
