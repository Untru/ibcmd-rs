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
//!
//! Larger archives use the single-disk ZIP64 extensions (APPNOTE 4.3.14–16,
//! 4.5.3). Import safety limits apply equally to both formats.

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

const ZIP64_EOCD_SIG: u32 = 0x0606_4b50;
const ZIP64_LOCATOR_SIG: u32 = 0x0706_4b50;
const ZIP64_EXTRA_ID: u16 = 1;
const ZIP_VERSION: u16 = 20;
const ZIP64_VERSION: u16 = 45;
const ZIP32_SENTINEL: u64 = u32::MAX as u64;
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
    Ok(absolute)
}

/// Packs all directories and files under `src_dir` into a standard ZIP archive
/// and publishes it atomically to `dest_zip`.
pub(crate) fn pack_directory_to_zip(src_dir: &Path, dest_zip: &Path) -> Result<usize> {
    let dest = validate_archive_destination(dest_zip)?;
    let mut entries = Vec::new();
    collect_tree(src_dir, src_dir, &mut entries)?;
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    let inputs = entries.into_iter().map(|(name, is_dir, path)| {
        let contents = if is_dir {
            None
        } else {
            Some(fs::read(&path).with_context(|| format!("failed to read {}", path.display()))?)
        };
        Ok((name, contents))
    });
    let (archive, file_count) = build_zip(inputs)?;
    crate::infobase::export_commands::guarded_write(&dest, &archive)?;
    Ok(file_count)
}

// None denotes an explicit directory. Read only one source file at a time.
fn build_zip(
    entries: impl IntoIterator<Item = Result<(String, Option<Vec<u8>>)>>,
) -> Result<(Vec<u8>, usize)> {
    let mut archive = Vec::new();
    let mut central = Vec::new();
    let mut file_count = 0usize;
    let mut entry_count = 0u64;
    let mut has_zip64_entry = false;

    for entry in entries {
        let (name, contents) = entry?;
        entry_count += 1;
        let is_dir = contents.is_none();
        let name_bytes = name.as_bytes();
        ensure!(
            name_bytes.len() <= u16::MAX as usize,
            "ZIP entry path is too long: {name}"
        );
        let local_offset = archive.len() as u64;
        let (method, crc32, uncompressed_len, compressed) = if let Some(raw) = contents {
            file_count += 1;
            let raw_len = raw.len() as u64;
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
        } else {
            (ZIP_METHOD_STORED, 0, 0, Vec::new())
        };
        let compressed_len = compressed.len() as u64;
        let sizes = [uncompressed_len, compressed_len];
        // Local ZIP64 headers always carry both sizes. The central directory
        // carries only the fields whose 32-bit slots contain a sentinel.
        let wide_sizes = sizes.iter().any(|&size| size >= ZIP32_SENTINEL);
        let central_extra = zip64_extra(
            [uncompressed_len, compressed_len, local_offset]
                .into_iter()
                .filter(|&value| value >= ZIP32_SENTINEL),
        );
        let version = if central_extra.is_empty() {
            ZIP_VERSION
        } else {
            has_zip64_entry = true;
            ZIP64_VERSION
        };
        let name_len = name_bytes.len() as u16;
        let ext_attr = if is_dir { DOS_ATTR_DIRECTORY } else { 0 };

        // Local file header
        push_u32(&mut archive, LOCAL_FILE_HEADER_SIG);
        push_u16(&mut archive, version);
        push_u16(&mut archive, ZIP_FLAG_UTF8);
        push_u16(&mut archive, method);
        push_u16(&mut archive, 0); // mod time
        push_u16(&mut archive, 0); // mod date
        push_u32(&mut archive, crc32);
        let local_extra = if wide_sizes {
            push_u32(&mut archive, u32::MAX);
            push_u32(&mut archive, u32::MAX);
            zip64_extra(sizes)
        } else {
            push_u32(&mut archive, compressed_len as u32);
            push_u32(&mut archive, uncompressed_len as u32);
            Vec::new()
        };
        push_u16(&mut archive, name_len);
        push_u16(&mut archive, local_extra.len() as u16);
        archive.extend_from_slice(name_bytes);
        archive.extend_from_slice(&local_extra);
        archive.extend_from_slice(&compressed);

        // Central directory file header
        push_u32(&mut central, CENTRAL_DIR_HEADER_SIG);
        push_u16(&mut central, version);
        push_u16(&mut central, version);
        push_u16(&mut central, ZIP_FLAG_UTF8);
        push_u16(&mut central, method);
        push_u16(&mut central, 0); // mod time
        push_u16(&mut central, 0); // mod date
        push_u32(&mut central, crc32);
        push_u32(&mut central, zip32_field(compressed_len));
        push_u32(&mut central, zip32_field(uncompressed_len));
        push_u16(&mut central, name_len);
        push_u16(&mut central, central_extra.len() as u16);
        push_u16(&mut central, 0); // comment len
        push_u16(&mut central, 0); // disk number start
        push_u16(&mut central, 0); // internal attrs
        push_u32(&mut central, ext_attr);
        push_u32(&mut central, zip32_field(local_offset));
        central.extend_from_slice(name_bytes);
        central.extend_from_slice(&central_extra);
    }

    let central_offset = archive.len() as u64;
    archive.extend_from_slice(&central);
    write_directory_end(
        &mut archive,
        entry_count,
        central.len() as u64,
        central_offset,
        has_zip64_entry,
    );
    Ok((archive, file_count))
}

fn zip32_field(value: u64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn zip64_extra(fields: impl IntoIterator<Item = u64>) -> Vec<u8> {
    let mut extra = Vec::new();
    for value in fields {
        if extra.is_empty() {
            push_u16(&mut extra, ZIP64_EXTRA_ID);
            push_u16(&mut extra, 0);
        }
        push_u64(&mut extra, value);
    }
    if !extra.is_empty() {
        let len = (extra.len() - 4) as u16;
        extra[2..4].copy_from_slice(&len.to_le_bytes());
    }
    extra
}

fn write_directory_end(
    archive: &mut Vec<u8>,
    count: u64,
    size: u64,
    offset: u64,
    has_zip64_entry: bool,
) {
    if has_zip64_entry
        || count > u64::from(u16::MAX)
        || size >= ZIP32_SENTINEL
        || offset >= ZIP32_SENTINEL
    {
        let record_offset = archive.len() as u64;
        push_u32(archive, ZIP64_EOCD_SIG);
        push_u64(archive, 44); // fixed record excluding signature and size
        push_u16(archive, ZIP64_VERSION);
        push_u16(archive, ZIP64_VERSION);
        push_u32(archive, 0);
        push_u32(archive, 0);
        push_u64(archive, count);
        push_u64(archive, count);
        push_u64(archive, size);
        push_u64(archive, offset);

        push_u32(archive, ZIP64_LOCATOR_SIG);
        push_u32(archive, 0);
        push_u64(archive, record_offset);
        push_u32(archive, 1); // total disks
    }

    let count = u16::try_from(count).unwrap_or(u16::MAX);
    push_u32(archive, EOCD_SIG);
    push_u16(archive, 0);
    push_u16(archive, 0);
    push_u16(archive, count);
    push_u16(archive, count);
    push_u32(archive, zip32_field(size));
    push_u32(archive, zip32_field(offset));
    push_u16(archive, 0); // comment length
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
    visit_zip(data, |relative, contents| {
        let target = dest_dir.join(relative);
        if let Some(decoded) = contents {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&target, decoded)
                .with_context(|| format!("failed to extract {}", target.display()))?;
        } else if !relative.as_os_str().is_empty() {
            fs::create_dir_all(target)?;
        }
        Ok(())
    })
}

struct Directory {
    entries: usize,
    start: usize,
    end: usize,
}

fn read_directory(data: &[u8]) -> Result<Directory> {
    let end = find_eocd(data).context("file is not a valid ZIP archive")?;
    let disk = read_u16(data, end + 4)?;
    let directory_disk = read_u16(data, end + 6)?;
    let disk_entries = read_u16(data, end + 8)?;
    let entries = read_u16(data, end + 10)?;
    let size = read_u32(data, end + 12)?;
    let offset = read_u32(data, end + 16)?;

    // ZIP32 can have exactly 65,535 entries. A locator signature inside
    // the final central directory entry (e.g. its comment) is just data.
    let has_locator = u64::from(offset) + u64::from(size) != end as u64
        && end >= 20
        && read_u32(data, end - 20)? == ZIP64_LOCATOR_SIG;
    ensure!(
        [disk, directory_disk]
            .into_iter()
            .all(|n| n == 0 || (has_locator && n == u16::MAX)),
        "multi-disk ZIP archives are not supported"
    );
    let (count, size, offset, limit) = if has_locator {
        let locator = end - 20;
        ensure!(
            read_u32(data, locator + 4)? == 0 && read_u32(data, locator + 16)? == 1,
            "multi-disk ZIP64 archives are not supported"
        );
        let record = usize::try_from(read_u64(data, locator + 8)?)?;
        let span = locator
            .checked_sub(record)
            .filter(|&len| len >= 56)
            .context("invalid ZIP64 directory record offset")?;
        ensure!(
            read_u32(data, record)? == ZIP64_EOCD_SIG
                && read_u64(data, record + 4)? == (span - 12) as u64,
            "invalid ZIP64 end of central directory"
        );
        let count = read_u64(data, record + 32)?;
        ensure!(
            read_u32(data, record + 16)? == 0
                && read_u32(data, record + 20)? == 0
                && read_u64(data, record + 24)? == count,
            "multi-disk ZIP64 archives are not supported"
        );
        let wide_size = read_u64(data, record + 40)?;
        let wide_offset = read_u64(data, record + 48)?;
        ensure!(
            (disk_entries == u16::MAX || u64::from(disk_entries) == count)
                && (entries == u16::MAX || u64::from(entries) == count)
                && (size == u32::MAX || u64::from(size) == wide_size)
                && (offset == u32::MAX || u64::from(offset) == wide_offset),
            "inconsistent ZIP32 and ZIP64 directory records"
        );
        (count, wide_size, wide_offset, record)
    } else {
        ensure!(disk_entries == entries, "inconsistent ZIP entry counts");
        (u64::from(entries), u64::from(size), u64::from(offset), end)
    };
    ensure!(
        count <= MAX_ARCHIVE_ENTRIES as u64,
        "ZIP archive has too many entries ({count} > {MAX_ARCHIVE_ENTRIES})"
    );
    let directory_end = offset
        .checked_add(size)
        .filter(|&pos| pos <= limit as u64)
        .context("ZIP central directory bounds are out of range")?;
    Ok(Directory {
        entries: count as usize,
        start: offset as usize,
        end: directory_end as usize,
    })
}

fn zip64_fields(mut extra: &[u8]) -> Result<&[u8]> {
    while !extra.is_empty() {
        let id = read_u16(extra, 0)?;
        let len = usize::from(read_u16(extra, 2)?);
        let field = extra.get(4..4 + len).context("truncated ZIP extra field")?;
        if id == ZIP64_EXTRA_ID {
            return Ok(field);
        }
        extra = &extra[4 + len..];
    }
    bail!("missing ZIP64 extra field")
}

// APPNOTE 4.5.3 defines the order even though the fixed header puts
// compressed size first. A disk number, if present, is only four bytes.
fn entry_fields(sizes_and_offset: [u32; 3], disk: u16, extra: &[u8]) -> Result<[u64; 3]> {
    let mut values = sizes_and_offset.map(u64::from);
    if sizes_and_offset.contains(&u32::MAX) || disk == u16::MAX {
        let mut fields = zip64_fields(extra)?;
        for value in &mut values {
            if *value == ZIP32_SENTINEL {
                *value = read_u64(fields, 0)?;
                fields = &fields[8..];
            }
        }
        if disk == u16::MAX {
            ensure!(read_u32(fields, 0)? == 0, "multi-disk ZIP64 entry");
        }
    }
    ensure!(disk == 0 || disk == u16::MAX, "multi-disk ZIP entry");
    Ok(values)
}

fn visit_zip(
    data: &[u8],
    mut visit: impl FnMut(&Path, Option<&[u8]>) -> Result<()>,
) -> Result<usize> {
    let directory = read_directory(data)?;
    let cd_end = directory.end;
    let mut seen_files = BTreeSet::new();
    let mut total_uncompressed = 0u64;
    let mut extracted_files = 0usize;
    let mut pos = directory.start;

    for _ in 0..directory.entries {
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
        let compressed_size = read_u32(data, pos + 20)?;
        let uncompressed_size = read_u32(data, pos + 24)?;
        let name_len = read_u16(data, pos + 28)? as usize;
        let extra_len = read_u16(data, pos + 30)? as usize;
        let comment_len = read_u16(data, pos + 32)? as usize;
        let ext_attr = read_u32(data, pos + 38)?;
        let local_offset = read_u32(data, pos + 42)?;

        let name_start = pos + 46;
        let name_end = name_start + name_len;
        let next_pos = name_end + extra_len + comment_len;
        ensure!(next_pos <= cd_end, "truncated ZIP central directory entry");
        let raw_name = std::str::from_utf8(&data[name_start..name_end])
            .context("ZIP entry name is not valid UTF-8")?;
        let [uncompressed_size, compressed_size, local_offset] = entry_fields(
            [uncompressed_size, compressed_size, local_offset],
            read_u16(data, pos + 34)?,
            &data[name_end..name_end + extra_len],
        )?;
        pos = next_pos;

        let (relative, is_dir) = sanitize_zip_entry_path(raw_name, ext_attr)?;
        let local_offset = usize::try_from(local_offset)?;
        let local_header_end = local_offset
            .checked_add(30)
            .filter(|&end| end <= directory.start)
            .context("ZIP local file header offset is out of range")?;
        ensure!(
            read_u32(data, local_offset)? == LOCAL_FILE_HEADER_SIG,
            "corrupted ZIP local file header for {}",
            relative.display()
        );
        if is_dir {
            visit(&relative, None)?;
            continue;
        }
        ensure!(
            seen_files.insert(relative.clone()),
            "duplicate entry in ZIP archive: {}",
            relative.display()
        );
        total_uncompressed = total_uncompressed
            .checked_add(uncompressed_size)
            .filter(|sum| *sum <= MAX_UNCOMPRESSED_BYTES)
            .context("ZIP archive exceeds uncompressed size limit")?;

        let local_name_len = read_u16(data, local_offset + 26)? as usize;
        let local_extra_len = read_u16(data, local_offset + 28)? as usize;
        let extra_start = local_header_end + local_name_len;
        let payload_start = extra_start + local_extra_len;
        let payload_end = payload_start
            .checked_add(usize::try_from(compressed_size)?)
            .filter(|end| *end <= directory.start)
            .with_context(|| format!("truncated ZIP payload for {}", relative.display()))?;
        // With a data descriptor the local sizes can be placeholders.
        if flags & 0x0008 == 0
            && (read_u32(data, local_offset + 18)? == u32::MAX
                || read_u32(data, local_offset + 22)? == u32::MAX)
        {
            let fields = zip64_fields(&data[extra_start..payload_start])?;
            ensure!(
                read_u64(fields, 0)? == uncompressed_size
                    && read_u64(fields, 8)? == compressed_size,
                "inconsistent ZIP64 local sizes for {}",
                relative.display()
            );
        }
        let payload = &data[payload_start..payload_end];
        let uncompressed_size = usize::try_from(uncompressed_size)?;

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

        visit(&relative, Some(&decoded))?;
        extracted_files += 1;
    }

    ensure!(pos == cd_end, "ZIP central directory entry count mismatch");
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

fn push_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn read_u64(data: &[u8], offset: usize) -> Result<u64> {
    let bytes: [u8; 8] = data
        .get(offset..offset + 8)
        .context("unexpected end of ZIP archive")?
        .try_into()?;
    Ok(u64::from_le_bytes(bytes))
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
    fn zip32_empty_file_bytes_are_unchanged() {
        // Original ZIP32 layout for one empty file named "a".
        let expected = b"PK\x03\x04\x14\0\0\x08\0\0\0\0\0\0\
                         \0\0\0\0\0\0\0\0\0\0\0\0\x01\0\0\0a\
                         PK\x01\x02\x14\0\x14\0\0\x08\0\0\0\0\0\0\
                         \0\0\0\0\0\0\0\0\0\0\0\0\x01\0\0\0\0\0\0\0\0\0\
                         \0\0\0\0\0\0\0\0a\
                         PK\x05\x06\0\0\0\0\x01\0\x01\0\x2f\0\0\0\x1f\0\0\0\0\0";
        let (bytes, files) = build_zip([Ok(("a".to_owned(), Some(Vec::new())))]).unwrap();
        assert_eq!(files, 1);
        assert_eq!(bytes.as_slice(), expected);
    }

    #[test]
    fn zip64_roundtrips_65536_files_in_memory() {
        let entries = (0..=u16::MAX).map(|i| Ok((i.to_string(), Some(Vec::new()))));
        let (mut bytes, files) = build_zip(entries).unwrap();
        assert_eq!(files, 65_536);
        let end = bytes.len() - 22;
        assert_eq!(read_u16(&bytes, end + 10).unwrap(), u16::MAX);
        assert_eq!(&bytes[end - 20..end - 16], b"PK\x06\x07");
        assert_eq!(&bytes[end - 76..end - 72], b"PK\x06\x06");
        assert_eq!(read_u64(&bytes, end - 44).unwrap(), 65_536);
        let mut index = 0usize;
        let count = visit_zip(&bytes, |path, contents| {
            assert_eq!(path, Path::new(&index.to_string()));
            assert!(contents.unwrap().is_empty());
            index += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(count, files);
        assert_eq!(index, files);

        // Some writers set every legacy field to its sentinel.
        bytes[end + 4..end + 20].fill(0xff);
        assert_eq!(read_directory(&bytes).unwrap().entries, files);

        // A corrupt locator must not fall back to a partial ZIP32 import.
        bytes[end - 12..end - 4].fill(0xff);
        assert!(visit_zip(&bytes, |_, _| Ok(())).is_err());
    }

    #[test]
    fn directory_end_keeps_exact_zip32_count_and_enforces_import_limit() {
        let mut bytes = Vec::new();
        write_directory_end(&mut bytes, 65_535, 0, 0, false);
        assert_eq!(bytes.len(), 22);
        assert_eq!(read_directory(&bytes).unwrap().entries, 65_535);

        bytes.clear();
        write_directory_end(&mut bytes, MAX_ARCHIVE_ENTRIES as u64 + 1, 0, 0, false);
        assert!(read_directory(&bytes).is_err());
    }

    #[test]
    fn zip64_reads_forced_sizes_and_offset_for_a_small_file() {
        // Stored "abc" with both local sizes and all three central fields
        // in ZIP64 extras, as a streaming writer may reserve up front.
        let mut bytes = b"PK\x03\x04\x2d\0\0\x08\0\0\0\0\0\0\xc2\x41\x24\x35\
                          \xff\xff\xff\xff\xff\xff\xff\xff\x01\0\x14\0a\
                          \x01\0\x10\0\x03\0\0\0\0\0\0\0\x03\0\0\0\0\0\0\0abc\
                          PK\x01\x02\x2d\0\x2d\0\0\x08\0\0\0\0\0\0\xc2\x41\x24\x35\
                          \xff\xff\xff\xff\xff\xff\xff\xff\x01\0\x1c\0\0\0\0\0\0\0\
                          \0\0\0\0\xff\xff\xff\xffa\
                          \x01\0\x18\0\x03\0\0\0\0\0\0\0\x03\0\0\0\0\0\0\0\
                          \0\0\0\0\0\0\0\0"
            .to_vec();
        write_directory_end(&mut bytes, 1, 75, 54, true);
        let count = visit_zip(&bytes, |path, contents| {
            assert_eq!(path, Path::new("a"));
            assert_eq!(contents.unwrap(), b"abc");
            Ok(())
        })
        .unwrap();
        assert_eq!(count, 1);

        bytes[35] = 4; // inconsistent local uncompressed size
        assert!(visit_zip(&bytes, |_, _| Ok(())).is_err());
    }

    #[test]
    fn zip64_partial_extra_fields_preserve_large_values_and_reject_truncation() {
        let size = ZIP32_SENTINEL + 1;
        let offset = ZIP32_SENTINEL + 42;
        let fields = [zip32_field(size), 17, zip32_field(offset)];
        let extra = zip64_extra([size, offset]);
        assert_eq!(entry_fields(fields, 0, &extra).unwrap(), [size, 17, offset]);
        assert!(entry_fields(fields, 0, &extra[..12]).is_err());
        assert!(entry_fields(fields, 0, &[]).is_err());
        assert!(entry_fields(fields, 1, &extra).is_err());
    }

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
