//! Owned disk inventories: payloads are copied and hashed, never retained as a whole tree.
use crate::{EdtError, codec};
use ibcmd_core::{identity::ObjectUuid, storage::Sha256Digest};
use ibcmd_xml::source_tree::SourceKind;
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::{
    borrow::Cow,
    collections::BTreeMap,
    fs::{self, File},
    io::{BufRead, Cursor, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

/// Structured XML files up to this threshold are hashed and inspected from a
/// short-lived per-file buffer dropped immediately after inspection, avoiding
/// redundant reopen + multi-pass SHA-256 disk reads while never retaining
/// payloads in `Inventory`. Larger files always use streaming `FingerprintReader`.
const IN_MEMORY_INSPECT_LIMIT: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy)]
enum WalkMode<'a> {
    Fresh,
    Verify(&'a Inventory),
    ReuseUnchanged(&'a Inventory),
}

struct WalkFile {
    relative: String,
    source_path: PathBuf,
    expected_len: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Entry {
    pub path: String,
    pub kind: SourceKind,
    pub digest: Sha256Digest,
    pub byte_len: u64,
    pub metadata: bool,
    pub uuid: Option<ObjectUuid>,
}
#[derive(Debug)]
pub(crate) struct Inventory {
    pub root: PathBuf,
    pub entries: Vec<Entry>,
    pub bytes: u64,
}
impl Inventory {
    pub fn scan(root: &Path) -> Result<Self, EdtError> {
        Self::walk(root, None, WalkMode::Fresh)
    }
    pub fn scan_with_hint(root: &Path, previous: &Self) -> Result<Self, EdtError> {
        Self::walk(root, None, WalkMode::ReuseUnchanged(previous))
    }
    pub fn snapshot(root: &Path, target: &Path) -> Result<Self, EdtError> {
        fs::create_dir(target).map_err(EdtError::source)?;
        Self::walk(root, Some(target), WalkMode::Fresh)
    }
    pub fn sub_inventory(&self, prefix: &str) -> Result<Self, EdtError> {
        let trimmed = prefix.trim_end_matches('/');
        let sub_root = self.root.join(trimmed);
        ordinary(&sub_root, true)?;
        let mut entries = Vec::new();
        let mut bytes = 0u64;
        for entry in &self.entries {
            if let Some(stripped) = entry.path.strip_prefix(prefix) {
                bytes = bytes
                    .checked_add(entry.byte_len)
                    .ok_or_else(|| EdtError::new("source byte accounting overflow"))?;
                let rules_changed = crate::bounded::declared_xml(&entry.path)
                    != crate::bounded::declared_xml(stripped)
                    || ibcmd_xml::source_tree::classify_source_path(&entry.path)
                        != ibcmd_xml::source_tree::classify_source_path(stripped)
                    || matches!(stripped, "ConfigDumpInfo.xml");
                let (kind, metadata, uuid) = if rules_changed {
                    inspect(
                        stripped,
                        &sub_root.join(stripped),
                        entry.byte_len,
                        entry.digest,
                    )
                    .map_err(|error| EdtError::new(format!("{stripped}: {error}")))?
                } else {
                    (entry.kind, entry.metadata, entry.uuid)
                };
                entries.push(Entry {
                    path: stripped.to_owned(),
                    kind,
                    digest: entry.digest,
                    byte_len: entry.byte_len,
                    metadata,
                    uuid,
                });
            }
        }
        Ok(Self {
            root: sub_root,
            entries,
            bytes,
        })
    }
    fn walk(root: &Path, target: Option<&Path>, mode: WalkMode<'_>) -> Result<Self, EdtError> {
        ordinary(root, true)?;
        let mut pending = vec![root.to_path_buf()];
        let mut folded = BTreeMap::<String, String>::new();
        let mut files = Vec::new();
        while let Some(dir) = pending.pop() {
            ordinary(&dir, true)?;
            let mut children = fs::read_dir(&dir)
                .map_err(EdtError::source)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(EdtError::source)?;
            children.sort_by_key(|entry| entry.file_name());
            for child in children {
                let raw_name = child.file_name();
                let raw_name = raw_name
                    .to_str()
                    .ok_or_else(|| EdtError::new("non-UTF8 source filename"))?;
                if raw_name.contains(['/', '\\']) {
                    return Err(EdtError::new("source filename contains a path separator"));
                }
                let path = child.path();
                let relative = path
                    .strip_prefix(root)
                    .map_err(EdtError::source)?
                    .to_str()
                    .ok_or_else(|| EdtError::new("non-UTF8 source path"))?
                    .replace('\\', "/");
                validate_path(&relative)?;
                let fold = relative
                    .chars()
                    .flat_map(char::to_lowercase)
                    .collect::<String>();
                if let Some(previous) = folded.insert(fold, relative.clone()) {
                    return Err(EdtError::new(format!(
                        "path conflict: {previous} / {relative}"
                    )));
                }
                let metadata = ordinary_any(&path)?;
                if metadata.is_dir() {
                    if let Some(dest) = target {
                        fs::create_dir(dest.join(&relative)).map_err(EdtError::source)?;
                    }
                    pending.push(path);
                    continue;
                }
                files.push(WalkFile {
                    relative,
                    source_path: path,
                    expected_len: metadata.len(),
                });
            }
        }
        let processed: Vec<Result<Entry, EdtError>> = files
            .into_par_iter()
            .map(|file| process_walk_file(root, target, mode, file))
            .collect();
        let mut entries = Vec::with_capacity(processed.len());
        let mut identities = BTreeMap::new();
        let mut provenance_identities = BTreeMap::new();
        let mut total = 0u64;
        for result in processed {
            let entry = result?;
            total = total
                .checked_add(entry.byte_len)
                .ok_or_else(|| EdtError::new("source byte accounting overflow"))?;
            if let Some(uuid) = entry.uuid {
                let scope = if entry.path.starts_with(crate::provenance::PREFIX) {
                    &mut provenance_identities
                } else {
                    &mut identities
                };
                if let Some(previous) = scope.insert(uuid, entry.path.clone()) {
                    return Err(EdtError::new(format!(
                        "duplicate source UUID: {previous} / {}",
                        entry.path
                    )));
                }
            }
            entries.push(entry);
        }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(Self {
            root: target.unwrap_or(root).to_path_buf(),
            entries,
            bytes: total,
        })
    }
    pub fn verify(&self) -> Result<(), EdtError> {
        let current = Self::walk(&self.root, None, WalkMode::Verify(self))?;
        if current.entries != self.entries || current.bytes != self.bytes {
            return Err(EdtError::new("staged inventory changed"));
        }
        Ok(())
    }
    pub fn read_entry(&self, index: usize) -> Result<Vec<u8>, EdtError> {
        let entry = &self.entries[index];
        let path = self.root.join(&entry.path);
        ordinary(&path, false)?;
        let mut input = File::open(&path).map_err(EdtError::source)?;
        let mut bytes = Vec::new();
        let (length, digest) = transfer(&mut input, Some(&mut bytes))?;
        if length != entry.byte_len || digest != entry.digest {
            return Err(EdtError::new(format!(
                "{}: staged payload changed",
                entry.path
            )));
        }
        Ok(bytes)
    }
    pub fn hashes(&self) -> BTreeMap<String, String> {
        self.entries
            .iter()
            .map(|entry| (entry.path.clone(), hex(entry.digest)))
            .collect()
    }
    pub fn entry(&self, path: &str) -> Option<usize> {
        self.entries
            .binary_search_by(|entry| entry.path.as_str().cmp(path))
            .ok()
    }
    pub fn copy_to(&self, target: &Path) -> Result<Self, EdtError> {
        fs::create_dir(target).map_err(EdtError::source)?;
        let copied = match Self::walk(&self.root, Some(target), WalkMode::Verify(self)) {
            Ok(copied) => copied,
            Err(error) => {
                let _ = fs::remove_dir_all(target);
                return Err(error);
            }
        };
        if copied.entries != self.entries || copied.bytes != self.bytes {
            let _ = fs::remove_dir_all(target);
            return Err(EdtError::new("source changed during staged copy"));
        }
        Ok(copied)
    }
}

fn process_walk_file(
    root: &Path,
    target: Option<&Path>,
    mode: WalkMode<'_>,
    file: WalkFile,
) -> Result<Entry, EdtError> {
    let WalkFile {
        relative,
        source_path,
        expected_len,
    } = file;
    let verified_expected = match mode {
        WalkMode::Verify(previous) => Some(
            previous
                .entry(&relative)
                .map(|i| &previous.entries[i])
                .ok_or_else(|| EdtError::new(format!("{relative}: staged inventory changed")))?,
        ),
        _ => None,
    };
    let structured = crate::bounded::declared_xml(&relative);
    let can_buffer_xml = structured
        && !matches!(mode, WalkMode::Verify(_))
        && expected_len <= IN_MEMORY_INSPECT_LIMIT;
    if can_buffer_xml {
        let input = File::open(&source_path).map_err(EdtError::source)?;
        let mut bytes = Vec::with_capacity(expected_len as usize);
        input
            .take(IN_MEMORY_INSPECT_LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(EdtError::source)?;
        if bytes.len() as u64 <= IN_MEMORY_INSPECT_LIMIT {
            let byte_len = bytes.len() as u64;
            let digest = Sha256Digest::for_bytes(&bytes);
            if let Some(dest) = target {
                let mut output = File::options()
                    .write(true)
                    .create_new(true)
                    .open(dest.join(&relative))
                    .map_err(EdtError::source)?;
                output.write_all(&bytes).map_err(EdtError::source)?;
                output.flush().map_err(EdtError::source)?;
            }
            ordinary(&source_path, false)?;
            let (kind, descriptor, uuid) = match mode {
                WalkMode::ReuseUnchanged(previous) => {
                    if let Some(entry) = previous
                        .entry(&relative)
                        .map(|i| &previous.entries[i])
                        .filter(|e| e.digest == digest && e.byte_len == byte_len)
                    {
                        (entry.kind, entry.metadata, entry.uuid)
                    } else {
                        inspect_bytes(&relative, &bytes)
                            .map_err(|error| EdtError::new(format!("{relative}: {error}")))?
                    }
                }
                WalkMode::Fresh => inspect_bytes(&relative, &bytes)
                    .map_err(|error| EdtError::new(format!("{relative}: {error}")))?,
                WalkMode::Verify(_) => unreachable!("handled outside buffer path"),
            };
            return Ok(Entry {
                path: relative,
                kind,
                metadata: descriptor,
                uuid,
                digest,
                byte_len,
            });
        }
    }
    let mut input = File::open(&source_path).map_err(EdtError::source)?;
    let mut output = match target {
        Some(dest) => Some(
            File::options()
                .write(true)
                .create_new(true)
                .open(dest.join(&relative))
                .map_err(EdtError::source)?,
        ),
        None => None,
    };
    let (byte_len, digest) = transfer(
        &mut input,
        output.as_mut().map(|file| file as &mut dyn Write),
    )?;
    if let Some(mut file) = output {
        file.flush().map_err(EdtError::source)?;
    }
    ordinary(&source_path, false)?;
    let inspect_path = target.unwrap_or(root).join(&relative);
    let (kind, descriptor, uuid) = match mode {
        WalkMode::Verify(_) => {
            let entry = verified_expected
                .filter(|e| e.digest == digest && e.byte_len == byte_len)
                .ok_or_else(|| EdtError::new(format!("{relative}: staged inventory changed")))?;
            // These facts were bound to every inspection pass at initial scan.
            // Reuse them only after hashing the complete current file again.
            (entry.kind, entry.metadata, entry.uuid)
        }
        WalkMode::ReuseUnchanged(previous) => {
            if let Some(entry) = previous
                .entry(&relative)
                .map(|i| &previous.entries[i])
                .filter(|e| e.digest == digest && e.byte_len == byte_len)
            {
                (entry.kind, entry.metadata, entry.uuid)
            } else {
                inspect(&relative, &inspect_path, byte_len, digest)
                    .map_err(|error| EdtError::new(format!("{relative}: {error}")))?
            }
        }
        WalkMode::Fresh => inspect(&relative, &inspect_path, byte_len, digest)
            .map_err(|error| EdtError::new(format!("{relative}: {error}")))?,
    };
    Ok(Entry {
        path: relative,
        kind,
        metadata: descriptor,
        uuid,
        digest,
        byte_len,
    })
}
impl codec::CanonicalInventory for Inventory {
    fn len(&self) -> usize {
        self.entries.len()
    }
    fn file(&self, index: usize) -> codec::CanonicalFile<'_> {
        let entry = &self.entries[index];
        codec::CanonicalFile {
            path: &entry.path,
            kind: entry.kind,
            digest: entry.digest,
            byte_len: entry.byte_len,
        }
    }
    fn metadata_file(&self, index: usize) -> Result<bool, EdtError> {
        Ok(self.entries[index].metadata)
    }
    fn read(&self, index: usize) -> Result<Cow<'_, [u8]>, EdtError> {
        Ok(Cow::Owned(self.read_entry(index)?))
    }
}
pub(crate) fn hex(digest: Sha256Digest) -> String {
    digest
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
pub(crate) fn transfer(
    input: &mut dyn Read,
    mut output: Option<&mut dyn Write>,
) -> Result<(u64, Sha256Digest), EdtError> {
    let mut hash = Sha256::new();
    let mut count = 0u64;
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let size = input.read(&mut chunk).map_err(EdtError::source)?;
        if size == 0 {
            break;
        }
        count = count
            .checked_add(size as u64)
            .ok_or_else(|| EdtError::new("file length overflow"))?;
        hash.update(&chunk[..size]);
        if let Some(writer) = output.as_deref_mut() {
            writer.write_all(&chunk[..size]).map_err(EdtError::source)?;
        }
    }
    Ok((
        count,
        Sha256Digest::parse(&format!("{:x}", hash.finalize())).map_err(EdtError::source)?,
    ))
}
pub(crate) fn validate_path(path: &str) -> Result<(), EdtError> {
    if path.contains('\\') {
        return Err(EdtError::new(
            "disk inventory paths must use normalized separators",
        ));
    }
    ibcmd_xml::source_tree::validate_source_path_safety(path).map_err(EdtError::source)
}
pub(crate) fn ordinary(path: &Path, directory: bool) -> Result<(), EdtError> {
    let metadata = ordinary_any(path)?;
    if metadata.is_dir() != directory {
        return Err(EdtError::new(format!(
            "unexpected source entry kind: {}",
            path.display()
        )));
    }
    Ok(())
}
fn ordinary_any(path: &Path) -> Result<fs::Metadata, EdtError> {
    let metadata = fs::symlink_metadata(path).map_err(EdtError::source)?;
    if metadata.file_type().is_symlink()
        || reparse(&metadata)
        || (!metadata.is_file() && !metadata.is_dir())
    {
        return Err(EdtError::new(format!(
            "unsafe source entry: {}",
            path.display()
        )));
    }
    Ok(metadata)
}
#[cfg(windows)]
fn reparse(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    metadata.file_attributes() & 0x400 != 0
}
#[cfg(not(windows))]
fn reparse(_: &fs::Metadata) -> bool {
    false
}

// A successful inspection may seek over the BOM or stop after a UUID. Every
// pass is nevertheless hashed from raw offset zero through EOF. Seeking first
// drains and checks the previous pass, then hashes any skipped prefix in the new
// pass. Facts from bytes B can never be cached under transfer's digest of A.
struct FingerprintReader<R> {
    input: R,
    expected_len: u64,
    expected_digest: Sha256Digest,
    position: u64,
    hash: Sha256,
    verified: bool,
    overflow: bool,
}
impl<R: BufRead + Seek> FingerprintReader<R> {
    fn new(
        mut input: R,
        expected_len: u64,
        expected_digest: Sha256Digest,
    ) -> std::io::Result<Self> {
        input.seek(SeekFrom::Start(0))?;
        Ok(Self {
            input,
            expected_len,
            expected_digest,
            position: 0,
            hash: Sha256::new(),
            verified: false,
            overflow: false,
        })
    }
    fn check(&mut self) -> std::io::Result<()> {
        if self.overflow
            || self.position != self.expected_len
            || &self.hash.clone().finalize()[..] != self.expected_digest.as_bytes()
        {
            return Err(std::io::Error::other(
                "XML inspection bytes differ from inventory fingerprint",
            ));
        }
        self.verified = true;
        Ok(())
    }
    fn finish(&mut self) -> std::io::Result<()> {
        let mut buffer = [0; 64 * 1024];
        while self.read(&mut buffer)? != 0 {}
        self.check()
    }
}
impl<R: BufRead + Seek> Read for FingerprintReader<R> {
    fn read(&mut self, output: &mut [u8]) -> std::io::Result<usize> {
        if output.is_empty() {
            return Ok(0);
        }
        let bytes = self.fill_buf()?;
        let count = bytes.len().min(output.len());
        output[..count].copy_from_slice(&bytes[..count]);
        self.consume(count);
        Ok(count)
    }
}
impl<R: BufRead + Seek> BufRead for FingerprintReader<R> {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        if self.overflow {
            return Err(std::io::Error::other("XML fingerprint length overflow"));
        }
        if self.input.fill_buf()?.is_empty() && !self.verified {
            self.check()?;
        }
        self.input.fill_buf()
    }
    fn consume(&mut self, amount: usize) {
        let Ok(bytes) = self.input.fill_buf() else {
            self.overflow = true;
            return;
        };
        let amount = amount.min(bytes.len());
        self.hash.update(&bytes[..amount]);
        match self.position.checked_add(amount as u64) {
            Some(position) => self.position = position,
            None => self.overflow = true,
        }
        self.verified = false;
        self.input.consume(amount);
    }
}
impl<R: BufRead + Seek> Seek for FingerprintReader<R> {
    fn seek(&mut self, seek: SeekFrom) -> std::io::Result<u64> {
        let target = match seek {
            SeekFrom::Start(value) => value,
            SeekFrom::Current(delta) => self
                .position
                .checked_add_signed(delta)
                .ok_or_else(|| std::io::Error::other("invalid XML inspection seek"))?,
            SeekFrom::End(delta) => self
                .expected_len
                .checked_add_signed(delta)
                .ok_or_else(|| std::io::Error::other("invalid XML inspection seek"))?,
        };
        if target == self.position {
            return Ok(target);
        }
        self.finish()?;
        self.input.seek(SeekFrom::Start(0))?;
        self.position = 0;
        self.hash = Sha256::new();
        self.verified = false;
        self.overflow = false;
        let mut prefix = [0; 8192];
        while self.position < target {
            let count = (target - self.position).min(prefix.len() as u64) as usize;
            self.read_exact(&mut prefix[..count])?;
        }
        Ok(self.position)
    }
}

fn inspect_bytes(
    path: &str,
    bytes: &[u8],
) -> Result<(SourceKind, bool, Option<ObjectUuid>), EdtError> {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let mut kind = ibcmd_xml::source_tree::classify_source_path(path);
    let mut descriptor = false;
    let mut uuid = None;
    let root = crate::bounded::validate_xml_source_slice(path, bytes)?;
    if ext == "xml" {
        descriptor = root.local() == "MetaDataObject";
        if kind == SourceKind::OtherXml
            && matches!(
                root.local(),
                "MetaDataObject" | "Configuration" | "DefinedType"
            )
        {
            kind = SourceKind::MetadataXml;
        }
        if matches!(
            kind,
            SourceKind::ConfigurationRoot | SourceKind::MetadataXml
        ) {
            let mut cursor = Cursor::new(bytes);
            uuid = ibcmd_xml::source_tree::inspect_source_uuid(path, &mut cursor)
                .map_err(EdtError::source)?;
        }
    }
    Ok((kind, descriptor, uuid))
}

fn inspect(
    path: &str,
    physical: &Path,
    byte_len: u64,
    digest: Sha256Digest,
) -> Result<(SourceKind, bool, Option<ObjectUuid>), EdtError> {
    // Declared XML documents are validated completely. A prefix such as
    // <?xml inside BinaryData/TextDocument/image/module bytes is data; only
    // complete typed read/regeneration accounting can accept such carriers.
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let structured = crate::bounded::declared_xml(path);
    let mut kind = ibcmd_xml::source_tree::classify_source_path(path);
    let mut descriptor = false;
    let mut uuid = None;
    if structured {
        let mut input = FingerprintReader::new(
            std::io::BufReader::new(File::open(physical).map_err(EdtError::source)?),
            byte_len,
            digest,
        )
        .map_err(EdtError::source)?;
        let root = crate::bounded::validate_xml_source_reader(path, &mut input)?;
        input.finish().map_err(EdtError::source)?;
        if ext == "xml" {
            descriptor = root.local() == "MetaDataObject";
            if kind == SourceKind::OtherXml
                && matches!(
                    root.local(),
                    "MetaDataObject" | "Configuration" | "DefinedType"
                )
            {
                kind = SourceKind::MetadataXml;
            }
            if matches!(
                kind,
                SourceKind::ConfigurationRoot | SourceKind::MetadataXml
            ) {
                input.seek(SeekFrom::Start(0)).map_err(EdtError::source)?;
                uuid = ibcmd_xml::source_tree::inspect_source_uuid(path, &mut input)
                    .map_err(EdtError::source)?;
                // UUID inspection may return at the root start tag. Bind its
                // unconsumed suffix too, rather than accepting a partial hash.
                input.finish().map_err(EdtError::source)?;
            }
        }
    }
    Ok((kind, descriptor, uuid))
}

/// Canonical comparison form of a source path: Unicode NFC.
///
/// A directory tree can carry two spellings of the same name: macOS stores an
/// extracted archive's decomposed (NFD) names, while a freshly written tree
/// keeps the composed (NFC) spelling the writer was handed. Identity between a
/// source entry and its regenerated body is the same file, not the same byte
/// sequence of the name, so accounting matches on the NFC form. The stored
/// path is never rewritten — physical I/O and the published tree keep the
/// source spelling. For an all-ASCII path (the overwhelming majority, and every
/// path on Linux/Windows unless the source itself is decomposed) this is a
/// borrow/no-op.
pub(crate) fn normalized_path(path: &str) -> std::borrow::Cow<'_, str> {
    if path.is_ascii() {
        return std::borrow::Cow::Borrowed(path);
    }
    use unicode_normalization::UnicodeNormalization;
    let normalized = path.nfc().collect::<String>();
    if normalized == path {
        std::borrow::Cow::Borrowed(path)
    } else {
        std::borrow::Cow::Owned(normalized)
    }
}

/// Same file despite a name-spelling difference: equal, or equal after NFC.
pub(crate) fn paths_equivalent(left: &str, right: &str) -> bool {
    left == right || normalized_path(left) == normalized_path(right)
}

pub(crate) fn compare_bodies(
    source: &Inventory,
    rebuilt: &Inventory,
    index: usize,
    other: usize,
) -> Result<bool, EdtError> {
    let left = &source.entries[index];
    let right = &rebuilt.entries[other];
    if !paths_equivalent(&left.path, &right.path) {
        return Ok(false);
    }
    if left.digest == right.digest && left.byte_len == right.byte_len {
        return Ok(true);
    }
    let a = source.read_entry(index)?;
    let b = rebuilt.read_entry(other)?;
    codec::same_body_bytes(&left.path, &a, &b)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nfc_paths_match_decomposed_source_spelling_only_by_identity() {
        // "й" / "у" — the decomposed form macOS stores for a name extracted from an
        // archive; the composed form is what an EDT writer is handed.
        let composed = "Catalogs/ВК_ВидыСвязейУправленческойСтруктуры/ObjectModule.bsl";
        let decomposed =
            "Catalogs/ВК_ВидыСвязеи\u{0306}Управленческои\u{0306}Структуры/ObjectModule.bsl";
        assert_ne!(composed, decomposed);
        assert_eq!(normalized_path(decomposed).as_ref(), composed);
        assert!(paths_equivalent(composed, decomposed));
        assert!(paths_equivalent(decomposed, composed));
        // The ASCII fast path is a borrow and a no-op.
        assert!(matches!(
            normalized_path("CommonModules/Модуль/Module.bsl"),
            std::borrow::Cow::Borrowed(_)
        ));
        assert!(matches!(
            normalized_path("CommonModules/Модуль/Module.bsl"),
            std::borrow::Cow::Borrowed(_)
        ));
        // A genuinely different name is not folded into a match.
        assert!(!paths_equivalent(
            "Catalogs/Первый/ObjectModule.bsl",
            "Catalogs/Второй/ObjectModule.bsl"
        ));
    }

    #[test]
    #[ignore = "hash-bound genuine opaque SOAP template; read-only source, F owned snapshots"]
    fn genuine_opaque_template_names_remain_byte_exact() {
        let lab = PathBuf::from(std::env::var_os("IBCMD_EDT_LAB").expect("F lab"));
        let witness: serde_json::Value =
            serde_json::from_slice(&fs::read(lab.join("uha-opaque-name-witness-r1.json")).unwrap())
                .unwrap();
        let original = fs::read(witness["source"].as_str().unwrap()).unwrap();
        let expected = "a6f7a8b023c40c3cdc56f12a3786b117184272badd9f7db3b799bbe2e9a80161";
        assert_eq!(format!("{:x}", Sha256::digest(&original)), expected);
        let owner = tempfile::Builder::new()
            .prefix("opaque-name-")
            .tempdir_in(&lab)
            .unwrap();
        let source = owner.path().join("source");
        let relative = "DataProcessors/Owner/Templates/Template/Ext/Template.bin";
        fs::create_dir_all(source.join("DataProcessors/Owner/Templates/Template/Ext")).unwrap();
        fs::write(source.join(relative), &original).unwrap();
        let inventory = Inventory::snapshot(&source, &owner.path().join("snapshot")).unwrap();
        assert!(!inventory.entries[0].metadata);
        assert_eq!(inventory.read_entry(0).unwrap(), original);
        let copied = inventory.copy_to(&owner.path().join("published")).unwrap();
        assert_eq!(fs::read(copied.root.join(relative)).unwrap(), original);
        assert!(compare_bodies(&inventory, &copied, 0, 0).unwrap());
        assert_eq!(
            format!(
                "{:x}",
                Sha256::digest(fs::read(witness["source"].as_str().unwrap()).unwrap())
            ),
            expected
        );
        binary_template_roundtrip(owner.path(), &original);
    }
    #[test]
    #[ignore = "hash-bound genuine TextDocument with XML encoding declaration; F lab only"]
    fn genuine_text_xml_declaration_remains_opaque() {
        let lab = PathBuf::from(std::env::var_os("IBCMD_EDT_LAB").expect("F lab"));
        let evidence: serde_json::Value = serde_json::from_slice(
            &fs::read(lab.join("uha-opaque-nonutf8-declarations-r1.json")).unwrap(),
        )
        .unwrap();
        let witness = &evidence["first_by_inventory_directory_order"];
        assert_eq!(witness["template_type"], "TextDocument");
        let original_path = PathBuf::from(evidence["source"].as_str().unwrap())
            .join(witness["path"].as_str().unwrap());
        let original = fs::read(&original_path).unwrap();
        assert_eq!(
            format!("{:x}", Sha256::digest(&original)),
            "986c0f1577250d3c8b8c82df56fbe4d39d2016acbbce98ead3a4e744d91004de"
        );
        assert_eq!(
            format!(
                "{:x}",
                Sha256::digest(fs::read(witness["descriptor_path"].as_str().unwrap()).unwrap())
            ),
            "b4ebcb4d428251a11b369afd11a0312e86814f1d77b61ca0bd1871d29379da57"
        );
        let owner = tempfile::Builder::new()
            .prefix("opaque-text-")
            .tempdir_in(&lab)
            .unwrap();
        let body = original.strip_prefix(b"\xef\xbb\xbf").unwrap();
        opaque_template_roundtrip(owner.path(), body, "TextDocument", "Template.txt");
        assert_eq!(fs::read(original_path).unwrap(), original);
    }
    fn binary_template_roundtrip(owner: &Path, original: &[u8]) {
        opaque_template_roundtrip(owner, original, "BinaryData", "Template.bin");
    }
    fn opaque_template_roundtrip(owner: &Path, original: &[u8], kind: &str, carrier: &str) {
        // A known BinaryData template actually consumes and regenerates this
        // entire body. The label exception grants no unclaimed-file waiver.
        use morph1c_core::ir::{
            HelpPage, HelpResource, MetadataObject, ObjectKind, PictureBody, PropertyValue,
            Template, Token, Uuid,
        };
        let options = morph1c_pipeline::ConvertOptions::default()
            .with_target_version(morph1c_core::version::FormatVersion::new(2, 21));
        let fixture = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/subsystem-ci/src"
        ));
        let mut config =
            morph1c_pipeline::read_config(morph1c_pipeline::Format::Designer, fixture, &options)
                .unwrap()
                .0;
        let field = morph1c_core::spec::metadata::common_template::F_TEMPLATE_TYPE;
        let properties = vec![(field, PropertyValue::Enum(Token::new(kind)))];
        let mut template = MetadataObject::new(
            ObjectKind::new("CommonTemplate"),
            "OpaqueSoap",
            Uuid([0x71; 16]),
        );
        template.properties = properties.clone();
        let mut help_owner = config
            .objects
            .iter()
            .find(|object| object.kind.as_str() == "Catalog")
            .unwrap()
            .clone();
        help_owner.name = "OpaqueHelp".into();
        help_owner.uuid = Uuid([0x72; 16]);
        help_owner.help.push(HelpPage {
            lang: "ru".into(),
            body: "<html>help</html>".into(),
        });
        help_owner.help_resources.push(HelpResource {
            rel_path: "nested/payload.xml".into(),
            bytes: original.to_vec(),
        });
        template.templates.push(Template {
            name: "OpaqueSoap".into(),
            properties,
            body: Some(original.to_vec()),
            pages: Vec::new(),
            resources: Vec::new(),
            source_edt_lf: false,
        });
        config.objects.push(template);
        config.objects.push(help_owner);
        let mut picture = MetadataObject::new(
            ObjectKind::new("CommonPicture"),
            "OpaquePicture",
            Uuid([0x73; 16]),
        );
        picture.picture = Some(PictureBody {
            file_name: "Picture.xml".into(),
            bytes: original.to_vec(),
        });
        config.objects.push(picture);
        let native = owner.join("native-template");
        morph1c_pipeline::write_config(morph1c_pipeline::Format::Designer, &config, &native)
            .unwrap();
        let native_path = format!("CommonTemplates/OpaqueSoap/Ext/{carrier}");
        let original_native = fs::read(native.join(&native_path)).unwrap();
        let conversion_options = crate::ConversionOptions {
            edt_version: "2025.2.3".into(),
            xml_dialect: "2.21".into(),
            runtime_version: Some("8.5.1".into()),
        };
        let converted = crate::read_directory_source(&native)
            .unwrap()
            .xml_to_edt(&conversion_options)
            .unwrap();
        assert!(
            converted
                .accounting
                .iter()
                .any(|file| file.path == native_path
                    && file.disposition == crate::Disposition::Converted)
        );
        let edt = owner.join("edt-template");
        converted.publish_new(&edt).unwrap();
        assert_eq!(
            fs::read(edt.join(format!("src/CommonTemplates/OpaqueSoap/{carrier}"))).unwrap(),
            original
        );
        assert_eq!(
            fs::read(edt.join("src/Catalogs/OpaqueHelp/Help/_files/nested/payload.xml")).unwrap(),
            original
        );
        assert_eq!(
            fs::read(edt.join("src/CommonPictures/OpaquePicture/Picture.xml")).unwrap(),
            original
        );
        // Independent typed body read, without the original XML transport.
        fs::remove_dir_all(edt.join(".ibcmd-provenance")).unwrap();
        let returned = crate::read_directory_source(&edt)
            .unwrap()
            .edt_to_xml(&conversion_options)
            .unwrap();
        let xml = owner.join("returned-template");
        returned.publish_new(&xml).unwrap();
        assert_eq!(fs::read(xml.join(native_path)).unwrap(), original_native);
        assert_eq!(
            fs::read(xml.join("Catalogs/OpaqueHelp/Ext/Help/_files/nested/payload.xml")).unwrap(),
            original
        );
        assert_eq!(
            fs::read(xml.join("CommonPictures/OpaquePicture/Ext/Picture/Picture.xml")).unwrap(),
            original
        );
    }
    #[test]
    fn xml_looking_binary_payloads_remain_opaque_and_unknown_files_still_fail() {
        for bytes in [
            b"<?xml version='1.0'?><broken>".as_slice(),
            b"<?xml version='1.0'?><!DOCTYPE payload [<!ENTITY e 'literal'>]><payload>&e;</payload>",
            b"<?xml version='1.0'?><payload>\0\xff</payload>",
            b"<?xml version='1.0' encoding='windows-1251'?><payload/>",
        ] {
            let owner = tempfile::tempdir().unwrap();
            binary_template_roundtrip(owner.path(), bytes);
            let text_owner = tempfile::tempdir().unwrap();
            opaque_template_roundtrip(text_owner.path(), bytes, "TextDocument", "Template.txt");
        }
        let owner = tempfile::tempdir().unwrap();
        let fixture = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/subsystem-ci/src"
        ));
        let source = Inventory::snapshot(fixture, &owner.path().join("native")).unwrap();
        fs::write(
            source.root.join("orphan.bin"),
            b"<?xml version='1.0'?><broken>",
        )
        .unwrap();
        let options = crate::ConversionOptions {
            edt_version: "2025.2.3".into(),
            xml_dialect: "2.21".into(),
            runtime_version: Some("8.5.1".into()),
        };
        assert!(
            crate::read_directory_source(&source.root)
                .unwrap()
                .xml_to_edt(&options)
                .is_err()
        );
        fs::remove_file(source.root.join("orphan.bin")).unwrap();
        let orphan = source
            .root
            .join("CommonTemplates/Unknown/Help/_files/payload.xml");
        fs::create_dir_all(orphan.parent().unwrap()).unwrap();
        fs::write(&orphan, b"<?xml version='1.0'?><broken>").unwrap();
        assert!(
            crate::read_directory_source(&source.root)
                .unwrap()
                .xml_to_edt(&options)
                .is_err()
        );
        fs::remove_file(orphan).unwrap();
        let orphan_picture = source
            .root
            .join("CommonPictures/Unknown/Ext/Picture/Picture.xml");
        fs::create_dir_all(orphan_picture.parent().unwrap()).unwrap();
        fs::write(orphan_picture, b"<?xml version='1.0'?><broken>").unwrap();
        assert!(
            crate::read_directory_source(&source.root)
                .unwrap()
                .xml_to_edt(&options)
                .is_err()
        );
        fs::write(
            source.root.join("Configuration.xml"),
            b"<?xml version='1.0'?><broken>",
        )
        .unwrap();
        assert!(
            crate::read_directory_source(&source.root)
                .unwrap_err()
                .to_string()
                .contains("Configuration.xml:")
        );
    }
    #[test]
    fn source_operation_opaque_deep_xml_is_fully_accounted_in_both_routes() {
        let owner = tempfile::tempdir().unwrap();
        let mut xml = String::from("<?xml version='1.0' encoding='UTF-8'?><payload");
        for index in 0..300 {
            xml.push_str(&format!(" a{index}='value'"));
        }
        xml.push('>');
        for _ in 0..400 {
            xml.push_str("<nested>");
        }
        xml.push_str("<name>../human label</name>");
        for _ in 0..400 {
            xml.push_str("</nested>");
        }
        xml.push_str("</payload>");
        assert!(
            crate::bounded::validate_xml(
                "CommonTemplates/OpaqueSoap/Ext/Template.bin",
                xml.as_bytes()
            )
            .is_err()
        );
        binary_template_roundtrip(owner.path(), xml.as_bytes());
    }
    #[test]
    #[ignore = "whole native host canonical disk census; F report, shared heavy FIFO"]
    fn whole_native_host_model_disk_acceptance() {
        let root =
            PathBuf::from(std::env::var_os("IBCMD_EDT_NATIVE_MODEL_ROOT").expect("native corpus"));
        let output = PathBuf::from(
            std::env::var_os("IBCMD_EDT_NATIVE_MODEL_REPORT").expect("new F lab report"),
        );
        assert!(
            root.is_absolute()
                && output.starts_with(Path::new("F:/ibcmd/lab/07"))
                && !output.exists()
        );
        let started = std::time::Instant::now();
        let progress_path = output.with_extension("progress.json");
        let phase = |name: &str, files: Option<usize>| {
            let progress = serde_json::json!({"phase": name, "elapsed_seconds": started.elapsed().as_secs_f64(), "files": files});
            fs::write(
                &progress_path,
                serde_json::to_vec_pretty(&progress).unwrap(),
            )
            .unwrap();
        };
        phase("inventory", None);
        let inventory = match Inventory::scan(&root) {
            Ok(inventory) => inventory,
            Err(error) => {
                fs::write(&output, serde_json::to_vec_pretty(&serde_json::json!({
                    "status": "FAIL", "phase": "inventory", "source": root,
                    "elapsed_seconds": started.elapsed().as_secs_f64(), "error": error.to_string(),
                    "canonical_model_attempted": false, "source_inventory_complete": false
                })).unwrap()).unwrap();
                phase("failed_inventory", None);
                panic!("inventory failed: {error}");
            }
        };
        let inventory_seconds = started.elapsed().as_secs_f64();
        #[derive(serde::Serialize)]
        struct Row<'a> {
            path: &'a str,
            bytes: u64,
            sha256: String,
        }
        let rows = inventory
            .entries
            .iter()
            .map(|entry| Row {
                path: &entry.path,
                bytes: entry.byte_len,
                sha256: entry.digest.to_string(),
            })
            .collect::<Vec<_>>();
        let source_tree_sha256 =
            format!("{:x}", Sha256::digest(serde_json::to_vec(&rows).unwrap()));
        drop(rows);
        let options = crate::ConversionOptions {
            edt_version: "2025.2.3".into(),
            xml_dialect: std::env::var("IBCMD_EDT_NATIVE_MODEL_DIALECT")
                .unwrap_or_else(|_| "2.20".into()),
            runtime_version: None,
        };
        phase("canonical_model", Some(inventory.entries.len()));
        let result = codec::canonical_inventory_with_policy(
            &inventory,
            &options,
            ibcmd_core::source_policy::SourceOperationPolicy::source_operation(),
        );
        // Re-scan the complete source after the authoritative model operation.
        phase("source_verification", Some(inventory.entries.len()));
        let unchanged = inventory.verify();
        let mut report = serde_json::json!({ "source": root, "files": inventory.entries.len(), "source_bytes": inventory.bytes, "source_tree_sha256": source_tree_sha256, "inventory_seconds": inventory_seconds, "elapsed_seconds": started.elapsed().as_secs_f64(), "source_unchanged": unchanged.is_ok() });
        match &result {
            Ok(model) => {
                report["status"] = if unchanged.is_ok() { "PASS" } else { "FAIL" }.into();
                report["objects"] = model.len().into();
                report["assets"] = model
                    .objects()
                    .iter()
                    .map(|o| o.assets().len())
                    .sum::<usize>()
                    .into();
            }
            Err(error) => {
                report["status"] = "FAIL".into();
                report["error"] = error.to_string().into();
            }
        }
        if let Err(error) = &unchanged {
            report["source_verification_error"] = error.to_string().into();
        }
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(output)
            .unwrap();
        file.write_all(&serde_json::to_vec_pretty(&report).unwrap())
            .unwrap();
        file.sync_all().unwrap();
        phase("complete", Some(inventory.entries.len()));
        unchanged.unwrap();
        result.unwrap();
    }
    #[test]
    fn snapshot_has_no_aggregate_buffer_and_detects_tampering() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("opaque.bin"), b"opaque unchanged").unwrap();
        let copy = Inventory::snapshot(&source, &root.path().join("snapshot")).unwrap();
        fs::write(source.join("opaque.bin"), b"user input changed later").unwrap();
        assert_eq!(copy.read_entry(0).unwrap(), b"opaque unchanged");
        fs::write(copy.root.join("opaque.bin"), b"opaque tampered!").unwrap();
        assert!(copy.verify().is_err());
        assert!(copy.read_entry(0).is_err());
    }
    #[test]
    fn directory_depth_is_not_a_fixed_inventory_validity_limit() {
        let owner = tempfile::tempdir().unwrap();
        let source = owner.path().join("source");
        let relative = format!("{}body.bin", "a/".repeat(70));
        let path = source.join(&relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"exact body").unwrap();
        assert!(ibcmd_xml::source_tree::SourcePath::new(&relative).is_err());
        let copied = Inventory::snapshot(&source, &owner.path().join("snapshot")).unwrap();
        assert_eq!(copied.entries.len(), 1);
        assert_eq!(copied.read_entry(0).unwrap(), b"exact body");
        copied.verify().unwrap();
    }
    #[test]
    #[cfg(windows)]
    fn ntfs_unicode_component_is_checked_by_filesystem_not_utf8_byte_quota() {
        let owner = tempfile::tempdir().unwrap();
        let source = owner.path().join("source");
        fs::create_dir(&source).unwrap();
        let name = format!("{}.bin", "Имя".repeat(50));
        assert!(ibcmd_xml::source_tree::SourcePath::new(&name).is_err());
        fs::write(source.join(&name), b"exact body").unwrap();
        let copied = Inventory::snapshot(&source, &owner.path().join("snapshot")).unwrap();
        assert_eq!(copied.entries[0].path, name);
        assert_eq!(copied.read_entry(0).unwrap(), b"exact body");
        copied.verify().unwrap();
    }
    #[test]
    fn missing_extra_and_same_length_edits_fail_verification() {
        for action in 0..3 {
            let root = tempfile::tempdir().unwrap();
            fs::write(root.path().join("body.bin"), b"1234").unwrap();
            let original = Inventory::scan(root.path()).unwrap();
            match action {
                0 => fs::remove_file(root.path().join("body.bin")).unwrap(),
                1 => fs::write(root.path().join("extra.bin"), b"1234").unwrap(),
                _ => fs::write(root.path().join("body.bin"), b"4321").unwrap(),
            }
            assert!(original.verify().is_err());
        }
    }
    #[test]
    fn path_aliases_unsafe_entries_and_duplicate_identities_fail() {
        for unsafe_path in [
            "../outside",
            "/absolute",
            "a//b",
            "a/./b",
            "a\\b",
            "a/NUL",
            "a/.git/HEAD",
        ] {
            assert!(validate_path(unsafe_path).is_err(), "{unsafe_path}");
        }
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("broken.xml"), b"<a>").unwrap();
        assert!(Inventory::scan(root.path()).is_err());
        fs::remove_file(root.path().join("broken.xml")).unwrap();
        for path in ["one.xml", "two.xml"] {
            fs::write(root.path().join(path), b"<MetaDataObject><Catalog uuid='11111111-1111-1111-1111-111111111111'/></MetaDataObject>").unwrap();
        }
        assert!(
            Inventory::scan(root.path())
                .unwrap_err()
                .to_string()
                .contains("duplicate")
        );
    }
    #[test]
    fn verified_xml_rejects_equal_length_edits_uuid_changes_and_roster_changes() {
        const XML: &[u8] = b"<MetaDataObject><Catalog uuid='11111111-1111-1111-1111-111111111111'/></MetaDataObject>";
        for action in 0..5 {
            let root = tempfile::tempdir().unwrap();
            let path = root.path().join("owner.xml");
            fs::write(&path, XML).unwrap();
            let inventory = Inventory::scan(root.path()).unwrap();
            inventory.verify().unwrap();
            match action {
                0 => {
                    let mut changed = XML.to_vec();
                    let index = changed.iter().position(|c| *c == b'1').unwrap();
                    changed[index] = b'2';
                    fs::write(&path, changed).unwrap();
                }
                1 => {
                    let mut changed = XML.to_vec();
                    changed[0] = b'!';
                    fs::write(&path, changed).unwrap();
                }
                2 => fs::rename(&path, root.path().join("renamed.xml")).unwrap(),
                3 => fs::write(root.path().join("extra.xml"), b"<extra/>").unwrap(),
                _ => fs::remove_file(&path).unwrap(),
            }
            assert!(inventory.verify().is_err(), "action {action}");
        }
    }

    #[test]
    fn copies_keep_fresh_hashes_and_copied_tampering_is_rejected() {
        let owner = tempfile::tempdir().unwrap();
        let source = owner.path().join("source");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("body.xml"), b"<body>A</body>").unwrap();
        let inventory = Inventory::scan(&source).unwrap();
        let copied = inventory.copy_to(&owner.path().join("copy")).unwrap();
        assert_eq!(inventory.entries, copied.entries);
        copied.verify().unwrap();
        fs::write(copied.root.join("body.xml"), b"<body>B</body>").unwrap();
        assert!(copied.verify().is_err());
        fs::write(source.join("body.xml"), b"<body>B</body>").unwrap();
        assert!(
            inventory
                .copy_to(&owner.path().join("changed-copy"))
                .is_err()
        );
    }

    #[test]
    fn initial_inspection_cannot_bind_other_bytes_then_accept_restored_source() {
        let owner = tempfile::tempdir().unwrap();
        let path = owner.path().join("body.xml");
        let a = b"<body>A</body>";
        let b = b"<body>B</body>";
        let (length, digest) = transfer(&mut &a[..], None).unwrap();
        fs::write(&path, b).unwrap();
        assert!(inspect("body.xml", &path, length, digest).is_err());
        fs::write(&path, a).unwrap();
        let inventory = Inventory::scan(owner.path()).unwrap();
        inventory.verify().unwrap();
    }

    #[test]
    fn fingerprint_binds_bom_seeks_and_partial_uuid_tail_with_tiny_buffers() {
        for bom in [false, true] {
            let xml = format!(
                "{}<MetaDataObject uuid='11111111-1111-1111-1111-111111111111'><tail>Кириллица</tail></MetaDataObject>",
                if bom { "\u{feff}" } else { "" }
            );
            let (length, digest) = transfer(&mut xml.as_bytes(), None).unwrap();
            let input = std::io::BufReader::with_capacity(3, std::io::Cursor::new(xml.as_bytes()));
            let mut input = FingerprintReader::new(input, length, digest).unwrap();
            let root = crate::bounded::validate_xml_source_reader("owner.xml", &mut input).unwrap();
            assert_eq!(root.local(), "MetaDataObject");
            input.finish().unwrap();
            input.seek(SeekFrom::Start(0)).unwrap();
            let uuid =
                ibcmd_xml::source_tree::inspect_source_uuid("owner.xml", &mut input).unwrap();
            assert!(uuid.is_some());
            assert!(input.position < length, "UUID returns before tail");
            input.finish().unwrap();
            assert_eq!(input.position, length);
        }
    }

    #[test]
    fn partial_inspection_must_hash_the_unconsumed_tail() {
        let bytes =
            b"<root uuid='11111111-1111-1111-1111-111111111111'><tail>A</tail></root>".to_vec();
        let (length, digest) = transfer(&mut &bytes[..], None).unwrap();
        let input = std::io::Cursor::new(bytes);
        let mut input = FingerprintReader::new(input, length, digest).unwrap();
        let uuid = ibcmd_xml::source_tree::inspect_source_uuid("owner.xml", &mut input).unwrap();
        assert!(uuid.is_some());
        assert!(input.position < length);
        let bytes = input.input.get_mut();
        let index = bytes.iter().position(|byte| *byte == b'A').unwrap();
        bytes[index] = b'B';
        assert!(input.finish().is_err());
    }

    #[test]
    fn changed_pass_is_rejected_before_aba_seek_can_restore_original() {
        struct ReplacingReader {
            input: std::io::Cursor<Vec<u8>>,
            replacements: std::collections::VecDeque<Vec<u8>>,
        }
        impl Read for ReplacingReader {
            fn read(&mut self, output: &mut [u8]) -> std::io::Result<usize> {
                self.input.read(output)
            }
        }
        impl BufRead for ReplacingReader {
            fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
                self.input.fill_buf()
            }
            fn consume(&mut self, count: usize) {
                self.input.consume(count);
            }
        }
        impl Seek for ReplacingReader {
            fn seek(&mut self, position: SeekFrom) -> std::io::Result<u64> {
                if matches!(position, SeekFrom::Start(0))
                    && let Some(bytes) = self.replacements.pop_front()
                {
                    self.input = std::io::Cursor::new(bytes);
                }
                self.input.seek(position)
            }
        }
        let a = b"<body>A</body>".to_vec();
        let b = b"<body>B</body>".to_vec();
        let (length, digest) = transfer(&mut &a[..], None).unwrap();
        let raw = ReplacingReader {
            input: std::io::Cursor::new(a.clone()),
            replacements: [a.clone(), b, a].into(),
        };
        let mut guarded = FingerprintReader::new(raw, length, digest).unwrap();
        guarded.finish().unwrap();
        guarded.seek(SeekFrom::Start(0)).unwrap();
        // B can have valid XML and the same length, but its completed pass may
        // not be followed by a seek back to A and accepted as A's facts.
        assert!(guarded.seek(SeekFrom::Start(0)).is_ok()); // no movement at offset zero
        assert!(guarded.finish().is_err());
        assert!(guarded.seek(SeekFrom::Start(0)).is_err());
        assert_eq!(guarded.input.replacements.len(), 1);
    }

    #[test]
    fn scan_with_hint_reuses_unchanged_and_re_inspects_modified_xml() {
        let owner = tempfile::tempdir().unwrap();
        let root = owner.path().join("project");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(
            root.join("src/one.xml"),
            b"<MetaDataObject><Catalog uuid='11111111-1111-1111-1111-111111111111'/></MetaDataObject>",
        )
        .unwrap();
        fs::write(root.join("src/body.bin"), b"unchanged").unwrap();
        let initial = Inventory::scan(&root).unwrap();
        let sub = initial.sub_inventory("src/").unwrap();
        let direct_sub = Inventory::scan(&root.join("src")).unwrap();
        assert_eq!(sub.entries, direct_sub.entries);
        assert_eq!(sub.bytes, direct_sub.bytes);

        fs::write(
            root.join("src/two.xml"),
            b"<MetaDataObject><Catalog uuid='22222222-2222-2222-2222-222222222222'/></MetaDataObject>",
        )
        .unwrap();
        let updated = Inventory::scan_with_hint(&root.join("src"), &sub).unwrap();
        let fresh = Inventory::scan(&root.join("src")).unwrap();
        assert_eq!(updated.entries, fresh.entries);
        assert_eq!(updated.bytes, fresh.bytes);

        fs::write(root.join("src/one.xml"), b"<broken>").unwrap();
        assert!(Inventory::scan_with_hint(&root.join("src"), &sub).is_err());

        let rebase_root = owner.path().join("rebase");
        fs::create_dir_all(rebase_root.join("src")).unwrap();
        fs::write(rebase_root.join("src/.project"), b"<broken>").unwrap();
        let outer = Inventory::scan(&rebase_root).unwrap();
        assert!(outer.sub_inventory("src/").is_err());
        assert!(Inventory::scan(&rebase_root.join("src")).is_err());
    }

    #[test]
    #[ignore = "actual >256MiB streaming disk IO; F lab only, queue shared heavy FIFO"]
    fn streamed_opaque_above_historical_file_limit_is_not_retained() {
        let lab = PathBuf::from(std::env::var_os("IBCMD_EDT_LAB").expect("F lab"));
        assert!(lab.starts_with(Path::new("F:/ibcmd/lab/07")));
        let owner = tempfile::Builder::new()
            .prefix("disk-large-")
            .tempdir_in(lab)
            .unwrap();
        let source = owner.path().join("source");
        fs::create_dir(&source).unwrap();
        let mut file = File::create(source.join("large.bin")).unwrap();
        let chunk = [0x5a; 64 * 1024];
        let length = 256u64 * 1024 * 1024 + 17;
        for _ in 0..length / chunk.len() as u64 {
            file.write_all(&chunk).unwrap();
        }
        file.write_all(&chunk[..17]).unwrap();
        file.sync_all().unwrap();
        drop(file);
        let inventory = Inventory::snapshot(&source, &owner.path().join("snapshot")).unwrap();
        assert_eq!(inventory.entries.len(), 1);
        assert_eq!(inventory.bytes, length);
        let copied = inventory
            .copy_to(&owner.path().join("published-stage"))
            .unwrap();
        assert_eq!(copied.entries, inventory.entries);
        copied.verify().unwrap();
        // The inventory type holds only path/kind/identity/length/digest; this
        // exercise never calls read_entry or creates a payload-sized Vec.
    }
}
