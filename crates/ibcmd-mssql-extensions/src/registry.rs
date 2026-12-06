//! Pure registry envelopes measured independently on File and SQL.
use std::ops::Range;
mod inventory;
mod update;
use ibcmd_schema::extension_registry::ExtensionRegistryLayout as L;
pub use ibcmd_schema::extension_registry::{ExtensionServiceIndexProfile, ExtensionServiceRole};
pub use inventory::{
    NativeRegistryEntry, RegistryInventoryError, all_local_active_roots, named_local_active_root,
    render_native_registry, validate_native_registry_inventory,
};
pub use update::{
    FileRegistryEpoch, RegistryPropertyPlan, RegistryPropertyUpdate, RegistryUpdateError,
    file_registry_update_epoch, plan_registry_property_update,
};
pub fn empty_file_master_node(value: &str) -> bool {
    value == L::EMPTY_FILE_MASTER_NODE
}
pub fn file_registry_number(name: &str, value: u32) -> bool {
    L::file_number(name, value)
}
const EXTENSION_INFO_MAGIC_8_3_27: [u8; 4] = L::MAGIC;
const ENVELOPE_PREFIX_BYTES: usize = L::PREFIX_BYTES;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedExtensionZippedInfo {
    pub active_cas_root: String,
    pub version: String,
    pub active: bool,
    pub safe_mode: bool,
    pub security_profile_name: String,
    pub unsafe_action_protection: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtensionRegistryDecodeError {
    Truncated { actual: usize, minimum: usize },
    UnsupportedMagic([u8; 4]),
    UnsupportedEnvelopeHeader,
    UnsupportedMetadataEncoding(u8),
    InvalidMetadataLength,
    UnsupportedSecurityProfileEncoding(u8),
    InvalidSecurityProfileLength,
    InvalidSecurityProfileEncoding,
    UnsupportedBoolean { field: &'static str, value: u8 },
    UnsupportedTrailer,
    InvalidVersionEncoding,
    InvalidUtf8Version,
    UnsupportedPurpose(i64),
    UnsupportedScope(i64),
    InvalidHex,
    InvalidRegistryIdLength(usize),
}

impl std::fmt::Display for ExtensionRegistryDecodeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { actual, minimum } => write!(
                formatter,
                "8.3.27 _ExtensionZippedInfo is truncated: {actual} bytes, need at least {minimum}"
            ),
            Self::UnsupportedMagic(actual) => write!(
                formatter,
                "unsupported _ExtensionZippedInfo magic {:02x?}; expected 8.3.27 magic {:02x?}",
                actual, EXTENSION_INFO_MAGIC_8_3_27
            ),
            Self::UnsupportedEnvelopeHeader => {
                formatter.write_str("unsupported 8.3.27 _ExtensionZippedInfo envelope header")
            }
            Self::UnsupportedMetadataEncoding(value) => {
                write!(
                    formatter,
                    "unsupported extension metadata encoding marker 0x{value:02x}"
                )
            }
            Self::InvalidMetadataLength => {
                formatter.write_str("extension metadata length exceeds the registry body")
            }
            Self::UnsupportedSecurityProfileEncoding(value) => write!(
                formatter,
                "unsupported security-profile-name encoding marker 0x{value:02x}"
            ),
            Self::InvalidSecurityProfileLength => {
                formatter.write_str("security-profile-name length exceeds the registry body")
            }
            Self::InvalidSecurityProfileEncoding => {
                formatter.write_str("invalid security-profile-name string encoding")
            }
            Self::UnsupportedBoolean { field, value } => {
                write!(formatter, "unsupported {field} marker 0x{value:02x}")
            }
            Self::UnsupportedTrailer => {
                formatter.write_str("unsupported extension registry trailer")
            }
            Self::InvalidVersionEncoding => {
                formatter.write_str("invalid trailing extension version encoding")
            }
            Self::InvalidUtf8Version => formatter.write_str("extension version is not UTF-8"),
            Self::UnsupportedPurpose(value) => {
                write!(formatter, "unsupported _ExtensionUsePurpose value {value}")
            }
            Self::UnsupportedScope(value) => {
                write!(formatter, "unsupported _ExtensionScope value {value}")
            }
            Self::InvalidHex => formatter.write_str("invalid SQL binary hex value"),
            Self::InvalidRegistryIdLength(actual) => write!(
                formatter,
                "invalid _ExtensionsInfo._IDRRef length {actual}; expected 16 bytes"
            ),
        }
    }
}

impl std::error::Error for ExtensionRegistryDecodeError {}

/// Decode the bounded measured registry envelope (8.3.27 and 8.5.1).
///
/// The first 20 bytes after the platform marker are the active ConfigCAS SHA-1
/// root. The parser then validates the evidenced fixed header, UTF-8/UTF-16LE
/// metadata field, exact version position, and fixed trailer. Unknown bodies
/// fail closed.
pub fn decode_extension_zipped_info(
    bytes: &[u8],
) -> std::result::Result<DecodedExtensionZippedInfo, ExtensionRegistryDecodeError> {
    Ok(decode_extension_envelope(bytes)?.0)
}

/// Independent File controls establish the same security and string layout
/// as SQL. Unknown envelope tags and encodings still fail.
pub fn decode_file_extension_zipped_info(
    bytes: &[u8],
) -> std::result::Result<DecodedExtensionZippedInfo, ExtensionRegistryDecodeError> {
    decode_extension_zipped_info(bytes)
}

/// Existing direct publication/adoption paths were measured only for this
/// exact empty wire field. Inventory decoding broader string values does not
/// expand a write admission contract. Call after complete envelope decoding.
pub fn has_empty_security_profile_marker(bytes: &[u8]) -> bool {
    bytes.get(ENVELOPE_PREFIX_BYTES + L::SECURITY_PROFILE) == Some(&L::EMPTY_STRING_MARKER)
}

/// Exact encoded Version range, derived by the same complete decoder. A
/// variable security profile shifts the following metadata and Version fields.
pub fn extension_registry_version_range(
    bytes: &[u8],
) -> std::result::Result<Range<usize>, ExtensionRegistryDecodeError> {
    Ok(decode_extension_envelope(bytes)?.1)
}

fn decode_extension_envelope(
    bytes: &[u8],
) -> std::result::Result<(DecodedExtensionZippedInfo, Range<usize>), ExtensionRegistryDecodeError> {
    const TRAILER_BYTES: usize = L::TRAILER_BYTES;
    let minimum = ENVELOPE_PREFIX_BYTES + L::MIN_BODY_HEADER_BYTES + TRAILER_BYTES + 1;
    if bytes.len() < minimum {
        return Err(ExtensionRegistryDecodeError::Truncated {
            actual: bytes.len(),
            minimum,
        });
    }
    let magic: [u8; 4] = bytes[..L::MAGIC.len()]
        .try_into()
        .expect("checked slice length");
    if magic != EXTENSION_INFO_MAGIC_8_3_27 {
        return Err(ExtensionRegistryDecodeError::UnsupportedMagic(magic));
    }

    let body = &bytes[ENVELOPE_PREFIX_BYTES..];
    let unsafe_action_protection =
        L::unsafe_action_protection(&body[..L::UNSAFE_ENABLED_HEADER.len()])
            .ok_or(ExtensionRegistryDecodeError::UnsupportedEnvelopeHeader)?;
    let safe_mode = decode_bool("safe-mode", body[L::SAFE_MODE])?;
    let trailer_start = body.len() - TRAILER_BYTES;
    let (security_profile_name, profile_width) =
        decode_security_profile(&body[L::SECURITY_PROFILE..trailer_start])?;
    let metadata_start = L::SECURITY_PROFILE + profile_width;
    let (_, metadata_width) = decode_counted_string(&body[metadata_start..trailer_start])?;
    let metadata_end = metadata_start + metadata_width;
    let version = decode_exact_version(&body[metadata_end..trailer_start])?;
    let trailer = &body[trailer_start..];
    if trailer[L::TRAILER_END] != 0x20 || !matches!(trailer[L::TRAILER_FLAG], 0x81 | 0x82) {
        return Err(ExtensionRegistryDecodeError::UnsupportedTrailer);
    }
    let active = decode_bool("active", trailer[L::TRAILER_ACTIVE])?;

    let decoded = DecodedExtensionZippedInfo {
        active_cas_root: hex_lower(&bytes[L::MAGIC.len()..ENVELOPE_PREFIX_BYTES]),
        version,
        active,
        safe_mode,
        security_profile_name,
        unsafe_action_protection,
    };
    Ok((
        decoded,
        ENVELOPE_PREFIX_BYTES + metadata_end..ENVELOPE_PREFIX_BYTES + trailer_start,
    ))
}

fn decode_security_profile(
    field: &[u8],
) -> std::result::Result<(String, usize), ExtensionRegistryDecodeError> {
    if field.first() == Some(&L::EMPTY_STRING_MARKER) {
        return Ok((String::new(), 1));
    }
    decode_counted_string(field).map_err(|error| match error {
        ExtensionRegistryDecodeError::UnsupportedMetadataEncoding(value) => {
            ExtensionRegistryDecodeError::UnsupportedSecurityProfileEncoding(value)
        }
        ExtensionRegistryDecodeError::InvalidMetadataLength => {
            ExtensionRegistryDecodeError::InvalidSecurityProfileLength
        }
        _ => ExtensionRegistryDecodeError::InvalidSecurityProfileEncoding,
    })
}

/// A STRING8 or STRING16 prefix and its exact counted payload. The caller
/// supplies only bytes preceding the fixed trailer.
fn decode_counted_string(
    field: &[u8],
) -> std::result::Result<(String, usize), ExtensionRegistryDecodeError> {
    let [encoding, units, ..] = field else {
        return Err(ExtensionRegistryDecodeError::InvalidMetadataLength);
    };
    let width = match *encoding {
        L::UTF8_MARKER => 1,
        L::UTF16_MARKER => 2,
        value => {
            return Err(ExtensionRegistryDecodeError::UnsupportedMetadataEncoding(
                value,
            ));
        }
    };
    let end = L::COUNTED_STRING_HEADER_BYTES + usize::from(*units) * width;
    let payload = field
        .get(L::COUNTED_STRING_HEADER_BYTES..end)
        .ok_or(ExtensionRegistryDecodeError::InvalidMetadataLength)?;
    Ok((validate_metadata_payload(*encoding, payload)?, end))
}

fn decode_bool(
    field: &'static str,
    value: u8,
) -> std::result::Result<bool, ExtensionRegistryDecodeError> {
    match value {
        0x81 => Ok(false),
        0x82 => Ok(true),
        value => Err(ExtensionRegistryDecodeError::UnsupportedBoolean { field, value }),
    }
}

fn validate_metadata_payload(
    discriminator: u8,
    payload: &[u8],
) -> std::result::Result<String, ExtensionRegistryDecodeError> {
    match discriminator {
        0x9a => std::str::from_utf8(payload)
            .map(str::to_owned)
            .map_err(|_| ExtensionRegistryDecodeError::InvalidUtf8Version),
        0x97 => {
            let units = payload
                .chunks_exact(2)
                .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
                .collect::<Vec<_>>();
            String::from_utf16(&units).map_err(|_| ExtensionRegistryDecodeError::InvalidUtf8Version)
        }
        value => Err(ExtensionRegistryDecodeError::UnsupportedMetadataEncoding(
            value,
        )),
    }
}

fn decode_exact_version(field: &[u8]) -> std::result::Result<String, ExtensionRegistryDecodeError> {
    if field == [0x81] {
        return Ok(String::new());
    }
    if field.len() < 2 || field[0] != 0x9a {
        return Err(ExtensionRegistryDecodeError::InvalidVersionEncoding);
    }
    let length = usize::from(field[1]);
    if field.len() != length + 2 {
        return Err(ExtensionRegistryDecodeError::InvalidVersionEncoding);
    }
    std::str::from_utf8(&field[2..])
        .map(str::to_owned)
        .map_err(|_| ExtensionRegistryDecodeError::InvalidUtf8Version)
}

fn hex_lower(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for byte in bytes {
        write!(out, "{byte:02x}").expect("String write");
    }
    out
}

#[cfg(test)]
mod tests;
