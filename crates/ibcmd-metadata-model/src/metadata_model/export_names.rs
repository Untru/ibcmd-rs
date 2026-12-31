//! The name index built from the stored rows instead of an XML tree.
//!
//! [`NameIndex::from_config_index`] reverses the load direction's index of a
//! source tree. An export has no tree, only rows, so here the same index is
//! filled from what the rows say: each object row through its kind's
//! [`object_names`], the root row as `Configuration`, and the predefined
//! items from the predefined-data bodies (`<owner>.1c`, `.7`, `.9`, `.2`).
//! Kinds without `object_names` yet are filled by the caller from whatever
//! it has (the old export's indexes); [`compare`] measures the result
//! against the tree's index.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};

use anyhow::{Context, Result, bail, ensure};

use super::super::brace::Brace;
use super::{ExportContext, NameIndex, atom, decode_object, item, list, object_names};

/// Whether `object_names` reads rows of `kind` (probed once per kind: a kind
/// without a reader answers "not yet").
pub fn has_names(kind: &str) -> bool {
    if crate::metadata_model::ir_codec::supports_names(kind) {
        return true;
    }
    static KNOWN: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    let known = KNOWN.get_or_init(Default::default);
    if let Some(answer) = known.lock().ok().and_then(|map| map.get(kind).copied()) {
        return answer;
    }
    let answer = match object_names(kind, &Brace::List(Vec::new())) {
        Ok(_) => true,
        Err(error) => !is_not_yet(&error),
    };
    if let Ok(mut map) = known.lock() {
        map.insert(kind.to_string(), answer);
    }
    answer
}

/// Whether `owned_object_names` reads owned rows of `kind`.
pub fn has_owned_names(kind: &str) -> bool {
    static KNOWN: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    let known = KNOWN.get_or_init(Default::default);
    if let Some(answer) = known.lock().ok().and_then(|map| map.get(kind).copied()) {
        return answer;
    }
    let answer = match super::owned_object_names(kind, &Brace::List(Vec::new()), "") {
        Ok(_) => true,
        Err(error) => !is_not_yet(&error),
    };
    if let Ok(mut map) = known.lock() {
        map.insert(kind.to_string(), answer);
    }
    answer
}

/// Whether `decode_object` decodes rows of `kind`.
pub fn has_decoder(kind: &str) -> bool {
    if crate::metadata_model::ir_codec::supports_decoder(kind) {
        return true;
    }
    static KNOWN: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    let known = KNOWN.get_or_init(Default::default);
    if let Some(answer) = known.lock().ok().and_then(|map| map.get(kind).copied()) {
        return answer;
    }
    // The probe decodes an empty row: a kind without a decoder answers
    // "not yet" before it reads the context.
    let context = ExportContext {
        names: NameIndex::default(),
        version: "2.20".to_string(),
        compat: super::super::objects::parts::Compat(8, 3, 27),
    };
    let answer = match decode_object(kind, &Brace::List(Vec::new()), &context) {
        Ok(_) => true,
        Err(error) => !is_not_yet(&error),
    };
    if let Ok(mut map) = known.lock() {
        map.insert(kind.to_string(), answer);
    }
    answer
}

fn is_not_yet(error: &anyhow::Error) -> bool {
    error.to_string().starts_with("not yet")
}

impl NameIndex {
    /// Adds a name; an existing one for the same uuid wins.
    pub fn insert_name(&mut self, uuid: &str, full_name: &str) -> bool {
        let key = uuid.to_ascii_lowercase();
        if self.names.contains_key(&key) {
            return false;
        }
        self.names.insert(key, full_name.to_string());
        true
    }

    /// Sets a name, replacing what the uuid had.
    pub fn set_name(&mut self, uuid: &str, full_name: &str) {
        self.names
            .insert(uuid.to_ascii_lowercase(), full_name.to_string());
    }

    /// Adds a generated type name; an existing one for the same id wins.
    pub fn insert_type(&mut self, type_id: &str, name: &str) -> bool {
        let key = type_id.to_ascii_lowercase();
        if self.types.contains_key(&key) {
            return false;
        }
        self.types.insert(key, name.to_string());
        true
    }

    /// Adds a predefined item of `owner` (`Catalog.X`).
    pub fn insert_predefined(&mut self, owner: &str, uuid: &str, name: &str) {
        let items = self
            .predefined
            .entry(uuid.to_ascii_lowercase())
            .or_default();
        if !items.iter().any(|(item_owner, _)| item_owner == owner) {
            items.push((owner.to_string(), name.to_string()));
        }
    }

    pub fn has_name(&self, uuid: &str) -> bool {
        self.names.contains_key(uuid)
    }

    pub fn has_type(&self, type_id: &str) -> bool {
        self.types.contains_key(type_id)
    }

    /// Every (uuid, full name).
    pub fn name_entries(&self) -> impl Iterator<Item = (&str, &str)> {
        self.names
            .iter()
            .map(|(uuid, name)| (uuid.as_str(), name.as_str()))
    }

    /// Every (type id, generated type name).
    pub fn type_entries(&self) -> impl Iterator<Item = (&str, &str)> {
        self.types
            .iter()
            .map(|(id, name)| (id.as_str(), name.as_str()))
    }

    /// (names, generated types, predefined items).
    pub fn sizes(&self) -> (usize, usize, usize) {
        (
            self.names.len(),
            self.types.len(),
            self.predefined.values().map(Vec::len).sum(),
        )
    }

    /// Merges what several parallel builders collected; `self` wins.
    pub fn absorb(&mut self, other: NameIndex) {
        for (name, definition) in other.type_definitions {
            self.type_definitions.entry(name).or_insert(definition);
        }
        for (uuid, name) in other.names {
            self.add_named_child(name, uuid);
        }
        for (uuid, aliases) in other.child_aliases {
            for name in aliases {
                self.add_named_child(name, &uuid);
            }
        }
        for (type_id, name) in other.types {
            self.types.entry(type_id).or_insert(name);
        }
        for (uuid, items) in other.predefined {
            for (owner, name) in items {
                self.insert_predefined(&owner, &uuid, &name);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The root row: which kind every top-level object is.

/// The class id each top-level kind's objects are listed under in the root
/// row, `{<class id>,<count>,<uuid>...}` (shared with `ibcmd-format-schema`).
const ROOT_CLASSES: &[(&str, &str)] = ibcmd_format_schema::configuration_root::ROOT_CLASSES;

/// Canonical top-level collection identities already used by the name reader.
#[doc(hidden)]
pub fn root_class_kinds() -> &'static [(&'static str, &'static str)] {
    ROOT_CLASSES
}

pub use ibcmd_format_schema::configuration_root::root_class_kind;

/// The root row (the configuration's own row) -> the kind of every
/// top-level object it lists, by uuid.
pub fn root_kinds(root: &Brace) -> HashMap<String, &'static str> {
    let mut out = HashMap::new();
    visit_root_members(root, &mut |kind, uuid| {
        out.insert(uuid.to_ascii_lowercase(), kind);
    });
    out
}

/// The top-level objects in stored order, with the first occurrence of each UUID.
pub fn root_members(root: &Brace) -> Vec<(&'static str, String)> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    visit_root_members(root, &mut |kind, uuid| {
        let uuid = uuid.to_ascii_lowercase();
        if seen.insert(uuid.clone()) {
            out.push((kind, uuid));
        }
    });
    out
}

/// Visit declarations in stored order without copying the root inventory.
pub fn visit_root_members(node: &Brace, visit: &mut impl FnMut(&'static str, &str)) {
    let Some(members) = node.as_list() else {
        return;
    };
    if let [Brace::Atom(class), Brace::Atom(count), children @ ..] = members
        && count.parse::<usize>().ok() == Some(children.len())
        && let Some(kind) = root_class_kind(class)
        && children.iter().all(|member| member.as_atom().is_some())
    {
        for uuid in children.iter().filter_map(Brace::as_atom) {
            visit(kind, uuid);
        }
        return;
    }
    for member in members {
        visit_root_members(member, visit);
    }
}

// ---------------------------------------------------------------------------
// A row's own header.

/// The object's own md header in a descriptor row, as (uuid, name): the
/// first `{3,{<n>,0,<uuid>},"<name>",<synonym>,"<comment>",...}` of nine
/// members, in document order (the object's header precedes its children's).
pub fn own_header(row: &Brace) -> Option<(String, String)> {
    let members = row.as_list()?;
    if super::values::header_layout(members)
        && let Some(identity) = members.get(1).and_then(Brace::as_list)
        && identity.len() == 3
        && identity.get(1).and_then(Brace::as_atom) == Some("0")
        && let Some(uuid) = identity.get(2).and_then(Brace::as_atom)
        && let Some(name) = members.get(2).and_then(Brace::as_str)
    {
        return Some((uuid.to_ascii_lowercase(), name.to_string()));
    }
    members.iter().find_map(own_header)
}

// ---------------------------------------------------------------------------
// Owned objects: rows of their own that their owner's row lists by uuid.

/// The class id an owner's row lists each kind of owned object under
/// (shared with `ibcmd-format-schema`).
const OWNED_CLASSES: &[(&str, &str)] = ibcmd_format_schema::configuration_root::OWNED_CLASSES;

fn all_owned_classes() -> impl Iterator<Item = (&'static str, &'static str)> {
    OWNED_CLASSES.iter().copied().chain([
        (
            ibcmd_schema::external_data_source_children::CUBE_FORMS_COLLECTION,
            "Form",
        ),
        (
            ibcmd_schema::external_data_source_children::TABLE_FORMS_COLLECTION,
            "Form",
        ),
        (
            ibcmd_schema::external_data_source_children::DIMENSION_TABLE_FORMS_COLLECTION,
            "Form",
        ),
    ])
}

/// Whether a stored row's text lists any owned object (a cheap test before
/// parsing it).
pub fn may_own_objects(text: &str) -> bool {
    all_owned_classes().any(|(class, _)| text.contains(class))
}

/// The objects a row owns that have rows of their own, as (kind, uuid).
pub fn owned_objects(row: &Brace) -> Vec<(&'static str, String)> {
    let classes = all_owned_classes().collect::<HashMap<_, _>>();
    let mut out = Vec::new();
    collect_owned(row, &classes, &mut out);
    out
}

/// Complete ownership census for publication. The tolerant export index may
/// skip a list it cannot interpret; a planner must instead refuse a known
/// owned-group class whose count or member identities are inconsistent.
pub fn owned_objects_strict(row: &Brace) -> Result<Vec<(&'static str, String)>> {
    Ok(owned_objects_with_classes_strict(row)?
        .into_iter()
        .map(|(_, kind, id)| (kind, id))
        .collect())
}

/// Keep the declaring collection class as well as the kind and identity.
/// Registry planners must bind the exact parent-specific class rather than
/// assume that every separately stored Form has the same registry class.
pub fn owned_objects_with_classes_strict(
    row: &Brace,
) -> Result<Vec<(&'static str, &'static str, String)>> {
    static CLASSES: OnceLock<HashMap<uuid::Uuid, (&'static str, &'static str)>> = OnceLock::new();
    let classes = CLASSES.get_or_init(|| {
        all_owned_classes()
            .map(|(class, kind)| {
                (
                    uuid::Uuid::parse_str(class).expect("schema class UUID"),
                    (class, kind),
                )
            })
            .collect()
    });
    let mut out = Vec::new();
    let mut pending = Vec::new();
    pending.try_reserve(1)?;
    pending.push(row);
    while let Some(node) = pending.pop() {
        let Some(members) = node.as_list() else {
            continue;
        };
        let known = members.first().and_then(Brace::as_atom).and_then(|class| {
            classes
                .get(&uuid::Uuid::parse_str(class).ok()?)
                .map(|&(declared, kind)| (class, declared, kind))
        });
        if let Some((class, declared, kind)) = known {
            ensure!(
                ibcmd_1c_text::is_uuid_text(class),
                "malformed owned metadata group class identity"
            );
            let listed = group_members(members)
                .context("malformed owned metadata group count or members")?;
            out.try_reserve(listed.len())?;
            for member in listed {
                let identity = member
                    .as_atom()
                    .context("malformed owned metadata group member")?;
                ensure!(
                    ibcmd_1c_text::is_uuid_text(identity),
                    "malformed owned metadata group member identity"
                );
                let identity = uuid::Uuid::parse_str(identity)?;
                ensure!(
                    !identity.is_nil(),
                    "malformed owned metadata group nil member"
                );
                out.push((declared, kind, identity.to_string()));
            }
        } else {
            pending.try_reserve(members.len())?;
            pending.extend(members.iter().rev());
        }
    }
    Ok(out)
}

fn group_members(members: &[Brace]) -> Option<&[Brace]> {
    let count = members
        .get(1)
        .and_then(Brace::as_atom)?
        .parse::<usize>()
        .ok()?;
    let listed = members.get(2..)?;
    (listed.len() == count && listed.iter().all(|member| member.as_atom().is_some()))
        .then_some(listed)
}

fn collect_owned(
    node: &Brace,
    classes: &HashMap<&str, &'static str>,
    out: &mut Vec<(&'static str, String)>,
) {
    let Some(members) = node.as_list() else {
        return;
    };
    if let (Some(class), Some(count)) = (
        members.first().and_then(Brace::as_atom),
        members.get(1).and_then(Brace::as_atom),
    ) && let Some(kind) = classes.get(class)
        && let Ok(count) = count.parse::<usize>()
        && members.len() == count + 2
        && members[2..].iter().all(|member| member.as_atom().is_some())
    {
        for member in &members[2..] {
            if let Some(uuid) = member.as_atom() {
                out.push((*kind, uuid.to_ascii_lowercase()));
            }
        }
        return;
    }
    for member in members {
        collect_owned(member, classes, out);
    }
}

/// One `{<class id>,<count>,<uuid>...}` list of owned objects in a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedGroup {
    /// The class id the list is filed under.
    pub class: String,
    pub kind: &'static str,
    /// The listed uuids, lower-cased, in document order.
    pub members: Vec<String>,
}

/// The groups of owned objects a row lists, in document order.
pub fn owned_groups(row: &Brace) -> Vec<OwnedGroup> {
    let classes = OWNED_CLASSES.iter().copied().collect::<HashMap<_, _>>();
    let mut out = Vec::new();
    collect_groups(row, &classes, &mut out);
    out
}

/// The members of an owned-object group: `(class, kind)` and the uuid atoms.
fn group_shape<'a>(
    members: &'a [Brace],
    classes: &HashMap<&str, &'static str>,
) -> Option<(&'a str, &'static str, &'a [Brace])> {
    let class = members.first().and_then(Brace::as_atom)?;
    let count = members
        .get(1)
        .and_then(Brace::as_atom)?
        .parse::<usize>()
        .ok()?;
    let kind = classes.get(class)?;
    (members.len() == count + 2 && members[2..].iter().all(|member| member.as_atom().is_some()))
        .then_some((class, *kind, &members[2..]))
}

fn collect_groups(node: &Brace, classes: &HashMap<&str, &'static str>, out: &mut Vec<OwnedGroup>) {
    let Some(members) = node.as_list() else {
        return;
    };
    if let Some((class, kind, listed)) = group_shape(members, classes) {
        out.push(OwnedGroup {
            class: class.to_owned(),
            kind,
            members: listed
                .iter()
                .filter_map(Brace::as_atom)
                .map(str::to_ascii_lowercase)
                .collect(),
        });
        return;
    }
    for member in members {
        collect_groups(member, classes, out);
    }
}

/// Takes the given owned objects (lower-case uuids) out of every group of a
/// row and keeps each group's count in step; returns how many were removed.
pub fn remove_owned(row: &mut Brace, remove: &std::collections::HashSet<String>) -> usize {
    let classes = OWNED_CLASSES.iter().copied().collect::<HashMap<_, _>>();
    strip_owned(row, &classes, remove)
}

fn strip_owned(
    node: &mut Brace,
    classes: &HashMap<&str, &'static str>,
    remove: &std::collections::HashSet<String>,
) -> usize {
    let is_group = node
        .as_list()
        .is_some_and(|members| group_shape(members, classes).is_some());
    let Some(members) = node.as_list_mut() else {
        return 0;
    };
    if is_group {
        let before = members.len() - 2;
        let mut index = 0;
        members.retain(|member| {
            let keep = index < 2
                || member
                    .as_atom()
                    .is_none_or(|uuid| !remove.contains(&uuid.to_ascii_lowercase()));
            index += 1;
            keep
        });
        let after = members.len() - 2;
        members[1] = Brace::Atom(after.to_string());
        return before - after;
    }
    members
        .iter_mut()
        .map(|member| strip_owned(member, classes, remove))
        .sum()
}

// ---------------------------------------------------------------------------
// Predefined items.

/// `{"#",<this>,{1,<uuid>}}`: a reference to a predefined item.
const PREDEFINED_REF_TYPE: &str = "ae135932-4f94-44df-92c1-c91f15a92848";

/// The body row suffix of each kind that stores predefined items.
pub fn predefined_suffix(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "Catalog" => "1c",
        "ChartOfCharacteristicTypes" => "7",
        "ChartOfAccounts" => "9",
        "ChartOfCalculationTypes" => "2",
        _ => return None,
    })
}

/// A predefined-data body -> its items as (uuid, name), in document order.
///
/// - Catalog `{0,<tree>}`: the item reference is column 0, the name column 3;
/// - ChartOfCharacteristicTypes `{1,<tree>}`: columns 1 and 3;
/// - ChartOfAccounts `{2,<tree>}`: columns 0 and 1;
/// - ChartOfCalculationTypes `<table>`: columns 1 and 2.
///
/// A tree is `{1,<columns>,<row data>}`, a table `{9,<columns>,<row data>,
/// {0,0}}`; the row data maps each column id to the position its value has
/// in a row: `{2,N,<position>,<column id>...,{1,<count>,<row>...},X,Y}`,
/// a row `{2,<index>,<value count>,<value>...,0}` or, with children,
/// `{...,1,{1,<count>,<row>...}}`.
///
/// A tree's top row is its root (`Элементы`, `Характеристики`, `Счета`), never
/// an item, even when an edited tree stores a reference in it.
pub fn predefined_items(kind: &str, body: &Brace) -> Result<Vec<(String, String)>> {
    Ok(predefined_names(kind, body)?.items)
}

/// A damaged list can still supply ordinary names. Only a complete list
/// proves that an unlisted item was deleted.
pub struct PredefinedNames {
    pub items: Vec<(String, String)>,
    pub complete: bool,
}

/// Preserve names from permissively framed rows for ordinary resolution,
/// but require strict framing before using a missing value as evidence.
pub fn predefined_names_from_row(kind: &str, text: &[u8]) -> Result<PredefinedNames> {
    use super::super::brace::{parse_row, parse_row_strict};
    match parse_row_strict(text) {
        Ok(body) => predefined_names(kind, &body),
        Err(_) => Ok(PredefinedNames {
            items: predefined_items(kind, &parse_row(text)?)?,
            complete: false,
        }),
    }
}

fn predefined_names(kind: &str, body: &Brace) -> Result<PredefinedNames> {
    let (container, reference_column, name_column, tree) = match kind {
        "Catalog" => (tagged(body, 0)?, 0, 3, true),
        "ChartOfCharacteristicTypes" => (tagged(body, 1)?, 1, 3, true),
        "ChartOfAccounts" => (tagged(body, 2)?, 0, 1, true),
        "ChartOfCalculationTypes" => (body, 1, 2, false),
        other => bail!("{other} stores no predefined items"),
    };
    let members = list(container)?;
    let row_data = list(item(members, 2)?)?;
    let columns = atom(item(row_data, 1)?)?
        .parse::<usize>()
        .map_err(|_| anyhow::anyhow!("bad column count"))?;
    let mut positions = HashMap::new();
    for column in 0..columns {
        let position = atom(item(row_data, 2 + 2 * column)?)?;
        let id = atom(item(row_data, 3 + 2 * column)?)?;
        positions.insert(
            id.to_string(),
            position.parse::<usize>().unwrap_or(usize::MAX),
        );
    }
    let position = |id: i64| {
        positions
            .get(&id.to_string())
            .copied()
            .ok_or_else(|| anyhow::anyhow!("no column {id}"))
    };
    let layout = PredefinedLayout {
        reference_at: position(reference_column)?,
        name_at: position(name_column)?,
        columns,
        tree,
    };
    let rows = item(row_data, 2 + 2 * columns)?;
    let mut out = PredefinedNames {
        items: Vec::new(),
        complete: complete_columns(members, row_data, &positions, columns, tree)
            && (!tree || list(body)?.len() == 2),
    };
    collect_rows(rows, &layout, tree, &mut out)?;
    Ok(out)
}

fn complete_columns(
    container: &[Brace],
    data: &[Brace],
    positions: &HashMap<String, usize>,
    columns: usize,
    tree: bool,
) -> bool {
    let definitions = match container {
        [tag, definitions, _] if tree && tag.as_atom() == Some("1") => definitions,
        [tag, definitions, _, tail]
            if !tree
                && tag.as_atom() == Some("9")
                && matches!(tail.as_list(), Some([a, b]) if super::number(a).ok() == Some(0) && super::number(b).ok() == Some(0)) =>
        {
            definitions
        }
        _ => return false,
    };
    let Some([count, fields @ ..]) = definitions.as_list() else {
        return false;
    };
    let [version, _, pairs @ .., _, x, y] = data else {
        return false;
    };
    if version.as_atom() != Some("2")
        || pairs.len() != columns * 2
        || super::number(x).is_err()
        || super::number(y).is_err()
        || fields.len() != columns
        || super::number(count).ok() != Some(columns as i64)
        || positions.len() != columns
    {
        return false;
    }
    let mut seen = vec![false; columns];
    fields.iter().all(|field| {
        let Some([id, _, pattern, _, _]) = field.as_list() else {
            return false;
        };
        let Some(offset) = id.as_atom().and_then(|id| positions.get(id)) else {
            return false;
        };
        pattern.as_list().is_some()
            && *offset < columns
            && !std::mem::replace(&mut seen[*offset], true)
    })
}

/// `{<tag>,<container>}` -> the container.
fn tagged(body: &Brace, tag: i64) -> Result<&Brace> {
    let members = list(body)?;
    if atom(item(members, 0)?)? != tag.to_string() {
        bail!("predefined body does not start with {tag}");
    }
    item(members, 1)
}

struct PredefinedLayout {
    reference_at: usize,
    name_at: usize,
    columns: usize,
    tree: bool,
}

fn collect_rows(
    rows: &Brace,
    layout: &PredefinedLayout,
    root: bool,
    out: &mut PredefinedNames,
) -> Result<()> {
    let [tag, count, entries @ ..] = list(rows)? else {
        out.complete = false;
        return Ok(());
    };
    out.complete &= tag.as_atom() == Some("1")
        && super::number(count).ok() == Some(entries.len() as i64)
        && (!root || entries.len() == 1);
    for row in entries {
        let [version, index, size, rest @ ..] = list(row)? else {
            bail!("missing predefined row header");
        };
        let size = atom(size)?.parse::<usize>().context("bad value count")?;
        out.complete &= version.as_atom() == Some("2")
            && super::number(index).is_ok()
            && size <= layout.columns;
        let (values, tail) = rest.split_at(size.min(rest.len()));
        let reference = values.get(layout.reference_at);
        let text = values.get(layout.name_at);
        if let Some(uuid) = reference.and_then(predefined_ref_uuid)
            && (root || !super::is_nil(uuid))
            && let Some(name) = text.and_then(string_value)
        {
            out.complete &= ibcmd_ir::typed_value::is_uuid(uuid)
                && !name.trim().is_empty()
                && matches!(text.and_then(Brace::as_list), Some([_, _]))
                && matches!(reference.and_then(Brace::as_list), Some([_, _, payload])
                    if matches!(payload.as_list(), Some([tag, _]) if super::number(tag).ok() == Some(1)));
            if !root {
                out.items
                    .push((uuid.to_ascii_lowercase(), name.to_string()));
            }
        } else {
            out.complete = false;
        }
        match tail {
            [flag] if flag.as_atom() == Some("0") => {}
            [flag, children, extra @ ..] if flag.as_atom() == Some("1") => {
                out.complete &= layout.tree && extra.is_empty();
                collect_rows(children, layout, false, out)?;
            }
            _ => out.complete = false,
        }
    }
    Ok(())
}

fn predefined_ref_uuid(value: &Brace) -> Option<&str> {
    let members = value.as_list()?;
    if members.first()?.as_str()? != "#" || members.get(1)?.as_atom()? != PREDEFINED_REF_TYPE {
        return None;
    }
    members.get(2)?.as_list()?.get(1)?.as_atom()
}

fn string_value(value: &Brace) -> Option<&str> {
    let members = value.as_list()?;
    (members.first()?.as_str()? == "S")
        .then(|| members.get(1)?.as_str())
        .flatten()
}

// ---------------------------------------------------------------------------
// Comparing two indexes.

/// How one part of an index (names, types or predefined items) differs.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct CategoryComparison {
    pub expected: usize,
    pub actual: usize,
    pub equal: usize,
    /// In the expected index only.
    pub missing: usize,
    /// In the built index only.
    pub extra: usize,
    /// In both, under another name.
    pub different: usize,
    /// Differences by the kind the name starts with.
    pub by_kind: BTreeMap<String, KindDifferences>,
    pub samples: Vec<String>,
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct KindDifferences {
    pub missing: usize,
    pub extra: usize,
    pub different: usize,
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct IndexComparison {
    pub names: CategoryComparison,
    pub types: CategoryComparison,
    pub predefined: CategoryComparison,
}

impl IndexComparison {
    pub fn is_equal(&self) -> bool {
        [&self.names, &self.types, &self.predefined]
            .iter()
            .all(|part| part.missing == 0 && part.extra == 0 && part.different == 0)
    }
}

/// `expected` (the tree's) against `actual` (the rows').
pub fn compare(expected: &NameIndex, actual: &NameIndex, max_samples: usize) -> IndexComparison {
    IndexComparison {
        names: compare_maps(&expected.names, &actual.names, max_samples),
        types: compare_maps(&expected.types, &actual.types, max_samples),
        predefined: compare_maps(
            &flat_predefined(&expected.predefined),
            &flat_predefined(&actual.predefined),
            max_samples,
        ),
    }
}

/// `owner/uuid` -> `owner.item`: the predefined items keyed per owner.
fn flat_predefined(items: &HashMap<String, Vec<(String, String)>>) -> HashMap<String, String> {
    items
        .iter()
        .flat_map(|(uuid, items)| {
            items
                .iter()
                .map(move |(owner, name)| (format!("{owner}/{uuid}"), format!("{owner}.{name}")))
        })
        .collect()
}

fn kind_of(name: &str) -> String {
    name.split('.').next().unwrap_or_default().to_string()
}

fn compare_maps(
    expected: &HashMap<String, String>,
    actual: &HashMap<String, String>,
    max_samples: usize,
) -> CategoryComparison {
    let mut out = CategoryComparison {
        expected: expected.len(),
        actual: actual.len(),
        ..CategoryComparison::default()
    };
    let mut samples = BTreeMap::<String, Vec<String>>::new();
    let mut sample = |kind: String, text: String| {
        let entry = samples.entry(kind).or_default();
        if entry.len() < max_samples {
            entry.push(text);
        }
    };
    for (key, name) in expected {
        match actual.get(key) {
            Some(found) if found == name => out.equal += 1,
            Some(found) => {
                out.different += 1;
                let kind = kind_of(name);
                out.by_kind.entry(kind.clone()).or_default().different += 1;
                sample(kind, format!("{key}: {name} != {found}"));
            }
            None => {
                out.missing += 1;
                let kind = kind_of(name);
                out.by_kind.entry(kind.clone()).or_default().missing += 1;
                sample(kind, format!("missing {key}: {name}"));
            }
        }
    }
    for (key, found) in actual {
        if !expected.contains_key(key) {
            out.extra += 1;
            let kind = kind_of(found);
            out.by_kind.entry(kind.clone()).or_default().extra += 1;
            sample(kind, format!("extra {key}: {found}"));
        }
    }
    out.samples = samples.into_values().flatten().collect();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata_model::brace::parse_row;

    #[test]
    fn reads_the_items_of_a_catalog_tree_with_children() {
        let text = concat!(
            "{0,{1,{7,{0,\"\",{\"Pattern\",{\"#\",ae135932-4f94-44df-92c1-c91f15a92848}},\"\",0},",
            "{1,\"\",{\"Pattern\",{\"B\"}},\"\",0},",
            "{2,\"\",{\"Pattern\",{\"#\",ae135932-4f94-44df-92c1-c91f15a92848}},\"\",0},",
            "{3,\"\",{\"Pattern\",{\"S\"}},\"\",0},{4,\"\",{\"Pattern\",{\"S\"}},\"\",0},",
            "{5,\"\",{\"Pattern\",{\"S\"}},\"\",0},{6,\"\",{\"Pattern\",{\"N\"}},\"\",0}},",
            "{2,7,0,0,1,1,2,2,3,3,4,4,5,5,6,6,{1,1,",
            "{2,0,4,{\"#\",ae135932-4f94-44df-92c1-c91f15a92848,{1,00000000-0000-0000-0000-000000000000}},{\"B\",1},",
            "{\"#\",ae135932-4f94-44df-92c1-c91f15a92848,{1,00000000-0000-0000-0000-000000000000}},{\"S\",\"Элементы\"},1,",
            "{1,1,{2,1,7,{\"#\",ae135932-4f94-44df-92c1-c91f15a92848,{1,11111111-1111-1111-1111-111111111111}},{\"B\",1},",
            "{\"#\",ae135932-4f94-44df-92c1-c91f15a92848,{1,00000000-0000-0000-0000-000000000000}},{\"S\",\"Группа\"},{\"S\",\"\"},{\"S\",\"\"},{\"N\",0},1,",
            "{1,1,{2,2,7,{\"#\",ae135932-4f94-44df-92c1-c91f15a92848,{1,22222222-2222-2222-2222-222222222222}},{\"B\",0},",
            "{\"#\",ae135932-4f94-44df-92c1-c91f15a92848,{1,00000000-0000-0000-0000-000000000000}},{\"S\",\"Элемент\"},{\"S\",\"\"},{\"S\",\"\"},{\"N\",0},0}}}}}},-1,2}}}"
        );
        let body = parse_row(text.as_bytes()).unwrap();
        assert!(
            predefined_names_from_row("Catalog", text.as_bytes())
                .unwrap()
                .complete
        );
        let short = text.replace("{1,1,{2,2,7,", "{1,2,{2,2,7,");
        let recovered = predefined_names_from_row("Catalog", short.as_bytes()).unwrap();
        assert!(!recovered.complete);
        assert_eq!(recovered.items.len(), 2);
        assert_eq!(
            predefined_items("Catalog", &body).unwrap(),
            vec![
                (
                    "11111111-1111-1111-1111-111111111111".to_string(),
                    "Группа".to_string()
                ),
                (
                    "22222222-2222-2222-2222-222222222222".to_string(),
                    "Элемент".to_string()
                ),
            ]
        );
    }

    #[test]
    fn an_emptied_predefined_body_proves_an_empty_list_for_each_owner_kind() -> Result<()> {
        use crate::metadata_model::{
            DescriptorContext, bodies_predefined::emptied_predefined_row, brace::serialize_row,
            xml::parse_element_tree,
        };
        for kind in [
            "Catalog",
            "ChartOfCharacteristicTypes",
            "ChartOfAccounts",
            "ChartOfCalculationTypes",
        ] {
            let xml = format!("<{kind}><Properties><Name>Targets</Name></Properties></{kind}>");
            let owner = parse_element_tree(xml.as_bytes())?;
            for version in ["2.20", "2.21"] {
                let context = DescriptorContext::standalone(version);
                let row = emptied_predefined_row(kind, &owner, &context)?.unwrap();
                let names = predefined_names_from_row(kind, &serialize_row(&row))?;
                assert!(names.complete && names.items.is_empty(), "{kind} {version}");
            }
        }
        Ok(())
    }

    #[test]
    fn the_root_row_lists_give_each_top_level_object_its_kind() {
        let text = concat!(
            "{2,{\"#\",9fcd25a0-4822-11d4-9414-008048da11f9,",
            "{cf4abea6-37b2-11d4-940f-008048da11f9,2,",
            "aaaaaaaa-0000-0000-0000-000000000001,aaaaaaaa-0000-0000-0000-000000000002},",
            "{f6a80749-5ad7-400b-8519-39dc5dff2542,1,bbbbbbbb-0000-0000-0000-000000000001},",
            "{0195e80c-b157-11d4-9435-004095e12fc7,0}}}"
        );
        let kinds = root_kinds(&parse_row(text.as_bytes()).unwrap());
        assert_eq!(kinds.len(), 3);
        assert_eq!(kinds["aaaaaaaa-0000-0000-0000-000000000002"], "Catalog");
        assert_eq!(kinds["bbbbbbbb-0000-0000-0000-000000000001"], "Enum");
        assert_eq!(
            root_members(&parse_row(text.as_bytes()).unwrap()),
            vec![
                (
                    "Catalog",
                    "aaaaaaaa-0000-0000-0000-000000000001".to_string()
                ),
                (
                    "Catalog",
                    "aaaaaaaa-0000-0000-0000-000000000002".to_string()
                ),
                ("Enum", "bbbbbbbb-0000-0000-0000-000000000001".to_string()),
            ],
            "root_members keeps the row's order"
        );
    }

    #[test]
    fn root_indexes_share_class_identity_and_preserve_order() {
        use ibcmd_format_schema::configuration_root::CATALOG_CLASS_ID;

        let id = "aaaaaaaa-0000-0000-0000-000000000001";
        let family = CATALOG_CLASS_ID.to_ascii_uppercase();
        let text = format!("{{2,{{{family},2,{id},{id}}}}}");
        let row = parse_row(text.as_bytes()).unwrap();
        assert_eq!(root_kinds(&row).get(id), Some(&"Catalog"));
        assert_eq!(root_members(&row), vec![("Catalog", id.to_owned())]);

        let truncated = format!("{{{family},2,{id}}}");
        let row = parse_row(truncated.as_bytes()).unwrap();
        assert!(root_kinds(&row).is_empty());
        assert!(root_members(&row).is_empty());
    }

    #[test]
    fn an_owner_row_lists_its_forms_and_templates_by_class() {
        let text = concat!(
            "{1,{57,{1,0,cccccccc-0000-0000-0000-000000000000},",
            "{fdf816d2-1ead-11d5-b975-0050bae0a95d,1,dddddddd-0000-0000-0000-000000000001},",
            "{3daea016-69b7-4ed4-9453-127911372fe6,2,",
            "eeeeeeee-0000-0000-0000-000000000001,eeeeeeee-0000-0000-0000-000000000002},",
            "{cf4abea7-37b2-11d4-940f-008048da11f9,0}}}"
        );
        assert!(may_own_objects(text));
        let owned = owned_objects(&parse_row(text.as_bytes()).unwrap());
        assert_eq!(
            owned,
            vec![
                ("Form", "dddddddd-0000-0000-0000-000000000001".to_string()),
                (
                    "Template",
                    "eeeeeeee-0000-0000-0000-000000000001".to_string()
                ),
                (
                    "Template",
                    "eeeeeeee-0000-0000-0000-000000000002".to_string()
                ),
            ]
        );
    }

    #[test]
    fn an_owned_row_names_itself_from_its_first_header() {
        let text = concat!(
            "{1,{0,{13,{3,{1,0,aaaaaaaa-0000-0000-0000-000000000001},\"Форма\",{0},\"\",0,0,",
            "00000000-0000-0000-0000-000000000000,0},0,{1,{3,{1,0,bbbbbbbb-0000-0000-0000-000000000001},",
            "\"Вложенная\",{0},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}}}}"
        );
        let row = parse_row(text.as_bytes()).unwrap();
        assert_eq!(
            own_header(&row),
            Some((
                "aaaaaaaa-0000-0000-0000-000000000001".to_string(),
                "Форма".to_string()
            ))
        );
    }

    #[test]
    fn predefined_items_are_kept_per_owner() {
        let mut index = NameIndex::default();
        index.insert_predefined("Catalog.A", "11111111-1111-1111-1111-111111111111", "Один");
        index.insert_predefined(
            "Catalog.B",
            "11111111-1111-1111-1111-111111111111",
            "Другой",
        );
        index.insert_predefined(
            "Catalog.C",
            "22222222-2222-2222-2222-222222222222",
            "Третий",
        );
        assert_eq!(
            index.predefined("11111111-1111-1111-1111-111111111111"),
            None
        );
        assert_eq!(
            index.predefined_in("Catalog.B", "11111111-1111-1111-1111-111111111111"),
            Some("Другой")
        );
        assert_eq!(
            index.predefined("22222222-2222-2222-2222-222222222222"),
            Some("Третий")
        );
        assert_eq!(index.sizes().2, 3);
    }

    #[test]
    fn a_comparison_names_what_is_missing_extra_and_different() {
        let mut expected = NameIndex::default();
        expected.insert_name("a", "Catalog.A");
        expected.insert_name("b", "Document.B");
        expected.insert_name("c", "Enum.C");
        let mut actual = NameIndex::default();
        actual.insert_name("a", "Catalog.A");
        actual.insert_name("b", "Document.X");
        actual.insert_name("d", "Enum.D");
        let comparison = compare(&expected, &actual, 5);
        assert_eq!(comparison.names.equal, 1);
        assert_eq!(comparison.names.different, 1);
        assert_eq!(comparison.names.missing, 1);
        assert_eq!(comparison.names.extra, 1);
        assert!(!comparison.is_equal());
    }

    #[test]
    fn owned_classes_include_eds_child_forms_and_palette_color_is_a_root_collection() {
        use ibcmd_schema::external_data_source_children::{
            CUBE_FORMS_COLLECTION, DIMENSION_TABLE_FORMS_COLLECTION, TABLE_FORMS_COLLECTION,
        };
        for class_id in [
            CUBE_FORMS_COLLECTION,
            TABLE_FORMS_COLLECTION,
            DIMENSION_TABLE_FORMS_COLLECTION,
        ] {
            assert!(
                may_own_objects(class_id),
                "may_own_objects must recognize EDS child form class {class_id}"
            );
            let raw = format!("{{1,{{{class_id},1,11111111-1111-1111-1111-111111111111}}}}");
            let tree = crate::metadata_model::brace::parse_row(raw.as_bytes()).unwrap();
            assert_eq!(
                owned_objects(&tree),
                vec![("Form", "11111111-1111-1111-1111-111111111111".to_owned())]
            );
        }
        assert_eq!(
            crate::metadata_model::index::collection_of_kind("PaletteColor"),
            Some("PaletteColors")
        );
        assert_eq!(
            crate::metadata_model::index::kind_of_collection("PaletteColors"),
            Some("PaletteColor")
        );
    }
}
