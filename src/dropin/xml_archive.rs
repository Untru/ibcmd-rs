//! Clean-room ZIP archive reader and writer for native drop-in `--archive`
//! XML exports and archive-backed XML imports (`config export --archive`,
//! `config export objects --archive`, `config import <file.zip>`,
//! `config import files --archive=<file.zip>`).
//!
//! Matches native `ibcmd` ZIP layout (measured on 8.5.1.1529):
//! - standard 32-bit ZIP with UTF-8 flag (`0x0800`) and `/` separators;
//! - explicit directory entries (method 0, DOS directory attribute `0x10`);
//! - DEFLATE (method 8) for non-empty files and Stored (method 0) for empty
//!   files;
//! - strict Zip-Slip, size/entry-count, duplicate-entry and CRC-32 validation
//!   on extraction.

use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};

const LOCAL_FILE_HEADER_SIG: u32 = 0x0403_4b50;
const CENTRAL_DIR_HEADER_SIG: u32 = 0x0201_4b50;
const EOCD_SIG: u32 = 0x0605_4b50;

const ZIP_VERSION_NEEDED: u16 = 20;
const ZIP_VERSION_MADE_BY: u16 = 20;
const ZIP_FLAG_UTF8: u16 = 0x0800;
const ZIP_METHOD_STORED: u16 = 0;
const ZIP_METHOD_DEFLATE: u16 = 8;
const DOS_ATTR_DIRECTORY: u32 = 0x10;

const MAX_ARCHIVE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 200_000;
const MAX_UNCOMPRESSED_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// A private temporary directory removed automatically on drop.
pub(crate) struct PrivateTempDir {
    path: PathBuf,
}

impl PrivateTempDir {
    pub(crate) fn new(prefix: &str) -> Result<Self> {
        let path = std::env::temp_dir().join(format!(
            "ibcmd-rs-{prefix}-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        create_private_dir(&path)?;
        Ok(Self { path })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for PrivateTempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn create_private_dir(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .mode(0o700)
            .create(path)
            .with_context(|| format!("failed to create private directory {}", path.display()))?;
    }
    #[cfg(not(unix))]
    {
        fs::create_dir(path)
            .with_context(|| format!("failed to create private directory {}", path.display()))?;
    }
    Ok(())
}

/// Resolves an archive destination path, refusing parent traversal, directory
/// separators at the tail, and existing directories.
pub(crate) fn validate_archive_destination(path: &Path) -> Result<PathBuf> {
    ensure!(
        !path
            .components()
            .any(|part| matches!(part, Component::ParentDir)),
        "parent traversal in archive path is not allowed: {}",
        path.display()
    );
    let raw = path.as_os_str().as_encoded_bytes();
    ensure!(
        !raw.is_empty()
            && raw != b"."
            && !raw.ends_with(b"/.")
            && !raw.ends_with(b"/")
            && !(cfg!(windows) && (raw.ends_with(b"\\.") || raw.ends_with(b"\\"))),
        "archive path must name a file: {}",
        path.display()
    );
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .context("failed to determine current directory")?
            .join(path)
    };
    if let Ok(meta) = fs::symlink_metadata(&absolute) {
        ensure!(
            !meta.is_dir(),
            "archive destination is an existing directory: {}",
            path.display()
        );
    }
    let parent = absolute
        .parent()
        .context("archive destination has no parent")?;
    ibcmd_xml::source_tree::check_overwrite(parent)?;
    Ok(absolute)
}

/// Packs all directories and files under `src_dir` into a standard ZIP archive
/// and publishes it atomically to `dest_zip`.
pub(crate) fn pack_directory_to_zip(src_dir: &Path, dest_zip: &Path) -> Result<usize> {
    let dest = validate_archive_destination(dest_zip)?;
    let mut entries = Vec::new();
    collect_tree(src_dir, src_dir, &mut entries)?;
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    ensure!(
        entries.len() <= u16::MAX as usize,
        "ZIP archive entry limit exceeded ({} > {})",
        entries.len(),
        u16::MAX
    );

    let entry_count = u16::try_from(entries.len()).context("ZIP entry count exceeds u16::MAX")?;
    let mut archive = Vec::new();
    let mut central = Vec::new();
    let mut file_count = 0usize;

    for (name, is_dir, full_path) in entries {
        let name_bytes = name.as_bytes();
        ensure!(
            name_bytes.len() <= u16::MAX as usize,
            "ZIP entry path is too long: {name}"
        );
        let local_offset = u32::try_from(archive.len())
            .context("ZIP archive exceeds 4 GiB standard ZIP32 limit")?;

        let (method, crc32, uncompressed_len, compressed) = if is_dir {
            (ZIP_METHOD_STORED, 0u32, 0u32, Vec::new())
        } else {
            file_count += 1;
            let raw = fs::read(&full_path)
                .with_context(|| format!("failed to read {}", full_path.display()))?;
            let raw_len = u32::try_from(raw.len())
                .with_context(|| format!("file exceeds 4 GiB ZIP32 limit: {name}"))?;
            let crc = crc32_of(&raw);
            if raw.is_empty() {
                (ZIP_METHOD_STORED, crc, 0, Vec::new())
            } else {
                let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
                encoder.write_all(&raw)?;
                let deflated = encoder.finish()?;
                if deflated.len() < raw.len() {
                    (ZIP_METHOD_DEFLATE, crc, raw_len, deflated)
                } else {
                    (ZIP_METHOD_STORED, crc, raw_len, raw)
                }
            }
        };
        let compressed_len = u32::try_from(compressed.len())
            .with_context(|| format!("compressed entry exceeds 4 GiB ZIP32 limit: {name}"))?;
        let name_len = name_bytes.len() as u16;
        let ext_attr = if is_dir { DOS_ATTR_DIRECTORY } else { 0 };

        // Local file header
        push_u32(&mut archive, LOCAL_FILE_HEADER_SIG);
        push_u16(&mut archive, ZIP_VERSION_NEEDED);
        push_u16(&mut archive, ZIP_FLAG_UTF8);
        push_u16(&mut archive, method);
        push_u16(&mut archive, 0); // mod time
        push_u16(&mut archive, 0); // mod date
        push_u32(&mut archive, crc32);
        push_u32(&mut archive, compressed_len);
        push_u32(&mut archive, uncompressed_len);
        push_u16(&mut archive, name_len);
        push_u16(&mut archive, 0); // extra len
        archive.extend_from_slice(name_bytes);
        archive.extend_from_slice(&compressed);

        // Central directory file header
        push_u32(&mut central, CENTRAL_DIR_HEADER_SIG);
        push_u16(&mut central, ZIP_VERSION_MADE_BY);
        push_u16(&mut central, ZIP_VERSION_NEEDED);
        push_u16(&mut central, ZIP_FLAG_UTF8);
        push_u16(&mut central, method);
        push_u16(&mut central, 0); // mod time
        push_u16(&mut central, 0); // mod date
        push_u32(&mut central, crc32);
        push_u32(&mut central, compressed_len);
        push_u32(&mut central, uncompressed_len);
        push_u16(&mut central, name_len);
        push_u16(&mut central, 0); // extra len
        push_u16(&mut central, 0); // comment len
        push_u16(&mut central, 0); // disk number start
        push_u16(&mut central, 0); // internal attrs
        push_u32(&mut central, ext_attr);
        push_u32(&mut central, local_offset);
        central.extend_from_slice(name_bytes);
    }

    let central_offset =
        u32::try_from(archive.len()).context("ZIP archive exceeds 4 GiB standard ZIP32 limit")?;
    let central_size =
        u32::try_from(central.len()).context("ZIP central directory exceeds 4 GiB ZIP32 limit")?;
    archive.extend_from_slice(&central);

    // End of central directory record
    push_u32(&mut archive, EOCD_SIG);
    push_u16(&mut archive, 0); // disk number
    push_u16(&mut archive, 0); // disk with central dir
    push_u16(&mut archive, entry_count);
    push_u16(&mut archive, entry_count);
    push_u32(&mut archive, central_size);
    push_u32(&mut archive, central_offset);
    push_u16(&mut archive, 0); // comment length

    crate::infobase::export_commands::guarded_write(&dest, &archive)?;
    Ok(file_count)
}

fn collect_tree(root: &Path, dir: &Path, out: &mut Vec<(String, bool, PathBuf)>) -> Result<()> {
    let mut items = Vec::new();
    for entry in fs::read_dir(dir).with_context(|| format!("failed to read {}", dir.display()))? {
        let entry = entry?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)
            .with_context(|| format!("failed to stat {}", path.display()))?;
        ensure!(
            !meta.file_type().is_symlink(),
            "refusing to archive symlink: {}",
            path.display()
        );
        items.push((path, meta.is_dir()));
    }
    items.sort_by(|left, right| left.0.cmp(&right.0));
    for (path, is_dir) in items {
        let relative = path
            .strip_prefix(root)
            .context("archive path escaped source root")?;
        let mut zip_name = relative
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        if is_dir {
            zip_name.push('/');
            out.push((zip_name, true, path.clone()));
            collect_tree(root, &path, out)?;
        } else {
            out.push((zip_name, false, path));
        }
    }
    Ok(())
}

/// Safely extracts a ZIP archive into `dest_dir`, verifying UTF-8/safe paths,
/// bounds, and exact CRC-32 checksums.
pub(crate) fn extract_zip_to_directory(zip_path: &Path, dest_dir: &Path) -> Result<usize> {
    let meta = fs::metadata(zip_path)
        .with_context(|| format!("failed to open archive {}", zip_path.display()))?;
    ensure!(
        meta.is_file(),
        "archive path is not a regular file: {}",
        zip_path.display()
    );
    ensure!(
        meta.len() <= MAX_ARCHIVE_BYTES,
        "archive {} exceeds {} byte safety limit",
        zip_path.display(),
        MAX_ARCHIVE_BYTES
    );
    let data = fs::read(zip_path)
        .with_context(|| format!("failed to read archive {}", zip_path.display()))?;
    extract_zip_bytes(&data, dest_dir)
}

fn extract_zip_bytes(data: &[u8], dest_dir: &Path) -> Result<usize> {
    let eocd_offset = find_eocd(data).context("file is not a valid ZIP archive")?;
    let disk_no = read_u16(data, eocd_offset + 4)?;
    let cd_disk = read_u16(data, eocd_offset + 6)?;
    ensure!(
        disk_no == 0 && cd_disk == 0,
        "multi-disk ZIP archives are not supported"
    );
    let total_entries = read_u16(data, eocd_offset + 10)? as usize;
    let cd_size = read_u32(data, eocd_offset + 12)? as usize;
    let cd_offset = read_u32(data, eocd_offset + 16)? as usize;
    ensure!(
        total_entries <= MAX_ARCHIVE_ENTRIES,
        "ZIP archive has too many entries ({total_entries} > {MAX_ARCHIVE_ENTRIES})"
    );
    let cd_end = cd_offset
        .checked_add(cd_size)
        .filter(|end| *end <= eocd_offset)
        .context("ZIP central directory bounds are out of range")?;

    let mut seen_files = BTreeSet::new();
    let mut total_uncompressed = 0u64;
    let mut extracted_files = 0usize;
    let mut pos = cd_offset;

    for _ in 0..total_entries {
        ensure!(
            pos + 46 <= cd_end && read_u32(data, pos)? == CENTRAL_DIR_HEADER_SIG,
            "corrupted ZIP central directory entry"
        );
        let flags = read_u16(data, pos + 8)?;
        ensure!(
            flags & 0x0001 == 0,
            "encrypted ZIP archives are not supported"
        );
        let method = read_u16(data, pos + 10)?;
        let expected_crc = read_u32(data, pos + 16)?;
        let compressed_size = read_u32(data, pos + 20)? as usize;
        let uncompressed_size = read_u32(data, pos + 24)? as usize;
        let name_len = read_u16(data, pos + 28)? as usize;
        let extra_len = read_u16(data, pos + 30)? as usize;
        let comment_len = read_u16(data, pos + 32)? as usize;
        let ext_attr = read_u32(data, pos + 38)?;
        let local_offset = read_u32(data, pos + 42)? as usize;

        let name_start = pos + 46;
        let name_end = name_start + name_len;
        let next_pos = name_end + extra_len + comment_len;
        ensure!(next_pos <= cd_end, "truncated ZIP central directory entry");
        let raw_name = std::str::from_utf8(&data[name_start..name_end])
            .context("ZIP entry name is not valid UTF-8")?;
        pos = next_pos;

        let (relative, is_dir) = sanitize_zip_entry_path(raw_name, ext_attr)?;
        if is_dir {
            if !relative.as_os_str().is_empty() {
                fs::create_dir_all(dest_dir.join(&relative))?;
            }
            continue;
        }
        ensure!(
            seen_files.insert(relative.clone()),
            "duplicate entry in ZIP archive: {}",
            relative.display()
        );
        total_uncompressed = total_uncompressed
            .checked_add(uncompressed_size as u64)
            .filter(|sum| *sum <= MAX_UNCOMPRESSED_BYTES)
            .context("ZIP archive exceeds uncompressed size limit")?;

        ensure!(
            local_offset + 30 <= data.len()
                && read_u32(data, local_offset)? == LOCAL_FILE_HEADER_SIG,
            "corrupted ZIP local file header for {}",
            relative.display()
        );
        let local_name_len = read_u16(data, local_offset + 26)? as usize;
        let local_extra_len = read_u16(data, local_offset + 28)? as usize;
        let payload_start = local_offset + 30 + local_name_len + local_extra_len;
        let payload_end = payload_start
            .checked_add(compressed_size)
            .filter(|end| *end <= data.len())
            .with_context(|| format!("truncated ZIP payload for {}", relative.display()))?;
        let payload = &data[payload_start..payload_end];

        let decoded = match method {
            ZIP_METHOD_STORED => {
                ensure!(
                    payload.len() == uncompressed_size,
                    "stored ZIP entry size mismatch for {}",
                    relative.display()
                );
                payload.to_vec()
            }
            ZIP_METHOD_DEFLATE => {
                let mut decoder = DeflateDecoder::new(payload);
                let mut limited = decoder.by_ref().take((uncompressed_size as u64) + 1);
                let mut out = Vec::with_capacity(uncompressed_size.min(1024 * 1024));
                limited.read_to_end(&mut out).with_context(|| {
                    format!("failed to inflate ZIP entry {}", relative.display())
                })?;
                ensure!(
                    out.len() == uncompressed_size,
                    "inflated ZIP entry size mismatch for {} (expected {}, got {})",
                    relative.display(),
                    uncompressed_size,
                    out.len()
                );
                out
            }
            other => bail!(
                "unsupported ZIP compression method {other} for {}",
                relative.display()
            ),
        };
        let actual_crc = crc32_of(&decoded);
        ensure!(
            actual_crc == expected_crc,
            "ZIP CRC-32 mismatch for {} (expected {expected_crc:#010x}, got {actual_crc:#010x})",
            relative.display()
        );

        let target = dest_dir.join(&relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&target, &decoded)
            .with_context(|| format!("failed to extract {}", target.display()))?;
        extracted_files += 1;
    }

    Ok(extracted_files)
}

fn sanitize_zip_entry_path(raw: &str, ext_attr: u32) -> Result<(PathBuf, bool)> {
    ensure!(!raw.contains('\0'), "ZIP entry name contains NUL byte");
    let normalized = raw.replace('\\', "/");
    ensure!(
        !normalized.starts_with('/'),
        "absolute path in ZIP archive is not allowed: {raw}"
    );
    let is_dir = normalized.ends_with('/') || (ext_attr & DOS_ATTR_DIRECTORY != 0);
    let trimmed = normalized.trim_end_matches('/');
    if trimmed.is_empty() {
        ensure!(is_dir, "empty file path in ZIP archive");
        return Ok((PathBuf::new(), true));
    }
    let mut relative = PathBuf::new();
    for segment in trimmed.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        ensure!(
            segment != "..",
            "parent traversal in ZIP archive is not allowed: {raw}"
        );
        ensure!(
            !segment.contains(':'),
            "drive-prefixed path in ZIP archive is not allowed: {raw}"
        );
        relative.push(segment);
    }
    ensure!(
        !relative.as_os_str().is_empty() || is_dir,
        "invalid empty file path in ZIP archive: {raw}"
    );
    Ok((relative, is_dir))
}

fn find_eocd(data: &[u8]) -> Option<usize> {
    if data.len() < 22 {
        return None;
    }
    let min_offset = data.len().saturating_sub(22 + u16::MAX as usize);
    let mut pos = data.len() - 22;
    loop {
        if data[pos..pos + 4] == EOCD_SIG.to_le_bytes() {
            let comment_len = u16::from_le_bytes([data[pos + 20], data[pos + 21]]) as usize;
            if pos + 22 + comment_len == data.len() {
                return Some(pos);
            }
        }
        if pos == min_offset {
            return None;
        }
        pos -= 1;
    }
}

fn crc32_of(bytes: &[u8]) -> u32 {
    let mut crc = Crc::new();
    crc.update(bytes);
    crc.sum()
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn read_u16(data: &[u8], offset: usize) -> Result<u16> {
    let bytes: [u8; 2] = data
        .get(offset..offset + 2)
        .context("unexpected end of ZIP archive")?
        .try_into()?;
    Ok(u16::from_le_bytes(bytes))
}

fn read_u32(data: &[u8], offset: usize) -> Result<u32> {
    let bytes: [u8; 4] = data
        .get(offset..offset + 4)
        .context("unexpected end of ZIP archive")?
        .try_into()?;
    Ok(u32::from_le_bytes(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_and_extract_roundtrips_cyrillic_and_empty_entries() {
        let src = PrivateTempDir::new("zip-src").unwrap();
        let out = PrivateTempDir::new("zip-out").unwrap();
        let extracted = PrivateTempDir::new("zip-ext").unwrap();

        fs::create_dir_all(src.path().join("CommonModules/МодульТест/Ext")).unwrap();
        fs::create_dir_all(src.path().join("EmptyDir")).unwrap();
        fs::write(
            src.path().join("Configuration.xml"),
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<MetaDataObject/>",
        )
        .unwrap();
        fs::write(
            src.path().join("CommonModules/МодульТест/Ext/Module.bsl"),
            "// кириллица\r\nПроцедура Тест() Экспорт\r\nКонецПроцедуры\r\n".repeat(20),
        )
        .unwrap();
        fs::write(src.path().join("Empty.txt"), b"").unwrap();

        let archive = out.path().join("config.zip");
        let packed = pack_directory_to_zip(src.path(), &archive).unwrap();
        assert_eq!(packed, 3);

        let unpacked = extract_zip_to_directory(&archive, extracted.path()).unwrap();
        assert_eq!(unpacked, 3);
        assert!(extracted.path().join("EmptyDir").is_dir());
        assert_eq!(
            fs::read(extracted.path().join("Configuration.xml")).unwrap(),
            fs::read(src.path().join("Configuration.xml")).unwrap()
        );
        assert_eq!(
            fs::read(
                extracted
                    .path()
                    .join("CommonModules/МодульТест/Ext/Module.bsl")
            )
            .unwrap(),
            fs::read(src.path().join("CommonModules/МодульТест/Ext/Module.bsl")).unwrap()
        );
        assert_eq!(
            fs::read(extracted.path().join("Empty.txt")).unwrap(),
            Vec::<u8>::new()
        );
    }

    #[test]
    fn extract_refuses_zip_slip_and_crc_corruption() {
        assert!(sanitize_zip_entry_path("../escape.xml", 0).is_err());
        assert!(sanitize_zip_entry_path("/abs.xml", 0).is_err());
        assert!(sanitize_zip_entry_path("C:/abs.xml", 0).is_err());
        assert!(sanitize_zip_entry_path("a\\..\\b.xml", 0).is_err());

        let src = PrivateTempDir::new("zip-crc-src").unwrap();
        let out = PrivateTempDir::new("zip-crc-out").unwrap();
        let extracted = PrivateTempDir::new("zip-crc-ext").unwrap();
        fs::write(src.path().join("Configuration.xml"), b"hello world").unwrap();
        let archive = out.path().join("bad.zip");
        pack_directory_to_zip(src.path(), &archive).unwrap();

        let mut bytes = fs::read(&archive).unwrap();
        // Flip one byte in stored payload (just before central directory).
        let idx = bytes.windows(11).position(|w| w == b"hello world").unwrap();
        bytes[idx] ^= 0xFF;
        fs::write(&archive, bytes).unwrap();
        let err = extract_zip_to_directory(&archive, extracted.path()).unwrap_err();
        assert!(format!("{err:#}").contains("CRC-32 mismatch"), "{err:#}");
    }
}
