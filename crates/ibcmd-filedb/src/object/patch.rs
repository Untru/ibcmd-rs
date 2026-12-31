//! Sparse logical page images, prepared while the original is locked.
//! Physical allocation happens only on the session's private copy.

use super::Object;
use crate::{Result, error::corrupt, pager::Pager};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct Patch {
    pub(crate) object: Object,
    len: u64,
    dirty: BTreeMap<usize, Vec<u8>>,
}

impl Patch {
    pub(crate) fn open(pager: &mut Pager<'_>, header: u32) -> Result<Self> {
        let object = Object::open(pager, header)?;
        // The read-only path follows the length. Before rewriting a
        // header, also rule out unknown allocation metadata past that map.
        let bytes = pager.read_page(header)?;
        let declared = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let used = if object.fat == 0 {
            object.pages.len()
        } else {
            object.tables.len()
        };
        if declared != object.tables.len()
            || bytes[super::HEADER + used * 4..]
                .iter()
                .any(|&byte| byte != 0)
        {
            return Err(corrupt("unknown object allocation header"));
        }
        Ok(Self {
            len: object.len,
            object,
            dirty: BTreeMap::new(),
        })
    }

    /// Preserve both sides of a partial write, including earlier edits to
    /// the same page. Records can straddle pages. New bytes start at zero.
    pub(crate) fn put(&mut self, pager: &mut Pager<'_>, at: u64, bytes: &[u8]) -> Result<()> {
        let end = at
            .checked_add(bytes.len() as u64)
            .ok_or_else(|| corrupt("object offset overflow"))?;
        let ps = pager.page_size();
        let mut done = 0;
        while done < bytes.len() {
            let pos = at + done as u64;
            let index = usize::try_from(pos / ps as u64)
                .map_err(|_| corrupt("object page exceeds address space"))?;
            let offset = (pos % ps as u64) as usize;
            let take = (ps - offset).min(bytes.len() - done);
            let page = match self.dirty.entry(index) {
                std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::btree_map::Entry::Vacant(entry) => {
                    pager.materialize_object(ps as u64)?;
                    let page = match self.object.pages.get(index) {
                        Some(&number) if take < ps => pager.read_page(number)?,
                        _ => vec![0; ps],
                    };
                    entry.insert(page)
                }
            };
            page[offset..offset + take].copy_from_slice(&bytes[done..done + take]);
            done += take;
        }
        self.len = self.len.max(end);
        Ok(())
    }

    pub(crate) fn apply(
        mut self,
        pager: &mut Pager<'_>,
        written: &mut BTreeSet<u32>,
    ) -> Result<()> {
        if self.dirty.is_empty() {
            return Ok(());
        }
        let object = &mut self.object;
        let ps = pager.page_size();
        let need = usize::try_from(self.len.div_ceil(ps as u64))
            .map_err(|_| corrupt("object page count exceeds address space"))?;
        if need.div_ceil(ps / 4) > super::direct_capacity(ps) {
            return Err(crate::Error::Refused("object exceeds FAT capacity".into()));
        }
        // On promotion from direct addressing every FAT page is new.
        let first_table = if need == object.pages.len() {
            object.tables.len()
        } else if object.fat == 0 {
            0
        } else {
            object.pages.len() / (ps / 4)
        };
        while object.pages.len() < need {
            object.pages.push(pager.append_page()?);
        }
        for (&index, bytes) in &self.dirty {
            let number = object.pages[index];
            pager.write_page(number, bytes)?;
            written.insert(number);
        }
        if object.len != self.len {
            object.len = self.len;
            object.length_counter = object.length_counter.wrapping_add(1);
        }
        object.counter = object.counter.wrapping_add(1);
        object.write_header_from(pager, first_table)?;
        written.insert(object.header_page);
        written.extend(object.tables[first_table..].iter().copied());

        // Check the allocation map from disk before following it for readback.
        let actual = Object::open(pager, object.header_page)?;
        if actual.len != object.len
            || actual.counter != object.counter
            || actual.length_counter != object.length_counter
            || actual.fat != object.fat
            || actual.tables != object.tables
            || actual.pages != object.pages
        {
            return Err(corrupt("object allocation differs after append"));
        }
        let mut page = vec![0; ps];
        for (index, expected) in self.dirty {
            pager.read_page_into(actual.pages[index], &mut page)?;
            if page != expected {
                return Err(corrupt("object page differs after append"));
            }
        }
        Ok(())
    }
}
