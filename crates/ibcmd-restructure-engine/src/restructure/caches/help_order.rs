//! The order of the metadata property cache reconstructed from the registry
//! and the property values. The native writer first visits class-specific
//! properties, then general properties, then the two type binding maps.

use std::collections::{HashMap, HashSet};

use anyhow::{Context, Result, ensure};

use crate::metadata_model::brace::{Brace, NIL_UUID};
use crate::mssql_config_apply::si::{self, SiMain};

use super::help_props::{Entry, HelpProps};
use super::order::iteration_order;
use super::root::kind_of_class;
use super::trace_diagnostic::{metadata_target_atom, set_link_members};

const TYPE_BINDINGS_PROPERTY: &str = "24";
const TYPE_SETS_PROPERTY: &str = "23";
const REGISTER_CLASS: &str = "InformationRegister";

/// Native apply rebuilds the order from the active facts. The previous physical
/// order can predate the first apply and is not an input to that reconstruction.
/// The new entry must have no type bindings of its own.
pub(super) fn reconstruct(registry: &[u8], cache: &HelpProps, added: &Entry) -> Option<HelpProps> {
    if property(added, TYPE_BINDINGS_PROPERTY).is_some() {
        return None;
    }
    let registry = si::parse(registry).ok()?;
    project(&registry, cache.entries.iter().chain([added])).ok()
}

fn project<'a>(main: &SiMain, entries: impl Iterator<Item = &'a Entry>) -> Result<HelpProps> {
    let entries: Vec<_> = entries.collect();
    let by_key: HashMap<_, _> = entries
        .iter()
        .enumerate()
        .map(|(i, entry)| (entry.key.as_str(), i))
        .collect();
    ensure!(
        by_key.len() == entries.len(),
        "duplicate property cache key"
    );

    let mut groups: [Vec<&str>; 10] = Default::default();
    let mut bindings = HashMap::new();
    let mut parents = HashMap::new();
    for record in &main.records {
        let key = record.uuid.as_str();
        ensure!(
            parents.insert(key, record.parent.as_str()).is_none(),
            "duplicate metadata key"
        );
        let Some(&index) = by_key.get(key) else {
            continue;
        };
        let entry = entries[index];
        ensure!(
            property(entry, TYPE_SETS_PROPERTY).is_none(),
            "metadata key declares a type set"
        );
        if entry
            .props
            .iter()
            .any(|(id, _)| id != TYPE_BINDINGS_PROPERTY)
        {
            let class = &main.classes[record.kind];
            let register_dimension = property(entry, "8").is_some()
                && main.index_of(&record.parent).is_some_and(|parent| {
                    kind_of_class(&main.classes[main.records[parent].kind]) == Some(REGISTER_CLASS)
                });
            groups[property_pass(class, entry, register_dimension)].push(key);
        }
        if let Some(value) = property(entry, TYPE_BINDINGS_PROPERTY) {
            // Unlike the aggregate that lists type sets once, these references
            // retain duplicates contributed by different descendants.
            let members = set_link_members(value)?
                .iter()
                .map(metadata_target_atom)
                .collect::<Result<Vec<_>>>()?;
            bindings.insert(key, members);
        }
    }

    let (type_order, metadata_order) = binding_orders(main, &bindings, &parents)?;
    for &key in &type_order {
        let entry = entries[*by_key.get(key).context("type binding has no cache entry")?];
        ensure!(
            entry.props.len() == 1 && property(entry, TYPE_SETS_PROPERTY).is_some(),
            "type binding key does not identify a type set"
        );
    }

    let types = iteration_order(type_order)?;
    let metadata = iteration_order(metadata_order)?;
    ensure!(
        (types.is_empty() && metadata.is_empty()) || by_key.contains_key(NIL_UUID),
        "type bindings lack their aggregate entry"
    );
    let mut visited = HashSet::new();
    let order = iteration_order(
        groups
            .into_iter()
            .flatten()
            .chain(types.iter().copied())
            .chain(by_key.contains_key(NIL_UUID).then_some(NIL_UUID))
            .chain(metadata.iter().copied())
            .filter(|key| visited.insert(*key)),
    )?;
    ensure!(
        order.len() == entries.len(),
        "property cache has unclassified keys"
    );
    let entries = order
        .into_iter()
        .map(|key| {
            let mut entry = (*entries[by_key[key]]).clone();
            if key == NIL_UUID {
                reorder_aggregate(&mut entry, TYPE_SETS_PROPERTY, &types)?;
                reorder_aggregate(&mut entry, TYPE_BINDINGS_PROPERTY, &metadata)?;
            }
            Ok(entry)
        })
        .collect::<Result<_>>()?;
    Ok(HelpProps { entries })
}

fn reorder_aggregate(entry: &mut Entry, id: &str, order: &[&str]) -> Result<()> {
    let Some((_, value)) = entry.props.iter_mut().find(|(property, _)| property == id) else {
        ensure!(order.is_empty(), "the nil entry has no aggregate {id}");
        return Ok(());
    };
    let members = set_link_members(value)?;
    ensure!(members.len() == order.len(), "aggregate {id} count differs");
    let mut by_key = HashMap::new();
    for member in members {
        ensure!(
            by_key
                .insert(metadata_target_atom(member)?, member)
                .is_none(),
            "duplicate aggregate {id} member"
        );
    }
    let ordered = order
        .iter()
        .map(|key| {
            by_key
                .remove(key)
                .cloned()
                .with_context(|| format!("aggregate {id} lacks binding {key}"))
        })
        .collect::<Result<Vec<_>>>()?;
    let body = value
        .as_list_mut()
        .and_then(|wrapper| wrapper.get_mut(2))
        .and_then(Brace::as_list_mut)
        .context("invalid aggregate body")?;
    body[2..].clone_from_slice(&ordered);
    Ok(())
}

fn property<'a>(entry: &'a Entry, id: &str) -> Option<&'a Brace> {
    entry
        .props
        .iter()
        .find(|(key, _)| key == id)
        .map(|(_, value)| value)
}

fn property_pass(class: &str, entry: &Entry, register_dimension: bool) -> usize {
    let (pass, discriminator) = match kind_of_class(class) {
        Some("Catalog") => (0, "2"),
        Some("Document") => (1, "19"),
        Some("Enum") => (2, "10"),
        Some("DataProcessor") => (3, "4"),
        Some("Report") => (4, "4"),
        Some("ChartOfCharacteristicTypes") => (5, "2"),
        Some(REGISTER_CLASS) => (6, "7"),
        _ if register_dimension => (6, "8"),
        Some("CommonForm") => (7, "15"),
        Some("Task") => (8, "18"),
        _ => return 9,
    };
    if property(entry, discriminator).is_some() {
        pass
    } else {
        9
    }
}

/// Each record's property 24 includes its children's references. Subtract the
/// children's multisets to recover its own references, then visit each record
/// in registry order and propagate each direct reference toward the root.
fn binding_orders<'a>(
    main: &'a SiMain,
    bindings: &HashMap<&'a str, Vec<&'a str>>,
    parents: &HashMap<&'a str, &'a str>,
) -> Result<(Vec<&'a str>, Vec<&'a str>)> {
    let mut direct = HashMap::new();
    for (&key, sets) in bindings {
        let mut counts = HashMap::<_, usize>::new();
        for &set in sets {
            *counts.entry(set).or_default() += 1;
        }
        direct.insert(key, counts);
    }
    for (&key, sets) in bindings {
        let parent = parents[key];
        if let Some(counts) = direct.get_mut(parent) {
            for set in sets {
                let count = counts
                    .get_mut(set)
                    .context("parent lacks child type binding")?;
                *count = count
                    .checked_sub(1)
                    .context("parent type binding count is too small")?;
            }
        }
    }

    let mut type_order = Vec::new();
    let mut metadata_order = Vec::new();
    let mut type_seen = HashSet::new();
    let mut metadata_seen = HashSet::new();
    for record in &main.records {
        let key = record.uuid.as_str();
        let Some(counts) = direct.get_mut(key) else {
            continue;
        };
        for &set in &bindings[key] {
            let count = counts
                .get_mut(set)
                .expect("counts include every stored reference");
            if *count == 0 {
                continue;
            }
            *count -= 1;
            if type_seen.insert(set) {
                type_order.push(set);
            }
            let mut owner = key;
            while bindings.contains_key(owner) {
                // Every ancestor was emitted on the first visit to this owner.
                if !metadata_seen.insert(owner) {
                    break;
                }
                metadata_order.push(owner);
                owner = parents[owner];
            }
        }
    }
    Ok((type_order, metadata_order))
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use super::*;
    use crate::restructure::caches::plan::rows;
    use crate::restructure::caches::root::CATALOG_CLASS;

    #[test]
    fn new_catalog_inherits_its_registry_position_before_hashing() {
        let key = |n| format!("{n:08x}-0000-0000-0000-000000000001");
        let root = key(0);
        let registry = |catalogs: &[u32]| {
            let mut records = vec![format!(r#"{root},{NIL_UUID},0,"Root",{{1,0}},0,0"#)];
            records.extend(
                catalogs
                    .iter()
                    .map(|&id| format!(r#"{},{root},1,"C{id}",{{1,0}},0,0"#, key(id))),
            );
            format!(
                "{{4,{{2,9cd510ce-abfc-11d4-9434-004095e12fc7,{CATALOG_CLASS}}},{{{},{}}}}}",
                records.len(),
                records.join(",")
            )
        };
        let entry = |n, prop: &str| Entry {
            key: key(n),
            props: vec![(prop.to_owned(), Brace::num(0))],
        };
        let after = registry(&[1, 17, 9]);
        let added = entry(17, "2");
        let mut stored = HelpProps {
            entries: vec![entry(1, "2"), entry(9, "2"), entry(0, "0")],
        };
        let expected = HelpProps {
            entries: vec![entry(9, "2"), entry(17, "2"), entry(1, "2"), entry(0, "0")],
        };
        assert_eq!(
            reconstruct(after.as_bytes(), &stored, &added),
            Some(expected)
        );
        stored.entries[0] = entry(99, "2");
        assert_eq!(reconstruct(after.as_bytes(), &stored, &added), None);
    }

    #[test]
    #[ignore = "requires local inflated native Params snapshots"]
    fn projects_native_property_cache_bytes() {
        let snapshots = std::env::var("IBCMD_RS_S1G_SNAPSHOTS")
            .expect("list the native snapshot directories separated by semicolons");
        for directory in snapshots.split(';').map(PathBuf::from) {
            let read = |name| fs::read(directory.join(format!("{name}.0.inflated"))).unwrap();
            let registry = si::parse(&read(rows::REGISTRY)).unwrap();
            let native = read(rows::HELP_PROPS);
            let entries = HelpProps::parse(&native).unwrap().entries;
            let rebuilt = project(&registry, entries.iter().rev()).unwrap();
            assert!(rebuilt.render() == native, "{}", directory.display());
        }
    }

    #[test]
    #[ignore = "requires local inflated native Params snapshots from the first apply"]
    fn projects_the_first_native_property_cache_rebuild() {
        let snapshots = std::env::var("IBCMD_RS_S1G_FIRST_CREATE").expect(
            "list the seed snapshot followed by the native results, separated by semicolons",
        );
        let mut directories = snapshots.split(';').map(PathBuf::from);
        let seed = directories.next().expect("missing seed snapshot");
        let read = |directory: &std::path::Path, name| {
            fs::read(directory.join(format!("{name}.0.inflated"))).unwrap()
        };
        let old_cache = HelpProps::parse(&read(&seed, rows::HELP_PROPS)).unwrap();
        let keys: HashSet<_> = old_cache.entries.iter().map(|entry| &entry.key).collect();
        let mut compared = 0;
        for directory in directories {
            let native = read(&directory, rows::HELP_PROPS);
            let expected = HelpProps::parse(&native).unwrap();
            let added: Vec<_> = expected
                .entries
                .iter()
                .filter(|entry| !keys.contains(&entry.key))
                .collect();
            let [added] = added.as_slice() else {
                panic!("expected one new key in {}", directory.display())
            };
            let rebuilt =
                reconstruct(&read(&directory, rows::REGISTRY), &old_cache, added).unwrap();
            assert!(rebuilt.render() == native, "{}", directory.display());
            compared += 1;
        }
        assert_ne!(compared, 0, "missing native results");
    }
}
