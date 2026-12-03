//! `42ed49cc-765d-4314-bc2d-af425af7bf13.si`: which objects a catalog is subordinate to.
//!
//! The row is `{0,{<n>,<entries>},{<n>,<entries>},{<n>,<entries>}}`: three hash maps. The one of the
//! catalogs is `<catalog>,<count>,<owner>...` for every catalog in the configuration (a catalog without
//! owners is `<catalog>,0`), filled in the root's order of the catalogs. The other two (the registers'
//! dimensions and a two-level map of the composite types) do not change when a catalog is added; the
//! first one's insertion order is not the root's (7 entries, not decoded), so the section is found by
//! its keys and the others are kept as they are.

use anyhow::{Context, Result, bail, ensure};

use crate::metadata_model::brace::{Brace, parse_row, serialize_row};
use crate::restructure::caches::order::iteration_order;

/// One `<key>,<n>,<owner>...` entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub object: String,
    pub owners: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnerMap {
    /// The three sections as parsed lists, in row order.
    sections: Vec<Vec<Brace>>,
}

impl OwnerMap {
    /// Initial catalog-owner map. The register/composite-type sections are empty;
    /// native first-apply probes on both supported profiles establish this order.
    pub fn initial_catalogs(entries: Vec<Entry>) -> Result<Self> {
        Self::initial_relations(Vec::new(), entries, &[])
    }

    /// Register owners are visited in root document order. Each document's
    /// UUID-sorted RegisterRecords list populates an independent hash map;
    /// its iteration inserts the keys of the global map. Independent
    /// registers do not contribute an entry.
    pub fn initial_relations(
        registers: Vec<Entry>,
        catalogs: Vec<Entry>,
        recorder_order: &[String],
    ) -> Result<Self> {
        fn ordered(entries: &[Entry]) -> Result<Vec<Brace>> {
            let order = iteration_order(entries.iter().map(|entry| entry.object.as_str()))?;
            let values = order
                .into_iter()
                .map(|key| {
                    entries
                        .iter()
                        .find(|entry| entry.object == key)
                        .expect("input key")
                        .clone()
                })
                .collect::<Vec<_>>();
            Ok(OwnerMap::render_flat(&values))
        }
        let keys = registers
            .iter()
            .map(|entry| entry.object.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        let docs = recorder_order
            .iter()
            .collect::<std::collections::BTreeSet<_>>();
        ensure!(
            keys.len() == registers.len() && docs.len() == recorder_order.len(),
            "duplicate initial recorder identity"
        );
        for entry in &registers {
            ensure!(
                !entry.owners.is_empty()
                    && recorder_order
                        .iter()
                        .filter(|doc| entry.owners.contains(doc))
                        .eq(entry.owners.iter()),
                "invalid initial recorder ownership or order"
            );
        }
        let mut inserted = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for doc in recorder_order {
            let mut per_doc = registers
                .iter()
                .filter(|entry| entry.owners.contains(doc))
                .map(|entry| entry.object.as_str())
                .collect::<Vec<_>>();
            per_doc.sort_unstable();
            for key in iteration_order(per_doc.into_iter())? {
                if seen.insert(key) {
                    inserted.push(key);
                }
            }
        }
        ensure!(
            inserted.len() == registers.len(),
            "unrepresented initial recorder owner"
        );
        let registers = inserted
            .iter()
            .map(|key| {
                registers
                    .iter()
                    .find(|entry| entry.object == *key)
                    .expect("input key")
                    .clone()
            })
            .collect::<Vec<_>>();
        Ok(Self {
            sections: vec![
                ordered(&registers)?,
                vec![Brace::num(0)],
                ordered(&catalogs)?,
            ],
        })
    }

    pub fn parse(text: &[u8]) -> Result<Self> {
        let tree = parse_row(text).context("42ed49cc is not brace text")?;
        let outer = tree.as_list().context("42ed49cc is not a list")?;
        let Some((zero, sections)) = outer.split_first() else {
            bail!("42ed49cc is empty");
        };
        if zero.as_atom() != Some("0") {
            bail!("42ed49cc has version {zero:?}");
        }
        let sections = sections
            .iter()
            .map(|section| {
                section
                    .as_list()
                    .map(<[Brace]>::to_vec)
                    .context("42ed49cc holds a non-list section")
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Self { sections })
    }

    pub fn render(&self) -> Vec<u8> {
        let mut items = vec![Brace::atom("0")];
        items.extend(self.sections.iter().cloned().map(Brace::List));
        serialize_row(&Brace::List(items))
    }

    /// The entries of a one-level section (`key,n,owner...`), or `None` when the section is not of
    /// that shape.
    fn flat_entries(section: &[Brace]) -> Option<Vec<Entry>> {
        let (count, mut rest) = section.split_first()?;
        let count: usize = count.as_atom()?.parse().ok()?;
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            let [key, n, tail @ ..] = rest else {
                return None;
            };
            let n: usize = n.as_atom()?.parse().ok()?;
            if tail.len() < n {
                return None;
            }
            let owners = tail[..n]
                .iter()
                .map(|owner| owner.as_atom().map(str::to_owned))
                .collect::<Option<Vec<_>>>()?;
            entries.push(Entry {
                object: key.as_atom()?.to_owned(),
                owners,
            });
            rest = &tail[n..];
        }
        rest.is_empty().then_some(entries)
    }

    fn render_flat(entries: &[Entry]) -> Vec<Brace> {
        let mut section = vec![Brace::num(entries.len() as i64)];
        for entry in entries {
            section.push(Brace::atom(&entry.object));
            section.push(Brace::num(entry.owners.len() as i64));
            section.extend(entry.owners.iter().map(Brace::atom));
        }
        section
    }

    /// Adds a catalog. `catalogs` are the objects of the root's catalog collection **after** the
    /// change, in the root's order (the new one included); `owners` are the uuids the new catalog is
    /// subordinate to.
    pub fn add_catalog(
        &mut self,
        catalogs: &[String],
        object: &str,
        owners: &[String],
    ) -> Result<()> {
        let old: std::collections::BTreeSet<&str> = catalogs
            .iter()
            .map(String::as_str)
            .filter(|catalog| *catalog != object)
            .collect();
        let mut target = None;
        for (index, section) in self.sections.iter().enumerate() {
            let Some(entries) = Self::flat_entries(section) else {
                continue;
            };
            let keys: std::collections::BTreeSet<&str> =
                entries.iter().map(|entry| entry.object.as_str()).collect();
            if !entries.is_empty() && keys == old {
                if target.is_some() {
                    bail!("42ed49cc has two sections with the keys of the catalogs");
                }
                target = Some((index, entries));
            }
        }
        let (index, mut entries) = target
            .context("42ed49cc has no section with the keys of the catalogs (a stale row?)")?;
        entries.push(Entry {
            object: object.to_owned(),
            owners: owners.to_vec(),
        });
        let order = iteration_order(catalogs.iter().map(String::as_str))?;
        let by_object: std::collections::BTreeMap<&str, &Entry> = entries
            .iter()
            .map(|entry| (entry.object.as_str(), entry))
            .collect();
        let ordered: Vec<Entry> = order
            .iter()
            .map(|key| {
                by_object
                    .get(key)
                    .map(|entry| (*entry).clone())
                    .with_context(|| format!("42ed49cc has no entry for {key}"))
            })
            .collect::<Result<_>>()?;
        self.sections[index] = Self::render_flat(&ordered);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn initial_register_owners_follow_uuid_order_not_collection_or_hash_order() {
        let entry = |id| Entry {
            object: uuid::Uuid::from_u128(id).to_string(),
            owners: vec![uuid::Uuid::from_u128(999).to_string()],
        };
        let owners = vec![
            entry(0xd2951a8a000000000000000000000000),
            entry(0x8e0aa7f7000000000000000000000000),
            entry(0x755959c1000000000000000000000000),
        ];
        let map =
            OwnerMap::initial_relations(owners.clone(), Vec::new(), &owners[0].owners).unwrap();
        assert_eq!(
            OwnerMap::flat_entries(&map.sections[0]).unwrap(),
            vec![owners[2].clone(), owners[1].clone(), owners[0].clone()]
        );
    }
    #[test]
    fn initial_register_owners_follow_nested_recorder_hash_walk() {
        let uuid = |prefix| uuid::Uuid::from_u128((prefix as u128) << 96).to_string();
        let a = uuid(90);
        let b = uuid(80);
        let values = [1, 2, 9, 10, 65, 3, 4, 11, 12, 67]
            .into_iter()
            .map(|key| Entry {
                object: uuid(key),
                owners: if key == 1 {
                    vec![a.clone(), b.clone()]
                } else if [2, 9, 10, 65].contains(&key) {
                    vec![a.clone()]
                } else {
                    vec![b.clone()]
                },
            })
            .collect::<Vec<_>>();
        let map = OwnerMap::initial_relations(values, Vec::new(), &[a, b]).unwrap();
        assert_eq!(
            OwnerMap::flat_entries(&map.sections[0])
                .unwrap()
                .iter()
                .map(|e| e.object.clone())
                .collect::<Vec<_>>(),
            [65, 1, 9, 2, 10, 67, 3, 11, 12, 4].map(uuid)
        );
    }
}
