//! A bounded, portable inventory of a 1C XML source tree.
mod reader;
mod writer;

use ibcmd_core::identity::ObjectUuid;
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::sync::Arc;

pub use reader::{
    BootstrapTemplate, ReaderLimits, SourceTreeReader, read_bootstrap_inventory, read_source_tree,
    read_source_tree_strict,
};
#[doc(hidden)]
pub use writer::rename_directory_new;
pub use writer::{SourceTreeWriter, publish_new, publish_new_with_limits};

/// Root entries reserved by in-place CF export. Recognition is sufficient
/// for source traversal only. Cleanup also requires the publisher's receipt.
pub const EXPORT_SCRATCH_PREFIX: &str = ".ibcmd-export-";
pub const OVERWRITE_PENDING: &str = ".ibcmd-overwrite-pending";
pub const OVERWRITE_RECOVERY: &str = "Wait for the export to stop. If the marker remains, \
    preserve the entire directory. Recover into a separate empty directory from old, or \
    combine saving with the remaining original entries if old is absent. Include hidden files \
    but exclude the marker and export scratch. Verify the copy, then rename the original directory \
    aside and put the verified copy in its place, or use the copy at its new path.";
pub const INDEX_DIR: &str = ".ibcmd";

pub fn is_export_scratch(name: &str) -> bool {
    name.strip_prefix(EXPORT_SCRATCH_PREFIX)
        .is_some_and(|id| ObjectUuid::parse(id).is_ok())
}

/// The marker stays at the root even while the index directory moves.
/// A dangling link or an unreadable marker cannot prove completion.
pub fn check_overwrite(root: &std::path::Path) -> std::io::Result<()> {
    let path = root.join(OVERWRITE_PENDING);
    match std::fs::symlink_metadata(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
        Ok(_) => Err(std::io::Error::other(format!(
            "interrupted or active CF overwrite at {}. The second line names the export scratch. \
             {OVERWRITE_RECOVERY}",
            path.display()
        ))),
    }
}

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
    let path = SourcePath(safe_relative_path(path)?.into());
    let origin = input.stream_position()?;
    crate::XmlReader::inspect_reader(&mut input).map_err(|error| SourceTreeError::Xml {
        path: path.clone(),
        message: error.to_string(),
    })?;
    input.seek(SeekFrom::Start(origin))?;
    reader::derive_uuid_from_reader(&path, input)
}

fn safe_relative_path(value: &str) -> Result<String, SourceTreeError> {
    if value.starts_with("\\\\") || value.starts_with('/') || value.as_bytes().get(1) == Some(&b':')
    {
        return Err(SourceTreeError::UnsafePath(value.to_string()));
    }
    let value = value.replace('\\', "/");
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
pub struct SourcePath(Box<str>);
impl SourcePath {
    pub fn new(value: impl AsRef<str>) -> Result<Self, SourceTreeError> {
        let value = safe_relative_path(value.as_ref())?;
        if value.len() > MAX_SOURCE_PATH_BYTES {
            return Err(SourceTreeError::UnsafePath(value));
        }
        let parts: Vec<_> = value.split('/').collect();
        if parts.len() > MAX_SOURCE_DEPTH
            || parts
                .iter()
                .any(|part| part.len() > MAX_SOURCE_COMPONENT_BYTES)
        {
            return Err(SourceTreeError::UnsafePath(value));
        }
        Ok(Self(value.into()))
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
    let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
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
        let (kind, uuid) = Self::classify_bytes(&path, &bytes)?;
        Self::new(path, kind, bytes, uuid)
    }
    /// Rebinds immutable content to a validated path without copying its bytes.
    /// Path-dependent XML validation, classification and identity are repeated.
    pub fn with_path(&self, path: SourcePath) -> Result<Self, SourceTreeError> {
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
        let root =
            if kind != SourceKind::Binary && path.as_str().to_ascii_lowercase().ends_with(".xml") {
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
    pub fn validate(&self) -> Result<(), SourceTreeError> {
        self.validate_with_templates(&[])
    }

    fn validate_with_templates(
        &self,
        templates: &[BootstrapTemplate],
    ) -> Result<(), SourceTreeError> {
        if self.entries.len() + templates.len() > MAX_SOURCE_FILES {
            return Err(SourceTreeError::TooManyFiles);
        }
        let paths = self
            .entries
            .iter()
            .map(SourceEntry::path)
            .chain(templates.iter().map(|template| &template.path));
        count_path_directories(paths.clone(), MAX_SOURCE_DIRECTORIES)?;
        let mut folded = BTreeMap::new();
        for path in paths.clone() {
            let fold = path
                .as_str()
                .chars()
                .flat_map(char::to_lowercase)
                .collect::<String>();
            if let Some(old) = folded.insert(fold, path.clone()) {
                return Err(SourceTreeError::PathConflict {
                    first: old,
                    second: path.clone(),
                });
            }
        }
        for path in paths {
            for p in path
                .as_str()
                .match_indices('/')
                .map(|(i, _)| &path.as_str()[..i])
            {
                let parent_fold = p.chars().flat_map(char::to_lowercase).collect::<String>();
                if let Some(previous) = folded.get(&parent_fold) {
                    return Err(SourceTreeError::PathConflict {
                        first: previous.clone(),
                        second: path.clone(),
                    });
                }
            }
        }
        let mut uuids = BTreeMap::new();
        let mut provenance_uuids = BTreeMap::new();
        let mut total = templates
            .iter()
            .map(|template| template.size)
            .sum::<usize>();
        for e in &self.entries {
            total = total
                .checked_add(e.bytes.len())
                .ok_or(SourceTreeError::TotalTooLarge)?;
            if total > MAX_SOURCE_RETAINED_BYTES {
                return Err(SourceTreeError::TotalTooLarge);
            }
            if let Some(u) = e.uuid {
                let scope = if e.path.as_str().starts_with(".ibcmd-provenance/") {
                    &mut provenance_uuids
                } else {
                    &mut uuids
                };
                if let Some(old) = scope.insert(u, e.path.clone()) {
                    return Err(SourceTreeError::UuidConflict {
                        uuid: u,
                        first: old,
                        second: e.path.clone(),
                    });
                }
            }
        }
        Ok(())
    }
}
fn count_directories(entries: &[SourceEntry], maximum: usize) -> Result<(), SourceTreeError> {
    count_path_directories(entries.iter().map(SourceEntry::path), maximum)
}

fn count_path_directories<'a>(
    paths: impl Iterator<Item = &'a SourcePath>,
    maximum: usize,
) -> Result<(), SourceTreeError> {
    let mut directories = BTreeMap::<String, String>::new();
    directories.insert(String::new(), String::new());
    for path in paths {
        for (index, _) in path.as_str().match_indices('/') {
            let raw = path.as_str()[..index].to_owned();
            let fold = raw.chars().flat_map(char::to_lowercase).collect::<String>();
            if let Some(old) = directories.insert(fold, raw.clone())
                && old != raw
            {
                return Err(SourceTreeError::PathConflict {
                    first: SourcePath(old.into()),
                    second: SourcePath(raw.into()),
                });
            }
            if directories.len() > maximum {
                return Err(SourceTreeError::TooManyDirectories);
            }
        }
    }
    if directories.len() > maximum {
        Err(SourceTreeError::TooManyDirectories)
    } else {
        Ok(())
    }
}
#[derive(Debug)]
pub enum SourceTreeError {
    UnsafePath(String),
    AssetTooLarge {
        path: SourcePath,
        actual: usize,
    },
    TotalTooLarge,
    ReadTotalTooLarge {
        path: SourcePath,
        actual: usize,
        limit: usize,
    },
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
            Self::UnsafePath(p) => write!(f, "unsafe source path: {p}"),
            Self::AssetTooLarge { path, actual } => write!(f, "asset {path} too large: {actual}"),
            Self::ReadTotalTooLarge {
                path,
                actual,
                limit,
            } => write!(
                f,
                "source tree exceeds retained-byte limit at {path}: {actual} bytes (limit {limit} bytes)"
            ),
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
        if let Self::Io(e) = self {
            Some(e)
        } else {
            None
        }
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
        assert_eq!(read_source_tree(&temp.0).unwrap().entries().len(), 4);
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
            Err(SourceTreeError::ReadTotalTooLarge {
                actual: 3,
                limit: 2,
                ..
            })
        ));
    }
    #[test]
    fn bootstrap_skips_only_root_export_scratch_and_refuses_pending_publication() {
        let t = Temp::new();
        let scratch = ".ibcmd-export-aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        t.file(&format!("{scratch}/tree/Configuration.xml"), b"oversize");
        t.file(&format!("Ext/{scratch}/resource"), b"x");
        t.file(".ibcmd-export-not-scratch/data", b"y");
        let limits = ReaderLimits {
            files: 2,
            total_bytes: 2,
            ..ReaderLimits::default()
        };
        let reader = SourceTreeReader::new(limits).unwrap();
        assert_eq!(reader.read_cf_bootstrap(&t.0).unwrap().entries().len(), 2);
        assert!(matches!(
            read_source_tree_strict(&t.0, ReaderLimits::default()),
            Err(SourceTreeError::UnsafePath(path)) if path.contains(scratch)
        ));
        t.file(".ibcmd-overwrite-pending", b"pending");
        assert!(matches!(
            reader.read_cf_bootstrap(&t.0),
            Err(SourceTreeError::UnsafePath(path)) if path.contains(".ibcmd-overwrite-pending")
        ));
    }

    #[test]
    fn cf_bootstrap_excludes_index_before_charging_limits() {
        let t = Temp::new();
        t.file("a", b"123");
        t.file(".ibcmd/index.tsv", b"4567");
        let reader = SourceTreeReader::new(ReaderLimits {
            files: 1,
            directories: 1,
            depth: 1,
            asset_bytes: 3,
            total_bytes: 3,
        })
        .unwrap();
        assert_eq!(reader.read_cf_bootstrap(&t.0).unwrap().entries().len(), 1);
        assert!(reader.read(&t.0).is_err());
        assert_eq!(read_source_tree(&t.0).unwrap().entries().len(), 2);
        t.file("b", b"4");
        let reader = SourceTreeReader::new(ReaderLimits {
            total_bytes: 3,
            ..ReaderLimits::default()
        })
        .unwrap();
        assert!(matches!(
            reader.read_cf_bootstrap(&t.0),
            Err(SourceTreeError::ReadTotalTooLarge {
                actual: 4,
                limit: 3,
                ..
            })
        ));
    }

    #[test]
    fn cf_bootstrap_preserves_other_names_and_nested_resources() {
        let t = Temp::new();
        for path in ["Ext/.ibcmd/index.tsv", ".ibcmd-other/index.tsv", ".ibcmd"] {
            t.file(path, b"1234");
        }
        let tree = SourceTreeReader::default().read_cf_bootstrap(&t.0).unwrap();
        assert_eq!(tree.entries().len(), 3);
        let reader = SourceTreeReader::new(ReaderLimits {
            asset_bytes: 3,
            ..ReaderLimits::default()
        })
        .unwrap();
        assert!(matches!(
            reader.read_cf_bootstrap(&t.0),
            Err(SourceTreeError::AssetTooLarge { .. })
        ));
    }

    #[cfg(unix)]
    #[test]
    fn cf_bootstrap_rejects_redirected_index() {
        let t = Temp::new();
        let other = Temp::new();
        std::os::unix::fs::symlink(&other.0, t.0.join(".ibcmd")).unwrap();
        assert!(matches!(
            SourceTreeReader::default().read_cf_bootstrap(&t.0),
            Err(SourceTreeError::UnsafePath(_))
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
