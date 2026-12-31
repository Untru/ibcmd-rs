//! Index objects: B-trees of fixed-length keys.
//!
//! Page 0 of an index object holds the head of the free page chain and then
//! one `u32` per index: the page with that index's descriptor (`u32` root
//! page, `u16` key length, `u16` 0x0080). Every tree page starts with `u16`
//! flags (1 root, 2 leaf), `u16` entry count, `u32` previous and `u32` next
//! page on the same level (`0xFFFFFFFF` at the ends).
//!
//! A branch entry is the key of the last entry under the child, then that
//! entry's record number and the child page, both big-endian.
//!
//! A leaf adds `u16` free bytes, `u32` record mask, `u16` left and right
//! masks, `u16` record, left and right bit widths and `u16` bytes per entry.
//! Entries grow from the header, key bytes from the end of the page. An entry
//! packs the record number, `left` (bytes shared with the previous key) and
//! `right` (trailing zero bytes); the page stores only the middle of the key.
//!
//! Keys of the CONFIG-family tables (`FILENAME` NVC(128) case-insensitive,
//! `PARTNO` N(10)) are 392 bytes: an ICU-style sort key of the file name under
//! the infobase collation (`en_US_POSIX`, `en_US` or `ru_RU`, see [`Collation`]) at
//! secondary strength, then the packed
//! decimal of `PARTNO`, zero padded. See [`config_key`] for the measured
//! encoding and its limits.

use crate::error::{Error, Result, corrupt};
use std::collections::BTreeSet;

pub(crate) mod append;

pub(crate) const CONFIG_KEY_LEN: usize = 392;
pub(crate) const LEGACY_CONFIG_KEY_LEN: usize = 386;
const LEAF_HEADER: usize = 30;
const BRANCH_HEADER: usize = 12;
const NONE: u32 = 0xFFFF_FFFF;
/// Actual filename field capacity, in UTF-16 units.
pub const MAX_KEY_NAME: usize = crate::config::FILE_NAME_UNITS;
// Independently measured native ICU 4.6 common secondary-weight compression.
const SECONDARY_COMMON: u8 = 0x05;
const SECONDARY_RUN: usize = 64;

const FLAG_ROOT: u16 = 1;
const FLAG_LEAF: u16 = 2;

/// Leaf entry layout of the CONFIG-family indexes as the platform writes it.
const REC_BITS: u16 = 32;
const LEFT_BITS: u16 = 16;
const RIGHT_BITS: u16 = 16;
const ENTRY_BYTES: u16 = 8;

/// The collation of an infobase (the locale of its root object), as far as
/// the keys of configuration-table rows go. Only the measured ones exist: an
/// infobase in another locale is read, but not written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Collation {
    /// `en_US_POSIX`: printable ASCII in code-point order, upper case apart.
    Posix,
    /// `en_US`: the measured native Latin weights.
    English,
    /// `ru_RU` (the default of a Russian platform): Latin letters without
    /// case, digits before letters.
    Russian,
}

impl Collation {
    /// The collation of a root-object locale, when it is a measured one.
    pub fn for_locale(locale: &str) -> Option<Collation> {
        match locale {
            "en_US_POSIX" => Some(Collation::Posix),
            "en_US" => Some(Collation::English),
            "ru_RU" => Some(Collation::Russian),
            _ => None,
        }
    }

    pub fn locale(self) -> &'static str {
        match self {
            Collation::Posix => "en_US_POSIX",
            Collation::English => "en_US",
            Collation::Russian => "ru_RU",
        }
    }

    /// The primary weight bytes of one character, or `None` outside the
    /// evidenced range.
    ///
    /// `en_US_POSIX`: every weight starts with 0x28; characters 0x21–0x5A take
    /// one more byte (`c - 0x1C`), characters 0x5B–0x7E two (`0x3F`,
    /// `c - 0x57`).
    ///
    /// `en_US` and `ru_RU` share the measured Latin weights: digits use
    /// `0x12 + 2d`, a Latin letter `0x27 + 2(l - 'a')`
    /// whatever its case; `-` is `06 10`, `_` `06 0C`, `.` `09`, `/` `0B 67`.
    /// Braced names in both observed collations use `{` `0A B7` and
    /// `}` `0A B9` on both measured builds.
    fn push_primary(self, c: char, key: &mut Vec<u8>) -> bool {
        if !verified_char(self, c) {
            return false;
        }
        let code = c as u32;
        match self {
            Collation::Posix => {
                key.push(0x28);
                if (0x21..0x5B).contains(&code) {
                    key.push((code - 0x1C) as u8);
                } else {
                    key.push(0x3F);
                    key.push((code - 0x57) as u8);
                }
            }
            Collation::English | Collation::Russian => match c {
                '0'..='9' => key.push(0x12 + 2 * (code - '0' as u32) as u8),
                'a'..='z' | 'A'..='Z' => {
                    key.push(0x27 + 2 * (c.to_ascii_lowercase() as u32 - 'a' as u32) as u8)
                }
                '-' => key.extend_from_slice(&[0x06, 0x10]),
                '_' => key.extend_from_slice(&[0x06, 0x0C]),
                '.' => key.push(0x09),
                '/' => key.extend_from_slice(&[0x0B, 0x67]),
                // Measured on both locales in ordinary reference keys.
                ':' => key.extend_from_slice(&[0x08, 0x5B]),
                '{' => key.extend_from_slice(&[0x0A, 0xB7]),
                '}' => key.extend_from_slice(&[0x0A, 0xB9]),
                _ => return false,
            },
        }
        true
    }
}

/// Characters whose weights were checked byte for byte in both measured
/// native collations: digits, Latin letters, `-`, `.`, `/` and `_`.
/// Additional weights require locale-specific evidence.
fn verified_char(collation: Collation, c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(c, '-' | '.' | '/' | '_')
        || (matches!(collation, Collation::English | Collation::Russian)
            && matches!(c, '{' | '}' | ':'))
}

/// The 392-byte key of a CONFIG-family row: the name's primary weights, `01`,
/// the run-compressed common secondary weights, `00`, `PARTNO`.
pub fn config_key(collation: Collation, file_name: &str, part_no: u32) -> Result<Vec<u8>> {
    let mut key = collation_name_key(collation, file_name)?;
    key.extend_from_slice(&crate::record::pack_decimal(part_no as u64, 10));
    if key.len() > CONFIG_KEY_LEN {
        return Err(Error::Refused(format!(
            "Имя строки «{file_name}»: ключ занимает {} байт при физическом размере {CONFIG_KEY_LEN}",
            key.len()
        )));
    }
    key.resize(CONFIG_KEY_LEN, 0);
    Ok(key)
}

/// The 386-byte `BYNAME` key of a historical single-part CONFIG-family table
/// (`FILENAME` NVC(128) CI without `PARTNO`, as written by 1C in 8.1/8.2
/// compatibility mode).
pub fn legacy_config_key(collation: Collation, file_name: &str) -> Result<Vec<u8>> {
    let mut key = collation_name_key(collation, file_name)?;
    if key.len() > LEGACY_CONFIG_KEY_LEN {
        return Err(Error::Refused(format!(
            "Имя строки «{file_name}»: ключ занимает {} байт при физическом размере {LEGACY_CONFIG_KEY_LEN}",
            key.len()
        )));
    }
    key.resize(LEGACY_CONFIG_KEY_LEN, 0);
    Ok(key)
}

/// The complete measured secondary-strength string component, including its
/// terminator. Both CONFIG and ordinary composite indexes concatenate this
/// segment; the continuation count is not a fixed-width suffix.
pub(crate) fn collation_name_key(collation: Collation, file_name: &str) -> Result<Vec<u8>> {
    string_key(collation, file_name, false)
}

fn string_key(collation: Collation, file_name: &str, ordinary: bool) -> Result<Vec<u8>> {
    let count = file_name.encode_utf16().count();
    if count == 0 || count > MAX_KEY_NAME {
        return Err(Error::Refused(format!(
            "Имя строки «{file_name}»: длина {count} вне размера поля FILENAME (1…{MAX_KEY_NAME})"
        )));
    }
    let mut key = Vec::with_capacity(CONFIG_KEY_LEN);
    for c in file_name.chars() {
        if (c == ':' && !ordinary) || !collation.push_primary(c, &mut key) {
            return Err(Error::Refused(format!(
                "Имя строки «{file_name}»: символ {c:?} вне проверенной коллации ключа индекса"
            )));
        }
    }
    key.push(0x01);
    let mut remaining = count;
    while remaining > SECONDARY_RUN {
        key.push(SECONDARY_COMMON + SECONDARY_RUN as u8);
        remaining -= SECONDARY_RUN;
    }
    key.push(SECONDARY_COMMON + (remaining - 1) as u8);
    key.push(0x00);
    Ok(key)
}

/// Ordinary indexed text may be empty. The measured empty component has
/// no secondary weights, but retains both delimiters before the next field.
pub(crate) fn collation_text_key(collation: Collation, text: &str) -> Result<Vec<u8>> {
    if text.is_empty() {
        return Ok(vec![0x01, 0x00]);
    }
    string_key(collation, text, true)
}

/// Every `(record, key)` of the index in key order.
#[cfg(test)]
pub(crate) fn read_entries(object: &[u8], page_size: usize) -> Result<Vec<(u32, Vec<u8>)>> {
    read_entries_checked(object, page_size, &mut |_| Ok(()))
}
pub(crate) fn read_entries_checked(
    object: &[u8],
    page_size: usize,
    check: &mut dyn FnMut(usize) -> Result<()>,
) -> Result<Vec<(u32, Vec<u8>)>> {
    read_index_checked(object, page_size, 0, None, check)
}

/// The general-table verifier shares object-page ownership across every tree.
pub(crate) struct IndexExpectation<'a> {
    pub key_len: usize,
    pub pages: &'a mut BTreeSet<u32>,
}

pub(crate) fn read_index_checked(
    object: &[u8],
    page_size: usize,
    index: usize,
    mut expected: Option<IndexExpectation<'_>>,
    check: &mut dyn FnMut(usize) -> Result<()>,
) -> Result<Vec<(u32, Vec<u8>)>> {
    let (desc_page, root, key_len) = descriptor_at(object, page_size, index)?;
    if let Some(expected) = &mut expected {
        if key_len != expected.key_len {
            return Err(corrupt(format!(
                "index key width {key_len} differs from declared width {}",
                expected.key_len
            )));
        }
        if !expected.pages.insert(desc_page) {
            return Err(corrupt("shared index page in descriptor list"));
        }
    }
    let pages = object.len() / page_size;
    let mut out = Vec::new();
    let mut stack = vec![(root, 0usize)];
    let mut visited = 0usize;
    while let Some((page, depth)) = stack.pop() {
        check(0)?;
        visited += 1;
        if page as usize >= pages || visited > pages || depth > 16 {
            return Err(corrupt("Индекс: ссылка на страницу вне объекта или цикл"));
        }
        if let Some(expected) = &mut expected
            && !expected.pages.insert(page)
        {
            return Err(corrupt("shared index page in tree"));
        }
        let p = &object[page as usize * page_size..(page as usize + 1) * page_size];
        let flags = u16::from_le_bytes([p[0], p[1]]);
        let count = u16::from_le_bytes([p[2], p[3]]) as usize;
        if flags & FLAG_LEAF != 0 {
            read_leaf(p, key_len, count, &mut out, check)?;
        } else {
            let entry = key_len + 8;
            if BRANCH_HEADER + count * entry > page_size {
                return Err(corrupt("Индекс: переполнена страница ветвления"));
            }
            // Push children right to left so the leftmost is read first.
            for k in (0..count).rev() {
                let at = BRANCH_HEADER + k * entry + key_len;
                let child = u32::from_be_bytes(p[at + 4..at + 8].try_into().unwrap());
                stack.push((child, depth + 1));
            }
        }
    }
    Ok(out)
}

fn descriptor(object: &[u8], page_size: usize) -> Result<(u32, usize)> {
    descriptor_at(object, page_size, 0).map(|(_, root, len)| (root, len))
}

fn descriptor_at(object: &[u8], page_size: usize, index: usize) -> Result<(u32, u32, usize)> {
    if object.len() < 2 * page_size || !object.len().is_multiple_of(page_size) {
        return Err(corrupt("Индекс: объект короче заголовка"));
    }
    let pages = object.len() / page_size;
    let desc = descriptor_page(&object[..page_size], pages, index)?;
    let (root, len) = tree_root(&object[desc * page_size..][..page_size], pages, desc)?;
    Ok((desc as u32, root, len))
}

fn descriptor_page(header: &[u8], pages: usize, index: usize) -> Result<usize> {
    let slot = index
        .checked_add(1)
        .and_then(|n| n.checked_mul(4))
        .filter(|slot| *slot <= header.len() - 4)
        .ok_or_else(|| corrupt("index descriptor slot exceeds header page"))?;
    let desc = u32::from_le_bytes(header[slot..slot + 4].try_into().unwrap()) as usize;
    if desc == 0 || desc >= pages {
        return Err(corrupt("Индекс: нет страницы описания"));
    }
    Ok(desc)
}

fn tree_root(descriptor: &[u8], pages: usize, desc: usize) -> Result<(u32, usize)> {
    let root = u32::from_le_bytes(descriptor[..4].try_into().unwrap());
    if root == 0 || root as usize == desc || root as usize >= pages {
        return Err(corrupt("index root does not name a tree page"));
    }
    let key_len = u16::from_le_bytes([descriptor[4], descriptor[5]]) as usize;
    if key_len == 0 || key_len > (descriptor.len() - LEAF_HEADER) / 2 - ENTRY_BYTES as usize {
        return Err(corrupt(format!("Индекс: длина ключа {key_len}")));
    }
    Ok((root, key_len))
}

/// Descend by each child's inclusive upper bound. Only the search path and
/// one leaf are needed, even for a multi-gigabyte configuration.
pub(crate) fn lookup(
    pager: &mut crate::pager::Pager<'_>,
    index_page: u32,
    index: usize,
    width: usize,
    prefix: &[u8],
) -> Result<Option<u32>> {
    let object = crate::object::Object::open(pager, index_page)?;
    let size = pager.page_size();
    let pages = object.pages.len();
    if !object.len.is_multiple_of(size as u64) || prefix.len() > width {
        return Err(corrupt("invalid index extent or lookup key"));
    }
    let mut page = vec![0; size];
    object.read_at(pager, 0, &mut page)?;
    let desc = descriptor_page(&page, pages, index)?;
    object.read_at(pager, (desc * size) as u64, &mut page)?;
    let (mut current, key_len) = tree_root(&page, pages, desc)?;
    if key_len != width {
        return Err(corrupt("index key width differs from the table definition"));
    }
    for depth in 0..=16 {
        pager.check_read()?;
        object.read_at(pager, u64::from(current) * size as u64, &mut page)?;
        let flags = u16::from_le_bytes([page[0], page[1]]);
        let count = u16::from_le_bytes([page[2], page[3]]) as usize;
        if (flags & FLAG_ROOT != 0) != (depth == 0) || flags & !(FLAG_ROOT | FLAG_LEAF) != 0 {
            return Err(corrupt("invalid index page flags"));
        }
        if flags & FLAG_LEAF != 0 {
            let mut found = None;
            visit_leaf(
                &page,
                width,
                count,
                &mut |len| pager.materialize_object(len as u64),
                |number, key| {
                    if prefix.is_empty() {
                        found = Some(number);
                    } else if key.starts_with(prefix) && found.replace(number).is_some() {
                        return Err(corrupt("ambiguous indexed record"));
                    }
                    Ok(())
                },
            )?;
            return Ok(found);
        }
        let stride = width + 8;
        if count == 0 || BRANCH_HEADER + count * stride > size {
            return Err(corrupt("invalid index branch size"));
        }
        let entries = &page[BRANCH_HEADER..BRANCH_HEADER + count * stride];
        let Some(entry) = entries.chunks_exact(stride).find(|e| &e[..width] >= prefix) else {
            return Ok(None);
        };
        current = u32::from_be_bytes(entry[width + 4..].try_into().unwrap());
        if current == 0 || current as usize == desc {
            return Err(corrupt("invalid index branch child"));
        }
    }
    Err(corrupt("index cycle or excessive depth"))
}

pub(crate) struct Tree {
    pub key_len: usize,
    pub unique: bool,
    pub entries: Vec<(u32, Vec<u8>)>,
}

/// Builds every tree of an index object; each descriptor and tree has disjoint pages.
pub(crate) fn build_trees(old_len: usize, page_size: usize, trees: Vec<Tree>) -> Result<Vec<u8>> {
    if trees.is_empty() || trees.len() >= page_size / 4 {
        return Err(Error::Refused(
            "index descriptor list does not fit its header".into(),
        ));
    }
    let mut out = vec![0; page_size];
    for (slot, tree) in trees.into_iter().enumerate() {
        let key_len = u16::try_from(tree.key_len)
            .map_err(|_| Error::Refused("index key exceeds native width".into()))?;
        let mut seed = vec![0; 3 * page_size];
        seed[4..8].copy_from_slice(&1u32.to_le_bytes());
        seed[page_size..page_size + 4].copy_from_slice(&2u32.to_le_bytes());
        seed[page_size + 4..page_size + 6].copy_from_slice(&key_len.to_le_bytes());
        seed[page_size + 6..page_size + 8].copy_from_slice(&0x80u16.to_le_bytes());
        let mut built = rebuild_one(&seed, page_size, tree.entries, tree.unique)?;
        let offset = u32::try_from(out.len() / page_size - 1)
            .map_err(|_| Error::Refused("index object page count exceeds native width".into()))?;
        let descriptor_page = 1 + offset;
        out[(slot + 1) * 4..(slot + 2) * 4].copy_from_slice(&descriptor_page.to_le_bytes());
        let root = u32::from_le_bytes(built[page_size..page_size + 4].try_into().unwrap());
        built[page_size..page_size + 4].copy_from_slice(&(root + offset).to_le_bytes());
        for page in built[2 * page_size..].chunks_exact_mut(page_size) {
            for at in [4, 8] {
                let sibling = u32::from_le_bytes(page[at..at + 4].try_into().unwrap());
                if sibling != NONE {
                    page[at..at + 4].copy_from_slice(&(sibling + offset).to_le_bytes());
                }
            }
            let flags = u16::from_le_bytes(page[..2].try_into().unwrap());
            if flags & FLAG_LEAF == 0 {
                let count = u16::from_le_bytes(page[2..4].try_into().unwrap()) as usize;
                for n in 0..count {
                    let at =
                        BRANCH_HEADER + n * (usize::from(key_len) + 8) + usize::from(key_len) + 4;
                    let child = u32::from_be_bytes(page[at..at + 4].try_into().unwrap());
                    page[at..at + 4].copy_from_slice(&(child + offset).to_be_bytes());
                }
            }
        }
        out.extend_from_slice(&built[page_size..]);
    }
    let used_pages = out.len() / page_size;
    let total_pages = used_pages.max(old_len.div_ceil(page_size));
    out.resize(total_pages * page_size, 0);
    if used_pages < total_pages {
        out[..4].copy_from_slice(&(used_pages as u32).to_le_bytes());
        for page in used_pages..total_pages {
            let next = if page + 1 < total_pages {
                page as u32 + 1
            } else {
                0
            };
            out[page * page_size..page * page_size + 4].copy_from_slice(&next.to_le_bytes());
        }
    }
    Ok(out)
}

pub(crate) fn read_leaf(
    p: &[u8],
    key_len: usize,
    count: usize,
    out: &mut Vec<(u32, Vec<u8>)>,
    check: &mut dyn FnMut(usize) -> Result<()>,
) -> Result<()> {
    visit_leaf(p, key_len, count, check, |rec, key| {
        out.push((rec, key.to_vec()));
        Ok(())
    })
}

fn visit_leaf(
    p: &[u8],
    key_len: usize,
    count: usize,
    check: &mut dyn FnMut(usize) -> Result<()>,
    mut visit: impl FnMut(u32, &[u8]) -> Result<()>,
) -> Result<()> {
    let u16_at = |at: usize| u16::from_le_bytes([p[at], p[at + 1]]);
    let rec_mask = u32::from_le_bytes(p[14..18].try_into().unwrap()) as u64;
    let left_mask = u16_at(18) as u64;
    let right_mask = u16_at(20) as u64;
    let rec_bits = u16_at(22) as u32;
    let left_bits = u16_at(24) as u32;
    let right_bits = u16_at(26) as u32;
    let entry = u16_at(28) as usize;
    if entry == 0
        || entry > 8
        || rec_bits > 32
        || left_bits > 16
        || right_bits > 16
        || rec_bits + left_bits + right_bits > entry as u32 * 8
    {
        return Err(corrupt("Индекс: неверный заголовок листа"));
    }
    if LEAF_HEADER + count * entry > p.len() {
        return Err(corrupt("Индекс: переполнен лист"));
    }
    let mut end = p.len();
    let mut prev = vec![0u8; key_len];
    for k in 0..count {
        check(key_len)?;
        let mut raw = [0u8; 8];
        raw[..entry].copy_from_slice(&p[LEAF_HEADER + k * entry..LEAF_HEADER + (k + 1) * entry]);
        let v = u64::from_le_bytes(raw);
        let rec = (v & rec_mask) as u32;
        let left = ((v >> rec_bits) & left_mask) as usize;
        let right = ((v >> (rec_bits + left_bits)) & right_mask) as usize;
        if left + right > key_len {
            return Err(corrupt("Индекс: сжатие ключа больше длины ключа"));
        }
        let stored = key_len - left - right;
        if end < LEAF_HEADER + count * entry + stored {
            return Err(corrupt("Индекс: ключи листа наезжают на записи"));
        }
        end -= stored;
        let mut key = Vec::with_capacity(key_len);
        key.extend_from_slice(&prev[..left]);
        key.extend_from_slice(&p[end..end + stored]);
        key.resize(key_len, 0);
        visit(rec, &key)?;
        prev = key;
    }
    Ok(())
}

/// Rebuilds a single-index object holding `entries` (sorted here). Page 0 and
/// the descriptor page keep their places; tree pages come from the remaining
/// pages, the unused ones are chained as free. The result is never shorter
/// than `old`.
pub(crate) fn rebuild_config(
    old: &[u8],
    page_size: usize,
    expected_key_len: usize,
    entries: Vec<(u32, Vec<u8>)>,
) -> Result<Vec<u8>> {
    let (_, key_len) = descriptor(old, page_size)?;
    if key_len != expected_key_len {
        return Err(Error::Refused(format!(
            "Индекс с ключом {key_len} байт: ожидался ключ {expected_key_len} байт для таблицы семейства CONFIG"
        )));
    }
    if u32::from_le_bytes(old[8..12].try_into().unwrap()) != 0 {
        return Err(Error::Refused(
            "Индексный объект с несколькими индексами: запись поддержана только для таблиц семейства CONFIG".into(),
        ));
    }
    rebuild_one(old, page_size, entries, true)
}

#[cfg(test)]
pub(crate) fn rebuild(
    old: &[u8],
    page_size: usize,
    entries: Vec<(u32, Vec<u8>)>,
) -> Result<Vec<u8>> {
    rebuild_config(old, page_size, CONFIG_KEY_LEN, entries)
}

fn rebuild_one(
    old: &[u8],
    page_size: usize,
    mut entries: Vec<(u32, Vec<u8>)>,
    unique: bool,
) -> Result<Vec<u8>> {
    let (_, key_len) = descriptor(old, page_size)?;
    if entries.iter().any(|(_, key)| key.len() != key_len) {
        return Err(Error::Refused(
            "index key width differs from its descriptor".into(),
        ));
    }
    let desc_page = u32::from_le_bytes(old[4..8].try_into().unwrap()) as usize;
    entries.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
    if unique && entries.windows(2).any(|w| w[0].1 == w[1].1) {
        return Err(Error::Refused(
            "Индекс: повторяющийся ключ (имя и номер части)".into(),
        ));
    }

    let leaves = pack_leaves(page_size, key_len, &entries);

    // Page allocation: every page except 0 and the descriptor, in order.
    let old_pages = old.len() / page_size;
    let mut pool: Vec<usize> = (1..old_pages).filter(|p| *p != desc_page).collect();
    pool.reverse();
    let mut next_new = old_pages;
    let mut alloc = || {
        pool.pop().unwrap_or_else(|| {
            next_new += 1;
            next_new - 1
        })
    };

    let mut pages: Vec<(usize, Vec<u8>)> = Vec::new();
    let leaf_numbers: Vec<usize> = leaves.iter().map(|_| alloc()).collect();
    let single = leaves.len() == 1;
    let mut level: Vec<(usize, u32, Vec<u8>)> = Vec::new(); // (page, last rec, last key)
    for (i, leaf) in leaves.iter().enumerate() {
        let prev_page = if i == 0 {
            NONE
        } else {
            leaf_numbers[i - 1] as u32
        };
        let next_page = if i + 1 == leaves.len() {
            NONE
        } else {
            leaf_numbers[i + 1] as u32
        };
        let flags = FLAG_LEAF | if single { FLAG_ROOT } else { 0 };
        pages.push((
            leaf_numbers[i],
            leaf_page(page_size, key_len, flags, prev_page, next_page, leaf),
        ));
        if let Some(last) = leaf.last() {
            level.push((leaf_numbers[i], last.0, last.1.clone()));
        }
    }
    let mut root = leaf_numbers[0];
    // Branch pages are half full too, leaving room for the platform's splits.
    let per_branch = ((page_size - BRANCH_HEADER) / (key_len + 8) / 2 + 1).max(2);
    while level.len() > 1 {
        let groups: Vec<&[(usize, u32, Vec<u8>)]> = level.chunks(per_branch).collect();
        let numbers: Vec<usize> = groups.iter().map(|_| alloc()).collect();
        let top = groups.len() == 1;
        let mut upper = Vec::new();
        for (i, group) in groups.iter().enumerate() {
            let mut p = vec![0u8; page_size];
            let flags = if top { FLAG_ROOT } else { 0 };
            p[0..2].copy_from_slice(&flags.to_le_bytes());
            p[2..4].copy_from_slice(&(group.len() as u16).to_le_bytes());
            let prev_page = if i == 0 { NONE } else { numbers[i - 1] as u32 };
            let next_page = if i + 1 == groups.len() {
                NONE
            } else {
                numbers[i + 1] as u32
            };
            p[4..8].copy_from_slice(&prev_page.to_le_bytes());
            p[8..12].copy_from_slice(&next_page.to_le_bytes());
            for (k, (child, rec, key)) in group.iter().enumerate() {
                let at = BRANCH_HEADER + k * (key_len + 8);
                p[at..at + key_len].copy_from_slice(key);
                p[at + key_len..at + key_len + 4].copy_from_slice(&rec.to_be_bytes());
                p[at + key_len + 4..at + key_len + 8]
                    .copy_from_slice(&(*child as u32).to_be_bytes());
            }
            pages.push((numbers[i], p));
            let last = group.last().unwrap();
            upper.push((numbers[i], last.1, last.2.clone()));
        }
        root = numbers[0];
        level = upper;
    }

    let total = next_new.max(old_pages);
    let mut out = vec![0u8; total * page_size];
    out[..page_size].copy_from_slice(&old[..page_size]);
    out[desc_page * page_size..(desc_page + 1) * page_size]
        .copy_from_slice(&old[desc_page * page_size..(desc_page + 1) * page_size]);
    out[desc_page * page_size..desc_page * page_size + 4]
        .copy_from_slice(&(root as u32).to_le_bytes());
    for (page, content) in &pages {
        out[page * page_size..(page + 1) * page_size].copy_from_slice(content);
    }
    // Remaining pool pages become the free chain (ascending).
    let mut free_pages: Vec<usize> = pool;
    free_pages.sort_unstable();
    let head = free_pages.first().map_or(0, |p| *p as u32);
    out[0..4].copy_from_slice(&head.to_le_bytes());
    for (i, page) in free_pages.iter().enumerate() {
        let next = free_pages.get(i + 1).map_or(0, |p| *p as u32);
        let at = page * page_size;
        out[at..at + page_size].fill(0);
        out[at..at + 4].copy_from_slice(&next.to_le_bytes());
    }
    Ok(out)
}

/// A leaf entry being written: record, key, `left` and `right`.
type LeafEntry = (u32, Vec<u8>, usize, usize);

fn pack_leaves(
    page_size: usize,
    key_len: usize,
    entries: &[(u32, Vec<u8>)],
) -> Vec<Vec<LeafEntry>> {
    // Leaves are filled to half a page, as the platform's splits leave them:
    // deleting an entry can grow the next one (its shared prefix is lost), so
    // a full leaf would overflow when the platform empties the table.
    let budget = (page_size - LEAF_HEADER) / 2;
    let mut leaves: Vec<Vec<LeafEntry>> = Vec::new();
    let mut current: Vec<LeafEntry> = Vec::new();
    let mut free = budget;
    // `left` shares bytes only with the significant part of the previous key
    // (`key_len - right` of it): the platform rebuilds keys in a buffer that
    // holds just that part, and a longer `left` (two parts of one row share
    // zero bytes of PARTNO) makes it read and write past the buffer.
    let mut prev: Option<(&[u8], usize)> = None;
    for (rec, key) in entries {
        let left = prev.map_or(0, |(p, p_right)| {
            common_prefix(p, key).min(key_len - p_right)
        });
        let right = key.iter().rev().take_while(|b| **b == 0).count();
        let right = right.min(key_len - left);
        let need = ENTRY_BYTES as usize + (key_len - left - right);
        if need > free && !current.is_empty() {
            leaves.push(std::mem::take(&mut current));
            free = budget;
            // The first key of a page is stored without a shared prefix.
            let right = key.iter().rev().take_while(|b| **b == 0).count();
            current.push((*rec, key.clone(), 0, right));
            free -= ENTRY_BYTES as usize + (key_len - right);
            prev = Some((key, right));
        } else {
            current.push((*rec, key.clone(), left, right));
            free -= need;
            prev = Some((key, right));
        }
    }
    leaves.push(current);
    leaves
}

fn common_prefix(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

fn leaf_page(
    page_size: usize,
    key_len: usize,
    flags: u16,
    prev: u32,
    next: u32,
    entries: &[LeafEntry],
) -> Vec<u8> {
    let mut p = vec![0u8; page_size];
    p[0..2].copy_from_slice(&flags.to_le_bytes());
    p[2..4].copy_from_slice(&(entries.len() as u16).to_le_bytes());
    p[4..8].copy_from_slice(&prev.to_le_bytes());
    p[8..12].copy_from_slice(&next.to_le_bytes());
    p[14..18].copy_from_slice(&u32::MAX.to_le_bytes());
    p[18..20].copy_from_slice(&u16::MAX.to_le_bytes());
    p[20..22].copy_from_slice(&u16::MAX.to_le_bytes());
    p[22..24].copy_from_slice(&REC_BITS.to_le_bytes());
    p[24..26].copy_from_slice(&LEFT_BITS.to_le_bytes());
    p[26..28].copy_from_slice(&RIGHT_BITS.to_le_bytes());
    p[28..30].copy_from_slice(&ENTRY_BYTES.to_le_bytes());
    let mut end = page_size;
    for (k, (rec, key, left, right)) in entries.iter().enumerate() {
        let v = (*rec as u64)
            | ((*left as u64) << REC_BITS)
            | ((*right as u64) << (REC_BITS + LEFT_BITS));
        let at = LEAF_HEADER + k * ENTRY_BYTES as usize;
        p[at..at + 8].copy_from_slice(&v.to_le_bytes());
        let stored = &key[*left..key_len - right];
        end -= stored.len();
        p[end..end + stored.len()].copy_from_slice(stored);
    }
    let free = end - (LEAF_HEADER + entries.len() * ENTRY_BYTES as usize);
    p[12..14].copy_from_slice(&(free as u16).to_le_bytes());
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_ordinary_text_keeps_the_delimiters_without_admitting_empty_filenames() {
        for collation in [Collation::Posix, Collation::Russian, Collation::English] {
            assert_eq!(collation_text_key(collation, "").unwrap(), [0x01, 0x00]);
            assert!(config_key(collation, "", 0).is_err());
            assert!(legacy_config_key(collation, "").is_err());
        }
    }

    #[test]
    fn measured_colon_is_limited_to_ordinary_text_in_measured_locales() {
        for locale in [Collation::Russian, Collation::English] {
            assert_eq!(
                collation_text_key(locale, "main:head").unwrap(),
                [
                    0x3f, 0x27, 0x37, 0x41, 0x08, 0x5b, 0x35, 0x2f, 0x27, 0x2d, 1, 13, 0
                ]
            );
            assert!(collation_text_key(locale, "main;head").is_err());
            assert!(config_key(locale, "main:head", 0).is_err());
        }
        assert!(collation_text_key(Collation::Posix, "main:head").is_err());
    }

    #[test]
    fn russian_braces_preserve_complete_index_key() {
        // Both retained exact-build status-200 File captures contain a
        // braced GUID name in FILES. The independently measured leading and
        // trailing weights are 0A B7 and 0A B9, at secondary strength.
        // Use a synthetic identity; no captured application identity enters
        // the fixture. The remaining key bytes follow the existing measured
        // Latin/digit/hyphen and common-secondary encodings.
        let name = "{01234567-89AB-CDEF-0123-456789ABCDEF}";
        let mut expected = vec![
            0x0a, 0xb7, 0x12, 0x14, 0x16, 0x18, 0x1a, 0x1c, 0x1e, 0x20, 0x06, 0x10, 0x22, 0x24,
            0x27, 0x29, 0x06, 0x10, 0x2b, 0x2d, 0x2f, 0x31, 0x06, 0x10, 0x12, 0x14, 0x16, 0x18,
            0x06, 0x10, 0x1a, 0x1c, 0x1e, 0x20, 0x22, 0x24, 0x27, 0x29, 0x2b, 0x2d, 0x2f, 0x31,
            0x0a, 0xb9, 0x01, 0x2a, 0x00, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];
        expected.resize(CONFIG_KEY_LEN, 0);
        assert_eq!(config_key(Collation::Russian, name, 0).unwrap(), expected);
        assert_eq!(
            config_key(Collation::Russian, &name.to_ascii_lowercase(), 0).unwrap(),
            expected
        );
        assert_eq!(config_key(Collation::English, name, 0).unwrap(), expected);
        assert!(config_key(Collation::English, "unrepresented@", 0).is_err());
        assert!(config_key(Collation::Posix, name, 0).is_err());
        assert!(config_key(Collation::Russian, "unrepresented@", 0).is_err());
    }

    #[test]
    fn complete_keys_of_native_extension_images_match() {
        use std::{fs, io::Read, path::Path};
        let root = crate::test_scratch::TestScratch::adopt(std::env::temp_dir().join(format!(
            "ibcmd-file-native-extension-keys-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        )));
        fs::create_dir_all(&*root).unwrap();
        for case in ["applied", "staged", "mixed"] {
            let packed = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
                "../../tests/fixtures/file-infobase/extensions-8327/{case}.1CD.gz"
            ));
            let mut bytes = Vec::new();
            flate2::read::GzDecoder::new(fs::File::open(packed).unwrap())
                .read_to_end(&mut bytes)
                .unwrap();
            let file = root.join(format!("{case}.1CD"));
            fs::write(&file, bytes).unwrap();
            let mut db = crate::FileDb::open(&file).unwrap();
            let collation = db.collation().unwrap();
            let mut before_rows = std::collections::BTreeMap::new();
            let mut before_keys = std::collections::BTreeMap::new();
            for table in crate::CONFIG_TABLES {
                let rows = db.config_rows(table).unwrap();
                let mut expected = rows
                    .iter()
                    .map(|row| config_key(collation, &row.file_name, row.part_no).unwrap())
                    .collect::<Vec<_>>();
                expected.sort();
                let actual = db
                    .index_entries(table)
                    .unwrap()
                    .into_iter()
                    .map(|(_, key)| key)
                    .collect::<Vec<_>>();
                assert_eq!(expected, actual, "{case}/{table}");
                before_rows.insert(table, rows);
                before_keys.insert(table, actual);
            }
            drop(db);
            let bytes_before = fs::read(&file).unwrap();
            let session = crate::open_for_write(&file).unwrap();
            let target = if case == "applied" {
                "FILES"
            } else {
                "CONFIGCASSAVE"
            };
            session.replace(target, &before_rows[target]).unwrap();
            assert_eq!(fs::read(crate::backup_file(&file)).unwrap(), bytes_before);
            let mut after = crate::FileDb::open(&file).unwrap();
            for table in crate::CONFIG_TABLES {
                assert_eq!(
                    after.config_rows(table).unwrap(),
                    before_rows[table],
                    "{case}/{table}"
                );
                let keys = after
                    .index_entries(table)
                    .unwrap()
                    .into_iter()
                    .map(|(_, key)| key)
                    .collect::<Vec<_>>();
                assert_eq!(keys, before_keys[table], "rewritten {case}/{table}");
            }
        }
    }

    #[test]
    fn secondary_runs_cover_filename_capacity_without_key_truncation() {
        for collation in [Collation::Russian, Collation::Posix] {
            for (length, secondary) in [
                (1, &[0x05][..]),
                (43, &[0x2f]),
                (44, &[0x30]),
                (63, &[0x43]),
                (64, &[0x44]),
                (65, &[0x45, 0x05]),
                (76, &[0x45, 0x10]),
                (128, &[0x45, 0x44]),
            ] {
                let key = config_key(collation, &"A".repeat(length), u32::MAX).unwrap();
                let start = key.iter().position(|byte| *byte == 1).unwrap() + 1;
                assert_eq!(
                    &key[start..start + secondary.len()],
                    secondary,
                    "{collation:?}/{length}"
                );
                assert_eq!(key[start + secondary.len()], 0);
                assert_eq!(key.len(), CONFIG_KEY_LEN);
            }
            assert!(config_key(collation, "", 0).is_err());
            assert!(config_key(collation, &"a".repeat(129), 0).is_err());
            assert!(config_key(collation, "unrepresented@", 0).is_err());
        }
        let error = config_key(Collation::Posix, &"_".repeat(128), 0).unwrap_err();
        assert!(error.to_string().contains("физическом размере"));
    }

    #[test]
    fn keys_of_native_rows_match_the_measured_encoding() {
        // Key heads copied from native 8.5.1.1150 PARAMS/CONFIG indexes.
        let k = config_key(Collation::Posix, "DBNames", 0).unwrap();
        assert_eq!(
            &k[..22],
            &[
                0x28, 0x28, 0x28, 0x26, 0x28, 0x32, 0x28, 0x3f, 0x0a, 0x28, 0x3f, 0x16, 0x28, 0x3f,
                0x0e, 0x28, 0x3f, 0x1c, 0x01, 0x0b, 0x00, 0x10
            ]
        );
        let k = config_key(
            Collation::Posix,
            "0012c33d-4e24-47a2-887e-6164d9a5076f.0",
            1,
        )
        .unwrap();
        let tail_at = k.iter().position(|b| *b == 0x01).unwrap();
        assert_eq!(
            &k[tail_at..tail_at + 9],
            &[0x01, 0x2a, 0x00, 0x10, 0, 0, 0, 0, 0x10]
        );
        assert_eq!(k.len(), CONFIG_KEY_LEN);
    }

    #[test]
    fn key_order_is_code_point_order() {
        let names = [
            "0b6",
            "5927",
            "DBNames",
            "DBNamesVersion-DBNames",
            "a07b",
            "ibparams.inf",
            "log.inf",
        ];
        let keys: Vec<Vec<u8>> = names
            .iter()
            .map(|n| config_key(Collation::Posix, n, 0).unwrap())
            .collect();
        assert!(keys.windows(2).all(|w| w[0] < w[1]));
        assert!(
            config_key(Collation::Posix, "a", 0).unwrap()
                < config_key(Collation::Posix, "a", 1).unwrap()
        );
    }

    #[test]
    fn russian_keys_match_native_ru_ru_keys() {
        // Key heads from a native 8.5.1.1150 infobase created with --locale=ru_RU.
        let k = config_key(
            Collation::Russian,
            "0012c33d-4e24-47a2-887e-6164d9a5076f.0",
            0,
        )
        .unwrap();
        let head: Vec<u8> = vec![
            0x12, 0x12, 0x14, 0x16, 0x2b, 0x18, 0x18, 0x2d, 0x06, 0x10, 0x1a, 0x2f, 0x16, 0x1a,
            0x06, 0x10,
        ];
        assert_eq!(&k[..16], head.as_slice());
        let k = config_key(Collation::Russian, "CAS_GC_Info", 0).unwrap();
        assert_eq!(
            &k[..19],
            &[
                0x2b, 0x27, 0x4b, 0x06, 0x0c, 0x33, 0x2b, 0x06, 0x0c, 0x37, 0x41, 0x31, 0x43, 0x01,
                0x0f, 0x00, 0x10, 0, 0
            ]
        );
        let k = config_key(Collation::Russian, "extd_props_cached/gc.mrk", 0).unwrap();
        assert!(k.windows(4).any(|w| w == [0x0b, 0x67, 0x33, 0x2b]));
        // No case at secondary strength.
        assert_eq!(
            config_key(Collation::Russian, "DBNames", 0).unwrap(),
            config_key(Collation::Russian, "dbnames", 0).unwrap()
        );
        assert_eq!(Collation::for_locale("ru_RU"), Some(Collation::Russian));
        assert_eq!(Collation::for_locale("de_DE"), None);
    }

    #[test]
    fn unverified_names_are_refused() {
        assert!(config_key(Collation::Posix, "с кириллицей", 0).is_err());
        assert!(config_key(Collation::Posix, "with space", 0).is_err());
        assert!(config_key(Collation::Posix, &"x".repeat(129), 0).is_err());
        assert!(config_key(Collation::Posix, "", 0).is_err());
    }

    fn empty_index(page_size: usize) -> Vec<u8> {
        let mut obj = vec![0u8; 3 * page_size];
        obj[4..8].copy_from_slice(&1u32.to_le_bytes());
        let d = page_size;
        obj[d..d + 4].copy_from_slice(&2u32.to_le_bytes());
        obj[d + 4..d + 6].copy_from_slice(&(CONFIG_KEY_LEN as u16).to_le_bytes());
        obj[d + 6..d + 8].copy_from_slice(&0x80u16.to_le_bytes());
        let leaf = leaf_page(page_size, CONFIG_KEY_LEN, 3, NONE, NONE, &[]);
        obj[2 * page_size..3 * page_size].copy_from_slice(&leaf);
        obj
    }

    #[test]
    fn rebuilt_trees_read_back_in_order() {
        let ps = 8192;
        for n in [0usize, 1, 50, 3000] {
            let entries: Vec<(u32, Vec<u8>)> = (0..n)
                .map(|i| {
                    (
                        i as u32 + 1,
                        config_key(
                            Collation::Posix,
                            &format!("{:08x}-row.{}", i * 7919 % 100_003, i % 3),
                            0,
                        )
                        .unwrap(),
                    )
                })
                .collect();
            let obj = rebuild(&empty_index(ps), ps, entries.clone()).unwrap();
            let mut expected = entries;
            expected.sort_by(|a, b| a.1.cmp(&b.1));
            assert_eq!(read_entries(&obj, ps).unwrap(), expected, "n = {n}");
            assert!(obj.len() >= 3 * ps);
        }
    }

    #[test]
    fn parts_of_one_row_share_only_the_significant_prefix() {
        // Native leaves store part 1 after part 0 with left = 93 (the end of
        // part 0's significant bytes), not the 97 bytes the two keys share.
        let name = "a2782760-dd4c-44d2-a785-814d6f610455.0";
        let entries = vec![
            (1, config_key(Collation::Posix, name, 0).unwrap()),
            (2, config_key(Collation::Posix, name, 1).unwrap()),
        ];
        let obj = rebuild(&empty_index(8192), 8192, entries.clone()).unwrap();
        let leaf = &obj[2 * 8192..3 * 8192];
        let v = u64::from_le_bytes(leaf[LEAF_HEADER + 8..LEAF_HEADER + 16].try_into().unwrap());
        let left = ((v >> 32) & 0xFFFF) as usize;
        let p0_right = entries[0].1.iter().rev().take_while(|b| **b == 0).count();
        assert_eq!(left, CONFIG_KEY_LEN - p0_right);
        assert_eq!(read_entries(&obj, 8192).unwrap(), entries);
    }

    #[test]
    fn duplicate_keys_are_refused() {
        let k = config_key(Collation::Posix, "root", 0).unwrap();
        assert!(rebuild(&empty_index(8192), 8192, vec![(1, k.clone()), (2, k)]).is_err());
    }
}
