//! Share canonical headers between a descriptor's index and value readers.
//!
//! Both readers call the same synchronous header codec through different
//! adapters. Only the active reader sees this table. The owner keeps it with
//! the prepared row, so rendering can run on another Rayon worker.

use super::{Brace, MdHeaderRevision, MdObjectHeader};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

type Decoded = (MdHeaderRevision, MdObjectHeader);
type Entries = HashMap<String, (Vec<Brace>, Decoded)>;

/// Indexed headers of one descriptor, including its inline children.
pub struct IndexedHeaders(Arc<Entries>);

enum Reader {
    Index(Entries),
    Render { entries: Arc<Entries>, hits: usize },
}

thread_local! {
    static READER: RefCell<Option<Reader>> = const { RefCell::new(None) };
}

struct Restore(Option<Reader>);

impl Drop for Restore {
    fn drop(&mut self) {
        READER.set(self.0.take());
    }
}

fn scoped<T>(reader: Reader, f: impl FnOnce() -> T) -> (T, Reader) {
    let _restore = Restore(READER.replace(Some(reader)));
    let value = f();
    (value, READER.take().expect("scoped header reader"))
}

impl IndexedHeaders {
    /// Collect validated headers during synchronous name extraction.
    pub fn capture<T>(f: impl FnOnce() -> T) -> (T, Self) {
        let (result, Reader::Index(entries)) = scoped(Reader::Index(Entries::new()), f) else {
            unreachable!()
        };
        (result, Self(Arc::new(entries)))
    }

    /// Reuse exact headers, returning the number of successful lookups.
    /// A changed header with the same UUID must still pass the full codec.
    pub fn reuse<T>(&self, f: impl FnOnce() -> T) -> (T, usize) {
        let reader = Reader::Render {
            entries: self.0.clone(),
            hits: 0,
        };
        let (result, Reader::Render { hits, .. }) = scoped(reader, f) else {
            unreachable!()
        };
        (result, hits)
    }
}

pub(super) fn lookup(uuid: &str, items: &[Brace]) -> Option<Decoded> {
    READER.with_borrow_mut(|reader| {
        let reader = reader.as_mut()?;
        let entries = match &*reader {
            Reader::Index(entries) => entries,
            Reader::Render { entries, .. } => entries.as_ref(),
        };
        let (original, decoded) = entries.get(uuid)?;
        if original != items {
            return None;
        }
        let value = decoded.clone();
        if let Reader::Render { hits, .. } = reader {
            *hits += 1;
        }
        Some(value)
    })
}

pub(super) fn remember(
    uuid: &str,
    items: &[Brace],
    revision: MdHeaderRevision,
    header: &MdObjectHeader,
) {
    READER.with_borrow_mut(|reader| {
        if let Some(Reader::Index(entries)) = reader {
            entries.insert(
                uuid.to_owned(),
                (items.to_vec(), (revision, header.clone())),
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_same_header_is_reused_across_workers_and_nested_readers() {
        let original = MdObjectHeader::native(
            "d8ab6b5a-4e5f-41d1-95eb-75b1926e80c1",
            "Example",
            vec![],
            "",
        );
        let row = original.encode().unwrap();
        let (first, headers) = IndexedHeaders::capture(|| MdObjectHeader::decode(&row).unwrap());
        assert_eq!(first, original);
        let mut changed = original.clone();
        changed.name = "Updated".into();
        let modified = changed.encode().unwrap();
        std::thread::spawn(move || {
            let (values, hits) = headers.reuse(|| {
                let (_, nested) =
                    IndexedHeaders::capture(|| MdObjectHeader::decode(&modified).unwrap());
                assert_eq!(
                    nested.reuse(|| MdObjectHeader::decode(&row).unwrap()),
                    (original.clone(), 0)
                );
                (
                    MdObjectHeader::decode(&row).unwrap(),
                    MdObjectHeader::decode(&modified).unwrap(),
                )
            });
            assert_eq!(values, (original, changed));
            assert_eq!(hits, 1);
            assert!(READER.with_borrow(Option::is_none));
            let _ = std::panic::catch_unwind(|| headers.reuse(|| panic!("reader aborted")));
            assert!(READER.with_borrow(Option::is_none));
        })
        .join()
        .unwrap();
    }
}
