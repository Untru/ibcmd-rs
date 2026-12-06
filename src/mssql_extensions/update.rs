//! Native active extension property transition (no storage mutation).
use super::{ExtensionRegistryDecodeError, decode_extension_zipped_info};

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
    _previous_epoch: [u8; 8],
    distributed: bool,
    request: &RegistryPropertyUpdate,
) -> Result<RegistryPropertyPlan, RegistryUpdateError> {
    decode_extension_zipped_info(current)?;
    if request.is_empty() {
        return Err(RegistryUpdateError::MissingProperties);
    }
    // Initial read-only predecessor: the native witness below requires a
    // property transition and exact preservation of all unselected bytes.
    Ok(RegistryPropertyPlan {
        zipped_info: current.to_vec(),
        used_in_distributed_infobase: distributed,
        changed: false,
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
}
