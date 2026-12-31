//! The fixed records and both index streams fit independently of the image
//! size. Follow DATA only for an object that the new generation will use.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

use flate2::write::ZlibEncoder;
use flate2::{Compression, Decompress, FlushDecompress, Status};
use sha1::{Digest, Sha1};

use super::{Oid, packed_limit, unpacked_limit};
use crate::error::corrupt;
use crate::object::Object;
use crate::pager::Pager;
use crate::record::unpack_decimal;
use crate::{Cell, Collation, Result, Row, Table, blob, general};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Commit = 1,
    Tree = 2,
    Blob = 3,
}

impl Kind {
    fn header(self, len: usize) -> String {
        let name = match self {
            Self::Commit => "commit",
            Self::Tree => "tree",
            Self::Blob => "blob",
        };
        format!("{name} {len}\0")
    }
}

struct Image {
    kind: Kind,
    unpacked: usize,
    packed: usize,
    start: u32,
}

pub(super) struct Inventory {
    images: BTreeMap<Oid, Image>,
    data: Object,
}

impl Inventory {
    pub(super) fn open(pager: &mut Pager<'_>, table: &Table, collation: Collation) -> Result<Self> {
        let records = Object::open(pager, table.records_page)?.read_all(pager)?;
        let size = table.record_size();
        if !records.len().is_multiple_of(size) || records.first() != Some(&1) {
            return Err(corrupt("invalid object records"));
        }
        let offsets: [(usize, usize); 5] = general::layout(table)
            .try_into()
            .map_err(|_| corrupt("invalid object record layout"))?;
        let mut images = BTreeMap::new();
        let mut keys = Vec::new();
        for (n, record) in records.chunks_exact(size).enumerate().skip(1) {
            pager.check_read()?;
            match record[0] {
                1 => continue,
                0 => pager.materialize_record(0)?,
                _ => return Err(corrupt("invalid object record flag")),
            }
            // The complete field and index order was checked before staging.
            let [id, kind, unpacked, packed, data] = offsets.map(|(at, len)| &record[at..at + len]);
            let id = super::oid(id)?;
            let kind = match unpack_decimal(kind, 1)? {
                1 => Kind::Commit,
                2 => Kind::Tree,
                3 => Kind::Blob,
                _ => return Err(corrupt("invalid object TYPE")),
            };
            let length = |bytes: &[u8]| {
                if bytes.last().is_none_or(|b| b & 15 != 0) {
                    return Err(corrupt("invalid object length padding"));
                }
                usize::try_from(unpack_decimal(bytes, 20)?)
                    .map_err(|_| corrupt("object length overflow"))
            };
            let unpacked = length(unpacked)?;
            let packed = length(packed)?;
            let Some(reference) = data.strip_prefix(&[1]) else {
                return Err(corrupt("NULL or invalid object DATA"));
            };
            let start = u32::from_le_bytes(reference[..4].try_into().unwrap());
            let len = u32::from_le_bytes(reference[4..].try_into().unwrap());
            if start == 0 || packed == 0 || packed != len as usize {
                return Err(corrupt("object DATA differs from PACKED"));
            }
            let image = Image {
                kind,
                unpacked,
                packed,
                start,
            };
            if images.insert(id, image).is_some() {
                return Err(corrupt("duplicate object OID"));
            }
            keys.push((
                u32::try_from(n).map_err(|_| corrupt("object record number overflow"))?,
                vec![
                    Cell::Binary(id.to_vec()),
                    Cell::Number((kind as u8).to_string()),
                ],
            ));
        }
        general::verify_numbered(pager, table, collation, &keys)?;
        Ok(Self {
            images,
            data: Object::open(pager, table.blob_page)?,
        })
    }

    fn body(&self, pager: &mut Pager<'_>, id: &Oid, kind: Kind) -> Result<Vec<u8>> {
        let image = self
            .images
            .get(id)
            .ok_or_else(|| corrupt("missing object OID"))?;
        if image.kind != kind {
            return Err(corrupt("incorrect object TYPE"));
        }
        packed_limit(image.packed)?;
        unpacked_limit(image.unpacked)?;
        pager.materialize_record(image.packed as u64)?;
        let packed = blob::read_object_chain(&self.data, pager, image.start, image.packed as u64)?;
        let header = kind.header(image.unpacked);
        let size = header.len() + image.unpacked;
        pager.materialize_object((size + 1) as u64)?;
        let mut raw = vec![0; size + 1];
        let mut decoder = Decompress::new(true);
        let status = decoder
            .decompress(&packed, &mut raw, FlushDecompress::Finish)
            .map_err(|_| corrupt("invalid zlib object"))?;
        raw.truncate(size);
        if status != Status::StreamEnd
            || decoder.total_in() != packed.len() as u64
            || decoder.total_out() != size as u64
            || !raw.starts_with(header.as_bytes())
            || Sha1::digest(&raw)[..] != id[..]
        {
            return Err(corrupt("invalid stored object header, length or SHA-1"));
        }
        raw.drain(..header.len());
        Ok(raw)
    }
}

// Flush before adding a value that would overflow the batch. A single
// larger value is staged alone. Bound row overhead for tiny blobs too.
const BATCH_BYTES: usize = 8 * 1024 * 1024;
const BATCH_ROWS: usize = 2048;

pub(super) struct Store<'a, 'p> {
    pager: &'a mut Pager<'p>,
    table: &'a Table,
    collation: Collation,
    original: Inventory,
    new: BTreeSet<Oid>,
    pages: BTreeSet<u32>,
    batch: Vec<Row>,
    bytes: usize,
}

impl<'a, 'p> Store<'a, 'p> {
    pub(super) fn new(
        pager: &'a mut Pager<'p>,
        table: &'a Table,
        collation: Collation,
        original: Inventory,
    ) -> Self {
        Self {
            pager,
            table,
            collation,
            original,
            new: BTreeSet::new(),
            pages: BTreeSet::new(),
            batch: Vec::new(),
            bytes: 0,
        }
    }

    pub(super) fn body(&mut self, id: &Oid, kind: Kind) -> Result<Vec<u8>> {
        self.original.body(self.pager, id, kind)
    }

    pub(super) fn put(&mut self, kind: Kind, body: &[u8]) -> Result<Oid> {
        self.pager.check_read()?;
        unpacked_limit(body.len())?;
        let header = kind.header(body.len());
        let id: Oid = Sha1::new()
            .chain_update(header.as_bytes())
            .chain_update(body)
            .finalize()
            .into();
        if self.original.images.contains_key(&id) {
            if self.body(&id, kind)? != body {
                return Err(corrupt("object OID has different content"));
            }
            return Ok(id);
        }
        if !self.new.insert(id) {
            return Ok(id);
        }
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(header.as_bytes())?;
        encoder.write_all(body)?;
        let packed = encoder.finish()?;
        packed_limit(packed.len())?;
        if self.bytes + packed.len() > BATCH_BYTES || self.batch.len() >= BATCH_ROWS {
            self.flush()?;
        }
        self.bytes += packed.len();
        self.batch.push(vec![
            Cell::Binary(id.to_vec()),
            Cell::Number((kind as u8).to_string()),
            Cell::Number(body.len().to_string()),
            Cell::Number(packed.len().to_string()),
            Cell::Binary(packed),
        ]);
        if self.bytes >= BATCH_BYTES {
            self.flush()?;
        }
        Ok(id)
    }

    fn flush(&mut self) -> Result<()> {
        if !self.batch.is_empty() {
            let plan = general::append::plan(self.pager, self.table, &self.batch, self.collation)?;
            self.batch.clear();
            self.bytes = 0;
            self.pages.extend(plan.apply(self.pager)?);
        }
        Ok(())
    }

    pub(super) fn finish(mut self) -> Result<(usize, BTreeSet<u32>)> {
        self.flush()?;
        if !self.new.is_empty() {
            let after = Inventory::open(self.pager, self.table, self.collation)?;
            if after.images.len() != self.original.images.len() + self.new.len()
                || self.new.iter().any(|id| !after.images.contains_key(id))
            {
                return Err(corrupt("object inventory differs after append"));
            }
        }
        Ok((self.new.len(), self.pages))
    }
}
