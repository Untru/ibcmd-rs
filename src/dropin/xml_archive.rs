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

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc, CrcReader};
use sha2::{Digest, Sha256};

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

#[derive(Clone, Copy)]
struct ImportLimits {
    entries: u64,
    archive_bytes: u64,
    unpacked_bytes: u64,
}

// Count implicit and explicit directories. Cap expanded data independently of the
// compression ratio so even highly repetitive XML has a fixed disk budget.
// The writer stores incompressible files verbatim. Allow the full 16 GiB
// plus both copies of every possible u16-length name, fixed headers (30+46),
// maximum ZIP64 extras (20+28) and end records (56+20+22).
const MAX_ENTRIES: u64 = 1_000_000;
const MAX_PATH_DEPTH: usize = 64;
const MAX_UNPACKED: u64 = 16 * 1024 * 1024 * 1024;
const IMPORT_LIMITS: ImportLimits = ImportLimits {
    entries: MAX_ENTRIES,
    archive_bytes: MAX_UNPACKED + MAX_ENTRIES * (2 * u16::MAX as u64 + 30 + 46 + 20 + 28) + 98,
    unpacked_bytes: MAX_UNPACKED,
};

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

/// Packs the source tree without root export scratch into a standard ZIP archive
/// and publishes it atomically to `dest_zip`.
pub(crate) fn pack_directory_to_zip(src_dir: &Path, dest_zip: &Path) -> Result<usize> {
    ibcmd_xml::source_tree::check_overwrite(src_dir)?;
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
        has_zip64_entry |= write_entry_headers(
            &mut archive,
            &mut central,
            EntryHeader {
                name: name_bytes,
                is_dir,
                method,
                crc32,
                uncompressed_len,
                compressed_len: compressed.len() as u64,
                local_offset,
            },
        );
        archive.extend_from_slice(&compressed);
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

struct EntryHeader<'a> {
    name: &'a [u8],
    is_dir: bool,
    method: u16,
    crc32: u32,
    uncompressed_len: u64,
    compressed_len: u64,
    local_offset: u64,
}

// Returns whether the directory needs ZIP64 end records.
fn write_entry_headers(
    archive: &mut Vec<u8>,
    central: &mut Vec<u8>,
    entry: EntryHeader<'_>,
) -> bool {
    let EntryHeader {
        name: name_bytes,
        is_dir,
        method,
        crc32,
        uncompressed_len,
        compressed_len,
        local_offset,
    } = entry;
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
        ZIP64_VERSION
    };
    let name_len = name_bytes.len() as u16;
    let ext_attr = if is_dir { DOS_ATTR_DIRECTORY } else { 0 };

    // Local file header
    push_u32(archive, LOCAL_FILE_HEADER_SIG);
    push_u16(archive, version);
    push_u16(archive, ZIP_FLAG_UTF8);
    push_u16(archive, method);
    push_u16(archive, 0); // mod time
    push_u16(archive, 0); // mod date
    push_u32(archive, crc32);
    let local_extra = if wide_sizes {
        push_u32(archive, u32::MAX);
        push_u32(archive, u32::MAX);
        zip64_extra(sizes)
    } else {
        push_u32(archive, compressed_len as u32);
        push_u32(archive, uncompressed_len as u32);
        Vec::new()
    };
    push_u16(archive, name_len);
    push_u16(archive, local_extra.len() as u16);
    archive.extend_from_slice(name_bytes);
    archive.extend_from_slice(&local_extra);

    // Central directory file header
    push_u32(central, CENTRAL_DIR_HEADER_SIG);
    push_u16(central, version);
    push_u16(central, version);
    push_u16(central, ZIP_FLAG_UTF8);
    push_u16(central, method);
    push_u16(central, 0); // mod time
    push_u16(central, 0); // mod date
    push_u32(central, crc32);
    push_u32(central, zip32_field(compressed_len));
    push_u32(central, zip32_field(uncompressed_len));
    push_u16(central, name_len);
    push_u16(central, central_extra.len() as u16);
    push_u16(central, 0); // comment len
    push_u16(central, 0); // disk number start
    push_u16(central, 0); // internal attrs
    push_u32(central, ext_attr);
    push_u32(central, zip32_field(local_offset));
    central.extend_from_slice(name_bytes);
    central.extend_from_slice(&central_extra);
    !central_extra.is_empty()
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
        if dir == root
            && meta.is_dir()
            && entry
                .file_name()
                .to_str()
                .is_some_and(ibcmd_xml::source_tree::is_export_scratch)
        {
            continue;
        }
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
    let file = fs::File::open(zip_path)
        .with_context(|| format!("failed to open archive {}", zip_path.display()))?;
    // Both import commands discard this private staging tree on any error,
    // including a CRC mismatch discovered after streaming an entry to disk.
    let count = visit_zip(
        &mut BufReader::new(file),
        IMPORT_LIMITS,
        |relative, contents| {
            let target = dest_dir.join(relative);
            if let Some(decoded) = contents {
                let mut file = fs::File::create_new(&target)
                    .with_context(|| format!("failed to create {}", target.display()))?;
                std::io::copy(decoded, &mut file)
                    .with_context(|| format!("failed to extract {}", target.display()))?;
            } else {
                fs::create_dir(&target)
                    .with_context(|| format!("failed to create {}", target.display()))?;
            }
            Ok(())
        },
    )?;
    ibcmd_xml::source_tree::check_overwrite(dest_dir)?;
    Ok(count)
}

struct Directory {
    entries: u64,
    start: u64,
    end: u64,
}

fn read_at<const N: usize>(source: &mut (impl Read + Seek), offset: u64) -> Result<[u8; N]> {
    source.seek(SeekFrom::Start(offset))?;
    let mut bytes = [0; N];
    source.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn read_directory(source: &mut (impl Read + Seek), limits: ImportLimits) -> Result<Directory> {
    let length = source.seek(SeekFrom::End(0))?;
    ensure!(
        length <= limits.archive_bytes,
        "ZIP archive exceeds packed size limit ({length} > {} bytes)",
        limits.archive_bytes
    );
    // Only the final record, its comment and a possible locator need scanning.
    let start = length.saturating_sub(22 + u64::from(u16::MAX) + 20);
    source.seek(SeekFrom::Start(start))?;
    let mut tail = vec![0; (length - start) as usize];
    source.read_exact(&mut tail)?;
    let data = tail.as_slice();
    let end = find_eocd(data).context("file is not a valid ZIP archive")?;
    let end_offset = start + end as u64;
    let disk = read_u16(data, end + 4)?;
    let directory_disk = read_u16(data, end + 6)?;
    let disk_entries = read_u16(data, end + 8)?;
    let entries = read_u16(data, end + 10)?;
    let size = read_u32(data, end + 12)?;
    let offset = read_u32(data, end + 16)?;

    // ZIP32 can have exactly 65,535 entries. A locator signature inside
    // the final central directory entry (e.g. its comment) is just data.
    let has_locator = u64::from(offset) + u64::from(size) != end_offset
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
        let record = read_u64(data, locator + 8)?;
        let span = (start + locator as u64)
            .checked_sub(record)
            .filter(|&len| len >= 56)
            .context("invalid ZIP64 directory record offset")?;
        let header = &read_at::<56>(source, record)?;
        ensure!(
            read_u32(header, 0)? == ZIP64_EOCD_SIG && read_u64(header, 4)? == span - 12,
            "invalid ZIP64 end of central directory"
        );
        let count = read_u64(header, 32)?;
        ensure!(
            read_u32(header, 16)? == 0
                && read_u32(header, 20)? == 0
                && read_u64(header, 24)? == count,
            "multi-disk ZIP64 archives are not supported"
        );
        let wide_size = read_u64(header, 40)?;
        let wide_offset = read_u64(header, 48)?;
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
        (
            u64::from(entries),
            u64::from(size),
            u64::from(offset),
            end_offset,
        )
    };
    ensure!(
        count <= limits.entries,
        "ZIP archive has too many entries ({count} > {})",
        limits.entries
    );
    let directory_end = offset
        .checked_add(size)
        .filter(|&pos| pos <= limit)
        .context("ZIP central directory bounds are out of range")?;
    Ok(Directory {
        entries: count,
        start: offset,
        end: directory_end,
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
    source: &mut (impl Read + Seek),
    limits: ImportLimits,
    mut visit: impl FnMut(&Path, Option<&mut dyn Read>) -> Result<()>,
) -> Result<usize> {
    let directory = read_directory(source, limits)?;
    let cd_end = directory.end;
    let mut paths = BTreeMap::new();
    let mut total_uncompressed = 0u64;
    let mut remaining_packed = directory.start;
    let mut extracted_files = 0usize;
    let mut pos = directory.start;
    let mut variable = Vec::new();

    for _ in 0..directory.entries {
        let entry_offset = pos;
        ensure!(pos + 46 <= cd_end, "corrupted ZIP central directory entry");
        let header = &read_at::<46>(source, pos)?;
        ensure!(
            read_u32(header, 0)? == CENTRAL_DIR_HEADER_SIG,
            "corrupted ZIP central directory entry"
        );
        let flags = read_u16(header, 8)?;
        ensure!(
            flags & 0x0001 == 0,
            "encrypted ZIP archives are not supported"
        );
        let method = read_u16(header, 10)?;
        let expected_crc = read_u32(header, 16)?;
        let compressed_size = read_u32(header, 20)?;
        let uncompressed_size = read_u32(header, 24)?;
        let name_len = usize::from(read_u16(header, 28)?);
        let extra_len = usize::from(read_u16(header, 30)?);
        let comment_len = read_u16(header, 32)?;
        let ext_attr = read_u32(header, 38)?;
        let local_offset = read_u32(header, 42)?;

        pos += 46 + (name_len + extra_len) as u64 + u64::from(comment_len);
        ensure!(pos <= cd_end, "truncated ZIP central directory entry");
        variable.resize(name_len + extra_len, 0);
        source.read_exact(&mut variable)?;
        let raw_name = std::str::from_utf8(&variable[..name_len])
            .context("ZIP entry name is not valid UTF-8")?;
        let [uncompressed_size, compressed_size, local_offset] = entry_fields(
            [uncompressed_size, compressed_size, local_offset],
            read_u16(header, 34)?,
            &variable[name_len..],
        )?;

        let (relative, is_dir) = sanitize_zip_entry_path(raw_name, ext_attr)?;
        let local_header_end = local_offset
            .checked_add(30)
            .filter(|&end| end <= directory.start)
            .context("ZIP local file header offset is out of range")?;
        let local = &read_at::<30>(source, local_offset)?;
        ensure!(
            read_u32(local, 0)? == LOCAL_FILE_HEADER_SIG,
            "corrupted ZIP local file header for {}",
            relative.display()
        );
        // Visit each directory once, before its children. Keep only digests
        // and central offsets, even for a million long names.
        let mut prefix = PathBuf::new();
        let mut folded = Sha256::new();
        for segment in &relative {
            prefix.push(segment);
            // Also catch trailing dots and spaces ignored by Win32.
            let name = segment.to_string_lossy();
            let name = name.trim_end_matches(['.', ' ']);
            folded.update(name.to_lowercase().to_uppercase().as_bytes());
            folded.update(b"/");
            let key = folded.clone().finalize();
            let directory = is_dir || prefix != relative;
            let spelling = directory.then(|| Sha256::digest(segment.as_encoded_bytes()));
            if let Some(&(offset, previous)) = paths.get(&key) {
                if directory && previous == spelling {
                    continue;
                }
                let first = read_at::<46>(source, offset)?;
                let mut name = vec![0; usize::from(read_u16(&first, 28)?)];
                source.read_exact(&mut name)?;
                bail!(
                    "duplicate entry in ZIP archive: {} and {raw_name}",
                    std::str::from_utf8(&name)?
                );
            }
            ensure!(
                (paths.len() as u64) < limits.entries,
                "ZIP archive has too many entries including parent directories (limit {})",
                limits.entries
            );
            paths.insert(key, (entry_offset, spelling));
            if directory {
                visit(&prefix, None)?;
            }
        }
        if is_dir {
            continue;
        }
        total_uncompressed = total_uncompressed
            .checked_add(uncompressed_size)
            .filter(|sum| *sum <= limits.unpacked_bytes)
            .with_context(|| {
                format!(
                    "ZIP archive exceeds uncompressed size limit ({} bytes)",
                    limits.unpacked_bytes
                )
            })?;

        let local_name_len = read_u16(local, 26)?;
        let local_extra_len = read_u16(local, 28)?;
        let extra_start = local_header_end + u64::from(local_name_len);
        let payload_start = extra_start + u64::from(local_extra_len);
        ensure!(
            payload_start
                .checked_add(compressed_size)
                .is_some_and(|end| end <= directory.start),
            "truncated ZIP payload for {}",
            relative.display()
        );
        // Overlapping entries must not multiply the packed input budget.
        remaining_packed = remaining_packed
            .checked_sub(compressed_size)
            .context("ZIP payloads exceed archive data region")?;
        // With a data descriptor the local sizes can be placeholders.
        if flags & 0x0008 == 0
            && (read_u32(local, 18)? == u32::MAX || read_u32(local, 22)? == u32::MAX)
        {
            source.seek(SeekFrom::Start(extra_start))?;
            variable.resize(usize::from(local_extra_len), 0);
            source.read_exact(&mut variable)?;
            let fields = zip64_fields(&variable)?;
            ensure!(
                read_u64(fields, 0)? == uncompressed_size
                    && read_u64(fields, 8)? == compressed_size,
                "inconsistent ZIP64 local sizes for {}",
                relative.display()
            );
        }

        source.seek(SeekFrom::Start(payload_start))?;
        let mut payload = source.by_ref().take(compressed_size);
        let mut decoder;
        let decoded: &mut dyn Read = match method {
            ZIP_METHOD_STORED => {
                ensure!(
                    compressed_size == uncompressed_size,
                    "stored ZIP entry size mismatch for {}",
                    relative.display()
                );
                &mut payload
            }
            ZIP_METHOD_DEFLATE => {
                decoder = DeflateDecoder::new(&mut payload);
                &mut decoder
            }
            other => bail!(
                "unsupported ZIP compression method {other} for {}",
                relative.display()
            ),
        };
        // Never write past the declaration. Probe one more byte separately
        // and use the u64 Take counter (CRC byte counts wrap at 4 GiB).
        let mut checked = CrcReader::new(Read::take(decoded, uncompressed_size));
        visit(&relative, Some(&mut checked))?;
        let actual_crc = checked.crc().sum();
        let limited = checked.into_inner();
        ensure!(
            limited.limit() == 0 && limited.into_inner().read(&mut [0])? == 0,
            "inflated ZIP entry size mismatch for {} (expected {} bytes)",
            relative.display(),
            uncompressed_size
        );
        ensure!(
            actual_crc == expected_crc,
            "ZIP CRC-32 mismatch for {} (expected {expected_crc:#010x}, got {actual_crc:#010x})",
            relative.display()
        );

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
    let mut depth = 0;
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
        depth += 1;
        ensure!(
            depth <= MAX_PATH_DEPTH,
            "ZIP entry exceeds path depth limit ({MAX_PATH_DEPTH}): {raw}"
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
    use std::io::Cursor;

    fn scan(bytes: &[u8], limits: ImportLimits) -> Result<usize> {
        visit_zip(&mut Cursor::new(bytes), limits, |_, contents| {
            if let Some(reader) = contents {
                std::io::copy(reader, &mut std::io::sink())?;
            }
            Ok(())
        })
    }

    #[test]
    fn import_counts_directories_above_the_old_limit() {
        let entries = (0..200_000).map(|i| Ok((format!("{i}/"), None)));
        let (bytes, _) = build_zip(entries.chain([Ok(("a".into(), Some(vec![])))])).unwrap();
        assert_eq!(scan(&bytes, IMPORT_LIMITS).unwrap(), 1);
        let limits = ImportLimits {
            entries: 200_000,
            ..IMPORT_LIMITS
        };
        let err = scan(&bytes, limits).unwrap_err();
        assert_eq!(
            err.to_string(),
            "ZIP archive has too many entries (200001 > 200000)"
        );
    }

    #[test]
    fn import_enforces_archive_and_cumulative_output_limits() {
        let (bytes, _) = build_zip([
            Ok(("a".into(), Some(vec![1; 3]))),
            Ok(("b".into(), Some(vec![2; 131_072]))),
        ])
        .unwrap();
        let mut limits = ImportLimits {
            entries: 2,
            archive_bytes: bytes.len() as u64,
            unpacked_bytes: 131_075,
        };
        assert_eq!(scan(&bytes, limits).unwrap(), 2);
        limits.archive_bytes -= 1;
        let err = scan(&bytes, limits).unwrap_err();
        assert!(
            err.to_string()
                .contains("ZIP archive exceeds packed size limit")
        );
        limits.archive_bytes += 1;
        limits.unpacked_bytes -= 1;
        let err = scan(&bytes, limits).unwrap_err();
        assert_eq!(
            err.to_string(),
            "ZIP archive exceeds uncompressed size limit (131074 bytes)"
        );
    }

    #[test]
    fn streaming_import_rejects_duplicate_normalized_paths() {
        let (bytes, _) = build_zip([
            Ok(("dir/a".into(), Some(vec![]))),
            Ok(("dir/./a".into(), Some(vec![]))),
        ])
        .unwrap();
        let err = scan(&bytes, IMPORT_LIMITS).unwrap_err();
        assert!(err.to_string().contains("duplicate entry in ZIP archive"));
    }

    #[test]
    fn collisions_name_both_entries_even_for_implicit_directories() {
        for (first, second) in [
            ("dir/Файл", "dir/файл"),
            ("dir/x", "dir/X. "),
            ("dir/Σ", "dir/ς"),
            ("Dir/a", "dir/b"),
            ("Dir/", "dir/"),
            ("dir", "dir/file"),
        ] {
            let (bytes, _) = build_zip(
                [first, second]
                    .map(|name| Ok((name.into(), (!name.ends_with('/')).then(Vec::new)))),
            )
            .unwrap();
            let error = scan(&bytes, IMPORT_LIMITS).unwrap_err().to_string();
            assert!(error.contains(first) && error.contains(second), "{error}");
        }
    }

    #[test]
    fn extraction_never_truncates_an_existing_file() {
        let root = PrivateTempDir::new("zip-existing").unwrap();
        let archive = root.path().join("input.zip");
        let target = root.path().join("a");
        fs::write(&target, b"keep").unwrap();
        let (bytes, _) = build_zip([Ok(("a".into(), Some(vec![])))]).unwrap();
        fs::write(&archive, bytes).unwrap();
        assert!(extract_zip_to_directory(&archive, root.path()).is_err());
        assert_eq!(fs::read(target).unwrap(), b"keep");
    }

    #[test]
    fn implicit_parents_count_once_and_depth_is_bounded() {
        let (bytes, _) = build_zip([
            Ok(("a/b/x".into(), Some(vec![]))),
            Ok(("a/b/y".into(), Some(vec![]))),
            Ok(("a/b/".into(), None)),
        ])
        .unwrap();
        let mut limits = IMPORT_LIMITS;
        limits.entries = 4;
        assert_eq!(scan(&bytes, limits).unwrap(), 2);
        limits.entries = 3;
        let err = scan(&bytes, limits).unwrap_err();
        assert!(err.to_string().contains("too many entries"));

        for depth in [64, 65] {
            let name = format!("{}x", "d/".repeat(depth - 1));
            let (bytes, _) = build_zip([Ok((name, Some(vec![])))]).unwrap();
            assert_eq!(scan(&bytes, IMPORT_LIMITS).is_ok(), depth == 64);
        }
    }

    #[test]
    fn overlapping_payloads_cannot_exceed_the_data_region() {
        // Twelve distinct names share one stored payload. Each fits alone,
        // but 12 * 3 bytes exceed the 30 + 1 + 3 bytes before the directory.
        let (mut bytes, _) = build_zip([Ok(("a".into(), Some(b"abc".to_vec())))]).unwrap();
        let mut header = bytes[34..81].to_vec();
        bytes.truncate(34);
        for name in b'a'..=b'l' {
            header[46] = name;
            bytes.extend_from_slice(&header);
        }
        write_directory_end(&mut bytes, 12, 12 * 47, 34, false);
        let err = scan(&bytes, IMPORT_LIMITS).unwrap_err();
        assert_eq!(err.to_string(), "ZIP payloads exceed archive data region");
    }

    #[test]
    fn inflated_bytes_must_match_the_declaration() {
        let (mut bytes, _) = build_zip([Ok(("a".into(), Some(vec![0; 4096])))]).unwrap();
        let central = read_u32(&bytes, bytes.len() - 6).unwrap() as usize;
        for declared in [4095u32, 4097] {
            bytes[central + 24..central + 28].copy_from_slice(&declared.to_le_bytes());
            let err = scan(&bytes, IMPORT_LIMITS).unwrap_err();
            assert!(err.to_string().contains("inflated ZIP entry size mismatch"));
        }
    }

    #[test]
    fn entry_header_bytes_at_zip64_boundaries() {
        const LOW: u64 = 0xffff_fffe;
        const AT: u64 = 0xffff_ffff;
        const HIGH: u64 = 0x1_0000_0000;
        // Exercise each sentinel independently, then all three fields together.
        type Case = (u64, u64, u64, &'static [u8], &'static [u8]);
        let cases: [Case; 7] = [
            (LOW, LOW, LOW, b"", b""),
            (
                AT,
                LOW,
                LOW,
                b"\x01\0\x10\0\xff\xff\xff\xff\0\0\0\0\xfe\xff\xff\xff\0\0\0\0",
                b"\x01\0\x08\0\xff\xff\xff\xff\0\0\0\0",
            ),
            (
                LOW,
                AT,
                LOW,
                b"\x01\0\x10\0\xfe\xff\xff\xff\0\0\0\0\xff\xff\xff\xff\0\0\0\0",
                b"\x01\0\x08\0\xff\xff\xff\xff\0\0\0\0",
            ),
            (LOW, LOW, AT, b"", b"\x01\0\x08\0\xff\xff\xff\xff\0\0\0\0"),
            (LOW, LOW, HIGH, b"", b"\x01\0\x08\0\0\0\0\0\x01\0\0\0"),
            (
                HIGH,
                AT,
                HIGH + 1,
                b"\x01\0\x10\0\0\0\0\0\x01\0\0\0\xff\xff\xff\xff\0\0\0\0",
                b"\x01\0\x18\0\0\0\0\0\x01\0\0\0\xff\xff\xff\xff\0\0\0\0\x01\0\0\0\x01\0\0\0",
            ),
            (
                AT,
                HIGH,
                LOW,
                b"\x01\0\x10\0\xff\xff\xff\xff\0\0\0\0\0\0\0\0\x01\0\0\0",
                b"\x01\0\x10\0\xff\xff\xff\xff\0\0\0\0\0\0\0\0\x01\0\0\0",
            ),
        ];
        for (raw, packed, offset, local_extra, central_extra) in cases {
            let mut local = Vec::new();
            let mut central = Vec::new();
            let wide = write_entry_headers(
                &mut local,
                &mut central,
                EntryHeader {
                    name: b"a",
                    method: 8,
                    crc32: 0,
                    is_dir: false,
                    uncompressed_len: raw,
                    compressed_len: packed,
                    local_offset: offset,
                },
            );
            assert_eq!(wide, !central_extra.is_empty());
            let version = if central_extra.is_empty() { 20 } else { 45 };
            let slot = |n: u64| (n.min(AT) as u32).to_le_bytes();
            let local_sizes = if local_extra.is_empty() {
                [slot(packed), slot(raw)]
            } else {
                [[0xff; 4]; 2]
            };
            let expected_local = [
                &b"PK\x03\x04"[..],
                &[version, 0],
                &[0, 8, 8, 0], // UTF-8, DEFLATE
                &[0; 8],       // timestamp and CRC
                &local_sizes[0],
                &local_sizes[1],
                &[1, 0, local_extra.len() as u8, 0, b'a'],
                local_extra,
            ]
            .concat();
            let expected_central = [
                &b"PK\x01\x02"[..],
                &[version, 0, version, 0],
                &[0, 8, 8, 0], // UTF-8, DEFLATE
                &[0; 8],       // timestamp and CRC
                &slot(packed),
                &slot(raw),
                &[1, 0, central_extra.len() as u8, 0],
                &[0; 10],
                &slot(offset),
                b"a",
                central_extra,
            ]
            .concat();
            assert_eq!(local, expected_local);
            assert_eq!(central, expected_central);
        }
    }

    #[test]
    fn directory_end_bytes_at_zip64_boundaries() {
        for value in [0xffff_fffe_u64, 0xffff_ffff, 0x1_0000_0000] {
            for (size, offset) in [(value, 7u64), (7, value)] {
                let mut end = Vec::new();
                write_directory_end(&mut end, 1, size, offset, false);
                let mut expected = Vec::new();
                if value != 0xffff_fffe {
                    expected.extend_from_slice(b"PK\x06\x06\x2c\0\0\0\0\0\0\0\x2d\0\x2d\0");
                    expected.extend_from_slice(&[0; 8]);
                    expected.extend_from_slice(&1u64.to_le_bytes());
                    expected.extend_from_slice(&1u64.to_le_bytes());
                    expected.extend_from_slice(&size.to_le_bytes());
                    expected.extend_from_slice(&offset.to_le_bytes());
                    expected.extend_from_slice(b"PK\x06\x07");
                    expected.extend_from_slice(&[0; 12]); // disk and record offset in empty buffer
                    expected.extend_from_slice(&1u32.to_le_bytes());
                }
                expected.extend_from_slice(b"PK\x05\x06\0\0\0\0\x01\0\x01\0");
                expected.extend_from_slice(&(size.min(0xffff_ffff) as u32).to_le_bytes());
                expected.extend_from_slice(&(offset.min(0xffff_ffff) as u32).to_le_bytes());
                expected.extend_from_slice(&[0; 2]);
                assert_eq!(end, expected);
            }
        }
    }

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
        let count = visit_zip(&mut Cursor::new(&bytes), IMPORT_LIMITS, |path, contents| {
            assert_eq!(path, Path::new(&index.to_string()));
            assert_eq!(contents.unwrap().read(&mut [0]).unwrap(), 0);
            index += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(count, files);
        assert_eq!(index, files);

        // Some writers set every legacy field to its sentinel.
        bytes[end + 4..end + 20].fill(0xff);
        assert_eq!(
            read_directory(&mut Cursor::new(&bytes), IMPORT_LIMITS)
                .unwrap()
                .entries,
            files as u64
        );

        // A corrupt locator must not fall back to a partial ZIP32 import.
        bytes[end - 12..end - 4].fill(0xff);
        assert!(scan(&bytes, IMPORT_LIMITS).is_err());
    }

    #[test]
    fn directory_end_keeps_exact_zip32_count_and_enforces_import_limit() {
        let mut bytes = Vec::new();
        write_directory_end(&mut bytes, 65_535, 0, 0, false);
        assert_eq!(bytes.len(), 22);
        assert_eq!(
            read_directory(&mut Cursor::new(&bytes), IMPORT_LIMITS)
                .unwrap()
                .entries,
            65_535
        );

        bytes.clear();
        write_directory_end(&mut bytes, 1_000_000, 0, 0, false);
        let directory = read_directory(&mut Cursor::new(&bytes), IMPORT_LIMITS).unwrap();
        assert_eq!(directory.entries, 1_000_000);

        bytes.clear();
        write_directory_end(&mut bytes, 1_000_001, 0, 0, false);
        let err = scan(&bytes, IMPORT_LIMITS).unwrap_err();
        assert_eq!(
            err.to_string(),
            "ZIP archive has too many entries (1000001 > 1000000)"
        );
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
        let count = visit_zip(&mut Cursor::new(&bytes), IMPORT_LIMITS, |path, contents| {
            assert_eq!(path, Path::new("a"));
            let mut decoded = Vec::new();
            contents.unwrap().read_to_end(&mut decoded)?;
            assert_eq!(decoded, b"abc");
            Ok(())
        })
        .unwrap();
        assert_eq!(count, 1);

        bytes[35] = 4; // inconsistent local uncompressed size
        assert!(scan(&bytes, IMPORT_LIMITS).is_err());

        // A streaming writer leaves placeholders and appends a ZIP64 descriptor.
        bytes[6] |= 8;
        bytes[14..18].fill(0);
        bytes[35..51].fill(0);
        let mut central = bytes[54..129].to_vec();
        central[8] |= 8;
        bytes.truncate(54);
        push_u32(&mut bytes, 0x0807_4b50);
        push_u32(&mut bytes, crc32_of(b"abc"));
        push_u64(&mut bytes, 3);
        push_u64(&mut bytes, 3);
        bytes.extend_from_slice(&central);
        write_directory_end(&mut bytes, 1, 75, 54 + 24, true);
        assert_eq!(scan(&bytes, IMPORT_LIMITS).unwrap(), 1);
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
    fn archive_excludes_only_root_scratch_and_refuses_pending_overwrites() {
        use ibcmd_xml::source_tree::OVERWRITE_PENDING;

        let src = PrivateTempDir::new("zip-source").unwrap();
        let out = PrivateTempDir::new("zip-archive").unwrap();
        let dest = PrivateTempDir::new("zip-tree").unwrap();
        let archive = out.path().join("config.zip");
        let scratch = ".ibcmd-export-30000000-0000-4000-8000-000000000001";
        for dir in [
            src.path().join(scratch),
            src.path().join("sub").join(scratch),
        ] {
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("Configuration.xml"), b"saved").unwrap();
        }
        assert_eq!(pack_directory_to_zip(src.path(), &archive).unwrap(), 1);
        assert_eq!(extract_zip_to_directory(&archive, dest.path()).unwrap(), 1);
        assert!(!dest.path().join(scratch).exists());
        assert!(
            dest.path()
                .join("sub")
                .join(scratch)
                .join("Configuration.xml")
                .is_file()
        );

        let original = fs::read(&archive).unwrap();
        fs::write(src.path().join(OVERWRITE_PENDING), b"").unwrap();
        assert!(pack_directory_to_zip(src.path(), &archive).is_err());
        assert_eq!(fs::read(&archive).unwrap(), original);
        let (pending, _) = build_zip([Ok((OVERWRITE_PENDING.into(), Some(Vec::new())))]).unwrap();
        fs::write(&archive, pending).unwrap();
        assert!(extract_zip_to_directory(&archive, dest.path()).is_err());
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
