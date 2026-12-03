//! XML → CF with no base (Untru/ibcmd-rs#351): the base-free stage an empty
//! infobase is loaded from (`empty_stage::prepare_empty_stage`) gives every
//! Config row of the tree; a row's stored bytes (raw deflate of its text) are
//! what a `.cf` element holds, so the rows become the container's entries as
//! they are.

use std::collections::BTreeMap;
#[cfg(not(feature = "platform-oracle"))]
use std::collections::HashMap;
use std::path::Path;

#[cfg(not(feature = "platform-oracle"))]
use super::stage_resources::{StageResources, allocation};
use anyhow::{Result, bail};
#[cfg(not(feature = "platform-oracle"))]
use ibcmd_core::storage::StorageBuildError;
use ibcmd_core::storage::{
    MultipartIdentity, StorageKey, StoragePatch, StoragePatchEntry, StoragePatchOutcome,
    StoragePatchTarget, StorageProvenance,
};

use crate::legacy_version::InfobaseConfigSourceVersion;

/// The container entries of the tree at `root`: name → stored bytes. Any row
/// the stage could not compile refuses the whole tree, naming each.
pub fn base_free_entries(
    root: &Path,
    source_version: InfobaseConfigSourceVersion,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let stage = super::empty_stage::prepare_empty_stage(root, Some(source_version.as_str()))?;
    require_compiled(&stage)?;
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

fn require_compiled(stage: &super::empty_stage::EmptyStage) -> Result<()> {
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
    Ok(())
}

/// The explicit authored-source route: preserve tree order for conflicts and
/// sorted storage-key order for publication, without cloning stage payloads.
#[cfg(not(feature = "platform-oracle"))]
pub fn base_free_source_patch(
    root: &Path,
    source_version: InfobaseConfigSourceVersion,
    check: &(dyn Fn() -> std::result::Result<(), StorageBuildError> + Sync),
) -> Result<StoragePatch> {
    let resources = StageResources::source(check);
    let stage = super::empty_stage::prepare_empty_stage_with_resources(
        root,
        Some(source_version.as_str()),
        resources,
    )?;
    require_source_compiled(&stage, resources)?;
    source_patch(
        stage.into_rows().map(|row| (row.file_name, row.blob)),
        resources,
    )
}

/// Normal main-configuration database import uses the same checked source
/// compiler as portable base-free CF publication, but hands the sorted packed
/// rows directly to the existing File/PostgreSQL physical staging executor.
#[cfg(not(feature = "platform-oracle"))]
pub fn base_free_source_entries(
    root: &Path,
    source_version: InfobaseConfigSourceVersion,
    check: &(dyn Fn() -> std::result::Result<(), StorageBuildError> + Sync),
) -> Result<BTreeMap<String, Vec<u8>>> {
    let resources = StageResources::source(check);
    let stage = super::empty_stage::prepare_empty_stage_with_resources(
        root,
        Some(source_version.as_str()),
        resources,
    )?;
    require_source_compiled(&stage, resources)?;
    let entries = collect_source_entries(
        stage.into_rows().map(|row| (row.file_name, row.blob)),
        resources,
    )?;
    let mut ordered = BTreeMap::new();
    for (name, bytes) in entries {
        resources.check()?;
        ordered.insert(name, bytes);
    }
    resources.check()?;
    Ok(ordered)
}

#[cfg(not(feature = "platform-oracle"))]
fn require_source_compiled(
    stage: &super::empty_stage::EmptyStage,
    resources: StageResources<'_>,
) -> Result<()> {
    let count = stage.failures().count();
    if count == 0 {
        return Ok(());
    }
    let mut message = format!("{count} rows of the tree cannot be compiled without a base:");
    for failure in stage.failures() {
        resources.check()?;
        // Retain exactly the same diagnostic and tree order as the bounded
        // route, without creating a second allocation for every line.
        for part in [
            "\n",
            failure.source.as_str(),
            " ",
            failure.family.as_str(),
            " ",
            failure.file_name.as_deref().unwrap_or(""),
            ": ",
            failure.error.as_str(),
        ] {
            message
                .try_reserve(part.len())
                .map_err(|error| allocation("base-free stage diagnostics", error))?;
            message.push_str(part);
        }
    }
    Err(anyhow::Error::msg(message))
}

#[cfg(not(feature = "platform-oracle"))]
fn collect_source_entries(
    rows: impl IntoIterator<Item = (String, Vec<u8>)>,
    resources: StageResources<'_>,
) -> Result<HashMap<String, Vec<u8>>> {
    let mut entries = HashMap::<String, Vec<u8>>::new();
    for (name, bytes) in rows {
        resources.check()?;
        if let Some(existing) = entries.get(&name) {
            if existing.len() != bytes.len() {
                bail!("row {name} is compiled twice with different bytes");
            }
            for (left, right) in existing.chunks(8192).zip(bytes.chunks(8192)) {
                resources.check()?;
                if left != right {
                    bail!("row {name} is compiled twice with different bytes");
                }
            }
            continue;
        }
        entries
            .try_reserve(1)
            .map_err(|error| allocation("base-free row index", error))?;
        entries.insert(name, bytes);
    }
    resources.check()?;
    Ok(entries)
}

#[cfg(not(feature = "platform-oracle"))]
fn source_patch(
    rows: impl IntoIterator<Item = (String, Vec<u8>)>,
    resources: StageResources<'_>,
) -> Result<StoragePatch> {
    let entries = collect_source_entries(rows, resources)?;
    let mut ordered = Vec::new();
    resources.reserve(&mut ordered, entries.len(), "base-free row order")?;
    ordered.extend(entries);
    ordered.sort_unstable_by(|left, right| left.0.cmp(&right.0));
    let mut patch = Vec::new();
    resources.reserve(&mut patch, ordered.len(), "base-free storage patch")?;
    let mut check = || resources.check();
    const PREFIX: &str = "bootstrap:base-free:";
    for (name, bytes) in ordered {
        check()?;
        let length = PREFIX
            .len()
            .checked_add(name.len())
            .ok_or(StorageBuildError::RetainedByteCountOverflow)?;
        let mut provenance = String::new();
        provenance
            .try_reserve_exact(length)
            .map_err(|error| allocation("base-free storage provenance", error))?;
        provenance.push_str(PREFIX);
        provenance.push_str(&name);
        patch.push(StoragePatchEntry::new(
            StoragePatchTarget::new(
                StorageKey::from_owned_with_policy(name, resources.policy, &mut check)?,
                MultipartIdentity::single(),
                StorageProvenance::from_owned_with_policy(
                    provenance,
                    resources.policy,
                    &mut check,
                )?,
            ),
            StoragePatchOutcome::compiled_with_source_policy(bytes, resources.policy, &mut check)?,
        ));
    }
    Ok(StoragePatch::from_owned_entries(
        patch,
        resources.policy,
        &mut check,
    )?)
}

#[cfg(all(test, not(feature = "platform-oracle")))]
mod source_patch_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn row(name: &str, byte: u8) -> (String, Vec<u8>) {
        (name.to_string(), vec![byte])
    }

    #[test]
    fn source_patch_sorts_and_deduplicates_identical_rows_but_refuses_conflicting_rows_in_order() {
        let resources = StageResources::source(&|| Ok(()));
        let patch = source_patch([row("z", 1), row("a", 2), row("z", 1)], resources).unwrap();
        assert_eq!(
            patch
                .entries()
                .iter()
                .map(|entry| entry.target().key().as_str())
                .collect::<Vec<_>>(),
            ["a", "z"]
        );
        let conflict = source_patch(
            [row("z", 1), row("a", 2), row("z", 3), row("a", 4)],
            resources,
        )
        .unwrap_err();
        assert_eq!(
            conflict.to_string(),
            "row z is compiled twice with different bytes"
        );
    }

    #[test]
    fn source_patch_retains_typed_cancellation() {
        let calls = AtomicUsize::new(0);
        let check = || {
            if calls.fetch_add(1, Ordering::Relaxed) >= 2 {
                Err(StorageBuildError::Interrupted("test cancellation".into()))
            } else {
                Ok(())
            }
        };
        let error =
            source_patch([row("z", 1), row("a", 2)], StageResources::source(&check)).unwrap_err();
        assert!(matches!(
            error.downcast_ref::<StorageBuildError>(),
            Some(StorageBuildError::Interrupted(_))
        ));
    }
}

/// [`base_free_entries`] as the patch `cf bootstrap` publishes, and the
/// entries' total stored bytes.
pub fn base_free_patch(
    root: &Path,
    source_version: InfobaseConfigSourceVersion,
) -> Result<(StoragePatch, usize)> {
    #[cfg(not(feature = "platform-oracle"))]
    let entries = base_free_entries(root, source_version)?;
    #[cfg(feature = "platform-oracle")]
    let entries = research_entries(root, source_version)?;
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
    root: &Path,
    source_version: InfobaseConfigSourceVersion,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut entries = if std::env::var_os("IBCMD_RS_BASE_FREE_ENTRIES_FROM").is_some()
        && std::env::var_os("IBCMD_RS_BASE_FREE_KEEP_OURS").is_none()
    {
        BTreeMap::new()
    } else {
        base_free_entries(root, source_version)?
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
