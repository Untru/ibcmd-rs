//! Pure registry-rooted configuration CAS graph; no database transport.
use flate2::{Decompress, FlushDecompress, Status};
use ibcmd_core::artifact::StorageProfileId;
use ibcmd_core::storage::{
    CompressionKind, MAX_STORAGE_IMAGE_RETAINED_BYTES, MultipartIdentity, OpaqueStorageMetadata,
    StorageBuildError, StorageEntry, StorageImage, StorageKey, StorageName, StorageOrigin,
    StoragePayloads, StorageProvenance,
};
#[cfg(test)]
use ibcmd_core::storage::{MAX_STORAGE_ENTRIES, MAX_STORAGE_PAYLOAD_BYTES};
use sha1::{Digest, Sha1};
use std::collections::BTreeSet;
use std::error::Error;
use std::fmt::{self, Display, Formatter};
const CAS_HASH_BYTES: usize = 20;
const CAS_HASH_HEX_CHARS: usize = CAS_HASH_BYTES * 2;
pub const MAX_CAS_MANIFEST_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_CAS_FETCH_PACKED_BYTES: usize = MAX_STORAGE_IMAGE_RETAINED_BYTES / 2;
mod materialize;

pub(crate) fn cancellation() -> Result<(), CasGraphError> {
    ibcmd_cancel::check().map_err(|error| CasGraphError::Interrupted(error.to_string()))
}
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

    pub fn for_packed_bytes_checked(
        bytes: &[u8],
        check: &mut dyn FnMut() -> Result<(), CasGraphError>,
    ) -> Result<Self, CasGraphError> {
        let mut digest = Sha1::new();
        for chunk in bytes.chunks(8192) {
            check()?;
            digest.update(chunk);
        }
        check()?;
        Ok(Self(digest.finalize().into()))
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
        Self::decode_for_admission(packed_root, &mut cancellation)
    }

    /// Explicit legacy resource policy; normal export/staging uses `decode`.
    pub fn decode_bounded(packed_root: &[u8]) -> Result<Self, CasGraphError> {
        let plain = inflate_bounded(packed_root, MAX_CAS_MANIFEST_BYTES)
            .map_err(CasGraphError::InvalidRootCompression)?;
        let text = std::str::from_utf8(&plain).map_err(|error| {
            CasGraphError::InvalidManifest(format!("manifest is not UTF-8: {error}"))
        })?;
        let decoded =
            crate::mssql_extension_stage::validate_configinfo_manifest_bounded(text.as_bytes())
                .map_err(|error| CasGraphError::InvalidManifest(error.to_string()))?;
        Self::from_decoded(decoded)
    }

    /// Complete read admission, independent of SQL/export allocation ceilings.
    pub fn decode_for_admission(
        packed_root: &[u8],
        check: &mut dyn FnMut() -> Result<(), CasGraphError>,
    ) -> Result<Self, CasGraphError> {
        Self::decode_for_scope(packed_root, check, CasReadScope::General)
    }

    /// Decode only a persisted SQL dependency graph. Legacy SQL formats
    /// remain inadmissible for general graph consumers and publication.
    #[doc(hidden)]
    pub fn decode_sql_dependency_for_admission(
        packed_root: &[u8],
        check: &mut dyn FnMut() -> Result<(), CasGraphError>,
    ) -> Result<Self, CasGraphError> {
        Self::decode_for_scope(packed_root, check, CasReadScope::SqlDependency)
    }

    fn decode_for_scope(
        packed_root: &[u8],
        check: &mut dyn FnMut() -> Result<(), CasGraphError>,
        scope: CasReadScope,
    ) -> Result<Self, CasGraphError> {
        let plain =
            inflate_stream(packed_root, None, true, check).map_err(|error| match error {
                StreamError::Interrupted(error) => error,
                StreamError::Invalid(reason) => CasGraphError::InvalidRootCompression(reason),
            })?;
        let mut interrupted = || check().map_err(|e| e.to_string());
        let decoded = match scope {
            CasReadScope::SqlDependency => crate::mssql_extension_stage::validate_read_only_sql_configinfo_manifest_for_admission(&plain, &mut interrupted),
            CasReadScope::General | CasReadScope::File => crate::mssql_extension_stage::validate_configinfo_manifest_for_admission(&plain, &mut interrupted),
        }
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
        let mut entries: Vec<CasManifestEntry> = Vec::new();
        entries
            .try_reserve_exact(decoded.entries.len())
            .map_err(|error| CasGraphError::AllocationFailed {
                resource: "CAS manifest entries",
                reason: error.to_string(),
            })?;
        for item in decoded.entries {
            let logical_name = item.logical_name;
            if entries
                .last()
                .is_some_and(|entry| entry.logical_name >= logical_name)
            {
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
    let actual = CasHash::for_packed_bytes_checked(bytes, check)?;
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
    retain: impl FnMut(&str) -> Result<bool, CasGraphError>,
    check: &mut dyn FnMut() -> Result<(), CasGraphError>,
    mut visit: impl FnMut(CasReadRecord<'_>) -> Result<(), CasGraphError>,
) -> Result<(), CasGraphError> {
    walk_cas(
        root,
        lookup,
        retain,
        check,
        CasReadScope::File,
        |record, _| {
            visit(CasReadRecord {
                name: record.name,
                packed: record.packed,
                plain: record.plain.as_deref(),
                configuration_root: record.configuration_root,
            })
        },
    )
}

/// Validate every packed payload of a complete already-selected graph
/// without retaining another materialized image. The batch planner owns
/// the exact profile gate before calling this shared reader.
#[doc(hidden)]
pub fn verify_complete_cas_graph<'a>(
    root: CasHash,
    lookup: impl Fn(CasHash) -> Option<&'a [u8]>,
    check: &mut dyn FnMut() -> Result<(), CasGraphError>,
) -> Result<(), CasGraphError> {
    walk_cas(
        root,
        lookup,
        |_| Ok(false),
        check,
        CasReadScope::General,
        |_, _| Ok(()),
    )
}

struct OwnedCasRecord<'a> {
    name: &'a str,
    packed: &'a [u8],
    plain: Option<Vec<u8>>,
    configuration_root: bool,
    content_hash: CasHash,
}

#[derive(Clone, Copy)]
enum CasReadScope {
    General,
    File,
    SqlDependency,
}

fn walk_cas<'a>(
    root: CasHash,
    lookup: impl Fn(CasHash) -> Option<&'a [u8]>,
    mut retain: impl FnMut(&str) -> Result<bool, CasGraphError>,
    check: &mut dyn FnMut() -> Result<(), CasGraphError>,
    scope: CasReadScope,
    mut visit: impl FnMut(
        OwnedCasRecord<'_>,
        &mut dyn FnMut() -> Result<(), CasGraphError>,
    ) -> Result<(), CasGraphError>,
) -> Result<(), CasGraphError> {
    check()?;
    let packed = lookup(root).ok_or(CasGraphError::MissingRoot(root))?;
    validate_content_bytes(root, packed, check)?;
    let manifest = CasManifest::decode_for_scope(packed, check, scope)?;
    if matches!(scope, CasReadScope::File) && manifest.identity().storage_format != 80327 {
        return Err(CasGraphError::InvalidManifest(format!(
            "file extension storage format {} is not the measured 80327 profile",
            manifest.identity().storage_format
        )));
    }
    let configuration = manifest.identity().configuration_id.to_string();
    let mut verified = std::collections::HashSet::new();
    verified
        .try_reserve(manifest.entries().len())
        .map_err(|error| CasGraphError::AllocationFailed {
            resource: "CAS stream verification index",
            reason: error.to_string(),
        })?;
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
        visit(
            OwnedCasRecord {
                name: &reference.logical_name,
                packed: bytes,
                plain: selected.then_some(plain),
                configuration_root: reference.logical_name == configuration,
                content_hash: reference.content_hash,
            },
            check,
        )?;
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
    let origin = StorageOrigin::new(
        StorageProfileId::parse("storage:file-configcas").expect("static File CAS profile"),
        StorageProvenance::new(&format!("file:configcas-root:{root_hash}"))
            .expect("fixed-width File CAS identity"),
    );
    materialize::resolve(root_hash, rows, origin, CasReadScope::File)
}

/// Shared graph validation; each container adapter supplies its own provenance.
#[doc(hidden)]
pub fn resolve_cas_storage_image_with_origin(
    root_hash: CasHash,
    rows: impl IntoIterator<Item = CasStorageRow>,
    origin: StorageOrigin,
) -> std::result::Result<StorageImage, CasGraphError> {
    materialize::resolve(root_hash, rows, origin, CasReadScope::General)
}

/// Materialize a persisted SQL dependency graph for inspection only. This
/// explicit path admits the observed legacy SQL manifest dialects without
/// changing standard/file graph resolution or either write gate.
#[doc(hidden)]
pub fn resolve_sql_cas_dependency_image(
    root_hash: CasHash,
    rows: impl IntoIterator<Item = CasStorageRow>,
) -> Result<StorageImage, CasGraphError> {
    let origin = StorageOrigin::new(
        StorageProfileId::parse("storage:mssql-configcas").expect("static CAS storage profile"),
        StorageProvenance::new(&format!("mssql:configcas-root:{root_hash}"))
            .expect("fixed-width CAS root identity"),
    );
    materialize::resolve(root_hash, rows, origin, CasReadScope::SqlDependency)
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
    AllocationFailed {
        resource: &'static str,
        reason: String,
    },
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
            Self::AllocationFailed { resource, reason } => {
                write!(formatter, "cannot allocate {resource}: {reason}")
            }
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
    validate_content_bytes(row.hash, &row.packed, &mut cancellation)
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
            output.try_reserve(produced).map_err(|error| {
                StreamError::Interrupted(CasGraphError::AllocationFailed {
                    resource: "inflated CAS payload",
                    reason: error.to_string(),
                })
            })?;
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

#[doc(hidden)]
pub fn inflate_complete_bytes(
    input: &[u8],
    check: &mut dyn FnMut() -> Result<(), CasGraphError>,
) -> Result<Vec<u8>, CasGraphError> {
    inflate_stream(input, None, true, check).map_err(|error| match error {
        StreamError::Interrupted(error) => error,
        StreamError::Invalid(reason) => CasGraphError::InvalidRootCompression(reason),
    })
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
