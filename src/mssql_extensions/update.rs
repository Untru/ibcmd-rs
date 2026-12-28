//! Native active extension property transition (no storage mutation).
use super::{
    ExtensionRegistryDecodeError,
    inventory::{decode_display_envelope, decode_security_profile},
};
use ibcmd_schema::extension_registry::ExtensionRegistryLayout as L;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegistryPropertyUpdate {
    pub active: Option<bool>,
    pub safe_mode: Option<bool>,
    pub unsafe_action_protection: Option<bool>,
    pub security_profile_name: Option<String>,
    pub used_in_distributed_infobase: Option<bool>,
}

impl RegistryPropertyUpdate {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegistryPropertyPlan {
    pub zipped_info: Vec<u8>,
    pub used_in_distributed_infobase: bool,
    pub changed: bool,
}

#[derive(Debug)]
pub enum RegistryUpdateError {
    Decode(ExtensionRegistryDecodeError),
    MissingProperties,
    InvalidProfile,
    InvalidEpoch,
    NoActiveImage,
}

impl std::fmt::Display for RegistryUpdateError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Decode(error) => write!(formatter, "{error}"),
            Self::MissingProperties => formatter.write_str("extension update has no properties"),
            Self::InvalidProfile => {
                formatter.write_str("unsupported security profile name encoding")
            }
            Self::InvalidEpoch => formatter.write_str("unclassified extension registry rowversion"),
            Self::NoActiveImage => formatter.write_str("extension has no active CAS image"),
        }
    }
}

impl std::error::Error for RegistryUpdateError {}

impl From<ExtensionRegistryDecodeError> for RegistryUpdateError {
    fn from(error: ExtensionRegistryDecodeError) -> Self {
        Self::Decode(error)
    }
}

pub fn plan_registry_property_update(
    current: &[u8],
    previous_epoch: [u8; 8],
    distributed: bool,
    request: &RegistryPropertyUpdate,
) -> Result<RegistryPropertyPlan, RegistryUpdateError> {
    if request.is_empty() {
        return Err(RegistryUpdateError::MissingProperties);
    }
    let before = validated_preimage(current, previous_epoch)?;
    let epoch_range = epoch_range();
    let active = request.active.unwrap_or(before.active);
    let safe = request.safe_mode.unwrap_or(before.safe_mode);
    let unsafe_action = request
        .unsafe_action_protection
        .unwrap_or(before.unsafe_action_protection);
    let profile = request
        .security_profile_name
        .as_deref()
        .unwrap_or(&before.security_profile_name);
    let new_distributed = request.used_in_distributed_infobase.unwrap_or(distributed);
    let new_profile = encode_security_profile(profile)?;
    let changed = active != before.active
        || safe != before.safe_mode
        || unsafe_action != before.unsafe_action_protection
        || profile != before.security_profile_name
        || new_distributed != distributed;
    if !changed {
        return Ok(RegistryPropertyPlan {
            zipped_info: current.to_vec(),
            used_in_distributed_infobase: distributed,
            changed: false,
        });
    }
    let mut bytes = current.to_vec();
    let unsafe_header = if unsafe_action {
        L::UNSAFE_ENABLED_HEADER
    } else {
        L::UNSAFE_DISABLED_HEADER
    };
    bytes[L::PREFIX_BYTES..L::PREFIX_BYTES + unsafe_header.len()].copy_from_slice(&unsafe_header);
    bytes[epoch_range].copy_from_slice(&previous_epoch);
    bytes[L::PREFIX_BYTES + L::SAFE_MODE] = bool_marker(safe);
    let profile_start = L::PREFIX_BYTES + L::SECURITY_PROFILE;
    let trailer_start = current.len() - L::TRAILER_BYTES;
    let (_, old_profile_width) = decode_security_profile(&current[profile_start..trailer_start])?;
    // Preserve the original encoded profile when it was not changed and all
    // metadata, version and opaque trailer bytes without reserialization.
    if profile != before.security_profile_name {
        bytes.splice(
            profile_start..profile_start + old_profile_width,
            new_profile,
        );
    }
    let active_slot = bytes.len() - L::TRAILER_BYTES + L::TRAILER_ACTIVE;
    bytes[active_slot] = bool_marker(active);
    let decoded = decode_display_envelope(&bytes)?;
    if decoded.digest != before.digest
        || decoded.version != before.version
        || decoded.active != active
        || decoded.safe_mode != safe
        || decoded.unsafe_action_protection != unsafe_action
        || decoded.security_profile_name != profile
    {
        return Err(RegistryUpdateError::InvalidProfile);
    }
    Ok(RegistryPropertyPlan {
        zipped_info: bytes,
        used_in_distributed_infobase: new_distributed,
        changed: true,
    })
}

fn bool_marker(value: bool) -> u8 {
    if value { L::BOOL_TRUE } else { L::BOOL_FALSE }
}

fn epoch_range() -> std::ops::Range<usize> {
    L::PREFIX_BYTES + L::PRIOR_ROW_VERSION.start..L::PREFIX_BYTES + L::PRIOR_ROW_VERSION.end
}

fn validated_preimage(
    current: &[u8],
    previous_epoch: [u8; 8],
) -> Result<super::inventory::DisplayEnvelope, RegistryUpdateError> {
    let before = decode_display_envelope(current)?;
    if before.digest == [0; L::DIGEST_BYTES] {
        return Err(RegistryUpdateError::NoActiveImage);
    }
    if previous_epoch == [0; 8] || current[epoch_range()] >= previous_epoch[..] {
        return Err(RegistryUpdateError::InvalidEpoch);
    }
    encode_security_profile(&before.security_profile_name)?;
    Ok(before)
}

/// Scope-only no-op and every untouched row still require an actual
/// classified prior rowversion and complete active envelope.
pub(crate) fn require_registry_epoch(
    current: &[u8],
    previous_epoch: [u8; 8],
) -> Result<(), RegistryUpdateError> {
    validated_preimage(current, previous_epoch).map(|_| ())
}

/// Measured ordinary existing-content publication. Retain the complete
/// captured envelope, apart from its active content identity, prior physical
/// epoch, and separately encoded source Version. No property transition.
pub(crate) fn plan_existing_content_publication(
    current: &[u8],
    previous_epoch: [u8; 8],
    old_digest: [u8; L::DIGEST_BYTES],
    new_digest: [u8; L::DIGEST_BYTES],
    old_version: &str,
    new_version: &str,
) -> anyhow::Result<Vec<u8>> {
    require_existing_content_preimage(current, previous_epoch, old_digest, old_version)?;
    let before = decode_display_envelope(current)?;
    anyhow::ensure!(
        new_digest != [0; L::DIGEST_BYTES] && old_digest != new_digest,
        "existing extension publication new digest differs from admitted transition"
    );
    let mut bytes = current.to_vec();
    bytes[L::MAGIC.len()..L::PREFIX_BYTES].copy_from_slice(&new_digest);
    bytes[epoch_range()].copy_from_slice(&previous_epoch);
    if old_version != new_version {
        bytes = super::replace_extension_registry_version(&bytes, new_version)?;
    }
    let after = decode_display_envelope(&bytes)?;
    let mut expected = before;
    expected.digest = new_digest;
    expected.version = new_version.to_owned();
    anyhow::ensure!(
        after == expected,
        "extension publication changed unrelated envelope state"
    );
    Ok(bytes)
}

pub(crate) fn require_existing_content_preimage(
    current: &[u8],
    previous_epoch: [u8; 8],
    digest: [u8; L::DIGEST_BYTES],
    version: &str,
) -> anyhow::Result<()> {
    let before = validated_preimage(current, previous_epoch)?;
    anyhow::ensure!(
        before.active,
        "inactive extension publication is not independently measured"
    );
    anyhow::ensure!(
        before.digest == digest,
        "ordinary existing extension content identity differs from held registry"
    );
    anyhow::ensure!(
        before.version == version,
        "ordinary existing extension Version differs from held registry"
    );
    anyhow::ensure!(
        before.security_profile_name.is_empty()
            && current.get(L::PREFIX_BYTES + L::SECURITY_PROFILE) == Some(&L::EMPTY_STRING_MARKER),
        "unmeasured existing extension publication envelope"
    );
    Ok(())
}

fn encode_security_profile(profile: &str) -> Result<Vec<u8>, RegistryUpdateError> {
    if profile.chars().any(char::is_control) {
        return Err(RegistryUpdateError::InvalidProfile);
    }
    if profile.is_empty() {
        return Ok(vec![L::EMPTY_STRING_MARKER]);
    }
    let mut bytes = Vec::new();
    if profile.is_ascii() {
        bytes.extend([
            L::UTF8_MARKER,
            u8::try_from(profile.len()).map_err(|_| RegistryUpdateError::InvalidProfile)?,
        ]);
        bytes.extend(profile.as_bytes());
    } else {
        let count = u8::try_from(profile.encode_utf16().count())
            .map_err(|_| RegistryUpdateError::InvalidProfile)?;
        bytes.extend([L::UTF16_MARKER, count]);
        bytes.extend(profile.encode_utf16().flat_map(u16::to_le_bytes));
    }
    Ok(bytes)
}

/// Exact version transition of a File registry update. The prior selected
/// current pair becomes the envelope stamp; the table object advances once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileRegistryEpoch {
    pub prior_stamp: [u8; 8],
    pub new_row_version: [u8; 16],
}

pub fn file_registry_update_epoch(
    old: [u8; 16],
    object_counter: u32,
) -> Result<FileRegistryEpoch, RegistryUpdateError> {
    let (creation, current) = old.split_at(L::FILE_VERSION_HALF_BYTES);
    let pair = |bytes: &[u8]| {
        (
            u32::from_le_bytes(bytes[..L::FILE_VERSION_COUNTER_BYTES].try_into().unwrap()),
            u32::from_le_bytes(bytes[L::FILE_VERSION_COUNTER_BYTES..].try_into().unwrap()),
        )
    };
    let (born, born_sequence) = pair(creation);
    let (previous, previous_sequence) = pair(current);
    if born == 0
        || born > previous
        || previous > object_counter
        || born_sequence != 0
        || previous_sequence != 0
    {
        return Err(RegistryUpdateError::InvalidEpoch);
    }
    let next = object_counter
        .checked_add(1)
        .ok_or(RegistryUpdateError::InvalidEpoch)?;
    let mut prior_stamp = [0; 8];
    prior_stamp[..L::FILE_VERSION_COUNTER_BYTES].copy_from_slice(&previous.to_be_bytes());
    let mut new_row_version = old;
    new_row_version
        [L::FILE_VERSION_HALF_BYTES..L::FILE_VERSION_HALF_BYTES + L::FILE_VERSION_COUNTER_BYTES]
        .copy_from_slice(&next.to_le_bytes());
    Ok(FileRegistryEpoch {
        prior_stamp,
        new_row_version,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(value: &str) -> Vec<u8> {
        value
            .as_bytes()
            .chunks_exact(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    }

    /// SQL Server's empty localized annotation is a typed value, not a
    /// per-installation identifier. The SQL rowversion is supplied by the caller.
    fn first_sql_envelope(
        version: &str,
        root: [u8; L::DIGEST_BYTES],
        prior: [u8; 8],
    ) -> anyhow::Result<Vec<u8>> {
        use ibcmd_format_schema::basic_db_object::LOCALIZED_STRING_CLASS_ID;
        anyhow::ensure!(
            root != [0; L::DIGEST_BYTES] && prior != [0; 8],
            "missing SQL extension generation"
        );
        let metadata = format!("{{\"#\",{LOCALIZED_STRING_CLASS_ID},\n{{0}}\n}}");
        let mut blob = L::MAGIC.to_vec();
        blob.extend(root);
        blob.extend(L::UNSAFE_ENABLED_HEADER);
        blob.extend(prior);
        blob.extend([L::BOOL_TRUE, L::EMPTY_STRING_MARKER]);
        blob.extend([L::UTF8_MARKER, u8::try_from(metadata.len())?]);
        blob.extend_from_slice(metadata.as_bytes());
        blob.extend([L::EMPTY_STRING_MARKER, L::BOOL_TRUE, L::BOOL_TRUE, 0x20]);
        crate::mssql_extensions::replace_extension_registry_version(&blob, version)
    }

    #[test]
    fn first_sql_envelope_matches_the_retained_2214_controls() {
        for expected in [
            include_str!(
                "../../tests/fixtures/native-evidence/extension-apply-83272214/registry-before.hex"
            ),
            include_str!(
                "../../tests/fixtures/native-evidence/extension-apply-83272214/registry-applied.hex"
            ),
        ] {
            let bytes = decode(expected.trim());
            let decoded = decode_display_envelope(&bytes).unwrap();
            let prior = bytes[epoch_range()].try_into().unwrap();
            assert_eq!(
                first_sql_envelope(&decoded.version, decoded.digest, prior).unwrap(),
                bytes
            );
            assert!(first_sql_envelope(&decoded.version, [0; L::DIGEST_BYTES], prior).is_err());
            assert!(first_sql_envelope(&decoded.version, decoded.digest, [0; 8]).is_err());
        }
    }

    #[test]
    fn ordinary_content_transition_matches_retained_native_registry_witnesses() {
        for (snapshot, before, after) in [
            (
                include_str!(
                    "../../tests/fixtures/native-evidence/extension-apply-83272214/registry-snapshot.json"
                ),
                include_str!(
                    "../../tests/fixtures/native-evidence/extension-apply-83272214/registry-before.hex"
                ),
                include_str!(
                    "../../tests/fixtures/native-evidence/extension-apply-83272214/registry-applied.hex"
                ),
            ),
            (
                include_str!(
                    "../../tests/fixtures/native-evidence/extension-apply-851150/registry-snapshot.json"
                ),
                include_str!(
                    "../../tests/fixtures/native-evidence/extension-apply-851150/registry-before.hex"
                ),
                include_str!(
                    "../../tests/fixtures/native-evidence/extension-apply-851150/registry-applied.hex"
                ),
            ),
        ] {
            let previous: serde_json::Value = serde_json::from_str(snapshot).unwrap();
            let previous: [u8; 8] = previous["version"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| u8::try_from(n.as_u64().unwrap()).unwrap())
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            let before = decode(before.trim());
            let after = decode(after.trim());
            let old = decode_display_envelope(&before).unwrap();
            let new = decode_display_envelope(&after).unwrap();
            assert_eq!(
                plan_existing_content_publication(
                    &before,
                    previous,
                    old.digest,
                    new.digest,
                    &old.version,
                    &new.version
                )
                .unwrap(),
                after
            );
            assert!(
                plan_existing_content_publication(
                    &before,
                    previous,
                    new.digest,
                    new.digest,
                    &old.version,
                    &new.version
                )
                .is_err()
            );
        }
    }

    #[test]
    fn physical_epoch_requires_exact_selected_previous_and_records_counter() {
        let old: [u8; 16] = decode("01000000000000000300000000000000")
            .try_into()
            .unwrap();
        let plan = file_registry_update_epoch(old, 9).unwrap();
        assert_eq!(plan.prior_stamp, decode("0000000300000000").as_slice());
        assert_eq!(
            plan.new_row_version,
            decode("01000000000000000a00000000000000").as_slice()
        );
        assert!(file_registry_update_epoch(old, 2).is_err());
        assert!(file_registry_update_epoch(old, u32::MAX).is_err());
        let mut changed = old;
        changed[12] = 1;
        assert!(file_registry_update_epoch(changed, 9).is_err());
    }

    #[test]
    fn update_refuses_invalid_epochs_profiles_and_envelopes_without_broadening_publication() {
        let before = super::super::inventory::display_fixture(true, "ASCII");
        let previous = 4u64.to_be_bytes();
        let keep = RegistryPropertyUpdate {
            security_profile_name: Some("ASCII".into()),
            ..Default::default()
        };
        let plan = plan_registry_property_update(&before, previous, false, &keep).unwrap();
        assert!(!plan.changed);
        assert_eq!(plan.zipped_info, before);
        assert!(
            super::super::decode_extension_zipped_info(&before).is_err(),
            "compatibility decoder must remain narrow"
        );
        let change = RegistryPropertyUpdate {
            active: Some(false),
            ..Default::default()
        };
        let plan = plan_registry_property_update(&before, previous, false, &change).unwrap();
        let mut expected = before.clone();
        expected[epoch_range()].copy_from_slice(&previous);
        let active = expected.len() - L::TRAILER_BYTES + L::TRAILER_ACTIVE;
        expected[active] = L::BOOL_FALSE;
        assert_eq!(
            plan.zipped_info, expected,
            "unselected counted UTF16 ASCII profile must stay byte-identical"
        );
        assert!(plan_registry_property_update(&before, [0; 8], false, &change).is_err());
        assert!(plan_registry_property_update(&expected, previous, false, &change).is_err());
        assert!(
            plan_registry_property_update(
                &before,
                previous,
                false,
                &RegistryPropertyUpdate::default()
            )
            .is_err()
        );
        let mut broken = before.clone();
        broken[L::MAGIC.len()..L::PREFIX_BYTES].fill(0);
        assert!(plan_registry_property_update(&broken, previous, false, &change).is_err());
        for n in 0..before.len() {
            assert!(plan_registry_property_update(&before[..n], previous, false, &change).is_err());
        }
        for invalid in ["bad\nprofile".into(), "Ю".repeat(256)] {
            let p = RegistryPropertyUpdate {
                security_profile_name: Some(invalid),
                ..Default::default()
            };
            assert!(plan_registry_property_update(&before, previous, false, &p).is_err());
        }
    }

    #[test]
    fn native_file_flags_and_counted_profiles_are_exact_on_both_profiles() {
        // The seven successive native rows on each build agreed byte for
        // byte after replacing ONLY packed CAS digest and metadata UUID.
        let rows = [
          "43c29a141111111111111111111111111111111111111111a19a08000000030000000081819a307b2223222c30303030303030302d303030302d343030302d383030302d3030303030303030303061612c0a7b307d0a7d81818220",
          "43c29a141111111111111111111111111111111111111111a29a080000000a0000000081819a307b2223222c30303030303030302d303030302d343030302d383030302d3030303030303030303061612c0a7b307d0a7d81818220",
          "43c29a141111111111111111111111111111111111111111a29a080000000b0000000082819a307b2223222c30303030303030302d303030302d343030302d383030302d3030303030303030303061612c0a7b307d0a7d81818220",
          "43c29a141111111111111111111111111111111111111111a29a080000000c0000000082819a307b2223222c30303030303030302d303030302d343030302d383030302d3030303030303030303061612c0a7b307d0a7d81828220",
          "43c29a141111111111111111111111111111111111111111a29a080000000d0000000082970b22043504410442041f0440043e04440438043b044c049a307b2223222c30303030303030302d303030302d343030302d383030302d3030303030303030303061612c0a7b307d0a7d81828220",
          "43c29a141111111111111111111111111111111111111111a29a080000000e00000000829a1350726f6265202251756f746564225c506174689a307b2223222c30303030303030302d303030302d343030302d383030302d3030303030303030303061612c0a7b307d0a7d81828220",
          "43c29a141111111111111111111111111111111111111111a29a080000000f00000000829a1350726f6265202251756f746564225c506174689a307b2223222c30303030303030302d303030302d343030302d383030302d3030303030303030303061612c0a7b307d0a7d81828220",
        ].map(decode);
        let updates = [
            RegistryPropertyUpdate {
                unsafe_action_protection: Some(true),
                ..Default::default()
            },
            RegistryPropertyUpdate {
                safe_mode: Some(true),
                ..Default::default()
            },
            RegistryPropertyUpdate {
                active: Some(true),
                ..Default::default()
            },
            RegistryPropertyUpdate {
                security_profile_name: Some("ТестПрофиль".into()),
                ..Default::default()
            },
            RegistryPropertyUpdate {
                security_profile_name: Some("Probe \"Quoted\"\\Path".into()),
                ..Default::default()
            },
            RegistryPropertyUpdate {
                used_in_distributed_infobase: Some(true),
                ..Default::default()
            },
        ];
        for (index, request) in updates.iter().enumerate() {
            let epoch = (u64::try_from(index + 10).unwrap() << 32).to_be_bytes();
            let plan = plan_registry_property_update(&rows[index], epoch, false, request).unwrap();
            assert!(plan.changed, "native update {index} did not change");
            assert_eq!(plan.zipped_info, rows[index + 1], "native update {index}");
            assert_eq!(plan.used_in_distributed_infobase, index == 5);
        }
    }
}
