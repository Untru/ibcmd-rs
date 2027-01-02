//! Native `config extension list/info` is the active registry, not CAS XML.
use super::{
    ExtensionRegistryDecodeError, decode_bool, decode_exact_version, validate_metadata_payload,
};
use ibcmd_schema::extension_registry::{ExtensionRegistryLayout as L, SqlExtensionStorageLayout};
use std::{collections::BTreeSet, fmt::Write as _};

/// The display reader knows a variable security profile. Keep this separate
/// from the old publication decoder: understanding a property is not write
/// admission and does not authorize changing security settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DisplayEnvelope {
    pub(super) digest: [u8; L::DIGEST_BYTES],
    pub(super) version: String,
    pub(super) active: bool,
    pub(super) safe_mode: bool,
    pub(super) security_profile_name: String,
    pub(super) unsafe_action_protection: bool,
}

pub(super) fn decode_display_envelope(
    bytes: &[u8],
) -> Result<DisplayEnvelope, ExtensionRegistryDecodeError> {
    let minimum = L::PREFIX_BYTES + L::MIN_BODY_HEADER_BYTES + L::TRAILER_BYTES + 1;
    if bytes.len() < minimum {
        return Err(ExtensionRegistryDecodeError::Truncated {
            actual: bytes.len(),
            minimum,
        });
    }
    let magic: [u8; L::MAGIC.len()] = bytes[..L::MAGIC.len()].try_into().expect("checked size");
    if magic != L::MAGIC {
        return Err(ExtensionRegistryDecodeError::UnsupportedMagic(magic));
    }
    let digest = bytes[L::MAGIC.len()..L::PREFIX_BYTES]
        .try_into()
        .expect("measured digest");
    let body = &bytes[L::PREFIX_BYTES..];
    let unsafe_action_protection = L::unsafe_action_protection(&body[..L::CURRENT_HEADER.len()])
        .ok_or(ExtensionRegistryDecodeError::UnsupportedEnvelopeHeader)?;
    let safe_mode = decode_bool("safe-mode", body[L::SAFE_MODE])?;
    let trailer_start = body.len() - L::TRAILER_BYTES;
    let prefix = &body[..trailer_start];
    let (security_profile_name, profile_width) = decode_security_profile(
        prefix
            .get(L::SECURITY_PROFILE..)
            .ok_or(ExtensionRegistryDecodeError::InvalidMetadataLength)?,
    )?;
    let metadata_start = L::SECURITY_PROFILE + profile_width;
    let (_, metadata_width) = decode_counted_string(
        prefix
            .get(metadata_start..)
            .ok_or(ExtensionRegistryDecodeError::InvalidMetadataLength)?,
    )?;
    let version = decode_exact_version(
        prefix
            .get(metadata_start + metadata_width..)
            .ok_or(ExtensionRegistryDecodeError::InvalidMetadataLength)?,
    )?;
    let trailer = &body[trailer_start..];
    if trailer[L::TRAILER_END] != 0x20 || !matches!(trailer[L::TRAILER_FLAG], 0x81 | 0x82) {
        return Err(ExtensionRegistryDecodeError::UnsupportedTrailer);
    }
    let active = decode_bool("active", trailer[L::TRAILER_ACTIVE])?;
    Ok(DisplayEnvelope {
        digest,
        version,
        active,
        safe_mode,
        security_profile_name,
        unsafe_action_protection,
    })
}

pub(super) fn decode_security_profile(
    field: &[u8],
) -> Result<(String, usize), ExtensionRegistryDecodeError> {
    if field.first() == Some(&L::EMPTY_STRING_MARKER) {
        Ok((String::new(), 1))
    } else {
        decode_counted_string(field)
    }
}

fn decode_counted_string(field: &[u8]) -> Result<(String, usize), ExtensionRegistryDecodeError> {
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

#[derive(Debug)]
pub enum RegistryInventoryError {
    Decode(ExtensionRegistryDecodeError),
    Invalid(&'static str),
}

impl std::fmt::Display for RegistryInventoryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Decode(error) => std::fmt::Display::fmt(error, f),
            Self::Invalid(reason) => write!(f, "extension inventory: {reason}"),
        }
    }
}
impl std::error::Error for RegistryInventoryError {}
impl From<ExtensionRegistryDecodeError> for RegistryInventoryError {
    fn from(error: ExtensionRegistryDecodeError) -> Self {
        Self::Decode(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeRegistryEntry {
    id: [u8; 16],
    name: String,
    order: u32,
    purpose: u8,
    scope: u8,
    distributed: bool,
    info: DisplayEnvelope,
    empty_profile_marker: bool,
}

type FileStageAddress = ([u8; 16], Option<[u8; L::DIGEST_BYTES]>);

impl NativeRegistryEntry {
    pub fn from_fields(
        id: [u8; 16],
        name: String,
        order: i64,
        purpose: i64,
        scope: i64,
        distributed: bool,
        zipped_info: &[u8],
    ) -> Result<Self, RegistryInventoryError> {
        if id == [0; 16] {
            return Err(RegistryInventoryError::Invalid("empty registry identity"));
        }
        if name.is_empty()
            || name.encode_utf16().count() > SqlExtensionStorageLayout::EXTENSION_NAME_UTF16_UNITS
        {
            return Err(RegistryInventoryError::Invalid(
                "invalid extension name length",
            ));
        }
        let order = u32::try_from(order)
            .ok()
            .filter(|value| L::file_number("_EXTENSIONORDER", *value))
            .ok_or(RegistryInventoryError::Invalid("invalid extension order"))?;
        let purpose = u8::try_from(purpose)
            .ok()
            .filter(|value| L::file_number("_EXTENSIONUSEPURPOSE", u32::from(*value)))
            .ok_or(ExtensionRegistryDecodeError::UnsupportedPurpose(purpose))?;
        let scope = u8::try_from(scope)
            .ok()
            .filter(|value| L::file_number("_EXTENSIONSCOPE", u32::from(*value)))
            .ok_or(ExtensionRegistryDecodeError::UnsupportedScope(scope))?;
        let info = decode_display_envelope(zipped_info)?;
        // The observed native quoting doubles quotes and keeps backslashes.
        // Multiline/control-character properties are not a measured field format.
        if [&name, &info.version, &info.security_profile_name]
            .into_iter()
            .any(|value| value.chars().any(char::is_control))
        {
            return Err(RegistryInventoryError::Invalid(
                "unclassified control character in registry string",
            ));
        }
        Ok(Self {
            id,
            name,
            order,
            purpose,
            scope,
            distributed,
            info,
            empty_profile_marker: zipped_info.get(L::PREFIX_BYTES + L::SECURITY_PROFILE)
                == Some(&L::EMPTY_STRING_MARKER),
        })
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// A first File import has a namespace before it has an active digest.
    /// Do not let that marker become an address for active reads or writes.
    pub(crate) fn file_stage_address(&self) -> Result<FileStageAddress, RegistryInventoryError> {
        let digest = self.info.digest;
        // A fresh import has purpose 1 even for Patch and AddOn. A restage
        // keeps the installed purpose until apply, along with its active CAS.
        let fresh = digest == [0; L::DIGEST_BYTES];
        if self.scope != 1
            || (fresh && self.purpose != 1)
            || self.distributed
            || !self.empty_profile_marker
        {
            return Err(RegistryInventoryError::Invalid(
                "unclassified File stage owner",
            ));
        }
        Ok((self.id, (!fresh).then_some(digest)))
    }

    pub(crate) fn to_json(&self) -> serde_json::Value {
        let purpose = L::purpose_name(u32::from(self.purpose)).unwrap_or("unknown");
        let scope = L::scope_name(u32::from(self.scope)).unwrap_or("unknown");
        serde_json::json!({
            "name": self.name,
            "version": self.info.version,
            "active": self.info.active,
            "purpose": purpose,
            "safeMode": self.info.safe_mode,
            "securityProfileName": self.info.security_profile_name,
            "unsafeActionProtection": self.info.unsafe_action_protection,
            "usedInDistributedInfobase": self.distributed,
            "scope": scope,
            "order": self.order,
            "hashSum": ibcmd_1c_text::encode_base64(&self.info.digest),
        })
    }
}

/// Complete existing ordinary-local staging identities, without generating
/// registration data or changing the original envelope. Named security
/// profiles and other unmeasured registry scopes remain read-only.
pub(crate) fn local_stage_members(
    entries: &[NativeRegistryEntry],
) -> Result<Vec<(String, [u8; 16], [u8; L::DIGEST_BYTES])>, RegistryInventoryError> {
    let roots = all_local_active_digests(entries)?;
    let mut result = Vec::new();
    for (name, digest) in roots {
        let entry = entries
            .iter()
            .find(|entry| entry.name == name)
            .expect("complete validated inventory");
        if !entry.empty_profile_marker || !entry.info.security_profile_name.is_empty() {
            return Err(RegistryInventoryError::Invalid(
                "named security profile staging is not measured",
            ));
        }
        result.push((name, entry.id, digest));
    }
    Ok(result)
}

fn quoted(value: &str) -> String {
    if value.is_empty() {
        String::new()
    } else {
        format!("\"{}\"", value.replace('"', "\"\""))
    }
}

fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

/// `None` means the requested exact name is absent. An empty list is
/// `Some("")`. Validate the entire input before rendering any visible bytes.
pub fn render_native_registry(
    mut entries: Vec<NativeRegistryEntry>,
    exact_name: Option<&str>,
    windows: bool,
) -> Result<Option<String>, RegistryInventoryError> {
    validate_inventory(&entries)?;
    entries.sort_by_key(|entry| (entry.purpose, entry.order));
    if let Some(name) = exact_name {
        entries.retain(|entry| entry.name == name);
        if entries.is_empty() {
            return Ok(None);
        }
    }
    let mut output = String::new();
    for entry in entries {
        let purpose = L::purpose_name(u32::from(entry.purpose)).expect("validated purpose");
        let scope = L::scope_name(u32::from(entry.scope)).expect("validated scope");
        render_entry(&mut output, &entry, purpose, scope);
    }
    if !output.is_empty() {
        output.push_str(if windows { "\r\n" } else { "\n" });
    }
    Ok(Some(output))
}

fn validate_inventory(entries: &[NativeRegistryEntry]) -> Result<(), RegistryInventoryError> {
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut orders = BTreeSet::new();
    for entry in entries {
        if !ids.insert(entry.id)
            || !names.insert(&entry.name)
            || !orders.insert((entry.purpose, entry.order))
        {
            return Err(RegistryInventoryError::Invalid(
                "ambiguous duplicate registry entry",
            ));
        }
    }
    Ok(())
}

/// Select the exact local address without interpreting or changing the
/// registry's opaque security/activation fields. The use flag does not
/// discard a stored active image.
pub fn named_local_active_digest(
    entries: &[NativeRegistryEntry],
    name: &str,
) -> Result<Option<[u8; L::DIGEST_BYTES]>, RegistryInventoryError> {
    validate_unambiguous_inventory(entries)?;
    let Some(entry) = entries.iter().find(|entry| entry.name == name) else {
        return Ok(None);
    };
    Ok(Some(local_active_digest(entry, false)?))
}

/// Local property updates may explicitly change the distributed-use flag,
/// without making distributed images admissible to other operations.
pub(crate) fn named_local_active_digest_for_update(
    entries: &[NativeRegistryEntry],
    name: &str,
) -> Result<Option<[u8; L::DIGEST_BYTES]>, RegistryInventoryError> {
    if entries.iter().any(|entry| entry.scope != 1) {
        return Err(RegistryInventoryError::Invalid(
            "unclassified local registry scope",
        ));
    }
    validate_unambiguous_inventory(entries)?;
    let Some(entry) = entries.iter().find(|entry| entry.name == name) else {
        return Ok(None);
    };
    Ok(Some(local_active_digest(entry, true)?))
}

fn validate_unambiguous_inventory(
    entries: &[NativeRegistryEntry],
) -> Result<(), RegistryInventoryError> {
    validate_inventory(entries)?;
    let mut folded = BTreeSet::new();
    for entry in entries {
        if !folded.insert(entry.name.trim_end_matches(' ').to_lowercase()) {
            return Err(RegistryInventoryError::Invalid(
                "ambiguous extension registry name",
            ));
        }
    }
    Ok(())
}

fn local_active_digest(
    entry: &NativeRegistryEntry,
    admit_distributed: bool,
) -> Result<[u8; L::DIGEST_BYTES], RegistryInventoryError> {
    if entry.scope != 1
        || (!admit_distributed && entry.distributed)
        || entry.info.digest == [0; L::DIGEST_BYTES]
    {
        return Err(RegistryInventoryError::Invalid(
            "selected extension has no classified local active CAS image",
        ));
    }
    Ok(entry.info.digest)
}

/// A complete bundle refuses any unclassified peer; it never filters a
/// registered extension out and publishes a partial directory.
pub fn all_local_active_digests(
    entries: &[NativeRegistryEntry],
) -> Result<Vec<(String, [u8; L::DIGEST_BYTES])>, RegistryInventoryError> {
    validate_unambiguous_inventory(entries)?;
    let mut roots = entries
        .iter()
        .map(|entry| Ok((entry.name.clone(), local_active_digest(entry, false)?)))
        .collect::<Result<Vec<_>, RegistryInventoryError>>()?;
    roots.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(roots)
}

fn render_entry(output: &mut String, entry: &NativeRegistryEntry, purpose: &str, scope: &str) {
    for (label, value) in [
        ("name", quoted(&entry.name)),
        ("version", quoted(&entry.info.version)),
        ("active", yes_no(entry.info.active).into()),
        ("purpose", purpose.into()),
        ("safe-mode", yes_no(entry.info.safe_mode).into()),
        (
            "security-profile-name",
            quoted(&entry.info.security_profile_name),
        ),
        (
            "unsafe-action-protection",
            yes_no(entry.info.unsafe_action_protection).into(),
        ),
        (
            "used-in-distributed-infobase",
            yes_no(entry.distributed).into(),
        ),
        ("scope", scope.into()),
        (
            "hash-sum",
            quoted(&ibcmd_1c_text::encode_base64(&entry.info.digest)),
        ),
    ] {
        writeln!(output, "{label:<29}: {value}").expect("String write");
    }
    output.push('\n');
}

#[cfg(test)]
pub(crate) fn display_fixture(enabled: bool, security: &str) -> Vec<u8> {
    let mut bytes = L::MAGIC.to_vec();
    bytes.extend([7; L::DIGEST_BYTES]);
    let mut body = if enabled {
        L::UNSAFE_ENABLED_HEADER
    } else {
        L::UNSAFE_DISABLED_HEADER
    }
    .to_vec();
    body.resize(L::SAFE_MODE, 0);
    body.push(0x82);
    if security.is_empty() {
        body.push(L::EMPTY_STRING_MARKER);
    } else {
        let units = security.encode_utf16().collect::<Vec<_>>();
        body.extend([L::UTF16_MARKER, units.len() as u8]);
        for unit in units {
            body.extend(unit.to_le_bytes());
        }
    }
    body.extend([L::UTF8_MARKER, 2, b'{', b'}']);
    body.extend([L::UTF8_MARKER, 3, b'1', b'.', b'0']);
    body.extend([0x82, 0x81, 0x20]);
    bytes.extend(body);
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_restage_retains_the_installed_purpose_and_digest() {
        let mut blob = display_fixture(true, "");
        let parse = |purpose, bytes: &[u8]| {
            NativeRegistryEntry::from_fields([1; 16], "E".into(), 1, purpose, 1, false, bytes)
        };
        for purpose in [0, 1, 2] {
            let entry = parse(purpose, &blob).unwrap();
            assert_eq!(
                entry.file_stage_address().unwrap(),
                ([1; 16], Some([7; L::DIGEST_BYTES]))
            );
        }
        assert!(parse(3, &blob).is_err());
        blob[L::MAGIC.len()..L::PREFIX_BYTES].fill(0);
        for purpose in [0, 1, 2] {
            let entry = parse(purpose, &blob).unwrap();
            assert_eq!(entry.file_stage_address().is_ok(), purpose == 1);
        }
    }

    #[test]
    fn native_read_only_inventory_decodes_measured_flag_and_variable_security_without_changing_write_reader()
     {
        let bytes = display_fixture(false, "Профиль");
        let info = decode_display_envelope(&bytes).unwrap();
        assert!(!info.unsafe_action_protection);
        assert!(info.safe_mode && info.active);
        assert_eq!(info.security_profile_name, "Профиль");
        assert_eq!(info.version, "1.0");
        assert!(super::super::decode_extension_zipped_info(&bytes).is_err());
        let clean = display_fixture(true, "");
        assert!(
            decode_display_envelope(&clean)
                .unwrap()
                .unsafe_action_protection
        );
        for size in 0..clean.len() {
            assert!(decode_display_envelope(&clean[..size]).is_err(), "{size}");
        }
        let mut invalid = clean;
        invalid.push(42);
        assert!(decode_display_envelope(&invalid).is_err());
    }

    #[test]
    fn native_inventory_exact_lookup_and_ambiguity_are_not_partial_output() {
        let blob = display_fixture(true, "");
        let first =
            NativeRegistryEntry::from_fields([1; 16], "E".into(), 1, 1, 1, false, &blob).unwrap();
        let second =
            NativeRegistryEntry::from_fields([2; 16], "E2".into(), 0, 0, 1, false, &blob).unwrap();
        let listed = render_native_registry(vec![first.clone(), second], None, false)
            .unwrap()
            .unwrap();
        assert!(listed.find("\"E2\"").unwrap() < listed.find("\"E\"").unwrap());
        assert!(
            render_native_registry(vec![first.clone()], Some("e"), false)
                .unwrap()
                .is_none()
        );
        assert!(render_native_registry(vec![first.clone(), first], None, false).is_err());
    }

    #[test]
    fn complete_active_bundle_never_filters_an_unclassified_peer() {
        let blob = display_fixture(true, "");
        let first =
            NativeRegistryEntry::from_fields([1; 16], "E".into(), 1, 1, 1, false, &blob).unwrap();
        let second =
            NativeRegistryEntry::from_fields([2; 16], "F".into(), 2, 1, 1, false, &blob).unwrap();
        assert_eq!(
            all_local_active_digests(&[second.clone(), first.clone()]).unwrap(),
            [
                ("E".into(), [7; L::DIGEST_BYTES]),
                ("F".into(), [7; L::DIGEST_BYTES])
            ]
        );
        assert!(all_local_active_digests(&[]).unwrap().is_empty());
        for peer in [
            NativeRegistryEntry {
                scope: 2,
                ..second.clone()
            },
            NativeRegistryEntry {
                distributed: true,
                ..second.clone()
            },
            NativeRegistryEntry {
                name: "e ".into(),
                ..second.clone()
            },
            NativeRegistryEntry {
                id: first.id,
                ..second.clone()
            },
        ] {
            assert!(all_local_active_digests(&[first.clone(), peer]).is_err());
        }
        let mut pending = second;
        pending.info.digest.fill(0);
        assert!(all_local_active_digests(&[first.clone(), pending.clone()]).is_err());
        assert_eq!(
            named_local_active_digest(&[first, pending], "E").unwrap(),
            Some([7; L::DIGEST_BYTES])
        );
    }
}
