//! Existing ordinary module admission over the complete held physical rows.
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
use ibcmd_compiler_families::compiler::families::assets::{SourceAssetCodec, SourceAssetRegistry};
use ibcmd_restructure::{
    configuration_service::{
        ConfigurationVersions, inflate_complete_row, parse_root_plain, parse_version_plain,
        parse_versions_plain,
    },
    service_cache::configuration_rows as service,
};
use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapProfile, validate_module_payload};

use crate::snapshot::{ConfigurationSnapshot, StoredRow};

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

    fn same_bytes(&self, other: &Self, name: &str) -> bool {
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

    fn plain(&self, name: &str) -> Result<Option<Vec<u8>>> {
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

    fn versions(&self) -> Result<ConfigurationVersions> {
        parse_versions_plain(
            &self
                .plain(service::VERSIONS)?
                .context("missing complete versions map")?,
        )
    }
}

fn is_service(name: &str) -> bool {
    [service::ROOT, service::VERSION, service::VERSIONS].contains(&name)
}

fn inventory(
    active: &Rows<'_>,
    stage: Option<&Rows<'_>>,
    versions: &ConfigurationVersions,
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
    parse_version_plain(&plain(service::VERSION)?)?;
    let owner = &root.configuration_uuid;
    ensure!(
        listed.contains_key(owner) && effective_contains(owner),
        "ordinary versions lacks its root descriptor"
    );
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

struct Provider<'a, 'r> {
    old: &'r Rows<'a>,
    staged: &'r Rows<'a>,
    modules: RefCell<BTreeSet<String>>,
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

impl RowProvider for Provider<'_, '_> {
    fn old_rows(&self, names: &[String]) -> Result<BTreeMap<String, Vec<u8>>> {
        Ok(self.old.selected(names))
    }
    fn staged_rows(&self, names: &[String]) -> Result<BTreeMap<String, Vec<u8>>> {
        Ok(self.staged.selected(names))
    }
    fn validate_copy_body(&self, name: &str, owner_kind: &str, suffix: &str) -> Result<()> {
        if self.old.same_bytes(self.staged, name) {
            return Ok(());
        }
        ensure!(
            SourceAssetRegistry
                .route_by_suffix(owner_kind, suffix)
                .is_some_and(|route| route.codec() == SourceAssetCodec::Module),
            "non-module body requires a typed lifecycle/service transition"
        );
        let old = self
            .old
            .stored(name)
            .context("existing module route has no prior body")?;
        let pending = self
            .staged
            .stored(name)
            .context("classified body vanished")?;
        ordinary_module(&old).context("active module is not ordinary copy-ready source")?;
        ordinary_module(&pending).context("staged module is not ordinary copy-ready source")?;
        self.modules.borrow_mut().insert(name.to_owned());
        Ok(())
    }
}

pub(super) fn check_change(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
) -> Result<()> {
    let old = Rows::new(&source.active)?;
    let staged = Rows::new(&source.staged)?;
    let old_versions = old.versions()?;
    let new_versions = staged.versions()?;
    inventory(&old, None, &old_versions)?;
    inventory(&old, Some(&staged), &new_versions)?;
    let members = |versions: &ConfigurationVersions| {
        versions
            .entries
            .keys()
            .filter(|name| !is_service(name))
            .cloned()
            .collect::<BTreeSet<_>>()
    };
    ensure!(
        members(&old_versions) == members(&new_versions),
        "object/asset membership requires a typed lifecycle transition"
    );
    let old_descriptors = old.descriptors()?;
    let staged_descriptors = staged.descriptors()?;
    ensure!(
        staged_descriptors
            .iter()
            .all(|(name, bytes)| old_descriptors.get(name) == Some(bytes)),
        "metadata descriptor changes require a typed service transition"
    );
    let inputs = Inputs {
        xml_version: Some(
            match profile {
                BootstrapProfile::Platform83 => "2.20",
                BootstrapProfile::Platform85 => "2.21",
            }
            .into(),
        ),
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
    };
    let provider = Provider {
        old: &old,
        staged: &staged,
        modules: RefCell::default(),
    };
    let verdict = ibcmd_apply_check::apply_check::check(&inputs, &provider);
    ensure!(
        !verdict.needs_restructuring
            && verdict.is_conclusive()
            && verdict.objects.iter().all(|object| object.changes == 0),
        "shared apply check requires a typed transition: {:?}",
        verdict.reasons
    );
    let modules = provider.modules.into_inner();
    // Even a body considered semantically safe by the general checker is
    // not admitted here unless its changed bytes were classified as Module.
    for name in staged.names() {
        if matches!(parse_row_name(name), RowName::Body { .. }) && !old.same_bytes(&staged, name) {
            ensure!(
                modules.contains(name),
                "changed non-module body requires its typed transition: {name}"
            );
        }
    }
    ensure!(
        !modules.is_empty(),
        "existing module publication has no changed ordinary module body"
    );
    for name in &modules {
        let before = inputs
            .old_versions
            .get(name)
            .context("module has no active version entry")?;
        let after = inputs
            .new_versions
            .get(name)
            .context("module has no staged version entry")?;
        ensure!(
            before != after && !uuid::Uuid::parse_str(after)?.is_nil(),
            "changed module {name} has no new version identity"
        );
    }
    Ok(())
}
