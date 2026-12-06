//! Native active extension property transition (no storage mutation).
use super::{ExtensionRegistryDecodeError, decode_extension_zipped_info, decode_security_profile};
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
    let before = decode_extension_zipped_info(current)?;
    if request.is_empty() {
        return Err(RegistryUpdateError::MissingProperties);
    }
    if current[L::MAGIC.len()..L::PREFIX_BYTES]
        .iter()
        .all(|b| *b == 0)
    {
        return Err(RegistryUpdateError::NoActiveImage);
    }
    let epoch_range =
        L::PREFIX_BYTES + L::PRIOR_ROW_VERSION.start..L::PREFIX_BYTES + L::PRIOR_ROW_VERSION.end;
    if previous_epoch == [0; 8] || current[epoch_range.clone()] >= previous_epoch[..] {
        return Err(RegistryUpdateError::InvalidEpoch);
    }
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
    let decoded = decode_extension_zipped_info(&bytes)?;
    if decoded.active_cas_root != before.active_cas_root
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

    #[test]
    fn file_epoch_uses_selected_previous_version_and_held_object_counter() {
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
        let mut malformed = old;
        malformed[12] = 1;
        assert!(file_registry_update_epoch(malformed, 9).is_err());
    }

    #[test]
    fn refuses_corruption_stale_epoch_and_invalid_profile_and_preserves_repeat() {
        let before = super::super::tests::envelope(L::UNSAFE_ENABLED_HEADER, true);
        let request = RegistryPropertyUpdate {
            safe_mode: Some(true),
            ..Default::default()
        };
        let unchanged =
            plan_registry_property_update(&before, 5u64.to_be_bytes(), false, &request).unwrap();
        assert!(!unchanged.changed);
        assert_eq!(unchanged.zipped_info, before);
        let mut changed = RegistryPropertyUpdate {
            safe_mode: Some(false),
            ..Default::default()
        };
        assert!(plan_registry_property_update(&before, [0; 8], false, &changed).is_err());
        let mut invalid = before.clone();
        invalid.truncate(invalid.len() - 1);
        assert!(
            plan_registry_property_update(&invalid, 5u64.to_be_bytes(), false, &changed).is_err()
        );
        for bad in ["bad\nprofile".into(), "Ю".repeat(256)] {
            changed.security_profile_name = Some(bad);
            assert!(
                plan_registry_property_update(&before, 5u64.to_be_bytes(), false, &changed)
                    .is_err()
            );
        }
        changed.security_profile_name = Some("NewProfile".into());
        let plan =
            plan_registry_property_update(&before, 5u64.to_be_bytes(), false, &changed).unwrap();
        assert!(plan.changed);
        let before_version = super::super::extension_registry_version_range(&before).unwrap();
        let after_version =
            super::super::extension_registry_version_range(&plan.zipped_info).unwrap();
        assert_eq!(&before[before_version], &plan.zipped_info[after_version]);
        let repeat =
            plan_registry_property_update(&plan.zipped_info, 6u64.to_be_bytes(), false, &changed)
                .unwrap();
        assert!(!repeat.changed);
        assert_eq!(repeat.zipped_info, plan.zipped_info);
    }
}
