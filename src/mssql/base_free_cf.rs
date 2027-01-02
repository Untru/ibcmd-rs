//! XML → CF with no base (Untru/ibcmd-rs#351): the base-free stage an empty
//! infobase is loaded from (`empty_stage::prepare_empty_stage`) gives every
//! Config row of the tree; a row's stored bytes (raw deflate of its text) are
//! what a `.cf` element holds, so the rows become the container's entries as
//! they are.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Result, bail};
use ibcmd_core::storage::{
    MultipartIdentity, StorageKey, StoragePatch, StoragePatchEntry, StoragePatchOutcome,
    StoragePatchTarget, StorageProvenance,
};

use ibcmd_xml::source_tree::BootstrapTemplate;

use crate::legacy_version::InfobaseConfigSourceVersion;

/// The container entries of the tree at `root`: name → stored bytes. Any row
/// the stage could not compile refuses the whole tree, naming each.
pub fn base_free_entries(
    root: &Path,
    source_version: InfobaseConfigSourceVersion,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let stage = super::empty_stage::prepare_empty_stage(root, Some(source_version.as_str()))?;
    collect_entries(stage)
}

/// Only a registered platform with a consistent format identifies a writer.
/// A storage-only profile does not supply that information.
pub(crate) fn descriptor_target(target: &ibcmd_core::profile::EffectiveProfile) -> Option<&str> {
    let build = &target.platform_build.as_ref()?.value;
    let platform = crate::platform::parse(&build.to_string()).ok()?;
    let version = platform.xml_version().as_str();
    if let Some(format) = target.constants.get(crate::platform::CONSTANT_XML_FORMAT)
        && version != format.value
    {
        return None;
    }
    Some(version)
}

pub(crate) fn target_entries(
    root: &Path,
    source: InfobaseConfigSourceVersion,
    target: Option<&str>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    collect_entries(super::empty_stage::prepare_target_stage(
        root,
        Some(source.as_str()),
        target,
    )?)
}

pub(crate) fn file_import_entries(
    root: &Path,
    version: InfobaseConfigSourceVersion,
    target: Option<&str>,
    stored: &BTreeMap<String, Vec<u8>>,
    warnings: &mut Vec<String>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let stage = if stored.is_empty() {
        super::empty_stage::prepare_fresh_import(root, version.as_str(), target)?
    } else {
        // A base-free rebuild has no edit set. Like SQL, compile the whole
        // tree independently of any descriptors the target happens to hold.
        super::empty_stage::prepare_target_stage(root, Some(version.as_str()), target)?
    };
    warnings.extend(stage.warnings().map(|issue| issue.message.clone()));
    for row in stage
        .rows()
        .filter(|row| row.source.ends_with("/Ext/Form.xml"))
    {
        if let Some(base) = stored.get(&row.file_name)
            && !super::default_handler_slots(base)
        {
            warnings.extend(super::delta_stage::slot_warning(
                &row.source,
                base,
                Some(&row.blob),
            ));
        }
    }
    collect_entries(stage)
}

fn collect_entries(stage: super::empty_stage::EmptyStage) -> Result<BTreeMap<String, Vec<u8>>> {
    let failures = stage.failures().collect::<Vec<_>>();
    if !failures.is_empty() {
        let shown = failures
            .iter()
            .map(|failure| {
                format!(
                    "{} {} {}: {}",
                    failure.source,
                    failure.family,
                    failure.file_name.as_deref().unwrap_or(""),
                    failure.error
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        bail!(
            "{} rows of the tree cannot be compiled without a base:\n{shown}",
            failures.len()
        );
    }
    let mut entries = BTreeMap::new();
    for row in stage.rows() {
        match entries.get(&row.file_name) {
            Some(existing) if existing != &row.blob => {
                bail!(
                    "row {} is compiled twice with different bytes",
                    row.file_name
                )
            }
            Some(_) => {}
            None => {
                entries.insert(row.file_name.clone(), row.blob.clone());
            }
        }
    }
    Ok(entries)
}

/// Preserve the complete inventory used by the XML conversion adapter.
pub fn base_free_patch(
    root: &Path,
    source_version: InfobaseConfigSourceVersion,
) -> Result<(StoragePatch, usize)> {
    build_patch(|| base_free_entries(root, source_version))
}

pub(crate) fn target_patch(
    root: &Path,
    source: InfobaseConfigSourceVersion,
    target: &ibcmd_core::profile::EffectiveProfile,
) -> Result<(StoragePatch, usize)> {
    build_patch(|| target_entries(root, source, descriptor_target(target)))
}

/// Only cf bootstrap treats the root export index as operational data.
pub(crate) fn bootstrap_patch(
    root: &Path,
    source_version: InfobaseConfigSourceVersion,
    target_xml: Option<&str>,
    templates: Vec<BootstrapTemplate>,
    warnings: &mut Vec<crate::extension::build::BuildIssue>,
) -> Result<(StoragePatch, usize, BTreeMap<StorageKey, BootstrapTemplate>)> {
    let mut owners = BTreeMap::new();
    for template in templates {
        let Some(owner) = template.path.as_str().strip_suffix("/Ext/Template.bin") else {
            bail!("unknown binary template path {}", template.path);
        };
        owners.insert(root.join(format!("{owner}.xml")), template);
    }
    let mut bodies = BTreeMap::new();
    let (patch, retained) = build_patch(|| {
        let mut stage = super::empty_stage::prepare_cf_bootstrap(
            root,
            source_version.as_str(),
            target_xml,
            &owners,
        )?;
        for object in &mut stage.objects {
            warnings.append(&mut object.warnings);
            if let Some(template) = owners.remove(&object.xml) {
                let key = StorageKey::new(&format!("{}.0", object.uuid))?;
                if bodies.insert(key, template).is_some() {
                    bail!("duplicate streamed template body for {}", object.uuid);
                }
            }
        }
        if let Some(template) = owners.values().next() {
            bail!("no template descriptor for {}", template.path);
        }
        collect_entries(stage)
    })?;
    Ok((patch, retained, bodies))
}

fn build_patch(
    compile: impl FnOnce() -> Result<BTreeMap<String, Vec<u8>>>,
) -> Result<(StoragePatch, usize)> {
    #[cfg(not(feature = "platform-oracle"))]
    let entries = compile()?;
    #[cfg(feature = "platform-oracle")]
    let entries = research_entries(compile)?;
    let total: usize = entries.values().map(Vec::len).sum();
    let mut patch = Vec::with_capacity(entries.len());
    for (name, bytes) in entries {
        patch.push(StoragePatchEntry::new(
            StoragePatchTarget::new(
                StorageKey::new(&name)?,
                MultipartIdentity::single(),
                StorageProvenance::new(&format!("bootstrap:base-free:{name}"))?,
            ),
            StoragePatchOutcome::compiled(bytes)?,
        ));
    }
    // The patch retains every compiled payload plus keys and provenance, so
    // its budget follows the tree's own size (an ERP-sized tree retains more
    // than the 512 MiB floor) rather than the floor alone.
    let budget = total.saturating_mul(2);
    Ok((
        StoragePatch::with_retained_byte_limit(patch, budget)?,
        total,
    ))
}

/// Entry substitution is an oracle diagnostic, excluded from portable builds.
#[cfg(feature = "platform-oracle")]
fn research_entries(
    compile: impl FnOnce() -> Result<BTreeMap<String, Vec<u8>>>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut entries = if std::env::var_os("IBCMD_RS_BASE_FREE_ENTRIES_FROM").is_some()
        && std::env::var_os("IBCMD_RS_BASE_FREE_KEEP_OURS").is_none()
    {
        BTreeMap::new()
    } else {
        compile()?
    };
    // Diagnostics: IBCMD_RS_BASE_FREE_ENTRIES_FROM=<file.cf> takes every
    // entry from that file instead, except those whose name contains one of
    // the comma-separated IBCMD_RS_BASE_FREE_KEEP_OURS substrings; bisects
    // what a platform refuses.
    if let Some(from) = std::env::var_os("IBCMD_RS_BASE_FREE_ENTRIES_FROM") {
        let keep = std::env::var("IBCMD_RS_BASE_FREE_KEEP_OURS").unwrap_or_default();
        let keep = keep
            .split(',')
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>();
        let source = std::fs::File::open(&from)?;
        let limits = ibcmd_core::limits::ResourceLimits::for_input_bytes(source.metadata()?.len());
        let profile = ibcmd_core::artifact::StorageProfileId::parse("storage:cf-cli")?;
        let archive = ibcmd_cf::archive::decode_packed_archive(source, limits, profile)
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        // IBCMD_RS_BASE_FREE_ENTRIES_ONLY=<file>: only the entries it names,
        // one per line.
        let only = std::env::var_os("IBCMD_RS_BASE_FREE_ENTRIES_ONLY")
            .map(std::fs::read_to_string)
            .transpose()?
            .map(|text| {
                text.lines()
                    .map(str::trim)
                    .map(str::to_owned)
                    .collect::<std::collections::BTreeSet<_>>()
            });
        let mut theirs = BTreeMap::new();
        for (name, payload) in crate::external::export::entries_of(&archive) {
            if only.as_ref().is_some_and(|only| !only.contains(&name)) {
                continue;
            }
            if keep.iter().any(|part| name.contains(part)) {
                if let Some(ours) = entries.get(&name) {
                    theirs.insert(name, ours.clone());
                }
            } else {
                theirs.insert(name, payload);
            }
        }
        entries = theirs;
    }
    Ok(entries)
}
