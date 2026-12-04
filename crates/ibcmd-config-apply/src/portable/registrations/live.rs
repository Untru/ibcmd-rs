//! Shared registration-row decision. Backends bind these exact cells to their
//! verified relation definitions and hold the node/registration preimage.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::NodeRow;

pub(crate) type Identity = [u8; 16];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct NodePlan {
    pub node_type: [u8; 4],
    pub own_marker: Identity,
    pub distributed: bool,
    pub nodes: Vec<NodeRow>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct Registration {
    pub id: Identity,
    pub node_type: [u8; 4],
    pub node: Identity,
    pub object: Identity,
    pub message: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct FileEntry {
    pub registration: Identity,
    pub key: [u8; 4],
    pub file: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RegisterRows {
    pub registrations: Vec<Registration>,
    pub files: Vec<FileEntry>,
}

/// The admitted configuration delta, with the exact existing/new/dropped
/// logical storage names and the newly admitted descriptor identities.
#[derive(Clone, Debug, Default)]
pub(super) struct Delta {
    pub touched: BTreeSet<String>,
    pub appended: BTreeSet<String>,
    pub new_objects: BTreeMap<Identity, BTreeSet<String>>,
}

pub(super) fn owner_of(name: &str) -> Option<Identity> {
    let id = Uuid::parse_str(name.get(..36)?).ok()?;
    match name.as_bytes().get(36) {
        None | Some(b'.') | Some(b'_') if !id.is_nil() => Some(id.to_bytes_le()),
        _ => None,
    }
}

pub(super) fn body(name: &str) -> bool {
    crate::mssql_config_apply::registrations::is_body_file(name)
}

fn file_key(value: usize) -> Result<[u8; 4]> {
    Ok(i32::try_from(value)?.to_be_bytes())
}

fn checked_names(names: &BTreeSet<String>) -> Result<BTreeMap<String, String>> {
    let mut exact = BTreeMap::new();
    for name in names {
        ensure!(
            !name.is_empty() && !name.contains('\0'),
            "empty registration storage name"
        );
        ensure!(
            exact
                .insert(name.to_ascii_lowercase(), name.clone())
                .is_none(),
            "case-ambiguous registration storage name"
        );
    }
    Ok(exact)
}

pub(super) fn eligible_nodes(
    nodes: &[NodePlan],
    before: &RegisterRows,
) -> Result<Vec<([u8; 4], Identity)>> {
    let mut plan_types = BTreeSet::new();
    let mut all = BTreeSet::new();
    let represented = before
        .registrations
        .iter()
        .map(|row| row.node_type)
        .collect::<BTreeSet<_>>();
    let mut remote = Vec::new();
    for plan in nodes {
        ensure!(
            plan.node_type != [0; 4] && plan_types.insert(plan.node_type),
            "duplicate or zero registration plan type"
        );
        ensure!(plan.own_marker != [0; 16], "zero current-node marker");
        let own = plan
            .nodes
            .iter()
            .filter(|row| row.predefined == plan.own_marker)
            .collect::<Vec<_>>();
        let [own] = own.as_slice() else {
            anyhow::bail!("registration plan lacks its unique descriptor-bound current node")
        };
        ensure!(
            !own.marked && own.id != own.predefined,
            "invalid descriptor-bound current node"
        );
        let participates = plan.distributed || represented.contains(&plan.node_type);
        for row in &plan.nodes {
            ensure!(
                row.id != [0; 16] && all.insert((plan.node_type, row.id)),
                "duplicate or nil registration node identity"
            );
            if participates && row.predefined != plan.own_marker {
                ensure!(
                    row.predefined == [0; 16] && !row.marked,
                    "remote node eligibility is unknown"
                );
                remote.push((plan.node_type, row.id));
            }
        }
    }
    let mut ids = BTreeSet::new();
    let mut pairs = BTreeSet::new();
    for row in &before.registrations {
        ensure!(
            row.id != [0; 16] && row.object != [0; 16] && ids.insert(row.id),
            "duplicate or nil registration identity"
        );
        ensure!(
            pairs.insert((row.node_type, row.node, row.object)),
            "duplicate node/object registration pair"
        );
        ensure!(
            all.contains(&(row.node_type, row.node)),
            "registration references a missing allocated node"
        );
        ensure!(
            row.message
                .is_none_or(|value| value.unsigned_abs() <= 9_999_999_999),
            "registration message number exceeds its physical precision"
        );
    }
    let mut keys = BTreeSet::new();
    let mut names = BTreeSet::new();
    for row in &before.files {
        ensure!(
            ids.contains(&row.registration),
            "orphan registration file-list row"
        );
        ensure!(
            i32::from_be_bytes(row.key) >= 0 && keys.insert((row.registration, row.key)),
            "invalid or duplicate registration file key"
        );
        ensure!(
            !row.file.is_empty()
                && !row.file.contains('\0')
                && names.insert((row.registration, row.file.to_ascii_lowercase())),
            "ambiguous registration file list"
        );
    }
    // The established executor allocates missing pairs by node reference and
    // object; add plan type as a deterministic tie-breaker.
    remote.sort_by_key(|(kind, id)| (*id, *kind));
    Ok(remote)
}

pub(super) fn plan_rows(
    nodes: &[NodePlan],
    before: &RegisterRows,
    delta: &Delta,
    generation: Identity,
) -> Result<RegisterRows> {
    let remote = eligible_nodes(nodes, before)?;
    let touched = checked_names(&delta.touched)?;
    let appended = checked_names(&delta.appended)?;
    ensure!(
        appended
            .iter()
            .all(|(key, name)| touched.contains_key(key) && body(name)),
        "registration append is not a touched storage body"
    );
    let known = before
        .registrations
        .iter()
        .map(|row| row.object)
        .collect::<BTreeSet<_>>();
    let owners = before
        .registrations
        .iter()
        .map(|row| (row.id, row.object))
        .collect::<BTreeMap<_, _>>();
    let mut changed: BTreeMap<Identity, BTreeSet<String>> = BTreeMap::new();
    for name in touched.values() {
        if let Some(object) = owner_of(name).filter(|object| known.contains(object)) {
            let files = changed.entry(object).or_default();
            if body(name) {
                files.insert(name.clone());
            }
        }
    }
    for file in &before.files {
        if let Some(touched_name) = touched.get(&file.file.to_ascii_lowercase()) {
            changed
                .entry(owners[&file.registration])
                .or_default()
                .insert(touched_name.clone());
        }
    }
    for (object, files) in &delta.new_objects {
        ensure!(
            *object != [0; 16] && touched.contains_key(&Uuid::from_bytes_le(*object).to_string()),
            "new registration object is not a touched descriptor"
        );
        checked_names(files)?;
        ensure!(
            files
                .iter()
                .all(|file| body(file) && owner_of(file) == Some(*object)),
            "new registration body does not belong to its descriptor"
        );
        changed
            .entry(*object)
            .or_default()
            .extend(files.iter().cloned());
    }
    let mut output = before.clone();
    let mut present = BTreeSet::new();
    for row in &mut output.registrations {
        present.insert((row.node_type, row.node, row.object));
        if changed.contains_key(&row.object) {
            row.message = None;
        }
    }
    // A body gained or removed by a known object is appended for an existing
    // pair only if it is not already listed. Keep historical keys and gaps.
    let mut file_names = BTreeSet::new();
    let mut max_key = BTreeMap::new();
    for entry in &output.files {
        file_names.insert((entry.registration, entry.file.to_ascii_lowercase()));
        let key = u32::from_be_bytes(entry.key);
        max_key
            .entry(entry.registration)
            .and_modify(|max: &mut u32| *max = (*max).max(key))
            .or_insert(key);
    }
    let mut appends_by_owner: BTreeMap<Identity, Vec<&String>> = BTreeMap::new();
    for name in appended.values() {
        if let Some(owner) = owner_of(name).filter(|owner| changed.contains_key(owner)) {
            appends_by_owner.entry(owner).or_default().push(name);
        }
    }
    for row in &output.registrations {
        if let Some(names) = appends_by_owner.get(&row.object) {
            for name in names {
                if file_names.insert((row.id, name.to_ascii_lowercase())) {
                    let next = match max_key.get(&row.id) {
                        Some(max) => max
                            .checked_add(1)
                            .context("registration file key overflow")?,
                        None => 0,
                    };
                    output.files.push(FileEntry {
                        registration: row.id,
                        key: file_key(usize::try_from(next)?)?,
                        file: (*name).clone(),
                    });
                    max_key.insert(row.id, next);
                }
            }
        }
    }
    // Keep the high part of the observed registration allocator. If a
    // distributed configuration has no rows, bind the first namespace to
    // the authored generation rather than inventing a database timestamp.
    let mut last = output
        .registrations
        .iter()
        .map(|row| row.id)
        .max()
        .unwrap_or(generation);
    ensure!(
        last != [0; 16],
        "registration allocation has no identity seed"
    );
    for (kind, node) in remote {
        for (object, files) in &changed {
            if present.insert((kind, node, *object)) {
                let last_tail = u64::from_be_bytes(last[8..].try_into()?);
                let next = last_tail
                    .checked_add(1)
                    .context("registration identity allocation overflow")?;
                last[8..].copy_from_slice(&next.to_be_bytes());
                output.registrations.push(Registration {
                    id: last,
                    node_type: kind,
                    node,
                    object: *object,
                    message: None,
                });
                for (index, name) in files.iter().enumerate() {
                    output.files.push(FileEntry {
                        registration: last,
                        key: file_key(index)?,
                        file: name.clone(),
                    });
                }
            }
        }
    }
    output.registrations.sort();
    output.files.sort();
    eligible_nodes(nodes, &output)?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    const OBJECT: &str = "11c3a251-991a-4890-9629-0b09f36abbdf";
    const NEW: &str = "60992ca1-9818-4354-9890-111a5c7f1eda";
    const ALIAS: &str = "434a1c40-ff93-4c6f-a1a6-11846c18bb97.0";
    const KIND: [u8; 4] = 53u32.to_be_bytes();

    fn id(value: u8) -> Identity {
        [value; 16]
    }

    fn object(value: &str) -> Identity {
        Uuid::parse_str(value).unwrap().to_bytes_le()
    }

    fn node(value: u8, predefined: u8) -> NodeRow {
        NodeRow {
            id: id(value),
            predefined: id(predefined),
            marked: false,
        }
    }

    fn registration(value: u8, node: u8, object: Identity, message: i64) -> Registration {
        Registration {
            id: id(value),
            node_type: KIND,
            node: id(node),
            object,
            message: Some(message),
        }
    }

    fn file(registration: u8, key: u32, name: &str) -> FileEntry {
        FileEntry {
            registration: id(registration),
            key: key.to_be_bytes(),
            file: name.into(),
        }
    }

    fn witness() -> (Vec<NodePlan>, RegisterRows, Delta) {
        let nodes = vec![
            NodePlan {
                node_type: KIND,
                own_marker: id(9),
                distributed: true,
                nodes: vec![node(1, 9), node(2, 0), node(3, 0)],
            },
            NodePlan {
                node_type: 54u32.to_be_bytes(),
                own_marker: id(10),
                distributed: false,
                nodes: vec![node(4, 10), node(5, 0)],
            },
        ];
        let before = RegisterRows {
            registrations: vec![
                registration(11, 1, object(OBJECT), 7),
                registration(12, 2, object(OBJECT), 0),
                registration(13, 2, id(99), 29),
            ],
            files: vec![
                file(11, 0, &format!("{OBJECT}.1")),
                file(11, 2, ALIAS),
                file(12, 0, &format!("{OBJECT}.1")),
                file(13, 7, "historical-unrelated"),
            ],
        };
        let delta = Delta {
            touched: [
                ALIAS.into(),
                format!("{OBJECT}.2"),
                NEW.into(),
                format!("{NEW}.0"),
            ]
            .into(),
            appended: [format!("{OBJECT}.2")].into(),
            new_objects: BTreeMap::from([(object(NEW), BTreeSet::from([format!("{NEW}.0")]))]),
        };
        (nodes, before, delta)
    }

    #[test]
    fn remote_missing_pairs_and_historical_files_are_exact() {
        let (nodes, before, delta) = witness();
        let after = plan_rows(&nodes, &before, &delta, id(21)).unwrap();
        assert_eq!(after.registrations.len(), 6);
        assert!(after.registrations.contains(&Registration {
            message: None,
            ..before.registrations[0].clone()
        }));
        assert!(after.registrations.contains(&Registration {
            message: None,
            ..before.registrations[1].clone()
        }));
        assert!(after.registrations.contains(&before.registrations[2]));
        assert!(before.files.iter().all(|entry| after.files.contains(entry)));
        assert!(after.files.contains(&file(11, 3, &format!("{OBJECT}.2"))));
        assert!(after.files.contains(&file(12, 1, &format!("{OBJECT}.2"))));
        let missing = after
            .registrations
            .iter()
            .find(|r| r.node == id(3) && r.object == object(OBJECT))
            .unwrap();
        let names: Vec<_> = after
            .files
            .iter()
            .filter(|f| f.registration == missing.id)
            .map(|f| (&f.key, f.file.as_str()))
            .collect();
        assert_eq!(
            names,
            vec![
                (&0u32.to_be_bytes(), format!("{OBJECT}.2").as_str()),
                (&1u32.to_be_bytes(), ALIAS)
            ]
        );
        let added = after
            .registrations
            .iter()
            .filter(|r| r.object == object(NEW))
            .collect::<Vec<_>>();
        assert_eq!(
            added.iter().map(|r| r.node).collect::<BTreeSet<_>>(),
            BTreeSet::from([id(2), id(3)])
        );
        assert!(added.iter().all(|r| r.message.is_none()));
        assert_eq!(plan_rows(&nodes, &after, &delta, id(21)).unwrap(), after);
    }

    #[test]
    fn conflicting_or_unbound_registration_preimages_are_refused() {
        let (nodes, before, delta) = witness();
        let mut orphan = before.clone();
        orphan.files.push(file(90, 0, ALIAS));
        assert!(plan_rows(&nodes, &orphan, &delta, id(21)).is_err());
        let mut duplicate = before.clone();
        duplicate.registrations.push(Registration {
            id: id(80),
            ..before.registrations[1].clone()
        });
        assert!(plan_rows(&nodes, &duplicate, &delta, id(21)).is_err());
        let mut unknown = before.clone();
        unknown.registrations[0].node = id(80);
        assert!(plan_rows(&nodes, &unknown, &delta, id(21)).is_err());
        let mut marked = nodes.clone();
        marked[0].nodes[2].marked = true;
        assert!(plan_rows(&marked, &before, &delta, id(21)).is_err());
        let mut stale = nodes;
        stale[0].nodes[0].predefined = id(8);
        assert!(plan_rows(&stale, &before, &delta, id(21)).is_err());
    }
}
