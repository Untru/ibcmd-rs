//! Prepare sparse edits against a stable table image. Ordinary append
//! mutations check unique keys before creating a work file. Streaming
//! writes plan each batch against the previous batch on the private copy.

use super::{blob, canonical_cell, decode, encode, index, index_width, key, layout, refused};
use crate::{
    Cell, Collation, FieldKind, Result, Row, Table,
    error::corrupt,
    object::{Object, patch::Patch},
    pager::Pager,
};
use std::collections::BTreeSet;

pub(crate) struct Plan {
    pub(crate) rows_before: usize,
    patches: Vec<Patch>,
    numbers: Vec<u32>,
    record_head: u32,
    blob_head: Option<u32>,
    index_head: u32,
    planned_bytes: u64,
}

fn check_head(pager: &mut Pager<'_>, object: &Object, offset: u64, expected: u32) -> Result<()> {
    let mut link = [0; 4];
    object.read_at(pager, offset, &mut link)?;
    let actual = u32::from_le_bytes(link);
    if actual != expected {
        return Err(corrupt(format!(
            "object header {}: free head {actual}, expected {expected}",
            object.header_page
        )));
    }
    Ok(())
}

impl Plan {
    pub(crate) fn apply(&mut self, pager: &mut Pager<'_>) -> Result<BTreeSet<u32>> {
        let mut written = BTreeSet::new();
        for patch in self.patches.drain(..) {
            patch.apply(pager, &mut written)?;
        }
        pager.flush_header()?;
        Ok(written)
    }

    // Reopen the synced copy and derive keys from the stored scalar values.
    // Free slots can put successive rows anywhere in the record object.
    pub(crate) fn verify(
        &self,
        pager: &mut Pager<'_>,
        table: &Table,
        rows: &[Row],
        collation: Collation,
    ) -> Result<()> {
        pager.with_object_credit(self.planned_bytes, |pager| {
            self.verify_rows(pager, table, rows, collation)
        })
    }

    fn verify_rows(
        &self,
        pager: &mut Pager<'_>,
        table: &Table,
        rows: &[Row],
        collation: Collation,
    ) -> Result<()> {
        let records = Object::open(pager, table.records_page)?;
        check_head(pager, &records, 1, self.record_head)?;
        let size = table.record_size();
        if self.numbers.len() != rows.len() || !records.len.is_multiple_of(size as u64) {
            return Err(corrupt("invalid appended record count or length"));
        }
        pager.materialize_object(size as u64)?;
        let mut record = vec![0; size];
        let offsets = layout(table);
        let mut trees = empty_trees(table)?;
        let mut blobs = None;
        for (&number, requested) in self.numbers.iter().zip(rows) {
            // input_blocks already charged each requested row.
            pager.check_read()?;
            records.read_at(pager, u64::from(number) * size as u64, &mut record)?;
            if number == 0
                || number == self.record_head
                || record[0] != 0
                || requested.len() != table.fields.len()
            {
                return Err(corrupt("invalid appended record"));
            }
            let mut indexed = Vec::with_capacity(requested.len());
            for ((field, cell), &(at, width)) in table.fields.iter().zip(requested).zip(&offsets) {
                let bytes = &record[at..at + width];
                if matches!(field.kind, FieldKind::Image | FieldKind::Text) && cell != &Cell::Null {
                    if field.nullable && bytes[0] != 1 {
                        return Err(corrupt("invalid appended blob flag"));
                    }
                    let reference = &bytes[usize::from(field.nullable)..];
                    let reader = match blobs {
                        Some(ref mut reader) => reader,
                        None => {
                            blobs.insert(BlobReader::open(pager, table.blob_page, self.blob_head)?)
                        }
                    };
                    match (field.kind, cell) {
                        (FieldKind::Image, Cell::Binary(value)) => {
                            reader.check(pager, reference, value.iter().copied())?;
                        }
                        (FieldKind::Text, Cell::String(value)) => {
                            reader.check(
                                pager,
                                reference,
                                value.encode_utf16().flat_map(u16::to_le_bytes),
                            )?;
                        }
                        _ => return Err(corrupt("invalid appended blob value")),
                    }
                    indexed.push(Cell::Null);
                } else {
                    let actual = decode(field, bytes, |_, _| {
                        Err(corrupt("unexpected blob in appended scalar"))
                    })?;
                    if actual != canonical_cell(cell, field)? {
                        return Err(corrupt("appended record differs from request"));
                    }
                    indexed.push(actual);
                }
            }
            for (tree, definition) in trees.iter_mut().zip(&table.indexes) {
                tree.entries
                    .push((number, key(table, definition, &indexed, collation)?));
            }
        }
        if !trees.is_empty() {
            index::append::verify(pager, table.index_page, trees, self.index_head)?;
        }
        Ok(())
    }
}

// Compare a newly written chain one page at a time. Even a full final
// block must terminate the chain, and an empty value has no first block.
struct BlobReader {
    object: Object,
    page: Vec<u8>,
    cached: Option<usize>,
    free: u32,
}

impl BlobReader {
    fn open(pager: &mut Pager<'_>, header: u32, head: Option<u32>) -> Result<Self> {
        let object = Object::open(pager, header)?;
        if let Some(expected) = head {
            check_head(pager, &object, 0, expected)?;
        }
        let ps = pager.page_size();
        pager.materialize_object(ps as u64)?;
        Ok(Self {
            object,
            page: vec![0; ps],
            cached: None,
            free: head.unwrap_or(0),
        })
    }

    fn check(
        &mut self,
        pager: &mut Pager<'_>,
        reference: &[u8],
        mut expected: impl Iterator<Item = u8>,
    ) -> Result<()> {
        let mut slot = u32::from_le_bytes(reference[..4].try_into().unwrap());
        let mut left = u32::from_le_bytes(reference[4..].try_into().unwrap()) as usize;
        let ps = self.page.len() as u64;
        while left != 0 {
            let at = u64::from(slot) * blob::BLOCK as u64;
            if slot != 0 && slot == self.free {
                return Err(corrupt("appended blob block is the free list head"));
            }
            if slot == 0 || at + blob::BLOCK as u64 > self.object.len {
                return Err(corrupt("appended blob block outside object"));
            }
            let index = (at / ps) as usize;
            if self.cached != Some(index) {
                pager.read_page_into(self.object.pages[index], &mut self.page)?;
                self.cached = Some(index);
            }
            let offset = (at % ps) as usize;
            let bytes = &self.page[offset..offset + blob::BLOCK];
            let take = left.min(blob::DATA);
            if usize::from(u16::from_le_bytes([bytes[4], bytes[5]])) != take
                || !bytes[6..6 + take]
                    .iter()
                    .copied()
                    .eq(expected.by_ref().take(take))
            {
                return Err(corrupt("appended blob differs from request"));
            }
            left -= take;
            slot = u32::from_le_bytes(bytes[..4].try_into().unwrap());
        }
        if slot != 0 || expected.next().is_some() {
            return Err(corrupt("appended blob length or terminator differs"));
        }
        Ok(())
    }
}

// Record zero and blob block zero head singly linked free lists. Read
// only the free units, keeping one page cached for consecutive links.
struct Slots {
    patch: Patch,
    size: u64,
    free: Vec<u32>,
    free_count: usize,
    end: u32,
    head_offset: u64,
    old_head: u32,
}

impl Slots {
    fn open(
        pager: &mut Pager<'_>,
        header: u32,
        record_size: Option<usize>,
        needed: usize,
    ) -> Result<Self> {
        let mut patch = Patch::open(pager, header)?;
        let size = record_size.unwrap_or(blob::BLOCK) as u64;
        if !patch.object.len.is_multiple_of(size) {
            return Err(corrupt("partial record or blob block"));
        }
        let end = u32::try_from(patch.object.len / size)
            .map_err(|_| refused("object slot count exceeds native width"))?;
        let head_offset = usize::from(record_size.is_some());
        let mut free = Vec::new();
        let mut free_count = 0usize;
        if end == 0 {
            let mut zero = vec![0; size as usize];
            zero[0] = head_offset as u8;
            patch.put(pager, 0, &zero)?;
        } else {
            let ps = pager.page_size();
            let mut cache = vec![0; ps];
            let mut cached = None;
            let mut slot = 0u32;
            // Keep a checkpoint at powers of two so short cycles in a
            // large object fail without traversing its entire capacity.
            let mut checkpoint = 0;
            loop {
                let at = u64::from(slot) * size;
                let page = (at / ps as u64) as usize;
                let offset = (at % ps as u64) as usize;
                let mut link = [0; 6];
                let n = if record_size.is_some() { 5 } else { 6 };
                if offset + n <= ps {
                    if cached != Some(page) {
                        pager.read_page_into(patch.object.pages[page], &mut cache)?;
                        cached = Some(page);
                    }
                    link[..n].copy_from_slice(&cache[offset..offset + n]);
                } else {
                    patch.object.read_at(pager, at, &mut link[..n])?;
                }
                if record_size.is_some() {
                    if link[0] != 1 {
                        return Err(corrupt("live record on free list"));
                    }
                } else if link[4..] != [0, 0] {
                    return Err(corrupt("unknown free blob block layout"));
                }
                slot = u32::from_le_bytes(link[head_offset..head_offset + 4].try_into().unwrap());
                if slot == 0 {
                    break;
                }
                free_count += 1;
                if slot >= end || free_count >= end as usize || slot == checkpoint {
                    return Err(corrupt("invalid or cyclic object free list"));
                }
                if free_count.is_power_of_two() {
                    checkpoint = slot;
                }
                // Validate the chain to its end, but only retain the
                // prefix being consumed and its successor.
                if free.len() <= needed {
                    pager.materialize_object(4)?;
                    free.push(slot);
                }
            }
        }
        free.reverse();
        Ok(Self {
            patch,
            size,
            old_head: free.last().copied().unwrap_or(0),
            free,
            free_count,
            end: end.max(1),
            head_offset: head_offset as u64,
        })
    }

    fn take(&mut self) -> Result<u32> {
        if let Some(slot) = self.free.pop() {
            return Ok(slot);
        }
        let slot = self.end;
        self.end = slot
            .checked_add(1)
            .ok_or_else(|| refused("object slot overflow"))?;
        Ok(slot)
    }

    fn put(&mut self, pager: &mut Pager<'_>, slot: u32, bytes: &[u8]) -> Result<()> {
        self.patch.put(pager, u64::from(slot) * self.size, bytes)
    }

    fn finish(mut self, pager: &mut Pager<'_>) -> Result<(Patch, u32)> {
        let head = self.free.last().copied().unwrap_or(0);
        if head != self.old_head {
            self.patch
                .put(pager, self.head_offset, &head.to_le_bytes())?;
        }
        Ok((self.patch, head))
    }

    fn value(&mut self, pager: &mut Pager<'_>, bytes: &[u8], reference: &mut [u8]) -> Result<()> {
        let len = u32::try_from(bytes.len()).map_err(|_| refused("blob exceeds native length"))?;
        let mut slot = self.take()?;
        reference[..4].copy_from_slice(&slot.to_le_bytes());
        reference[4..].copy_from_slice(&len.to_le_bytes());
        let count = bytes.len().div_ceil(blob::DATA);
        for (i, chunk) in bytes.chunks(blob::DATA).enumerate() {
            let next = if i + 1 == count { 0 } else { self.take()? };
            let mut block = [0; blob::BLOCK];
            block[..4].copy_from_slice(&next.to_le_bytes());
            block[4..6].copy_from_slice(&(chunk.len() as u16).to_le_bytes());
            block[6..6 + chunk.len()].copy_from_slice(chunk);
            self.put(pager, slot, &block)?;
            slot = next;
        }
        Ok(())
    }
}

fn input_blocks(pager: &mut Pager<'_>, table: &Table, rows: &[Row]) -> Result<usize> {
    let mut blocks = 0usize;
    for row in rows {
        if row.len() != table.fields.len() {
            return Err(refused("record width differs from fields"));
        }
        let mut bytes = 0u64;
        for (field, cell) in table.fields.iter().zip(row) {
            let len = match (field.kind, cell) {
                (FieldKind::Image, Cell::Binary(value)) => value.len(),
                (FieldKind::Text, Cell::String(value)) => value
                    .encode_utf16()
                    .count()
                    .checked_mul(2)
                    .ok_or_else(|| refused("text length overflow"))?,
                _ => continue,
            };
            let len = u32::try_from(len).map_err(|_| refused("blob exceeds native length"))?;
            bytes = bytes
                .checked_add(u64::from(len))
                .ok_or_else(|| refused("row length overflow"))?;
            blocks = blocks
                .checked_add((len as usize).div_ceil(blob::DATA))
                .ok_or_else(|| refused("blob block count overflow"))?;
        }
        pager.materialize_record(bytes)?;
    }
    Ok(blocks)
}

fn empty_trees(table: &Table) -> Result<Vec<index::Tree>> {
    table
        .indexes
        .iter()
        .map(|definition| {
            Ok(index::Tree {
                key_len: index_width(table, definition)?,
                unique: definition.unique,
                entries: Vec::new(),
            })
        })
        .collect()
}

pub(crate) fn plan(
    pager: &mut Pager<'_>,
    table: &Table,
    rows: &[Row],
    collation: Collation,
) -> Result<Plan> {
    if rows.is_empty() {
        return Err(refused("empty append batch"));
    }
    let has_blob = table
        .fields
        .iter()
        .any(|field| matches!(field.kind, FieldKind::Image | FieldKind::Text));
    if has_blob != (table.blob_page != 0) || table.indexes.is_empty() != (table.index_page == 0) {
        return Err(corrupt("object list differs from table description"));
    }
    let start = pager.object_bytes();
    let needed = input_blocks(pager, table, rows)?;
    let size = table.record_size();
    pager.materialize_object(size as u64)?;
    let mut records = Slots::open(pager, table.records_page, Some(size), rows.len())?;
    let rows_before = records.end as usize - 1 - records.free_count;
    let mut blobs = (needed != 0)
        .then(|| Slots::open(pager, table.blob_page, None, needed))
        .transpose()?;
    let mut trees = empty_trees(table)?;
    pager.materialize_object(rows.len() as u64 * 4)?;
    let mut numbers = Vec::with_capacity(rows.len());
    let offsets = layout(table);
    let mut record = vec![0; size];
    for row in rows {
        pager.check_read()?;
        let mut indexed = Vec::with_capacity(row.len());
        for ((field, cell), &(at, width)) in table.fields.iter().zip(row).zip(&offsets) {
            let target = &mut record[at..at + width];
            if let Some(value) = encode(field, cell, target)? {
                if !value.is_empty() {
                    let blocks = blobs
                        .as_mut()
                        .ok_or_else(|| corrupt("missing blob object"))?;
                    blocks.value(pager, &value, &mut target[usize::from(field.nullable)..])?;
                }
                // Blob columns have no supported index encoding.
                indexed.push(Cell::Null);
            } else {
                // Use the same canonical scalar value the verifier reads,
                // including fixed string padding and decimal normalization.
                indexed.push(decode(field, target, |_, _| {
                    Err(corrupt("unexpected blob in scalar index input"))
                })?);
            }
        }
        let number = records.take()?;
        numbers.push(number);
        records.put(pager, number, &record)?;
        for (tree, definition) in trees.iter_mut().zip(&table.indexes) {
            tree.entries
                .push((number, key(table, definition, &indexed, collation)?));
        }
    }
    let (patch, record_head) = records.finish(pager)?;
    let mut patches = vec![patch];
    let blob_head = if let Some(blobs) = blobs {
        let (patch, head) = blobs.finish(pager)?;
        patches.push(patch);
        Some(head)
    } else {
        None
    };
    let mut index_head = 0;
    if !trees.is_empty() {
        let (patch, head) = index::append::plan(pager, table.index_page, trees)?;
        patches.push(patch);
        index_head = head;
    }
    Ok(Plan {
        rows_before,
        patches,
        numbers,
        record_head,
        blob_head,
        index_head,
        planned_bytes: pager.object_bytes() - start,
    })
}
