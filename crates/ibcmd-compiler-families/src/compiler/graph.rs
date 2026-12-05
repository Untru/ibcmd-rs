//! Native storage inventory projected from bootstrap identities.

use ibcmd_core::source_policy::SourceOperationPolicy;
use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::fmt::{self, Display, Formatter};

use ibcmd_core::artifact::ProfileId;
use ibcmd_core::identity::ObjectUuid;
use ibcmd_core::storage::{
    MAX_STORAGE_PATCH_ENTRIES, StorageBuildError, StorageKey, StoragePatch, StoragePatchOutcome,
};

use super::artifact::{ArtifactScope, PackageIntent};
use super::identity::{BootstrapIdentities, copy_text, uuid_text};

/// Maximum accepted byte length of a native object-entry suffix.
pub const MAX_STORAGE_SUFFIX_BYTES: usize = 16;

/// A proven service entry in the configuration storage inventory.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum SpecialEntryKind {
    /// Entry that points to the Configuration metadata body.
    Root,
    /// Entry that selects the native container compatibility layout.
    Version,
    /// Complete FileName-to-generation UUID map.
    Versions,
    /// Extension packed payload digest index and main pointer.
    ConfigInfo,
    /// External used object/type dependency mapping.
    CopyInfo,
}

impl SpecialEntryKind {
    /// Returns the exact reserved native storage key.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Root => "root",
            Self::Version => "version",
            Self::Versions => "versions",
            Self::ConfigInfo => "configinfo",
            Self::CopyInfo => "copyinfo",
        }
    }
}

/// A validated suffix such as `.0`, `.a`, `.10`, or `.1c`.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct StorageSuffix(String);

impl StorageSuffix {
    /// Validates an exact lower-hex native suffix.
    pub fn new(value: &str) -> Result<Self, BootstrapGraphError> {
        if !valid_suffix(value) {
            return Err(BootstrapGraphError::InvalidSuffix(value.to_owned()));
        }
        Ok(Self(value.into()))
    }

    /// Retains the same native suffix grammar under checked Source allocation.
    pub fn new_with_policy(
        value: &str,
        policy: SourceOperationPolicy,
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<Self, BootstrapGraphError> {
        if policy == SourceOperationPolicy::Bounded {
            return Self::new(value);
        }
        check()?;
        if !valid_suffix(value) {
            return Err(BootstrapGraphError::InvalidSuffix(copy_text(
                value, policy, check,
            )?));
        }
        Ok(Self(copy_text(value, policy, check)?))
    }
    pub fn try_clone_owned(
        &self,
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<Self, BootstrapGraphError> {
        Self::new_with_policy(self.as_str(), SourceOperationPolicy::Source, check)
    }

    /// Returns the exact suffix text including the leading dot.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn valid_suffix(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() >= 2
        && bytes.len() <= MAX_STORAGE_SUFFIX_BYTES
        && bytes[0] == b'.'
        && bytes[1..]
            .iter()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(byte))
}

/// Explicit physical entries emitted for one canonical object.
///
/// A route is independent from semantic ownership: most owned objects are
/// embedded, while evidenced families such as `Recalculation` own a separate
/// native row and therefore declare their own route.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ObjectStorageRoute {
    object_uuid: ObjectUuid,
    suffixes: Vec<StorageSuffix>,
}

impl ObjectStorageRoute {
    /// Validates a route with a separately selected resource policy.
    pub fn with_source_policy(
        object_uuid: ObjectUuid,
        mut suffixes: Vec<StorageSuffix>,
        policy: SourceOperationPolicy,
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<Self, BootstrapGraphError> {
        check()?;
        if policy == SourceOperationPolicy::Bounded && suffixes.len() > MAX_STORAGE_PATCH_ENTRIES {
            return Err(BootstrapGraphError::TooManySuffixes {
                object: object_uuid,
                maximum: MAX_STORAGE_PATCH_ENTRIES,
                actual: suffixes.len(),
            });
        }
        // Equal suffixes are errors, so their relative order is immaterial.
        suffixes.sort_unstable();
        for pair in suffixes.windows(2) {
            check()?;
            if pair[0] == pair[1] {
                return Err(BootstrapGraphError::DuplicateSuffix {
                    object: object_uuid,
                    suffix: pair[0].as_str().to_owned(),
                });
            }
        }
        Ok(Self {
            object_uuid,
            suffixes,
        })
    }

    /// Creates an input-order-independent route and rejects duplicate suffixes.
    pub fn new(
        object_uuid: ObjectUuid,
        suffixes: Vec<StorageSuffix>,
    ) -> Result<Self, BootstrapGraphError> {
        Self::with_source_policy(
            object_uuid,
            suffixes,
            SourceOperationPolicy::Bounded,
            &mut || Ok(()),
        )
    }

    /// Returns the routed object UUID.
    pub const fn object_uuid(&self) -> ObjectUuid {
        self.object_uuid
    }

    /// Returns extra suffixes in canonical lexical order.
    pub fn suffixes(&self) -> &[StorageSuffix] {
        &self.suffixes
    }
}

/// Semantic owner of one expected native storage key.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BootstrapStorageOwner {
    /// Reserved service entry.
    Special(SpecialEntryKind),
    /// Primary or suffixed entry owned by a canonical metadata object.
    Object {
        /// Owning metadata UUID.
        uuid: ObjectUuid,
        /// `None` for the primary metadata body, otherwise an exact suffix.
        suffix: Option<StorageSuffix>,
    },
}

/// One resolved entry in the exact bootstrap storage inventory.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BootstrapStorageIdentity {
    key: StorageKey,
    owner: BootstrapStorageOwner,
}

impl BootstrapStorageIdentity {
    /// Returns the exact native logical key.
    pub const fn key(&self) -> &StorageKey {
        &self.key
    }

    /// Returns the semantic contributor that owns the key.
    pub const fn owner(&self) -> &BootstrapStorageOwner {
        &self.owner
    }
}

/// Scope used while checking a compiled patch against the graph inventory.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InventoryScope {
    /// Every graph key including `versions` must be present.
    Complete,
    /// Every key except `versions` must be present.
    BeforeVersions,
    /// Only compiled metadata/assets, before artifact service composition.
    BeforeServices,
}

/// Failure to construct or verify a bootstrap storage graph.
#[derive(Debug)]
pub enum BootstrapGraphError {
    /// A legacy CF service compiler cannot consume another artifact scope.
    ArtifactScope,
    /// A suffix does not use the exact native lower-hex grammar.
    InvalidSuffix(String),
    /// One object route declares a suffix more than once.
    DuplicateSuffix { object: ObjectUuid, suffix: String },
    /// One route alone exceeds the complete neutral patch entry bound.
    TooManySuffixes {
        object: ObjectUuid,
        maximum: usize,
        actual: usize,
    },
    /// More than one route was supplied for an object.
    DuplicateRoute { object: ObjectUuid },
    /// A route names an object absent from the validated graph.
    UnknownRouteObject { object: ObjectUuid },
    /// A top-level canonical object has no explicit physical-row declaration.
    MissingObjectRoute { object: ObjectUuid },
    /// Two semantic contributors resolved to the same storage key.
    DuplicateStorageKey { key: String },
    /// The exact inventory exceeds the neutral patch entry bound.
    TooManyEntries { maximum: usize, actual: usize },
    /// A storage component rejected a derived key.
    Storage(StorageBuildError),
    /// The patch declares multipart entries, which the current versions layout
    /// does not model.
    MultipartUnsupported { key: String, part_count: u32 },
    /// The patch and graph inventory differ.
    InventoryMismatch {
        missing: Vec<String>,
        extra: Vec<String>,
    },
    /// An expected entry has no compiled payload.
    EntryBlocked { key: String },
    /// A required special-entry reference cannot be resolved.
    DanglingSpecialReference { key: String },
}

impl Display for BootstrapGraphError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::ArtifactScope => {
                formatter.write_str("ordinary CF graph/compiler requires Configuration scope")
            }
            Self::InvalidSuffix(value) => write!(
                formatter,
                "invalid bootstrap storage suffix `{value}`; expected dot plus lowercase hexadecimal digits"
            ),
            Self::DuplicateSuffix { object, suffix } => {
                write!(
                    formatter,
                    "object {object} declares duplicate suffix {suffix}"
                )
            }
            Self::TooManySuffixes {
                object,
                maximum,
                actual,
            } => write!(
                formatter,
                "object {object} declares {actual} suffixes, exceeding the {maximum}-entry patch bound"
            ),
            Self::DuplicateRoute { object } => {
                write!(formatter, "object {object} has multiple storage routes")
            }
            Self::UnknownRouteObject { object } => {
                write!(
                    formatter,
                    "storage route references unknown object {object}"
                )
            }
            Self::MissingObjectRoute { object } => {
                write!(formatter, "top-level object {object} has no storage route")
            }
            Self::DuplicateStorageKey { key } => {
                write!(
                    formatter,
                    "bootstrap contributors collide at storage key `{key}`"
                )
            }
            Self::TooManyEntries { maximum, actual } => write!(
                formatter,
                "bootstrap inventory exceeds {maximum} entries (actual {actual})"
            ),
            Self::Storage(source) => write!(formatter, "invalid bootstrap storage key: {source}"),
            Self::MultipartUnsupported { key, part_count } => write!(
                formatter,
                "bootstrap versions layout does not support {part_count}-part entry `{key}`"
            ),
            Self::InventoryMismatch { missing, extra } => write!(
                formatter,
                "bootstrap patch inventory mismatch: missing [{}], extra [{}]",
                missing.join(", "),
                extra.join(", ")
            ),
            Self::EntryBlocked { key } => {
                write!(formatter, "bootstrap entry `{key}` is not compiled")
            }
            Self::DanglingSpecialReference { key } => {
                write!(
                    formatter,
                    "bootstrap special entry references missing key `{key}`"
                )
            }
        }
    }
}

impl Error for BootstrapGraphError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Storage(source) => Some(source),
            _ => None,
        }
    }
}

impl From<StorageBuildError> for BootstrapGraphError {
    fn from(source: StorageBuildError) -> Self {
        Self::Storage(source)
    }
}

/// Deterministic native-entry inventory over a validated canonical graph.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BootstrapGraph {
    profile_id: ProfileId,
    configuration_uuid: ObjectUuid,
    scope: ArtifactScope,
    entries: Vec<BootstrapStorageIdentity>,
    generated_types: Vec<(ObjectUuid, ObjectUuid)>,
}

impl BootstrapGraph {
    pub const fn scope(&self) -> ArtifactScope {
        self.scope
    }
    pub fn require_configuration_scope(&self) -> Result<(), BootstrapGraphError> {
        if self.scope.intent() != PackageIntent::Configuration {
            return Err(BootstrapGraphError::ArtifactScope);
        }
        Ok(())
    }
    /// Returns the exact target profile used to resolve physical routes.
    pub const fn profile_id(&self) -> &ProfileId {
        &self.profile_id
    }

    /// Returns the Configuration metadata UUID referenced by `root`.
    pub const fn configuration_uuid(&self) -> ObjectUuid {
        self.configuration_uuid
    }

    /// Returns storage identities in exact lexical key order.
    pub fn entries(&self) -> &[BootstrapStorageIdentity] {
        &self.entries
    }

    /// Returns whether an exact logical key belongs to the inventory.
    pub fn contains_key(&self, key: &str) -> bool {
        self.entries
            .binary_search_by(|entry| entry.key.as_str().cmp(key))
            .is_ok()
    }

    /// Returns the canonical key sequence used by the `versions` compiler.
    pub fn inventory_keys(&self) -> impl ExactSizeIterator<Item = &StorageKey> {
        self.entries.iter().map(BootstrapStorageIdentity::key)
    }

    /// Resolves the exact unsuffixed physical row owned by a top-level object.
    ///
    /// Family compilers use this lookup instead of reconstructing storage keys
    /// from UUID text, so their targets cannot drift from the validated graph.
    pub fn primary_object_entry(&self, uuid: ObjectUuid) -> Option<&BootstrapStorageIdentity> {
        let physical_uuid = if uuid == self.scope.root_uuid() {
            self.scope.main_uuid()
        } else {
            uuid
        };
        let key = uuid_text(physical_uuid);
        let index = self
            .entries
            .binary_search_by(|entry| entry.key.as_str().cmp(key.as_str()))
            .ok()?;
        let entry = &self.entries[index];
        matches!(entry.owner(), BootstrapStorageOwner::Object { uuid: owner, suffix: None } if *owner == uuid).then_some(entry)
    }

    /// Resolves one exact suffixed physical row owned by a top-level object.
    ///
    /// Source-asset compilers must use this lookup instead of constructing a
    /// UUID-plus-suffix key. This keeps their targets inside the validated,
    /// profile-selected inventory.
    pub fn object_entry(
        &self,
        uuid: ObjectUuid,
        suffix: &StorageSuffix,
    ) -> Option<&BootstrapStorageIdentity> {
        let primary = uuid_text(uuid);
        let index = self
            .entries
            .binary_search_by(|entry| {
                let key = entry.key.as_str();
                let prefix = key.get(..primary.as_str().len()).unwrap_or(key);
                prefix.cmp(primary.as_str()).then_with(|| {
                    key.get(primary.as_str().len()..)
                        .unwrap_or("")
                        .cmp(suffix.as_str())
                })
            })
            .ok()?;
        let entry = &self.entries[index];
        matches!(entry.owner(), BootstrapStorageOwner::Object { uuid: owner, suffix: Some(owner_suffix) } if *owner == uuid && owner_suffix == suffix).then_some(entry)
    }

    /// Resolves a generated type to its owning canonical object.
    pub fn generated_type_owner(&self, uuid: ObjectUuid) -> Option<ObjectUuid> {
        self.generated_types
            .binary_search_by_key(&uuid, |(key, _)| *key)
            .ok()
            .map(|index| self.generated_types[index].1)
    }

    /// Verifies that all service references have exact storage targets.
    pub fn validate_special_references(&self) -> Result<(), BootstrapGraphError> {
        for key in std::iter::once(self.scope.main_uuid().to_string()).chain(
            special_entries(self.scope.intent())
                .iter()
                .map(|kind| kind.key().to_owned()),
        ) {
            if !self.contains_key(&key) {
                return Err(BootstrapGraphError::DanglingSpecialReference { key });
            }
        }
        Ok(())
    }

    /// Checks exact key coverage, single-part identity and compiled outcomes.
    pub fn validate_patch_inventory(
        &self,
        patch: &StoragePatch,
        scope: InventoryScope,
    ) -> Result<(), BootstrapGraphError> {
        self.validate_patch_inventory_checked(patch, scope, &mut || Ok(()))
    }

    /// Checks the same inventory with fallible indexes and caller cancellation.
    pub fn validate_patch_inventory_checked(
        &self,
        patch: &StoragePatch,
        scope: InventoryScope,
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<(), BootstrapGraphError> {
        check()?;
        let mut expected = HashSet::new();
        expected
            .try_reserve(self.entries.len())
            .map_err(|error| graph_allocation("bootstrap expected inventory", error))?;
        for entry in &self.entries {
            check()?;
            let included = match scope {
                InventoryScope::Complete => true,
                InventoryScope::BeforeVersions => {
                    entry.key.as_str() != SpecialEntryKind::Versions.key()
                }
                InventoryScope::BeforeServices => {
                    matches!(entry.owner(), BootstrapStorageOwner::Object { .. })
                }
            };
            if included {
                expected.insert(entry.key.as_str());
            }
        }
        let mut actual = HashSet::new();
        actual
            .try_reserve(patch.entries().len())
            .map_err(|error| graph_allocation("bootstrap actual inventory", error))?;
        for entry in patch.entries() {
            check()?;
            let target = entry.target();
            if target.multipart().part_count() != 1 {
                return Err(BootstrapGraphError::MultipartUnsupported {
                    key: target.key().try_clone_owned(check)?.into_string(),
                    part_count: target.multipart().part_count(),
                });
            }
            actual.insert(target.key().as_str());
        }
        if expected != actual {
            let copy_difference = |left: &HashSet<&str>,
                                   right: &HashSet<&str>,
                                   check: &mut dyn FnMut() -> Result<(), StorageBuildError>|
             -> Result<Vec<String>, BootstrapGraphError> {
                let mut keys = Vec::new();
                keys.try_reserve_exact(left.difference(right).count())
                    .map_err(|error| graph_allocation("bootstrap inventory differences", error))?;
                for key in left.difference(right) {
                    keys.push(
                        StorageKey::new_with_policy(key, SourceOperationPolicy::Source, check)?
                            .into_string(),
                    );
                }
                // Keys are unique; unstable sorting preserves the exact lexical diagnostic order.
                keys.sort_unstable();
                Ok(keys)
            };
            return Err(BootstrapGraphError::InventoryMismatch {
                missing: copy_difference(&expected, &actual, check)?,
                extra: copy_difference(&actual, &expected, check)?,
            });
        }
        for entry in patch.entries() {
            check()?;
            if !matches!(entry.outcome(), StoragePatchOutcome::Compiled(_)) {
                return Err(BootstrapGraphError::EntryBlocked {
                    key: entry.target().key().try_clone_owned(check)?.into_string(),
                });
            }
        }
        Ok(())
    }
}

/// Builds primary object entries, explicit suffixed entries and all three
/// reserved service entries. No suffix is inferred from an object family.
pub fn build_bootstrap_graph(
    identities: &BootstrapIdentities,
    profile_id: ProfileId,
    routes: Vec<ObjectStorageRoute>,
) -> Result<BootstrapGraph, BootstrapGraphError> {
    if identities.scope().intent() != PackageIntent::Configuration {
        return Err(BootstrapGraphError::ArtifactScope);
    }
    build_artifact_graph(identities, profile_id, routes)
}

/// Builds the same complete inventory with an explicit source-operation policy.
pub fn build_bootstrap_graph_with_policy(
    identities: &BootstrapIdentities,
    profile_id: ProfileId,
    routes: Vec<ObjectStorageRoute>,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<BootstrapGraph, BootstrapGraphError> {
    check()?;
    if identities.scope().intent() != PackageIntent::Configuration {
        return Err(BootstrapGraphError::ArtifactScope);
    }
    build_artifact_graph_with_policy(identities, profile_id, routes, policy, check)
}

fn special_entries(intent: PackageIntent) -> &'static [SpecialEntryKind] {
    match intent {
        PackageIntent::Configuration => &[
            SpecialEntryKind::Root,
            SpecialEntryKind::Version,
            SpecialEntryKind::Versions,
        ],
        PackageIntent::Extension => &[SpecialEntryKind::ConfigInfo],
        PackageIntent::ExternalDataProcessor | PackageIntent::ExternalReport => &[
            SpecialEntryKind::Root,
            SpecialEntryKind::Version,
            SpecialEntryKind::Versions,
            SpecialEntryKind::CopyInfo,
        ],
    }
}
/// Physical inventory for one explicitly selected package over the canonical IR.
pub fn build_artifact_graph(
    identities: &BootstrapIdentities,
    profile_id: ProfileId,
    routes: Vec<ObjectStorageRoute>,
) -> Result<BootstrapGraph, BootstrapGraphError> {
    build_artifact_graph_with_policy(
        identities,
        profile_id,
        routes,
        SourceOperationPolicy::Bounded,
        &mut || Ok(()),
    )
}

/// Source accounting preserves the exact artifact inventory and canonical order.
pub fn build_artifact_graph_with_policy(
    identities: &BootstrapIdentities,
    profile_id: ProfileId,
    routes: Vec<ObjectStorageRoute>,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<BootstrapGraph, BootstrapGraphError> {
    let mut routes_by_object = HashMap::new();
    for route in routes {
        check()?;
        identities
            .object(route.object_uuid)
            .ok_or(BootstrapGraphError::UnknownRouteObject {
                object: route.object_uuid,
            })?;
        if routes_by_object.contains_key(&route.object_uuid) {
            return Err(BootstrapGraphError::DuplicateRoute {
                object: route.object_uuid,
            });
        }
        routes_by_object
            .try_reserve(1)
            .map_err(|error| graph_allocation("bootstrap route index", error))?;
        routes_by_object.insert(route.object_uuid, route);
    }
    let mut entries = HashMap::<String, BootstrapStorageIdentity>::new();
    for &kind in special_entries(identities.scope().intent()) {
        insert_entry(
            &mut entries,
            copy_text(kind.key(), policy, check)?,
            BootstrapStorageOwner::Special(kind),
            policy,
            check,
        )?;
    }
    let mut generated_types = Vec::new();
    for object in identities.objects() {
        check()?;
        let uuid = object.uuid();
        let route = routes_by_object.get(&uuid);
        if object.owner().is_none() && route.is_none() {
            return Err(BootstrapGraphError::MissingObjectRoute { object: uuid });
        }
        if let Some(route) = route {
            insert_entry(
                &mut entries,
                formatted_key(
                    if uuid == identities.scope().root_uuid() {
                        identities.scope().main_uuid()
                    } else {
                        uuid
                    },
                    None,
                    policy,
                    check,
                )?,
                BootstrapStorageOwner::Object { uuid, suffix: None },
                policy,
                check,
            )?;
            for suffix in route.suffixes() {
                insert_entry(
                    &mut entries,
                    formatted_key(uuid, Some(suffix.as_str()), policy, check)?,
                    BootstrapStorageOwner::Object {
                        uuid,
                        suffix: Some(if policy == SourceOperationPolicy::Source {
                            suffix.try_clone_owned(check)?
                        } else {
                            suffix.clone()
                        }),
                    },
                    policy,
                    check,
                )?;
            }
        }
        generated_types
            .try_reserve(object.generated_types().len())
            .map_err(|error| graph_allocation("bootstrap generated type ownership", error))?;
        for generated_type in object.generated_types() {
            check()?;
            generated_types.push((generated_type.uuid(), uuid));
        }
    }
    let mut ordered = Vec::new();
    ordered
        .try_reserve_exact(entries.len())
        .map_err(|error| graph_allocation("bootstrap canonical inventory", error))?;
    ordered.extend(entries.into_values());
    // The index rejected equal keys before publication. Order matches BTreeMap.
    ordered.sort_unstable_by(|left, right| left.key.cmp(&right.key));
    // Validated BootstrapIdentities already prove unique generated UUID ownership.
    generated_types.sort_unstable_by_key(|(uuid, _)| *uuid);
    let graph = BootstrapGraph {
        profile_id,
        configuration_uuid: identities.configuration_uuid(),
        scope: identities.scope(),
        entries: ordered,
        generated_types,
    };
    graph.validate_special_references()?;
    check()?;
    Ok(graph)
}

fn formatted_key(
    uuid: ObjectUuid,
    suffix: Option<&str>,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<String, StorageBuildError> {
    if policy == SourceOperationPolicy::Bounded {
        return Ok(format!("{uuid}{}", suffix.unwrap_or("")));
    }
    check()?;
    let primary = uuid_text(uuid);
    let suffix = suffix.unwrap_or("");
    let count = primary
        .as_str()
        .len()
        .checked_add(suffix.len())
        .ok_or(StorageBuildError::RetainedByteCountOverflow)?;
    let mut key = String::new();
    key.try_reserve_exact(count)
        .map_err(|error| StorageBuildError::AllocationFailed {
            resource: "bootstrap physical key",
            reason: error.to_string(),
        })?;
    key.push_str(primary.as_str());
    key.push_str(suffix);
    check()?;
    Ok(key)
}

fn graph_allocation(
    resource: &'static str,
    error: std::collections::TryReserveError,
) -> BootstrapGraphError {
    StorageBuildError::AllocationFailed {
        resource,
        reason: error.to_string(),
    }
    .into()
}

fn insert_entry(
    entries: &mut HashMap<String, BootstrapStorageIdentity>,
    key: String,
    owner: BootstrapStorageOwner,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<(), BootstrapGraphError> {
    check()?;
    if entries.contains_key(&key) {
        return Err(BootstrapGraphError::DuplicateStorageKey { key });
    }
    let actual = entries
        .len()
        .checked_add(1)
        .ok_or(StorageBuildError::RetainedByteCountOverflow)?;
    if policy == SourceOperationPolicy::Bounded && actual > MAX_STORAGE_PATCH_ENTRIES {
        return Err(BootstrapGraphError::TooManyEntries {
            maximum: MAX_STORAGE_PATCH_ENTRIES,
            actual,
        });
    }
    let storage_key = StorageKey::new_with_policy(&key, policy, check)?;
    entries
        .try_reserve(1)
        .map_err(|error| graph_allocation("bootstrap storage key index", error))?;
    entries.insert(
        key,
        BootstrapStorageIdentity {
            key: storage_key,
            owner,
        },
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use ibcmd_core::artifact::ProfileId;
    use ibcmd_core::diagnostic::{ObjectPath, PathSegment, PropertyPath};
    use ibcmd_core::identity::LogicalIdentity;
    use ibcmd_core::model::{
        CanonicalConfiguration, CanonicalObject, CanonicalObjectParts, GeneratedType,
        GeneratedTypeKind, MetadataKind,
    };
    use ibcmd_core::provenance::{CanonicalAnchor, SourceProvenance};
    use ibcmd_core::storage::{
        MultipartIdentity, StoragePatchBuildError, StoragePatchEntry, StoragePatchTarget,
        StorageProvenance,
    };
    use ibcmd_core::validate::validate_configuration;

    use crate::compiler::identity::collect_bootstrap_identities;

    use super::*;

    fn uuid(value: u32) -> ObjectUuid {
        ObjectUuid::parse(&format!("00000000-0000-4000-8000-{value:012x}")).unwrap()
    }

    fn object(value: u32, kind: &str, owner: Option<u32>, generated: &[u32]) -> CanonicalObject {
        let path =
            ObjectPath::new(vec![PathSegment::name(&format!("item-{value}")).unwrap()]).unwrap();
        let provenance = SourceProvenance::new(
            ProfileId::parse("profile:test").unwrap(),
            CanonicalAnchor::new(path.clone(), PropertyPath::root()),
        );
        let mut parts = CanonicalObjectParts::new(
            LogicalIdentity::new(uuid(value), path),
            MetadataKind::new(kind).unwrap(),
            provenance,
        );
        parts.owner = owner.map(uuid);
        parts.generated_types = generated
            .iter()
            .map(|value| GeneratedType::new(uuid(*value), GeneratedTypeKind::new("type").unwrap()))
            .collect();
        CanonicalObject::new(parts).unwrap()
    }

    fn identities() -> BootstrapIdentities {
        let configuration = CanonicalConfiguration::new(vec![
            object(2, "Catalog", None, &[102]),
            object(3, "Attribute", Some(2), &[103]),
            object(1, "Configuration", None, &[]),
        ])
        .unwrap();
        let validated = validate_configuration(&configuration).unwrap();
        collect_bootstrap_identities(&validated).unwrap()
    }

    fn graph(catalog_suffixes: Vec<StorageSuffix>) -> BootstrapGraph {
        build_bootstrap_graph(
            &identities(),
            ProfileId::parse("platform-test").unwrap(),
            vec![
                ObjectStorageRoute::new(uuid(1), Vec::new()).unwrap(),
                ObjectStorageRoute::new(uuid(2), catalog_suffixes).unwrap(),
            ],
        )
        .unwrap()
    }

    fn compiled(key: &str) -> Result<StoragePatchEntry, StoragePatchBuildError> {
        Ok(StoragePatchEntry::new(
            StoragePatchTarget::new(
                StorageKey::new(key)?,
                MultipartIdentity::single(),
                StorageProvenance::new("fixture:bootstrap-graph")?,
            ),
            StoragePatchOutcome::compiled(key.as_bytes().to_vec())?,
        ))
    }

    #[test]
    fn review_external_primary_alias_preserves_contained_owner_for_both_policies() {
        use super::super::identity::collect_artifact_identities;
        use ibcmd_xml::{XmlReader, metadata::inspect_package_identity};
        for (kind, internal, class) in [
            (
                "ExternalDataProcessor",
                "DataProcessor",
                ibcmd_schema::external_artifact::ExternalArtifactKind::DataProcessor.class_id(),
            ),
            (
                "ExternalReport",
                "Report",
                ibcmd_schema::external_artifact::ExternalArtifactKind::Report.class_id(),
            ),
        ] {
            let xml = format!(
                r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:x="http://v8.1c.ru/8.3/xcf/readable" version="2.20"><{kind} uuid="{}"><InternalInfo><x:ContainedObject><x:ClassId>{class}</x:ClassId><x:ObjectId>{}</x:ObjectId></x:ContainedObject></InternalInfo><Properties><Name>Own</Name></Properties></{kind}></MetaDataObject>"#,
                uuid(10),
                uuid(1)
            );
            let scope = ArtifactScope::from_source_identity(
                inspect_package_identity(&XmlReader::from_slice(xml.as_bytes()).unwrap())
                    .unwrap()
                    .unwrap(),
            )
            .unwrap();
            let model = CanonicalConfiguration::new(vec![
                object(1, internal, None, &[101]),
                object(2, "Form", Some(1), &[]),
            ])
            .unwrap();
            let validated = validate_configuration(&model).unwrap();
            let identities = collect_artifact_identities(&validated, scope).unwrap();
            for policy in [
                SourceOperationPolicy::Bounded,
                SourceOperationPolicy::Source,
            ] {
                let graph = build_artifact_graph_with_policy(
                    &identities,
                    ProfileId::parse("platform-test").unwrap(),
                    vec![
                        ObjectStorageRoute::new(uuid(1), vec![StorageSuffix::new(".0").unwrap()])
                            .unwrap(),
                        ObjectStorageRoute::new(uuid(2), Vec::new()).unwrap(),
                    ],
                    policy,
                    &mut || Ok(()),
                )
                .unwrap();
                let primary = graph
                    .primary_object_entry(uuid(1))
                    .expect("contained root must resolve its physical main alias");
                assert_eq!(primary.key().as_str(), uuid(10).to_string());
                assert!(
                    matches!(primary.owner(), BootstrapStorageOwner::Object { uuid: owner, suffix: None } if *owner == uuid(1))
                );
                assert!(graph.primary_object_entry(uuid(10)).is_none());
                assert_eq!(
                    graph.primary_object_entry(uuid(2)).unwrap().key().as_str(),
                    uuid(2).to_string()
                );
                assert!(
                    graph
                        .object_entry(uuid(1), &StorageSuffix::new(".0").unwrap())
                        .is_some()
                );
            }
        }
    }

    #[test]
    fn source_policy_suffix_list_crosses_the_neutral_count_quota() {
        let suffixes = (0..262_145)
            .map(|index| StorageSuffix::new(&format!(".{index:x}")).unwrap())
            .collect();
        let route = ObjectStorageRoute::with_source_policy(
            uuid(2),
            suffixes,
            ibcmd_core::source_policy::SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(route.suffixes().len(), 262_145);
    }

    #[test]
    fn source_policy_graph_covers_many_supported_common_module_routes() {
        let mut objects = vec![object(1, "Configuration", None, &[])];
        let mut routes = vec![ObjectStorageRoute::new(uuid(1), Vec::new()).unwrap()];
        for index in 2..=131_073 {
            objects.push(object(index, "CommonModule", None, &[]));
            routes.push(
                ObjectStorageRoute::new(uuid(index), vec![StorageSuffix::new(".0").unwrap()])
                    .unwrap(),
            );
        }
        let configuration = CanonicalConfiguration::new_with_policy(
            objects,
            ibcmd_core::source_policy::SourceOperationPolicy::Source,
        )
        .unwrap();
        let validated = validate_configuration(&configuration).unwrap();
        let identities = collect_bootstrap_identities(&validated).unwrap();
        let graph = build_bootstrap_graph_with_policy(
            &identities,
            ProfileId::parse("platform-test").unwrap(),
            routes,
            ibcmd_core::source_policy::SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(graph.inventory_keys().count(), 262_148);
        let keys = graph
            .inventory_keys()
            .map(StorageKey::as_str)
            .collect::<Vec<_>>();
        let mut expected = vec![
            uuid(1).to_string(),
            "root".into(),
            "version".into(),
            "versions".into(),
        ];
        for index in 2..=131_073 {
            expected.push(uuid(index).to_string());
            expected.push(format!("{}.0", uuid(index)));
            let primary = graph.primary_object_entry(uuid(index)).unwrap();
            assert_eq!(primary.key().as_str(), uuid(index).to_string());
            assert!(
                matches!(primary.owner(), BootstrapStorageOwner::Object { uuid: owner, suffix: None } if *owner == uuid(index))
            );
            let suffixed = graph
                .object_entry(uuid(index), &StorageSuffix::new(".0").unwrap())
                .unwrap();
            assert_eq!(suffixed.key().as_str(), format!("{}.0", uuid(index)));
        }
        expected.sort_unstable();
        assert_eq!(keys, expected);
        assert!(graph.primary_object_entry(uuid(131_074)).is_none());
        assert!(
            graph
                .object_entry(uuid(2), &StorageSuffix::new(".1").unwrap())
                .is_none()
        );
        graph.validate_special_references().unwrap();
    }

    #[test]
    fn graph_inventory_is_key_sorted_and_contains_special_references() {
        let graph = graph(vec![
            StorageSuffix::new(".a").unwrap(),
            StorageSuffix::new(".0").unwrap(),
        ]);
        let keys = graph
            .inventory_keys()
            .map(StorageKey::as_str)
            .collect::<Vec<_>>();

        let mut sorted = keys.clone();
        sorted.sort_unstable();
        assert_eq!(keys, sorted);
        assert!(graph.contains_key(&uuid(1).to_string()));
        assert_eq!(graph.profile_id().as_str(), "platform-test");
        assert!(graph.contains_key(&format!("{}.0", uuid(2))));
        assert!(!graph.contains_key(&uuid(3).to_string()));
        assert_eq!(graph.generated_type_owner(uuid(102)), Some(uuid(2)));
        assert_eq!(graph.generated_type_owner(uuid(103)), Some(uuid(3)));
        graph.validate_special_references().unwrap();
    }

    #[test]
    fn route_order_does_not_change_inventory() {
        assert_eq!(
            graph(vec![
                StorageSuffix::new(".a").unwrap(),
                StorageSuffix::new(".0").unwrap(),
            ]),
            graph(vec![
                StorageSuffix::new(".0").unwrap(),
                StorageSuffix::new(".a").unwrap(),
            ])
        );
    }

    #[test]
    fn suffix_and_route_ambiguity_fail_closed() {
        assert!(StorageSuffix::new("0").is_err());
        assert!(StorageSuffix::new(".A").is_err());
        assert!(matches!(
            ObjectStorageRoute::new(
                uuid(2),
                vec![
                    StorageSuffix::new(".0").unwrap(),
                    StorageSuffix::new(".0").unwrap()
                ]
            ),
            Err(BootstrapGraphError::DuplicateSuffix { .. })
        ));
        let unknown = ObjectStorageRoute::new(uuid(9), vec![]).unwrap();
        assert!(matches!(
            build_bootstrap_graph(
                &identities(),
                ProfileId::parse("platform-test").unwrap(),
                vec![unknown],
            ),
            Err(BootstrapGraphError::UnknownRouteObject { object }) if object == uuid(9)
        ));
        let independently_stored_child = build_bootstrap_graph(
            &identities(),
            ProfileId::parse("platform-test").unwrap(),
            vec![
                ObjectStorageRoute::new(uuid(1), Vec::new()).unwrap(),
                ObjectStorageRoute::new(uuid(2), Vec::new()).unwrap(),
                ObjectStorageRoute::new(uuid(3), Vec::new()).unwrap(),
            ],
        )
        .unwrap();
        assert!(independently_stored_child.contains_key(&uuid(3).to_string()));
        assert!(
            independently_stored_child
                .primary_object_entry(uuid(3))
                .is_some()
        );
        assert!(matches!(
            build_bootstrap_graph(
                &identities(),
                ProfileId::parse("platform-test").unwrap(),
                vec![ObjectStorageRoute::new(uuid(1), Vec::new()).unwrap()],
            ),
            Err(BootstrapGraphError::MissingObjectRoute { object }) if object == uuid(2)
        ));
    }

    #[test]
    fn patch_inventory_requires_exact_compiled_single_part_coverage() {
        let graph = graph(Vec::new());
        let before_keys = graph
            .inventory_keys()
            .filter(|key| key.as_str() != "versions")
            .map(StorageKey::as_str)
            .collect::<Vec<_>>();
        let patch = StoragePatch::new(
            before_keys
                .iter()
                .map(|key| compiled(key).unwrap())
                .collect(),
        )
        .unwrap();
        graph
            .validate_patch_inventory(&patch, InventoryScope::BeforeVersions)
            .unwrap();
        assert!(matches!(
            graph.validate_patch_inventory(&patch, InventoryScope::Complete),
            Err(BootstrapGraphError::InventoryMismatch { .. })
        ));

        let mut blocked = patch.into_entries();
        let key = before_keys[0];
        blocked[0] = StoragePatchEntry::new(
            StoragePatchTarget::new(
                StorageKey::new(key).unwrap(),
                MultipartIdentity::single(),
                StorageProvenance::new("fixture:bootstrap-graph").unwrap(),
            ),
            StoragePatchOutcome::unsupported("fixture blocker").unwrap(),
        );
        let blocked = StoragePatch::new(blocked).unwrap();
        assert!(matches!(
            graph.validate_patch_inventory(&blocked, InventoryScope::BeforeVersions),
            Err(BootstrapGraphError::EntryBlocked { .. })
        ));
    }
}
