//! Pure registry-rooted configuration CAS graph; no database transport.
use flate2::{Decompress, FlushDecompress, Status};
use ibcmd_core::artifact::StorageProfileId;
use ibcmd_core::storage::{
    CompressionKind, MAX_STORAGE_ENTRIES, MAX_STORAGE_IMAGE_RETAINED_BYTES,
    MAX_STORAGE_PAYLOAD_BYTES, MultipartIdentity, OpaqueStorageMetadata, StorageBuildError,
    StorageEntry, StorageImage, StorageKey, StorageName, StorageOrigin, StoragePayloads,
    StorageProvenance,
};
use sha1::{Digest, Sha1};
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt::{self, Display, Formatter};
const CAS_HASH_BYTES: usize = 20;
const CAS_HASH_HEX_CHARS: usize = CAS_HASH_BYTES * 2;
pub const MAX_CAS_MANIFEST_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_CAS_FETCH_PACKED_BYTES: usize = MAX_STORAGE_IMAGE_RETAINED_BYTES / 2;
/// Exact SHA-1 identity used as a `ConfigCAS.FileName`.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct CasHash([u8; CAS_HASH_BYTES]);

impl CasHash {
    pub fn parse_hex(value: &str) -> std::result::Result<Self, CasGraphError> {
        if value.len() != CAS_HASH_HEX_CHARS || !value.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(CasGraphError::InvalidHash(value.to_owned()));
        }
        let mut bytes = [0_u8; CAS_HASH_BYTES];
        for (index, pair) in value.as_bytes().chunks_exact(2).enumerate() {
            bytes[index] = (hex_value(pair[0]).expect("validated hex") << 4)
                | hex_value(pair[1]).expect("validated hex");
        }
        Ok(Self(bytes))
    }

    #[expect(dead_code, reason = "moved verbatim in #559; cleanup later")]
    fn from_base64(value: &str) -> std::result::Result<Self, CasGraphError> {
        let decoded = ibcmd_1c_text::decode_base64_mime_lenient(value).ok_or_else(|| {
            CasGraphError::InvalidManifest("invalid CAS digest base64".to_owned())
        })?;
        let bytes: [u8; CAS_HASH_BYTES] = decoded.try_into().map_err(|decoded: Vec<u8>| {
            CasGraphError::InvalidManifest(format!(
                "CAS digest has {} bytes instead of {CAS_HASH_BYTES}",
                decoded.len()
            ))
        })?;
        Ok(Self(bytes))
    }

    pub fn for_packed_bytes(bytes: &[u8]) -> Self {
        Self(Sha1::digest(bytes).into())
    }

    pub fn to_hex(self) -> String {
        let mut output = String::with_capacity(CAS_HASH_HEX_CHARS);
        for byte in self.0 {
            use std::fmt::Write as _;
            write!(output, "{byte:02x}").expect("writing to String cannot fail");
        }
        output
    }

    pub const fn as_bytes(&self) -> &[u8; CAS_HASH_BYTES] {
        &self.0
    }
}

impl Display for CasHash {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.to_hex())
    }
}

/// One assembled physical CAS row. Multipart SQL rows are joined by the
/// existing bounded BCP reader before reaching this boundary.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CasStorageRow {
    pub hash: CasHash,
    pub packed: Vec<u8>,
}

impl CasStorageRow {
    pub fn new(hash: CasHash, packed: Vec<u8>) -> Self {
        Self { hash, packed }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CasManifestEntry {
    pub logical_name: String,
    pub content_hash: CasHash,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CasManifest {
    entries: Vec<CasManifestEntry>,
    identity: crate::mssql_extension_stage::ConfigInfoIdentity,
}

impl CasManifest {
    pub fn decode(packed_root: &[u8]) -> std::result::Result<Self, CasGraphError> {
        let plain = inflate_bounded(packed_root, MAX_CAS_MANIFEST_BYTES)
            .map_err(CasGraphError::InvalidRootCompression)?;
        let text = std::str::from_utf8(&plain).map_err(|error| {
            CasGraphError::InvalidManifest(format!("manifest is not UTF-8: {error}"))
        })?;
        let decoded = crate::mssql_extension_stage::validate_configinfo_manifest(text.as_bytes())
            .map_err(|error| CasGraphError::InvalidManifest(error.to_string()))?;
        Self::from_decoded(decoded)
    }

    /// Complete read admission, independent of SQL/export allocation ceilings.
    pub fn decode_for_admission(
        packed_root: &[u8],
        check: &mut dyn FnMut() -> Result<(), CasGraphError>,
    ) -> Result<Self, CasGraphError> {
        let plain =
            inflate_stream(packed_root, None, true, check).map_err(|error| match error {
                StreamError::Interrupted(error) => error,
                StreamError::Invalid(reason) => CasGraphError::InvalidRootCompression(reason),
            })?;
        let decoded = crate::mssql_extension_stage::validate_configinfo_manifest_for_admission(
            &plain,
            &mut || check().map_err(|e| e.to_string()),
        )
        .map_err(|error| match error {
            crate::mssql_extension_stage::ExtensionStageError::Interrupted(reason) => {
                CasGraphError::Interrupted(reason)
            }
            other => CasGraphError::InvalidManifest(other.to_string()),
        })?;
        Self::from_decoded(decoded)
    }

    fn from_decoded(
        decoded: crate::mssql_extension_stage::ConfigInfoManifest,
    ) -> Result<Self, CasGraphError> {
        let mut names = BTreeSet::new();
        let mut entries = Vec::with_capacity(decoded.entries.len());
        for item in decoded.entries {
            let logical_name = item.logical_name;
            if !names.insert(logical_name.clone()) {
                return Err(CasGraphError::DuplicateLogicalName(logical_name));
            }
            let content_hash = CasHash(item.packed_sha1);
            entries.push(CasManifestEntry {
                logical_name,
                content_hash,
            });
        }
        Ok(Self {
            entries,
            identity: decoded.identity,
        })
    }

    pub fn entries(&self) -> &[CasManifestEntry] {
        &self.entries
    }

    pub const fn identity(&self) -> &crate::mssql_extension_stage::ConfigInfoIdentity {
        &self.identity
    }

    pub fn referenced_hashes(&self) -> BTreeSet<CasHash> {
        self.entries
            .iter()
            .map(|entry| entry.content_hash)
            .collect()
    }
}

/// A verified graph record; body plaintext is absent unless explicitly selected.
pub struct CasReadRecord<'a> {
    pub name: &'a str,
    pub packed: &'a [u8],
    pub plain: Option<&'a [u8]>,
    pub configuration_root: bool,
}

/// Validate packed addresses without retaining a second owned payload copy.
pub fn validate_content_bytes(
    expected: CasHash,
    bytes: &[u8],
    check: &mut dyn FnMut() -> Result<(), CasGraphError>,
) -> Result<(), CasGraphError> {
    let mut digest = Sha1::new();
    for chunk in bytes.chunks(8192) {
        check()?;
        digest.update(chunk);
    }
    check()?;
    let actual = CasHash(digest.finalize().into());
    if actual != expected {
        return Err(CasGraphError::HashMismatch {
            declared: expected,
            actual,
        });
    }
    Ok(())
}

/// Read a complete File graph with no StorageImage/staging cardinality, byte or
/// ratio ceiling. Hash and stream checks use fixed IO buffers; only selected
/// descriptor plaintext is retained for its AST reader.
pub fn visit_file_cas<'a>(
    root: CasHash,
    lookup: impl Fn(CasHash) -> Option<&'a [u8]>,
    mut retain: impl FnMut(&str) -> Result<bool, CasGraphError>,
    check: &mut dyn FnMut() -> Result<(), CasGraphError>,
    mut visit: impl FnMut(CasReadRecord<'_>) -> Result<(), CasGraphError>,
) -> Result<(), CasGraphError> {
    check()?;
    let packed = lookup(root).ok_or(CasGraphError::MissingRoot(root))?;
    validate_content_bytes(root, packed, check)?;
    let manifest = CasManifest::decode_for_admission(packed, check)?;
    if manifest.identity().storage_format != 80327 {
        return Err(CasGraphError::InvalidManifest(format!(
            "file extension storage format {} is not the measured 80327 profile",
            manifest.identity().storage_format
        )));
    }
    let configuration = manifest.identity().configuration_id.to_string();
    let mut verified = BTreeSet::new();
    for reference in manifest.entries() {
        check()?;
        if reference.content_hash == root {
            return Err(CasGraphError::RootSelfReference {
                logical_name: reference.logical_name.clone(),
                hash: root,
            });
        }
        let bytes =
            lookup(reference.content_hash).ok_or_else(|| CasGraphError::MissingContent {
                logical_name: reference.logical_name.clone(),
                hash: reference.content_hash,
            })?;
        let selected = retain(&reference.logical_name)?;
        validate_content_bytes(reference.content_hash, bytes, check)?;
        let plain = if selected || !verified.contains(&reference.content_hash) {
            let output = inflate_stream(bytes, None, selected, check).map_err(|e| match e {
                StreamError::Interrupted(error) => error,
                StreamError::Invalid(reason) => CasGraphError::InvalidContentCompression {
                    logical_name: reference.logical_name.clone(),
                    hash: reference.content_hash,
                    reason,
                },
            })?;
            verified.insert(reference.content_hash);
            output
        } else {
            Vec::new()
        };
        visit(CasReadRecord {
            name: &reference.logical_name,
            packed: bytes,
            plain: selected.then_some(plain.as_slice()),
            configuration_root: reference.logical_name == configuration,
        })?;
    }
    check()?;
    Ok(())
}

/// Materializes exactly the logical files reachable from `root_hash`.
/// Unreferenced rows are deliberately ignored, including rows belonging to
/// another extension.
pub fn resolve_cas_storage_image(
    root_hash: CasHash,
    rows: impl IntoIterator<Item = CasStorageRow>,
) -> std::result::Result<StorageImage, CasGraphError> {
    let source_profile = StorageProfileId::parse("storage:mssql-configcas")
        .expect("static CAS storage profile is valid");
    let provenance = StorageProvenance::new(&format!("mssql:configcas-root:{root_hash}"))
        .expect("CAS root provenance is bounded and valid");
    let origin = StorageOrigin::new(source_profile, provenance);
    resolve_cas_storage_image_with_origin(root_hash, rows, origin)
}

/// The separately measured File CAS profile retained by the named exporter.
pub fn resolve_file_cas_storage_image(
    root_hash: CasHash,
    rows: impl IntoIterator<Item = CasStorageRow>,
) -> std::result::Result<StorageImage, CasGraphError> {
    let rows = rows.into_iter().collect::<Vec<_>>();
    let root = rows
        .iter()
        .find(|r| r.hash == root_hash)
        .ok_or(CasGraphError::MissingRoot(root_hash))?;
    let manifest = CasManifest::decode(&root.packed)?;
    if manifest.identity().storage_format != 80327 {
        return Err(CasGraphError::InvalidManifest(format!(
            "file extension storage format {} is not the measured 80327 profile",
            manifest.identity().storage_format
        )));
    }
    let origin = StorageOrigin::new(
        StorageProfileId::parse("storage:file-configcas").expect("static File CAS profile"),
        StorageProvenance::new(&format!("file:configcas-root:{root_hash}"))
            .expect("fixed-width File CAS identity"),
    );
    resolve_cas_storage_image_with_origin(root_hash, rows, origin)
}

/// Shared graph validation; each container adapter supplies its own provenance.
#[doc(hidden)]
pub fn resolve_cas_storage_image_with_origin(
    root_hash: CasHash,
    rows: impl IntoIterator<Item = CasStorageRow>,
    origin: StorageOrigin,
) -> std::result::Result<StorageImage, CasGraphError> {
    let mut by_hash = BTreeMap::new();
    let mut row_count = 0_usize;
    let mut packed_bytes = 0_usize;
    for row in rows {
        row_count = checked_budget_add(
            row_count,
            1,
            MAX_STORAGE_ENTRIES.saturating_add(1),
            "assembled CAS rows",
        )?;
        packed_bytes = checked_budget_add(
            packed_bytes,
            row.packed.len(),
            MAX_CAS_FETCH_PACKED_BYTES.saturating_add(MAX_CAS_MANIFEST_BYTES),
            "CAS packed bytes",
        )?;
        let row_hash = row.hash;
        if by_hash.insert(row_hash, row).is_some() {
            return Err(CasGraphError::DuplicateRow(row_hash));
        }
    }
    let root = by_hash
        .get(&root_hash)
        .ok_or(CasGraphError::MissingRoot(root_hash))?;
    if root.packed.len() > MAX_CAS_MANIFEST_BYTES {
        return Err(CasGraphError::ResourceBudgetExceeded {
            resource: "packed CAS root",
            maximum: MAX_CAS_MANIFEST_BYTES,
            actual: root.packed.len(),
        });
    }
    validate_content_hash(root)?;
    let manifest = CasManifest::decode(&root.packed)?;

    let mut entries = Vec::with_capacity(manifest.entries.len());
    let mut retained_bytes = 0_usize;
    for reference in manifest.entries {
        if reference.content_hash == root_hash {
            return Err(CasGraphError::RootSelfReference {
                logical_name: reference.logical_name,
                hash: root_hash,
            });
        }
        let row =
            by_hash
                .get(&reference.content_hash)
                .ok_or_else(|| CasGraphError::MissingContent {
                    logical_name: reference.logical_name.clone(),
                    hash: reference.content_hash,
                })?;
        validate_content_hash(row)?;
        let fixed_retained_bytes =
            entry_fixed_retained_bytes(&reference.logical_name, row.packed.len(), &origin)?;
        let retained_before_unpack = checked_budget_add(
            retained_bytes,
            fixed_retained_bytes,
            MAX_STORAGE_IMAGE_RETAINED_BYTES,
            "CAS storage image retained bytes",
        )?;
        let maximum_unpacked_bytes = MAX_STORAGE_IMAGE_RETAINED_BYTES
            .saturating_sub(retained_before_unpack)
            .min(MAX_STORAGE_PAYLOAD_BYTES);
        let unpacked = inflate_bounded(&row.packed, maximum_unpacked_bytes).map_err(|reason| {
            CasGraphError::InvalidContentCompression {
                logical_name: reference.logical_name.clone(),
                hash: reference.content_hash,
                reason,
            }
        })?;
        let entry = StorageEntry::new(
            StorageName::new(&reference.logical_name)?,
            // A digest can be shared by several logical files. StorageImage
            // keys describe logical identity, while the physical CAS address
            // is retained verbatim in opaque metadata.
            StorageKey::new(&reference.logical_name)?,
            MultipartIdentity::single(),
            OpaqueStorageMetadata::new(reference.content_hash.as_bytes().to_vec(), Vec::new())?,
            StoragePayloads::new(row.packed.clone(), unpacked)?,
            CompressionKind::raw_deflate(),
            origin.clone(),
        )?;
        retained_bytes = checked_budget_add(
            retained_bytes,
            entry.retained_byte_len()?,
            MAX_STORAGE_IMAGE_RETAINED_BYTES,
            "CAS storage image retained bytes",
        )?;
        entries.push(entry);
    }
    StorageImage::new(entries).map_err(Into::into)
}

fn entry_fixed_retained_bytes(
    logical_name: &str,
    packed_bytes: usize,
    origin: &StorageOrigin,
) -> std::result::Result<usize, CasGraphError> {
    [
        logical_name.len(),
        logical_name.len(),
        CAS_HASH_BYTES,
        packed_bytes,
        CompressionKind::raw_deflate().as_str().len(),
        origin.source_profile().as_str().len(),
        origin.provenance().as_str().len(),
    ]
    .into_iter()
    .try_fold(0_usize, |total, increment| {
        checked_budget_add(
            total,
            increment,
            MAX_STORAGE_IMAGE_RETAINED_BYTES,
            "CAS entry fixed retained bytes",
        )
    })
}

#[doc(hidden)]
pub fn checked_budget_add(
    current: usize,
    increment: usize,
    maximum: usize,
    resource: &'static str,
) -> std::result::Result<usize, CasGraphError> {
    let actual = current
        .checked_add(increment)
        .ok_or(CasGraphError::ResourceBudgetExceeded {
            resource,
            maximum,
            actual: usize::MAX,
        })?;
    if actual > maximum {
        return Err(CasGraphError::ResourceBudgetExceeded {
            resource,
            maximum,
            actual,
        });
    }
    Ok(actual)
}

#[derive(Debug)]
pub enum CasGraphError {
    InvalidHash(String),
    Interrupted(String),
    Visitor(String),
    InvalidRow {
        hash: String,
        reason: String,
    },
    DuplicateRow(CasHash),
    MissingRoot(CasHash),
    HashMismatch {
        declared: CasHash,
        actual: CasHash,
    },
    InvalidRootCompression(String),
    InvalidManifest(String),
    DuplicateLogicalName(String),
    RootSelfReference {
        logical_name: String,
        hash: CasHash,
    },
    MissingContent {
        logical_name: String,
        hash: CasHash,
    },
    InvalidContentCompression {
        logical_name: String,
        hash: CasHash,
        reason: String,
    },
    ResourceBudgetExceeded {
        resource: &'static str,
        maximum: usize,
        actual: usize,
    },
    MissingPreflightRows {
        expected: usize,
        actual: usize,
    },
    InvalidPreflightOutput(String),
    Storage(StorageBuildError),
}

impl Display for CasGraphError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Interrupted(reason) => {
                write!(formatter, "extension image read interrupted: {reason}")
            }
            Self::Visitor(reason) => write!(formatter, "extension image visitor: {reason}"),
            Self::InvalidHash(value) => write!(formatter, "invalid CAS SHA-1 `{value}`"),
            Self::InvalidRow { hash, reason } => {
                write!(formatter, "invalid CAS row `{hash}`: {reason}")
            }
            Self::DuplicateRow(hash) => write!(formatter, "duplicate CAS row `{hash}`"),
            Self::MissingRoot(hash) => write!(formatter, "CAS root `{hash}` is missing"),
            Self::HashMismatch { declared, actual } => write!(
                formatter,
                "CAS row `{declared}` packed-byte SHA-1 is `{actual}`"
            ),
            Self::InvalidRootCompression(reason) => {
                write!(
                    formatter,
                    "CAS root raw-deflate payload is invalid: {reason}"
                )
            }
            Self::InvalidManifest(reason) => write!(formatter, "CAS manifest is invalid: {reason}"),
            Self::DuplicateLogicalName(name) => {
                write!(
                    formatter,
                    "CAS manifest contains duplicate logical name `{name}`"
                )
            }
            Self::RootSelfReference { logical_name, hash } => write!(
                formatter,
                "CAS root `{hash}` references itself as `{logical_name}`"
            ),
            Self::MissingContent { logical_name, hash } => {
                write!(
                    formatter,
                    "CAS content `{hash}` for `{logical_name}` is missing"
                )
            }
            Self::InvalidContentCompression {
                logical_name,
                hash,
                reason,
            } => write!(
                formatter,
                "CAS content `{hash}` for `{logical_name}` is not valid raw-deflate: {reason}"
            ),
            Self::ResourceBudgetExceeded {
                resource,
                maximum,
                actual,
            } => write!(
                formatter,
                "{resource} exceeds budget: maximum {maximum}, actual {actual}"
            ),
            Self::MissingPreflightRows { expected, actual } => write!(
                formatter,
                "CAS preflight found {actual} logical rows; expected {expected}"
            ),
            Self::InvalidPreflightOutput(reason) => {
                write!(formatter, "invalid CAS SQL preflight output: {reason}")
            }
            Self::Storage(error) => error.fmt(formatter),
        }
    }
}

impl Error for CasGraphError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Storage(error) => Some(error),
            _ => None,
        }
    }
}

impl From<StorageBuildError> for CasGraphError {
    fn from(error: StorageBuildError) -> Self {
        Self::Storage(error)
    }
}

#[doc(hidden)]
pub fn validate_content_hash(row: &CasStorageRow) -> std::result::Result<(), CasGraphError> {
    let actual = CasHash::for_packed_bytes(&row.packed);
    if actual != row.hash {
        return Err(CasGraphError::HashMismatch {
            declared: row.hash,
            actual,
        });
    }
    Ok(())
}

enum StreamError {
    Invalid(String),
    Interrupted(CasGraphError),
}

fn inflate_stream(
    input: &[u8],
    maximum: Option<usize>,
    retain: bool,
    check: &mut dyn FnMut() -> Result<(), CasGraphError>,
) -> Result<Vec<u8>, StreamError> {
    let mut decoder = Decompress::new(false);
    let mut output = Vec::new();
    let mut buffer = [0; 8192];
    loop {
        check().map_err(StreamError::Interrupted)?;
        let before_in = decoder.total_in();
        let before_out = decoder.total_out();
        let start = usize::try_from(before_in).map_err(|e| StreamError::Invalid(e.to_string()))?;
        let status = decoder
            .decompress(&input[start..], &mut buffer, FlushDecompress::None)
            .map_err(|e| StreamError::Invalid(e.to_string()))?;
        let produced = usize::try_from(decoder.total_out() - before_out)
            .map_err(|e| StreamError::Invalid(e.to_string()))?;
        if let Some(maximum) = maximum
            && decoder.total_out() > maximum as u64
        {
            return Err(StreamError::Invalid(format!(
                "inflated payload exceeds {maximum} bytes"
            )));
        }
        if retain {
            output.extend_from_slice(&buffer[..produced]);
        }
        if status == Status::StreamEnd {
            if decoder.total_in() != input.len() as u64 {
                return Err(StreamError::Invalid(
                    "trailing bytes after raw-deflate stream".into(),
                ));
            }
            return Ok(output);
        }
        if decoder.total_in() == before_in && decoder.total_out() == before_out {
            return Err(StreamError::Invalid("incomplete raw-deflate stream".into()));
        }
    }
}

fn inflate_bounded(input: &[u8], maximum: usize) -> Result<Vec<u8>, String> {
    inflate_stream(input, Some(maximum), true, &mut || Ok(())).map_err(|e| match e {
        StreamError::Invalid(s) => s,
        StreamError::Interrupted(e) => e.to_string(),
    })
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
