//! New rows in a staged configuration: a form or a template an existing
//! object gains, and body rows an existing object gains.
//!
//! Moving such rows into `Config` is the same `INSERT ... SELECT` as for any
//! other row; what the native apply adds around them (measured on 8.3.27.2214,
//! `docs/apply/own-apply.md`):
//!
//! - the owner's descriptor, staged with the new uuid in the list of its
//!   forms or templates, is replaced like any staged row;
//! - every new object is registered in `_ConfigChngR` for each ordinary
//!   exchange-plan node (not for the plan's own node), with no message number
//!   yet, and its body files are listed in `_ConfigChngR_ExtProps`;
//! - a new body row of an existing object is appended to that object's list
//!   in `_ConfigChngR_ExtProps`;
//! - the main search-information row (`Params`, [`super::si`]) gains a record
//!   per new object, and its `siVersions` entry a new version.
//!
//! [`analyze`] finds all of it, or says why it cannot: whatever is not one of
//! these shapes is a blocker, so that the platform's own apply does it.

use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::{Result, anyhow};
use serde::Serialize;
use uuid::Uuid;

use crate::metadata_model::brace::{Brace, parse_row};
use crate::metadata_model::export::names::{OwnedGroup, owned_groups, remove_owned};
use crate::metadata_model::root::export::{remove_root_collection_members, root_collection_groups};
use crate::sql::{SqlClient, SqlParam, SqlValue};
use ibcmd_schema::metadata_kind::{
    ADMITTED_ROOT_KINDS, CacheBackedNonStorageKind, FORM_KIND, TEMPLATE_BODY_SUFFIX,
    embedded_si_child_classes, is_admitted_new_object_kind, new_object_body_policy,
};

use self::derived_caches::{self as objects_caches, DerivedCacheDelta};
use super::gate::GateBlocker;
use super::model::{RowMeta, RowName, classify_name, quote_ident};
use super::si::{self, Insertion, NewRecord};
use super::sqlgen::ParamsRewrite;
use super::versions::{deflate_row, inflate_row, strip_bom};

const DESCRIPTOR_PATTERN: &str = "________-____-____-____-____________";

/// A new form or template.
#[derive(Debug, Clone, Serialize)]
pub struct NewObject {
    pub uuid: String,
    pub kind: &'static str,
    pub owner: String,
    pub name: String,
    /// The names of its body rows, in the order their files are registered.
    pub bodies: Vec<String>,
}

/// A body row an existing object gains.
#[derive(Debug, Clone, Serialize)]
pub struct NewBody {
    pub object: String,
    pub file_name: String,
}

/// An exchange-plan node changes are registered for.
#[derive(Debug, Clone, Serialize)]
pub struct RegistrationNode {
    /// The exchange plan's number: `_NodeTRef` as an integer, `_Node<plan>` is its node table.
    pub plan: i64,
    /// `_NodeTRef`, 4 bytes as hex.
    pub type_ref: String,
    /// `_NodeRRef`, 16 bytes as hex.
    pub reference: String,
}

/// What the staged new rows need beyond being moved.
#[derive(Debug, Default)]
pub struct NewObjects {
    pub objects: Vec<NewObject>,
    pub bodies: Vec<NewBody>,
    /// Owner descriptors that differ from the active ones by the added
    /// references only.
    pub owners: HashSet<String>,
    /// Lower-cased names of every new row that is accepted.
    pub rows: HashSet<String>,
    /// Kind of every new object, by uuid (for the gate's role check).
    pub kinds: HashMap<String, &'static str>,
    pub nodes: Vec<RegistrationNode>,
    /// The `Params` rows the search-information edit rewrites.
    pub search_info: Vec<ParamsRewrite>,
    /// Records the search-information edit adds.
    pub search_info_records: usize,
}

impl NewObjects {
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty() && self.bodies.is_empty()
    }
}

#[derive(Debug, Default)]
pub struct Analysis {
    pub new: NewObjects,
    pub blockers: Vec<GateBlocker>,
}

pub struct AnalysisInput<'a> {
    pub client: &'a dyn SqlClient,
    pub database: &'a str,
    pub staged: &'a [RowMeta],
    /// The `Config` rows that share a name with a staged row, by lower-cased
    /// (name, part).
    pub active: &'a HashMap<(String, i32), RowMeta>,
    pub has_change_registrations: bool,
}

/// An embedded child record (e.g. `HTTPService` `URLTemplate`/`Method` or
/// `WebService` `Operation`/`Parameter`) carried inside its parent descriptor.
#[derive(Debug)]
pub(super) struct DescribedChild {
    uuid: String,
    parent: String,
    class: &'static str,
    name: String,
    synonyms: Vec<(String, String)>,
}

/// What the header of an object's descriptor says.
#[derive(Debug)]
pub(super) struct Described {
    pub(super) name: String,
    synonyms: Vec<(String, String)>,
    /// A form's first flag after the header (`0` or `1`).
    form_flag: Option<u8>,
    /// Embedded child records in pre-order (`URLTemplate` -> `Method`, `Operation` -> `Parameter`).
    children: Vec<DescribedChild>,
    /// Derived `Params/*.si` cache updates for cache-backed non-storage kinds.
    derived: Option<DerivedCacheDelta>,
}

fn is_header(node: &Brace) -> bool {
    let Some(members) = node.as_list() else {
        return false;
    };
    members.len() == 9
        && members.first().and_then(Brace::as_atom) == Some("3")
        && members
            .get(1)
            .and_then(Brace::as_list)
            .is_some_and(|identity| {
                identity.len() == 3 && identity.get(1).and_then(Brace::as_atom) == Some("0")
            })
        && members.get(2).and_then(Brace::as_str).is_some()
}

/// The object's own header and the list it stands in, with its index there.
fn find_header(node: &Brace) -> Option<(&[Brace], usize)> {
    let members = node.as_list()?;
    if let Some(index) = members.iter().position(is_header) {
        return Some((members, index));
    }
    members.iter().find_map(find_header)
}

/// Counts how many standard object headers appear anywhere in the descriptor.
fn count_headers(node: &Brace) -> usize {
    let Some(members) = node.as_list() else {
        return 0;
    };
    if is_header(node) {
        return 1;
    }
    members.iter().map(count_headers).sum()
}

type ParsedHeaderFields = (String, String, Vec<(String, String)>);

/// Parses `(uuid, name, synonyms)` from a verified `{3, {1, 0, <uuid>}, "Name", {N, ...}, ...}` header.
fn parse_header_fields(header: &[Brace]) -> std::result::Result<ParsedHeaderFields, String> {
    let identity = header[1].as_list().expect("a header names its id");
    let header_uuid = identity[2]
        .as_atom()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let name = header[2].as_str().unwrap_or_default().to_owned();
    if name.is_empty() || name.contains('"') {
        return Err(format!("the object's name {name:?} cannot be listed"));
    }
    let block = header[3]
        .as_list()
        .ok_or_else(|| "the header has no synonym list".to_owned())?;
    let count = block
        .first()
        .and_then(Brace::as_atom)
        .and_then(|value| value.parse::<usize>().ok())
        .ok_or_else(|| "the synonym list has no count".to_owned())?;
    if block.len() != 1 + 2 * count {
        return Err("the synonym list is not (language, text) pairs".to_owned());
    }
    let mut synonyms = Vec::new();
    for pair in block[1..].chunks(2) {
        match (pair[0].as_str(), pair[1].as_str()) {
            (Some(language), Some(text)) => {
                synonyms.push((language.to_owned(), text.replace('"', "\"\"")))
            }
            _ => return Err("the synonym list is not (language, text) pairs".to_owned()),
        }
    }
    Ok((header_uuid, name, synonyms))
}

/// Finds a `{class_id, count, item_0, ..., item_{count-1}}` embedded child
/// collection anywhere under `node`.
fn find_embedded_collection<'a>(node: &'a Brace, class_id: &str) -> Option<&'a [Brace]> {
    let members = node.as_list()?;
    if members.len() >= 2
        && members[0].as_atom() == Some(class_id)
        && let Some(count) = members[1]
            .as_atom()
            .and_then(|value| value.parse::<usize>().ok())
        && count == members.len() - 2
    {
        return Some(&members[2..]);
    }
    members
        .iter()
        .find_map(|child| find_embedded_collection(child, class_id))
}

/// Extracts pre-order embedded child and grandchild search-information records
/// from an `HTTPService` or `WebService` descriptor.
fn extract_embedded_children(
    tree: &Brace,
    parent_uuid: &str,
    child_class: &'static str,
    grandchild_class: &'static str,
) -> std::result::Result<Vec<DescribedChild>, String> {
    let mut out = Vec::new();
    let Some(items) = find_embedded_collection(tree, child_class) else {
        return Ok(out);
    };
    for item in items {
        let (child_members, child_idx) = find_header(item)
            .ok_or_else(|| "an embedded child entry has no object header".to_owned())?;
        let child_header = child_members[child_idx]
            .as_list()
            .expect("a header is a list");
        let (child_uuid, child_name, child_synonyms) = parse_header_fields(child_header)?;
        out.push(DescribedChild {
            uuid: child_uuid.clone(),
            parent: parent_uuid.to_owned(),
            class: child_class,
            name: child_name,
            synonyms: child_synonyms,
        });
        if let Some(grandchildren) = find_embedded_collection(item, grandchild_class) {
            for gc in grandchildren {
                let (gc_members, gc_idx) = find_header(gc).ok_or_else(|| {
                    "an embedded grandchild entry has no object header".to_owned()
                })?;
                let gc_header = gc_members[gc_idx].as_list().expect("a header is a list");
                let (gc_uuid, gc_name, gc_synonyms) = parse_header_fields(gc_header)?;
                out.push(DescribedChild {
                    uuid: gc_uuid,
                    parent: child_uuid.clone(),
                    class: grandchild_class,
                    name: gc_name,
                    synonyms: gc_synonyms,
                });
            }
        }
    }
    Ok(out)
}

#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn describe(
    kind: &str,
    uuid: &str,
    plain: &[u8],
) -> std::result::Result<Described, String> {
    describe_with_bodies(kind, uuid, plain, &[])
}

pub(super) fn describe_with_bodies(
    kind: &str,
    uuid: &str,
    plain: &[u8],
    body_suffixes: &[&str],
) -> std::result::Result<Described, String> {
    let tree =
        parse_row(plain).map_err(|error| format!("the descriptor does not parse: {error}"))?;
    let (members, index) =
        find_header(&tree).ok_or_else(|| "the descriptor has no object header".to_owned())?;
    let header = members[index].as_list().expect("a header is a list");
    let (header_uuid, name, synonyms) = parse_header_fields(header)?;
    if header_uuid != uuid {
        return Err(format!(
            "the descriptor's own header carries the id {header_uuid}, not the row's name"
        ));
    }
    let children = if let Some((child_class, grandchild_class)) = embedded_si_child_classes(kind) {
        extract_embedded_children(&tree, uuid, child_class, grandchild_class)?
    } else {
        Vec::new()
    };
    if count_headers(&tree) != 1 + children.len() {
        return Err(
            "the new object descriptor contains nested child objects whose search-information records are not yet generated by own apply"
                .to_owned(),
        );
    }
    let form_flag = if kind == FORM_KIND {
        match members
            .get(index + 1)
            .and_then(Brace::as_atom)
            .and_then(|flag| flag.parse::<u8>().ok())
        {
            Some(flag @ (0 | 1)) => Some(flag),
            _ => return Err("a form's descriptor has no 0/1 flag behind its header".to_owned()),
        }
    } else {
        None
    };
    let derived = match CacheBackedNonStorageKind::from_kind(kind) {
        Some(cache_kind) => Some(objects_caches::extract(
            cache_kind,
            uuid,
            &tree,
            body_suffixes,
        )?),
        None => None,
    };
    Ok(Described {
        name,
        synonyms,
        form_flag,
        children,
        derived,
    })
}

/// The owner side of new objects: how its staged descriptor differs from the
/// active one.
struct OwnerDelta {
    staged_groups: Vec<OwnedGroup>,
    /// `(uuid, class, kind)` of every object the staged descriptor adds.
    added: Vec<(String, String, &'static str)>,
}

fn owner_groups(row: &Brace) -> Vec<OwnedGroup> {
    let root_groups = root_collection_groups(row);
    if !root_groups.is_empty() {
        return root_groups;
    }
    owned_groups(row)
}

fn blocker(blockers: &mut Vec<GateBlocker>, row: &str, reason: impl Into<String>) {
    blockers.push(GateBlocker {
        row: row.to_owned(),
        reason: reason.into(),
    });
}

fn read_blob(
    client: &dyn SqlClient,
    database: &str,
    table: &str,
    name: &str,
) -> Result<Option<Vec<u8>>> {
    let db = quote_ident(database)?;
    let value = client.query_scalar(
        &format!("SELECT BinaryData FROM {db}.dbo.{table} WHERE FileName = @P1 AND PartNo = 0"),
        &[SqlParam::Text(name)],
    )?;
    match value {
        None => Ok(None),
        Some(SqlValue::Binary(bytes)) => Ok(Some(bytes)),
        Some(other) => Err(anyhow!("{table}.{name} is not binary: {other:?}")),
    }
}

pub fn analyze(input: &AnalysisInput<'_>) -> Result<Analysis> {
    let mut analysis = Analysis::default();
    let mut new_descriptors: Vec<&RowMeta> = Vec::new();
    let mut new_bodies: Vec<(&RowMeta, String, String)> = Vec::new();
    for row in input.staged {
        if row.part != 0 || input.active.contains_key(&row.key()) {
            continue;
        }
        match classify_name(&row.name) {
            RowName::Descriptor(_) => new_descriptors.push(row),
            RowName::Body { owner, suffix } => {
                new_bodies.push((row, owner.to_ascii_lowercase(), suffix.to_owned()))
            }
            // Service rows and unknown names are the gate's to refuse.
            RowName::Service(_) | RowName::Other => {}
        }
    }
    if new_descriptors.is_empty() && new_bodies.is_empty() {
        return Ok(analysis);
    }
    let client = input.client;
    let db = quote_ident(input.database)?;
    let mut blockers: Vec<GateBlocker> = Vec::new();

    let new_uuids: HashSet<String> = new_descriptors
        .iter()
        .map(|row| row.name.to_ascii_lowercase())
        .collect();

    // The staged descriptors that name a new uuid are the candidate owners;
    // the new descriptors themselves are read here as well.
    let mut owner_texts: Vec<(String, Vec<u8>)> = Vec::new();
    let mut new_texts: HashMap<String, Vec<u8>> = HashMap::new();
    if !new_uuids.is_empty() {
        client.read_rows(
            &format!(
                "SELECT FileName, BinaryData FROM {db}.dbo.ConfigSave WHERE PartNo = 0 AND FileName LIKE N'{DESCRIPTOR_PATTERN}'"
            ),
            &[],
            &mut |mut row| {
                let name = row.take_text(0)?.to_ascii_lowercase();
                let bytes = row.take_binary(1)?;
                let Ok(plain) = inflate_row(&bytes) else {
                    return Ok(());
                };
                let text = String::from_utf8_lossy(strip_bom(&plain)).to_ascii_lowercase();
                if new_uuids.contains(&name) {
                    if new_uuids
                        .iter()
                        .any(|other| *other != name && text.contains(other.as_str()))
                    {
                        new_texts.insert(name.clone(), Vec::new());
                    } else {
                        new_texts.insert(name, plain);
                    }
                } else if new_uuids.iter().any(|uuid| text.contains(uuid.as_str())) {
                    owner_texts.push((name, plain));
                }
                Ok(())
            },
        )?;
    }

    // Owners: the staged descriptor must be the active one plus references.
    let mut owner_deltas: BTreeMap<String, OwnerDelta> = BTreeMap::new();
    let mut claims: HashMap<String, Vec<String>> = HashMap::new();
    for (owner, staged_plain) in &owner_texts {
        let Some(active_plain) = read_blob(client, input.database, "Config", owner)? else {
            blocker(
                &mut blockers,
                owner,
                "a new object is listed by a descriptor that is itself new: only a form or a template of an existing object can be added",
            );
            continue;
        };
        let (Ok(staged_tree), Ok(active_tree)) = (
            parse_row(staged_plain),
            inflate_row(&active_plain).and_then(|plain| parse_row(&plain)),
        ) else {
            blocker(&mut blockers, owner, "a descriptor that does not parse");
            continue;
        };
        let staged_groups = owner_groups(&staged_tree);
        let active_groups = owner_groups(&active_tree);
        let active_members: HashSet<(String, String)> = active_groups
            .iter()
            .flat_map(|group| {
                group
                    .members
                    .iter()
                    .map(|member| (group.class.clone(), member.clone()))
            })
            .collect();
        let staged_members: HashSet<(String, String)> = staged_groups
            .iter()
            .flat_map(|group| {
                group
                    .members
                    .iter()
                    .map(|member| (group.class.clone(), member.clone()))
            })
            .collect();
        if active_members.difference(&staged_members).next().is_some() {
            blocker(
                &mut blockers,
                owner,
                "the staged descriptor no longer lists an object the active one lists",
            );
            continue;
        }
        let mut added = Vec::new();
        let mut ok = true;
        for group in &staged_groups {
            for member in &group.members {
                if active_members.contains(&(group.class.clone(), member.clone())) {
                    continue;
                }
                if !new_uuids.contains(member) {
                    blocker(
                        &mut blockers,
                        owner,
                        format!(
                            "the staged descriptor lists {member}, which is neither in Config nor a new row"
                        ),
                    );
                    ok = false;
                    continue;
                }
                if !is_admitted_new_object_kind(group.kind) {
                    blocker(
                        &mut blockers,
                        member,
                        format!(
                            "a new {}: only a new form, template or supported non-storage object is supported",
                            group.kind.to_lowercase()
                        ),
                    );
                    ok = false;
                    continue;
                }
                added.push((member.clone(), group.class.clone(), group.kind));
            }
        }
        if !ok {
            continue;
        }
        let mut stripped = staged_tree.clone();
        let added_set: HashSet<String> = added.iter().map(|(uuid, _, _)| uuid.clone()).collect();
        if !root_collection_groups(&staged_tree).is_empty() {
            remove_root_collection_members(&mut stripped, &added_set, ADMITTED_ROOT_KINDS);
        } else {
            remove_owned(&mut stripped, &added_set);
        }
        if stripped != active_tree {
            blocker(
                &mut blockers,
                owner,
                "the descriptor changes more than the list of its admitted new objects: a metadata change, possibly structural",
            );
            continue;
        }
        for (uuid, _, _) in &added {
            claims.entry(uuid.clone()).or_default().push(owner.clone());
        }
        owner_deltas.insert(
            owner.clone(),
            OwnerDelta {
                staged_groups,
                added,
            },
        );
    }

    // The new objects.
    let mut objects: Vec<NewObject> = Vec::new();
    let mut described: HashMap<String, Described> = HashMap::new();
    let mut group_of: HashMap<String, (String, String)> = HashMap::new(); // uuid -> (owner, class)
    let mut sorted_new: Vec<&RowMeta> = new_descriptors.clone();
    sorted_new.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
    });
    for row in sorted_new {
        let uuid = row.name.to_ascii_lowercase();
        let owners = claims.get(&uuid).cloned().unwrap_or_default();
        let [owner] = owners.as_slice() else {
            blocker(
                &mut blockers,
                &row.name,
                if owners.is_empty() {
                    "a new object that no staged descriptor of an existing object lists".to_owned()
                } else {
                    format!("a new object listed by {} descriptors", owners.len())
                },
            );
            continue;
        };
        let delta = &owner_deltas[owner];
        let (_, class, kind) = delta
            .added
            .iter()
            .find(|(member, _, _)| *member == uuid)
            .expect("a claimed object is in the delta")
            .clone();
        let Some(plain) = new_texts.get(&uuid).filter(|plain| !plain.is_empty()) else {
            blocker(
                &mut blockers,
                &row.name,
                "the new object's descriptor names another new object",
            );
            continue;
        };
        let mut bodies: Vec<(&RowMeta, &str)> = new_bodies
            .iter()
            .filter(|(_, body_owner, _)| *body_owner == uuid)
            .map(|(row, _, suffix)| (*row, suffix.as_str()))
            .collect();
        bodies.sort_by_key(|(_, suffix)| suffix.to_owned());
        let (allowed, require_zero) = new_object_body_policy(kind);
        let suffixes: Vec<&str> = bodies.iter().map(|(_, suffix)| *suffix).collect();
        if (require_zero && !suffixes.contains(&TEMPLATE_BODY_SUFFIX))
            || suffixes.iter().any(|suffix| !allowed.contains(suffix))
        {
            let expected = if allowed.is_empty() {
                "no body rows are expected".to_owned()
            } else if require_zero {
                format!("only {allowed:?} (with .0) are supported")
            } else {
                format!("only {allowed:?} (optional) are supported")
            };
            blocker(
                &mut blockers,
                &row.name,
                format!(
                    "a new {} with the body rows {:?}: {expected}",
                    kind.to_lowercase(),
                    suffixes,
                ),
            );
            continue;
        }
        let info = match describe_with_bodies(kind, &uuid, plain, &suffixes) {
            Ok(info) => info,
            Err(reason) => {
                blocker(&mut blockers, &row.name, reason);
                continue;
            }
        };
        group_of.insert(uuid.clone(), (owner.clone(), class));
        objects.push(NewObject {
            uuid: uuid.clone(),
            kind,
            owner: owner.clone(),
            name: info.name.clone(),
            bodies: bodies.iter().map(|(row, _)| row.name.clone()).collect(),
        });
        described.insert(uuid, info);
    }
    // New body rows of existing objects.
    let mut appended: Vec<NewBody> = Vec::new();
    let leftover_bodies: Vec<&(&RowMeta, String, String)> = new_bodies
        .iter()
        .filter(|(_, owner, _)| !new_uuids.contains(owner))
        .collect();
    if !leftover_bodies.is_empty() {
        let mut existing: HashSet<String> = HashSet::new();
        let owners: Vec<String> = leftover_bodies
            .iter()
            .map(|(_, owner, _)| owner.clone())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        for chunk in owners.chunks(400) {
            let placeholders = (1..=chunk.len())
                .map(|index| format!("@P{index}"))
                .collect::<Vec<_>>()
                .join(", ");
            let params: Vec<SqlParam<'_>> = chunk
                .iter()
                .map(|owner| SqlParam::Text(owner.as_str()))
                .collect();
            client.read_rows(
                &format!(
                    "SELECT FileName FROM {db}.dbo.Config WHERE PartNo = 0 AND FileName IN ({placeholders})"
                ),
                &params,
                &mut |row| {
                    existing.insert(row.text(0)?.to_ascii_lowercase());
                    Ok(())
                },
            )?;
        }
        let mut registered: HashSet<String> = HashSet::new();
        if input.has_change_registrations {
            for chunk in owners.chunks(400) {
                // `_MDObjID` is the id in the platform's byte order.
                let literals = chunk
                    .iter()
                    .filter_map(|owner| Uuid::parse_str(owner).ok())
                    .map(|uuid| format!("0x{}", super::model::hex_upper(&uuid.to_bytes_le())))
                    .collect::<Vec<_>>();
                if literals.is_empty() {
                    continue;
                }
                client.read_rows(
                    &format!(
                        "SELECT DISTINCT CONVERT(varchar(32), _MDObjID, 2) FROM {db}.dbo._ConfigChngR WHERE _MDObjID IN ({})",
                        literals.join(", ")
                    ),
                    &[],
                    &mut |row| {
                        registered.insert(row.text(0)?.to_ascii_uppercase());
                        Ok(())
                    },
                )?;
            }
        }
        let mut per_owner: HashMap<&str, usize> = HashMap::new();
        for (row, owner, _) in &leftover_bodies {
            *per_owner.entry(owner.as_str()).or_default() += 1;
            if !existing.contains(owner) {
                blocker(
                    &mut blockers,
                    &row.name,
                    "a new body row of an object without a descriptor row of its own (a nested object or the configuration): its change registration belongs to another object",
                );
                continue;
            }
            if !input.has_change_registrations {
                blocker(
                    &mut blockers,
                    &row.name,
                    "a new body row, and the database keeps no change registrations to extend",
                );
                continue;
            }
            let id = Uuid::parse_str(owner)
                .map(|uuid| super::model::hex_upper(&uuid.to_bytes_le()))
                .unwrap_or_default();
            if !registered.contains(&id) {
                blocker(
                    &mut blockers,
                    &row.name,
                    "a new body row of an object that no exchange-plan node has registered",
                );
                continue;
            }
            appended.push(NewBody {
                object: owner.clone(),
                file_name: row.name.clone(),
            });
        }
        for body in &appended {
            if per_owner[body.object.as_str()] > 1 {
                blocker(
                    &mut blockers,
                    &body.file_name,
                    "several new body rows of one object: the order of their registration is not known",
                );
            }
        }
    }

    // Change registrations need the nodes.
    let mut nodes = Vec::new();
    if input.has_change_registrations && (!objects.is_empty() || !appended.is_empty()) {
        match registration_nodes(client, &db) {
            Ok(found) => nodes = found,
            Err(reason) => {
                for object in &objects {
                    blocker(&mut blockers, &object.uuid, reason.clone());
                }
                objects.clear();
            }
        }
    }

    // The search information.
    let mut search_info = Vec::new();
    let mut search_info_records = 0;
    if !objects.is_empty() {
        match plan_search_info(client, &db, &objects, &described, &group_of, &owner_deltas) {
            Ok((rewrites, records)) => {
                search_info = rewrites;
                search_info_records = records;
            }
            Err(reason) => {
                for object in &objects {
                    blocker(&mut blockers, &object.uuid, reason.to_string());
                }
                objects.clear();
            }
        }
    }

    let mut rows: HashSet<String> = HashSet::new();
    for object in &objects {
        rows.insert(object.uuid.clone());
        for body in &object.bodies {
            rows.insert(body.to_ascii_lowercase());
        }
    }
    for body in &appended {
        rows.insert(body.file_name.to_ascii_lowercase());
    }
    let owners: HashSet<String> = objects.iter().map(|object| object.owner.clone()).collect();
    let kinds = objects
        .iter()
        .map(|object| (object.uuid.clone(), object.kind))
        .collect();
    analysis.new = NewObjects {
        objects,
        bodies: appended,
        owners,
        rows,
        kinds,
        nodes,
        search_info,
        search_info_records,
    };
    analysis.blockers = blockers;
    Ok(analysis)
}

/// The nodes changes are registered for: every node of an exchange plan that already registers
/// changes and is not the plan's own node -- **including the nodes that have no row in the
/// register** (a node with an initial image has none; the native apply inserts the rows).
pub(super) fn registration_nodes(
    client: &dyn SqlClient,
    db: &str,
) -> std::result::Result<Vec<RegistrationNode>, String> {
    let failed =
        |error: anyhow::Error| format!("the change-registration nodes cannot be read: {error}");
    let mut seen: Vec<(i64, String, String)> = Vec::new();
    client
        .read_rows(
            &format!(
                "SELECT DISTINCT CONVERT(bigint, CONVERT(int, _NodeTRef)), CONVERT(varchar(8), _NodeTRef, 2), CONVERT(varchar(32), _NodeRRef, 2) FROM {db}.dbo._ConfigChngR ORDER BY 1, 3"
            ),
            &[],
            &mut |row| {
                seen.push((
                    row.i64(0)?,
                    row.text(1)?.to_ascii_uppercase(),
                    row.text(2)?.to_ascii_uppercase(),
                ));
                Ok(())
            },
        )
        .map_err(failed)?;
    if seen.is_empty() {
        return Err("no node registers changes yet".to_owned());
    }
    let mut nodes = Vec::new();
    let mut tables: HashMap<i64, HashMap<String, (bool, bool)>> = HashMap::new();
    for (plan, _, _) in &seen {
        if tables.contains_key(plan) {
            continue;
        }
        let table = format!("_Node{plan}");
        let present = client
            .query_scalar(
                &format!("SELECT CASE WHEN OBJECT_ID(N'{db}.dbo.{table}', N'U') IS NULL THEN 0 ELSE 1 END"),
                &[],
            )
            .map_err(failed)?;
        if !matches!(present, Some(SqlValue::Int(1))) {
            return Err(format!(
                "the exchange plan {plan} has no node table {table}"
            ));
        }
        let mut map = HashMap::new();
        client
            .read_rows(
                &format!(
                    "SELECT CONVERT(varchar(32), _IDRRef, 2), CASE WHEN _PredefinedID = 0x00000000000000000000000000000000 THEN 0 ELSE 1 END, CONVERT(int, _Marked) FROM {db}.dbo.{table}"
                ),
                &[],
                &mut |row| {
                    map.insert(
                        row.text(0)?.to_ascii_uppercase(),
                        (row.i64(1)? == 1, row.i64(2)? != 0),
                    );
                    Ok(())
                },
            )
            .map_err(failed)?;
        tables.insert(*plan, map);
    }
    // every registered node must be in its plan's node table
    for (plan, _, reference) in &seen {
        if !tables[plan].contains_key(reference) {
            return Err(format!(
                "a registered node {reference} of the exchange plan {plan} has no row in its node table"
            ));
        }
    }
    // the nodes of each plan, the registered ones and the ones without rows
    let mut plan_types: Vec<(i64, String)> = Vec::new();
    for (plan, type_ref, _) in &seen {
        if !plan_types.iter().any(|(known, _)| known == plan) {
            plan_types.push((*plan, type_ref.clone()));
        }
    }
    for (plan, type_ref) in plan_types {
        let mut references: Vec<(&String, &(bool, bool))> = tables[&plan].iter().collect();
        references.sort();
        for (reference, (is_own_node, marked)) in references {
            if *is_own_node {
                continue;
            }
            if *marked {
                return Err(format!(
                    "the node {reference} is marked for deletion: whether it registers changes is unknown"
                ));
            }
            nodes.push(RegistrationNode {
                plan,
                type_ref: type_ref.clone(),
                reference: reference.clone(),
            });
        }
    }
    Ok(nodes)
}

/// The rewrites of the main search-information row and of `siVersions`.
fn plan_search_info(
    client: &dyn SqlClient,
    db: &str,
    objects: &[NewObject],
    described: &HashMap<String, Described>,
    group_of: &HashMap<String, (String, String)>,
    owner_deltas: &BTreeMap<String, OwnerDelta>,
) -> Result<(Vec<ParamsRewrite>, usize)> {
    let owners: HashSet<&str> = objects.iter().map(|object| object.owner.as_str()).collect();
    struct SiRow {
        name: String,
        data_size: i64,
        sha256: String,
        plain: Vec<u8>,
    }
    let mut candidates: Vec<(SiRow, si::SiMain)> = Vec::new();
    client.read_rows(
        &format!(
            "SELECT FileName, CONVERT(bigint, DataSize), CONVERT(varchar(64), HASHBYTES('SHA2_256', BinaryData), 2), BinaryData FROM {db}.dbo.Params WHERE PartNo = 0 AND FileName LIKE N'%.si'"
        ),
        &[],
        &mut |mut row| {
            let name = row.take_text(0)?;
            let data_size = row.i64(1)?;
            let sha256 = row.text(2)?.to_ascii_uppercase();
            let bytes = row.take_binary(3)?;
            let Ok(plain) = inflate_row(&bytes) else {
                return Ok(());
            };
            let Ok(main) = si::parse(&plain) else {
                return Ok(());
            };
            if owners.iter().all(|owner| main.index_of(owner).is_some()) {
                candidates.push((
                    SiRow {
                        name,
                        data_size,
                        sha256,
                        plain,
                    },
                    main,
                ));
            }
            Ok(())
        },
    )?;
    let [(row, main)] = candidates.as_slice() else {
        anyhow::bail!(
            "{} search-information rows list the owners of the new objects (exactly one is expected)",
            candidates.len()
        );
    };
    let extra_parts = client.query_scalar(
        &format!("SELECT COUNT_BIG(*) FROM {db}.dbo.Params WHERE FileName = @P1 AND PartNo <> 0"),
        &[SqlParam::Text(&row.name)],
    )?;
    if !matches!(extra_parts, Some(SqlValue::Int(0))) {
        anyhow::bail!("the search-information row {} has several parts", row.name);
    }

    // Where each new record (and any embedded child subtree) goes.
    let mut occupied: HashSet<String> = main
        .records
        .iter()
        .map(|record| record.uuid.to_ascii_lowercase())
        .chain(objects.iter().map(|object| object.uuid.clone()))
        .collect();
    let mut pending: BTreeMap<usize, Vec<(usize, Vec<NewRecord>)>> = BTreeMap::new();
    for (owner, delta) in owner_deltas {
        for group in &delta.staged_groups {
            let new_in_group: Vec<&str> = group
                .members
                .iter()
                .filter(|member| {
                    objects
                        .iter()
                        .any(|object| object.uuid == **member && object.owner == *owner)
                })
                .map(String::as_str)
                .collect();
            if new_in_group.is_empty() {
                continue;
            }
            let kind = main.kind_of_class(&group.class).ok_or_else(|| {
                anyhow!(
                    "the search information has no class {} for the {} the owner gains",
                    group.class,
                    group.kind.to_lowercase()
                )
            })?;
            // The listed members the row already holds, in list order, must be
            // in the same order there.
            let mut known: Vec<(usize, &str)> = Vec::new();
            for (position, member) in group.members.iter().enumerate() {
                if new_in_group.contains(&member.as_str()) {
                    continue;
                }
                if main.index_of(member).is_some() {
                    known.push((position, member.as_str()));
                }
            }
            for pair in known.windows(2) {
                let (a, b) = (
                    main.index_of(pair[0].1).expect("known"),
                    main.index_of(pair[1].1).expect("known"),
                );
                anyhow::ensure!(
                    a < b,
                    "the search information lists {} and {} in another order than the descriptor",
                    pair[0].1,
                    pair[1].1
                );
            }
            for member in &new_in_group {
                let position = group
                    .members
                    .iter()
                    .position(|listed| listed == member)
                    .expect("a new member is listed");
                let previous = known
                    .iter()
                    .rev()
                    .find(|(known_position, _)| *known_position < position)
                    .map(|(_, uuid)| *uuid);
                let next = known
                    .iter()
                    .find(|(known_position, _)| *known_position > position)
                    .map(|(_, uuid)| *uuid);
                let at = main.place(owner, kind, previous, next)?;
                let info = &described[*member];
                let object = objects
                    .iter()
                    .find(|object| object.uuid == *member)
                    .expect("a new member is an object");
                let flags = if let Some(derived) = &info.derived {
                    derived.si_flags
                } else if object.kind == FORM_KIND {
                    (info.form_flag.unwrap_or(0), 0)
                } else {
                    (0, 0)
                };
                debug_assert_eq!(group_of[*member].0, *owner);
                let mut subtree = Vec::with_capacity(1 + info.children.len());
                subtree.push(NewRecord {
                    uuid: (*member).to_owned(),
                    parent: owner.clone(),
                    kind,
                    name: info.name.clone(),
                    synonyms: info.synonyms.clone(),
                    flags,
                });
                for child in &info.children {
                    anyhow::ensure!(
                        occupied.insert(child.uuid.clone()),
                        "embedded child {} ({}) collides with an existing or duplicate search-information UUID",
                        child.name,
                        child.uuid,
                    );
                    let child_kind = main.kind_of_class(child.class).ok_or_else(|| {
                        anyhow!(
                            "the search information has no class {} for the embedded child {} of {}",
                            child.class,
                            child.name,
                            info.name,
                        )
                    })?;
                    subtree.push(NewRecord {
                        uuid: child.uuid.clone(),
                        parent: child.parent.clone(),
                        kind: child_kind,
                        name: child.name.clone(),
                        synonyms: child.synonyms.clone(),
                        flags: (0, 0),
                    });
                }
                pending.entry(at).or_default().push((position, subtree));
            }
        }
    }
    let placed_objects: usize = pending.values().map(Vec::len).sum();
    anyhow::ensure!(
        placed_objects == objects.len(),
        "{} of {} new objects could be placed",
        placed_objects,
        objects.len()
    );
    let total: usize = pending
        .values()
        .flat_map(|items| items.iter())
        .map(|(_, subtree)| subtree.len())
        .sum();
    // Records that go to the same place keep the order of their groups (the
    // order the other owners of the kind list them), then their list order,
    // keeping each object's embedded child subtree attached right after it.
    let mut insertions: Vec<Insertion> = Vec::new();
    for (at, mut subtrees) in pending {
        if subtrees.len() > 1 {
            let first_kind = subtrees[0].1[0].kind;
            let mixed_kinds = subtrees.iter().any(|(_, sub)| sub[0].kind != first_kind);
            if mixed_kinds {
                let owner_kind = main.records[main
                    .index_of(&subtrees[0].1[0].parent)
                    .expect("a new record's owner is in the row")]
                .kind;
                let order = main.child_order(owner_kind)?;
                let mut failure = None;
                subtrees.sort_by(|(left_position, left), (right_position, right)| {
                    if left[0].kind == right[0].kind {
                        return left_position.cmp(right_position);
                    }
                    if order.contains(&(left[0].kind, right[0].kind)) {
                        std::cmp::Ordering::Less
                    } else if order.contains(&(right[0].kind, left[0].kind)) {
                        std::cmp::Ordering::Greater
                    } else {
                        failure = Some((left[0].kind, right[0].kind));
                        std::cmp::Ordering::Equal
                    }
                });
                if let Some((left, right)) = failure {
                    anyhow::bail!(
                        "the order of new children of kind {left} and {right} of one owner is unknown"
                    );
                }
            } else {
                subtrees.sort_by_key(|(position, _)| *position);
            }
        }
        insertions.push(Insertion {
            at,
            records: subtrees
                .into_iter()
                .flat_map(|(_, subtree)| subtree)
                .collect(),
        });
    }
    let new_plain = si::insert_records(&row.plain, main, &insertions)?;
    let verify = si::parse(&new_plain)?;
    anyhow::ensure!(
        verify.records.len() == main.records.len() + total,
        "the edited search information does not hold the expected number of records"
    );

    // siVersions: the edited row gets a new version.
    let versions = client.query_rows(
        &format!(
            "SELECT CONVERT(bigint, DataSize), CONVERT(varchar(64), HASHBYTES('SHA2_256', BinaryData), 2), BinaryData FROM {db}.dbo.Params WHERE FileName = N'siVersions' AND PartNo = 0"
        ),
        &[],
    )?;
    let [versions] = versions.as_slice() else {
        anyhow::bail!("Params holds no single siVersions row");
    };
    let versions_bytes = versions.binary(2)?.to_vec();
    let new_versions = si::set_si_version(&versions_bytes, &row.name, Uuid::new_v4())?;
    let deltas: Vec<&DerivedCacheDelta> = objects
        .iter()
        .filter_map(|object| described[&object.uuid].derived.as_ref())
        .collect();
    let (derived_rewrites, new_versions) = if deltas.is_empty() {
        (Vec::new(), new_versions)
    } else {
        objects_caches::plan_rewrites(client, db, &verify, owner_deltas, &deltas, new_versions)?
    };
    let mut rewrites = Vec::with_capacity(2 + derived_rewrites.len());
    rewrites.push(ParamsRewrite {
        file_name: row.name.clone(),
        old_data_size: row.data_size,
        old_sha256_hex: row.sha256.clone(),
        new_bytes: deflate_row(&new_plain)?,
        set_creation: true,
    });
    rewrites.extend(derived_rewrites);
    rewrites.push(ParamsRewrite {
        file_name: "siVersions".to_owned(),
        old_data_size: versions.i64(0)?,
        old_sha256_hex: versions.text(1)?.to_ascii_uppercase(),
        new_bytes: new_versions,
        set_creation: false,
    });
    Ok((rewrites, total))
}

mod derived_caches {

    use std::collections::{BTreeMap, BTreeSet};

    use anyhow::{Context, Result, anyhow, bail, ensure};
    use uuid::Uuid;

    use crate::metadata_model::brace::{Brace, NIL_UUID, parse_row, serialize_row};
    use crate::metadata_model::common::crlf_strings;
    use crate::metadata_model::export::names::owned_groups;
    use crate::restructure::caches::help_props::{Entry as HelpEntry, HelpProps};
    use crate::restructure::caches::order::{bucket_count, uuid_hash};
    use crate::restructure::caches::plan::rows as cache_rows;
    use crate::restructure::caches::synonyms::Synonyms;
    use crate::restructure::caches::type_index::{Entry as TypeIndexEntry, TypeIndex, TypeSlot};
    use crate::sql::{SqlClient, SqlParam, SqlValue};
    use ibcmd_restructure::service_cache::{
        CACHE_C40AAFD6, CACHE_CF8B5E0F, CACHE_E05C0074, HELP_PAGE_UUID,
        command_service_cache as cmd_layout, functional_option_cache,
        subsystem_service_cache as sub_layout,
    };
    use ibcmd_schema::metadata_kind::{
        AUXILIARY_FORM_PROPERTY_ID, COMMON_FORM_TYPE_PROPERTY_ID, CacheBackedNonStorageKind,
        DATA_PROCESSOR_CLASS, DEFAULT_FORM_PROPERTY_ID, HELP_BODY_SUFFIX_FORM,
        HELP_BODY_SUFFIX_SUBSYSTEM, HELP_LINK_PROPERTY_ID, INTEGRATION_SERVICE_CLASS,
        MAIN_DCS_PROPERTY_ID, REPORT_CLASS, SYNONYMS_EXPLANATION_SECTION,
        SYNONYMS_EXTENDED_PRESENTATION_SECTION, TYPE_REF_CLASS, WS_REFERENCE_CLASS,
    };

    use super::super::si::{self, SiMain};
    use super::super::sqlgen::ParamsRewrite;
    use super::super::versions::{deflate_row, inflate_row};
    use super::OwnerDelta;

    /// Derived-cache contributions extracted from one newly added non-storage
    /// object's descriptor and body suffix list.
    #[derive(Debug, Default)]
    pub(super) struct DerivedCacheDelta {
        pub(super) si_flags: (u8, u8),
        pub(super) help_props: Vec<HelpEntry>,
        pub(super) command_props: Vec<HelpEntry>,
        /// `(fo_uuid, content_target_uuids)` for `CACHE_CF8B5E0F`.
        pub(super) fo_content: Vec<(String, Vec<String>)>,
        /// `(subsystem_uuid, content_member_uuids, use_one_command)` for `CACHE_C40AAFD6`.
        pub(super) subsystem_content: Vec<(String, Vec<String>, bool)>,
        /// `(section_index, owner_uuid, cache_localized_brace)` for `SYNONYMS`.
        pub(super) synonyms: Vec<(usize, String, Brace)>,
        /// `(section_class_uuid, type_index_entry)` for `TYPE_INDEX` (`2203278d`).
        pub(super) type_index: Vec<(&'static str, TypeIndexEntry)>,
    }

    fn type_ref_prop(id: &str, target_uuid: &str) -> (String, Brace) {
        (
            id.to_owned(),
            Brace::List(vec![
                Brace::str("#"),
                Brace::atom(TYPE_REF_CLASS),
                Brace::atom(target_uuid),
            ]),
        )
    }

    fn parse_uuid_atom(node: Option<&Brace>, label: &str) -> std::result::Result<String, String> {
        let atom = node
            .and_then(Brace::as_atom)
            .ok_or_else(|| format!("missing UUID atom for {label}"))?
            .to_ascii_lowercase();
        Uuid::parse_str(&atom).map_err(|_| format!("invalid UUID for {label}: {atom}"))?;
        Ok(atom)
    }

    fn typed_prop(property: cmd_layout::TypedProperty, value: Brace) -> (String, Brace) {
        (
            property.id.to_owned(),
            Brace::List(vec![Brace::str("#"), Brace::atom(property.class), value]),
        )
    }

    fn numeric_prop(id: &str, value: i64) -> (String, Brace) {
        (
            id.to_owned(),
            Brace::List(vec![Brace::str("N"), Brace::num(value)]),
        )
    }

    fn help_link_prop(uuid: &str) -> (String, Brace) {
        (
            HELP_LINK_PROPERTY_ID.to_owned(),
            Brace::List(vec![
                Brace::str("S"),
                Brace::str(format!(
                    "v8config://v8cfgHelp/mdobject/id{uuid}/{HELP_PAGE_UUID}"
                )),
            ]),
        )
    }

    fn parse_flag_u8(node: Option<&Brace>, label: &str) -> std::result::Result<u8, String> {
        match node
            .and_then(Brace::as_atom)
            .and_then(|v| v.parse::<u8>().ok())
        {
            Some(v @ (0 | 1)) => Ok(v),
            _ => Err(format!("invalid 0/1 flag for {label}")),
        }
    }

    fn parse_i64(node: Option<&Brace>, label: &str) -> std::result::Result<i64, String> {
        node.and_then(Brace::as_atom)
            .and_then(|v| v.parse::<i64>().ok())
            .ok_or_else(|| format!("invalid integer for {label}"))
    }

    /// Converts a descriptor localized block (`{N, "lang", "text", ...}`) into the
    /// `SYNONYMS` cache format (`{1, N, {"lang", "text"}, ...}`), returning `None`
    /// when the block is empty (`{0}`).
    fn descriptor_localized_to_synonyms(
        node: &Brace,
    ) -> std::result::Result<Option<Brace>, String> {
        let items = node
            .as_list()
            .ok_or_else(|| "localized block is not a list".to_owned())?;
        let count = items
            .first()
            .and_then(Brace::as_atom)
            .and_then(|v| v.parse::<usize>().ok())
            .ok_or_else(|| "localized block has no count".to_owned())?;
        if count == 0 && items.len() == 1 {
            return Ok(None);
        }
        if items.len() != 1 + 2 * count {
            return Err("localized block is not (language, text) pairs".to_owned());
        }
        let mut out = vec![Brace::num(1), Brace::num(count as i64)];
        for pair in items[1..].chunks(2) {
            match (pair[0].as_str(), pair[1].as_str()) {
                (Some(lang), Some(text)) => {
                    out.push(Brace::List(vec![
                        Brace::str(lang.to_owned()),
                        Brace::str(text.to_owned()),
                    ]));
                }
                _ => return Err("localized block has non-string entry".to_owned()),
            }
        }
        let mut result = Brace::List(out);
        crlf_strings(&mut result);
        Ok(Some(result))
    }

    fn localized_has_entries(node: &Brace) -> std::result::Result<bool, String> {
        let items = node
            .as_list()
            .ok_or_else(|| "localized block is not a list".to_owned())?;
        let count = items
            .first()
            .and_then(Brace::as_atom)
            .and_then(|v| v.parse::<usize>().ok())
            .ok_or_else(|| "localized block has no count".to_owned())?;
        Ok(count > 0)
    }

    fn picture_is_non_empty(picture: &Brace) -> bool {
        picture
            .as_list()
            .and_then(|items| items.get(1))
            .and_then(Brace::as_atom)
            .and_then(|v| v.parse::<i64>().ok())
            .is_some_and(|kind| kind != 0)
    }

    fn shortcut_is_non_empty(shortcut: &Brace) -> bool {
        let Some(items) = shortcut.as_list() else {
            return true;
        };
        !(items.len() == 3
            && items
                .iter()
                .all(|v| v.as_atom().and_then(|a| a.parse::<i64>().ok()) == Some(0)))
    }

    fn extract_uuid_from_design_time_ref(
        node: &Brace,
    ) -> std::result::Result<Option<String>, String> {
        // Design-time reference: `{"#", <class>, {0, <uuid>}}` or `{0, <uuid>}` or `{1, <uuid>}` or bare `<uuid>`.
        if let Some(atom) = node.as_atom() {
            let lower = atom.to_ascii_lowercase();
            if Uuid::parse_str(&lower).is_ok() {
                return Ok((lower != NIL_UUID).then_some(lower));
            }
            return Err(format!("expected UUID in reference, got {atom}"));
        }
        let items = node
            .as_list()
            .ok_or_else(|| "reference node is not a list".to_owned())?;
        if items.len() == 3 && items[0].as_str().is_some_and(|s| s.as_bytes() == [b'#']) {
            return extract_uuid_from_design_time_ref(&items[2]);
        }
        if items.len() == 2
            && let Some(atom) = items[1].as_atom()
        {
            let lower = atom.to_ascii_lowercase();
            if Uuid::parse_str(&lower).is_ok() {
                return Ok((lower != NIL_UUID).then_some(lower));
            }
        }
        Err("unrecognized metadata reference shape".to_owned())
    }

    fn extract_content_refs(list_node: &Brace) -> std::result::Result<Vec<String>, String> {
        // `{0, N, <ref_0>, ..., <ref_{N-1}>}`
        let items = list_node
            .as_list()
            .ok_or_else(|| "content list is not a list".to_owned())?;
        if items.len() < 2 {
            return Err("content list is too short".to_owned());
        }
        let count = items[1]
            .as_atom()
            .and_then(|v| v.parse::<usize>().ok())
            .ok_or_else(|| "content list has no count".to_owned())?;
        if count != items.len() - 2 {
            return Err("content list count does not match members".to_owned());
        }
        let mut out = Vec::with_capacity(count);
        for item in &items[2..] {
            if let Some(uuid) = extract_uuid_from_design_time_ref(item)? {
                out.push(uuid);
            }
        }
        Ok(out)
    }

    /// Extracts derived-cache entries and search-info flags from a verified
    /// descriptor tree of a [`CacheBackedNonStorageKind`].
    pub(super) fn extract(
        kind: CacheBackedNonStorageKind,
        uuid: &str,
        tree: &Brace,
        body_suffixes: &[&str],
    ) -> std::result::Result<DerivedCacheDelta, String> {
        let outer = tree
            .as_list()
            .ok_or_else(|| "descriptor root is not a list".to_owned())?;
        let payload = outer
            .get(1)
            .and_then(Brace::as_list)
            .ok_or_else(|| "descriptor payload is not a list".to_owned())?;
        let mut delta = DerivedCacheDelta::default();
        match kind {
            CacheBackedNonStorageKind::CommonForm => {
                // `{1, {4, {13|14, <header>, include_help, form_type, ...}, <ext_pres>, <explanation>, use_std_cmds}, 0}`
                let record = payload
                    .get(1)
                    .and_then(Brace::as_list)
                    .ok_or_else(|| "CommonForm descriptor has no form record".to_owned())?;
                let include_help =
                    parse_flag_u8(record.get(2), "CommonForm.IncludeHelpInContents")?;
                let form_type = parse_i64(record.get(3), "CommonForm.FormType")?;
                let use_std = parse_flag_u8(payload.get(4), "CommonForm.UseStandardCommands")?;
                delta.si_flags = (include_help, use_std);

                let mut props = vec![numeric_prop(COMMON_FORM_TYPE_PROPERTY_ID, form_type)];
                if body_suffixes.contains(&HELP_BODY_SUFFIX_FORM) {
                    props.push(help_link_prop(uuid));
                }
                delta.help_props.push(HelpEntry {
                    key: uuid.to_owned(),
                    props,
                });
                if let Some(expl_node) = payload.get(3)
                    && let Some(expl) = descriptor_localized_to_synonyms(expl_node)?
                {
                    delta
                        .synonyms
                        .push((SYNONYMS_EXPLANATION_SECTION, uuid.to_owned(), expl));
                }
            }
            CacheBackedNonStorageKind::FunctionalOption => {
                // `{1, {2, <header>, <location>, {0, N, <items>...}, <priv>}, 0}`
                let content_node = payload
                    .get(3)
                    .ok_or_else(|| "FunctionalOption descriptor has no Content list".to_owned())?;
                let refs = extract_content_refs(content_node)?;
                if !refs.is_empty() {
                    delta.fo_content.push((uuid.to_owned(), refs));
                }
            }
            CacheBackedNonStorageKind::CommandGroup => {
                // `{1, {3, <picture>, category, representation, <tooltip>, {0}, <header>}, 0}`
                let mut picture = payload
                    .get(1)
                    .cloned()
                    .ok_or_else(|| "CommandGroup descriptor has no Picture".to_owned())?;
                crlf_strings(&mut picture);
                let category = parse_i64(payload.get(2), "CommandGroup.Category")?;
                let representation = parse_i64(payload.get(3), "CommandGroup.Representation")?;
                let mut tooltip = payload
                    .get(4)
                    .cloned()
                    .ok_or_else(|| "CommandGroup descriptor has no ToolTip".to_owned())?;
                crlf_strings(&mut tooltip);
                delta.help_props.push(HelpEntry {
                    key: uuid.to_owned(),
                    props: vec![
                        typed_prop(cmd_layout::CATEGORY, Brace::num(category)),
                        typed_prop(cmd_layout::PICTURE, picture),
                        typed_prop(cmd_layout::REPRESENTATION, Brace::num(representation)),
                    ],
                });
                delta.command_props.push(HelpEntry {
                    key: uuid.to_owned(),
                    props: vec![typed_prop(cmd_layout::TOOLTIP, tooltip)],
                });
            }
            CacheBackedNonStorageKind::CommonCommand => {
                // `{1, {2, {1, {2, <uuid>, <class>}, {9, <picture>, repr, <tooltip>, 1, <shortcut>, help, {1, <group>}, <param_type>, <header>, modifies, use_mode, ...}}}, 0}`
                let wrapper = payload
                    .get(1)
                    .and_then(Brace::as_list)
                    .ok_or_else(|| "CommonCommand descriptor has no command wrapper".to_owned())?;
                let details = wrapper
                    .get(2)
                    .and_then(Brace::as_list)
                    .ok_or_else(|| "CommonCommand descriptor has no details list".to_owned())?;
                let picture = details
                    .get(1)
                    .ok_or_else(|| "CommonCommand has no Picture".to_owned())?;
                let representation = parse_i64(details.get(2), "CommonCommand.Representation")?;
                let tooltip = details
                    .get(3)
                    .ok_or_else(|| "CommonCommand has no ToolTip".to_owned())?;
                let shortcut = details
                    .get(5)
                    .ok_or_else(|| "CommonCommand has no Shortcut".to_owned())?;
                let group_node = details
                    .get(7)
                    .and_then(Brace::as_list)
                    .and_then(|list| list.get(1))
                    .and_then(Brace::as_atom)
                    .ok_or_else(|| "CommonCommand has no Group UUID".to_owned())?
                    .to_ascii_lowercase();
                let parameter_type = details
                    .get(8)
                    .ok_or_else(|| "CommonCommand has no CommandParameterType".to_owned())?;
                let modifies_data = parse_flag_u8(details.get(10), "CommonCommand.ModifiesData")?;
                let parameter_use_mode =
                    parse_i64(details.get(11), "CommonCommand.ParameterUseMode")?;

                let mut props = vec![typed_prop(
                    cmd_layout::COMMAND_IDENTITY,
                    Brace::List(vec![
                        Brace::num(2),
                        Brace::atom(uuid),
                        Brace::atom(cmd_layout::COMMON_COMMAND_CLASS),
                    ]),
                )];
                if localized_has_entries(tooltip)? {
                    props.push(typed_prop(cmd_layout::TOOLTIP, tooltip.clone()));
                }
                if shortcut_is_non_empty(shortcut) {
                    props.push((
                        cmd_layout::COMMAND_SHORTCUT.id.to_owned(),
                        Brace::List(vec![
                            Brace::str("#"),
                            Brace::atom(cmd_layout::COMMAND_SHORTCUT.class),
                            Brace::num(1),
                            shortcut.clone(),
                        ]),
                    ));
                }
                if picture_is_non_empty(picture) {
                    props.push(typed_prop(cmd_layout::COMMAND_PICTURE, picture.clone()));
                }
                if representation != cmd_layout::DEFAULT_REPRESENTATION {
                    props.push(numeric_prop(
                        cmd_layout::COMMAND_REPRESENTATION_ID,
                        representation,
                    ));
                }
                let Some(pattern_items) = parameter_type.as_list() else {
                    return Err("CommonCommand parameter type is not a list".to_owned());
                };
                if pattern_items.len() > 1 {
                    props.push(typed_prop(
                        cmd_layout::COMMAND_PARAMETER_TYPE,
                        parameter_type.clone(),
                    ));
                }
                if parameter_use_mode != cmd_layout::DEFAULT_PARAMETER_USE_MODE {
                    props.push(numeric_prop(
                        cmd_layout::COMMAND_PARAMETER_USE_ID,
                        parameter_use_mode,
                    ));
                }
                if modifies_data != 0 {
                    props.push((
                        cmd_layout::COMMAND_MODIFIES_DATA_ID.to_owned(),
                        Brace::List(vec![Brace::str("B"), Brace::num(1)]),
                    ));
                }
                props.push(typed_prop(
                    cmd_layout::COMMAND_GROUP,
                    Brace::List(vec![Brace::num(1), Brace::atom(group_node)]),
                ));
                for (_, value) in &mut props {
                    crlf_strings(value);
                }
                delta.command_props.push(HelpEntry {
                    key: uuid.to_owned(),
                    props,
                });
                if body_suffixes.contains(&HELP_BODY_SUFFIX_FORM) {
                    delta.help_props.push(HelpEntry {
                        key: uuid.to_owned(),
                        props: vec![help_link_prop(uuid)],
                    });
                }
            }
            CacheBackedNonStorageKind::Subsystem => {
                // `{1, {22, <header>, include_help, {0,0}, in_interface, <picture>, <explanation>, {0, N, <content>}, use_one_cmd}, 1, {<children>, K, ...}}`
                let include_help =
                    parse_flag_u8(payload.get(2), "Subsystem.IncludeHelpInContents")?;
                let in_interface =
                    parse_flag_u8(payload.get(4), "Subsystem.IncludeInCommandInterface")?;
                let mut picture = payload
                    .get(5)
                    .cloned()
                    .ok_or_else(|| "Subsystem descriptor has no Picture".to_owned())?;
                crlf_strings(&mut picture);
                let explanation = payload
                    .get(6)
                    .ok_or_else(|| "Subsystem descriptor has no Explanation".to_owned())?;
                let content_node = payload
                    .get(7)
                    .ok_or_else(|| "Subsystem descriptor has no Content".to_owned())?;
                let use_one_cmd = parse_flag_u8(payload.get(8), "Subsystem.UseOneCommand")? != 0;

                // Refuse a brand-new subsystem that already embeds child subsystem references.
                if let Some(children_slot) = outer.get(3).and_then(Brace::as_list) {
                    let child_count = parse_i64(children_slot.get(1), "Subsystem.Children count")?;
                    if child_count > 0 {
                        return Err(
                        "a new subsystem with nested child subsystems cannot be added in the same batch; add the parent first"
                            .to_owned(),
                    );
                    }
                }

                delta.si_flags = (include_help, in_interface);
                let mut props = vec![typed_prop(sub_layout::SUBSYSTEM_PICTURE, picture)];
                if body_suffixes.contains(&HELP_BODY_SUFFIX_SUBSYSTEM) {
                    props.push(help_link_prop(uuid));
                }
                delta.help_props.push(HelpEntry {
                    key: uuid.to_owned(),
                    props,
                });
                let content_refs = extract_content_refs(content_node)?;
                if !content_refs.is_empty() || use_one_cmd {
                    delta
                        .subsystem_content
                        .push((uuid.to_owned(), content_refs, use_one_cmd));
                }
                if let Some(expl) = descriptor_localized_to_synonyms(explanation)? {
                    delta
                        .synonyms
                        .push((SYNONYMS_EXPLANATION_SECTION, uuid.to_owned(), expl));
                }
            }
            CacheBackedNonStorageKind::DataProcessor => {
                // `{1, {17, obj_type, obj_val, wrapped_hdr, default_form, use_std, include_help, mgr_type, mgr_val, aux_form, ext_pres, explanation}, ...}`
                if owned_groups(tree)
                    .iter()
                    .any(|group| !group.members.is_empty())
                {
                    return Err(
                        "a new data processor with owned forms or templates cannot be added in the same batch; add the data processor first"
                            .to_owned(),
                    );
                }
                let tag = parse_i64(payload.first(), "DataProcessor tag")?;
                if tag != 17 {
                    return Err(format!("unsupported DataProcessor descriptor tag {tag}"));
                }
                let obj_type = parse_uuid_atom(payload.get(1), "DataProcessor.Object type_id")?;
                let obj_val = parse_uuid_atom(payload.get(2), "DataProcessor.Object value_id")?;
                let default_form = parse_uuid_atom(payload.get(4), "DataProcessor.DefaultForm")?;
                let use_std = parse_flag_u8(payload.get(5), "DataProcessor.UseStandardCommands")?;
                let include_help =
                    parse_flag_u8(payload.get(6), "DataProcessor.IncludeHelpInContents")?;
                let mgr_type = parse_uuid_atom(payload.get(7), "DataProcessor.Manager type_id")?;
                let mgr_val = parse_uuid_atom(payload.get(8), "DataProcessor.Manager value_id")?;
                let aux_form = parse_uuid_atom(payload.get(9), "DataProcessor.AuxiliaryForm")?;

                delta.si_flags = (include_help, use_std);
                delta.type_index.push((
                    DATA_PROCESSOR_CLASS,
                    TypeIndexEntry {
                        object: uuid.to_owned(),
                        types: vec![
                            TypeSlot {
                                type_id: obj_type,
                                value_id: obj_val,
                                index: 0,
                            },
                            TypeSlot {
                                type_id: mgr_type,
                                value_id: mgr_val,
                                index: 1,
                            },
                        ],
                    },
                ));
                let mut props = vec![
                    type_ref_prop(DEFAULT_FORM_PROPERTY_ID, &default_form),
                    type_ref_prop(AUXILIARY_FORM_PROPERTY_ID, &aux_form),
                ];
                if body_suffixes.contains(&HELP_BODY_SUFFIX_FORM) {
                    props.push(help_link_prop(uuid));
                }
                delta.help_props.push(HelpEntry {
                    key: uuid.to_owned(),
                    props,
                });
                if let Some(ext_node) = payload.get(10)
                    && let Some(ext) = descriptor_localized_to_synonyms(ext_node)?
                {
                    delta.synonyms.push((
                        SYNONYMS_EXTENDED_PRESENTATION_SECTION,
                        uuid.to_owned(),
                        ext,
                    ));
                }
                if let Some(expl_node) = payload.get(11)
                    && let Some(expl) = descriptor_localized_to_synonyms(expl_node)?
                {
                    delta
                        .synonyms
                        .push((SYNONYMS_EXPLANATION_SECTION, uuid.to_owned(), expl));
                }
            }
            CacheBackedNonStorageKind::Report => {
                // `{1, {19|20, obj_type, obj_val, wrapped_hdr, default_form, main_dcs, def_settings_form, use_std, var_storage, settings_storage, def_var_form, include_help, mgr_type, mgr_val, aux_form, ext_pres, explanation, ...}, ...}`
                if owned_groups(tree)
                    .iter()
                    .any(|group| !group.members.is_empty())
                {
                    return Err(
                        "a new report with owned forms or templates cannot be added in the same batch; add the report first"
                            .to_owned(),
                    );
                }
                let tag = parse_i64(payload.first(), "Report tag")?;
                if tag != 19 && tag != 20 {
                    return Err(format!("unsupported Report descriptor tag {tag}"));
                }
                let obj_type = parse_uuid_atom(payload.get(1), "Report.Object type_id")?;
                let obj_val = parse_uuid_atom(payload.get(2), "Report.Object value_id")?;
                let default_form = parse_uuid_atom(payload.get(4), "Report.DefaultForm")?;
                let main_dcs = parse_uuid_atom(payload.get(5), "Report.MainDataCompositionSchema")?;
                let use_std = parse_flag_u8(payload.get(7), "Report.UseStandardCommands")?;
                let include_help = parse_flag_u8(payload.get(11), "Report.IncludeHelpInContents")?;
                let mgr_type = parse_uuid_atom(payload.get(12), "Report.Manager type_id")?;
                let mgr_val = parse_uuid_atom(payload.get(13), "Report.Manager value_id")?;
                let aux_form = parse_uuid_atom(payload.get(14), "Report.AuxiliaryForm")?;

                delta.si_flags = (include_help, use_std);
                delta.type_index.push((
                    REPORT_CLASS,
                    TypeIndexEntry {
                        object: uuid.to_owned(),
                        types: vec![
                            TypeSlot {
                                type_id: obj_type,
                                value_id: obj_val,
                                index: 0,
                            },
                            TypeSlot {
                                type_id: mgr_type,
                                value_id: mgr_val,
                                index: 1,
                            },
                        ],
                    },
                ));
                let mut props = vec![
                    type_ref_prop(DEFAULT_FORM_PROPERTY_ID, &default_form),
                    type_ref_prop(AUXILIARY_FORM_PROPERTY_ID, &aux_form),
                    type_ref_prop(MAIN_DCS_PROPERTY_ID, &main_dcs),
                ];
                if body_suffixes.contains(&HELP_BODY_SUFFIX_FORM) {
                    props.push(help_link_prop(uuid));
                }
                delta.help_props.push(HelpEntry {
                    key: uuid.to_owned(),
                    props,
                });
                if let Some(ext_node) = payload.get(15)
                    && let Some(ext) = descriptor_localized_to_synonyms(ext_node)?
                {
                    delta.synonyms.push((
                        SYNONYMS_EXTENDED_PRESENTATION_SECTION,
                        uuid.to_owned(),
                        ext,
                    ));
                }
                if let Some(expl_node) = payload.get(16)
                    && let Some(expl) = descriptor_localized_to_synonyms(expl_node)?
                {
                    delta
                        .synonyms
                        .push((SYNONYMS_EXPLANATION_SECTION, uuid.to_owned(), expl));
                }
            }
            CacheBackedNonStorageKind::WSReference => {
                // `{1, {2, {url, 0}, <header>, type_id, value_id}, 0}`
                let tag = parse_i64(payload.first(), "WSReference tag")?;
                if tag != 2 {
                    return Err(format!("unsupported WSReference descriptor tag {tag}"));
                }
                let type_id = parse_uuid_atom(payload.get(3), "WSReference type_id")?;
                let value_id = parse_uuid_atom(payload.get(4), "WSReference value_id")?;
                delta.type_index.push((
                    WS_REFERENCE_CLASS,
                    TypeIndexEntry {
                        object: uuid.to_owned(),
                        types: vec![TypeSlot {
                            type_id,
                            value_id,
                            index: 0,
                        }],
                    },
                ));
            }
            CacheBackedNonStorageKind::IntegrationService => {
                // `{1, {0, <header>, type_id, value_id, external_url}, 1, {<channels>, 0}}`
                let tag = parse_i64(payload.first(), "IntegrationService tag")?;
                if tag != 0 {
                    return Err(format!(
                        "unsupported IntegrationService descriptor tag {tag}"
                    ));
                }
                let type_id = parse_uuid_atom(payload.get(2), "IntegrationService type_id")?;
                let value_id = parse_uuid_atom(payload.get(3), "IntegrationService value_id")?;
                delta.type_index.push((
                    INTEGRATION_SERVICE_CLASS,
                    TypeIndexEntry {
                        object: uuid.to_owned(),
                        types: vec![TypeSlot {
                            type_id,
                            value_id,
                            index: 0,
                        }],
                    },
                ));
            }
        }
        Ok(delta)
    }

    struct StoredParamRow {
        file_name: String,
        data_size: i64,
        sha256: String,
        plain: Vec<u8>,
    }

    fn read_single_param_row(
        client: &dyn SqlClient,
        db: &str,
        file_name: &str,
    ) -> Result<StoredParamRow> {
        let rows = client.query_rows(
        &format!(
            "SELECT CONVERT(bigint, DataSize), CONVERT(varchar(64), HASHBYTES('SHA2_256', BinaryData), 2), BinaryData FROM {db}.dbo.Params WHERE FileName = @P1 AND PartNo = 0"
        ),
        &[SqlParam::Text(file_name)],
    )?;
        let [row] = rows.as_slice() else {
            bail!("Params holds no single row {file_name}");
        };
        let extra = client.query_scalar(
            &format!(
                "SELECT COUNT_BIG(*) FROM {db}.dbo.Params WHERE FileName = @P1 AND PartNo != 0"
            ),
            &[SqlParam::Text(file_name)],
        )?;
        ensure!(
            extra == Some(SqlValue::Int(0)),
            "Params row {file_name} has several parts"
        );
        let data_size = row.i64(0)?;
        let sha256 = row.text(1)?.to_ascii_uppercase();
        let bytes = row.binary(2)?;
        let plain =
            inflate_row(bytes).with_context(|| format!("failed to inflate Params.{file_name}"))?;
        Ok(StoredParamRow {
            file_name: file_name.to_owned(),
            data_size,
            sha256,
            plain,
        })
    }

    fn insert_bucket_index<F>(len: usize, key_at: F, new_key: &str) -> Result<usize>
    where
        F: Fn(usize) -> String,
    {
        let mask = (bucket_count(len + 1) - 1) as u32;
        let bucket = uuid_hash(new_key)? & mask;
        for index in 0..len {
            if uuid_hash(&key_at(index))? & mask == bucket {
                return Ok(index);
            }
        }
        Ok(len)
    }

    fn patch_help_props_cache(plain: &[u8], entries: Vec<HelpEntry>) -> Result<Vec<u8>> {
        let mut cache = HelpProps::parse(plain)?;
        for entry in entries {
            cache.add_entry_approximately(entry)?;
        }
        let rendered = cache.render();
        let _ = HelpProps::parse(&rendered)?;
        Ok(rendered)
    }

    fn patch_fo_content_cache(
        plain: &[u8],
        edited_main: &SiMain,
        additions: &[(String, Vec<String>)],
    ) -> Result<Option<Vec<u8>>> {
        // Filter to targets whose class in the edited search-info registry is visible.
        let mut visible_pairs: Vec<(String, String)> = Vec::new();
        for (fo_uuid, targets) in additions {
            for target in targets {
                let record_idx = edited_main.index_of(target).ok_or_else(|| {
                    anyhow!("FunctionalOption content target {target} is not in search information")
                })?;
                let class = edited_main
                    .classes
                    .get(edited_main.records[record_idx].kind)
                    .ok_or_else(|| {
                        anyhow!("invalid search-information class index for {target}")
                    })?;
                let visible = functional_option_cache::visibility(class).ok_or_else(|| {
                    anyhow!("FunctionalOption content target {target} has unmeasured class {class}")
                })?;
                if visible {
                    visible_pairs.push((target.clone(), fo_uuid.clone()));
                }
            }
        }
        if visible_pairs.is_empty() {
            return Ok(None);
        }

        // Format: `{0, {N, target_0, K_0, fo_0..fo_{K_0-1}, ...}}`
        let tree = parse_row(plain).context("cf8b5e0f is not brace text")?;
        let outer = tree.as_list().context("cf8b5e0f is not a list")?;
        let [version, body] = outer else {
            bail!("cf8b5e0f has {} elements, expected 2", outer.len());
        };
        ensure!(
            version.as_atom().and_then(|v| v.parse::<u8>().ok()) == Some(0),
            "cf8b5e0f version is not 0"
        );
        let body_items = body.as_list().context("cf8b5e0f body is not a list")?;
        let (count_node, mut rest) = body_items.split_first().context("cf8b5e0f body is empty")?;
        let count: usize = count_node
            .as_atom()
            .and_then(|v| v.parse().ok())
            .context("cf8b5e0f has no entry count")?;
        let mut entries: Vec<(String, Vec<String>)> = Vec::with_capacity(count);
        for _ in 0..count {
            let [target, fo_count_node, tail @ ..] = rest else {
                bail!("cf8b5e0f ends inside an entry");
            };
            let target_uuid = target
                .as_atom()
                .context("cf8b5e0f target is not an atom")?
                .to_ascii_lowercase();
            let fo_count: usize = fo_count_node
                .as_atom()
                .and_then(|v| v.parse().ok())
                .context("cf8b5e0f entry has bad count")?;
            ensure!(tail.len() >= fo_count, "cf8b5e0f entry is truncated");
            let mut fos = Vec::with_capacity(fo_count);
            for item in &tail[..fo_count] {
                fos.push(
                    item.as_atom()
                        .context("cf8b5e0f member is not an atom")?
                        .to_ascii_lowercase(),
                );
            }
            entries.push((target_uuid, fos));
            rest = &tail[fo_count..];
        }
        ensure!(rest.is_empty(), "cf8b5e0f has trailing tokens");

        for (target, fo_uuid) in visible_pairs {
            if let Some((_, existing)) = entries.iter_mut().find(|(k, _)| *k == target) {
                if !existing.contains(&fo_uuid) {
                    existing.push(fo_uuid);
                }
            } else {
                let at = insert_bucket_index(entries.len(), |i| entries[i].0.clone(), &target)?;
                entries.insert(at, (target, vec![fo_uuid]));
            }
        }

        let mut out_body = vec![Brace::num(entries.len() as i64)];
        for (target, fos) in &entries {
            out_body.push(Brace::atom(target));
            out_body.push(Brace::num(fos.len() as i64));
            for fo in fos {
                out_body.push(Brace::atom(fo));
            }
        }
        Ok(Some(serialize_row(&Brace::List(vec![
            Brace::num(0),
            Brace::List(out_body),
        ]))))
    }

    fn patch_subsystem_content_cache(
        plain: &[u8],
        additions: &[(String, Vec<String>, bool)],
    ) -> Result<Vec<u8>> {
        // Format: `{1, {N, sub_uuid, K, member_rev_0..}, {M, one_cmd_uuid_0..}}`
        let tree = parse_row(plain).context("c40aafd6 is not brace text")?;
        let outer = tree.as_list().context("c40aafd6 is not a list")?;
        let [version, content_node, one_cmd_node] = outer else {
            bail!("c40aafd6 has {} elements, expected 3", outer.len());
        };
        ensure!(
            version.as_atom().and_then(|v| v.parse::<i64>().ok())
                == Some(sub_layout::SUBSYSTEM_CONTENT_CACHE_VERSION),
            "c40aafd6 has unexpected version"
        );
        let content_items = content_node
            .as_list()
            .context("c40aafd6 content section is not a list")?;
        let (count_node, mut rest) = content_items
            .split_first()
            .context("c40aafd6 content section is empty")?;
        let count: usize = count_node
            .as_atom()
            .and_then(|v| v.parse().ok())
            .context("c40aafd6 content section has no count")?;
        let mut content_entries: Vec<(String, Vec<String>)> = Vec::with_capacity(count);
        for _ in 0..count {
            let [sub, member_count_node, tail @ ..] = rest else {
                bail!("c40aafd6 ends inside a subsystem entry");
            };
            let sub_uuid = sub
                .as_atom()
                .context("c40aafd6 subsystem uuid is not an atom")?
                .to_ascii_lowercase();
            let member_count: usize = member_count_node
                .as_atom()
                .and_then(|v| v.parse().ok())
                .context("c40aafd6 subsystem member count is bad")?;
            ensure!(
                tail.len() >= member_count,
                "c40aafd6 subsystem entry is truncated"
            );
            let mut members = Vec::with_capacity(member_count);
            for item in &tail[..member_count] {
                members.push(
                    item.as_atom()
                        .context("c40aafd6 member is not an atom")?
                        .to_ascii_lowercase(),
                );
            }
            content_entries.push((sub_uuid, members));
            rest = &tail[member_count..];
        }
        ensure!(
            rest.is_empty(),
            "c40aafd6 content section has trailing tokens"
        );

        let one_cmd_items = one_cmd_node
            .as_list()
            .context("c40aafd6 one-command section is not a list")?;
        let (one_count_node, one_tail) = one_cmd_items
            .split_first()
            .context("c40aafd6 one-command section is empty")?;
        let one_count: usize = one_count_node
            .as_atom()
            .and_then(|v| v.parse().ok())
            .context("c40aafd6 one-command section has no count")?;
        ensure!(
            one_count == one_tail.len(),
            "c40aafd6 one-command count mismatch"
        );
        let mut one_cmd_set: BTreeSet<String> = one_tail
            .iter()
            .map(|item| {
                item.as_atom()
                    .map(str::to_ascii_lowercase)
                    .context("c40aafd6 one-command entry is not an atom")
            })
            .collect::<Result<_>>()?;

        for (sub_uuid, members, use_one_cmd) in additions {
            if !members.is_empty() {
                ensure!(
                    !content_entries.iter().any(|(k, _)| k == sub_uuid),
                    "c40aafd6 already contains subsystem {sub_uuid}"
                );
                let reversed: Vec<String> = members.iter().rev().cloned().collect();
                let at = insert_bucket_index(
                    content_entries.len(),
                    |i| content_entries[i].0.clone(),
                    sub_uuid,
                )?;
                content_entries.insert(at, (sub_uuid.clone(), reversed));
            }
            if *use_one_cmd {
                one_cmd_set.insert(sub_uuid.clone());
            }
        }

        let mut out_content = vec![Brace::num(content_entries.len() as i64)];
        for (sub_uuid, members) in &content_entries {
            out_content.push(Brace::atom(sub_uuid));
            out_content.push(Brace::num(members.len() as i64));
            for member in members {
                out_content.push(Brace::atom(member));
            }
        }
        let mut out_one = vec![Brace::num(one_cmd_set.len() as i64)];
        for sub_uuid in one_cmd_set {
            out_one.push(Brace::atom(sub_uuid));
        }
        Ok(serialize_row(&Brace::List(vec![
            Brace::num(sub_layout::SUBSYSTEM_CONTENT_CACHE_VERSION),
            Brace::List(out_content),
            Brace::List(out_one),
        ])))
    }

    fn patch_synonyms(plain: &[u8], additions: &[(usize, String, Brace)]) -> Result<Vec<u8>> {
        let mut synonyms = Synonyms::parse(plain)?;
        for (section_idx, uuid, localized) in additions {
            let section = synonyms
                .sections
                .get_mut(*section_idx)
                .ok_or_else(|| anyhow!("facbfffe has no section {section_idx}"))?;
            ensure!(
                !section.entries.iter().any(|(k, _)| k == uuid),
                "facbfffe section {section_idx} already has {uuid}"
            );
            let at = insert_bucket_index(
                section.entries.len(),
                |i| section.entries[i].0.clone(),
                uuid,
            )?;
            section
                .entries
                .insert(at, (uuid.clone(), localized.clone()));
        }
        let rendered = synonyms.render();
        let _ = Synonyms::parse(&rendered)?;
        Ok(rendered)
    }

    fn patch_type_index(
        plain: &[u8],
        owner_deltas: &BTreeMap<String, OwnerDelta>,
        additions: &[(&'static str, TypeIndexEntry)],
    ) -> Result<Vec<u8>> {
        let mut by_class: BTreeMap<&'static str, Vec<TypeIndexEntry>> = BTreeMap::new();
        for (class_id, entry) in additions {
            by_class.entry(*class_id).or_default().push(entry.clone());
        }
        let mut index = TypeIndex::parse(plain)?;
        for (class_id, entries) in by_class {
            let group = owner_deltas
                .values()
                .flat_map(|delta| delta.staged_groups.iter())
                .find(|group| group.class == class_id)
                .ok_or_else(|| {
                    anyhow!("missing staged root collection for type-index class {class_id}")
                })?;
            index.refill_section(class_id, &group.members, entries)?;
        }
        let rendered = index.render();
        let _ = TypeIndex::parse(&rendered)?;
        Ok(rendered)
    }

    /// Plans guarded `Params/*.si` rewrites for every non-empty derived cache
    /// bucket across all new non-storage objects, bumping each rewritten row's
    /// entry in `si_versions_bytes`.
    pub(super) fn plan_rewrites(
        client: &dyn SqlClient,
        db: &str,
        edited_main: &SiMain,
        owner_deltas: &BTreeMap<String, OwnerDelta>,
        deltas: &[&DerivedCacheDelta],
        mut si_versions_bytes: Vec<u8>,
    ) -> Result<(Vec<ParamsRewrite>, Vec<u8>)> {
        let mut help_props = Vec::new();
        let mut command_props = Vec::new();
        let mut fo_content = Vec::new();
        let mut subsystem_content = Vec::new();
        let mut synonyms = Vec::new();
        let mut type_index = Vec::new();
        for delta in deltas {
            help_props.extend(delta.help_props.iter().cloned());
            command_props.extend(delta.command_props.iter().cloned());
            fo_content.extend(delta.fo_content.iter().cloned());
            subsystem_content.extend(delta.subsystem_content.iter().cloned());
            synonyms.extend(delta.synonyms.iter().cloned());
            type_index.extend(delta.type_index.iter().cloned());
        }

        let mut rewrites = Vec::new();
        let mut push_rewrite = |stored: StoredParamRow, new_plain: Vec<u8>| -> Result<()> {
            si_versions_bytes =
                si::set_si_version(&si_versions_bytes, &stored.file_name, Uuid::new_v4())?;
            rewrites.push(ParamsRewrite {
                file_name: stored.file_name,
                old_data_size: stored.data_size,
                old_sha256_hex: stored.sha256,
                new_bytes: deflate_row(&new_plain)?,
                set_creation: true,
            });
            Ok(())
        };

        if !help_props.is_empty() {
            let stored = read_single_param_row(client, db, cache_rows::HELP_PROPS)?;
            let new_plain = patch_help_props_cache(&stored.plain, help_props)?;
            push_rewrite(stored, new_plain)?;
        }
        if !command_props.is_empty() {
            let stored = read_single_param_row(client, db, CACHE_E05C0074)?;
            let new_plain = patch_help_props_cache(&stored.plain, command_props)?;
            push_rewrite(stored, new_plain)?;
        }
        if !fo_content.is_empty() {
            let stored = read_single_param_row(client, db, CACHE_CF8B5E0F)?;
            if let Some(new_plain) =
                patch_fo_content_cache(&stored.plain, edited_main, &fo_content)?
            {
                push_rewrite(stored, new_plain)?;
            }
        }
        if !subsystem_content.is_empty() {
            let stored = read_single_param_row(client, db, CACHE_C40AAFD6)?;
            let new_plain = patch_subsystem_content_cache(&stored.plain, &subsystem_content)?;
            push_rewrite(stored, new_plain)?;
        }
        if !synonyms.is_empty() {
            let stored = read_single_param_row(client, db, cache_rows::SYNONYMS)?;
            let new_plain = patch_synonyms(&stored.plain, &synonyms)?;
            push_rewrite(stored, new_plain)?;
        }
        if !type_index.is_empty() {
            let stored = read_single_param_row(client, db, cache_rows::TYPE_INDEX)?;
            let new_plain = patch_type_index(&stored.plain, owner_deltas, &type_index)?;
            push_rewrite(stored, new_plain)?;
        }

        Ok((rewrites, si_versions_bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORM: &str = "\u{feff}{1,\r\n{1,\r\n{0,\r\n{13,\r\n{3,\r\n{1,0,ade5fa33-4a02-5feb-b400-a41f22e208be},\"ЯНоваяФормаApply\",\r\n{1,\"ru\",\"Форма \"\"А\"\"\"},\"\",0,0,00000000-0000-0000-0000-000000000000,0},1,1,\r\n{2,\r\n{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,1},\r\n{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,2}\r\n}\r\n},\r\n{0}\r\n}\r\n},0}";
    const TEMPLATE: &str = "\u{feff}{1,\r\n{2,0,\r\n{3,\r\n{1,0,0808b882-fde2-508b-9da9-4c3765442bbf},\"ЯНовыйМакетApply\",\r\n{1,\"ru\",\"Макет\"},\"\",0,0,00000000-0000-0000-0000-000000000000,0}\r\n},0}";

    #[test]
    fn a_form_descriptor_gives_its_name_synonyms_and_flag() {
        let info = describe(
            "Form",
            "ade5fa33-4a02-5feb-b400-a41f22e208be",
            FORM.as_bytes(),
        )
        .unwrap();
        assert_eq!(info.name, "ЯНоваяФормаApply");
        // quotes stay doubled: that is how the search information writes them
        assert_eq!(
            info.synonyms,
            vec![("ru".to_owned(), "Форма \"\"А\"\"".to_owned())]
        );
        assert_eq!(info.form_flag, Some(1));
    }

    #[test]
    fn a_template_descriptor_has_no_flag() {
        let info = describe(
            "Template",
            "0808b882-fde2-508b-9da9-4c3765442bbf",
            TEMPLATE.as_bytes(),
        )
        .unwrap();
        assert_eq!(info.name, "ЯНовыйМакетApply");
        assert_eq!(info.form_flag, None);
    }

    #[test]
    fn a_descriptor_of_another_id_is_refused() {
        let error = describe(
            "Form",
            "00000000-0000-0000-0000-000000000001",
            FORM.as_bytes(),
        );
        assert!(error.unwrap_err().contains("not the row's name"));
    }

    #[test]
    fn the_owner_delta_is_only_the_added_references() {
        let active = "\u{feff}{1,{3daea016-69b7-4ed4-9453-127911372fe6,2,4f549963-efb2-4d60-9681-322a4740fb01,ab66a386-b7a6-4f20-8e56-ffecbbfeb86b},{d5b0e5ed-256d-401c-9c36-f630cafd8a62,1,8d86192b-f421-4328-983d-40179c7aa2c9},{7,x}}";
        let staged = "\u{feff}{1,{3daea016-69b7-4ed4-9453-127911372fe6,3,4f549963-efb2-4d60-9681-322a4740fb01,0808b882-fde2-508b-9da9-4c3765442bbf,ab66a386-b7a6-4f20-8e56-ffecbbfeb86b},{d5b0e5ed-256d-401c-9c36-f630cafd8a62,2,8d86192b-f421-4328-983d-40179c7aa2c9,ade5fa33-4a02-5feb-b400-a41f22e208be},{7,x}}";
        let active_tree = parse_row(active.as_bytes()).unwrap();
        let mut staged_tree = parse_row(staged.as_bytes()).unwrap();
        let added: HashSet<String> = [
            "0808b882-fde2-508b-9da9-4c3765442bbf",
            "ade5fa33-4a02-5feb-b400-a41f22e208be",
        ]
        .iter()
        .map(|uuid| (*uuid).to_owned())
        .collect();
        assert_eq!(remove_owned(&mut staged_tree, &added), 2);
        assert_eq!(staged_tree, active_tree);
        // another change in the same descriptor is not "only references"
        let mut changed = parse_row(staged.replace("{7,x}", "{7,y}").as_bytes()).unwrap();
        remove_owned(&mut changed, &added);
        assert_ne!(changed, active_tree);
    }
}

#[cfg(test)]
#[path = "objects_analysis_tests.rs"]
mod analysis_tests;
