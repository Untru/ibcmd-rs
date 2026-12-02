//! Bootstrap identities projected from the validated canonical graph.
//!
//! This module deliberately reuses `ibcmd-core` UUIDs, generated types and
//! validation proof. It does not introduce a second semantic graph.

use std::error::Error;
use std::fmt::{self, Display, Formatter, Write as _};

use ibcmd_core::identity::ObjectUuid;
use ibcmd_core::model::{CanonicalObject, GeneratedType, MetadataKind};
use ibcmd_core::source_policy::SourceOperationPolicy;
use ibcmd_core::storage::StorageBuildError;
use ibcmd_core::validate::ValidatedConfiguration;
use sha2::{Digest, Sha256};

use super::artifact::{ArtifactScope, PackageIntent};

/// Failure to project storage identities from an encode-ready model.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BootstrapIdentityError {
    /// Source operation allocation or cancellation failure.
    Storage(StorageBuildError),
    /// Selected package identities do not match the validated graph.
    ArtifactScope(String),
    /// No canonical object identifies the configuration root.
    MissingConfiguration,
    /// More than one canonical object identifies itself as the configuration.
    MultipleConfigurations {
        /// UUID of the first configuration object.
        first: ObjectUuid,
        /// UUID of the conflicting configuration object.
        duplicate: ObjectUuid,
    },
    /// The nil UUID cannot name a native metadata entry.
    NilObjectUuid {
        /// Declared object kind.
        kind: String,
    },
    /// The nil UUID cannot participate in the generated-type namespace.
    NilGeneratedTypeUuid {
        /// UUID of the owning canonical object.
        owner: ObjectUuid,
        /// Open generated-type role.
        kind: String,
    },
}

impl Display for BootstrapIdentityError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Storage(error) => Display::fmt(error, formatter),
            Self::ArtifactScope(reason) => write!(formatter, "invalid artifact scope: {reason}"),
            Self::MissingConfiguration => {
                formatter.write_str("bootstrap graph has no Configuration object")
            }
            Self::MultipleConfigurations { first, duplicate } => write!(
                formatter,
                "bootstrap graph has multiple Configuration objects: {first} and {duplicate}"
            ),
            Self::NilObjectUuid { kind } => {
                write!(formatter, "bootstrap {kind} object uses the nil UUID")
            }
            Self::NilGeneratedTypeUuid { owner, kind } => write!(
                formatter,
                "bootstrap generated type {kind} owned by {owner} uses the nil UUID"
            ),
        }
    }
}

impl Error for BootstrapIdentityError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Storage(error) => Some(error),
            _ => None,
        }
    }
}
impl From<StorageBuildError> for BootstrapIdentityError {
    fn from(error: StorageBuildError) -> Self {
        Self::Storage(error)
    }
}

/// A deterministic generation identity used by the native `versions` map.
///
/// This is intentionally distinct from [`ObjectUuid`]: a generation identifies
/// exact compiled bytes, not a metadata object in the canonical graph.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct GenerationUuid(ObjectUuid);

impl GenerationUuid {
    /// Returns the exact 16 UUID bytes.
    pub const fn as_bytes(&self) -> &[u8; 16] {
        self.0.as_bytes()
    }
}

impl Display for GenerationUuid {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, formatter)
    }
}

/// One canonical object and its generated-type identities.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BootstrapObjectIdentity {
    uuid: ObjectUuid,
    kind: MetadataKind,
    owner: Option<ObjectUuid>,
    generated_types: Vec<GeneratedType>,
    source_index: usize,
}

impl BootstrapObjectIdentity {
    /// Returns the exact metadata-object UUID.
    pub const fn uuid(&self) -> ObjectUuid {
        self.uuid
    }

    /// Returns the exact open metadata family.
    pub const fn kind(&self) -> &MetadataKind {
        &self.kind
    }

    /// Returns the owning object UUID, when one was declared.
    pub const fn owner(&self) -> Option<ObjectUuid> {
        self.owner
    }

    /// Returns generated types in canonical declaration order.
    pub fn generated_types(&self) -> &[GeneratedType] {
        &self.generated_types
    }

    /// Returns the object's index in the validated canonical configuration.
    pub const fn source_index(&self) -> usize {
        self.source_index
    }
}

/// Deterministic identity projection used by the bootstrap storage graph.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BootstrapIdentities {
    configuration_uuid: ObjectUuid,
    scope: ArtifactScope,
    objects: Vec<BootstrapObjectIdentity>,
}

impl BootstrapIdentities {
    pub const fn scope(&self) -> ArtifactScope {
        self.scope
    }
    /// Returns the single canonical Configuration UUID.
    pub const fn configuration_uuid(&self) -> ObjectUuid {
        self.configuration_uuid
    }

    /// Returns objects in UUID order, independent of source enumeration order.
    pub fn objects(&self) -> &[BootstrapObjectIdentity] {
        &self.objects
    }

    /// Looks up an object by exact UUID.
    pub fn object(&self, uuid: ObjectUuid) -> Option<&BootstrapObjectIdentity> {
        self.objects
            .binary_search_by_key(&uuid, BootstrapObjectIdentity::uuid)
            .ok()
            .map(|index| &self.objects[index])
    }

    /// Returns whether a generated type is present in the validated namespace.
    pub fn contains_generated_type(&self, uuid: ObjectUuid) -> bool {
        self.objects.iter().any(|object| {
            object
                .generated_types
                .iter()
                .any(|item| item.uuid() == uuid)
        })
    }

    /// Returns the complete generated-type count.
    pub fn generated_type_count(&self) -> usize {
        self.objects
            .iter()
            .map(|object| object.generated_types.len())
            .sum()
    }
}

/// Projects bootstrap identities from a graph that already passed core
/// duplicate, ownership, reference and cycle validation.
pub fn collect_bootstrap_identities(
    validated: &ValidatedConfiguration<'_>,
) -> Result<BootstrapIdentities, BootstrapIdentityError> {
    collect_bootstrap_identities_with_policy(validated, SourceOperationPolicy::Bounded, &mut || {
        Ok(())
    })
}

/// Projects the same identities using the explicitly selected operation policy.
pub fn collect_bootstrap_identities_with_policy(
    validated: &ValidatedConfiguration<'_>,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<BootstrapIdentities, BootstrapIdentityError> {
    check()?;
    let mut objects = identity_buffer(validated.configuration().objects().len(), policy)?;
    let mut configuration_uuid = None;

    for (source_index, object) in validated.configuration().objects().iter().enumerate() {
        check()?;
        let uuid = object.identity().uuid();
        if is_nil(uuid) {
            return Err(BootstrapIdentityError::NilObjectUuid {
                kind: copy_text(object.kind().as_str(), policy, check)?,
            });
        }
        if object.kind().as_str() == "Configuration"
            && let Some(first) = configuration_uuid.replace(uuid)
        {
            return Err(BootstrapIdentityError::MultipleConfigurations {
                first,
                duplicate: uuid,
            });
        }
        for generated_type in object.generated_types() {
            if is_nil(generated_type.uuid()) {
                return Err(BootstrapIdentityError::NilGeneratedTypeUuid {
                    owner: uuid,
                    kind: copy_text(generated_type.kind().as_str(), policy, check)?,
                });
            }
        }
        objects.push(project_object(object, source_index, policy, check)?);
    }

    let configuration_uuid =
        configuration_uuid.ok_or(BootstrapIdentityError::MissingConfiguration)?;
    sort_identities(&mut objects, policy);
    check()?;
    Ok(BootstrapIdentities {
        configuration_uuid,
        scope: ArtifactScope::configuration(configuration_uuid),
        objects,
    })
}

/// Explicit package root selection using the same already validated canonical IR.
pub fn collect_artifact_identities(
    validated: &ValidatedConfiguration<'_>,
    scope: ArtifactScope,
) -> Result<BootstrapIdentities, BootstrapIdentityError> {
    collect_artifact_identities_with_policy(
        validated,
        scope,
        SourceOperationPolicy::Bounded,
        &mut || Ok(()),
    )
}

/// Uses the same artifact admission with checked Source identity ownership.
pub fn collect_artifact_identities_with_policy(
    validated: &ValidatedConfiguration<'_>,
    scope: ArtifactScope,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<BootstrapIdentities, BootstrapIdentityError> {
    check()?;
    let invalid = |reason: String| BootstrapIdentityError::ArtifactScope(reason);
    if matches!(
        scope.intent(),
        PackageIntent::Configuration | PackageIntent::Extension
    ) {
        let mut identities = collect_bootstrap_identities_with_policy(validated, policy, check)?;
        if identities.configuration_uuid != scope.root_uuid() {
            return Err(invalid(
                "source root differs from canonical Configuration".into(),
            ));
        }
        let root = identities
            .object(scope.root_uuid())
            .expect("collector included selected root");
        if root.owner().is_some() {
            return Err(invalid("Configuration root has an owner".into()));
        }
        identities.scope = scope;
        return Ok(identities);
    }
    let configuration = validated.configuration();
    let root = configuration
        .objects()
        .iter()
        .find(|o| o.identity().uuid() == scope.root_uuid())
        .ok_or_else(|| invalid("contained object is absent from canonical graph".into()))?;
    if root.kind().as_str() != scope.root_kind() || root.owner().is_some() {
        return Err(invalid(
            "external contained root has a different kind/owner".into(),
        ));
    }
    let mut objects = identity_buffer(configuration.objects().len(), policy)?;
    for (source_index, object) in configuration.objects().iter().enumerate() {
        check()?;
        let uuid = object.identity().uuid();
        if is_nil(uuid) {
            return Err(BootstrapIdentityError::NilObjectUuid {
                kind: copy_text(object.kind().as_str(), policy, check)?,
            });
        }
        if scope.main_uuid() != scope.root_uuid()
            && (uuid == scope.main_uuid()
                || object
                    .generated_types()
                    .iter()
                    .any(|t| t.uuid() == scope.main_uuid()))
        {
            return Err(invalid(format!(
                "external main alias {} collides with canonical identity",
                scope.main_uuid()
            )));
        }
        // Core already proved acyclic ownership. Every retained object must be
        // selected root or owned transitively by it; context-only leaves cannot leak.
        let mut ancestor = object;
        while ancestor.identity().uuid() != scope.root_uuid() {
            check()?;
            let owner = ancestor.owner().ok_or_else(|| {
                invalid(format!(
                    "foreign top-level object {uuid} in external package"
                ))
            })?;
            ancestor = &configuration.objects()[validated
                .graph()
                .object_index_by_uuid(owner)
                .expect("core proved owner")];
        }
        for t in object.generated_types() {
            if is_nil(t.uuid()) {
                return Err(BootstrapIdentityError::NilGeneratedTypeUuid {
                    owner: uuid,
                    kind: copy_text(t.kind().as_str(), policy, check)?,
                });
            }
        }
        objects.push(project_object(object, source_index, policy, check)?);
    }
    sort_identities(&mut objects, policy);
    check()?;
    Ok(BootstrapIdentities {
        configuration_uuid: scope.root_uuid(),
        scope,
        objects,
    })
}

fn allocation(
    resource: &'static str,
    error: std::collections::TryReserveError,
) -> StorageBuildError {
    StorageBuildError::AllocationFailed {
        resource,
        reason: error.to_string(),
    }
}
fn identity_buffer(
    count: usize,
    policy: SourceOperationPolicy,
) -> Result<Vec<BootstrapObjectIdentity>, StorageBuildError> {
    if policy == SourceOperationPolicy::Bounded {
        return Ok(Vec::with_capacity(count));
    }
    let mut objects = Vec::new();
    objects
        .try_reserve_exact(count)
        .map_err(|error| allocation("bootstrap identity inventory", error))?;
    Ok(objects)
}
fn project_object(
    object: &CanonicalObject,
    source_index: usize,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<BootstrapObjectIdentity, StorageBuildError> {
    let (kind, generated_types) = if policy == SourceOperationPolicy::Bounded {
        (object.kind().clone(), object.generated_types().to_vec())
    } else {
        let kind = object.kind().try_clone_owned(check)?;
        let mut generated = Vec::new();
        generated
            .try_reserve_exact(object.generated_types().len())
            .map_err(|error| allocation("bootstrap generated identities", error))?;
        for item in object.generated_types() {
            check()?;
            generated.push(item.try_clone_owned(check)?);
        }
        (kind, generated)
    };
    Ok(BootstrapObjectIdentity {
        uuid: object.identity().uuid(),
        kind,
        owner: object.owner(),
        generated_types,
        source_index,
    })
}
fn sort_identities(objects: &mut [BootstrapObjectIdentity], policy: SourceOperationPolicy) {
    if policy == SourceOperationPolicy::Bounded {
        objects.sort_by_key(BootstrapObjectIdentity::uuid);
    }
    // Core validation proved unique UUIDs, so equal-key ordering is immaterial.
    else {
        objects.sort_unstable_by_key(BootstrapObjectIdentity::uuid);
    }
}
pub(crate) fn copy_text(
    value: &str,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<String, StorageBuildError> {
    if policy == SourceOperationPolicy::Bounded {
        return Ok(value.to_owned());
    }
    check()?;
    let mut owned = String::new();
    owned
        .try_reserve_exact(value.len())
        .map_err(|error| allocation("bootstrap identity text", error))?;
    for character in value.chars() {
        if owned.len().is_multiple_of(8192) {
            check()?;
        }
        owned.push(character);
    }
    check()?;
    Ok(owned)
}

/// Formats only the existing UUID Display into fixed canonical storage.
pub(crate) struct UuidText {
    bytes: [u8; 36],
    len: usize,
}
impl UuidText {
    fn new() -> Self {
        Self {
            bytes: [0; 36],
            len: 0,
        }
    }
    pub(crate) fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len]).expect("UUID Display emits ASCII")
    }
    fn push(&mut self, value: char) {
        self.write_char(value)
            .expect("canonical UUID fits its fixed display");
    }
}
impl fmt::Write for UuidText {
    fn write_str(&mut self, value: &str) -> fmt::Result {
        let end = self.len.checked_add(value.len()).ok_or(fmt::Error)?;
        let target = self.bytes.get_mut(self.len..end).ok_or(fmt::Error)?;
        target.copy_from_slice(value.as_bytes());
        self.len = end;
        Ok(())
    }
}
pub(crate) fn uuid_text(uuid: ObjectUuid) -> UuidText {
    let mut text = UuidText::new();
    write!(&mut text, "{uuid}").expect("canonical UUID fits its fixed display");
    text
}

fn is_nil(uuid: ObjectUuid) -> bool {
    uuid.as_bytes().iter().all(|byte| *byte == 0)
}

/// Derives an RFC 9562 UUIDv8 from domain-separated, length-prefixed fields.
///
/// UUIDv8 is used deliberately: generation identifiers are stable storage
/// identities, not vendor object UUIDs and not random UUIDv4 values.
pub fn derive_generation_uuid_v8(domain: &[u8], fields: &[&[u8]]) -> GenerationUuid {
    let mut hasher = Sha256::new();
    hasher.update(b"ibcmd-bootstrap-derived-uuid-v1\0");
    hash_field(&mut hasher, domain);
    for field in fields {
        hash_field(&mut hasher, field);
    }
    let digest = hasher.finalize();
    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x80;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;

    let mut text = UuidText::new();
    for (index, byte) in bytes.iter().enumerate() {
        if matches!(index, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        write!(&mut text, "{byte:02x}").expect("writing to String cannot fail");
    }
    GenerationUuid(ObjectUuid::parse(text.as_str()).expect("derived UUID text is canonical"))
}

fn hash_field(hasher: &mut Sha256, field: &[u8]) {
    let length = u64::try_from(field.len()).expect("slice length fits into u64");
    hasher.update(length.to_le_bytes());
    hasher.update(field);
}

#[cfg(test)]
mod tests {
    use ibcmd_core::artifact::ProfileId;
    use ibcmd_core::diagnostic::{ObjectPath, PathSegment, PropertyPath};
    use ibcmd_core::identity::LogicalIdentity;
    use ibcmd_core::model::{
        CanonicalConfiguration, CanonicalObject, CanonicalObjectParts, GeneratedTypeKind,
    };
    use ibcmd_core::provenance::{CanonicalAnchor, SourceProvenance};
    use ibcmd_core::validate::validate_configuration;

    use super::*;

    fn uuid(value: u32) -> ObjectUuid {
        ObjectUuid::parse(&format!("00000000-0000-4000-8000-{value:012x}")).unwrap()
    }

    fn object(value: u32, kind: &str, generated: &[u32]) -> CanonicalObject {
        let path =
            ObjectPath::new(vec![PathSegment::name(&format!("object-{value}")).unwrap()]).unwrap();
        let provenance = SourceProvenance::new(
            ProfileId::parse("profile:test").unwrap(),
            CanonicalAnchor::new(path.clone(), PropertyPath::root()),
        );
        let mut parts = CanonicalObjectParts::new(
            LogicalIdentity::new(uuid(value), path),
            MetadataKind::new(kind).unwrap(),
            provenance,
        );
        parts.generated_types = generated
            .iter()
            .map(|value| {
                GeneratedType::new(uuid(*value), GeneratedTypeKind::new("generated").unwrap())
            })
            .collect();
        CanonicalObject::new(parts).unwrap()
    }

    #[test]
    fn identity_projection_is_uuid_ordered_and_retains_source_indexes() {
        let configuration = CanonicalConfiguration::new(vec![
            object(3, "Catalog", &[103]),
            object(1, "Configuration", &[]),
            object(2, "Constant", &[102]),
        ])
        .unwrap();
        let validated = validate_configuration(&configuration).unwrap();
        let identities = collect_bootstrap_identities(&validated).unwrap();

        assert_eq!(identities.configuration_uuid(), uuid(1));
        assert_eq!(
            identities
                .objects()
                .iter()
                .map(BootstrapObjectIdentity::uuid)
                .collect::<Vec<_>>(),
            vec![uuid(1), uuid(2), uuid(3)]
        );
        assert_eq!(identities.object(uuid(3)).unwrap().source_index(), 0);
        assert!(identities.contains_generated_type(uuid(102)));
        assert_eq!(identities.generated_type_count(), 2);
    }

    #[test]
    fn identity_projection_requires_exactly_one_non_nil_configuration() {
        let missing = CanonicalConfiguration::new(vec![object(2, "Catalog", &[])]).unwrap();
        assert_eq!(
            collect_bootstrap_identities(&validate_configuration(&missing).unwrap()),
            Err(BootstrapIdentityError::MissingConfiguration)
        );

        let duplicate = CanonicalConfiguration::new(vec![
            object(1, "Configuration", &[]),
            object(2, "Configuration", &[]),
        ])
        .unwrap();
        assert!(matches!(
            collect_bootstrap_identities(&validate_configuration(&duplicate).unwrap()),
            Err(BootstrapIdentityError::MultipleConfigurations { .. })
        ));
    }

    #[test]
    fn derived_ids_are_stable_domain_separated_uuid_v8_values() {
        let first = derive_generation_uuid_v8(b"entry", &[b"a", b"bc"]);
        let repeated = derive_generation_uuid_v8(b"entry", &[b"a", b"bc"]);
        let regrouped = derive_generation_uuid_v8(b"entry", &[b"ab", b"c"]);
        let other_domain = derive_generation_uuid_v8(b"row", &[b"a", b"bc"]);

        assert_eq!(first, repeated);
        assert_ne!(first, regrouped);
        assert_ne!(first, other_domain);
        assert_eq!(first.as_bytes()[6] >> 4, 8);
        assert_eq!(first.as_bytes()[8] >> 6, 2);
    }
}
