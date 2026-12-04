//! Derived caches for newly created Boolean constants and independent registers.

use std::collections::BTreeMap;

use anyhow::{Context, Result, ensure};

use crate::metadata_model::brace::{Brace, NIL_UUID};
use crate::restructure::caches::help_props::{Entry as HelpEntry, HelpProps};
use crate::restructure::caches::names_tables::{NamesTables, NewTable};
use crate::restructure::caches::plan::{CacheRow, rows};
use crate::restructure::caches::root::{collection_of, collections};
use crate::restructure::caches::type_index::{Entry as TypeEntry, TypeIndex};
use crate::restructure::caches::type_sets::TypeSets;
use crate::restructure::storage_descriptor::{Descriptor, Storage};
use crate::si::{self, Insertion, NewRecord};

pub struct Created<'a> {
    pub descriptor: &'a Descriptor,
    pub table_number: Option<u64>,
}

pub fn add(
    root: &Brace,
    created: &[Created<'_>],
    load: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Vec<CacheRow>> {
    let read = |name| load(name).with_context(|| format!("Params.{name} was not read"));
    let root = collections(root);
    let mut registry = read(rows::REGISTRY)?;
    let mut index = TypeIndex::parse(&read(rows::TYPE_INDEX)?)?;
    let mut names = NamesTables::parse(&read(rows::NAMES_TABLES)?)?;
    let mut sets = TypeSets::parse(&read(rows::TYPE_SETS)?)?;
    let mut help = HelpProps::parse(&read(rows::HELP_PROPS)?)?;
    let mut slots: BTreeMap<&str, Vec<TypeEntry>> = BTreeMap::new();
    let mut has_register = false;

    for candidate in created {
        let object = candidate.descriptor;
        let class = object.storage.class();
        let order = &collection_of(&root, class)?.objects;
        let position = order
            .iter()
            .position(|id| id == &object.uuid)
            .context("new storage object is absent from its staged root collection")?;
        registry = add_registry(&registry, object, order, position)?;
        let Some(table_number) = candidate.table_number else {
            continue;
        };

        let has_name = |id: &String| {
            names
                .entries
                .iter()
                .any(|entry| entry.object == *id && entry.table.is_some())
        };
        let previous = order[..position].iter().rev().find(|id| has_name(id));
        let following = order[position + 1..].iter().find(|id| has_name(id));
        names.add_object(&NewTable {
            kind: object.storage.kind(),
            name: &object.name,
            object: &object.uuid,
            table_number,
            ref_type_id: NIL_UUID,
            predecessor: previous.map(String::as_str),
            successor: following.map(String::as_str),
        })?;

        let types = object.generated.clone();
        let type_ids: Vec<_> = types
            .iter()
            .map(|slot| (slot.index, slot.type_id.clone()))
            .collect();
        slots.entry(class).or_default().push(TypeEntry {
            object: object.uuid.clone(),
            types,
        });
        sets.add_object(object.storage.kind(), &type_ids)?;

        if matches!(&object.storage, Storage::Register { .. }) {
            help.add_entry_approximately(HelpEntry {
                key: object.uuid.clone(),
                props: vec![(
                    "7".to_owned(),
                    Brace::List(vec![Brace::str("N"), Brace::num(0)]),
                )],
            })?;
            has_register = true;
        }
    }
    for (class, entries) in slots {
        index.refill_section(class, &collection_of(&root, class)?.objects, entries)?;
    }
    let mut result = vec![
        CacheRow {
            name: rows::REGISTRY,
            text: registry,
            exact: true,
        },
        CacheRow {
            name: rows::TYPE_INDEX,
            text: index.render(),
            exact: true,
        },
        CacheRow {
            name: rows::NAMES_TABLES,
            text: names.render(),
            exact: true,
        },
        CacheRow {
            name: rows::TYPE_SETS,
            text: sets.render(),
            exact: true,
        },
    ];
    if has_register {
        result.push(CacheRow {
            name: rows::HELP_PROPS,
            text: help.render(),
            exact: false,
        });
    }
    Ok(result)
}

fn add_registry(
    text: &[u8],
    object: &Descriptor,
    order: &[String],
    position: usize,
) -> Result<Vec<u8>> {
    let main = si::parse(text)?;
    let owner = &main
        .records
        .first()
        .context("object registry is empty")?
        .uuid;
    let kind = main
        .kind_of_class(object.storage.class())
        .context("object registry lacks the storage class")?;
    let mut records = vec![NewRecord {
        uuid: object.uuid.clone(),
        parent: owner.clone(),
        kind,
        name: object.name.clone(),
        synonyms: escaped(&object.synonyms),
        flags: object.registry_flags,
    }];

    for (class, members) in object.storage.registry_groups() {
        if members.is_empty() {
            continue;
        }
        let kind = main
            .kind_of_class(class)
            .context("object registry lacks a member class")?;
        for member in members {
            ensure!(!member.name.contains('"'), "invalid storage member name");
            records.push(NewRecord {
                uuid: member.uuid.clone(),
                parent: object.uuid.clone(),
                kind,
                name: member.name.clone(),
                synonyms: escaped(&member.synonyms),
                flags: (0, 0),
            });
        }
    }
    let previous = order[..position]
        .iter()
        .rev()
        .find(|id| main.index_of(id).is_some());
    let following = order[position + 1..]
        .iter()
        .find(|id| main.index_of(id).is_some());
    let at = main.place(
        owner,
        kind,
        previous.map(String::as_str),
        following.map(String::as_str),
    )?;
    si::insert_records(text, &main, &[Insertion { at, records }])
}

fn escaped(pairs: &[(String, String)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(language, value)| (language.clone(), value.replace('"', "\"\"")))
        .collect()
}
