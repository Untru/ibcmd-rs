//! Existing ordinary copy admission over the complete held physical rows.
//! Metadata owner/kind resolution is the existing shared apply-check, not a
//! second approximation of its descriptor graph.

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
};

use anyhow::{Context, Result, ensure};
use ibcmd_apply_check::apply_check::{
    Inputs, RowProvider,
    roles::{RowName, parse_row_name},
};
use ibcmd_compiler::compiler::bodies::rights::{RoleRightsModel, decode_compatible_role_rights};
use ibcmd_compiler_families::compiler::families::assets::{
    SourceAssetCodec, SourceAssetRegistry, SourceAssetRole, validate_help_plaintext,
};
use ibcmd_metadata_model::metadata_model::root::{
    export::configuration_service_facts, validate_service_version_plain,
};
use ibcmd_module_blob::{DeletedEntryKind, parse_deleted_plain};
use ibcmd_restructure::{
    configuration_service::{
        ConfigurationVersions, inflate_complete_row, parse_native_database_versions_plain,
        parse_root_plain, parse_version_plain,
    },
    service_cache::{COMMON_TEMPLATE_KIND, ROLE_KIND, configuration_rows as service},
};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapProfile, RetainedTemplates, ServiceRow, retained_scalar_template_kind,
    validate_module_payload, validate_retained_scalar_template_body,
};
use ibcmd_schema::metadata_kind::{CATALOG_KIND, COMMON_MODULE_KIND};

use crate::snapshot::{ConfigurationSnapshot, StoredRow};

#[cfg(test)]
mod common_module_tests;

pub(super) struct Rows<'a> {
    rows: BTreeMap<String, Vec<&'a StoredRow>>,
}

impl<'a> Rows<'a> {
    /// The caller's snapshot fingerprint has checked the part sequences and
    /// declared totals; mixed spelling across parts is also unclassified.
    pub(super) fn new(rows: &'a [StoredRow]) -> Result<Self> {
        let mut groups = BTreeMap::<String, Vec<&StoredRow>>::new();
        for row in rows {
            crate::cancel::check()?;
            let parts = groups.entry(row.name.to_lowercase()).or_default();
            ensure!(
                parts.first().is_none_or(|first| first.name == row.name),
                "ambiguous physical row name {}",
                row.name
            );
            parts.push(row);
        }
        for parts in groups.values_mut() {
            parts.sort_by_key(|row| row.part);
        }
        Ok(Self { rows: groups })
    }

    pub(super) fn names(&self) -> impl Iterator<Item = &String> {
        self.rows.keys()
    }

    pub(super) fn contains(&self, name: &str) -> bool {
        self.rows.contains_key(&name.to_lowercase())
    }

    pub(super) fn stored(&self, name: &str) -> Option<Vec<u8>> {
        self.rows.get(&name.to_lowercase()).map(|parts| {
            parts
                .iter()
                .flat_map(|row| row.bytes.iter().copied())
                .collect()
        })
    }

    pub(super) fn same_bytes(&self, other: &Self, name: &str) -> bool {
        let key = name.to_lowercase();
        match (self.rows.get(&key), other.rows.get(&key)) {
            (Some(left), Some(right)) => left
                .iter()
                .flat_map(|row| &row.bytes)
                .eq(right.iter().flat_map(|row| &row.bytes)),
            (None, None) => true,
            _ => false,
        }
    }

    /// Full-source staging may renew timestamps on otherwise identical rows.
    pub(super) fn same_row_parts(&self, other: &Self, name: &str) -> bool {
        let key = name.to_lowercase();
        let (Some(left), Some(right)) = (self.rows.get(&key), other.rows.get(&key)) else {
            return false;
        };
        left.len() == right.len()
            && left.iter().zip(right).all(|(before, after)| {
                before.name == after.name
                    && before.part == after.part
                    && before.attributes == after.attributes
                    && before.data_size == after.data_size
                    && before.bytes == after.bytes
            })
    }

    /// Structural metadata does not change physical attribute flags on an
    /// unrelated or already retained row. Timestamps are stage-owned.
    pub(super) fn same_attributes(&self, other: &Self, name: &str) -> bool {
        let key = name.to_lowercase();
        let (Some(old), Some(new)) = (self.rows.get(&key), other.rows.get(&key)) else {
            return false;
        };
        let Some(first) = old.first() else {
            return false;
        };
        old.iter()
            .chain(new)
            .all(|row| row.attributes == first.attributes && row.name == first.name)
    }

    pub(super) fn plain(&self, name: &str) -> Result<Option<Vec<u8>>> {
        self.stored(name)
            .map(|row| inflate_complete_row(&row))
            .transpose()
            .with_context(|| format!("invalid complete row {name}"))
    }

    fn descriptors(&self) -> Result<BTreeMap<String, Vec<u8>>> {
        self.names()
            .filter(|name| matches!(parse_row_name(name), RowName::Descriptor(_)))
            .map(|name| {
                crate::cancel::check()?;
                let bytes = self.plain(name)?.context("indexed descriptor vanished")?;
                ibcmd_restructure::brace::parse_row_strict(&bytes)
                    .with_context(|| format!("incomplete descriptor {name}"))?;
                Ok((name.clone(), bytes))
            })
            .collect()
    }

    fn selected(&self, names: &[String]) -> BTreeMap<String, Vec<u8>> {
        names
            .iter()
            .filter_map(|name| self.stored(name).map(|bytes| (name.clone(), bytes)))
            .collect()
    }

    pub(super) fn versions(&self) -> Result<ConfigurationVersions> {
        parse_native_database_versions_plain(
            &self
                .plain(service::VERSIONS)?
                .context("missing complete versions map")?,
        )
    }
}

pub(super) fn is_service(name: &str) -> bool {
    [service::ROOT, service::VERSION, service::VERSIONS]
        .iter()
        .any(|service| name.eq_ignore_ascii_case(service))
}

pub(super) fn inventory(
    active: &Rows<'_>,
    stage: Option<&Rows<'_>>,
    versions: &ConfigurationVersions,
    profile: Option<BootstrapProfile>,
) -> Result<()> {
    let effective_contains =
        |name: &str| active.contains(name) || stage.is_some_and(|rows| rows.contains(name));
    for name in [service::ROOT, service::VERSION, service::VERSIONS] {
        ensure!(
            effective_contains(name),
            "ordinary configuration lacks {name}"
        );
    }
    let listed = &versions.entries;
    let rows = stage.unwrap_or(active);
    for name in rows.names() {
        ensure!(
            !name.ends_with(service::STAGE_NEW_SUFFIX),
            "unfinished configuration row {name}"
        );
        if stage.is_some() && name == service::DELETED {
            continue;
        }
        ensure!(
            is_service(name)
                || (listed.contains_key(name)
                    && matches!(
                        parse_row_name(name),
                        RowName::Descriptor(_) | RowName::Body { .. }
                    )),
            "unclassified physical configuration row {name}"
        );
    }
    for (name, version) in listed {
        crate::cancel::check()?;
        ensure!(
            effective_contains(name) || uuid::Uuid::parse_str(version)?.is_nil(),
            "versions entry has no complete physical row {name}"
        );
    }
    let plain = |name: &str| -> Result<Vec<u8>> {
        if let Some(rows) = stage
            && let Some(bytes) = rows.plain(name)?
        {
            return Ok(bytes);
        }
        active
            .plain(name)?
            .with_context(|| format!("missing service {name}"))
    };
    let root = parse_root_plain(&plain(service::ROOT)?)?;
    let owner = &root.configuration_uuid;
    ensure!(
        !uuid::Uuid::parse_str(owner)?.is_nil()
            && listed
                .get(owner)
                .is_some_and(|stamp| uuid::Uuid::parse_str(stamp).is_ok_and(|uuid| !uuid.is_nil()))
            && effective_contains(owner),
        "ordinary versions lacks its root descriptor"
    );
    let descriptor = ibcmd_restructure::brace::parse_row_strict(&plain(owner)?)?;
    let facts = configuration_service_facts(&descriptor)?;
    ensure!(
        facts.uuid == *owner,
        "ordinary root and configuration descriptor identities differ"
    );
    let version = plain(service::VERSION)?;
    // A repeated empty-stage no-op need not identify a target platform.
    // Bind the service compatibility even then, without inferring its target.
    // Actual publication checks the full selected profile's service contract.
    if let Some(profile) = profile {
        validate_service_version_plain(&version, facts.compatibility, xml_dialect(profile))?;
    } else {
        ensure!(
            parse_version_plain(&version)?.compatibility == facts.compatibility,
            "configuration version compatibility differs from its descriptor"
        );
    }
    if stage.is_some() {
        let old_root = parse_root_plain(
            &active
                .plain(service::ROOT)?
                .context("missing active root")?,
        )?;
        ensure!(
            old_root.configuration_uuid == root.configuration_uuid
                && old_root.signature == root.signature,
            "module-only stage changes the root identity or opaque signature"
        );
        // The checker below interprets the complete empty/removal marker
        // using the existing shared rule. Do not duplicate its protocol.
    }
    Ok(())
}

pub(super) fn xml_dialect(profile: BootstrapProfile) -> &'static str {
    match profile {
        BootstrapProfile::Platform83 => "2.20",
        BootstrapProfile::Platform85 => "2.21",
        BootstrapProfile::Platform854 => "2.22",
    }
}

/// Complete effective inventory and typed root binding for a native dispatch
/// or repeated empty-stage check. Path is entered only after the ordinary
/// physical inventory/reset guard has admitted every named native pair.
pub(crate) fn validate_native_inventory_bindings(
    source: &ConfigurationSnapshot,
    active: &ConfigurationVersions,
    staged: Option<&ConfigurationVersions>,
) -> Result<()> {
    let old = Rows::new(&source.active)?;
    inventory(&old, None, active, None)?;
    if let Some(versions) = staged {
        let stage = Rows::new(&source.staged)?;
        inventory(&old, Some(&stage), versions, None)?;
    }
    Ok(())
}

struct Provider<'a, 'r> {
    old: &'r Rows<'a>,
    staged: &'r Rows<'a>,
    changed: RefCell<BTreeSet<String>>,
    file_help: bool,
    changed_help: RefCell<BTreeSet<String>>,
    template_owners: RefCell<BTreeMap<String, String>>,
    cf_placeholder_body: Option<String>,
    profile: BootstrapProfile,
    compatibility: u32,
    file_role_rights: Option<&'r str>,
}

fn ordinary_module(blob: &[u8]) -> Result<()> {
    validate_module_payload(blob)?;
    // Do not try to interpret or regenerate protected/opaque module text.
    // The existing reader accepts only ordinary UTF-8 source in a container.
    if ibcmd_module_blob::unpack_plain_text_module_body(blob).is_none() {
        ibcmd_module_blob::unpack_module_blob_text(blob)?;
    }
    Ok(())
}

impl<'a, 'r> Provider<'a, 'r> {
    fn new(
        old: &'r Rows<'a>,
        staged: &'r Rows<'a>,
        profile: BootstrapProfile,
        file_help: bool,
        file_role_rights: Option<&'r str>,
    ) -> Result<Self> {
        Ok(Self {
            old,
            staged,
            changed: RefCell::default(),
            file_help,
            changed_help: RefCell::default(),
            template_owners: RefCell::default(),
            cf_placeholder_body: None,
            profile,
            file_role_rights,
            compatibility: parse_version_plain(
                &old.plain(service::VERSION)?
                    .context("missing active version")?,
            )?
            .compatibility,
        })
    }

    /// Classify every physically staged body of a declared CommonTemplate
    /// even when its bytes are identical. Both ordinary publication routes
    /// must bind the root owner, exact retained descriptor, suffix and codec.
    fn validate_staged_templates(&self, inputs: &Inputs, mode: OrdinaryStage) -> Result<()> {
        let root_owner =
            parse_root_plain(inputs.old_root.as_deref().context("missing active root")?)?
                .configuration_uuid;
        let root = ibcmd_restructure::brace::parse_row_strict(
            inputs
                .old_descriptors
                .get(&root_owner)
                .context("missing active root descriptor")?,
        )?;
        let templates: BTreeSet<_> = configuration_service_facts(&root)?
            .children
            .into_iter()
            .find_map(|(kind, ids)| (kind == COMMON_TEMPLATE_KIND).then_some(ids))
            .unwrap_or_default()
            .into_iter()
            .map(|id| id.to_ascii_lowercase())
            .collect();
        if templates.is_empty() {
            return Ok(());
        }
        let mut retained = RetainedTemplates::new(self.profile, self.compatibility)?;
        if mode == OrdinaryStage::IdenticalReimport
            && inputs.old_root == inputs.staged_root
            && self.old.same_row_parts(self.staged, &root_owner)
        {
            retained = retained.bind_reimport_root(&root, &inputs.old_descriptors)?;
        }
        for name in self.staged.names() {
            if let RowName::Body { owner, suffix } = parse_row_name(name)
                && templates.contains(owner)
            {
                self.validate_template_body(inputs, name, owner, suffix, &retained)?;
            }
        }
        Ok(())
    }

    fn validate_template_versions(&self, inputs: &Inputs) -> Result<()> {
        let changed = self.changed.borrow();
        for (owner, body) in self.template_owners.borrow().iter() {
            let placeholder = self.cf_placeholder_body.as_ref() == Some(body);
            for name in [owner, body] {
                let before = inputs
                    .old_versions
                    .get(name)
                    .context("scalar template has no active version entry")?;
                let after = inputs
                    .new_versions
                    .get(name)
                    .context("scalar template has no staged version entry")?;
                ensure!(
                    uuid::Uuid::parse_str(before)?.is_nil() == placeholder
                        && uuid::Uuid::parse_str(after)?.is_nil() == placeholder
                        && (!changed.contains(body) || before != after),
                    "selected scalar template owner/body version is nil or did not advance: {name}"
                );
            }
        }
        Ok(())
    }

    fn validate_template_body(
        &self,
        inputs: &Inputs,
        name: &str,
        owner: &str,
        suffix: &str,
        templates: &RetainedTemplates,
    ) -> Result<()> {
        // The caller binds the declared root owner; the shared apply
        // checker independently resolves it in its complete graph. Never
        // use byte equality alone to admit a physically staged Template.
        ensure!(
            self.staged.contains(owner) && self.old.same_bytes(self.staged, owner),
            "selected CommonTemplate requires its exact retained descriptor"
        );
        let descriptor = self
            .old
            .stored(owner)
            .context("missing retained CommonTemplate descriptor")?;
        let previous = self
            .old
            .stored(name)
            .context("existing CommonTemplate route has no prior body")?;
        // An unrelated module edit advances the generation of the entire
        // configuration. Compare only the two bound template identities.
        let placeholder = self.cf_placeholder_body.as_deref() == Some(name);
        let retained = [owner, name].iter().all(|&key| {
            inputs.old_versions.get(key).is_some_and(|version| {
                inputs.new_versions.get(key) == Some(version)
                    && uuid::Uuid::parse_str(version).is_ok_and(|id| id.is_nil() == placeholder)
            })
        });
        let copy = retained
            && self.old.same_row_parts(self.staged, owner)
            && self.old.same_row_parts(self.staged, name);
        ensure!(
            !placeholder || copy,
            "unversioned CF template requires an exact copy"
        );
        if copy {
            templates
                .validate_copy(owner, &descriptor, suffix, &previous)
                .context("invalid retained CommonTemplate body")?;
        } else {
            let kind = retained_scalar_template_kind(
                self.profile,
                self.compatibility,
                owner,
                &descriptor,
            )?;
            let next = self
                .staged
                .stored(name)
                .context("staged CommonTemplate body vanished")?;
            validate_retained_scalar_template_body(kind, suffix, &previous)
                .context("invalid retained CommonTemplate body")?;
            validate_retained_scalar_template_body(kind, suffix, &next)
                .context("invalid staged CommonTemplate body")?;
        }
        ensure!(
            self.template_owners
                .borrow_mut()
                .insert(owner.to_owned(), name.to_owned())
                .is_none(),
            "duplicate scalar template body role"
        );
        if !self.old.same_bytes(self.staged, name) {
            self.changed.borrow_mut().insert(name.to_owned());
        }
        Ok(())
    }
}

impl RowProvider for Provider<'_, '_> {
    fn old_rows(&self, names: &[String]) -> Result<BTreeMap<String, Vec<u8>>> {
        Ok(self.old.selected(names))
    }
    fn staged_rows(&self, names: &[String]) -> Result<BTreeMap<String, Vec<u8>>> {
        Ok(self.staged.selected(names))
    }
    fn validate_copy_body(&self, name: &str, owner_kind: &str, suffix: &str) -> Result<()> {
        if owner_kind == COMMON_TEMPLATE_KIND {
            let RowName::Body { owner, .. } = parse_row_name(name) else {
                anyhow::bail!("invalid CommonTemplate body identity");
            };
            ensure!(
                self.template_owners
                    .borrow()
                    .get(owner)
                    .is_some_and(|bound| bound == name),
                "CommonTemplate copy is not bound to its declared root owner and typed body"
            );
            return Ok(());
        }
        if self.old.same_bytes(self.staged, name) {
            return Ok(());
        }
        if self.file_role_rights == Some(name) {
            ensure!(
                owner_kind == ROLE_KIND
                    && SourceAssetRegistry
                        .route_by_suffix(owner_kind, suffix)
                        .is_some_and(|route| route.role() == SourceAssetRole::Rights),
                "retained Role Rights differ in ownership"
            );
            let after = self
                .staged
                .stored(name)
                .context("staged Role Rights vanished")?;
            let after = *decode_compatible_role_rights(&after, false)
                .context("invalid staged Role Rights")?
                .summary();
            if let Some(before) = self.old.stored(name) {
                ensure!(
                    self.old.same_attributes(self.staged, name),
                    "retained Role Rights differ in storage attributes"
                );
                let before = *decode_compatible_role_rights(&before, false)
                    .context("invalid active Role Rights")?
                    .summary();
                ensure!(
                    before.set_for_new_objects == after.set_for_new_objects
                        && before.set_for_attributes_by_default
                            == after.set_for_attributes_by_default
                        && before.independent_rights_of_child_objects
                            == after.independent_rights_of_child_objects,
                    "retained Role Rights default policy changed"
                );
            }
            self.changed.borrow_mut().insert(name.to_owned());
            return Ok(());
        }
        let old = self
            .old
            .stored(name)
            .context("existing body route has no prior body")?;
        let pending = self
            .staged
            .stored(name)
            .context("classified body vanished")?;
        match SourceAssetRegistry
            .route_by_suffix(owner_kind, suffix)
            .map(|route| route.codec())
        {
            Some(SourceAssetCodec::Module) => {
                ordinary_module(&old).context("active module is not ordinary copy-ready source")?;
                ordinary_module(&pending)
                    .context("staged module is not ordinary copy-ready source")?;
            }
            Some(SourceAssetCodec::Help) if self.file_help => {
                validate_help_plaintext(&inflate_complete_row(&old)?)
                    .context("invalid existing File Help body")?;
                validate_help_plaintext(&inflate_complete_row(&pending)?)
                    .context("invalid staged File Help body")?;
                self.changed_help.borrow_mut().insert(name.to_owned());
            }
            _ => anyhow::bail!("non-module body requires a typed lifecycle/service transition"),
        }
        self.changed.borrow_mut().insert(name.to_owned());
        Ok(())
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum OrdinaryStage {
    Change,
    IdenticalReimport,
    SqlModuleOrRefresh,
}

fn checked_inputs(
    old: &Rows<'_>,
    staged: &Rows<'_>,
    profile: BootstrapProfile,
    file_role_rights: Option<&str>,
) -> Result<Inputs> {
    checked_stage(
        old,
        staged,
        profile,
        file_role_rights,
        OrdinaryStage::Change,
    )
}

fn checked_stage(
    old: &Rows<'_>,
    staged: &Rows<'_>,
    profile: BootstrapProfile,
    file_role_rights: Option<&str>,
    mode: OrdinaryStage,
) -> Result<Inputs> {
    let old_versions = old.versions()?;
    let new_versions = staged.versions()?;
    inventory(old, None, &old_versions, Some(profile))?;
    inventory(old, Some(staged), &new_versions, Some(profile))?;
    let active_generation = uuid::Uuid::parse_str(&old_versions.generation)?;
    let staged_generation = uuid::Uuid::parse_str(&new_versions.generation)?;
    ensure!(
        !active_generation.is_nil()
            && !staged_generation.is_nil()
            && (active_generation == staged_generation)
                == (mode == OrdinaryStage::IdenticalReimport),
        "ordinary module generation is nil or reuses the active generation"
    );
    let members = |versions: &ConfigurationVersions| {
        versions
            .entries
            .keys()
            .filter(|name| !is_service(name) && file_role_rights != Some(name.as_str()))
            .cloned()
            .collect::<BTreeSet<_>>()
    };
    ensure!(
        members(&old_versions) == members(&new_versions),
        "object/asset membership requires a typed lifecycle transition"
    );
    let old_descriptors = old.descriptors()?;
    let staged_descriptors = staged.descriptors()?;
    Ok(Inputs {
        xml_version: Some(xml_dialect(profile).into()),
        old_descriptors,
        old_root: old.plain(service::ROOT)?,
        old_version: old.plain(service::VERSION)?,
        old_inventory: old_versions.entries.keys().cloned().collect(),
        new_inventory: new_versions.entries.keys().cloned().collect(),
        old_versions: old_versions.entries,
        new_versions: new_versions.entries,
        staged_descriptors,
        staged_root: staged.plain(service::ROOT)?,
        staged_version: staged.plain(service::VERSION)?,
        staged_deleted: staged.plain(service::DELETED)?,
        staged_has_versions: true,
        staged_names: staged.names().cloned().collect(),
    })
}

/// Run the shared semantic checker on the bytes captured by the backend.
pub(crate) fn compare_held_descriptors(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
) -> Result<ibcmd_apply_check::apply_check::Verdict> {
    let old = Rows::new(&source.active)?;
    let staged = Rows::new(&source.staged)?;
    let inputs = checked_inputs(&old, &staged, profile, None)?;
    let provider = Provider::new(&old, &staged, profile, false, None)?;
    let verdict = ibcmd_apply_check::apply_check::check(&inputs, &provider);
    provider.validate_template_versions(&inputs)?;
    Ok(verdict)
}

pub(crate) fn has_descriptor_changes(source: &ConfigurationSnapshot) -> Result<bool> {
    let old = Rows::new(&source.active)?;
    let staged = Rows::new(&source.staged)?;
    // Only dispatch here. The chosen route subsequently validates *all*
    // complete descriptor frames; do not inflate them twice just to find
    // whether a retained descriptor changed.
    for name in staged
        .names()
        .filter(|name| matches!(parse_row_name(name), RowName::Descriptor(_)))
    {
        if !old.same_bytes(&staged, name) && old.plain(name)? != staged.plain(name)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Select the locked File census for the exact Rights body of one declared Role.
pub(crate) fn retained_role_rights(source: &ConfigurationSnapshot) -> Result<Option<String>> {
    let old = Rows::new(&source.active)?;
    let staged = Rows::new(&source.staged)?;
    let rights = SourceAssetRegistry
        .route(ROLE_KIND, SourceAssetRole::Rights)
        .context("missing Role Rights storage route")?;
    let deleted = role_deletions(staged.plain(service::DELETED)?.as_deref())?;
    let candidates: BTreeSet<_> = staged
        .names()
        .chain(deleted.iter().map(|(name, _)| name))
        .map(|name| name.to_ascii_lowercase())
        .filter(|name| {
            matches!(
                parse_row_name(name),
                RowName::Body { suffix, .. }
                    if rights.suffix().strip_prefix('.') == Some(suffix)
            ) && !old.same_bytes(&staged, name)
        })
        .collect();
    if candidates.is_empty() {
        return Ok(None);
    }
    let root = parse_root_plain(&old.plain(service::ROOT)?.context("missing active root")?)?;
    let descriptor = old
        .plain(&root.configuration_uuid)?
        .context("missing active root descriptor")?;
    let descriptor = ibcmd_restructure::brace::parse_row_strict(&descriptor)?;
    let facts = configuration_service_facts(&descriptor)?;
    let Some((_, roles)) = facts.children.iter().find(|(kind, _)| kind == ROLE_KIND) else {
        return Ok(None);
    };
    let roles: BTreeSet<_> = roles.iter().map(|role| role.to_ascii_lowercase()).collect();
    let mut selected = candidates.into_iter().filter(
        |name| matches!(parse_row_name(name), RowName::Body { owner, .. } if roles.contains(owner)),
    );
    let body = selected.next();
    ensure!(
        selected.next().is_none(),
        "existing File Role publication requires one retained Rights body edit"
    );
    Ok(body)
}

fn role_deletions(plain: Option<&[u8]>) -> Result<Vec<(String, i64)>> {
    Ok(plain
        .map(parse_deleted_plain)
        .transpose()
        .context("invalid File deletion marker")?
        .unwrap_or_default())
}

/// Bind the optional asset membership, including the exact physical deletion marker.
fn validate_file_role_rights(
    old: &Rows<'_>,
    staged: &Rows<'_>,
    inputs: &mut Inputs,
    body: &str,
) -> Result<bool> {
    let root = parse_root_plain(inputs.old_root.as_deref().context("missing active root")?)?;
    ensure!(
        root.is_unsigned(),
        "retained Role Rights require an unsigned File stage"
    );
    let RowName::Body { owner, .. } = parse_row_name(body) else {
        anyhow::bail!("invalid retained Role Rights identity");
    };
    let owner_version = inputs
        .old_versions
        .get(owner)
        .context("retained Role descriptor has no active version")?;
    ensure!(
        !uuid::Uuid::parse_str(owner_version)?.is_nil(),
        "retained Role descriptor has a nil active version"
    );
    let before = inputs.old_versions.get(body);
    let after = inputs.new_versions.get(body);
    ensure!(
        old.contains(body) == before.is_some()
            && staged.contains(body) == after.is_some()
            && (before.is_some() || after.is_some()),
        "retained Role Rights body and version membership differ"
    );
    for version in before.into_iter().chain(after) {
        ensure!(
            !uuid::Uuid::parse_str(version)?.is_nil(),
            "retained Role Rights have a nil version"
        );
    }
    ensure!(
        old.same_attributes(staged, service::VERSIONS)
            && inputs
                .old_versions
                .keys()
                .filter(|name| name.as_str() != body)
                .eq(inputs
                    .new_versions
                    .keys()
                    .filter(|name| name.as_str() != body))
            && inputs.old_versions.iter().all(|(name, before)| {
                name == body || is_service(name) || inputs.new_versions.get(name) == Some(before)
            }),
        "retained Role Rights stage changes unrelated versions or version storage attributes"
    );

    let removed = after.is_none();
    let deleted = role_deletions(inputs.staged_deleted.as_deref())?;
    if removed {
        let exact_deletion = matches!(deleted.as_slice(), [(name, flag)]
            if name.eq_ignore_ascii_case(body)
                && DeletedEntryKind::from_wire(*flag) == Some(DeletedEntryKind::PhysicalRow));
        ensure!(
            exact_deletion,
            "retained Role Rights removal requires one matching physical deletion"
        );
        // Only this proved marker is consumed before the ordinary copy checker.
        inputs.staged_names.remove(service::DELETED);
        inputs.staged_deleted = None;
    } else {
        ensure!(
            deleted.is_empty(),
            "retained Role Rights stage contains an unrelated deletion"
        );
    }
    if before.is_none() || removed {
        let rows = if removed { old } else { staged };
        let bytes = rows
            .stored(body)
            .context("optional Role Rights body vanished")?;
        let rights = *decode_compatible_role_rights(&bytes, false)
            .context("invalid optional Role Rights")?
            .summary();
        let defaults = RoleRightsModel::default();
        ensure!(
            rights.set_for_new_objects == defaults.set_for_new_objects
                && rights.set_for_attributes_by_default == defaults.set_for_attributes_by_default
                && rights.independent_rights_of_child_objects
                    == defaults.independent_rights_of_child_objects
                && rows.rows[body].iter().all(|row| row.attributes == 0),
            "optional Role Rights have unmeasured defaults or storage attributes"
        );
    }
    Ok(removed)
}

/// A selected module import carries just its descriptor and three service rows.
/// A full File import also re-stages all unchanged rows and a deletion marker.
/// The shared checker below verifies that the marker lists no deletions.
pub(super) fn file_flag(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
) -> Result<Option<String>> {
    retained_flag(source, profile, true)
}

/// SQL targets have evidence only for a selected module descriptor and
/// its three service rows. A full File stage is a separate contract.
pub(super) fn selected_module_flag(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    backend: &str,
) -> Result<Option<String>> {
    if !has_descriptor_changes(source)? {
        return Ok(None);
    }
    retained_flag(source, profile, false)
        .with_context(|| format!("{backend} selected CommonModule flag"))
}

fn retained_flag(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    allow_full: bool,
) -> Result<Option<String>> {
    use ibcmd_compiler_families::compiler::families::native::descriptor_own_uuid;

    let old = Rows::new(&source.active)?;
    let staged = Rows::new(&source.staged)?;
    let full = staged.contains(service::DELETED);
    if !allow_full && full {
        return Ok(None);
    }
    if !old.same_row_parts(&staged, service::ROOT)
        || !old.same_row_parts(&staged, service::VERSION)
        || !old.same_attributes(&staged, service::VERSIONS)
        || (full && !old.names().all(|name| staged.contains(name)))
    {
        return Ok(None);
    }
    let mut owners = staged.names().filter(|name| {
        !is_service(name)
            && *name != service::DELETED
            && (allow_full || matches!(parse_row_name(name), RowName::Descriptor(_)))
            && (!full || !old.same_row_parts(&staged, name))
    });
    let Some(owner) = owners.next() else {
        return Ok(None);
    };
    if owners.next().is_some() {
        if !allow_full {
            // Selecting another module body also stages its unchanged descriptor.
            // Only claim a mixed stage if a declared module actually changed.
            let root =
                parse_root_plain(&old.plain(service::ROOT)?.context("missing active root")?)?;
            let descriptor = old
                .plain(&root.configuration_uuid)?
                .context("missing active configuration")?;
            let facts = configuration_service_facts(&ibcmd_restructure::brace::parse_row_strict(
                &descriptor,
            )?)?;
            if let Some((_, modules)) = facts
                .children
                .iter()
                .find(|(kind, _)| kind == COMMON_MODULE_KIND)
            {
                for name in staged.names().filter(|name| modules.contains(name)) {
                    ensure!(
                        old.same_bytes(&staged, name) || old.plain(name)? == staged.plain(name)?,
                        "selected module flag requires one owner"
                    );
                }
            }
        }
        return Ok(None);
    }
    if !matches!(parse_row_name(owner), RowName::Descriptor(_))
        || !old.same_attributes(&staged, owner)
    {
        return Ok(None);
    }
    let inputs = checked_inputs(&old, &staged, profile, None)?;
    let root = parse_root_plain(inputs.old_root.as_deref().context("missing active root")?)?;
    let descriptor = inputs
        .old_descriptors
        .get(&root.configuration_uuid)
        .context("missing active configuration")?;
    let facts =
        configuration_service_facts(&ibcmd_restructure::brace::parse_row_strict(descriptor)?)?;
    let Some((declared, _)) = facts.children.iter().find(|(_, ids)| ids.contains(owner)) else {
        return Ok(None);
    };
    let allowed: &[&str] = match declared.as_str() {
        COMMON_MODULE_KIND => &["ClientOrdinaryApplication"],
        CATALOG_KIND if full => &["CheckUnique", "Autonumbering"],
        _ => return Ok(None),
    };
    if !allow_full {
        ensure!(
            staged.names().all(|name| name == owner || is_service(name)),
            "selected module flag cannot include body changes"
        );
    }

    let before = inputs
        .old_descriptors
        .get(owner)
        .context("missing active flag owner")?;
    let after = inputs
        .staged_descriptors
        .get(owner)
        .context("missing staged flag owner")?;
    for bytes in [before, after] {
        ensure!(
            descriptor_own_uuid(bytes)? == Some(owner.as_str()),
            "{declared} descriptor owner mismatch"
        );
    }
    let provider = Provider::new(&old, &staged, profile, false, None)?;
    provider.validate_staged_templates(&inputs, OrdinaryStage::Change)?;
    let verdict = ibcmd_apply_check::apply_check::check(&inputs, &provider);
    provider.validate_template_versions(&inputs)?;
    let Some(enabled) = checked_flag(&verdict, declared, owner, allowed) else {
        if !allow_full {
            anyhow::bail!("expected only ClientOrdinaryApplication to change");
        }
        return Ok(None);
    };
    ensure!(
        only_flag_changed(before, after, enabled)?,
        "{declared} descriptor differs outside the checked flag"
    );

    let prior = inputs
        .old_versions
        .get(owner)
        .with_context(|| format!("missing {declared} version"))?;
    let next = inputs
        .new_versions
        .get(owner)
        .with_context(|| format!("missing staged {declared} version"))?;
    ensure!(
        prior != next
            && !uuid::Uuid::parse_str(prior)?.is_nil()
            && !uuid::Uuid::parse_str(next)?.is_nil(),
        "{declared} version did not advance"
    );
    for (key, version) in &inputs.old_versions {
        if key != owner && !is_service(key) {
            ensure!(
                inputs.new_versions.get(key) == Some(version),
                "unrelated version changed: {key}"
            );
        }
    }
    Ok(Some(owner.clone()))
}

/// Require a complete, isolated edit of a measured property, in either direction.
fn checked_flag(
    verdict: &ibcmd_apply_check::apply_check::Verdict,
    declared: &str,
    owner: &str,
    allowed: &[&str],
) -> Option<bool> {
    use ibcmd_apply_check::apply_check::{ChangeOp, NoteEvidence, ObjectOp};

    const PROPERTIES: &str = "Properties";

    let ([object], [note]) = (verdict.objects.as_slice(), verdict.notes.as_slice()) else {
        return None;
    };
    let NoteEvidence::Descriptor {
        kind,
        path,
        op: ChangeOp::Modified { old, new },
    } = &note.evidence
    else {
        return None;
    };
    let [group, field] = path.as_slice() else {
        return None;
    };
    let enabled = new.parse::<bool>().ok()?;
    (!verdict.incomplete
        && !verdict.needs_restructuring
        && verdict.stats.notes_dropped == 0
        && verdict.stats.unreadable == 0
        && verdict.stats.body_files_not_compared == 0
        && verdict.stats.format_upgrades == 0
        && object.kind == declared
        && object.op == ObjectOp::Changed
        && object.class.is_none()
        && object.changes == 1
        && object.id == owner
        && object.file_name == owner
        && note.file_name == owner
        && kind == declared
        && group.label.is_none()
        && field.label.is_none()
        && group.name == PROPERTIES
        && allowed.contains(&field.name.as_str())
        && old.parse::<bool>().ok()? != enabled)
        .then_some(enabled)
}

/// The semantic comparison names the property. Check the entire native record
/// as well, including any fields omitted by the XML projection.
fn only_flag_changed(before: &[u8], after: &[u8], enabled: bool) -> Result<bool> {
    use ibcmd_restructure::brace::{Brace, parse_row_strict};

    let before = parse_row_strict(before)?;
    let after = parse_row_strict(after)?;
    let (Some([tag, Brace::List(old), tail @ ..]), Some([new_tag, Brace::List(new), rest @ ..])) =
        (before.as_list(), after.as_list())
    else {
        return Ok(false);
    };
    let mut changes = old.iter().zip(new).filter(|(a, b)| a != b);
    Ok(tag == new_tag
        && tail == rest
        && old.len() == new.len()
        && changes.next() == Some((&Brace::flag(!enabled), &Brace::flag(enabled)))
        && changes.next().is_none())
}

pub(super) fn enum_order(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    file_membership: bool,
    backend: &str,
) -> Result<Option<ibcmd_restructure_engine::restructure::bootstrap::EnumOrderProjection>> {
    use ibcmd_apply_check::apply_check::{ChangeOp, ReasonClass, RuleId};
    use ibcmd_restructure::{
        schema::DbSchema,
        service_cache::{DB_NAMES, ENUM_KIND, rows},
    };
    use ibcmd_restructure_engine::restructure::bootstrap::{
        EnumOrderRequest, EnumValueChange, project_existing_enum_order,
    };

    let old = Rows::new(&source.active)?;
    let staged = Rows::new(&source.staged)?;
    let root = parse_root_plain(&old.plain(service::ROOT)?.context("missing active root")?)?;
    let root_id = &root.configuration_uuid;
    let root_bytes = old
        .plain(root_id)?
        .context("missing active root descriptor")?;
    let facts =
        configuration_service_facts(&ibcmd_restructure::brace::parse_row_strict(&root_bytes)?)?;
    let mut owners = Vec::new();
    for (kind, ids) in &facts.children {
        if kind == ENUM_KIND {
            for id in ids {
                if staged.contains(id)
                    && !old.same_bytes(&staged, id)
                    && old.plain(id)? != staged.plain(id)?
                {
                    owners.push(id);
                }
            }
        }
    }
    if owners.is_empty() {
        return Ok(None);
    }
    let [owner] = owners.as_slice() else {
        anyhow::bail!("{backend} Enum order requires a single retained Enum");
    };
    let inputs = checked_inputs(&old, &staged, profile, None)?;
    ensure!(
        old.same_attributes(&staged, owner),
        "staged Enum descriptor attributes differ"
    );
    for name in staged.names() {
        if name == *owner
            || matches!(
                name.as_str(),
                service::ROOT | service::VERSIONS | service::DELETED
            )
        {
            continue;
        }
        let unchanged = old.same_attributes(&staged, name)
            && (old.same_bytes(&staged, name)
                || name == root_id
                    && staged.plain(name)?.as_deref() == Some(root_bytes.as_slice()));
        ensure!(
            unchanged,
            "{backend} Enum order changes unrelated row {name}"
        );
    }
    let before = inputs
        .old_versions
        .get(*owner)
        .context("Enum has no active version")?;
    let after = inputs
        .new_versions
        .get(*owner)
        .context("Enum has no staged version")?;
    ensure!(
        before != after
            && !uuid::Uuid::parse_str(before)?.is_nil()
            && !uuid::Uuid::parse_str(after)?.is_nil(),
        "changed Enum has no new nonnil version identity"
    );
    for (name, version) in &inputs.old_versions {
        if name != *owner && name != root_id && !is_service(name) {
            let unchanged = inputs.new_versions.get(name) == Some(version);
            ensure!(
                unchanged,
                "{backend} Enum order changes unrelated version {name}"
            );
        }
    }
    let provider = Provider::new(&old, &staged, profile, false, None)?;
    provider.validate_staged_templates(&inputs, OrdinaryStage::Change)?;
    let verdict = ibcmd_apply_check::apply_check::check(&inputs, &provider);
    ensure!(
        !verdict.incomplete
            && provider.changed.borrow().is_empty()
            && !verdict.reasons.is_empty()
            && verdict.reasons.iter().all(|reason| {
                reason.class == ReasonClass::Data
                    && reason.kind == ENUM_KIND
                    && reason.file_name.eq_ignore_ascii_case(owner)
            }),
        "{backend} Enum transition requires the bound owner and no unrelated changes: {:?}",
        verdict.reasons
    );
    let mut value_change = EnumValueChange::Reorder;
    let mut reordered = false;
    for reason in &verdict.reasons {
        match (reason.rule, &reason.op) {
            (RuleId::EnumValueAddedOrDropped, Some(ChangeOp::Added))
                if value_change == EnumValueChange::Reorder =>
            {
                ensure!(
                    file_membership,
                    "{backend} Enum order requires retained membership"
                );
                value_change = EnumValueChange::Add;
            }
            (RuleId::EnumValueAddedOrDropped, Some(ChangeOp::Removed))
                if file_membership && value_change == EnumValueChange::Reorder =>
            {
                value_change = EnumValueChange::Remove;
            }
            (RuleId::EnumValuesReordered, Some(ChangeOp::Reordered)) if !reordered => {
                reordered = true;
            }
            _ if file_membership => anyhow::bail!(
                "File Enum transition requires one addition, one removal or a retained reorder: {:?}",
                verdict.reasons
            ),
            _ => anyhow::bail!(
                "{backend} Enum order requires a retained permutation: {:?}",
                verdict.reasons
            ),
        }
    }
    ensure!(
        value_change != EnumValueChange::Remove || !reordered,
        "File Enum removal also reorders retained values"
    );
    provider.validate_template_versions(&inputs)?;
    let params = Rows::new(&source.params)?;
    let param = |name| {
        params
            .stored(name)
            .with_context(|| format!("missing retained Enum service row {name}"))
    };
    let projection = project_existing_enum_order(&EnumOrderRequest {
        profile,
        compatibility: facts.compatibility,
        root: root_id,
        owner,
        active: &old
            .stored(owner)
            .context("missing retained Enum descriptor")?,
        staged: &staged
            .stored(owner)
            .context("missing staged Enum descriptor")?,
        value_change,
        schema: &DbSchema::parse_strict(&source.published_schema)?,
        db_names: &param(DB_NAMES)?,
        registry: &param(rows::REGISTRY)?,
        xdto: &param(rows::XDTO)?,
    })?;
    if let Some(removed) = projection.transition.removed {
        require_no_removed_enum_reference(&old, &staged, removed)?;
    }
    Ok(Some(projection))
}

fn require_no_removed_enum_reference(
    old: &Rows<'_>,
    staged: &Rows<'_>,
    removed: uuid::Uuid,
) -> Result<()> {
    use ibcmd_restructure::initial::reference_storage_bytes;

    let literal = removed.to_string();
    let stored = reference_storage_bytes(removed.as_bytes());
    let little = removed.to_bytes_le();
    let effective = old.names().chain(staged.names()).collect::<BTreeSet<_>>();
    for name in effective {
        if is_service(name) {
            continue;
        }
        let rows = if staged.contains(name) { staged } else { old };
        let bytes = rows
            .plain(name)?
            .with_context(|| format!("missing effective metadata row {name}"))?;
        ensure!(
            !bytes
                .windows(literal.len())
                .any(|part| part.eq_ignore_ascii_case(literal.as_bytes()))
                && !bytes
                    .windows(stored.len())
                    .any(|part| part == removed.as_bytes() || part == stored || part == little),
            "effective metadata row {name} references removed EnumValue {removed}"
        );
    }
    Ok(())
}

/// The SQL writer can stage only the generation and all three service
/// stamps when importing an unchanged tree. This is checked *after* the
/// ordinary inventories, owner, root, profile and semantic verdict. Compare
/// ordered pairs as well: a normalized map alone loses spelling and order.
pub(super) fn exact_service_refresh(old: &Rows<'_>, staged: &Rows<'_>) -> Result<bool> {
    use crate::mssql_config_apply::versions::parse_versions_plain;
    let services = [service::ROOT, service::VERSION, service::VERSIONS];
    if staged.rows.len() != services.len()
        || !old.same_row_parts(staged, service::ROOT)
        || !old.same_row_parts(staged, service::VERSION)
    {
        return Ok(false);
    }
    for name in services {
        for rows in [old, staged] {
            let Some([part]) = rows.rows.get(name).map(Vec::as_slice) else {
                return Ok(false);
            };
            if part.name != name || part.part != 0 || part.attributes != 0 {
                return Ok(false);
            }
        }
    }
    let versions = |rows: &Rows<'_>| {
        parse_versions_plain(
            &rows
                .plain(service::VERSIONS)?
                .context("missing service map")?,
        )
    };
    let before = versions(old)?;
    let after = versions(staged)?;
    if before.count != after.count {
        return Ok(false);
    }
    let prior = std::iter::once(before.generation)
        .chain(before.entries.iter().map(|(_, id)| *id))
        .collect::<BTreeSet<_>>();
    // The archive converter fills both omitted embedded stamps with nil.
    // Its versions row always has a fresh, nonzero identity. A lone nil or
    // a nil versions stamp is not a complete CF service preimage.
    let mut placeholders = BTreeSet::new();
    let mut renewed = BTreeSet::from([after.generation]);
    if prior.contains(&after.generation) {
        return Ok(false);
    }
    for ((name, previous), (next, id)) in before.entries.iter().zip(&after.entries) {
        crate::cancel::check()?;
        if name != next {
            return Ok(false);
        }
        if services.contains(&name.as_str()) {
            if previous.is_nil() {
                placeholders.insert(name.as_str());
            }
            if id.is_nil() || prior.contains(id) || !renewed.insert(*id) {
                return Ok(false);
            }
        } else if previous != id {
            return Ok(false);
        }
    }
    Ok(renewed.len() == services.len() + 1
        && (placeholders.is_empty()
            || placeholders == BTreeSet::from([service::ROOT, service::VERSION])))
}

/// The CF converter clears the stamps of two uncounted archive entries,
/// inserts the two empty service stamps and sorts the resulting inventory.
/// A template can retain these placeholders only as a complete owner/body
/// pair in a proved identical reimport. The source archive's original order
/// is no longer present in the database.
fn cf_placeholder_body(old: &Rows<'_>, inputs: &Inputs) -> Result<Option<String>> {
    use ibcmd_restructure::brace::NIL_UUID;
    let versions = &inputs.old_versions;
    if versions.len() != old.rows.len()
        || versions != &inputs.new_versions
        || [service::ROOT, service::VERSION]
            .iter()
            .any(|&key| versions.get(key).map(String::as_str) != Some(NIL_UUID))
    {
        return Ok(None);
    }
    let mut empty = versions
        .iter()
        .filter_map(|(key, version)| (version == NIL_UUID && !is_service(key)).then_some(key));
    let (Some(owner), Some(body), None) = (empty.next(), empty.next(), empty.next()) else {
        return Ok(None);
    };
    if !matches!(parse_row_name(body), RowName::Body { owner: id, .. } if id == owner) {
        return Ok(None);
    }
    let Ok(ordered) = crate::mssql_config_apply::versions::parse_versions_plain(
        &old.plain(service::VERSIONS)?
            .context("missing CF versions map")?,
    ) else {
        // checked_stage already verified the native map and its full inventory.
        // A counted prefix is valid there, but cannot prove CF conversion.
        return Ok(None);
    };
    let Some(stamp) = versions.get(service::VERSIONS) else {
        return Ok(None);
    };
    let stamp = uuid::Uuid::parse_str(stamp)?;
    if stamp.is_nil()
        || stamp == ordered.generation
        || ordered
            .entries
            .iter()
            .zip(old.rows.values())
            .any(|((key, id), parts)| {
                parts.first().is_none_or(|row| row.name != *key)
                    || (key != service::VERSIONS && *id == stamp)
            })
    {
        return Ok(None);
    }
    Ok(Some(body.clone()))
}

pub(super) fn check_change(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    file_help: bool,
    file_role_rights: Option<&str>,
    mode: OrdinaryStage,
) -> Result<Vec<ServiceRow>> {
    let old = Rows::new(&source.active)?;
    let staged = Rows::new(&source.staged)?;
    let mut inputs = checked_stage(&old, &staged, profile, file_role_rights, mode)?;
    let removed_rights = if let Some(body) = file_role_rights {
        validate_file_role_rights(&old, &staged, &mut inputs, body)?
    } else {
        false
    };
    ensure!(
        inputs
            .staged_descriptors
            .iter()
            .all(|(name, bytes)| inputs.old_descriptors.get(name) == Some(bytes)),
        "metadata descriptor changes require a typed service transition"
    );
    let mut provider = Provider::new(&old, &staged, profile, file_help, file_role_rights)?;
    if mode == OrdinaryStage::IdenticalReimport {
        provider.cf_placeholder_body = cf_placeholder_body(&old, &inputs)?;
    }
    provider.validate_staged_templates(&inputs, mode)?;
    let verdict = ibcmd_apply_check::apply_check::check(&inputs, &provider);
    ensure!(
        !verdict.needs_restructuring
            && verdict.is_conclusive()
            && verdict.objects.iter().all(|object| object.changes == 0),
        "shared apply check requires a typed transition: {:?}",
        verdict.reasons
    );
    let changed = provider.changed.borrow();
    // Even a body considered semantically safe by the general checker is
    // not admitted here unless its changed bytes were classified as a
    // measured ordinary module or scalar Template.
    for name in staged.names() {
        if matches!(parse_row_name(name), RowName::Body { .. }) && !old.same_bytes(&staged, name) {
            ensure!(
                changed.contains(name),
                "changed non-module body requires its typed transition: {name}"
            );
        }
    }
    ensure!(
        !changed.is_empty()
            || removed_rights
            || mode == OrdinaryStage::IdenticalReimport
            || (mode == OrdinaryStage::SqlModuleOrRefresh && exact_service_refresh(&old, &staged)?),
        "existing module publication has no changed ordinary module body or admitted scalar template"
    );
    if let Some(body) = file_role_rights {
        ensure!(
            if removed_rights {
                changed.is_empty()
            } else {
                changed.iter().map(String::as_str).eq([body])
            },
            "retained Role Rights require one isolated File body edit"
        );
    }
    for name in changed.iter() {
        let before = inputs.old_versions.get(name);
        ensure!(
            before.is_some() || file_role_rights == Some(name.as_str()),
            "changed body has no active version entry"
        );
        let after = inputs
            .new_versions
            .get(name)
            .context("changed body has no staged version entry")?;
        ensure!(
            before != Some(after) && !uuid::Uuid::parse_str(after)?.is_nil(),
            "changed body {name} has no new version identity"
        );
    }
    provider.validate_template_versions(&inputs)?;
    let changed_help = provider.changed_help.borrow();
    if changed_help.is_empty() {
        return Ok(Vec::new());
    }
    ensure!(
        *changed_help == *changed,
        "mixed File Help and other body updates require a separate measured transition"
    );
    super::help_search::plan_master_invalidation(
        &source.files,
        &old,
        &staged,
        &inputs.old_versions,
        &inputs.new_versions,
        profile,
    )
}

/// The narrow structural route first accounts for every byte of the retained
/// object and asset census. The shared semantic checker and structure engine
/// must independently agree on the sole changed Catalog descriptor.
pub(super) fn catalog_addition(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
) -> Result<(ibcmd_apply_check::apply_check::Verdict, String)> {
    let old = Rows::new(&source.active)?;
    let staged = Rows::new(&source.staged)?;
    let inputs = checked_inputs(&old, &staged, profile, None)?;
    let changed = inputs
        .staged_descriptors
        .iter()
        .filter(|(name, bytes)| inputs.old_descriptors.get(*name) != Some(*bytes))
        .map(|(name, _)| name.clone())
        .collect::<Vec<_>>();
    let [owner] = changed.as_slice() else {
        anyhow::bail!(
            "existing File structural route requires one retained Catalog descriptor change"
        );
    };
    let active_root = parse_root_plain(inputs.old_root.as_deref().context("missing active root")?)?;
    ensure!(
        active_root.is_unsigned(),
        "existing Catalog structural route requires unsigned ordinary root"
    );
    let root_id = active_root.configuration_uuid;
    let root = ibcmd_restructure::brace::parse_row_strict(
        inputs
            .old_descriptors
            .get(&root_id)
            .context("missing active root descriptor")?,
    )?;
    let facts = configuration_service_facts(&root)?;
    // This ordinary field-addition proof does not establish any implication
    // for configured authorization or data-separation state.
    ensure!(
        !facts.children.iter().any(|(kind, ids)| kind
            == ibcmd_restructure::service_cache::ROLE_KIND
            && !ids.is_empty()),
        "existing Catalog structural route has unmeasured Role-owned field semantics"
    );
    for (_, ids) in facts
        .children
        .iter()
        .filter(|(kind, _)| kind == ibcmd_restructure::schema::common_attribute_layout::KIND)
    {
        for id in ids {
            let descriptor = ibcmd_restructure::brace::parse_row_strict(
                inputs
                    .old_descriptors
                    .get(id)
                    .context("declared CommonAttribute descriptor missing")?,
            )?;
            let (_,_,separator)=ibcmd_metadata_model::metadata_model::simple::export::common_attribute_separator_identity(&descriptor)?;
            ensure!(
                !separator,
                "existing Catalog structural route does not establish data-separation semantics"
            );
        }
    }
    ensure!(
        facts.children.iter().any(|(kind, ids)| kind
            == ibcmd_restructure::service_cache::CATALOG_KIND
            && ids.contains(owner)),
        "existing File structural route requires a declared retained Catalog"
    );
    for name in staged.names() {
        if name == owner || name == service::VERSIONS {
            ensure!(
                old.same_attributes(&staged, name),
                "existing Catalog stage changes retained storage attributes for {name}"
            );
            continue;
        }
        if name == service::DELETED {
            let bytes = staged
                .plain(name)?
                .context("empty removal marker vanished")?;
            let count = std::str::from_utf8(&bytes)?
                .trim_start_matches('\u{feff}')
                .trim()
                .parse::<usize>()?;
            ensure!(
                count == 0,
                "existing Catalog additive stage cannot remove rows"
            );
        } else {
            ensure!(
                old.same_bytes(&staged, name) && old.same_attributes(&staged, name),
                "existing Catalog additive stage changes unrelated row {name}"
            );
        }
    }
    let before = inputs
        .old_versions
        .get(owner)
        .context("retained Catalog has no active version")?;
    let after = inputs
        .new_versions
        .get(owner)
        .context("retained Catalog has no staged version")?;
    ensure!(
        before != after
            && !uuid::Uuid::parse_str(before)?.is_nil()
            && !uuid::Uuid::parse_str(after)?.is_nil(),
        "changed Catalog has no new nonnil version identity"
    );
    // The complete unrelated stage equality check above remains the rule:
    // no changed body is admitted in this structural transition. Equality
    // alone, however, is not the typed admission of a staged template.
    let provider = Provider::new(&old, &staged, profile, false, None)?;
    provider.validate_staged_templates(&inputs, OrdinaryStage::Change)?;
    let verdict = ibcmd_apply_check::apply_check::check(&inputs, &provider);
    ensure!(
        provider.changed.borrow().is_empty(),
        "existing Catalog additive stage changes a body"
    );
    provider.validate_template_versions(&inputs)?;
    ensure!(
        verdict.needs_restructuring && !verdict.incomplete,
        "shared check did not prove a structural Catalog transition: {:?}",
        verdict.reasons
    );
    Ok((verdict, owner.clone()))
}
