//! A unique binary key index over fixed records. Keep the page map of the
//! image object open across lookups, without reading the entire image.
use std::collections::{BTreeMap, BTreeSet};

use super::{decode, index_width, layout, record_binary_bytes, validate_table};
use crate::error::corrupt;
use crate::object::Object;
use crate::pager::Pager;
use crate::{Cell, FieldKind, Result, Table, blob, index};

pub(crate) struct Images<'a> {
    table: &'a Table,
    offsets: Vec<(usize, usize)>,
    records: BTreeMap<Vec<u8>, &'a [u8]>,
    blobs: Object,
}

impl<'a> Images<'a> {
    pub(crate) fn open(
        pager: &mut Pager<'_>,
        table: &'a Table,
        records: &'a [u8],
        key: &str,
        image: &str,
    ) -> Result<Self> {
        validate_table(table)?;
        let offsets = layout(table);
        let column = |name: &str, kind, nullable| {
            table
                .fields
                .iter()
                .position(|f| f.name == name && f.kind == kind && f.nullable == nullable)
                .ok_or_else(|| corrupt(format!("{}: invalid {name} column", table.name)))
        };
        let key_column = column(key, FieldKind::Binary, false)?;
        let image_column = column(image, FieldKind::Image, true)?;
        let (slot, definition) = table
            .indexes
            .iter()
            .enumerate()
            .find(|(_, ix)| ix.unique && matches!(ix.fields.as_slice(), [f] if f.name == key))
            .ok_or_else(|| corrupt(format!("{}: missing unique {key} index", table.name)))?;
        let size = table.record_size();
        if !records.len().is_multiple_of(size) || records.first() != Some(&1) {
            return Err(corrupt("invalid image table records"));
        }
        let mut live = 0;
        for (number, record) in records.chunks_exact(size).enumerate().skip(1) {
            pager.check_read()?;
            match record[0] {
                1 => continue,
                0 => live += 1,
                _ => return Err(corrupt("invalid image record flag")),
            }
            if record[offsets[image_column].0] != 1 {
                return Err(corrupt(format!(
                    "{} row {number}: NULL or invalid {image}",
                    table.name
                )));
            }
        }

        let index = Object::open(pager, table.index_page)?.read_all(pager)?;
        let entries = index::read_index_checked(
            &index,
            pager.page_size(),
            slot,
            Some(index::IndexExpectation {
                key_len: index_width(table, definition)?,
                pages: &mut BTreeSet::from([0]),
            }),
            &mut |len| pager.materialize_object(len as u64),
        )?;
        if entries.len() != live {
            return Err(corrupt(format!("{}: incomplete {key} index", table.name)));
        }
        let (at, len) = offsets[key_column];
        let mut by_key = BTreeMap::new();
        for (number, value) in entries {
            let record = (number as usize)
                .checked_mul(size)
                .and_then(|start| records.get(start..))
                .and_then(|tail| tail.get(..size))
                .ok_or_else(|| corrupt("image record outside table"))?;
            if record[0] != 0
                || record[at..at + len] != value[..]
                || by_key.insert(value, record).is_some()
            {
                return Err(corrupt(format!(
                    "{} row {number}: duplicate or incorrect {key} index entry",
                    table.name
                )));
            }
        }
        Ok(Self {
            table,
            offsets,
            records: by_key,
            blobs: Object::open(pager, table.blob_page)?,
        })
    }

    pub(crate) fn read(
        &self,
        pager: &mut Pager<'_>,
        key: &[u8],
    ) -> Result<BTreeMap<&'a str, Cell>> {
        let record = self
            .records
            .get(key)
            .ok_or_else(|| corrupt("missing OID"))?;
        let bytes = record_binary_bytes(self.table, &self.offsets, record)?;
        pager.materialize_record(bytes)?;
        let mut row = BTreeMap::new();
        for (field, &(at, len)) in self.table.fields.iter().zip(&self.offsets) {
            let cell = decode(field, &record[at..at + len], |start, size| {
                blob::read_object_chain(&self.blobs, pager, start, size)
            })?;
            row.insert(field.name.as_str(), cell);
        }
        Ok(row)
    }
}
