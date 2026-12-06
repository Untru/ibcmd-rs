//! Read-only SQL extension first-install preflight (#840).
//!
//! An extension which has never been registered is not an existing-extension
//! update. The identity check intentionally produces a *candidate*, not a
//! staging or publication permit. No first-entry lifecycle has been admitted
//! yet: a complete CFE and an existing-update profile cannot prove it.

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt::{self, Display, Formatter};

use ibcmd_core::artifact::StorageProfileId;
use ibcmd_core::profile::{CapabilityId, CapabilityState, EffectiveProfile, ProfileSourceKind};
use ibcmd_core::version::PlatformBuild;
use uuid::{Uuid, Variant};

const UPDATE_CAPABILITY: &str = "mssql.extension.write";
/// A separate, currently undeclared profile capability. Never infer it from
/// the existing-extension update capability.
pub const FIRST_INSTALL_CAPABILITY: &str = "mssql.extension.first-install";
const IB_VERSION_FINGERPRINT: &str = "mssql.ibversion";
const CONFIG_SCHEMA_FINGERPRINT: &str = "mssql.config-schema.sha256";
const MSSQL_STORAGE_PROFILE: &str = "storage:mssql-config-configsave";

/// The caller supplies the bundled profile and independently observed exact
/// build and storage fingerprints from the same preflight as existing SQL
/// activation. This module never connects to the server.
pub struct ExactSqlProfile<'a> {
    pub profile: &'a EffectiveProfile,
    pub observed_build: &'a PlatformBuild,
    pub observed_ib_version: &'a str,
    pub observed_config_schema_sha256: &'a str,
}

/// Identity projection of a registry row previously decoded by the existing
/// registry reader. The SHA-1 is the decoded active manifest digest, not the
/// registry envelope or its opaque material. A zero digest is a prepared
/// (not settled) extension. An inactive-but-settled extension still owns its
/// name, UUID and position.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RegistryIdentity<'a> {
    pub id: Uuid,
    pub name: &'a str,
    pub purpose_code: u8,
    pub order: u32,
    pub active_manifest_sha1: [u8; 20],
}

/// Independently observed generation facts. `None` means unknown, not idle.
/// The future executor must acquire the same locks/visibility guarantees as
/// activation and revalidate these facts together with its complete preimage.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct IdleGenerationFacts {
    pub config_save_rows: Option<u64>,
    pub config_cas_save_rows: Option<u64>,
    pub next_registry_rows: Option<u64>,
    pub restructure_rows: Option<u64>,
    pub next_restructure_rows: Option<u64>,
    /// From the existing validated SchemaStorage status/generation checks.
    pub schema_generations_idle: Option<bool>,
    /// Presence of the main dynamic-generation marker in Config or Params.
    pub main_dynamic_marker_present: Option<bool>,
}

/// The whole active registry, not a name-filtered result: omissions could
/// conceal a conflicting name or identity. The count is an independently
/// observed census of the same scope, before any prospective staging.
pub struct RegistryInventory<'a> {
    pub rows: &'a [RegistryIdentity<'a>],
    pub observed_registry_rows: Option<u64>,
    pub idle: IdleGenerationFacts,
}

/// Empty and populated real registries are distinct creation preimages. This
/// is an identity classification only; it does not allocate an order, shared
/// registry metadata UUID, generation stamp or service state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegistryPreimage {
    Empty,
    Populated { rows: u64 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PublicationBlocker {
    FirstInstallCapabilityUndeclared,
    FirstInstallCapabilityUnsupported,
    /// Even a declared capability is not enough: the first-entry UUID, epoch,
    /// unsigned active manifest acceptance and service transitions must be
    /// established by an admitted lifecycle implementation.
    FirstInstallLifecycleUnproven,
}

impl Display for PublicationBlocker {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::FirstInstallCapabilityUndeclared => "first-install capability is not declared",
            Self::FirstInstallCapabilityUnsupported => {
                "first-install capability is explicitly unsupported"
            }
            Self::FirstInstallLifecycleUnproven => {
                "first-install lifecycle facts are not yet admitted"
            }
        })
    }
}

/// Non-colliding identity at a complete, idle registry preimage. Deliberately
/// carries an explicit publication blocker and no SQL-writing interface.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FirstInstallCandidate {
    id: Uuid,
    name: String,
    profile_id: String,
    preimage: RegistryPreimage,
    publication_blocker: PublicationBlocker,
}

impl FirstInstallCandidate {
    pub fn id(&self) -> Uuid {
        self.id
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn profile_id(&self) -> &str {
        &self.profile_id
    }
    pub fn preimage(&self) -> RegistryPreimage {
        self.preimage
    }
    pub fn publication_blocker(&self) -> PublicationBlocker {
        self.publication_blocker
    }

    /// Always refuses for the currently known first-install lifecycles. Even
    /// a hypothetical first-install profile capability is not a substitute
    /// for the independent native-free acceptance and service pre/postimage.
    pub fn require_publication(&self) -> Result<(), FirstInstallError> {
        Err(FirstInstallError::PublicationBlocked {
            profile: self.profile_id.clone(),
            blocker: self.publication_blocker,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FirstInstallError {
    InvalidProfile(&'static str),
    FingerprintMismatch(&'static str),
    ExistingWriteNotAdmitted,
    InvalidCandidateIdentity,
    InvalidCandidateName,
    MissingEvidence(&'static str),
    BusyGeneration(&'static str),
    IncompleteInventory {
        observed: u64,
        decoded: u64,
    },
    InvalidRegistryEntry(&'static str),
    AmbiguousRegistry(&'static str),
    ExistingIdentity,
    ExistingName,
    PublicationBlocked {
        profile: String,
        blocker: PublicationBlocker,
    },
}

impl Display for FirstInstallError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidProfile(reason) => {
                write!(f, "invalid first-install SQL profile: {reason}")
            }
            Self::FingerprintMismatch(fact) => {
                write!(f, "missing or mismatched SQL fingerprint: {fact}")
            }
            Self::ExistingWriteNotAdmitted => {
                f.write_str("existing extension writes are not admitted for this exact SQL profile")
            }
            Self::InvalidCandidateIdentity => {
                f.write_str("new extension identity must be a non-nil canonical RFC4122 v4 UUID")
            }
            Self::InvalidCandidateName => f.write_str("invalid new extension name"),
            Self::MissingEvidence(fact) => {
                write!(f, "unobserved first-install preimage fact: {fact}")
            }
            Self::BusyGeneration(fact) => {
                write!(f, "first install requires an idle generation: {fact}")
            }
            Self::IncompleteInventory { observed, decoded } => write!(
                f,
                "incomplete registry inventory: independently observed {observed} rows, decoded {decoded}"
            ),
            Self::InvalidRegistryEntry(reason) => {
                write!(f, "invalid existing extension registry entry: {reason}")
            }
            Self::AmbiguousRegistry(reason) => {
                write!(f, "ambiguous existing extension registry: {reason}")
            }
            Self::ExistingIdentity => {
                f.write_str("first install refused: extension UUID is already registered")
            }
            Self::ExistingName => {
                f.write_str("first install refused: extension name is already registered")
            }
            Self::PublicationBlocked { profile, blocker } => write!(
                f,
                "first SQL extension publication refused for {profile}: {blocker}"
            ),
        }
    }
}

impl Error for FirstInstallError {}

fn capability(profile: &EffectiveProfile, capability: &str) -> Option<CapabilityState> {
    let id = CapabilityId::parse(capability).expect("fixed capability identifier");
    profile.capabilities.get(&id).map(|entry| entry.value)
}

fn verify_profile(context: &ExactSqlProfile<'_>) -> Result<PublicationBlocker, FirstInstallError> {
    let profile = context.profile;
    if profile.source_chain.is_empty()
        || profile
            .source_chain
            .iter()
            .any(|entry| entry.source.kind != ProfileSourceKind::Bundled)
    {
        return Err(FirstInstallError::InvalidProfile(
            "only bundled profile evidence is admitted",
        ));
    }
    if context.observed_build.as_version().components().len() != 4
        || profile.platform_build.as_ref().is_none_or(|declared| {
            declared.value != *context.observed_build || declared.declared_by != profile.id
        })
        || profile.id.as_str() != format!("platform-{}", context.observed_build)
    {
        return Err(FirstInstallError::InvalidProfile(
            "observed exact build and profile declaration do not agree",
        ));
    }
    let mssql_storage =
        StorageProfileId::parse(MSSQL_STORAGE_PROFILE).expect("fixed storage profile id");
    if profile
        .storage_profile
        .as_ref()
        .is_none_or(|storage| storage.value != mssql_storage)
    {
        return Err(FirstInstallError::InvalidProfile(
            "expected MSSQL Config/ConfigSave storage profile",
        ));
    }
    for (key, observed) in [
        (IB_VERSION_FINGERPRINT, context.observed_ib_version),
        (
            CONFIG_SCHEMA_FINGERPRINT,
            context.observed_config_schema_sha256,
        ),
    ] {
        if observed.is_empty()
            || profile
                .fingerprints
                .get(key)
                .is_none_or(|expected| expected.value != observed)
        {
            return Err(FirstInstallError::FingerprintMismatch(key));
        }
    }
    if capability(profile, UPDATE_CAPABILITY) != Some(CapabilityState::Supported) {
        return Err(FirstInstallError::ExistingWriteNotAdmitted);
    }
    Ok(match capability(profile, FIRST_INSTALL_CAPABILITY) {
        None => PublicationBlocker::FirstInstallCapabilityUndeclared,
        Some(CapabilityState::Unsupported) => PublicationBlocker::FirstInstallCapabilityUnsupported,
        Some(CapabilityState::Supported) => PublicationBlocker::FirstInstallLifecycleUnproven,
    })
}

fn require_zero(fact: &'static str, observed: Option<u64>) -> Result<(), FirstInstallError> {
    match observed {
        None => Err(FirstInstallError::MissingEvidence(fact)),
        Some(0) => Ok(()),
        Some(_) => Err(FirstInstallError::BusyGeneration(fact)),
    }
}

fn require_idle_flag(
    fact: &'static str,
    observed: Option<bool>,
    expected: bool,
) -> Result<(), FirstInstallError> {
    match observed {
        None => Err(FirstInstallError::MissingEvidence(fact)),
        Some(value) if value == expected => Ok(()),
        Some(_) => Err(FirstInstallError::BusyGeneration(fact)),
    }
}

fn verify_idle(facts: &IdleGenerationFacts) -> Result<(), FirstInstallError> {
    for (fact, value) in [
        ("ConfigSave", facts.config_save_rows),
        ("ConfigCASSave", facts.config_cas_save_rows),
        ("_ExtensionsInfoNGS", facts.next_registry_rows),
        ("_ExtensionsRestruct", facts.restructure_rows),
        ("_ExtensionsRestructNGS", facts.next_restructure_rows),
    ] {
        require_zero(fact, value)?;
    }
    require_idle_flag(
        "SchemaStorage generations",
        facts.schema_generations_idle,
        true,
    )?;
    require_idle_flag(
        "main dynamicallyupdated marker",
        facts.main_dynamic_marker_present,
        false,
    )
}

// The measured SQL _ExtName column is nvarchar(255); the separate descriptor
// factory still owns all metadata and purpose/prefix/default authoring rules.
const MAX_NAME_UTF16_UNITS: usize = 255;

fn valid_registry_name(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && !name.chars().any(char::is_control)
        && name.encode_utf16().count() <= MAX_NAME_UTF16_UNITS
}

fn valid_new_name(name: &str) -> bool {
    let mut chars = name.chars();
    valid_registry_name(name)
        && chars
            .next()
            .is_some_and(|first| first.is_alphabetic() || first == '_')
        && chars.all(|character| character == '_' || character.is_alphanumeric())
}

/// Conservative caseless collision key, including ordinary ASCII/Cyrillic
/// case and expansion pairs such as ß/SS. This does not substitute for the
/// future executor's locked SQL collation/name-uniqueness predicate.
fn caseless(name: &str) -> String {
    name.to_uppercase().to_lowercase()
}

/// Validate the complete registry identity preimage and classify a new
/// extension candidate. `proposed_uuid` is the registry identity, distinct
/// from the configuration descriptor's metadata identity. Does not generate
/// a registry UUID, opaque descriptor,
/// licensing data, order/epoch, SQL stage or any database write.
pub fn preflight(
    profile: &ExactSqlProfile<'_>,
    inventory: &RegistryInventory<'_>,
    proposed_uuid: &str,
    proposed_name: &str,
) -> Result<FirstInstallCandidate, FirstInstallError> {
    let publication_blocker = verify_profile(profile)?;
    verify_idle(&inventory.idle)?;
    let (id, preimage) = validate_registry_inventory_identity(
        inventory.rows,
        inventory.observed_registry_rows,
        proposed_uuid,
        proposed_name,
    )?;
    Ok(FirstInstallCandidate {
        id,
        name: proposed_name.to_owned(),
        profile_id: profile.profile.id.to_string(),
        preimage,
        publication_blocker,
    })
}

/// Validate only the observed registry inventory and the proposed identity.
/// This read-only diagnostic does not certify idle generation facts, exact
/// profile admission, physical binding, or publication readiness.
pub fn validate_registry_inventory_identity(
    rows: &[RegistryIdentity<'_>],
    observed_registry_rows: Option<u64>,
    proposed_uuid: &str,
    proposed_name: &str,
) -> Result<(Uuid, RegistryPreimage), FirstInstallError> {
    let id = Uuid::parse_str(proposed_uuid)
        .ok()
        .filter(|uuid| {
            !uuid.is_nil()
                && uuid.get_variant() == Variant::RFC4122
                && uuid.get_version_num() == 4
                && uuid.hyphenated().to_string() == proposed_uuid
        })
        .ok_or(FirstInstallError::InvalidCandidateIdentity)?;
    if !valid_new_name(proposed_name) {
        return Err(FirstInstallError::InvalidCandidateName);
    }
    let observed = observed_registry_rows.ok_or(FirstInstallError::MissingEvidence(
        "whole active registry census",
    ))?;
    let decoded = rows.len() as u64;
    if decoded != observed {
        return Err(FirstInstallError::IncompleteInventory { observed, decoded });
    }
    let mut identities = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut order = BTreeSet::new();
    for row in rows {
        if row.id.is_nil() {
            return Err(FirstInstallError::InvalidRegistryEntry("nil UUID"));
        }
        if !valid_registry_name(row.name) {
            return Err(FirstInstallError::InvalidRegistryEntry("invalid name"));
        }
        if row.purpose_code > 2 {
            return Err(FirstInstallError::InvalidRegistryEntry("unknown purpose"));
        }
        if row.active_manifest_sha1 == [0; 20] {
            return Err(FirstInstallError::InvalidRegistryEntry(
                "prepared/unsettled manifest root",
            ));
        }
        if !identities.insert(row.id) {
            return Err(FirstInstallError::AmbiguousRegistry("duplicate UUID"));
        }
        if !names.insert(caseless(row.name)) {
            return Err(FirstInstallError::AmbiguousRegistry(
                "case-folded duplicate name",
            ));
        }
        if !order.insert((row.purpose_code, row.order)) {
            return Err(FirstInstallError::AmbiguousRegistry(
                "duplicate order within purpose",
            ));
        }
    }
    if identities.contains(&id) {
        return Err(FirstInstallError::ExistingIdentity);
    }
    if names.contains(&caseless(proposed_name)) {
        return Err(FirstInstallError::ExistingName);
    }
    Ok((
        id,
        if observed == 0 {
            RegistryPreimage::Empty
        } else {
            RegistryPreimage::Populated { rows: observed }
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_core::{
        artifact::ProfileId,
        profile::{ProfileRegistry, parse_profile_source, resolve_profiles},
    };

    const ID: &str = "00000000-0000-4000-8000-000000000001";
    const PEER: &str = "00000000-0000-4000-8000-000000000002";
    const OTHER: &str = "00000000-0000-4000-8000-000000000003";

    fn profiles() -> ProfileRegistry {
        resolve_profiles(
            [
                (
                    "8.3.27.1989",
                    include_str!("../../../profiles/platform/8.3.27.1989.json"),
                ),
                (
                    "8.3.27.2214",
                    include_str!("../../../profiles/platform/8.3.27.2214.json"),
                ),
                (
                    "8.5.1.1150",
                    include_str!("../../../profiles/platform/8.5.1.1150.json"),
                ),
                (
                    "8.5.1.1529",
                    include_str!("../../../profiles/platform/8.5.1.1529.json"),
                ),
            ]
            .map(|(name, json)| {
                parse_profile_source(name, ProfileSourceKind::Bundled, json).unwrap()
            }),
        )
        .unwrap()
    }
    fn profile<'a>(registry: &'a ProfileRegistry, build: &str) -> &'a EffectiveProfile {
        registry
            .get(&ProfileId::parse(&format!("platform-{build}")).unwrap())
            .unwrap()
    }
    fn context<'a>(profile: &'a EffectiveProfile, build: &'a PlatformBuild) -> ExactSqlProfile<'a> {
        ExactSqlProfile {
            profile,
            observed_build: build,
            observed_ib_version: &profile.fingerprints[IB_VERSION_FINGERPRINT].value,
            observed_config_schema_sha256: &profile.fingerprints[CONFIG_SCHEMA_FINGERPRINT].value,
        }
    }
    fn idle() -> IdleGenerationFacts {
        IdleGenerationFacts {
            config_save_rows: Some(0),
            config_cas_save_rows: Some(0),
            next_registry_rows: Some(0),
            restructure_rows: Some(0),
            next_restructure_rows: Some(0),
            schema_generations_idle: Some(true),
            main_dynamic_marker_present: Some(false),
        }
    }
    fn inventory<'a>(rows: &'a [RegistryIdentity<'a>]) -> RegistryInventory<'a> {
        RegistryInventory {
            rows,
            observed_registry_rows: Some(rows.len() as u64),
            idle: idle(),
        }
    }
    fn peer<'a>(id: &str, name: &'a str, purpose_code: u8, order: u32) -> RegistryIdentity<'a> {
        RegistryIdentity {
            id: Uuid::parse_str(id).unwrap(),
            name,
            purpose_code,
            order,
            active_manifest_sha1: [9; 20],
        }
    }

    #[test]
    fn empty_and_populated_registry_have_distinct_candidates_but_no_publication_permit() {
        let registry = profiles();
        for build in ["8.3.27.2214", "8.5.1.1150"] {
            let exact = PlatformBuild::parse(build).unwrap();
            let ctx = context(profile(&registry, build), &exact);
            for rows in [vec![], vec![peer(PEER, "Other", 1, 1)]] {
                let candidate = preflight(&ctx, &inventory(&rows), ID, "НовоеРасширение").unwrap();
                assert_eq!(candidate.id(), Uuid::parse_str(ID).unwrap());
                assert_eq!(candidate.name(), "НовоеРасширение");
                assert_eq!(
                    candidate.preimage(),
                    if rows.is_empty() {
                        RegistryPreimage::Empty
                    } else {
                        RegistryPreimage::Populated { rows: 1 }
                    }
                );
                assert_eq!(
                    candidate.publication_blocker(),
                    PublicationBlocker::FirstInstallCapabilityUndeclared
                );
                assert!(matches!(
                    candidate.require_publication(),
                    Err(FirstInstallError::PublicationBlocked { .. })
                ));
            }
        }
    }

    #[test]
    fn exact_build_and_existing_write_are_verified_independently_of_first_install() {
        let registry = profiles();
        for build in ["8.3.27.1989", "8.5.1.1529"] {
            let exact = PlatformBuild::parse(build).unwrap();
            assert_eq!(
                preflight(
                    &context(profile(&registry, build), &exact),
                    &inventory(&[]),
                    ID,
                    "New"
                ),
                Err(FirstInstallError::ExistingWriteNotAdmitted)
            );
        }
        let mut supported = profile(&registry, "8.3.27.2214").clone();
        let existing =
            supported.capabilities[&CapabilityId::parse(UPDATE_CAPABILITY).unwrap()].clone();
        supported.capabilities.insert(
            CapabilityId::parse(FIRST_INSTALL_CAPABILITY).unwrap(),
            existing,
        );
        let exact = PlatformBuild::parse("8.3.27.2214").unwrap();
        let candidate =
            preflight(&context(&supported, &exact), &inventory(&[]), ID, "New").unwrap();
        assert_eq!(
            candidate.publication_blocker(),
            PublicationBlocker::FirstInstallLifecycleUnproven
        );
        assert!(candidate.require_publication().is_err());
        let release = PlatformBuild::parse("8.3.27").unwrap();
        assert!(matches!(
            preflight(&context(&supported, &release), &inventory(&[]), ID, "New"),
            Err(FirstInstallError::InvalidProfile(_))
        ));
        let other = PlatformBuild::parse("8.5.1.1150").unwrap();
        assert!(matches!(
            preflight(&context(&supported, &other), &inventory(&[]), ID, "New"),
            Err(FirstInstallError::InvalidProfile(_))
        ));
        let mut bad_fingerprint = context(&supported, &exact);
        bad_fingerprint.observed_config_schema_sha256 = "unrelated";
        assert_eq!(
            preflight(&bad_fingerprint, &inventory(&[]), ID, "New"),
            Err(FirstInstallError::FingerprintMismatch(
                CONFIG_SCHEMA_FINGERPRINT
            ))
        );
        let mut external = supported.clone();
        external.source_chain[0].source.kind = ProfileSourceKind::External;
        assert!(matches!(
            preflight(&context(&external, &exact), &inventory(&[]), ID, "New"),
            Err(FirstInstallError::InvalidProfile(_))
        ));
        let mut disabled = supported.clone();
        disabled
            .capabilities
            .get_mut(&CapabilityId::parse(FIRST_INSTALL_CAPABILITY).unwrap())
            .unwrap()
            .value = CapabilityState::Unsupported;
        let candidate = preflight(&context(&disabled, &exact), &inventory(&[]), ID, "New").unwrap();
        assert_eq!(
            candidate.publication_blocker(),
            PublicationBlocker::FirstInstallCapabilityUnsupported
        );
        assert!(candidate.require_publication().is_err());
    }

    #[test]
    fn incomplete_busy_or_unobserved_generation_is_refused() {
        let registry = profiles();
        let build = PlatformBuild::parse("8.3.27.2214").unwrap();
        let ctx = context(profile(&registry, "8.3.27.2214"), &build);
        let mut missing = inventory(&[]);
        missing.observed_registry_rows = None;
        assert!(matches!(
            preflight(&ctx, &missing, ID, "New"),
            Err(FirstInstallError::MissingEvidence(_))
        ));
        let mut incomplete = inventory(&[]);
        incomplete.observed_registry_rows = Some(1);
        assert_eq!(
            preflight(&ctx, &incomplete, ID, "New"),
            Err(FirstInstallError::IncompleteInventory {
                observed: 1,
                decoded: 0
            })
        );
        for facts in [
            IdleGenerationFacts {
                config_save_rows: Some(1),
                ..idle()
            },
            IdleGenerationFacts {
                config_cas_save_rows: Some(1),
                ..idle()
            },
            IdleGenerationFacts {
                next_registry_rows: Some(1),
                ..idle()
            },
            IdleGenerationFacts {
                restructure_rows: Some(1),
                ..idle()
            },
            IdleGenerationFacts {
                next_restructure_rows: Some(1),
                ..idle()
            },
            IdleGenerationFacts {
                schema_generations_idle: Some(false),
                ..idle()
            },
            IdleGenerationFacts {
                main_dynamic_marker_present: Some(true),
                ..idle()
            },
        ] {
            assert!(matches!(
                preflight(
                    &ctx,
                    &RegistryInventory {
                        idle: facts,
                        ..inventory(&[])
                    },
                    ID,
                    "New"
                ),
                Err(FirstInstallError::BusyGeneration(_))
            ));
        }
        assert!(matches!(
            preflight(
                &ctx,
                &RegistryInventory {
                    idle: IdleGenerationFacts::default(),
                    ..inventory(&[])
                },
                ID,
                "New"
            ),
            Err(FirstInstallError::MissingEvidence(_))
        ));
    }

    #[test]
    fn standalone_identity_diagnostic_cannot_claim_a_publication_candidate() {
        let rows = [peer(PEER, "Existing", 1, 1)];
        assert_eq!(
            validate_registry_inventory_identity(&rows, Some(1), ID, "New"),
            Ok((
                Uuid::parse_str(ID).unwrap(),
                RegistryPreimage::Populated { rows: 1 }
            ))
        );
        assert_eq!(
            validate_registry_inventory_identity(&rows, Some(1), ID, "existing"),
            Err(FirstInstallError::ExistingName)
        );
        assert!(matches!(
            validate_registry_inventory_identity(&rows, None, ID, "New"),
            Err(FirstInstallError::MissingEvidence(_))
        ));
    }

    #[test]
    fn leading_underscore_names_from_native_extensions_are_valid() {
        // Both native-8.3.27 and native-8.5.1 extension-empty fixtures have
        // this Configuration Name, and the strict CFE proof retains it.
        let name = "_ДемоПустоеРасширение";
        assert_eq!(
            validate_registry_inventory_identity(&[], Some(0), ID, name),
            Ok((Uuid::parse_str(ID).unwrap(), RegistryPreimage::Empty))
        );
        let rows = [peer(PEER, "_демопустоерасширение", 1, 1)];
        assert_eq!(
            validate_registry_inventory_identity(&rows, Some(1), ID, name),
            Err(FirstInstallError::ExistingName)
        );
        for invalid in ["7New", "_invalid name", "_invalid\n"] {
            assert_eq!(
                validate_registry_inventory_identity(&[], Some(0), ID, invalid),
                Err(FirstInstallError::InvalidCandidateName)
            );
        }
    }

    #[test]
    fn candidate_and_entire_registry_are_checked_for_collisions_and_malformed_facts() {
        let registry = profiles();
        let build = PlatformBuild::parse("8.3.27.2214").unwrap();
        let ctx = context(profile(&registry, "8.3.27.2214"), &build);
        for id in [
            "garbage",
            "00000000-0000-0000-0000-000000000000",
            "00000000-0000-1000-8000-000000000001",
        ] {
            assert_eq!(
                preflight(&ctx, &inventory(&[]), id, "New"),
                Err(FirstInstallError::InvalidCandidateIdentity)
            );
        }
        for name in ["", " New", "7New", "New Name", "New\n"] {
            assert_eq!(
                preflight(&ctx, &inventory(&[]), ID, name),
                Err(FirstInstallError::InvalidCandidateName)
            );
        }
        let rows = [peer(ID, "Other", 1, 1)];
        assert_eq!(
            preflight(&ctx, &inventory(&rows), ID, "New"),
            Err(FirstInstallError::ExistingIdentity)
        );
        for (a, b) in [("НаИмя", "наимя"), ("Case", "CASE"), ("Straße", "STRASSE")] {
            let rows = [peer(PEER, a, 1, 1)];
            assert_eq!(
                preflight(&ctx, &inventory(&rows), ID, b),
                Err(FirstInstallError::ExistingName)
            );
        }
        for (rows, reason) in [
            (
                vec![peer(PEER, "A", 1, 1), peer(PEER, "B", 1, 2)],
                "duplicate UUID",
            ),
            (
                vec![peer(PEER, "A", 1, 1), peer(OTHER, "a", 1, 2)],
                "case-folded duplicate name",
            ),
            (
                vec![peer(PEER, "A", 1, 1), peer(OTHER, "B", 1, 1)],
                "duplicate order within purpose",
            ),
        ] {
            assert_eq!(
                preflight(&ctx, &inventory(&rows), ID, "Unrelated"),
                Err(FirstInstallError::AmbiguousRegistry(reason))
            );
        }
        for row in [
            RegistryIdentity {
                id: Uuid::nil(),
                ..peer(PEER, "A", 1, 1)
            },
            RegistryIdentity {
                name: "",
                ..peer(PEER, "A", 1, 1)
            },
            RegistryIdentity {
                purpose_code: 3,
                ..peer(PEER, "A", 1, 1)
            },
            RegistryIdentity {
                active_manifest_sha1: [0; 20],
                ..peer(PEER, "A", 1, 1)
            },
        ] {
            assert!(matches!(
                preflight(&ctx, &inventory(&[row]), ID, "New"),
                Err(FirstInstallError::InvalidRegistryEntry(_))
            ));
        }
    }
}
