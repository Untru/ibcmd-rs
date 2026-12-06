//! The existing default apply-check rules over complete in-memory row preimages.

use std::{
    cell::OnceCell,
    collections::{BTreeMap, BTreeSet},
};

use anyhow::{Context, Result, ensure};
use ibcmd_apply_check::apply_check::{Inputs, RowProvider, Verdict};
use ibcmd_compiler_families::compiler::bodies::rights::initial::Layout;
use ibcmd_restructure_engine::restructure::{
    bootstrap::{BootstrapProfile, ExistingRoleRightsInventory},
    plan::row_bytes,
};

use crate::{
    mssql_config_apply::versions::VersionsRow,
    snapshot::{ActiveConfiguration, ConfigurationSnapshot, StoredRow},
};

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

    pub(super) fn contains(&self, name: &str) -> bool {
        self.rows.contains_key(&name.to_lowercase())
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

    pub(super) fn same_payload(&self, other: &Self, name: &str) -> bool {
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

    pub(super) fn packed_descriptor_inventory(&self) -> Result<BTreeMap<String, Vec<u8>>> {
        self.rows
            .keys()
            .filter(|name| {
                name.as_str() == ibcmd_restructure::service_cache::configuration_rows::ROOT
                    || uuid::Uuid::parse_str(name).is_ok()
            })
            .map(|name| {
                Ok((
                    name.clone(),
                    self.stored(name).context("indexed descriptor vanished")?,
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
    roles: RoleInventories,
    templates: super::templates::TemplateAdmission,
}

struct RoleInventories {
    profile: BootstrapProfile,
    old_roles: OnceCell<ExistingRoleRightsInventory>,
    effective_roles: OnceCell<ExistingRoleRightsInventory>,
    active_version_names: Option<BTreeSet<String>>,
}

impl RoleInventories {
    fn new(profile: BootstrapProfile) -> Self {
        Self {
            profile,
            old_roles: OnceCell::new(),
            effective_roles: OnceCell::new(),
            active_version_names: None,
        }
    }

    fn with_active_versions(profile: BootstrapProfile, active: &VersionsRow) -> Result<Self> {
        Ok(Self {
            active_version_names: Some(version_entries(active)?.into_keys().collect()),
            ..Self::new(profile)
        })
    }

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

    fn validate(
        &self,
        old: &Rows<'_>,
        effective: &Rows<'_>,
        name: &str,
        packed: &[u8],
    ) -> Result<()> {
        let ibcmd_apply_check::apply_check::roles::RowName::Body { owner, .. } =
            ibcmd_apply_check::apply_check::roles::parse_row_name(name)
        else {
            anyhow::bail!("Rights body has no metadata owner");
        };
        let old_inventory = self.role_inventory(old, &self.old_roles)?;
        if let Some(before) = old.stored(name) {
            old_inventory
                .validate_stored(owner, &before)
                .context("active Role Rights preimage")?;
        } else {
            // A new or genuinely empty retained Role has no active optional
            // body. Bind that absence to the complete old descriptor graph,
            // physical owner row and the validated active version census.
            // A versioned but physically missing body is an invalid preimage,
            // not a valid empty role. Publication still requires the native
            // membership/body lifecycle and associated security transition.
            let active_names = self
                .active_version_names
                .as_ref()
                .context("absent Role Rights body has no bound active version census")?;
            let declared = old_inventory.contains_declared_role(owner)?;
            ensure!(
                old.contains(owner) == declared
                    && active_names.contains(&owner.to_ascii_lowercase()) == declared,
                "Role owner membership, physical row and active version census disagree"
            );
            ensure!(
                !active_names.contains(&name.to_ascii_lowercase()),
                "active Role Rights version has no physical body"
            );
        }
        self.role_inventory(effective, &self.effective_roles)?
            .validate_stored(owner, packed)
            .context("effective Role Rights body")
    }
}

/// Compute exact Rights body names from the declared active and effective
/// Role membership without fetching any unrelated body or decoding the entire
/// descriptor graph. SQL uses this census even for physically absent stages.
pub(crate) fn role_body_names(
    active: &[StoredRow],
    staged: &[StoredRow],
) -> Result<BTreeSet<String>> {
    root_body_names(active, staged, Layout::KIND, Layout::BODY_SUFFIX)
}

pub(super) fn root_body_names(
    active: &[StoredRow],
    staged: &[StoredRow],
    family: &str,
    suffix: &str,
) -> Result<BTreeSet<String>> {
    root_body_names_many(active, staged, &[(family, suffix)])
}

pub(super) fn root_body_names_many(
    active: &[StoredRow],
    staged: &[StoredRow],
    routes: &[(&str, &str)],
) -> Result<BTreeSet<String>> {
    Ok(root_body_kinds_many(active, staged, routes)?
        .into_keys()
        .collect())
}

/// Preserve the declaring family as well as the selected row name, so an
/// early packed-body refusal can distinguish format-identical suffixes.
pub(super) fn root_body_kinds_many<'a>(
    active: &[StoredRow],
    staged: &[StoredRow],
    routes: &[(&'a str, &str)],
) -> Result<BTreeMap<String, &'a str>> {
    let old = Rows::new(active);
    let pending = Rows::new(staged);
    let effective = old.overlay(&pending, &BTreeSet::new());
    let mut names = BTreeMap::new();
    for config in [&old, &effective] {
        let facts = super::help_props::configuration_facts(config)?;
        for (kind, ids) in &facts.children {
            let Some((family, suffix)) = routes.iter().find(|(family, _)| kind == family) else {
                continue;
            };
            for id in ids {
                let name = format!("{}.{suffix}", id.to_ascii_lowercase());
                ensure!(
                    names
                        .insert(name.clone(), *family)
                        .is_none_or(|prior| prior == *family),
                    "declared body {name} has inconsistent owner families"
                );
            }
        }
    }
    Ok(names)
}

pub(super) fn version_entries(map: &VersionsRow) -> Result<BTreeMap<String, uuid::Uuid>> {
    let entries = map
        .entries
        .iter()
        .map(|(name, version)| (name.to_ascii_lowercase(), *version))
        .collect::<BTreeMap<_, _>>();
    ensure!(
        entries.len() == map.entries.len(),
        "duplicate logical version entries"
    );
    Ok(entries)
}

/// Native ordinary CF conversion can first list the retained embedded root
/// and version services with nil identities, without staging those physical
/// rows. They already exist in CONFIG; do not let the semantic descriptor
/// checker treat their first manifest spelling as an added application file.
/// All nonnil, staged, missing or otherwise unproved service changes retain
/// the original checker treatment. The stage's actual physical census is
/// independently bound by the publication planner.
fn bind_retained_cf_service_versions(
    old: &Rows<'_>,
    pending: &Rows<'_>,
    old_versions: &mut BTreeMap<String, String>,
    new_versions: &BTreeMap<String, String>,
) -> Result<()> {
    use ibcmd_restructure::{
        brace::NIL_UUID,
        configuration_service::{parse_root_plain, parse_version_plain},
        service_cache::configuration_rows::{ROOT, VERSION, VERSIONS},
    };
    if !pending.contains(VERSIONS)
        || old_versions.get(VERSIONS) == new_versions.get(VERSIONS)
        || new_versions
            .get(VERSIONS)
            .and_then(|id| uuid::Uuid::parse_str(id).ok())
            .is_none_or(|id| id.is_nil())
    {
        return Ok(());
    }
    for name in [ROOT, VERSION] {
        if old_versions.contains_key(name)
            || new_versions.get(name).map(String::as_str) != Some(NIL_UUID)
            || pending.contains(name)
            || !old.contains(name)
        {
            continue;
        }
        let plain = old
            .complete_content(name)?
            .context("retained CF service content missing")?;
        if name == ROOT {
            parse_root_plain(&plain)?;
        } else {
            parse_version_plain(&plain)?;
        }
        old_versions.insert(name.to_owned(), NIL_UUID.to_owned());
    }
    Ok(())
}

/// SQL only transfers active Rights bodies needed by the selected stage.
/// A changed version entry still needs an exact presence/absence witness.
pub(crate) fn active_role_body_names(
    names: &BTreeSet<String>,
    staged_rows: &[StoredRow],
    active_versions: &VersionsRow,
    staged_versions: &VersionsRow,
) -> Result<BTreeSet<String>> {
    let old = version_entries(active_versions)?;
    let new = version_entries(staged_versions)?;
    let staged = Rows::new(staged_rows);
    Ok(names
        .iter()
        .filter(|name| {
            staged.rows.contains_key(*name)
                || (new.contains_key(*name) && old.get(*name) != new.get(*name))
        })
        .cloned()
        .collect())
}

/// Admit changed existing Rights bodies from the exact selected SQL inputs.
/// Do not admit role creation/deletion or dynamic Rights here. The caller
/// binds the complete selected physical parts and all selected absences.
pub(crate) fn validate_selected_role_bodies(
    active: &[StoredRow],
    staged: &[StoredRow],
    names: &BTreeSet<String>,
    active_versions: &VersionsRow,
    staged_versions: &VersionsRow,
    profile: BootstrapProfile,
) -> Result<()> {
    let old = Rows::new(active);
    let pending = Rows::new(staged);
    let before = version_entries(active_versions)?;
    let after = version_entries(staged_versions)?;
    let removed = before
        .keys()
        .filter(|name| !after.contains_key(*name))
        .cloned()
        .collect();
    let effective = old.overlay(&pending, &removed);
    let inventories = RoleInventories::with_active_versions(profile, active_versions)?;
    for name in names {
        let next = pending.stored(name);
        if next.is_none() {
            ensure!(
                !after.contains_key(name) || before.get(name) == after.get(name),
                "changed Role Rights version has no staged body: {name}"
            );
            continue;
        }
        let next = next.context("selected Role Rights body disappeared")?;
        let previous = old
            .stored(name)
            .context("staged Role Rights has no active body")?;
        let old_version = before
            .get(name)
            .filter(|version| !version.is_nil())
            .context("active Role Rights has no version")?;
        let new_version = after
            .get(name)
            .filter(|version| !version.is_nil())
            .context("staged Role Rights has no version")?;
        if previous == next {
            continue;
        }
        ensure!(
            old_version != new_version,
            "changed Role Rights body reuses an active version: {name}"
        );
        inventories.validate(&old, &effective, name, &next)?;
    }
    Ok(())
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
        if super::templates::is_copy_resource_kind(owner_kind) {
            return self.templates.validate(
                &self.old,
                &self.staged,
                &self.effective,
                name,
                owner_kind,
                suffix,
            );
        }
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
            return self.roles.validate(&self.old, &self.effective, name, &blob);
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
                SourceAssetRole::Schedule => {
                    ibcmd_restructure::scheduled_jobs::validate_schedule_record(
                        &ibcmd_restructure::brace::parse_row_strict(&plain)?,
                    )?;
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
    check_change_with_lifecycle(source, profile).map(|(verdict, _, _)| verdict)
}

pub(super) fn check_change_with_lifecycle(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
) -> Result<(
    Verdict,
    Option<super::help_search::HelpAssetLifecycle>,
    bool,
)> {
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
        roles: RoleInventories::with_active_versions(profile, &active)?,
        templates: super::templates::TemplateAdmission::new(profile, &active, &staged)?,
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
    let mut old_versions = versions(active);
    let new_versions = versions(staged);
    bind_retained_cf_service_versions(
        &provider.old,
        &provider.staged,
        &mut old_versions,
        &new_versions,
    )?;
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
    Ok((verdict, lifecycle, provider.templates.changed()))
}

#[cfg(test)]
use crate::role_fixture;

#[cfg(test)]
use crate::template_fixture;

#[cfg(test)]
use crate::style_fixture;

#[cfg(test)]
mod embedded_service_tests {
    use super::*;
    use crate::snapshot::StoredTimestamp;
    use ibcmd_restructure::{
        brace::NIL_UUID,
        names::deflate,
        service_cache::configuration_rows::{ROOT, VERSION, VERSIONS},
    };

    fn row(name: &str, plain: &[u8]) -> StoredRow {
        let bytes = deflate(plain).unwrap();
        let stamp = StoredTimestamp::SqlServer("2026-12-04T00:00:00".into());
        StoredRow {
            name: name.into(),
            part: 0,
            creation: stamp.clone(),
            modified: stamp,
            attributes: 0,
            data_size: bytes.len() as u64,
            bytes,
        }
    }
    #[test]
    fn retained_cf_nil_embedded_services_bind_physical_preimages_without_new_file_admission() {
        let id = "817af222-0000-4000-8000-000000000001";
        let active = vec![
            row(ROOT, format!("{{2,{id},}}").as_bytes()),
            row(VERSION, b"{{216,0,{80327,0}}}"),
        ];
        let staged = vec![row(VERSIONS, b"generation placeholder")];
        let new = BTreeMap::from([
            (ROOT.into(), NIL_UUID.into()),
            (VERSION.into(), NIL_UUID.into()),
            (VERSIONS.into(), id.into()),
        ]);
        let mut old = BTreeMap::new();
        bind_retained_cf_service_versions(&Rows::new(&active), &Rows::new(&staged), &mut old, &new)
            .unwrap();
        assert_eq!(
            old,
            BTreeMap::from([
                (ROOT.into(), NIL_UUID.into()),
                (VERSION.into(), NIL_UUID.into())
            ])
        );
        let mut stale = BTreeMap::from([(VERSIONS.into(), id.into())]);
        bind_retained_cf_service_versions(
            &Rows::new(&active),
            &Rows::new(&staged),
            &mut stale,
            &new,
        )
        .unwrap();
        assert_eq!(stale.len(), 1);
        for (active_rows, pending_rows, non_nil, expected) in [
            (active.clone(), Vec::new(), false, BTreeSet::new()),
            (
                vec![active[0].clone()],
                staged.clone(),
                false,
                BTreeSet::from([ROOT.to_owned()]),
            ),
            (
                active.clone(),
                staged.clone(),
                true,
                BTreeSet::from([VERSION.to_owned()]),
            ),
            (
                active.clone(),
                vec![staged[0].clone(), active[0].clone()],
                false,
                BTreeSet::from([VERSION.to_owned()]),
            ),
        ] {
            let mut new = new.clone();
            if non_nil {
                new.insert(ROOT.into(), id.into());
            }
            let mut old = BTreeMap::new();
            bind_retained_cf_service_versions(
                &Rows::new(&active_rows),
                &Rows::new(&pending_rows),
                &mut old,
                &new,
            )
            .unwrap();
            assert_eq!(old.keys().cloned().collect::<BTreeSet<_>>(), expected);
        }
        let malformed = vec![row(ROOT, b"{2,invalid,}"), active[1].clone()];
        assert!(
            bind_retained_cf_service_versions(
                &Rows::new(&malformed),
                &Rows::new(&staged),
                &mut BTreeMap::new(),
                &new
            )
            .is_err()
        );
    }
}

#[cfg(test)]
mod style_tests {
    use super::*;
    use crate::snapshot::StoredTimestamp;
    fn row(name: &str, bytes: Vec<u8>) -> StoredRow {
        let stamp = StoredTimestamp::SqlServer("2026-01-01T00:00:00".into());
        StoredRow {
            name: name.into(),
            part: 0,
            creation: stamp.clone(),
            modified: stamp,
            attributes: 0,
            data_size: bytes.len() as u64,
            bytes,
        }
    }
    #[test]
    fn existing_style_copy_gate_accepts_closed_typed_body() {
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let style_fixture::StyleStage {
                packed,
                body,
                item,
                changed,
            } = style_fixture::style_stage(profile);
            assert!(packed.contains_key(&item));
            let active = packed
                .iter()
                .map(|(name, bytes)| row(name, bytes.clone()))
                .collect::<Vec<_>>();
            let stage = vec![row(&body, changed)];
            let before =
                crate::mssql_config_apply::versions::parse_versions(&packed["versions"]).unwrap();
            let after = crate::mssql_config_apply::versions::parse_versions(
                &ibcmd_module_blob::patch_versions_blob_bytes(
                    &packed["versions"],
                    std::slice::from_ref(&body),
                    false,
                )
                .unwrap()
                .blob,
            )
            .unwrap();
            let old = Rows::new(&active);
            let staged = Rows::new(&stage);
            let effective = old.overlay(&staged, &BTreeSet::new());
            let provider = Provider {
                old,
                staged,
                effective,
                roles: RoleInventories::new(profile),
                templates: super::super::templates::TemplateAdmission::new(
                    profile, &before, &after,
                )
                .unwrap(),
            };
            provider.validate_copy_body(&body, "Style", "0").unwrap();
        }
    }

    #[test]
    fn existing_style_body_reference_and_descriptor_cohort_are_closed() {
        use ibcmd_restructure::configuration_service::inflate_complete_row;
        use ibcmd_restructure::names::deflate;
        use ibcmd_restructure_engine::restructure::bootstrap::ExistingResourceInventory;
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let style_fixture::StyleStage {
                packed,
                body,
                item,
                changed,
            } = style_fixture::style_stage(profile);
            let inventory = ExistingResourceInventory::from_effective(&packed, profile).unwrap();
            let old = &packed[&body];
            let valid = |from: &[u8], to: &[u8]| {
                inventory.validate_transition(&inventory, &body, "Style", "0", from, to)
            };
            valid(old, &changed).unwrap();
            let plaintext = String::from_utf8(inflate_complete_row(&changed).unwrap()).unwrap();
            let other_uuid = body.strip_suffix(".0").unwrap();
            // A valid UUID is not a declared StyleItem, and a font entry may
            // not use a declared color identity.
            let invalid_reference =
                deflate(plaintext.replace(&item, other_uuid).as_bytes()).unwrap();
            let wrong_kind = deflate(
                plaintext
                    .replace(&format!("{item}}},0,"), &format!("{item}}},1,"))
                    .as_bytes(),
            )
            .unwrap();
            let mut trailing = changed.clone();
            trailing.push(0);
            let mut truncated = changed.clone();
            truncated.pop();
            for wrong in [&invalid_reference, &wrong_kind, &trailing, &truncated] {
                assert!(valid(old, wrong).is_err());
                assert!(valid(wrong, &changed).is_err());
            }
            let opaque = b"previously retained unclassified Style frame";
            valid(opaque, opaque).unwrap();
            assert!(
                inventory
                    .validate_transition(
                        &inventory,
                        &format!("{item}.0"),
                        "Style",
                        "0",
                        old,
                        &changed
                    )
                    .is_err()
            );
            assert!(
                inventory
                    .validate_transition(&inventory, &body, "Style", "1", old, &changed)
                    .is_err()
            );
            assert!(
                inventory
                    .validate_transition(&inventory, &body, "Template", "0", old, &changed)
                    .is_err()
            );
            let plain_item =
                String::from_utf8(inflate_complete_row(&packed[&item]).unwrap()).unwrap();
            let mut modified = packed.clone();
            let changed_descriptor =
                plain_item.replace("CovStyleColorTomato", "CovStyleColorDifferent");
            assert_ne!(changed_descriptor, plain_item);
            modified.insert(item, deflate(changed_descriptor.as_bytes()).unwrap());
            let altered = ExistingResourceInventory::from_effective(&modified, profile).unwrap();
            assert!(
                inventory
                    .validate_transition(&altered, &body, "Style", "0", old, &changed)
                    .is_err()
            );
        }
    }

    #[test]
    fn selected_sql_style_copy_census_and_scope_is_bound() {
        use super::super::templates::TemplateAdmission;
        use crate::snapshot::mssql::{SelectedGuardScope, SelectedTable, guard_named_rows};
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let style_fixture::StyleStage {
                packed,
                body,
                changed,
                ..
            } = style_fixture::style_stage(profile);
            let active = packed
                .iter()
                .map(|(name, bytes)| row(name, bytes.clone()))
                .collect::<Vec<_>>();
            let before =
                crate::mssql_config_apply::versions::parse_versions(&packed["versions"]).unwrap();
            let after = crate::mssql_config_apply::versions::parse_versions(
                &ibcmd_module_blob::patch_versions_blob_bytes(
                    &packed["versions"],
                    std::slice::from_ref(&body),
                    false,
                )
                .unwrap()
                .blob,
            )
            .unwrap();
            let cut = changed.len() / 2;
            let mut a = row(&body, changed[..cut].to_vec());
            let mut b = row(&body, changed[cut..].to_vec());
            a.data_size = changed.len() as u64;
            b.data_size = changed.len() as u64;
            b.part = 1;
            let stage = vec![a, b];
            let admission = TemplateAdmission::new(profile, &before, &after).unwrap();
            let names = admission.retained_body_names(&active, &stage).unwrap();
            assert_eq!(names.len(), 2); // Includes the other declared but absent Style body.
            assert!(names.contains(&body));
            assert_eq!(
                admission.required_active_names(&names, &stage),
                BTreeSet::from([body.clone()])
            );
            admission
                .validate_selected(&active, &stage, &names, true, false)
                .unwrap();
            for (rows, allow, history) in [
                (stage.as_slice(), false, false),
                (stage.as_slice(), true, true),
                (&stage[..1], true, false),
                (&[][..], true, false),
            ] {
                assert!(
                    admission
                        .validate_selected(&active, rows, &names, allow, history)
                        .is_err()
                );
            }
            let guard = guard_named_rows(
                SelectedGuardScope::Template,
                SelectedTable::ConfigSave,
                &names,
                &stage,
            )
            .unwrap();
            assert!(names.iter().all(|name| guard.contains(name)));
            assert!(guard.contains("HASHBYTES('SHA2_256'") && guard.contains("Creation"));
            let stale = TemplateAdmission::new(profile, &before, &before).unwrap();
            assert!(
                stale
                    .validate_selected(&active, &stage, &names, true, false)
                    .is_err()
            );
            let retained = [row(&body, packed[&body].clone())];
            stale
                .validate_selected(&active, &retained, &names, false, false)
                .unwrap();
        }
    }

    #[test]
    #[ignore = "read-only native receipts; supply IBCMD_EXISTING_STYLE_RECEIPTS (27 old/new, 85 old/new)"]
    fn frozen_native_style_cohorts() {
        use ibcmd_restructure_engine::restructure::bootstrap::ExistingResourceInventory;
        use serde_json::Value;
        fn load(file: &std::path::Path) -> Value {
            serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap()
        }
        fn streams(snapshot: &Value, table: &str) -> BTreeMap<String, Vec<u8>> {
            let mut parts = BTreeMap::new();
            for row in snapshot["services"][table].as_array().unwrap() {
                let name = row["name"].as_str().unwrap().to_ascii_lowercase();
                let part = row["part"].as_u64().unwrap();
                let hex = row["hex"].as_str().unwrap();
                let bytes = (0..hex.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                    .collect::<Vec<_>>();
                assert!(parts.insert((name, part), bytes).is_none());
            }
            let mut result = BTreeMap::<String, Vec<u8>>::new();
            for ((name, _part), bytes) in parts {
                result.entry(name).or_default().extend(bytes);
            }
            result
        }
        let files =
            std::env::split_paths(&std::env::var_os("IBCMD_EXISTING_STYLE_RECEIPTS").unwrap())
                .collect::<Vec<_>>();
        assert_eq!(files.len(), 4);
        for (profile, pair) in [BootstrapProfile::Platform83, BootstrapProfile::Platform85]
            .into_iter()
            .zip(files.chunks_exact(2))
        {
            let before = load(&pair[0]);
            let after = load(&pair[1]);
            let old = streams(&before, "CONFIG");
            let new = streams(&after, "CONFIG");
            let previous = ExistingResourceInventory::from_effective(&old, profile).unwrap();
            let effective = ExistingResourceInventory::from_effective(&new, profile).unwrap();
            let changed = previous
                .body_names()
                .filter(|name| {
                    previous.kind(name) == Some("Style") && old.get(*name) != new.get(*name)
                })
                .collect::<Vec<_>>();
            assert_eq!(changed.len(), 1);
            let name = changed[0];
            previous
                .validate_transition(&effective, name, "Style", "0", &old[name], &new[name])
                .unwrap();
            let old_parameters = streams(&before, "PARAMS");
            let new_parameters = streams(&after, "PARAMS");
            let cache = old_parameters
                .keys()
                .filter(|name| name.ends_with(".si") || name.as_str() == "dbnames")
                .collect::<Vec<_>>();
            assert_eq!(cache.len(), 17);
            assert!(
                cache
                    .iter()
                    .all(|name| old_parameters[*name] == new_parameters[*name])
            );
            let native_tables = |snapshot: &Value| {
                snapshot["tables"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|t| {
                        (
                            t["name"].as_str().unwrap().to_owned(),
                            t["definition"].clone(),
                        )
                    })
                    .collect::<BTreeMap<_, _>>()
            };
            let old_tables = native_tables(&before);
            let new_tables = native_tables(&after);
            assert_eq!(old_tables.len(), 75);
            assert_eq!(old_tables, new_tables);
            println!(
                "native {profile:?}: one typed retained Style transition; 17/17 cache streams and 75/75 table definitions exact"
            );
        }
    }
}

#[cfg(test)]
mod template_tests {
    #[test]
    fn retained_unmeasured_template_codec_does_not_require_classifying_unchanged_body() {
        use ibcmd_restructure_engine::restructure::bootstrap::ExistingResourceInventory;
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let template_fixture::TemplateStage { packed, common, .. } =
                template_fixture::template_stage_variant(profile, "HTMLDocument", None);
            let graph = ExistingResourceInventory::from_effective(&packed, profile).unwrap();
            let opaque = &packed[&common];
            graph
                .validate_transition(&graph, &common, "CommonTemplate", "0", opaque, opaque)
                .unwrap();
            let changed =
                ibcmd_restructure::names::deflate(b"different unclassified HTML body").unwrap();
            assert!(
                graph
                    .validate_transition(&graph, &common, "CommonTemplate", "0", opaque, &changed)
                    .is_err()
            );
        }
    }
    use super::*;
    use crate::snapshot::StoredTimestamp;
    fn row(name: &str, bytes: Vec<u8>) -> StoredRow {
        let stamp = StoredTimestamp::SqlServer("2026-01-01T00:00:00".into());
        StoredRow {
            name: name.into(),
            part: 0,
            creation: stamp.clone(),
            modified: stamp,
            attributes: 0,
            data_size: bytes.len() as u64,
            bytes,
        }
    }
    fn rows(packed: &BTreeMap<String, Vec<u8>>) -> Vec<StoredRow> {
        packed
            .iter()
            .map(|(name, bytes)| row(name, bytes.clone()))
            .collect()
    }
    fn versions(packed: &BTreeMap<String, Vec<u8>>, changed: &[String]) -> VersionsRow {
        let bytes = if changed.is_empty() {
            packed["versions"].clone()
        } else {
            ibcmd_module_blob::patch_versions_blob_bytes(&packed["versions"], changed, false)
                .unwrap()
                .blob
        };
        crate::mssql_config_apply::versions::parse_versions(&bytes).unwrap()
    }
    #[test]
    fn existing_template_copy_gate_accepts_complete_high_expansion_text() {
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let template_fixture::TemplateStage {
                packed,
                common,
                owned,
                catalog,
                changed,
            } = template_fixture::template_stage(profile);
            assert!(packed.contains_key(&catalog));
            let active = packed
                .iter()
                .map(|(name, bytes)| row(name, bytes.clone()))
                .collect::<Vec<_>>();
            let stage = vec![row(&common, changed.clone()), row(&owned, changed)];
            let before =
                crate::mssql_config_apply::versions::parse_versions(&packed["versions"]).unwrap();
            let after = crate::mssql_config_apply::versions::parse_versions(
                &ibcmd_module_blob::patch_versions_blob_bytes(
                    &packed["versions"],
                    &[common.clone(), owned.clone()],
                    false,
                )
                .unwrap()
                .blob,
            )
            .unwrap();
            let old = Rows::new(&active);
            let staged = Rows::new(&stage);
            let effective = old.overlay(&staged, &BTreeSet::new());
            let provider = Provider {
                old,
                staged,
                effective,
                roles: RoleInventories::new(profile),
                templates: super::super::templates::TemplateAdmission::new(
                    profile, &before, &after,
                )
                .unwrap(),
            };
            provider
                .validate_copy_body(&common, "CommonTemplate", "0")
                .unwrap();
            provider
                .validate_copy_body(&owned, "Template", "0")
                .unwrap();
        }
    }

    #[test]
    fn template_owner_type_suffix_and_complete_streams_are_bound_on_both_generations() {
        use ibcmd_restructure_engine::restructure::bootstrap::ExistingTemplateInventory;
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let template_fixture::TemplateStage {
                packed,
                common,
                owned,
                catalog,
                changed,
            } = template_fixture::template_stage(profile);
            let inventory = ExistingTemplateInventory::from_effective(&packed, profile).unwrap();
            assert_eq!(
                inventory.body_names().cloned().collect::<BTreeSet<_>>(),
                BTreeSet::from([common.clone(), owned.clone()])
            );
            for (name, kind) in [(&common, "CommonTemplate"), (&owned, "Template")] {
                let old = &packed[name];
                inventory
                    .validate_transition(&inventory, name, kind, "0", old, &changed)
                    .unwrap();
                // Re-edit over a published, highly compressible active body.
                inventory
                    .validate_transition(&inventory, name, kind, "0", &changed, old)
                    .unwrap();
                inventory
                    .validate_transition(&inventory, name, kind, "0", &changed, &changed)
                    .unwrap();
                let trailing = [changed.as_slice(), b"junk"].concat();
                for malformed in [&changed[..changed.len() - 1], trailing.as_slice()] {
                    assert!(
                        inventory
                            .validate_transition(&inventory, name, kind, "0", old, malformed)
                            .is_err()
                    );
                    assert!(
                        inventory
                            .validate_transition(&inventory, name, kind, "0", malformed, old)
                            .is_err()
                    );
                }
                assert!(
                    inventory
                        .validate_transition(&inventory, name, kind, "1", old, &changed)
                        .is_err()
                );
                let wrong = if kind == "Template" {
                    "CommonTemplate"
                } else {
                    "Template"
                };
                assert!(
                    inventory
                        .validate_transition(&inventory, name, wrong, "0", old, &changed)
                        .is_err()
                );
            }
            assert!(
                inventory
                    .validate_transition(
                        &inventory,
                        &format!("{catalog}.0"),
                        "Template",
                        "0",
                        &changed,
                        &changed
                    )
                    .is_err()
            );
            let wrong_type = template_fixture::template_stage_variant(profile, "BinaryData", None);
            let wrong_type =
                ExistingTemplateInventory::from_effective(&wrong_type.packed, profile).unwrap();
            assert!(
                inventory
                    .validate_transition(
                        &wrong_type,
                        &common,
                        "CommonTemplate",
                        "0",
                        &packed[&common],
                        &changed
                    )
                    .unwrap_err()
                    .to_string()
                    .contains("type changed")
            );
            let wrong_parent = template_fixture::template_stage_variant(
                profile,
                "TextDocument",
                Some("4252c769-9f26-4385-a172-8043c221e856"),
            );
            assert_eq!(wrong_parent.owned, owned);
            assert_ne!(wrong_parent.catalog, catalog);
            let wrong_parent =
                ExistingTemplateInventory::from_effective(&wrong_parent.packed, profile).unwrap();
            assert!(
                inventory
                    .validate_transition(
                        &wrong_parent,
                        &owned,
                        "Template",
                        "0",
                        &packed[&owned],
                        &changed
                    )
                    .unwrap_err()
                    .to_string()
                    .contains("owner")
            );
            let mut corrupt = packed.clone();
            corrupt
                .get_mut(&catalog)
                .unwrap()
                .extend_from_slice(b"trailing");
            assert!(ExistingTemplateInventory::from_effective(&corrupt, profile).is_err());
        }
    }

    #[test]
    fn selected_sql_template_parts_and_absences_require_exact_versions_and_scope() {
        use super::super::templates::TemplateAdmission;
        use crate::snapshot::mssql::{SelectedGuardScope, SelectedTable, guard_named_rows};
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let template_fixture::TemplateStage {
                packed,
                common,
                owned,
                changed,
                ..
            } = template_fixture::template_stage(profile);
            let before = versions(&packed, &[]);
            let after = versions(&packed, std::slice::from_ref(&common));
            let active = rows(&packed);
            let cut = changed.len() / 2;
            let mut a = row(&common, changed[..cut].to_vec());
            let mut b = row(&common, changed[cut..].to_vec());
            a.data_size = changed.len() as u64;
            b.data_size = changed.len() as u64;
            b.part = 1;
            let stage = vec![a, b];
            let admission = TemplateAdmission::new(profile, &before, &after).unwrap();
            let names = admission.retained_body_names(&active, &stage).unwrap();
            assert_eq!(names, BTreeSet::from([common.clone(), owned.clone()]));
            assert_eq!(
                admission.required_active_names(&names, &stage),
                BTreeSet::from([common.clone()])
            );
            admission
                .validate_selected(&active, &stage, &names, true, false)
                .unwrap();
            assert!(
                admission
                    .validate_selected(&active, &stage, &names, false, false)
                    .is_err()
            );
            assert!(
                admission
                    .validate_selected(&active, &stage, &names, true, true)
                    .is_err()
            );
            assert!(
                admission
                    .validate_selected(&active, &[], &names, true, false)
                    .is_err()
            );
            let same_versions = TemplateAdmission::new(profile, &before, &before).unwrap();
            assert!(
                same_versions
                    .validate_selected(&active, &stage, &names, true, false)
                    .is_err()
            );
            let unchanged = vec![row(&common, packed[&common].clone())];
            same_versions
                .validate_selected(&active, &unchanged, &names, false, false)
                .unwrap();
            let mut absent_old = active.clone();
            absent_old.retain(|r| r.name != common);
            assert!(
                admission
                    .validate_selected(&absent_old, &stage, &names, true, false)
                    .is_err()
            );
            let mut no_body = packed.clone();
            no_body.remove(&common);
            let absent_before = versions(&no_body, &[]);
            let lifecycle = TemplateAdmission::new(profile, &absent_before, &after).unwrap();
            let absent_active = rows(&no_body);
            let names = lifecycle
                .retained_body_names(&absent_active, &stage)
                .unwrap();
            assert!(
                lifecycle
                    .validate_selected(&absent_active, &stage, &names, true, false)
                    .is_err(),
                "a new optional CommonTemplate body requires the complete root lifecycle proof"
            );
            let guard = guard_named_rows(
                SelectedGuardScope::Template,
                SelectedTable::ConfigSave,
                &names,
                &stage,
            )
            .unwrap();
            assert!(
                guard.contains(&common)
                    && guard.contains(&owned)
                    && guard.contains("HASHBYTES('SHA2_256'")
                    && guard.contains("Creation")
                    && guard.contains("Attributes")
            );
            assert!(
                guard_named_rows(
                    SelectedGuardScope::Template,
                    SelectedTable::ConfigSave,
                    &names,
                    &stage[..1]
                )
                .is_err()
            );
            assert!(
                admission
                    .validate_selected(&active, &stage[..1], &names, true, false)
                    .is_err()
            );
        }
    }
}

#[cfg(test)]
mod role_tests {
    use super::*;
    use crate::{mssql_config_apply::versions::parse_versions, snapshot::StoredTimestamp};
    use ibcmd_restructure::names::{deflate, inflate};

    fn row(name: &str, bytes: Vec<u8>) -> StoredRow {
        let stamp = StoredTimestamp::SqlServer("2026-01-01T00:00:00".to_owned());
        StoredRow {
            name: name.to_owned(),
            part: 0,
            creation: stamp.clone(),
            modified: stamp,
            attributes: 0,
            data_size: bytes.len() as u64,
            bytes,
        }
    }

    #[test]
    fn new_role_sql_census_requires_an_exact_active_absence_witness() {
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let before = role_fixture::role_free_stage(profile);
            let after = role_fixture::role_stage(profile);
            let active = before
                .packed
                .iter()
                .map(|(name, bytes)| row(name, bytes.clone()))
                .collect::<Vec<_>>();
            let staged = after
                .packed
                .iter()
                .map(|(name, bytes)| row(name, bytes.clone()))
                .collect::<Vec<_>>();
            let old = parse_versions(&before.packed["versions"]).unwrap();
            let new = parse_versions(&after.packed["versions"]).unwrap();
            assert!(role_body_names(&active, &[]).unwrap().is_empty());
            let names = role_body_names(&active, &staged).unwrap();
            assert_eq!(names, BTreeSet::from([after.row.clone()]));
            assert_eq!(
                active_role_body_names(&names, &staged, &old, &new).unwrap(),
                names
            );
            assert!(!Rows::new(&active).contains(&after.row));

            let retained = role_fixture::role_without_body_stage(profile);
            let retained_active = retained
                .packed
                .iter()
                .map(|(name, bytes)| row(name, bytes.clone()))
                .collect::<Vec<_>>();
            let retained_versions = parse_versions(&retained.packed["versions"]).unwrap();
            assert_eq!(role_body_names(&retained_active, &[]).unwrap(), names);
            assert!(!Rows::new(&retained_active).contains(&after.row));
            assert_eq!(
                active_role_body_names(&names, &staged, &retained_versions, &new).unwrap(),
                names
            );
        }
    }

    #[test]
    fn selected_sql_role_assets_are_bound_to_graph_and_versions() {
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let role_fixture::RoleStage {
                packed,
                row: role,
                catalog,
                changed,
            } = role_fixture::role_stage(profile);
            let versions = parse_versions(&packed["versions"]).unwrap();
            let changed_versions = parse_versions(
                &ibcmd_module_blob::patch_versions_blob_bytes(
                    &packed["versions"],
                    std::slice::from_ref(&role),
                    false,
                )
                .unwrap()
                .blob,
            )
            .unwrap();
            let active: Vec<_> = packed
                .iter()
                .map(|(name, bytes)| row(name, bytes.clone()))
                .collect();
            let staged = vec![row(&role, changed.clone())];
            let names = role_body_names(&active, &staged).unwrap();
            assert_eq!(names, BTreeSet::from([role.clone()]));
            assert!(!names.contains(&format!("{catalog}.0")));
            assert_eq!(
                active_role_body_names(&names, &staged, &versions, &changed_versions).unwrap(),
                names
            );
            assert!(
                active_role_body_names(&names, &[], &versions, &versions)
                    .unwrap()
                    .is_empty()
            );
            assert_eq!(
                active_role_body_names(&names, &[], &versions, &changed_versions).unwrap(),
                names
            );
            validate_selected_role_bodies(
                &active,
                &staged,
                &names,
                &versions,
                &changed_versions,
                profile,
            )
            .unwrap();
            let reject = |staged: &[StoredRow], next: &VersionsRow| {
                assert!(
                    validate_selected_role_bodies(
                        &active, staged, &names, &versions, next, profile
                    )
                    .is_err()
                );
            };
            reject(&staged, &versions); // changed payload with same version
            reject(&[], &changed_versions); // changed version with no stage
            let missing_target = String::from_utf8(inflate(&changed).unwrap())
                .unwrap()
                .replace(&catalog, "deed0000-0000-4000-8000-000000000009");
            reject(
                &[row(&role, deflate(missing_target.as_bytes()).unwrap())],
                &changed_versions,
            );
            let unchanged = vec![row(&role, packed[&role].clone())];
            validate_selected_role_bodies(
                &active, &unchanged, &names, &versions, &versions, profile,
            )
            .unwrap();
            let without_body: Vec<_> = active.iter().filter(|r| r.name != role).cloned().collect();
            assert!(
                validate_selected_role_bodies(
                    &without_body,
                    &staged,
                    &names,
                    &versions,
                    &changed_versions,
                    profile
                )
                .is_err()
            );
        }
    }

    #[test]
    fn ordinary_role_rights_publication_keeps_schema_and_typed_cache_payloads() {
        use crate::{
            portable::{
                ChangeContext, RoleSecurityCensus, StructuralFacts, plan_change, plan_first,
            },
            restructure::extensions::ExtensionInputs,
            snapshot::{file, logical_stored_row},
            test_scratch::TestScratch,
        };
        use ibcmd_filedb::{Timestamp, open_for_write};
        use ibcmd_restructure::service_cache::{CACHE_ORDER, SI_VERSIONS};
        use ibcmd_restructure_engine::restructure::bootstrap::BootstrapOptions;
        use std::{fs, io::Read, path::PathBuf};

        let dir = std::env::temp_dir().join(format!("ibcmd-role-planner-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let scratch = TestScratch::adopt(dir);
        let input = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/file-infobase/tiny.1CD.gz");
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(fs::File::open(input).unwrap())
            .read_to_end(&mut bytes)
            .unwrap();
        fs::write(scratch.join("1Cv8.1CD"), bytes).unwrap();
        let mut session = open_for_write(&scratch).unwrap();
        let initial_snapshot = file::read(&mut session).unwrap().configuration;
        drop(session);
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let role_fixture::RoleStage {
                packed,
                row: role,
                changed,
                ..
            } = role_fixture::role_stage(profile);
            let mut initial = initial_snapshot.clone();
            let stamp = initial.active[0].modified.clone();
            let physical = |name: &str, bytes: Vec<u8>| StoredRow {
                name: name.to_owned(),
                part: 0,
                creation: stamp.clone(),
                modified: stamp.clone(),
                attributes: 0,
                data_size: bytes.len() as u64,
                bytes,
            };
            initial.active.clear();
            initial.staged = packed
                .iter()
                .map(|(name, bytes)| physical(name, bytes.clone()))
                .collect();
            initial
                .params
                .retain(|r| !r.name.ends_with(".si") && !r.name.eq_ignore_ascii_case(SI_VERSIONS));
            initial.files.retain(|r| {
                !r.name
                    .eq_ignore_ascii_case(ibcmd_restructure::service_cache::MOBILE_VERSIONS)
            });
            let first = plan_first(
                &initial,
                &BootstrapOptions {
                    profile,
                    ..BootstrapOptions::default()
                },
                &stamp,
            )
            .unwrap();
            let mut source = first.output().clone();
            let version = ibcmd_module_blob::patch_versions_blob_bytes(
                &packed["versions"],
                std::slice::from_ref(&role),
                false,
            )
            .unwrap()
            .blob;
            source.staged = vec![
                physical(&role, changed.clone()),
                physical("versions", version),
            ];
            let binding = "role planner synthetic stage".to_owned();
            let context =
                ChangeContext::verified(&source, binding.clone(), profile, false).unwrap();
            let before = source.fingerprint().unwrap();
            let now = StoredTimestamp::File(Timestamp::now_local().unwrap().0);
            assert!(plan_change(&source, &context, &now).is_err());
            assert_eq!(source.fingerprint().unwrap(), before);
            let empty = RoleSecurityCensus::read(|_, _| Ok(0)).unwrap();
            let facts = StructuralFacts::verified(
                &source,
                binding,
                BTreeSet::new(),
                ExtensionInputs {
                    adoptions_read: true,
                    ..Default::default()
                },
            )
            .unwrap()
            .with_role_security(empty);
            let context = context.with_structural_facts(&source, facts).unwrap();
            let plan = plan_change(&source, &context, &now).unwrap();
            let out = plan.output();
            assert!(out.staged.is_empty());
            assert!(plan.created_tables().is_empty());
            assert_eq!(out.published_schema, source.published_schema);
            assert_eq!(out.schema_storage, source.schema_storage);
            assert_eq!(
                logical_stored_row("Config", &out.active, &role).unwrap(),
                Some(changed)
            );
            for name in CACHE_ORDER
                .iter()
                .copied()
                .chain([ibcmd_restructure::service_cache::DB_NAMES])
            {
                assert_eq!(
                    logical_stored_row("Params", &source.params, name).unwrap(),
                    logical_stored_row("Params", &out.params, name).unwrap(),
                    "unexpected cache payload change: {name}"
                );
            }
            assert_ne!(
                logical_stored_row("Params", &source.params, SI_VERSIONS).unwrap(),
                logical_stored_row("Params", &out.params, SI_VERSIONS).unwrap()
            );
            for old in source
                .active
                .iter()
                .filter(|r| r.name != role && r.name != "versions")
            {
                assert!(out.active.contains(old));
            }
            assert_eq!(source.fingerprint().unwrap(), before);
        }
    }
}
