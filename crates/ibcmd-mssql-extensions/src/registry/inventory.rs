//! Native `config extension list/info` is the active registry, not CAS XML.
use super::{
    DecodedExtensionZippedInfo, ExtensionRegistryDecodeError, decode_extension_zipped_info,
};
use crate::cas::CasHash;
use ibcmd_schema::extension_registry::{ExtensionRegistryLayout as L, SqlExtensionStorageLayout};
use std::{collections::BTreeSet, fmt::Write as _};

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
    info: DecodedExtensionZippedInfo,
}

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
        let info = decode_extension_zipped_info(zipped_info)?;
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
        })
    }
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

/// Reject ambiguous identities, exact names and same-purpose ordering slots
/// before reading or modifying a selected registry entry.
pub fn validate_native_registry_inventory(
    entries: &[NativeRegistryEntry],
) -> Result<(), RegistryInventoryError> {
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

/// Select an exact local registry name. Inactive extensions still have a
/// stored active image; `active` is a use flag, not a CAS generation selector.
pub fn named_local_active_root(
    entries: &[NativeRegistryEntry],
    name: &str,
) -> Result<Option<CasHash>, RegistryInventoryError> {
    validate_native_registry_inventory(entries)?;
    let mut folded = BTreeSet::new();
    for entry in entries {
        if !folded.insert(entry.name.trim_end_matches(' ').to_lowercase()) {
            return Err(RegistryInventoryError::Invalid(
                "ambiguous extension registry name",
            ));
        }
    }
    let Some(entry) = entries.iter().find(|entry| entry.name == name) else {
        return Ok(None);
    };
    if entry.scope != 1 || entry.distributed {
        return Err(RegistryInventoryError::Invalid(
            "unclassified nonlocal selected extension",
        ));
    }
    let root = CasHash::parse_hex(&entry.info.active_cas_root)
        .map_err(|_| RegistryInventoryError::Invalid("invalid active digest"))?;
    if root.as_bytes() == &[0; 20] {
        return Err(RegistryInventoryError::Invalid(
            "extension has no active configuration image",
        ));
    }
    Ok(Some(root))
}

/// Complete settled local extension bundle. Admit the entire registry before
/// the caller starts reading CAS images or constructing output. An inactive
/// use flag does not omit its stored active image. Preserve the registry's
/// exact names and order; never silently drop an unsupported member.
pub fn all_local_active_roots(
    entries: &[NativeRegistryEntry],
) -> Result<Vec<(String, CasHash)>, RegistryInventoryError> {
    validate_native_registry_inventory(entries)?;
    let mut folded = BTreeSet::new();
    let mut roots = Vec::new();
    roots.try_reserve_exact(entries.len()).map_err(|_| {
        RegistryInventoryError::Invalid("cannot allocate complete extension bundle inventory")
    })?;
    for entry in entries {
        if !folded.insert(entry.name.trim_end_matches(' ').to_lowercase()) {
            return Err(RegistryInventoryError::Invalid(
                "ambiguous extension registry name",
            ));
        }
        if entry.scope != 1 || entry.distributed {
            return Err(RegistryInventoryError::Invalid(
                "unclassified nonlocal extension in bundle",
            ));
        }
        let root = CasHash::parse_hex(&entry.info.active_cas_root)
            .map_err(|_| RegistryInventoryError::Invalid("invalid active digest"))?;
        if root.as_bytes() == &[0; 20] {
            return Err(RegistryInventoryError::Invalid(
                "extension has no active configuration image",
            ));
        }
        roots.push((entry.name.clone(), root));
    }
    Ok(roots)
}

/// `None` means the requested exact name is absent. An empty list is
/// `Some("")`. Validate the entire input before rendering any visible bytes.
pub fn render_native_registry(
    mut entries: Vec<NativeRegistryEntry>,
    exact_name: Option<&str>,
    windows: bool,
) -> Result<Option<String>, RegistryInventoryError> {
    validate_native_registry_inventory(&entries)?;
    entries.sort_by_key(|entry| (entry.purpose, entry.order));
    if let Some(name) = exact_name {
        entries.retain(|entry| entry.name == name);
        if entries.is_empty() {
            return Ok(None);
        }
    }
    let mut output = String::new();
    for entry in entries {
        let digest = CasHash::parse_hex(&entry.info.active_cas_root)
            .map_err(|_| RegistryInventoryError::Invalid("invalid active digest"))?;
        let purpose = L::purpose_name(u32::from(entry.purpose)).expect("validated purpose");
        let scope = L::scope_name(u32::from(entry.scope)).expect("validated scope");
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
                quoted(&ibcmd_1c_text::encode_base64(digest.as_bytes())),
            ),
        ] {
            writeln!(output, "{label:<29}: {value}").expect("String write");
        }
        output.push('\n');
    }
    if !output.is_empty() {
        output.push_str(if windows { "\r\n" } else { "\n" });
    }
    Ok(Some(output))
}
