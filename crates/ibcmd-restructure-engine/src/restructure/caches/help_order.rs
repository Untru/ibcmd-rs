//! The order of the metadata property cache reconstructed from the registry
//! and the property values. The native writer first visits class-specific
//! properties, then general properties, then the two type binding maps.

use std::collections::{HashMap, HashSet};

use anyhow::{Context, Result, ensure};

use crate::metadata_model::brace::{Brace, NIL_UUID};
use crate::mssql_config_apply::si::{self, SiMain};

use super::help_props::Entry;
use super::order::iteration_order;
use super::root::kind_of_class;

const INFORMATION_REGISTER_DIMENSION: &str = "13134203-f60b-11d5-a3c7-0050bae0a776";
const TYPE_SETS: &str = "9cd510d6-abfc-11d4-9434-004095e12fc7";
const TYPE_SET_REF: &str = "157fa490-4ce9-11d4-9415-008048da11f9";

/// Returns the new permutation only when the same model reproduces the stored
/// order. The new entry must have no type bindings of its own.
pub(super) fn verified_order(
    before: &[u8],
    after: &[u8],
    entries: &[Entry],
    added: &Entry,
) -> Option<Vec<usize>> {
    if property(added, "24").is_some() {
        return None;
    }
    let active = si::parse(before).ok()?;
    let order = project(&active, entries.iter()).ok()?;
    if order.iter().copied().ne(0..entries.len()) {
        return None;
    }
    let projected = si::parse(after).ok()?;
    project(&projected, entries.iter().chain([added])).ok()
}

fn project<'a>(main: &SiMain, entries: impl Iterator<Item = &'a Entry>) -> Result<Vec<usize>> {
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
            property(entry, "23").is_none(),
            "metadata key declares a type set"
        );
        if entry.props.iter().any(|(id, _)| id != "24") {
            let class = &main.classes[record.kind];
            groups[property_pass(class, entry)].push(key);
        }
        if let Some(value) = property(entry, "24") {
            bindings.insert(key, set_references(value)?);
        }
    }

    let (type_order, metadata_order) = binding_orders(main, &bindings, &parents)?;
    for &key in &type_order {
        let entry = entries[*by_key.get(key).context("type binding has no cache entry")?];
        ensure!(
            entry.props.len() == 1 && property(entry, "23").is_some(),
            "type binding key does not identify a type set"
        );
    }

    let mut visited = HashSet::new();
    let order = iteration_order(
        groups
            .into_iter()
            .flatten()
            .chain(iteration_order(type_order)?)
            .chain(by_key.contains_key(NIL_UUID).then_some(NIL_UUID))
            .chain(iteration_order(metadata_order)?)
            .filter(|key| visited.insert(*key)),
    )?;
    ensure!(
        order.len() == entries.len(),
        "property cache has unclassified keys"
    );
    Ok(order.into_iter().map(|key| by_key[key]).collect())
}

fn property<'a>(entry: &'a Entry, id: &str) -> Option<&'a Brace> {
    entry
        .props
        .iter()
        .find(|(key, _)| key == id)
        .map(|(_, value)| value)
}

fn property_pass(class: &str, entry: &Entry) -> usize {
    let (pass, discriminator) = match kind_of_class(class) {
        Some("Catalog") => (0, "2"),
        Some("Document") => (1, "19"),
        Some("Enum") => (2, "10"),
        Some("DataProcessor") => (3, "4"),
        Some("Report") => (4, "4"),
        Some("ChartOfCharacteristicTypes") => (5, "2"),
        Some("InformationRegister") => (6, "7"),
        _ if class == INFORMATION_REGISTER_DIMENSION => (6, "8"),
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

fn set_references(value: &Brace) -> Result<Vec<&str>> {
    let [tag, class, body] = value.as_list().context("missing type binding list")? else {
        anyhow::bail!("invalid type binding list");
    };
    ensure!(
        tag.as_str() == Some("#") && class.as_atom() == Some(TYPE_SETS),
        "invalid type binding class"
    );
    let [version, count, members @ ..] = body.as_list().context("missing type binding members")?
    else {
        anyhow::bail!("invalid type binding members");
    };
    ensure!(
        version.as_atom() == Some("0")
            && count.as_atom().and_then(|n| n.parse().ok()) == Some(members.len()),
        "invalid type binding member count"
    );
    members
        .iter()
        .map(|member| {
            let [tag, class, body] = member.as_list().context("missing type set reference")? else {
                anyhow::bail!("invalid type set reference");
            };
            let [count, key] = body.as_list().context("missing type set key")? else {
                anyhow::bail!("invalid type set key");
            };
            ensure!(
                tag.as_str() == Some("#")
                    && class.as_atom() == Some(TYPE_SET_REF)
                    && count.as_atom() == Some("1"),
                "invalid type set reference class"
            );
            key.as_atom().context("type set key is not a token")
        })
        .collect()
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
    use crate::restructure::caches::help_props::HelpProps;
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
        let before = registry(&[1, 9]);
        let after = registry(&[1, 17, 9]);
        let added = entry(17, "2");
        let mut stored = vec![entry(9, "2"), entry(1, "2"), entry(0, "0")];
        assert_eq!(
            verified_order(before.as_bytes(), after.as_bytes(), &stored, &added),
            Some(vec![0, 3, 1, 2])
        );
        stored.swap(0, 1);
        assert_eq!(
            verified_order(before.as_bytes(), after.as_bytes(), &stored, &added),
            None
        );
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
            let order = project(&registry, entries.iter().rev()).unwrap();
            let rebuilt = HelpProps {
                entries: order
                    .into_iter()
                    .map(|index| entries[entries.len() - index - 1].clone())
                    .collect(),
            };
            assert!(rebuilt.render() == native, "{}", directory.display());
        }
    }
}
