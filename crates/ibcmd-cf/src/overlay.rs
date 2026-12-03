//! Lossless same-profile overlay of a neutral storage patch onto a base CF.
//!
//! The adapter performs complete structural preflight before invoking codecs.
//! Compiled payloads replace only their exact physical targets, `NeedsBase`
//! entries are resolved through an explicit caller-owned codec, and an
//! `Unsupported` outcome blocks the whole operation.  Untouched entries retain
//! their order, headers, attributes, payload bytes, compression and origin.

use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
    error::Error,
    fmt::{self, Display, Formatter},
    path::Path,
};

use ibcmd_core::{
    limits::ResourceLimits,
    source_policy::SourceOperationPolicy,
    storage::{
        CompressionKind, OpaqueStorageMetadata, Sha256Digest, StorageBuildError, StorageEntry,
        StorageImage, StorageKey, StorageOrigin, StoragePatch, StoragePatchBuildError,
        StoragePatchOutcome, StoragePatchTarget, StoragePayloads,
    },
};
use serde::Serialize;

use crate::{
    archive::CfArchive,
    payload::{PayloadDecodeError, PayloadDecoder, PayloadEncoding},
    writer::{AtomicRepackError, AtomicRepackReport, publish_storage_image_new_with_policy},
};

const VERSIONS_KEY: &str = "versions";

/// Caller-owned bridge to source-family codecs that remain outside `ibcmd-cf`.
///
/// Both methods receive exact packed bytes retained from the base archive.  A
/// returned payload must be in the same representation as the corresponding
/// base entry (`stored` or complete raw DEFLATE).
pub trait OverlayCodec {
    /// Resolves a compiler outcome that explicitly requires one base entry.
    fn resolve_needs_base(
        &mut self,
        target: &StoragePatchTarget,
        required: &StorageKey,
        base: &StorageEntry,
    ) -> Result<Vec<u8>, String>;

    /// Updates the native `versions` service entry for all changed logical keys.
    fn update_versions(
        &mut self,
        base: &StorageEntry,
        changed_keys: &[String],
    ) -> Result<Vec<u8>, String>;

    /// Explicit opt-in to source-accounted base resolution. A legacy codec
    /// must not silently cross from Source back to a bounded decoder.
    fn resolve_needs_base_with_policy(
        &mut self,
        target: &StoragePatchTarget,
        required: &StorageKey,
        base: &StorageEntry,
        policy: SourceOperationPolicy,
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<Vec<u8>, OverlayCodecError> {
        check()?;
        if policy == SourceOperationPolicy::Source {
            return Err(OverlayCodecError::Message(
                "base-resolution codec does not implement the Source operation policy".into(),
            ));
        }
        self.resolve_needs_base(target, required, base)
            .map_err(Into::into)
    }

    /// Explicit opt-in to source-accounted versions updates; the callback
    /// remains available to the caller-owned codec throughout its work.
    fn update_versions_with_policy(
        &mut self,
        base: &StorageEntry,
        changed_keys: &[String],
        policy: SourceOperationPolicy,
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<Vec<u8>, OverlayCodecError> {
        check()?;
        if policy == SourceOperationPolicy::Source {
            return Err(OverlayCodecError::Message(
                "versions codec does not implement the Source operation policy".into(),
            ));
        }
        self.update_versions(base, changed_keys).map_err(Into::into)
    }

    /// Whether a base without a `versions` entry is refused when entries
    /// change. A configuration extension (.cfe) container carries none, so a
    /// codec loading into one answers `false` and the entry stays absent.
    fn requires_versions(&self) -> bool {
        true
    }
}

/// A source-family callback may report the original typed resource or
/// interruption error instead of laundering it through a diagnostic string.
#[derive(Debug)]
pub enum OverlayCodecError {
    Message(String),
    Storage(StorageBuildError),
}

impl Display for OverlayCodecError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Message(message) => formatter.write_str(message),
            Self::Storage(source) => source.fmt(formatter),
        }
    }
}

impl Error for OverlayCodecError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Message(_) => None,
            Self::Storage(source) => Some(source),
        }
    }
}

impl From<String> for OverlayCodecError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

impl From<StorageBuildError> for OverlayCodecError {
    fn from(source: StorageBuildError) -> Self {
        Self::Storage(source)
    }
}

/// One payload changed by an overlay plan.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct OverlayChangeReport {
    pub logical_key: String,
    pub part_index: u32,
    pub source: OverlayChangeSource,
    pub before_sha256: String,
    pub after_sha256: String,
}

/// How a replacement payload was obtained.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlayChangeSource {
    Compiled,
    NeedsBase,
    Versions,
}

/// Stable summary of an in-memory overlay.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct OverlayReport {
    pub schema_version: u32,
    pub base_entries: usize,
    pub output_entries: usize,
    pub preserved_entries: usize,
    pub requested_entries: usize,
    pub versions_updated: bool,
    pub patch_sha256: String,
    pub output_image_sha256: String,
    pub changes: Vec<OverlayChangeReport>,
}

/// A structural reason why no overlay work may start.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum OverlayBlocker {
    Unsupported {
        logical_key: String,
        part_index: u32,
        reason: String,
    },
    MissingTarget {
        logical_key: String,
        part_index: u32,
    },
    MultipartMismatch {
        logical_key: String,
        part_index: u32,
        expected_part_count: u32,
        actual_part_count: u32,
    },
    MissingRequiredBase {
        logical_key: String,
        required: String,
    },
    AmbiguousRequiredBase {
        logical_key: String,
        required: String,
        candidates: usize,
    },
    MissingVersions,
    MultipartVersions {
        parts: usize,
    },
}

impl OverlayBlocker {
    /// Stable machine-readable discriminator, identical to the serde `code`
    /// tag, so a JSON report can name each individual blocker instead of
    /// collapsing the set into a count.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Unsupported { .. } => "overlay_target_unsupported",
            Self::MissingTarget { .. } => "overlay_target_missing",
            Self::MultipartMismatch { .. } => "overlay_multipart_mismatch",
            Self::MissingRequiredBase { .. } => "overlay_required_base_missing",
            Self::AmbiguousRequiredBase { .. } => "overlay_required_base_ambiguous",
            Self::MissingVersions => "overlay_versions_missing",
            Self::MultipartVersions { .. } => "overlay_versions_multipart",
        }
    }

    /// Overlay target this blocker is attributable to, when it is attributable
    /// to one target.  The two `versions` blockers describe the base image as a
    /// whole and have none.
    #[must_use]
    pub fn logical_key(&self) -> Option<&str> {
        match self {
            Self::Unsupported { logical_key, .. }
            | Self::MissingTarget { logical_key, .. }
            | Self::MultipartMismatch { logical_key, .. }
            | Self::MissingRequiredBase { logical_key, .. }
            | Self::AmbiguousRequiredBase { logical_key, .. } => Some(logical_key.as_str()),
            Self::MissingVersions | Self::MultipartVersions { .. } => None,
        }
    }

    /// Part count the base declares, for the one blocker that compares two
    /// counts.
    #[must_use]
    pub const fn expected_part_count(&self) -> Option<u32> {
        match self {
            Self::MultipartMismatch {
                expected_part_count,
                ..
            } => Some(*expected_part_count),
            _ => None,
        }
    }

    /// Part count the overlay declares, paired with
    /// [`Self::expected_part_count`].
    #[must_use]
    pub const fn actual_part_count(&self) -> Option<u32> {
        match self {
            Self::MultipartMismatch {
                actual_part_count, ..
            } => Some(*actual_part_count),
            _ => None,
        }
    }
}

impl Display for OverlayBlocker {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported {
                logical_key,
                part_index,
                reason,
            } => write!(
                formatter,
                "overlay target `{logical_key}` part {part_index} is unsupported: {reason}"
            ),
            Self::MissingTarget {
                logical_key,
                part_index,
            } => write!(
                formatter,
                "overlay target `{logical_key}` part {part_index} is absent from the base"
            ),
            Self::MultipartMismatch {
                logical_key,
                part_index,
                expected_part_count,
                actual_part_count,
            } => write!(
                formatter,
                "overlay target `{logical_key}` part {part_index} declares {actual_part_count} parts but the base declares {expected_part_count}"
            ),
            Self::MissingRequiredBase {
                logical_key,
                required,
            } => write!(
                formatter,
                "overlay target `{logical_key}` requires missing base entry `{required}`"
            ),
            Self::AmbiguousRequiredBase {
                logical_key,
                required,
                candidates,
            } => write!(
                formatter,
                "overlay target `{logical_key}` requires base key `{required}` with {candidates} physical candidates"
            ),
            Self::MissingVersions => formatter.write_str(
                "overlay changes storage entries but the base has no `versions` service entry",
            ),
            Self::MultipartVersions { parts } => write!(
                formatter,
                "overlay requires one physical `versions` entry but the base contains {parts} parts"
            ),
        }
    }
}

/// Complete ordered blocker set returned before any codec is invoked.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct OverlayPreflightError {
    blockers: Vec<OverlayBlocker>,
}

impl OverlayPreflightError {
    #[must_use]
    pub fn blockers(&self) -> &[OverlayBlocker] {
        &self.blockers
    }
}

impl Display for OverlayPreflightError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "CF overlay preflight found {} blocker(s)",
            self.blockers.len()
        )
    }
}

impl Error for OverlayPreflightError {}

/// Failure while materializing a preflighted overlay image.
#[derive(Debug)]
pub enum OverlayError {
    Preflight(OverlayPreflightError),
    NeedsBaseCodec {
        logical_key: String,
        required: String,
        message: String,
    },
    VersionsCodec {
        message: String,
    },
    UnsupportedCompression {
        logical_key: String,
        compression: String,
    },
    PayloadDecode {
        logical_key: String,
        source: PayloadDecodeError,
    },
    PatchBuild(StoragePatchBuildError),
    Storage(StorageBuildError),
}

impl OverlayError {
    /// Typed preflight blocker set, when the overlay was refused structurally.
    #[must_use]
    pub const fn preflight(&self) -> Option<&OverlayPreflightError> {
        match self {
            Self::Preflight(source) => Some(source),
            _ => None,
        }
    }
}

impl Display for OverlayError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Preflight(source) => source.fmt(formatter),
            Self::NeedsBaseCodec {
                logical_key,
                required,
                message,
            } => write!(
                formatter,
                "failed to resolve overlay target `{logical_key}` from base `{required}`: {message}"
            ),
            Self::VersionsCodec { message } => {
                write!(
                    formatter,
                    "failed to update overlay `versions` entry: {message}"
                )
            }
            Self::UnsupportedCompression {
                logical_key,
                compression,
            } => write!(
                formatter,
                "overlay target `{logical_key}` uses unsupported compression `{compression}`"
            ),
            Self::PayloadDecode {
                logical_key,
                source,
            } => write!(
                formatter,
                "replacement payload for `{logical_key}` cannot be decoded: {source}"
            ),
            Self::PatchBuild(source) => write!(formatter, "invalid overlay patch: {source}"),
            Self::Storage(source) => write!(formatter, "invalid overlay storage image: {source}"),
        }
    }
}

impl Error for OverlayError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Preflight(source) => Some(source),
            Self::PayloadDecode { source, .. } => Some(source),
            Self::PatchBuild(source) => Some(source),
            Self::Storage(source) => Some(source),
            Self::NeedsBaseCodec { .. }
            | Self::VersionsCodec { .. }
            | Self::UnsupportedCompression { .. } => None,
        }
    }
}

impl From<StorageBuildError> for OverlayError {
    fn from(source: StorageBuildError) -> Self {
        Self::Storage(source)
    }
}

impl From<StoragePatchBuildError> for OverlayError {
    fn from(error: StoragePatchBuildError) -> Self {
        match error {
            StoragePatchBuildError::Storage(source) => Self::Storage(source),
            other => Self::PatchBuild(other),
        }
    }
}

/// Successful atomic overlay publication.
#[derive(Debug)]
pub struct PublishedOverlay {
    pub overlay: OverlayReport,
    pub publication: AtomicRepackReport,
}

/// Failure before or during atomic publication.
#[derive(Debug)]
pub enum PublishOverlayError {
    Overlay(OverlayError),
    Publication(AtomicRepackError),
}

impl PublishOverlayError {
    /// Typed preflight blocker set, when publication was refused before any
    /// codec ran.  `Display` alone only reports the blocker count, so reports
    /// that want to name each blocker must reach it through here.
    #[must_use]
    pub const fn preflight(&self) -> Option<&OverlayPreflightError> {
        match self {
            Self::Overlay(source) => source.preflight(),
            Self::Publication(_) => None,
        }
    }
}

impl Display for PublishOverlayError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Overlay(source) => source.fmt(formatter),
            Self::Publication(source) => source.fmt(formatter),
        }
    }
}

impl Error for PublishOverlayError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Overlay(source) => Some(source),
            Self::Publication(source) => Some(source),
        }
    }
}

/// Applies a patch entirely in memory after a complete structural preflight.
pub fn apply_overlay<C: OverlayCodec>(
    base: &StorageImage,
    patch: &StoragePatch,
    codec: &mut C,
    limits: ResourceLimits,
) -> Result<(StorageImage, OverlayReport), OverlayError> {
    apply_overlay_with_policy(
        base,
        patch,
        codec,
        limits,
        SourceOperationPolicy::Bounded,
        &mut || Ok(()),
    )
}

/// Applies an exact overlay with explicitly selected resource accounting and
/// a shared cancellation callback. A Source operation requires codecs that
/// explicitly support Source; it never silently invokes bounded codecs.
pub fn apply_overlay_with_policy<C: OverlayCodec>(
    base: &StorageImage,
    patch: &StoragePatch,
    codec: &mut C,
    limits: ResourceLimits,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<(StorageImage, OverlayReport), OverlayError> {
    check()?;
    let plan = preflight(base, patch, codec.requires_versions(), check)?;
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(base.len())
        .map_err(|error| allocation("overlay image entries", error))?;
    for entry in base.entries() {
        check()?;
        entries.push(if policy == SourceOperationPolicy::Source {
            entry.try_clone_owned(check)?
        } else {
            entry.clone()
        });
    }
    let mut changes = Vec::new();
    let change_capacity = patch
        .len()
        .checked_add(1)
        .ok_or(StorageBuildError::RetainedByteCountOverflow)?;
    changes
        .try_reserve_exact(change_capacity)
        .map_err(|error| allocation("overlay changes", error))?;

    for planned in &plan.entries {
        check()?;
        let patch_entry = &patch.entries()[planned.patch_index];
        let packed = match patch_entry.outcome() {
            StoragePatchOutcome::Compiled(payload) => copy_bytes(payload.bytes(), check)?,
            StoragePatchOutcome::NeedsBase { required, .. } => {
                let required_base =
                    &entries[planned.required_base_index.expect("preflighted base")];
                let result = if policy == SourceOperationPolicy::Source {
                    codec.resolve_needs_base_with_policy(
                        patch_entry.target(),
                        required,
                        required_base,
                        policy,
                        check,
                    )
                } else {
                    codec
                        .resolve_needs_base(patch_entry.target(), required, required_base)
                        .map_err(Into::into)
                };
                match result {
                    Ok(packed) => packed,
                    Err(OverlayCodecError::Storage(source)) => return Err(source.into()),
                    Err(OverlayCodecError::Message(message)) => {
                        return Err(OverlayError::NeedsBaseCodec {
                            logical_key: owned_key(patch_entry.target().key(), check)?,
                            required: owned_key(required, check)?,
                            message,
                        });
                    }
                }
            }
            StoragePatchOutcome::Unsupported { .. } => {
                unreachable!("unsupported outcomes are rejected by preflight")
            }
        };
        let source = match patch_entry.outcome() {
            StoragePatchOutcome::Compiled(_) => OverlayChangeSource::Compiled,
            StoragePatchOutcome::NeedsBase { .. } => OverlayChangeSource::NeedsBase,
            StoragePatchOutcome::Unsupported { .. } => unreachable!(),
        };
        check()?;
        changes.push(replace_payload(
            &mut entries,
            planned.target_index,
            packed,
            source,
            limits,
            policy,
            check,
        )?);
    }

    if let Some(versions_index) = plan.versions_index {
        check()?;
        let result = if policy == SourceOperationPolicy::Source {
            codec.update_versions_with_policy(
                &entries[versions_index],
                &plan.changed_keys,
                policy,
                check,
            )
        } else {
            codec
                .update_versions(&entries[versions_index], &plan.changed_keys)
                .map_err(Into::into)
        };
        let packed = match result {
            Ok(packed) => packed,
            Err(OverlayCodecError::Storage(source)) => return Err(source.into()),
            Err(OverlayCodecError::Message(message)) => {
                return Err(OverlayError::VersionsCodec { message });
            }
        };
        check()?;
        changes.push(replace_payload(
            &mut entries,
            versions_index,
            packed,
            OverlayChangeSource::Versions,
            limits,
            policy,
            check,
        )?);
    }

    check()?;
    let image = if policy == SourceOperationPolicy::Source {
        StorageImage::from_owned_entries(entries, check)?
    } else {
        // The retained budget derived from the bounded caller's input, not
        // just the 512 MiB floor (2.1.34.1.cf: 537 MB retained).
        StorageImage::with_retained_byte_limit(entries, limits.max_retained_bytes_usize())?
    };
    // Every validated patch target is unique. Only an explicit versions edit
    // also touched by the automatic versions update can occur twice.
    let changed_physical = changes
        .len()
        .checked_sub(usize::from(
            plan.versions_index.is_some() && plan.versions_targeted,
        ))
        .ok_or(StorageBuildError::RetainedByteCountOverflow)?;
    let report = OverlayReport {
        schema_version: 1,
        base_entries: base.len(),
        output_entries: image.len(),
        preserved_entries: image
            .len()
            .checked_sub(changed_physical)
            .ok_or(StorageBuildError::RetainedByteCountOverflow)?,
        requested_entries: patch.len(),
        versions_updated: plan.versions_index.is_some(),
        patch_sha256: patch.sha256_checked(check)?.to_string(),
        output_image_sha256: image.sha256_checked(check)?.to_string(),
        changes,
    };
    check()?;
    Ok((image, report))
}

/// Applies, writes, synchronizes, reopens, validates and atomically publishes
/// an overlay. Existing destinations are never overwritten.
pub fn publish_overlay_new<C: OverlayCodec>(
    base: &CfArchive,
    patch: &StoragePatch,
    codec: &mut C,
    destination: impl AsRef<Path>,
    limits: ResourceLimits,
) -> Result<PublishedOverlay, PublishOverlayError> {
    publish_overlay_new_with_policy(
        base,
        patch,
        codec,
        destination,
        limits,
        SourceOperationPolicy::Bounded,
        &mut || Ok(()),
    )
}

/// Applies and atomically republishes the exact archive with the selected
/// accounting and cancellation contract until the no-clobber commit point.
pub fn publish_overlay_new_with_policy<C: OverlayCodec>(
    base: &CfArchive,
    patch: &StoragePatch,
    codec: &mut C,
    destination: impl AsRef<Path>,
    limits: ResourceLimits,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<PublishedOverlay, PublishOverlayError> {
    let (image, overlay) =
        apply_overlay_with_policy(base.image(), patch, codec, limits, policy, check)
            .map_err(PublishOverlayError::Overlay)?;
    let publication = publish_storage_image_new_with_policy(
        base.metadata(),
        &image,
        destination,
        limits,
        policy,
        check,
    )
    .map_err(PublishOverlayError::Publication)?;
    Ok(PublishedOverlay {
        overlay,
        publication,
    })
}

#[derive(Debug)]
struct OverlayPlanEntry {
    patch_index: usize,
    target_index: usize,
    required_base_index: Option<usize>,
}

#[derive(Debug)]
struct OverlayPlan {
    entries: Vec<OverlayPlanEntry>,
    changed_keys: Vec<String>,
    versions_index: Option<usize>,
    versions_targeted: bool,
}

fn preflight(
    base: &StorageImage,
    patch: &StoragePatch,
    requires_versions: bool,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<OverlayPlan, OverlayError> {
    check()?;
    let mut exact = HashMap::<(&str, u32), usize>::new();
    // Only cardinality and the first candidate matter for required entries.
    let mut by_key = HashMap::<&str, (usize, usize)>::new();
    exact
        .try_reserve(base.len())
        .map_err(|error| allocation("overlay exact target index", error))?;
    by_key
        .try_reserve(base.len())
        .map_err(|error| allocation("overlay required base index", error))?;
    for (index, entry) in base.entries().iter().enumerate() {
        check()?;
        exact.insert(
            (entry.logical_key().as_str(), entry.multipart().part_index()),
            index,
        );
        let (_, count) = by_key
            .entry(entry.logical_key().as_str())
            .or_insert((index, 0));
        *count = count
            .checked_add(1)
            .ok_or(StorageBuildError::RetainedByteCountOverflow)?;
    }

    let mut blockers = Vec::new();
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(patch.len())
        .map_err(|error| allocation("overlay plan entries", error))?;
    // A reserved heap supports sorted unique output while checking between
    // each insertion/removal, unlike a whole-source uninterruptible sort.
    let mut changed_keys = BinaryHeap::<Reverse<&StorageKey>>::new();
    changed_keys
        .try_reserve_exact(patch.len())
        .map_err(|error| allocation("overlay changed keys", error))?;
    let mut versions_targeted = false;
    for (patch_index, entry) in patch.entries().iter().enumerate() {
        check()?;
        let target = entry.target();
        let key = target.key().as_str();
        let part = target.multipart().part_index();
        if key != VERSIONS_KEY {
            changed_keys.push(Reverse(target.key()));
        } else {
            versions_targeted = true;
        }
        if let StoragePatchOutcome::Unsupported { reason } = entry.outcome() {
            push_blocker(
                &mut blockers,
                OverlayBlocker::Unsupported {
                    logical_key: owned_key(target.key(), check)?,
                    part_index: part,
                    reason: reason.try_clone_owned(check)?.into_string(),
                },
            )?;
        }

        let Some(target_index) = exact.get(&(key, part)).copied() else {
            push_blocker(
                &mut blockers,
                OverlayBlocker::MissingTarget {
                    logical_key: owned_key(target.key(), check)?,
                    part_index: part,
                },
            )?;
            continue;
        };
        let base_target = &base.entries()[target_index];
        if base_target.multipart().part_count() != target.multipart().part_count() {
            push_blocker(
                &mut blockers,
                OverlayBlocker::MultipartMismatch {
                    logical_key: owned_key(target.key(), check)?,
                    part_index: part,
                    expected_part_count: base_target.multipart().part_count(),
                    actual_part_count: target.multipart().part_count(),
                },
            )?;
            continue;
        }

        let required_base_index = match entry.outcome() {
            StoragePatchOutcome::NeedsBase { required, .. } => {
                match by_key.get(required.as_str()) {
                    None => {
                        push_blocker(
                            &mut blockers,
                            OverlayBlocker::MissingRequiredBase {
                                logical_key: owned_key(target.key(), check)?,
                                required: owned_key(required, check)?,
                            },
                        )?;
                        continue;
                    }
                    Some((_, count)) if *count != 1 => {
                        push_blocker(
                            &mut blockers,
                            OverlayBlocker::AmbiguousRequiredBase {
                                logical_key: owned_key(target.key(), check)?,
                                required: owned_key(required, check)?,
                                candidates: *count,
                            },
                        )?;
                        continue;
                    }
                    Some((index, _)) => Some(*index),
                }
            }
            StoragePatchOutcome::Compiled(_) | StoragePatchOutcome::Unsupported { .. } => None,
        };
        entries.push(OverlayPlanEntry {
            patch_index,
            target_index,
            required_base_index,
        });
    }

    let versions_index = if changed_keys.is_empty() {
        None
    } else {
        match by_key.get(VERSIONS_KEY) {
            None => {
                if requires_versions {
                    push_blocker(&mut blockers, OverlayBlocker::MissingVersions)?;
                }
                None
            }
            Some((_, count)) if *count != 1 => {
                push_blocker(
                    &mut blockers,
                    OverlayBlocker::MultipartVersions { parts: *count },
                )?;
                None
            }
            Some((index, _)) => Some(*index),
        }
    };

    check()?;
    if !blockers.is_empty() {
        return Err(OverlayError::Preflight(OverlayPreflightError { blockers }));
    }
    // Preserve native codec input order independent of the hash indexes.
    let mut owned_keys = Vec::new();
    owned_keys
        .try_reserve_exact(changed_keys.len())
        .map_err(|error| allocation("overlay owned changed keys", error))?;
    let mut previous = None;
    while let Some(Reverse(key)) = changed_keys.pop() {
        check()?;
        if previous != Some(key) {
            owned_keys.push(owned_key(key, check)?);
            previous = Some(key);
        }
    }
    Ok(OverlayPlan {
        entries,
        changed_keys: owned_keys,
        versions_index,
        versions_targeted,
    })
}

fn allocation(resource: &'static str, error: impl Display) -> StorageBuildError {
    StorageBuildError::AllocationFailed {
        resource,
        reason: error.to_string(),
    }
}

fn owned_key(
    key: &StorageKey,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<String, StorageBuildError> {
    Ok(key.try_clone_owned(check)?.into_string())
}

fn push_blocker(
    blockers: &mut Vec<OverlayBlocker>,
    blocker: OverlayBlocker,
) -> Result<(), StorageBuildError> {
    blockers
        .try_reserve(1)
        .map_err(|error| allocation("overlay preflight blockers", error))?;
    blockers.push(blocker);
    Ok(())
}

fn copy_bytes(
    bytes: &[u8],
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<Vec<u8>, StorageBuildError> {
    check()?;
    let mut copy = Vec::new();
    copy.try_reserve_exact(bytes.len())
        .map_err(|error| allocation("overlay owned bytes", error))?;
    for chunk in bytes.chunks(8192) {
        check()?;
        copy.extend_from_slice(chunk);
    }
    check()?;
    Ok(copy)
}

fn replace_payload(
    entries: &mut [StorageEntry],
    index: usize,
    packed: Vec<u8>,
    source: OverlayChangeSource,
    limits: ResourceLimits,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<OverlayChangeReport, OverlayError> {
    check()?;
    let base = &entries[index];
    let encoding = compression_encoding(base.logical_key(), base.compression(), check)?;
    let unpacked = match PayloadDecoder::with_policy(limits, policy)
        .decode_with_check(encoding, &packed, check)
    {
        Ok(payload) => payload.into_bytes(),
        Err(PayloadDecodeError::Storage(source)) => return Err(source.into()),
        Err(source) => {
            return Err(OverlayError::PayloadDecode {
                logical_key: owned_key(base.logical_key(), check)?,
                source,
            });
        }
    };
    let before_sha256 = Sha256Digest::for_bytes_checked(base.packed_payload(), check)?;
    let after_sha256 = Sha256Digest::for_bytes_checked(&packed, check)?;
    let replacement = if policy == SourceOperationPolicy::Source {
        StorageEntry::new(
            base.logical_name().try_clone_owned(check)?,
            base.logical_key().try_clone_owned(check)?,
            base.multipart(),
            OpaqueStorageMetadata::from_owned_with_policy(
                copy_bytes(base.attributes(), check)?,
                copy_bytes(base.raw_header(), check)?,
                policy,
                check,
            )?,
            StoragePayloads::from_owned_bytes(packed, unpacked, check)?,
            base.compression().clone(),
            StorageOrigin::new(
                base.origin().source_profile().clone(),
                base.origin().provenance().try_clone_owned(check)?,
            ),
        )?
    } else {
        StorageEntry::new(
            base.logical_name().clone(),
            base.logical_key().clone(),
            base.multipart(),
            base.opaque_metadata().clone(),
            StoragePayloads::new(packed, unpacked)?,
            base.compression().clone(),
            base.origin().clone(),
        )?
    };
    let report = OverlayChangeReport {
        logical_key: owned_key(base.logical_key(), check)?,
        part_index: base.multipart().part_index(),
        source,
        before_sha256: before_sha256.to_string(),
        after_sha256: after_sha256.to_string(),
    };
    check()?;
    entries[index] = replacement;
    Ok(report)
}

fn compression_encoding(
    logical_key: &StorageKey,
    compression: &CompressionKind,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<PayloadEncoding, OverlayError> {
    match compression.as_str() {
        "stored" => Ok(PayloadEncoding::Stored),
        "raw-deflate" => Ok(PayloadEncoding::RawDeflate),
        other => Err(OverlayError::UnsupportedCompression {
            logical_key: owned_key(logical_key, check)?,
            compression: other.to_owned(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use std::{
        fs,
        io::Cursor,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    use ibcmd_core::{
        artifact::StorageProfileId,
        storage::{
            MultipartIdentity, OpaqueStorageMetadata, StorageName, StorageOrigin,
            StoragePatchEntry, StoragePatchOutcome, StorageProvenance,
        },
    };

    use super::*;
    use crate::{
        archive::{decode_archive_uniform, decode_archive_uniform_with_policy},
        bootstrap::{
            BootstrapCfProfile, assemble_bootstrap_artifact_with_policy,
            write_bootstrap_artifact_with_policy,
        },
        payload::encode_payload,
    };
    use ibcmd_v8::format::Revision;

    const MODULE_KEY: &str = "12345678-1234-4234-8234-123456789abc.0";
    const RETAINED_KEY: &str = "87654321-4321-4321-8321-cba987654321.0";
    const BASE_MODULE: &[u8] = b"// original small module\r\n";
    const EDITED_MODULE: &[u8] = b"// edited small module\r\nProcedure Run()\r\nEndProcedure\r\n";
    const BASE_VERSIONS: &[u8] = b"{1,\"original\"}";
    const UPDATED_VERSIONS: &[u8] = b"{1,\"updated\"}";

    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "ibcmd-overlay-source-{}-{nonce}",
                std::process::id()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn archive_profile() -> StorageProfileId {
        StorageProfileId::parse("storage:overlay-test").unwrap()
    }

    fn archive_provenance() -> StorageProvenance {
        StorageProvenance::new("clean-room overlay fixture").unwrap()
    }

    fn raw_deflate(bytes: &[u8]) -> Vec<u8> {
        encode_payload(
            PayloadEncoding::RawDeflate,
            bytes,
            ResourceLimits::default(),
        )
        .unwrap()
    }

    fn generated_base(revision: Revision, long_body: bool) -> CfArchive {
        let retained = b"// ordinary documentation in this generated module is quite long.\r\n"
            .repeat(if long_body { 39_800 } else { 2 });
        let retained_packed = raw_deflate(&retained);
        assert_eq!(retained.len() > 200 * retained_packed.len(), long_body);
        let patch = StoragePatch::new(vec![
            StoragePatchEntry::new(
                target("root"),
                StoragePatchOutcome::compiled(raw_deflate(b"{1,\"root\"}")).unwrap(),
            ),
            StoragePatchEntry::new(
                target(RETAINED_KEY),
                StoragePatchOutcome::compiled(retained_packed).unwrap(),
            ),
            StoragePatchEntry::new(
                target(MODULE_KEY),
                StoragePatchOutcome::compiled(raw_deflate(BASE_MODULE)).unwrap(),
            ),
            StoragePatchEntry::new(
                target("version"),
                StoragePatchOutcome::compiled(raw_deflate(b"{1,\"version\"}")).unwrap(),
            ),
            StoragePatchEntry::new(
                target("versions"),
                StoragePatchOutcome::compiled(raw_deflate(BASE_VERSIONS)).unwrap(),
            ),
        ])
        .unwrap();
        let profile = BootstrapCfProfile::new(
            revision,
            u32::try_from(patch.len()).unwrap(),
            archive_profile(),
        );
        let artifact = assemble_bootstrap_artifact_with_policy(
            patch,
            profile,
            ResourceLimits::default(),
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        let mut bytes = Vec::new();
        write_bootstrap_artifact_with_policy(
            &mut bytes,
            &artifact,
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(
            decode_archive_uniform(
                Cursor::new(&bytes),
                ResourceLimits::default(),
                archive_profile(),
                archive_provenance(),
                PayloadEncoding::RawDeflate
            )
            .is_err(),
            long_body
        );
        decode_archive_uniform_with_policy(
            Cursor::new(bytes),
            ResourceLimits::default(),
            archive_profile(),
            archive_provenance(),
            PayloadEncoding::RawDeflate,
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap()
    }

    fn module_patch() -> StoragePatch {
        StoragePatch::new(vec![StoragePatchEntry::new(
            target(MODULE_KEY),
            StoragePatchOutcome::needs_base(
                StorageKey::new(MODULE_KEY).unwrap(),
                "small module edit retains native header",
            )
            .unwrap(),
        )])
        .unwrap()
    }

    #[derive(Default)]
    struct TextCodec {
        source_calls: usize,
        bounded_calls: usize,
    }

    impl OverlayCodec for TextCodec {
        fn resolve_needs_base(
            &mut self,
            target: &StoragePatchTarget,
            required: &StorageKey,
            base: &StorageEntry,
        ) -> Result<Vec<u8>, String> {
            self.bounded_calls += 1;
            assert_eq!(target.key(), required);
            assert_eq!(base.unpacked_payload(), BASE_MODULE);
            Ok(raw_deflate(EDITED_MODULE))
        }

        fn update_versions(
            &mut self,
            base: &StorageEntry,
            changed_keys: &[String],
        ) -> Result<Vec<u8>, String> {
            self.bounded_calls += 1;
            assert_eq!(base.unpacked_payload(), BASE_VERSIONS);
            assert_eq!(changed_keys, [MODULE_KEY]);
            Ok(raw_deflate(UPDATED_VERSIONS))
        }

        fn resolve_needs_base_with_policy(
            &mut self,
            target: &StoragePatchTarget,
            required: &StorageKey,
            base: &StorageEntry,
            policy: SourceOperationPolicy,
            check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
        ) -> Result<Vec<u8>, OverlayCodecError> {
            assert_eq!(policy, SourceOperationPolicy::Source);
            self.source_calls += 1;
            check()?;
            assert_eq!(target.key(), required);
            assert_eq!(base.unpacked_payload(), BASE_MODULE);
            Ok(raw_deflate(EDITED_MODULE))
        }

        fn update_versions_with_policy(
            &mut self,
            base: &StorageEntry,
            changed_keys: &[String],
            policy: SourceOperationPolicy,
            check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
        ) -> Result<Vec<u8>, OverlayCodecError> {
            assert_eq!(policy, SourceOperationPolicy::Source);
            self.source_calls += 1;
            check()?;
            assert_eq!(base.unpacked_payload(), BASE_VERSIONS);
            assert_eq!(changed_keys, [MODULE_KEY]);
            Ok(raw_deflate(UPDATED_VERSIONS))
        }
    }

    #[test]
    fn source_module_overlay_preserves_large_unrelated_actual_archive_in_both_formats() {
        for revision in [Revision::Format15, Revision::Format16] {
            let base = generated_base(revision, true);
            let base_digest = base.image().sha256();
            let patch = module_patch();
            let scratch = Scratch::new();
            let output = scratch.0.join("module.cf");
            let mut codec = TextCodec::default();
            let error = publish_overlay_new(
                &base,
                &patch,
                &mut codec,
                &output,
                ResourceLimits::default(),
            )
            .unwrap_err();
            assert!(error.to_string().contains("ratio"), "{error}");
            assert_eq!(codec.bounded_calls, 2);
            assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 0);

            let mut codec = TextCodec::default();
            let receipt = publish_overlay_new_with_policy(
                &base,
                &patch,
                &mut codec,
                &output,
                ResourceLimits::default(),
                SourceOperationPolicy::Source,
                &mut || Ok(()),
            )
            .unwrap();
            assert_eq!(codec.source_calls, 2);
            assert_eq!(codec.bounded_calls, 0);
            assert_eq!(receipt.overlay.patch_sha256, patch.sha256().to_string());
            assert!(receipt.overlay.versions_updated);
            assert_eq!(receipt.overlay.preserved_entries, base.image().len() - 2);
            assert_eq!(base.image().sha256(), base_digest);

            let reopened = decode_archive_uniform_with_policy(
                fs::File::open(&output).unwrap(),
                ResourceLimits::default(),
                archive_profile(),
                archive_provenance(),
                PayloadEncoding::RawDeflate,
                SourceOperationPolicy::Source,
                &mut || Ok(()),
            )
            .unwrap();
            assert_eq!(reopened.metadata().revision(), revision);
            assert_eq!(
                reopened.metadata().storage_version(),
                base.metadata().storage_version()
            );
            assert_eq!(reopened.image().len(), base.image().len());
            for (before, after) in base
                .image()
                .entries()
                .iter()
                .zip(reopened.image().entries())
            {
                assert_eq!(before.logical_key(), after.logical_key());
                assert_eq!(before.raw_header(), after.raw_header());
                assert_eq!(before.compression(), after.compression());
                match after.logical_key().as_str() {
                    MODULE_KEY => assert_eq!(after.unpacked_payload(), EDITED_MODULE),
                    "versions" => assert_eq!(after.unpacked_payload(), UPDATED_VERSIONS),
                    _ => {
                        assert_eq!(before.packed_payload(), after.packed_payload());
                        assert_eq!(before.unpacked_payload(), after.unpacked_payload());
                    }
                }
            }

            let published = fs::read(&output).unwrap();
            let error = publish_overlay_new_with_policy(
                &base,
                &patch,
                &mut TextCodec::default(),
                &output,
                ResourceLimits::default(),
                SourceOperationPolicy::Source,
                &mut || Ok(()),
            )
            .unwrap_err();
            assert!(matches!(
                error,
                PublishOverlayError::Publication(AtomicRepackError::ExistingDestination)
            ));
            assert_eq!(fs::read(&output).unwrap(), published);
            assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 1);

            let cancelled = scratch.0.join("cancelled.cf");
            let error = publish_overlay_new_with_policy(
                &base,
                &patch,
                &mut TextCodec::default(),
                &cancelled,
                ResourceLimits::default(),
                SourceOperationPolicy::Source,
                &mut || {
                    if fs::read_dir(&scratch.0).unwrap().any(|entry| {
                        let entry = entry.unwrap();
                        entry.path() != output && entry.metadata().unwrap().len() > 0
                    }) {
                        Err(StorageBuildError::Interrupted(
                            "stop after temporary bytes".into(),
                        ))
                    } else {
                        Ok(())
                    }
                },
            )
            .unwrap_err();
            assert!(
                error.to_string().contains("stop after temporary bytes"),
                "{error}"
            );
            assert!(!cancelled.exists());
            assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 1);
        }
    }

    #[test]
    fn source_overlay_refuses_legacy_codec_and_checks_retained_copy_and_payload() {
        let base = generated_base(Revision::Format15, true);
        let patch = module_patch();
        let calls = Arc::new(AtomicUsize::new(0));
        let mut legacy = TestCodec {
            calls: Arc::clone(&calls),
        };
        let error = apply_overlay_with_policy(
            base.image(),
            &patch,
            &mut legacy,
            ResourceLimits::default(),
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap_err();
        assert!(
            matches!(&error, OverlayError::NeedsBaseCodec { message, .. } if message.contains("does not implement the Source operation policy"))
        );
        assert_eq!(calls.load(Ordering::Relaxed), 0);

        let compiled = StoragePatch::new(vec![StoragePatchEntry::new(
            target(MODULE_KEY),
            StoragePatchOutcome::compiled(raw_deflate(EDITED_MODULE)).unwrap(),
        )])
        .unwrap();
        let error = apply_overlay_with_policy(
            base.image(),
            &compiled,
            &mut legacy,
            ResourceLimits::default(),
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap_err();
        assert!(
            matches!(error, OverlayError::VersionsCodec { message } if message.contains("does not implement the Source operation policy"))
        );
        assert_eq!(calls.load(Ordering::Relaxed), 0);

        let mut codec = TextCodec::default();
        let mut checks = 0;
        let digest = base.image().sha256();
        let error = apply_overlay_with_policy(
            base.image(),
            &patch,
            &mut codec,
            ResourceLimits::default(),
            SourceOperationPolicy::Source,
            &mut || {
                checks += 1;
                if checks == 100 {
                    Err(StorageBuildError::Interrupted(
                        "stop copying retained image".into(),
                    ))
                } else {
                    Ok(())
                }
            },
        )
        .unwrap_err();
        assert!(
            matches!(error, OverlayError::Storage(StorageBuildError::Interrupted(ref reason)) if reason == "stop copying retained image")
        );
        assert_eq!(codec.source_calls, 0);
        assert_eq!(base.image().sha256(), digest);

        let invalid = StoragePatch::new(vec![StoragePatchEntry::new(
            target(MODULE_KEY),
            StoragePatchOutcome::compiled(b"invalid deflate stream".to_vec()).unwrap(),
        )])
        .unwrap();
        let error = apply_overlay_with_policy(
            base.image(),
            &invalid,
            &mut codec,
            ResourceLimits::default(),
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap_err();
        assert!(matches!(error, OverlayError::PayloadDecode { .. }));
        assert_eq!(codec.source_calls, 0);
        assert_eq!(base.image().sha256(), digest);
    }

    #[test]
    fn source_overlay_never_loses_typed_codec_interruptions() {
        struct InterruptCodec;
        impl OverlayCodec for InterruptCodec {
            fn resolve_needs_base(
                &mut self,
                _: &StoragePatchTarget,
                _: &StorageKey,
                _: &StorageEntry,
            ) -> Result<Vec<u8>, String> {
                unreachable!("legacy codec may not run")
            }
            fn update_versions(
                &mut self,
                _: &StorageEntry,
                _: &[String],
            ) -> Result<Vec<u8>, String> {
                unreachable!("legacy codec may not run")
            }
            fn resolve_needs_base_with_policy(
                &mut self,
                _: &StoragePatchTarget,
                _: &StorageKey,
                _: &StorageEntry,
                _: SourceOperationPolicy,
                _: &mut dyn FnMut() -> Result<(), StorageBuildError>,
            ) -> Result<Vec<u8>, OverlayCodecError> {
                Err(StorageBuildError::Interrupted("stop inside Source codec".into()).into())
            }
        }
        let base = StorageImage::new(vec![
            storage_entry(MODULE_KEY, BASE_MODULE),
            storage_entry("versions", BASE_VERSIONS),
        ])
        .unwrap();
        let error = apply_overlay_with_policy(
            &base,
            &module_patch(),
            &mut InterruptCodec,
            ResourceLimits::default(),
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap_err();
        assert!(
            matches!(error, OverlayError::Storage(StorageBuildError::Interrupted(ref reason)) if reason == "stop inside Source codec")
        );
    }

    #[test]
    fn source_and_bounded_small_overlay_have_identical_reports_and_wire_bytes() {
        for revision in [Revision::Format15, Revision::Format16] {
            let base = generated_base(revision, false);
            let patch = module_patch();
            let scratch = Scratch::new();
            let bounded = scratch.0.join("bounded.cf");
            let source = scratch.0.join("source.cf");
            let old = publish_overlay_new(
                &base,
                &patch,
                &mut TextCodec::default(),
                &bounded,
                ResourceLimits::default(),
            )
            .unwrap();
            let new = publish_overlay_new_with_policy(
                &base,
                &patch,
                &mut TextCodec::default(),
                &source,
                ResourceLimits::default(),
                SourceOperationPolicy::Source,
                &mut || Ok(()),
            )
            .unwrap();
            assert_eq!(old.overlay, new.overlay);
            assert_eq!(fs::read(bounded).unwrap(), fs::read(source).unwrap());
        }
    }

    #[test]
    fn source_compiled_extension_overlay_preserves_absent_versions_without_codec() {
        struct ExtensionCodec;
        impl OverlayCodec for ExtensionCodec {
            fn resolve_needs_base(
                &mut self,
                _: &StoragePatchTarget,
                _: &StorageKey,
                _: &StorageEntry,
            ) -> Result<Vec<u8>, String> {
                unreachable!("compiled patch does not require a codec")
            }
            fn update_versions(
                &mut self,
                _: &StorageEntry,
                _: &[String],
            ) -> Result<Vec<u8>, String> {
                unreachable!("extension does not have versions")
            }
            fn requires_versions(&self) -> bool {
                false
            }
        }
        let base = StorageImage::new(vec![
            storage_entry("configinfo", b"extension manifest"),
            storage_entry("module", b"old text"),
        ])
        .unwrap();
        let patch = StoragePatch::new(vec![StoragePatchEntry::new(
            target("module"),
            StoragePatchOutcome::compiled(b"new text".to_vec()).unwrap(),
        )])
        .unwrap();
        let (old, old_report) = apply_overlay(
            &base,
            &patch,
            &mut ExtensionCodec,
            ResourceLimits::default(),
        )
        .unwrap();
        let (new, new_report) = apply_overlay_with_policy(
            &base,
            &patch,
            &mut ExtensionCodec,
            ResourceLimits::default(),
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(old, new);
        assert_eq!(old_report, new_report);
        assert!(!new_report.versions_updated);
        assert_eq!(new.entries()[0], base.entries()[0]);
    }

    #[test]
    fn explicit_versions_target_and_automatic_update_count_one_physical_entry() {
        struct VersionCodec;
        impl OverlayCodec for VersionCodec {
            fn resolve_needs_base(
                &mut self,
                _: &StoragePatchTarget,
                _: &StorageKey,
                _: &StorageEntry,
            ) -> Result<Vec<u8>, String> {
                unreachable!("compiled patch")
            }
            fn update_versions(
                &mut self,
                base: &StorageEntry,
                keys: &[String],
            ) -> Result<Vec<u8>, String> {
                assert_eq!(base.packed_payload(), b"explicit version edit");
                assert_eq!(keys, ["module"]);
                Ok(b"automatic version edit".to_vec())
            }
            fn update_versions_with_policy(
                &mut self,
                base: &StorageEntry,
                keys: &[String],
                _: SourceOperationPolicy,
                check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
            ) -> Result<Vec<u8>, OverlayCodecError> {
                check()?;
                self.update_versions(base, keys).map_err(Into::into)
            }
        }
        let base = StorageImage::new(vec![
            storage_entry("module", b"old module"),
            storage_entry("versions", b"old versions"),
            storage_entry("untouched", b"retained"),
        ])
        .unwrap();
        let patch = StoragePatch::new(vec![
            StoragePatchEntry::new(
                target("module"),
                StoragePatchOutcome::compiled(b"new module".to_vec()).unwrap(),
            ),
            StoragePatchEntry::new(
                target("versions"),
                StoragePatchOutcome::compiled(b"explicit version edit".to_vec()).unwrap(),
            ),
        ])
        .unwrap();
        let (old, old_report) =
            apply_overlay(&base, &patch, &mut VersionCodec, ResourceLimits::default()).unwrap();
        let (new, new_report) = apply_overlay_with_policy(
            &base,
            &patch,
            &mut VersionCodec,
            ResourceLimits::default(),
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(old, new);
        assert_eq!(old_report, new_report);
        assert_eq!(new_report.changes.len(), 3);
        assert_eq!(new_report.preserved_entries, 1);
        assert_eq!(new.entries()[1].packed_payload(), b"automatic version edit");
    }

    fn storage_entry(key: &str, bytes: &[u8]) -> StorageEntry {
        StorageEntry::new(
            StorageName::new(key).unwrap(),
            StorageKey::new(key).unwrap(),
            MultipartIdentity::single(),
            OpaqueStorageMetadata::empty(),
            StoragePayloads::new(bytes.to_vec(), bytes.to_vec()).unwrap(),
            CompressionKind::stored(),
            StorageOrigin::new(
                StorageProfileId::parse("storage:overlay-test").unwrap(),
                StorageProvenance::new("clean-room overlay fixture").unwrap(),
            ),
        )
        .unwrap()
    }

    fn target(key: &str) -> StoragePatchTarget {
        StoragePatchTarget::new(
            StorageKey::new(key).unwrap(),
            MultipartIdentity::single(),
            StorageProvenance::new(&format!("source/{key}")).unwrap(),
        )
    }

    struct TestCodec {
        calls: Arc<AtomicUsize>,
    }

    impl OverlayCodec for TestCodec {
        fn resolve_needs_base(
            &mut self,
            _target: &StoragePatchTarget,
            _required: &StorageKey,
            base: &StorageEntry,
        ) -> Result<Vec<u8>, String> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            let mut bytes = base.packed_payload().to_vec();
            bytes.extend_from_slice(b"+xml");
            Ok(bytes)
        }

        fn update_versions(
            &mut self,
            base: &StorageEntry,
            changed_keys: &[String],
        ) -> Result<Vec<u8>, String> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            let mut bytes = base.packed_payload().to_vec();
            bytes.extend_from_slice(changed_keys.join(",").as_bytes());
            Ok(bytes)
        }
    }

    #[test]
    fn replaces_compiled_and_base_dependent_entries_and_preserves_order() {
        let base = StorageImage::new(vec![
            storage_entry("unknown", b"opaque"),
            storage_entry("module.0", b"old-module"),
            storage_entry("metadata.0", b"old-metadata"),
            storage_entry("versions", b"old-versions:"),
        ])
        .unwrap();
        let patch = StoragePatch::new(vec![
            StoragePatchEntry::new(
                target("module.0"),
                StoragePatchOutcome::compiled(b"new-module".to_vec()).unwrap(),
            ),
            StoragePatchEntry::new(
                target("metadata.0"),
                StoragePatchOutcome::needs_base(
                    StorageKey::new("metadata.0").unwrap(),
                    "metadata XML needs its base row",
                )
                .unwrap(),
            ),
        ])
        .unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let mut codec = TestCodec {
            calls: Arc::clone(&calls),
        };

        let (image, report) =
            apply_overlay(&base, &patch, &mut codec, ResourceLimits::default()).unwrap();

        assert_eq!(calls.load(Ordering::Relaxed), 2);
        assert_eq!(image.entries()[0], base.entries()[0]);
        assert_eq!(image.entries()[1].packed_payload(), b"new-module");
        assert_eq!(image.entries()[2].packed_payload(), b"old-metadata+xml");
        assert_eq!(
            image.entries()[3].packed_payload(),
            b"old-versions:metadata.0,module.0"
        );
        assert_eq!(report.preserved_entries, 1);
        assert!(report.versions_updated);
        assert_eq!(
            report
                .changes
                .iter()
                .map(|entry| entry.source)
                .collect::<Vec<_>>(),
            [
                OverlayChangeSource::Compiled,
                OverlayChangeSource::NeedsBase,
                OverlayChangeSource::Versions,
            ]
        );
    }

    #[test]
    fn unsupported_blocks_every_codec_before_materialization() {
        let base = StorageImage::new(vec![
            storage_entry("asset", b"old"),
            storage_entry("versions", b"versions"),
        ])
        .unwrap();
        let patch = StoragePatch::new(vec![StoragePatchEntry::new(
            target("asset"),
            StoragePatchOutcome::unsupported("codec is unavailable").unwrap(),
        )])
        .unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let mut codec = TestCodec {
            calls: Arc::clone(&calls),
        };

        let error =
            apply_overlay(&base, &patch, &mut codec, ResourceLimits::default()).unwrap_err();

        assert!(matches!(error, OverlayError::Preflight(_)));
        let source_error = apply_overlay_with_policy(
            &base,
            &patch,
            &mut codec,
            ResourceLimits::default(),
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap_err();
        assert_eq!(
            source_error.preflight().unwrap().blockers(),
            error.preflight().unwrap().blockers()
        );
        assert_eq!(calls.load(Ordering::Relaxed), 0);
        assert_eq!(base.entries()[0].packed_payload(), b"old");
    }
}
