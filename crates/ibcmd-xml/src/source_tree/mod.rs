//! A bounded, portable inventory of a 1C XML source tree.
mod reader;
mod writer;

use ibcmd_core::{
    identity::ObjectUuid,
    source_policy::SourceOperationPolicy,
    storage::{Sha256Digest, StorageBuildError},
};
use std::collections::{BTreeMap, HashMap};
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::sync::Arc;

pub use reader::{
    ReaderLimits, SourceTreeReader, read_regular_source_bytes_checked, read_source_tree,
    read_source_tree_strict, read_source_tree_with_policy,
};
#[doc(hidden)]
pub use writer::rename_directory_new;
pub use writer::{SourceTreeWriter, publish_new, publish_new_with_limits};

/// Classifies a relative source path without reading its payload.
/// Classification does not validate path safety or source XML.
pub fn classify_source_path(path: &str) -> SourceKind {
    reader::classify(path)
}

/// Checks relative source path safety without applying resource quotas.
/// The filesystem determines its representable component and path lengths.
pub fn validate_source_path_safety(value: &str) -> Result<(), SourceTreeError> {
    safe_relative_path(value).map(|_| ())
}

/// Inspects complete XML before deriving the root or first-level source UUID.
pub fn inspect_source_uuid<R: std::io::BufRead + std::io::Seek>(
    path: &str,
    mut input: R,
) -> Result<Option<ObjectUuid>, SourceTreeError> {
    use std::io::SeekFrom;
    let path = SourcePath(safe_relative_path(path)?);
    let origin = input.stream_position()?;
    crate::XmlReader::inspect_reader(&mut input).map_err(|error| SourceTreeError::Xml {
        path: path.clone(),
        message: error.to_string(),
    })?;
    input.seek(SeekFrom::Start(origin))?;
    reader::derive_uuid_from_reader(&path, input)
}

fn safe_relative_path(value: &str) -> Result<String, SourceTreeError> {
    safe_relative_path_with_policy(value, SourceOperationPolicy::Bounded, &mut || Ok(()))
}

fn safe_relative_path_with_policy(
    value: &str,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<String, SourceTreeError> {
    check()?;
    if value.starts_with("\\\\") || value.starts_with('/') || value.as_bytes().get(1) == Some(&b':')
    {
        return Err(SourceTreeError::UnsafePath(value.to_string()));
    }
    let value = if policy == SourceOperationPolicy::Bounded {
        value.replace('\\', "/")
    } else {
        let mut normalized = String::new();
        normalized
            .try_reserve_exact(value.len())
            .map_err(|error| allocation("source path", error))?;
        let mut next = 0;
        for (offset, character) in value.char_indices() {
            if offset >= next {
                check()?;
                next = offset.saturating_add(8192);
            }
            normalized.push(if character == '\\' { '/' } else { character });
        }
        normalized
    };
    let parent_resource = reader::parent_configuration_resource(&value);
    if value.is_empty()
        || value.split('/').any(|part| {
            part.is_empty()
                || part == "."
                || part == ".."
                || part.ends_with(['.', ' '])
                || part.chars().any(|character| {
                    character.is_control()
                        || matches!(character, '<' | '>' | ':' | '"' | '|' | '?' | '*')
                })
                || reserved(part)
                || !parent_resource && matches!(part, ".git" | "target" | ".idea" | ".vscode")
        })
    {
        return Err(SourceTreeError::UnsafePath(value));
    }
    check()?;
    Ok(value)
}

/// Absolute inventory bounds, including a complete ERP UH source tree and
/// reversible EDT preservation records. Readers retain smaller defaults.
pub const MAX_SOURCE_FILES: usize = 524_288;
pub const MAX_SOURCE_DIRECTORIES: usize = 524_288;
/// Source files are not canonical assets: native MXL/XML files exceed 100 MiB.
pub const MAX_SOURCE_FILE_BYTES: usize = 256 * 1024 * 1024;
/// Complete source inventory, separate from the bounded semantic object model.
pub const MAX_SOURCE_RETAINED_BYTES: usize = 32 * 1024 * 1024 * 1024;
pub const MAX_SOURCE_DEPTH: usize = 64;
pub const MAX_SOURCE_COMPONENT_BYTES: usize = 255;
pub const MAX_SOURCE_PATH_BYTES: usize = 4_096;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct SourcePath(String);
impl SourcePath {
    pub fn new(value: impl AsRef<str>) -> Result<Self, SourceTreeError> {
        Self::new_with_policy(value, SourceOperationPolicy::Bounded, &mut || Ok(()))
    }
    pub fn new_with_policy(
        value: impl AsRef<str>,
        policy: SourceOperationPolicy,
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<Self, SourceTreeError> {
        let value = Self(safe_relative_path_with_policy(
            value.as_ref(),
            policy,
            check,
        )?);
        if policy == SourceOperationPolicy::Bounded {
            value.validate_bounds()?;
        }
        Ok(value)
    }
    fn validate_bounds(&self) -> Result<(), SourceTreeError> {
        if self.0.len() > MAX_SOURCE_PATH_BYTES
            || self.0.split('/').count() > MAX_SOURCE_DEPTH
            || self
                .0
                .split('/')
                .any(|part| part.len() > MAX_SOURCE_COMPONENT_BYTES)
        {
            return Err(SourceTreeError::UnsafePath(self.0.clone()));
        }
        Ok(())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl Display for SourcePath {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
fn reserved(s: &str) -> bool {
    let stem = s.split('.').next().unwrap_or("");
    [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ]
    .into_iter()
    .any(|name| stem.eq_ignore_ascii_case(name))
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum SourceKind {
    ConfigurationRoot,
    MetadataXml,
    Module,
    Form,
    Template,
    Binary,
    OtherXml,
    Other,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceEntry {
    path: SourcePath,
    kind: SourceKind,
    // Source trees are immutable. Sharing their byte buffers prevents inventory
    // and provenance clones from copying an entire multi-gigabyte configuration.
    bytes: Arc<Vec<u8>>,
    uuid: Option<ObjectUuid>,
    digest: ibcmd_core::storage::Sha256Digest,
}
impl SourceEntry {
    pub fn from_bytes(path: SourcePath, bytes: Vec<u8>) -> Result<Self, SourceTreeError> {
        path.validate_bounds()?;
        let (kind, uuid) = Self::classify_bytes(&path, &bytes)?;
        Self::new(path, kind, bytes, uuid)
    }
    pub fn from_owned_bytes_with_policy(
        path: SourcePath,
        bytes: Vec<u8>,
        policy: SourceOperationPolicy,
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<Self, SourceTreeError> {
        check()?;
        if policy == SourceOperationPolicy::Bounded {
            return Self::from_bytes(path, bytes);
        }
        let (kind, uuid) = Self::classify_bytes(&path, &bytes)?;
        let digest = Sha256Digest::for_bytes_checked(&bytes, check)?;
        Ok(Self {
            path,
            kind,
            bytes: Arc::new(bytes),
            uuid,
            digest,
        })
    }
    /// Rebinds immutable content to a validated path without copying its bytes.
    /// Path-dependent XML validation, classification and identity are repeated.
    pub fn with_path(&self, path: SourcePath) -> Result<Self, SourceTreeError> {
        path.validate_bounds()?;
        if self.bytes.len() > MAX_SOURCE_FILE_BYTES {
            return Err(SourceTreeError::AssetTooLarge {
                path,
                actual: self.bytes.len(),
            });
        }
        let (kind, uuid) = Self::classify_bytes(&path, self.bytes())?;
        Ok(Self {
            path,
            kind,
            bytes: Arc::clone(&self.bytes),
            uuid,
            digest: self.digest,
        })
    }
    fn classify_bytes(
        path: &SourcePath,
        bytes: &[u8],
    ) -> Result<(SourceKind, Option<ObjectUuid>), SourceTreeError> {
        let mut kind = reader::classify(path.as_str());
        let root = if kind != SourceKind::Binary && reader::ascii_ends_with(path.as_str(), ".xml") {
            Some(
                crate::XmlReader::inspect_slice(bytes).map_err(|e| SourceTreeError::Xml {
                    path: path.clone(),
                    message: e.to_string(),
                })?,
            )
        } else {
            None
        };
        if matches!(kind, SourceKind::OtherXml)
            && root.as_ref().is_some_and(|name| {
                matches!(
                    name.local(),
                    "MetaDataObject" | "Configuration" | "DefinedType"
                )
            })
        {
            kind = SourceKind::MetadataXml;
        }
        let uuid = if matches!(
            kind,
            SourceKind::ConfigurationRoot | SourceKind::MetadataXml
        ) {
            reader::derive_uuid_from_bytes(path, bytes)?
        } else {
            None
        };
        Ok((kind, uuid))
    }
    pub(crate) fn new(
        path: SourcePath,
        kind: SourceKind,
        bytes: Vec<u8>,
        uuid: Option<ObjectUuid>,
    ) -> Result<Self, SourceTreeError> {
        path.validate_bounds()?;
        if bytes.len() > MAX_SOURCE_FILE_BYTES {
            return Err(SourceTreeError::AssetTooLarge {
                path,
                actual: bytes.len(),
            });
        }
        Ok(Self {
            path,
            kind,
            digest: ibcmd_core::storage::Sha256Digest::for_bytes(&bytes),
            bytes: Arc::new(bytes),
            uuid,
        })
    }
    pub fn path(&self) -> &SourcePath {
        &self.path
    }
    pub fn kind(&self) -> SourceKind {
        self.kind
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn uuid(&self) -> Option<ObjectUuid> {
        self.uuid
    }
    pub const fn digest(&self) -> ibcmd_core::storage::Sha256Digest {
        self.digest
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceTree {
    entries: Vec<SourceEntry>,
}
impl SourceTree {
    pub fn new(mut entries: Vec<SourceEntry>) -> Result<Self, SourceTreeError> {
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        let tree = Self { entries };
        tree.validate()?;
        Ok(tree)
    }
    pub fn entries(&self) -> &[SourceEntry] {
        &self.entries
    }
    pub fn from_owned_entries_with_policy(
        mut entries: Vec<SourceEntry>,
        policy: SourceOperationPolicy,
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<Self, SourceTreeError> {
        check()?;
        if policy == SourceOperationPolicy::Bounded {
            return Self::new(entries);
        }
        // Equal paths fail validation with identical path coordinates.
        entries.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        let tree = Self { entries };
        tree.validate_with_policy(policy, check)?;
        Ok(tree)
    }
    pub fn validate(&self) -> Result<(), SourceTreeError> {
        self.validate_with_policy(SourceOperationPolicy::Bounded, &mut || Ok(()))
    }
    pub fn validate_with_policy(
        &self,
        policy: SourceOperationPolicy,
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<(), SourceTreeError> {
        check()?;
        if policy == SourceOperationPolicy::Bounded && self.entries.len() > MAX_SOURCE_FILES {
            return Err(SourceTreeError::TooManyFiles);
        }
        count_directories_with_policy(&self.entries, MAX_SOURCE_DIRECTORIES, policy, check)?;
        let mut folded = HashMap::new();
        let mut uuids = HashMap::new();
        let mut total = 0usize;
        for e in &self.entries {
            check()?;
            if policy == SourceOperationPolicy::Bounded {
                e.path.validate_bounds()?;
                if e.bytes.len() > MAX_SOURCE_FILE_BYTES {
                    return Err(SourceTreeError::AssetTooLarge {
                        path: e.path.clone(),
                        actual: e.bytes.len(),
                    });
                }
            }
            total = total
                .checked_add(e.bytes.len())
                .ok_or_else(|| count_overflow(policy))?;
            if policy == SourceOperationPolicy::Bounded && total > MAX_SOURCE_RETAINED_BYTES {
                return Err(SourceTreeError::TotalTooLarge);
            }
            let fold = fold_path(e.path.as_str(), policy, check)?;
            reserve_map(&mut folded, policy, "source file inventory")?;
            if let Some(old) = folded.insert(fold, &e.path) {
                return Err(SourceTreeError::PathConflict {
                    first: old.clone(),
                    second: e.path.clone(),
                });
            }
        }
        for e in &self.entries {
            check()?;
            for p in e
                .path
                .as_str()
                .match_indices('/')
                .map(|(i, _)| &e.path.as_str()[..i])
            {
                let parent_fold = fold_path(p, policy, check)?;
                if let Some(previous) = folded.get(&parent_fold) {
                    return Err(SourceTreeError::PathConflict {
                        first: (*previous).clone(),
                        second: e.path.clone(),
                    });
                }
            }
        }
        let mut provenance_uuids = HashMap::new();
        for e in &self.entries {
            check()?;
            if let Some(u) = e.uuid {
                let scope = if e.path.as_str().starts_with(".ibcmd-provenance/") {
                    &mut provenance_uuids
                } else {
                    &mut uuids
                };
                reserve_map(scope, policy, "source UUID inventory")?;
                if let Some(old) = scope.insert(u, &e.path) {
                    return Err(SourceTreeError::UuidConflict {
                        uuid: u,
                        first: old.clone(),
                        second: e.path.clone(),
                    });
                }
            }
        }
        check()?;
        Ok(())
    }
}
fn count_directories(entries: &[SourceEntry], maximum: usize) -> Result<(), SourceTreeError> {
    count_directories_with_policy(
        entries,
        maximum,
        SourceOperationPolicy::Bounded,
        &mut || Ok(()),
    )
}

fn count_directories_with_policy(
    entries: &[SourceEntry],
    maximum: usize,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<(), SourceTreeError> {
    let mut directories = HashMap::<String, &str>::new();
    reserve_map(&mut directories, policy, "source directory inventory")?;
    directories.insert(String::new(), "");
    for entry in entries {
        check()?;
        for (index, _) in entry.path.as_str().match_indices('/') {
            let raw = &entry.path.as_str()[..index];
            let fold = fold_path(raw, policy, check)?;
            reserve_map(&mut directories, policy, "source directory inventory")?;
            if let Some(old) = directories.insert(fold, raw)
                && old != raw
            {
                return Err(SourceTreeError::PathConflict {
                    first: SourcePath(old.to_owned()),
                    second: SourcePath(raw.to_owned()),
                });
            }
            if policy == SourceOperationPolicy::Bounded && directories.len() > maximum {
                return Err(SourceTreeError::TooManyDirectories);
            }
        }
    }
    if policy == SourceOperationPolicy::Bounded && directories.len() > maximum {
        Err(SourceTreeError::TooManyDirectories)
    } else {
        Ok(())
    }
}

// Maps are used only for lookup/duplicate detection, never enumerated, so the
// previous sorted input and first-conflict coordinates are preserved.
fn reserve_map<K: Eq + std::hash::Hash, V>(
    map: &mut HashMap<K, V>,
    policy: SourceOperationPolicy,
    resource: &'static str,
) -> Result<(), SourceTreeError> {
    if policy == SourceOperationPolicy::Source {
        map.try_reserve(1)
            .map_err(|error| allocation(resource, error))?;
    }
    Ok(())
}

fn fold_path(
    value: &str,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<String, SourceTreeError> {
    if policy == SourceOperationPolicy::Bounded {
        return Ok(value.chars().flat_map(char::to_lowercase).collect());
    }
    let mut folded = String::new();
    folded
        .try_reserve(value.len())
        .map_err(|error| allocation("case-folded source path", error))?;
    let mut next = 0;
    for (offset, ch) in value.char_indices() {
        if offset >= next {
            check()?;
            next = offset.saturating_add(8192);
        }
        for lower in ch.to_lowercase() {
            folded
                .try_reserve(lower.len_utf8())
                .map_err(|error| allocation("case-folded source path", error))?;
            folded.push(lower);
        }
    }
    Ok(folded)
}

fn count_overflow(policy: SourceOperationPolicy) -> SourceTreeError {
    if policy == SourceOperationPolicy::Bounded {
        SourceTreeError::TotalTooLarge
    } else {
        SourceTreeError::Resource(StorageBuildError::RetainedByteCountOverflow)
    }
}

fn allocation(resource: &'static str, error: std::collections::TryReserveError) -> SourceTreeError {
    SourceTreeError::Resource(StorageBuildError::AllocationFailed {
        resource,
        reason: error.to_string(),
    })
}
#[derive(Debug)]
pub enum SourceTreeError {
    Resource(StorageBuildError),
    UnsafePath(String),
    AssetTooLarge {
        path: SourcePath,
        actual: usize,
    },
    TotalTooLarge,
    TooManyFiles,
    PathConflict {
        first: SourcePath,
        second: SourcePath,
    },
    UuidConflict {
        uuid: ObjectUuid,
        first: SourcePath,
        second: SourcePath,
    },
    Io(std::io::Error),
    Xml {
        path: SourcePath,
        message: String,
    },
    ExistingDestination,
    TooManyDirectories,
    DepthExceeded,
    InvalidUuid {
        path: SourcePath,
    },
    AmbiguousUuid {
        path: SourcePath,
    },
    InvalidLimits,
    TemporaryNameExhausted,
}
impl Display for SourceTreeError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Resource(error) => error.fmt(f),
            Self::UnsafePath(p) => write!(f, "unsafe source path: {p}"),
            Self::AssetTooLarge { path, actual } => write!(f, "asset {path} too large: {actual}"),
            Self::TotalTooLarge => f.write_str("source tree exceeds retained-byte limit"),
            Self::TooManyFiles => f.write_str("source tree has too many files"),
            Self::PathConflict { first, second } => {
                write!(f, "conflicting paths: {first} and {second}")
            }
            Self::UuidConflict {
                uuid,
                first,
                second,
            } => {
                write!(f, "duplicate UUID {uuid} at {first} and {second}")
            }
            Self::Io(e) => e.fmt(f),
            Self::Xml { path, message } => write!(f, "invalid XML at {path}: {message}"),
            Self::ExistingDestination => f.write_str("destination already exists"),
            Self::TooManyDirectories => f.write_str("source tree has too many directories"),
            Self::DepthExceeded => f.write_str("source tree depth exceeds limit"),
            Self::InvalidUuid { path } => write!(f, "invalid UUID at {path}"),
            Self::AmbiguousUuid { path } => write!(f, "ambiguous UUID at {path}"),
            Self::InvalidLimits => f.write_str("invalid source tree limits"),
            Self::TemporaryNameExhausted => f.write_str("no temporary source tree name available"),
        }
    }
}
impl Error for SourceTreeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Resource(error) => Some(error),
            _ => None,
        }
    }
}
impl From<StorageBuildError> for SourceTreeError {
    fn from(error: StorageBuildError) -> Self {
        Self::Resource(error)
    }
}
impl From<std::io::Error> for SourceTreeError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    struct Temp(std::path::PathBuf);
    impl Temp {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!(
                "ibcmd-xml-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&p).unwrap();
            Self(p)
        }
        fn file(&self, p: &str, b: &[u8]) {
            let x = self.0.join(p);
            if let Some(d) = x.parent() {
                fs::create_dir_all(d).unwrap()
            }
            fs::write(x, b).unwrap()
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn paths_normalize_and_reject_windows_hazards() {
        assert_eq!(SourcePath::new("A\\B.xml").unwrap().as_str(), "A/B.xml");
        for path in [
            "..\\x",
            "/absolute",
            "C:\\x",
            "\\\\server\\x",
            "\\\\?\\x",
            "CON",
            "COM1.txt",
            "a//b",
            "a/../b",
            "a.",
            "a ",
            ".git/a",
            "a/.idea/x",
            "a/.vscode/x",
        ] {
            assert!(SourcePath::new(path).is_err(), "{path}");
            assert!(
                SourcePath::new_with_policy(path, SourceOperationPolicy::Source, &mut || Ok(()))
                    .is_err(),
                "Source admitted unsafe {path}"
            );
        }
    }

    #[test]
    fn source_reader_crosses_compatibility_depth_without_relaxing_path_rules() {
        let root = Temp::new();
        let path = format!("{}/module.bsl", vec!["d"; MAX_SOURCE_DEPTH + 1].join("/"));
        root.file(&path, b"// complete source");
        root.file(".git/ignored", b"not part of sources");
        assert!(matches!(
            read_source_tree(&root.0),
            Err(SourceTreeError::DepthExceeded)
        ));
        let tree =
            read_source_tree_with_policy(&root.0, SourceOperationPolicy::Source, &mut || Ok(()))
                .unwrap();
        assert_eq!(tree.entries().len(), 1);
        let entry = &tree.entries()[0];
        assert_eq!(entry.path().as_str(), path);
        assert_eq!(entry.bytes(), b"// complete source");
        assert_eq!(entry.digest(), Sha256Digest::for_bytes(entry.bytes()));
        assert!(matches!(
            tree.validate(),
            Err(SourceTreeError::UnsafePath(_))
        ));

        // A multibyte name fits a UTF-16 component even when its byte length
        // exceeds the compatibility path constructor's UTF-8 byte quota.
        let wide = format!("{}.bsl", "ж".repeat(130));
        assert!(SourcePath::new(&wide).is_err());
        let path =
            SourcePath::new_with_policy(&wide, SourceOperationPolicy::Source, &mut || Ok(()))
                .unwrap();
        let entry = SourceEntry::from_owned_bytes_with_policy(
            path,
            b"// valid".to_vec(),
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert!(SourceTree::new(vec![entry.clone()]).is_err());
        assert!(
            SourceTree::from_owned_entries_with_policy(
                vec![entry],
                SourceOperationPolicy::Source,
                &mut || Ok(())
            )
            .is_ok()
        );
    }

    #[test]
    fn source_inventory_keeps_collision_diagnostics_and_typed_interruption() {
        let entries = [
            "CommonModules/A/Ext/Module.bsl",
            "commonmodules/A/Ext/Module.bsl",
        ]
        .map(|path| {
            SourceEntry::from_bytes(SourcePath::new(path).unwrap(), b"// source".to_vec()).unwrap()
        });
        let bounded = SourceTree::new(entries.to_vec()).unwrap_err().to_string();
        let source = SourceTree::from_owned_entries_with_policy(
            entries.to_vec(),
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap_err()
        .to_string();
        assert_eq!(source, bounded);

        let root = Temp::new();
        let bytes = vec![b'x'; 1024 * 1024];
        root.file("module.bsl", &bytes);
        let mut checks = 0;
        let error =
            read_source_tree_with_policy(&root.0, SourceOperationPolicy::Source, &mut || {
                checks += 1;
                if checks == 100 {
                    Err(StorageBuildError::Interrupted("source read test".into()))
                } else {
                    Ok(())
                }
            })
            .unwrap_err();
        assert!(matches!(
            error,
            SourceTreeError::Resource(StorageBuildError::Interrupted(_))
        ));
        assert_eq!(checks, 100);
        assert_eq!(fs::read(root.0.join("module.bsl")).unwrap(), bytes);
    }

    #[test]
    fn path_classification_preserves_ascii_case_and_precedence() {
        use SourceKind::*;
        // Root-vs-interior components, extension-only input, precedence of
        // module/forms/templates, and exact parent-resource scope all match
        // the historical lowercased whole-path classification.
        for (path, expected) in [
            ("CONFIGURATION.XML", ConfigurationRoot),
            ("Nested/Configuration.XML", OtherXml),
            ("BSL", Module),
            ("Catalogs/A/Forms/Main/Ext/Module.BSL", Module),
            ("Templates/A/Ext/Module.BSL", Module),
            ("Forms/A.xml", OtherXml),
            ("Catalogs/A/FORMS/Main/Picture.PNG", Form),
            ("Anything/FORM.XML", Form),
            ("Form.XML", OtherXml),
            ("Templates/A.xml", OtherXml),
            ("Catalogs/A/TEMPLATES/Layout.xml", Template),
            ("Anything/TEMPLATE.XML", Template),
            ("Anything.MXL", Template),
            ("Catalogs/A/Forms/Main/Templates/X.XML", Form),
            ("EXT/Sidecar.XML", MetadataXml),
            ("Nested/EXT/Sidecar.XML", MetadataXml),
            ("Ext/ParentConfigurations/target/payload.XML", Binary),
            (
                ".ibcmd-provenance/xml/Configuration/ParentConfigurations/raw.bsl",
                Binary,
            ),
            ("src/Configuration/ParentConfigurations/.git/config", Binary),
            ("Ext/ParentConfigurations/", Other),
            ("ext/ParentConfigurations/payload.XML", MetadataXml),
            ("Ext/ParentConfigurationsExtra/payload.XML", MetadataXml),
            ("Catalogs/A/ParentConfigurations/payload.XML", MetadataXml),
            // This public facade historically classifies slash spelling as
            // supplied; the disk reader and SourcePath normalize OS paths.
            ("Ext\\ParentConfigurations\\payload.XML", OtherXml),
            ("CĀtalogs/A.XML", OtherXml),
            ("Nested/XML", Other),
            ("XML", OtherXml),
            ("file.XML/child", Other),
            ("ordinary.DAT", Other),
        ] {
            assert_eq!(classify_source_path(path), expected, "{path}");
        }
        for component in [
            "Catalogs",
            "Documents",
            "InformationRegisters",
            "AccumulationRegisters",
            "AccountingRegisters",
            "CalculationRegisters",
            "ChartsOfCharacteristicTypes",
            "ChartsOfAccounts",
            "ChartsOfCalculationTypes",
            "ChartsOfCalculationRegisters",
            "CommonModules",
            "CommonForms",
            "CommonPictures",
            "CommonTemplates",
            "CommonAttributes",
            "CommandGroups",
            "DocumentJournals",
            "Reports",
            "DataProcessors",
            "Enums",
            "ExchangePlans",
            "EventSubscriptions",
            "FilterCriteria",
            "FunctionalOptions",
            "FunctionalOptionsParameters",
            "HTTPServices",
            "Languages",
            "ScheduledJobs",
            "SessionParameters",
            "SettingsStorages",
            "StyleItems",
            "Styles",
            "Subsystems",
            "Roles",
            "CommonCommands",
            "BusinessProcesses",
            "Bots",
            "DefinedTypes",
            "Tasks",
            "Constants",
            "DocumentNumerators",
            "IntegrationServices",
            "Sequences",
            "WebServices",
            "WSReferences",
            "XDTOPackages",
        ] {
            for spelling in [
                component.to_ascii_uppercase(),
                component.to_ascii_lowercase(),
                component.to_owned(),
            ] {
                for path in [
                    format!("{spelling}/Owner.XML"),
                    format!("Outer/{spelling}/Owner.xml"),
                ] {
                    assert_eq!(classify_source_path(&path), MetadataXml, "{path}");
                }
                let near = format!("{spelling}Extra/Owner.XML");
                assert_eq!(classify_source_path(&near), OtherXml, "{near}");
            }
        }
        for extension in ["bin", "png", "jpg", "jpeg", "gif", "ico", "svg", "zip"] {
            assert_eq!(
                classify_source_path(&format!("file.{}", extension.to_ascii_uppercase())),
                Binary
            );
        }
        for policy in [
            SourceOperationPolicy::Bounded,
            SourceOperationPolicy::Source,
        ] {
            let path = SourcePath::new_with_policy("Ordinary.XML", policy, &mut || Ok(())).unwrap();
            assert!(
                SourceEntry::from_owned_bytes_with_policy(
                    path,
                    b"<invalid".to_vec(),
                    policy,
                    &mut || Ok(())
                )
                .is_err()
            );
            let path = SourcePath::new_with_policy("Ordinary.XML", policy, &mut || Ok(())).unwrap();
            let entry = SourceEntry::from_owned_bytes_with_policy(
                path,
                b"<MetaDataObject/>".to_vec(),
                policy,
                &mut || Ok(()),
            )
            .unwrap();
            assert_eq!(entry.kind(), MetadataXml);
        }
    }

    #[test]
    fn streaming_identity_keeps_shallow_uuid_precedence() {
        let path = SourcePath::new("Roles/R/Ext/Rights.xml").unwrap();
        let u = "12345678-90ab-cdef-0123-456789abcdef";
        for source in [
            "<root><child/></root>".to_owned(),
            format!("<root uuid='{u}'><child uuid='invalid'/></root>"),
            format!("<root><child uuid='{u}'/></root>"),
            format!("<root><child><nested uuid='{u}'/></child></root>"),
            format!("<root xmlns:uuid='{u}'/>"),
            format!("<root xmlns:p='urn:p' uuid='{u}' p:UUID='{u}'/>"),
            format!("<root><child uuid='{u}'/><other uuid='{u}'/></root>"),
            format!("<root><child uuid='{u}'/><other uuid='{u}'/><bad uuid='invalid'/></root>"),
            format!("<root uuid='invalid'><child uuid='{u}'/></root>"),
        ] {
            let doc = crate::XmlReader::from_slice(source.as_bytes()).unwrap();
            let old = reader::derive_uuid(&path, &doc);
            let streaming = reader::derive_uuid_from_bytes(&path, source.as_bytes());
            assert_eq!(format!("{old:?}"), format!("{streaming:?}"), "{source}");
        }
    }

    #[test]
    fn explicit_source_limits_publish_large_file_without_changing_defaults() {
        let temp = Temp::new();
        let bytes = vec![42; ibcmd_core::asset::MAX_ASSET_BYTES + 1];
        let entry = SourceEntry::from_bytes(SourcePath::new("large.bin").unwrap(), bytes).unwrap();
        let expected = entry.digest();
        let tree = SourceTree::new(vec![entry]).unwrap();
        let refused = temp.0.join("default");
        assert!(matches!(
            publish_new(&tree, &refused),
            Err(SourceTreeError::AssetTooLarge { .. })
        ));
        assert!(!refused.exists());
        let limits = ReaderLimits {
            asset_bytes: MAX_SOURCE_FILE_BYTES,
            total_bytes: MAX_SOURCE_RETAINED_BYTES,
            ..ReaderLimits::default()
        };
        let output = temp.0.join("explicit");
        publish_new_with_limits(&tree, &output, limits).unwrap();
        assert!(matches!(
            read_source_tree(&output),
            Err(SourceTreeError::AssetTooLarge { .. })
        ));
        let reread = SourceTreeReader::new(limits)
            .unwrap()
            .read(&output)
            .unwrap();
        assert_eq!(reread.entries()[0].digest(), expected);
        assert_eq!(reread, tree);
    }
    #[test]
    fn entries_have_digest_and_tree_rejects_case_parent_and_uuid_conflicts() {
        let p = SourcePath::new("abc").unwrap();
        let e = SourceEntry::new(p.clone(), SourceKind::Other, b"abc".to_vec(), None).unwrap();
        assert_eq!(
            e.digest().to_string(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let a = SourceEntry::new(
            SourcePath::new("A").unwrap(),
            SourceKind::Other,
            vec![],
            None,
        )
        .unwrap();
        let b = SourceEntry::new(
            SourcePath::new("a/b").unwrap(),
            SourceKind::Other,
            vec![],
            None,
        )
        .unwrap();
        assert!(matches!(
            SourceTree::new(vec![a, b]),
            Err(SourceTreeError::PathConflict { .. })
        ));
        let u = ObjectUuid::parse("12345678-90ab-cdef-0123-456789abcdef").unwrap();
        let a = SourceEntry::new(
            SourcePath::new("a").unwrap(),
            SourceKind::Other,
            vec![],
            Some(u),
        )
        .unwrap();
        let b = SourceEntry::new(
            SourcePath::new("b").unwrap(),
            SourceKind::Other,
            vec![],
            Some(u),
        )
        .unwrap();
        assert!(matches!(
            SourceTree::new(vec![a, b]),
            Err(SourceTreeError::UuidConflict { .. })
        ));
    }
    #[test]
    fn path_bounds_and_ignored_components() {
        assert!(SourcePath::new("target/a").is_err());
        assert!(SourcePath::new("a\u{1}").is_err());
        assert!(
            SourcePath::new("a/".to_owned() + &"x".repeat(MAX_SOURCE_COMPONENT_BYTES + 1)).is_err()
        );
        assert!(
            SourcePath::new(
                (0..MAX_SOURCE_DEPTH + 1)
                    .map(|_| "a")
                    .collect::<Vec<_>>()
                    .join("/")
            )
            .is_err()
        );
        assert!(
            SourcePath::new(
                (0..21)
                    .map(|_| "x".repeat(200))
                    .collect::<Vec<_>>()
                    .join("/")
            )
            .is_err()
        );
    }
    #[test]
    fn exact_and_case_duplicates() {
        for pair in [("x", "x"), ("X", "x")] {
            let a = SourceEntry::new(
                SourcePath::new(pair.0).unwrap(),
                SourceKind::Other,
                vec![],
                None,
            )
            .unwrap();
            let b = SourceEntry::new(
                SourcePath::new(pair.1).unwrap(),
                SourceKind::Other,
                vec![],
                None,
            )
            .unwrap();
            assert!(matches!(
                SourceTree::new(vec![a, b]),
                Err(SourceTreeError::PathConflict { .. })
            ));
        }
    }
    #[test]
    fn parent_conflict_both_orders() {
        for pair in [("A", "a/b"), ("a/b", "A")] {
            let a = SourceEntry::new(
                SourcePath::new(pair.0).unwrap(),
                SourceKind::Other,
                vec![],
                None,
            )
            .unwrap();
            let b = SourceEntry::new(
                SourcePath::new(pair.1).unwrap(),
                SourceKind::Other,
                vec![],
                None,
            )
            .unwrap();
            assert!(SourceTree::new(vec![a, b]).is_err());
        }
    }
    #[test]
    fn reader_inventory_and_sorting() {
        let t = Temp::new();
        t.file(
            "Configuration.xml",
            b"<Configuration uuid='12345678-90ab-cdef-0123-456789abcdef'/>",
        );
        t.file("Catalogs/A.xml", b"<MetaDataObject/>");
        t.file("ChartsOfCalculationRegisters/B.xml", b"<MetaDataObject/>");
        t.file("Catalogs/A/Module.bsl", b"x");
        t.file("Catalogs/A/Forms/F.xml", b"<f/>");
        t.file("Templates/T.mxl", b"z");
        t.file("Templates/T/Ext/Template.xml", b"<document/>");
        t.file("x.png", b"\0x");
        let tree = read_source_tree(&t.0).unwrap();
        let inventory = tree
            .entries()
            .iter()
            .map(|e| (e.path().as_str(), e.kind(), e.bytes()))
            .collect::<Vec<_>>();
        assert_eq!(
            inventory,
            vec![
                (
                    "Catalogs/A.xml",
                    SourceKind::MetadataXml,
                    b"<MetaDataObject/>".as_slice()
                ),
                (
                    "Catalogs/A/Forms/F.xml",
                    SourceKind::Form,
                    b"<f/>".as_slice()
                ),
                ("Catalogs/A/Module.bsl", SourceKind::Module, b"x".as_slice()),
                (
                    "ChartsOfCalculationRegisters/B.xml",
                    SourceKind::MetadataXml,
                    b"<MetaDataObject/>".as_slice(),
                ),
                (
                    "Configuration.xml",
                    SourceKind::ConfigurationRoot,
                    b"<Configuration uuid='12345678-90ab-cdef-0123-456789abcdef'/>".as_slice(),
                ),
                ("Templates/T.mxl", SourceKind::Template, b"z".as_slice()),
                (
                    "Templates/T/Ext/Template.xml",
                    SourceKind::Template,
                    b"<document/>".as_slice(),
                ),
                ("x.png", SourceKind::Binary, b"\0x".as_slice()),
            ]
        );
        assert_eq!(
            tree.entries()
                .iter()
                .find(|entry| entry.path().as_str() == "Configuration.xml")
                .and_then(SourceEntry::uuid)
                .unwrap()
                .to_string(),
            "12345678-90ab-cdef-0123-456789abcdef"
        );
        for entry in tree.entries() {
            assert_eq!(
                entry.digest(),
                ibcmd_core::storage::Sha256Digest::for_bytes(entry.bytes())
            );
        }
    }
    #[test]
    fn root_parent_attachment_resources_are_opaque_without_filename_sniffing() {
        let temp = Temp::new();
        let payload = b"<?xml bad <!DOCTYPE raw>\xff\0";
        for prefix in [
            "Ext/ParentConfigurations/",
            "Configuration/ParentConfigurations/",
            "src/Configuration/ParentConfigurations/",
            ".ibcmd-provenance/xml/Ext/ParentConfigurations/",
        ] {
            for name in ["nested/payload.xml", "payload.mdo", "original.cf"] {
                let path = format!("{prefix}{name}");
                let entry =
                    SourceEntry::from_bytes(SourcePath::new(&path).unwrap(), payload.to_vec())
                        .unwrap();
                assert_eq!(entry.kind(), SourceKind::Binary);
                assert_eq!(entry.uuid(), None);
                assert_eq!(entry.bytes(), payload);
                assert!(
                    entry
                        .with_path(SourcePath::new("Catalogs/Declared.xml").unwrap())
                        .is_err()
                );
                temp.file(&path, payload);
            }
        }
        let tree = read_source_tree(&temp.0).unwrap();
        assert_eq!(tree.entries().len(), 12);
        assert!(
            tree.entries()
                .iter()
                .all(|e| e.kind() == SourceKind::Binary && e.bytes() == payload)
        );
        let source =
            read_source_tree_with_policy(&temp.0, SourceOperationPolicy::Source, &mut || Ok(()))
                .unwrap();
        assert_eq!(source, tree);
        for path in [
            "Ext/ParentConfigurations.xml",
            "Ext/Other/payload.xml",
            "Catalogs/C/ParentConfigurations/payload.xml",
            "Configuration/ParentConfigurationsExtra/payload.xml",
        ] {
            assert!(
                SourceEntry::from_bytes(SourcePath::new(path).unwrap(), payload.to_vec()).is_err()
            );
        }
    }

    #[test]
    fn parent_resource_artifact_names_are_payloads_and_remain_rejected_outside_owner_scope() {
        let temp = Temp::new();
        let bytes = b"<?xml opaque invalid\xff";
        for name in [
            "target/payload.xml",
            ".git/config",
            ".idea/raw.mdo",
            ".vscode/data.cf",
        ] {
            let path = format!("Ext/ParentConfigurations/{name}");
            let entry =
                SourceEntry::from_bytes(SourcePath::new(&path).unwrap(), bytes.to_vec()).unwrap();
            assert_eq!(entry.kind(), SourceKind::Binary);
            temp.file(&path, bytes);
            assert!(SourcePath::new(name).is_err());
            assert!(validate_source_path_safety(name).is_err());
            assert!(validate_source_path_safety(&path).is_ok());
        }
        let bounded = read_source_tree(&temp.0).unwrap();
        assert_eq!(bounded.entries().len(), 4);
        let source =
            read_source_tree_with_policy(&temp.0, SourceOperationPolicy::Source, &mut || Ok(()))
                .unwrap();
        assert_eq!(source, bounded);
        for bad in [
            "Ext/ParentConfigurations/../target/payload.xml",
            "Ext/ParentConfigurations/target/../../outside.xml",
        ] {
            assert!(SourcePath::new(bad).is_err());
            assert!(validate_source_path_safety(bad).is_err());
        }
    }

    #[test]
    fn metadata_ext_subfiles_include_root_and_nested_ext() {
        for path in ["Ext/Help.xml", "Catalogs/A/Ext/Help.xml"] {
            let entry =
                SourceEntry::from_bytes(SourcePath::new(path).unwrap(), b"<Help/>".to_vec())
                    .unwrap();
            assert_eq!(entry.kind(), SourceKind::MetadataXml, "{path}");
        }
    }
    #[test]
    fn rebinding_shares_bytes_but_revalidates_path_dependent_xml_identity() {
        let entry = SourceEntry::from_bytes(
            SourcePath::new("payload.bin").unwrap(),
            b"<Configuration uuid='12345678-90ab-cdef-0123-456789abcdef'/>".to_vec(),
        )
        .unwrap();
        assert_eq!(entry.uuid(), None);
        let moved = entry
            .with_path(SourcePath::new("Configuration.xml").unwrap())
            .unwrap();
        assert_eq!(moved.kind(), SourceKind::ConfigurationRoot);
        assert_eq!(
            moved.uuid().unwrap().to_string(),
            "12345678-90ab-cdef-0123-456789abcdef"
        );
        assert_eq!(moved.digest(), entry.digest());
        assert!(Arc::ptr_eq(&entry.bytes, &moved.bytes));
        let expected = SourceEntry::from_bytes(moved.path.clone(), entry.bytes().to_vec()).unwrap();
        assert_eq!(moved, expected);
        drop(entry);
        assert_eq!(moved.bytes(), expected.bytes());

        let bad = SourceEntry::from_bytes(
            SourcePath::new("bad.bin").unwrap(),
            b"<Configuration uuid='bad'/>".to_vec(),
        )
        .unwrap();
        assert!(matches!(
            bad.with_path(SourcePath::new("Configuration.xml").unwrap()),
            Err(SourceTreeError::InvalidUuid { .. })
        ));
        let malformed =
            SourceEntry::from_bytes(SourcePath::new("bad.bin").unwrap(), b"<root>".to_vec())
                .unwrap();
        assert!(matches!(
            malformed.with_path(SourcePath::new("body.xml").unwrap()),
            Err(SourceTreeError::Xml { .. })
        ));
    }
    #[test]
    fn uuid_errors_and_root_wins() {
        let p = SourcePath::new("Configuration.xml").unwrap();
        assert!(matches!(
            SourceEntry::from_bytes(p.clone(), b"<Configuration uuid='bad'/>".to_vec()),
            Err(SourceTreeError::InvalidUuid { .. })
        ));
        assert!(matches!(SourceEntry::from_bytes(p.clone(),b"<Configuration><A uuid='12345678-90ab-cdef-0123-456789abcdef'/><B uuid='22345678-90ab-cdef-0123-456789abcdef'/></Configuration>".to_vec()),Err(SourceTreeError::AmbiguousUuid{..})));
        let e=SourceEntry::from_bytes(p,b"<Configuration uuid='12345678-90ab-cdef-0123-456789abcdef'><A uuid='22345678-90ab-cdef-0123-456789abcdef'/></Configuration>".to_vec()).unwrap();
        assert_eq!(
            e.uuid().unwrap().to_string(),
            "12345678-90ab-cdef-0123-456789abcdef"
        );
    }
    #[test]
    fn public_entries_report_duplicate_uuid_paths_before_writing() {
        let uuid = ObjectUuid::parse("12345678-90ab-cdef-0123-456789abcdef").unwrap();
        let first_path = SourcePath::new("Catalogs/A.xml").unwrap();
        let second_path = SourcePath::new("Catalogs/B.xml").unwrap();
        let first = SourceEntry::from_bytes(
            first_path.clone(),
            b"<MetaDataObject uuid='12345678-90ab-cdef-0123-456789abcdef'/>".to_vec(),
        )
        .unwrap();
        let second = SourceEntry::from_bytes(
            second_path.clone(),
            b"<MetaDataObject uuid='12345678-90ab-cdef-0123-456789abcdef'/>".to_vec(),
        )
        .unwrap();
        assert!(matches!(
            SourceTree::new(vec![second, first]),
            Err(SourceTreeError::UuidConflict {
                uuid: actual,
                first,
                second,
            }) if actual == uuid && first == first_path && second == second_path
        ));
    }
    #[test]
    fn malformed_xml_is_preflight_error() {
        assert!(matches!(
            SourceEntry::from_bytes(SourcePath::new("x.xml").unwrap(), b"<x>".to_vec()),
            Err(SourceTreeError::Xml { .. })
        ));
    }
    #[test]
    fn reader_limits_branches() {
        let t = Temp::new();
        t.file("a", b"123");
        assert!(matches!(
            SourceTreeReader::new(ReaderLimits {
                files: 0,
                ..ReaderLimits::default()
            }),
            Err(SourceTreeError::InvalidLimits)
        ));
        assert!(matches!(
            SourceTreeReader::new(ReaderLimits {
                files: 1,
                directories: 1,
                depth: 1,
                asset_bytes: 2,
                total_bytes: 10
            })
            .unwrap()
            .read(&t.0),
            Err(SourceTreeError::AssetTooLarge { .. })
        ));
        assert!(matches!(
            SourceTreeReader::new(ReaderLimits {
                files: 1,
                directories: 1,
                depth: 1,
                asset_bytes: 10,
                total_bytes: 2
            })
            .unwrap()
            .read(&t.0),
            Err(SourceTreeError::TotalTooLarge)
        ));
    }
    #[test]
    fn reader_file_dir_depth_limits() {
        let t = Temp::new();
        t.file("a", b"");
        t.file("d/e/f", b"");
        assert!(matches!(
            SourceTreeReader::new(ReaderLimits {
                files: 0,
                ..ReaderLimits::default()
            }),
            Err(SourceTreeError::InvalidLimits)
        ));
        assert!(matches!(
            SourceTreeReader::new(ReaderLimits {
                files: 1,
                directories: 9,
                depth: 9,
                asset_bytes: 9,
                total_bytes: 9
            })
            .unwrap()
            .read(&t.0),
            Err(SourceTreeError::TooManyFiles)
        ));
        assert!(matches!(
            SourceTreeReader::new(ReaderLimits {
                files: 9,
                directories: 1,
                depth: 9,
                asset_bytes: 9,
                total_bytes: 9
            })
            .unwrap()
            .read(&t.0),
            Err(SourceTreeError::TooManyDirectories)
        ));
        assert!(matches!(
            SourceTreeReader::new(ReaderLimits {
                files: 9,
                directories: 9,
                depth: 1,
                asset_bytes: 9,
                total_bytes: 9
            })
            .unwrap()
            .read(&t.0),
            Err(SourceTreeError::DepthExceeded)
        ));
    }
    #[test]
    fn publish_round_trip() {
        let t = Temp::new();
        t.file("Configuration.xml", b"<Configuration/>");
        t.file("a.bin", b"abc");
        let a = read_source_tree(&t.0).unwrap();
        let d = t.0.join("out");
        publish_new(&a, &d).unwrap();
        assert_eq!(read_source_tree(d).unwrap(), a);
    }
    #[test]
    fn existing_destination_is_unchanged_and_no_temp() {
        let t = Temp::new();
        let e = SourceTree::new(vec![
            SourceEntry::from_bytes(SourcePath::new("a").unwrap(), vec![1]).unwrap(),
        ])
        .unwrap();
        let d = t.0.join("out");
        fs::write(&d, b"sentinel").unwrap();
        assert!(matches!(
            publish_new(&e, &d),
            Err(SourceTreeError::ExistingDestination)
        ));
        assert_eq!(fs::read(&d).unwrap(), b"sentinel");
        assert!(!fs::read_dir(&t.0).unwrap().any(|x| {
            x.unwrap()
                .file_name()
                .to_string_lossy()
                .contains("ibcmd-new")
        }));
    }
    #[test]
    fn streamed_staging_verification_rejects_changed_missing_extra_and_malformed_files() {
        let temp = Temp::new();
        temp.file(
            "Configuration.xml",
            b"<Configuration uuid='12345678-90ab-cdef-0123-456789abcdef'/>",
        );
        temp.file("Module.bsl", b"text");
        let tree = read_source_tree(&temp.0).unwrap();
        let verify = || reader::verify_with_limits(&temp.0, &tree, ReaderLimits::default());
        verify().unwrap();
        temp.file("Module.bsl", b"edit");
        assert!(verify().is_err());
        temp.file("Module.bsl", b"text");
        fs::remove_file(temp.0.join("Module.bsl")).unwrap();
        assert!(verify().is_err());
        temp.file("Module.bsl", b"text");
        temp.file("extra.bin", b"unexpected");
        assert!(verify().is_err());
        fs::remove_file(temp.0.join("extra.bin")).unwrap();
        temp.file("Configuration.xml", b"<Configuration>");
        assert!(matches!(verify(), Err(SourceTreeError::Xml { .. })));
    }
    #[test]
    fn writer_io_error_does_not_leave_a_staging_directory() {
        let t = Temp::new();
        let tree = SourceTree::new(vec![
            SourceEntry::from_bytes(SourcePath::new("a.bin").unwrap(), vec![1]).unwrap(),
        ])
        .unwrap();
        let destination = t.0.join("missing-parent/out");
        assert!(matches!(
            publish_new(&tree, &destination),
            Err(SourceTreeError::Io(_))
        ));
        assert_eq!(fs::read_dir(&t.0).unwrap().count(), 0);
    }
    #[cfg(unix)]
    #[test]
    fn reader_rejects_file_and_directory_symlinks() {
        use std::os::unix::fs::symlink;
        let file_tree = Temp::new();
        file_tree.file("a", b"");
        symlink(file_tree.0.join("a"), file_tree.0.join("link")).unwrap();
        assert!(matches!(
            read_source_tree(&file_tree.0),
            Err(SourceTreeError::UnsafePath(_))
        ));

        let directory_tree = Temp::new();
        fs::create_dir(directory_tree.0.join("directory")).unwrap();
        symlink(
            directory_tree.0.join("directory"),
            directory_tree.0.join("link"),
        )
        .unwrap();
        assert!(matches!(
            read_source_tree(&directory_tree.0),
            Err(SourceTreeError::UnsafePath(_))
        ));
    }
    #[test]
    fn implicit_directories_are_preflight_bounded() {
        let e = SourceEntry::new(
            SourcePath::new("a/b/c").unwrap(),
            SourceKind::Other,
            vec![],
            None,
        )
        .unwrap();
        assert!(matches!(
            count_directories(&[e], 2),
            Err(SourceTreeError::TooManyDirectories)
        ));
    }
    #[test]
    fn implicit_directory_case_aliases_conflict_in_both_orders() {
        for (a, b) in [("A/x", "a/y"), ("a/y", "A/x")] {
            let x = SourceEntry::new(SourcePath::new(a).unwrap(), SourceKind::Other, vec![], None)
                .unwrap();
            let y = SourceEntry::new(SourcePath::new(b).unwrap(), SourceKind::Other, vec![], None)
                .unwrap();
            assert!(matches!(
                SourceTree::new(vec![x, y]),
                Err(SourceTreeError::PathConflict { .. })
            ));
        }
    }
}
